//! macOS 性能采集。常驻指标每轮采样，进程排行和卷容量只在展开时查询。

use std::collections::HashMap;
use std::process::Command;
use std::time::Instant;

use super::{process::{Instance, StartTime}, Process, Reading, Volume};

type ProcessTimes = HashMap<(i32, Option<StartTime>), u64>;

/// 仅请求本进程的分配器归还闲置页面。返回值是分配器的实际报告，
/// 不以整机用量的两次采样之差估算，也不需要管理员权限。
pub(super) fn release_unused_memory() -> usize {
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut libc::c_void, goal: usize) -> usize;
    }
    // SAFETY: macOS malloc.h 约定 NULL 代表本进程的所有 zone，0 代表尽可能回收。
    unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) }
}

/// 采样器：保存上一次的累计值，两次采样求差得到速率与占用率。
#[derive(Default)]
pub(super) struct Sampler {
    /// 上一次每个逻辑处理器的 [用户态, 内核态, 空闲] 累计时间。
    cores: Option<Vec<[u64; 3]>>,
    /// 上一次各网卡（按接口序号）的累计收发字节与采样时刻。
    net: Option<(Instant, HashMap<u64, [u64; 2]>)>,
    /// 上一次各块存储设备的累计读写字节与采样时刻。
    disk: Option<(Instant, [u64; 2])>,
    /// 上一次各进程的 CPU 时间与采样时刻；只在展开页打开时保留。
    processes: Option<(Instant, ProcessTimes)>,
}

impl Sampler {
    /// 采一轮。`detail` 表示展开页正在显示，需要进程排行等较重的统计。
    pub fn read_requested(&mut self, now: Instant, detail: bool) -> Reading {
        let mut r = Reading::default();

        // ---- CPU ----
        let cores = core_times();
        if let (Some(prev), Some(cur)) = (&self.cores, &cores) {
            if prev.len() == cur.len() && !cur.is_empty() {
                let (loads, kernel) = core_loads(prev, cur);
                r.cores = loads;
                r.cpu_kernel = kernel;
                // 总体占用取各核的平均值。
                r.cpu = Some(r.cores.iter().sum::<f32>() / r.cores.len() as f32);
            }
        }
        self.cores = cores;

        // ---- 内存 ----
        read_memory(&mut r);

        // ---- 网络 ----
        let next = interfaces();
        if let (Some((prev_at, prev)), Some(cur)) = (&self.net, &next) {
            r.network = net_rates(prev, cur, now.duration_since(*prev_at).as_secs_f64());
        }
        if let Some(cur) = &next {
            r.net_total = Some(cur.values().fold([0, 0], |t, v| [t[0] + v[0], t[1] + v[1]]));
        }
        self.net = next.map(|v| (now, v));

        // ---- 磁盘 ----
        let counters = disk_counters();
        if let (Some((prev_at, prev)), Some(cur)) = (&self.disk, &counters) {
            r.disk = disk_rates(prev, cur, now.duration_since(*prev_at).as_secs_f64());
        }
        self.disk = counters.map(|v| (now, v));

        // ---- 分区与进程 ----
        if detail {
            r.volumes = volumes();
            self.read_processes(now, &mut r);
        } else {
            self.processes = None;
        }
        r
    }

    fn read_processes(&mut self, now: Instant, r: &mut Reading) {
        let mut current = HashMap::new();
        let mut programs: HashMap<String, Vec<Instance>> = HashMap::new();
        for entry in process_table() {
            let mut instance = Instance::reading(entry.pid, entry.instant_cpu, entry.memory);
            let key = (entry.pid, instance.started());
            current.insert(key, entry.cpu_time);
            // ps 的时间单位为百分之一秒，差值除以秒数即单核百分比。
            instance.cpu = self.processes.as_ref().and_then(|(at, previous)| {
                let elapsed = now.saturating_duration_since(*at).as_secs_f64();
                let ticks = entry.cpu_time.checked_sub(*previous.get(&key)?)?;
                (elapsed > 0.).then(|| (ticks as f64 / elapsed) as f32)
            }).unwrap_or(entry.instant_cpu);
            programs.entry(entry.name).or_default().push(instance);
        }
        self.processes = Some((now, current));
        let mut rows: Vec<_> = programs.into_iter().map(|(name, mut instances)| {
            instances.sort_by_key(|p| p.pid);
            Process {
                name,
                cpu: instances.iter().map(|p| p.cpu).sum(),
                memory: instances.iter().map(|p| p.memory).sum(),
                instances: instances.into(),
                ..Default::default()
            }
        }).collect();
        rows.sort_by_key(|p| (std::cmp::Reverse(p.memory), p.instances[0].pid));
        for p in rows.iter_mut().take(super::LIST_LEN) {
            std::sync::Arc::make_mut(&mut p.instances).iter_mut().for_each(Instance::resolve);
        }
        r.by_memory = rows.iter().take(super::LIST_LEN).cloned().collect();
        rows.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        rows.truncate(super::LIST_LEN);
        for p in &mut rows {
            if !r.by_memory.iter().any(|m| m.name == p.name) {
                std::sync::Arc::make_mut(&mut p.instances).iter_mut().for_each(Instance::resolve);
            }
        }
        r.by_cpu = rows;
    }
}

// 同一进程的主机端口只取一次，避免每秒增加 Mach 端口引用。
#[allow(deprecated)]
fn host() -> libc::host_t {
    static HOST: std::sync::OnceLock<libc::host_t> = std::sync::OnceLock::new();
    // SAFETY: 进程持有该主机端口直至退出。
    *HOST.get_or_init(|| unsafe { libc::mach_host_self() })
}

// ---------------------------------------------------------------- CPU

/// 每个逻辑处理器的 [用户态, 内核态, 空闲] 累计时间。
fn core_times() -> Option<Vec<[u64; 3]>> {
    let mut count: libc::natural_t = 0;
    let mut info: libc::processor_info_array_t = std::ptr::null_mut();
    let mut info_count: libc::mach_msg_type_number_t = 0;
    // SAFETY: `host_processor_info` 按调用方提供的数组指针写回；返回后由我们释放这块内存。
    let result = unsafe {
        libc::host_processor_info(
            host(),
            libc::PROCESSOR_CPU_LOAD_INFO,
            &mut count,
            &mut info,
            &mut info_count,
        )
    };
    if result != libc::KERN_SUCCESS || info.is_null() {
        return None;
    }
    let stride = libc::CPU_STATE_MAX as usize;
    // SAFETY: 内核返回 info_count 个整数，复制每个核的无符号计数后再释放数组。
    let mut out = Vec::with_capacity(count as usize);
    unsafe {
        let ticks = std::slice::from_raw_parts(info, info_count as usize);
        for core in ticks.chunks_exact(stride).take(count as usize) {
            let time = |state: libc::c_int| u64::from(core[state as usize] as u32);
            out.push([
                time(libc::CPU_STATE_USER) + time(libc::CPU_STATE_NICE),
                time(libc::CPU_STATE_SYSTEM),
                time(libc::CPU_STATE_IDLE),
            ]);
        }
        libc::vm_deallocate(
            libc::mach_task_self(),
            info as libc::vm_address_t,
            std::mem::size_of_val(ticks) as libc::vm_size_t,
        );
    }
    (count > 0 && out.len() == count as usize).then_some(out)
}

/// 由两次累计时间算出每个核的占用率，以及内核态占全部逻辑处理器的百分比。
fn core_loads(prev: &[[u64; 3]], cur: &[[u64; 3]]) -> (Vec<f32>, Option<f32>) {
    let mut loads = Vec::with_capacity(cur.len());
    let mut kernel_ticks = 0u64;
    let mut total_ticks = 0u64;
    for (p, c) in prev.iter().zip(cur) {
        let user = c[0].saturating_sub(p[0]);
        let system = c[1].saturating_sub(p[1]);
        let idle = c[2].saturating_sub(p[2]);
        let total = user + system + idle;
        kernel_ticks += system;
        total_ticks += total;
        loads.push(if total == 0 { 0.0 } else { (user + system) as f32 / total as f32 * 100.0 });
    }
    let kernel = (total_ticks > 0).then(|| kernel_ticks as f32 / total_ticks as f32 * 100.0);
    (loads, kernel)
}

// ---------------------------------------------------------------- 内存

fn read_memory(r: &mut Reading) {
    let (Some(total), Some(stats)) = (physical_memory(), vm_stats()) else { return };
    // SAFETY: vm_page_size 由内核提供，在进程运行期间不变。
    let page = unsafe { libc::vm_page_size as u64 };
    let wired = u64::from(stats.wire_count) * page;
    let apps = u64::from(stats.internal_page_count.saturating_sub(stats.purgeable_count));
    let compressed = u64::from(stats.compressor_page_count);
    let used = (wired + (apps + compressed) * page).min(total);
    // free_count 已经包含磁盘预读页，这些页归入缓存。
    let free = u64::from(stats.free_count.saturating_sub(stats.speculative_count)) * page;
    r.memory = Some((used, total));
    r.memory_free = Some(free.min(total - used));
    r.memory_cache = Some((total - used).saturating_sub(free));
    r.memory_kernel = Some(wired);
}

fn physical_memory() -> Option<u64> {
    let mut total = 0u64;
    let mut size = std::mem::size_of_val(&total);
    // SAFETY: hw.memsize 写一个 u64，查询不修改系统参数。
    let status = unsafe {
        libc::sysctlbyname(c"hw.memsize".as_ptr(), (&mut total as *mut u64).cast(), &mut size, std::ptr::null_mut(), 0)
    };
    (status == 0 && total > 0).then_some(total)
}

fn vm_stats() -> Option<libc::vm_statistics64> {
    let mut stats: libc::vm_statistics64 = unsafe { std::mem::zeroed() };
    let mut count: libc::mach_msg_type_number_t = libc::HOST_VM_INFO64_COUNT;
    // SAFETY: `count` 按 `HOST_VM_INFO64_COUNT` 传入，缓冲区大小与它一致。
    let result = unsafe {
        libc::host_statistics64(
            host(),
            libc::HOST_VM_INFO64,
            &mut stats as *mut libc::vm_statistics64 as libc::host_info64_t,
            &mut count,
        )
    };
    (result == libc::KERN_SUCCESS).then_some(stats)
}

// ---------------------------------------------------------------- 网络

/// 各网卡（按接口序号）的累计收发字节；回环接口不计入。
fn interfaces() -> Option<HashMap<u64, [u64; 2]>> {
    let output = Command::new("/usr/sbin/netstat").arg("-ibn").output().ok()?;
    if !output.status.success() {
        return None;
    }
    parse_interfaces(&String::from_utf8_lossy(&output.stdout))
}

fn parse_interfaces(text: &str) -> Option<HashMap<u64, [u64; 2]>> {
    let mut out = HashMap::new();
    for line in text.lines().skip(1) {
        let mut fields = line.split_whitespace();
        let Some(name) = fields.next() else { continue };
        // VPN 隧道的字节在出入实体网卡时已计入，关闭的网卡以星号结尾。
        if name.starts_with("lo") || name.starts_with("utun") || name.ends_with('*') {
            continue;
        }
        // 列顺序：Name Mtu Network Address Ipkts Ierrs Ibytes Opkts Oerrs Obytes Coll。
        let Some(_mtu) = fields.next() else { continue };
        // 只取链路层那一行（带 <Link#n> 标记），避免同一网卡按地址重复统计。
        let Some(network) = fields.next() else { continue };
        if !network.starts_with("<Link#") {
            continue;
        }
        let Some(index) = network.trim_start_matches("<Link#").trim_end_matches('>').parse::<u64>().ok() else { continue };
        // 剩下的列：Address Ipkts Ierrs Ibytes Opkts Oerrs Obytes Coll。
        // 链路层的 Address 是 MAC 地址，解析不成数字，所以数字列从 Ipkts 开始。
        let numbers: Vec<u64> = fields.filter_map(|field| field.parse::<u64>().ok()).collect();
        if numbers.len() < 6 {
            continue;
        }
        let (input_bytes, output_bytes) = (numbers[2], numbers[5]);
        let entry = out.entry(index).or_insert([0, 0]);
        entry[0] = entry[0].max(input_bytes);
        entry[1] = entry[1].max(output_bytes);
    }
    (!out.is_empty()).then_some(out)
}

/// 由两次累计字节算出每秒的下载与上传字节数。
fn net_rates(prev: &HashMap<u64, [u64; 2]>, cur: &HashMap<u64, [u64; 2]>, secs: f64) -> [Option<f32>; 2] {
    if secs <= 0.0 {
        return [None, None];
    }
    let mut total = [0u64; 2];
    let mut matched = false;
    for (index, now) in cur {
        // 新出现的网卡没有上一次的值，这一轮不计入速率。
        let Some(before) = prev.get(index) else { continue };
        matched = true;
        total[0] += now[0].saturating_sub(before[0]);
        total[1] += now[1].saturating_sub(before[1]);
    }
    total.map(|bytes| matched.then_some((bytes as f64 / secs) as f32))
}

// ---------------------------------------------------------------- 磁盘

/// 各块存储设备的累计读写字节数。
///
/// `iostat` 只给总速率，读写分不开；`IOBlockStorageDriver` 的统计里有分开的累计字节。
fn disk_counters() -> Option<[u64; 2]> {
    let output = Command::new("/usr/sbin/ioreg").args(["-r", "-c", "IOBlockStorageDriver", "-d", "1", "-l", "-w", "0"]).output().ok()?;
    if !output.status.success() {
        return None;
    }
    parse_disk_counters(&String::from_utf8_lossy(&output.stdout))
}

fn parse_disk_counters(text: &str) -> Option<[u64; 2]> {
    // 多块磁盘时行首可能有树形分隔符，最后一个数值后面直接跟右花括号。
    text.lines().filter_map(|line| {
        let (_, stats) = line.split_once(r#""Statistics" = {"#)?;
        let field = |key: &str| {
            let (_, rest) = stats.split_once(key)?;
            rest.trim_start().strip_prefix('=')?.split([',', '}']).next()?.trim().parse::<u64>().ok()
        };
        Some([field(r#""Bytes (Read)""#)?, field(r#""Bytes (Write)""#)?])
    }).reduce(|a, b| [a[0].saturating_add(b[0]), a[1].saturating_add(b[1])])
}

/// 由两次累计字节算出每秒的读写字节数。
fn disk_rates(prev: &[u64; 2], cur: &[u64; 2], secs: f64) -> [Option<f32>; 2] {
    if secs <= 0.0 {
        return [None, None];
    }
    std::array::from_fn(|i| cur[i].checked_sub(prev[i]).map(|n| (n as f64 / secs) as f32))
}

// ---------------------------------------------------------------- 进程

struct ProcessEntry {
    pid: i32,
    name: String,
    memory: u64,
    /// 累计 CPU 时间（1/100 秒）。
    cpu_time: u64,
    /// `ps` 报的瞬时 CPU 占用，首次采样时用。
    instant_cpu: f32,
}

/// 读进程表：常驻内存、累计 CPU 时间与瞬时占用。
fn process_table() -> Vec<ProcessEntry> {
    let output = Command::new("/bin/ps")
        .env("LC_NUMERIC", "C")
        .args(["-Aww", "-o", "pid=,rss=,time=,%cpu=,comm="])
        .output();
    let Ok(output) = output else { return Vec::new() };
    if !output.status.success() {
        return Vec::new();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    text.lines().filter_map(process_entry).collect()
}

fn process_entry(line: &str) -> Option<ProcessEntry> {
    // 只拆分前四列，避免把可执行文件名中的连续空格改成单个空格。
    let (pid, rest) = line.trim_start().split_once(char::is_whitespace)?;
    let (memory, rest) = rest.trim_start().split_once(char::is_whitespace)?;
    let (time, rest) = rest.trim_start().split_once(char::is_whitespace)?;
    let (cpu, name) = rest.trim_start().split_once(char::is_whitespace)?;
    let name = short_name(name.trim_start());
    if name.is_empty() { return None; }
    Some(ProcessEntry {
        pid: pid.parse().ok()?,
        name,
        memory: memory.parse::<u64>().ok()?.checked_mul(1024)?,
        cpu_time: parse_ps_time(time),
        instant_cpu: cpu.parse().ok()?,
    })
}

/// `ps` 的时间格式：`MM:SS.ss` 或 `HH:MM:SS`。
fn parse_ps_time(text: &str) -> u64 {
    let parts: Vec<&str> = text.split(':').collect();
    let seconds: f64 = match parts.as_slice() {
        [minutes, seconds] => {
            let Some(minutes) = minutes.parse::<f64>().ok() else { return 0 };
            let Some(seconds) = seconds.parse::<f64>().ok() else { return 0 };
            minutes * 60.0 + seconds
        }
        [hours, minutes, seconds] => {
            let (Some(hours), Some(minutes), Some(seconds)) =
                (hours.parse::<f64>().ok(), minutes.parse::<f64>().ok(), seconds.parse::<f64>().ok())
            else {
                return 0;
            };
            hours * 3600.0 + minutes * 60.0 + seconds
        }
        _ => return 0,
    };
    (seconds * 100.0).round() as u64
}

/// 取路径末段作为程序名。
fn short_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

// ---------------------------------------------------------------- 分区

/// 只取访达可见的本机磁盘。Recovery 等辅助卷与启动卷共享容量，不应被重复列出。
fn volumes() -> Vec<Volume> {
    use std::ffi::CStr;
    // SAFETY: 空指针只查询挂载项数量。第二次提供整块缓冲区的字节数，
    // 仅读取内核实际写回的 statfs 条目。NOWAIT 避免卡在离线的网络挂载点。
    let mounts = unsafe {
        let count = libc::getfsstat(std::ptr::null_mut(), 0, libc::MNT_NOWAIT);
        if count <= 0 { return Vec::new(); }
        let mut mounts = Vec::<libc::statfs>::with_capacity(count as usize + 4);
        let Ok(bytes) = i32::try_from(mounts.capacity() * std::mem::size_of::<libc::statfs>()) else {
            return Vec::new();
        };
        let filled = libc::getfsstat(mounts.as_mut_ptr(), bytes, libc::MNT_NOWAIT);
        if filled <= 0 || filled as usize > mounts.capacity() { return Vec::new(); }
        mounts.set_len(filled as usize);
        mounts
    };
    let mut volumes: Vec<_> = mounts.iter().filter_map(|fs| {
        // SAFETY: 两个挂载点名称是 statfs 中内核填入的以 NUL 结尾的固定缓冲区。
        let (source, mount) = unsafe {
            (CStr::from_ptr(fs.f_mntfromname.as_ptr()), CStr::from_ptr(fs.f_mntonname.as_ptr()))
        };
        if !source.to_bytes().starts_with(b"/dev/disk") { return None; }
        let block_size = u64::from(fs.f_bsize);
        volume_info(mount.to_str().ok()?, fs.f_flags, fs.f_blocks.checked_mul(block_size)?, fs.f_bavail.checked_mul(block_size)?)
    }).collect();
    volumes.sort_by_key(|v| v.name != "/");
    volumes
}

fn volume_info(mount: &str, flags: u32, total: u64, available: u64) -> Option<Volume> {
    let visible = (libc::MNT_LOCAL | libc::MNT_DONTBROWSE) as u32;
    if flags & visible != libc::MNT_LOCAL as u32 || total == 0 { return None; }
    let name = if mount == "/" {
        "/"
    } else {
        let label = mount.strip_prefix("/Volumes/")?;
        if label.is_empty() || label.starts_with('.') || label.contains('/') { return None; }
        label
    };
    // APFS 卷共享可用空间。直接用密封系统卷的已用字节会低估占用。
    Some(Volume { name: name.to_owned(), used: total.saturating_sub(available), total })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_entry_preserves_spaces_and_units() {
        let row = process_entry("  455  2100   00:02.50  19.3  /Applications/Example  Helper").unwrap();
        assert_eq!(row.name, "Example  Helper");
        assert_eq!((row.pid, row.memory, row.cpu_time, row.instant_cpu), (455, 2100 * 1024, 250, 19.3));
        assert!(process_entry("  455  21  00:02.50  24.1  ").is_none());
    }

    #[test]
    fn apfs_capacity_uses_shared_free_space_and_preserves_volume_names() {
        let local = libc::MNT_LOCAL as u32;
        let hidden = local | libc::MNT_DONTBROWSE as u32;
        for mount in ["/System/Volumes/Data", "/System/Volumes/VM", "/Volumes/.private"] {
            assert!(volume_info(mount, local, 1000, 300).is_none());
        }
        assert!(volume_info("/Volumes/Recovery", hidden, 1000, 300).is_none());
        assert!(volume_info("/Volumes/Recovery", local, 1000, 300).is_some());
        let boot = volume_info("/", local, 1000, 300).unwrap();
        assert_eq!((boot.used, boot.total), (700, 1000));
        let other = volume_info("/Volumes/外置  硬盘", local, 800, 680).unwrap();
        assert_eq!(other.name, "外置  硬盘");
        assert_eq!(other.used, 120);
    }

    #[test]
    fn io_statistics_distinguish_missing_samples_from_idle_disks() {
        let rows = r#"
            |   "Statistics" = {"Bytes (Read)"=123,"Bytes (Write)"=45}
                "Statistics" = {"Bytes (Write)" = 5, "Bytes (Read)" = 7}
        "#;
        assert_eq!(parse_disk_counters(rows), Some([130, 50]));
        assert_eq!(parse_disk_counters(r#""Statistics" = {"Bytes (Read)"=1}"#), None);
        assert_eq!(disk_rates(&[10, 10], &[10, 12], 2.0), [Some(0.0), Some(1.0)]);
        assert_eq!(disk_rates(&[10, 10], &[0, 0], 1.0), [None, None]);
    }

    #[test]
    fn network_rates_only_use_matching_link_counters() {
        let links = parse_interfaces(
            "Name Mtu Network Address Ipkts Ierrs Ibytes Opkts Oerrs Obytes Coll\n\
             en0 1500 <Link#7> 11:22:33:44:55:66 10 0 250 20 0 75 0\n\
             en0 1500 192.0.2 192.0.2.1 10 0 250 20 0 75 0\n\
             utun0 1250 <Link#8> 8 0 120 3 0 12 0\n\
             lo0 16384 <Link#1> 10 0 222 10 0 222 0",
        ).unwrap();
        assert_eq!(links.len(), 1);
        assert_eq!(net_rates(&HashMap::new(), &links, 1.), [None, None]);
        assert_eq!(net_rates(&HashMap::from([(7, [150, 25])]), &links, 2.), [Some(50.), Some(25.)]);
    }
}
