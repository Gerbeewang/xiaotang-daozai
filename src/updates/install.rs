//! 只接受随当前应用固定的公钥签发的安装包。GitHub 提供下载位置与元数据。
use super::{http_agent_builder, CURRENT};
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::{
    digest,
    rand::{SecureRandom, SystemRandom},
    signature,
};
use std::{
    ffi::CString,
    fs,
    io::{Read, Write},
    os::unix::{
        ffi::OsStrExt,
        fs::{DirBuilderExt, MetadataExt},
    },
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc, Arc,
    },
    time::Duration,
};

const PUBLIC_KEY: &str = include_str!("../../assets/macos-update.pub");
const MAX_PACKAGE: u64 = 256 * 1024 * 1024;
const EXECUTABLE: &str = "Contents/MacOS/daozai";

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Package {
    url: String,
    version: String,
    size: u64,
    digest: String,
}

impl Package {
    // name / url 由上层根据本仓库、版本与本机架构构造，不从发布说明读取。
    pub(super) fn verified(
        name: &str,
        version: &str,
        url: &str,
        asset: &serde_json::Value,
        body: &str,
    ) -> Option<Self> {
        let size = asset["size"]
            .as_u64()
            .filter(|s| (1..=MAX_PACKAGE).contains(s))?;
        let digest = asset["digest"].as_str()?;
        let hex = digest.strip_prefix("sha256:")?;
        if hex.len() != 64 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let prefix = format!("<!-- daozai-ed25519 {name} ");
        let encoded = body
            .lines()
            .find_map(|line| line.trim().strip_prefix(&prefix)?.strip_suffix(" -->"))?;
        let sig = STANDARD.decode(encoded).ok()?;
        let key = STANDARD.decode(PUBLIC_KEY.trim()).ok()?;
        if !valid_signature(&key, &sig, name, size, digest) {
            return None;
        }
        Some(Self {
            url: url.to_owned(),
            version: version.to_owned(),
            size,
            digest: hex.to_owned(),
        })
    }
}

fn valid_signature(key: &[u8], sig: &[u8], name: &str, size: u64, digest: &str) -> bool {
    let message = format!("Daozai macOS\n{name}\n{size}\n{digest}");
    signature::UnparsedPublicKey::new(&signature::ED25519, key)
        .verify(message.as_bytes(), sig)
        .is_ok()
}

pub(super) struct Task {
    rx: mpsc::Receiver<Result<Prepared, String>>,
    received: Arc<AtomicU64>,
    size: u64,
}

impl Task {
    pub(super) fn start(ctx: &eframe::egui::Context, pkg: Package) -> Result<Self, String> {
        let (tx, rx) = mpsc::channel();
        let task = Self {
            rx,
            received: Arc::default(),
            size: pkg.size,
        };
        let received = task.received.clone();
        let ctx = ctx.clone();
        let viewport = ctx.viewport_id();
        std::thread::Builder::new()
            .name("daozai-install".into())
            .spawn(move || {
                let result = prepare(&pkg, &received);
                let _ = tx.send(result);
                ctx.request_repaint_of(viewport);
                ctx.request_repaint_of(eframe::egui::ViewportId::ROOT);
            })
            .map_err(|_| {
                crate::tr!(
                    "无法启动更新，请重试。",
                    "Unable to start the update. Try again."
                )
            })?;
        Ok(task)
    }

    pub(super) fn progress(&self) -> f32 {
        self.received.load(Ordering::Relaxed) as f32 / self.size as f32
    }

    pub(super) fn poll(&self) -> Option<Result<(), String>> {
        match self.rx.try_recv() {
            Ok(ready) => Some(ready.and_then(|staged| staged.install(launch))),
            Err(mpsc::TryRecvError::Empty) => None,
            Err(mpsc::TryRecvError::Disconnected) => Some(Err(crate::tr!(
                "更新中断，请重试。",
                "Update interrupted. Try again."
            )
            .into())),
        }
    }
}

fn download_error() -> String {
    crate::tr!(
        "下载未完成，请检查网络或代理后重试。",
        "Download interrupted. Check your connection or proxy and try again."
    )
    .into()
}
fn invalid() -> String {
    crate::tr!(
        "更新包校验失败，已停止安装。请重新检查更新。",
        "The update failed verification. Installation stopped. Check for updates again."
    )
    .into()
}
fn unwritable() -> String {
    crate::tr!(
        "无法替换当前应用。请确认已从「应用程序」启动岛仔，并有写入权限。",
        "Cannot replace this app. Launch Daozai from Applications and check write access."
    )
    .into()
}
fn allowed_redirect(location: &str) -> bool {
    url::Url::parse(location).is_ok_and(|u| {
        u.scheme() == "https"
            && u.port().is_none()
            && u.username().is_empty()
            && u.password().is_none()
            && matches!(
                u.host_str(),
                Some("release-assets.githubusercontent.com" | "objects.githubusercontent.com")
            )
    })
}

fn download(pkg: &Package, file: fs::File, progress: &AtomicU64) -> Result<(), String> {
    let agent = http_agent_builder()?
        .redirects(0)
        .timeout(Duration::from_secs(600))
        .build();
    let get = |url: &str| {
        agent
            .get(url)
            .set(
                "User-Agent",
                concat!("Daozai-macOS/", env!("CARGO_PKG_VERSION")),
            )
            .set("Accept-Encoding", "identity")
            .call()
            .map_err(|_| download_error())
    };
    let mut response = get(&pkg.url)?;
    if matches!(response.status(), 301 | 302 | 303 | 307 | 308) {
        let location = response
            .header("Location")
            .filter(|s| allowed_redirect(s))
            .ok_or_else(invalid)?;
        response = get(location)?;
    }
    if response.status() != 200 {
        return Err(download_error());
    }
    if response
        .header("Content-Length")
        .is_some_and(|s| s.parse().ok() != Some(pkg.size))
    {
        return Err(invalid());
    }
    copy_verified(pkg, response.into_reader(), file, progress)
}

fn copy_verified(
    pkg: &Package,
    mut reader: impl Read,
    mut file: impl Write,
    progress: &AtomicU64,
) -> Result<(), String> {
    let mut buf = [0; 64 * 1024];
    let mut hash = digest::Context::new(&digest::SHA256);
    let mut total = 0;
    loop {
        let n = reader.read(&mut buf).map_err(|_| download_error())?;
        if n == 0 {
            break;
        }
        total += n as u64;
        if total > pkg.size {
            return Err(invalid());
        }
        hash.update(&buf[..n]);
        file.write_all(&buf[..n]).map_err(|_| unwritable())?;
        progress.store(total, Ordering::Relaxed);
    }
    let hex: String = hash
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if total != pkg.size || hex != pkg.digest {
        return Err(invalid());
    }
    file.flush().map_err(|_| unwritable())
}

// 目录名不可预测，只删除本进程以 0700 创建的目录。挂载点未卸载时保留整个目录。
struct Scratch(PathBuf);
impl Scratch {
    fn create(base: &Path) -> Result<Self, String> {
        let mut id = [0u8; 16];
        SystemRandom::new()
            .fill(&mut id)
            .map_err(|_| unwritable())?;
        let dir = base.join(format!(".daozai-update-{:032x}", u128::from_be_bytes(id)));
        fs::DirBuilder::new()
            .mode(0o700)
            .create(&dir)
            .map_err(|_| unwritable())?;
        Ok(Self(dir))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn run(cmd: &mut Command) -> bool {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

fn field(bundle: &Path, key: &str) -> Result<String, String> {
    let out = Command::new("/usr/bin/plutil")
        .args(["-extract", key, "raw", "-o", "-"])
        .arg(bundle.join("Contents/Info.plist"))
        .output()
        .map_err(|_| invalid())?;
    if !out.status.success() {
        return Err(invalid());
    }
    Ok(String::from_utf8(out.stdout)
        .map_err(|_| invalid())?
        .trim_end()
        .to_owned())
}

fn validate_bundle(bundle: &Path, version: &str, requirement: Option<&str>) -> Result<(), String> {
    if !fs::symlink_metadata(bundle).is_ok_and(|m| m.is_dir())
        || !fs::symlink_metadata(bundle.join(EXECUTABLE)).is_ok_and(|m| m.is_file())
        || field(bundle, "CFBundleIdentifier")? != "com.renly.daozai"
        || field(bundle, "CFBundleExecutable")? != "daozai"
        || field(bundle, "CFBundleShortVersionString")? != version
        || field(bundle, "CFBundleVersion")? != version
    {
        return Err(invalid());
    }
    let mut codesign = Command::new("/usr/bin/codesign");
    codesign.args(["--verify", "--deep", "--strict"]);
    if let Some(dr) = requirement {
        codesign.arg(format!("-R={dr}"));
    }
    if !run(codesign.arg(bundle)) {
        return Err(invalid());
    }
    Ok(())
}

fn signing_requirement(installed: &Path) -> Result<String, String> {
    let out = Command::new("/usr/bin/codesign")
        .args(["-d", "-r-"])
        .arg(installed)
        .output()
        .map_err(|_| invalid())?;
    if !out.status.success() {
        return Err(invalid());
    }
    for data in [out.stdout, out.stderr] {
        for line in String::from_utf8_lossy(&data).lines() {
            if let Some(dr) = line.strip_prefix("designated => ") {
                if !dr.is_empty() {
                    return Ok(dr.to_owned());
                }
            }
        }
    }
    // 临时签名只绑定当前构建的哈希，不能充当长期身份。
    Err(crate::tr!(
        "当前应用没有可用于升级的固定签名，请先安装正式版。",
        "Install a release build with a stable signing identity first."
    )
    .into())
}

fn extract(scratch: Scratch, dest: &Path) -> Result<(), String> {
    let mount = scratch.0.join("volume");
    if !run(Command::new("/usr/bin/hdiutil")
        .args([
            "attach",
            "-readonly",
            "-nobrowse",
            "-noautoopen",
            "-mountpoint",
        ])
        .arg(&mount)
        .arg(scratch.0.join("update.dmg")))
    {
        return Err(invalid());
    }
    let source = mount.join("岛仔.app");
    let copied = fs::symlink_metadata(&source).is_ok_and(|m| m.is_dir())
        && run(Command::new("/usr/bin/ditto").arg(source).arg(dest));
    if !run(Command::new("/usr/bin/hdiutil").arg("detach").arg(&mount)) {
        std::mem::forget(scratch);
        return Err(crate::tr!(
            "无法卸载更新镜像，请在访达中推出后重试。",
            "Eject the update disk in Finder and try again."
        )
        .into());
    }
    if !copied {
        return Err(unwritable());
    }
    Ok(())
}

struct Prepared {
    staging: Scratch,
    installed: PathBuf,
    inode: (u64, u64),
}

fn identity(bundle: &Path) -> Result<(u64, u64), String> {
    let m = fs::symlink_metadata(bundle).map_err(|_| unwritable())?;
    if !m.is_dir() {
        return Err(unwritable());
    }
    Ok((m.dev(), m.ino()))
}

fn prepare(pkg: &Package, received: &AtomicU64) -> Result<Prepared, String> {
    let exe = std::env::current_exe().map_err(|_| unwritable())?;
    let installed = exe.ancestors().nth(3).ok_or_else(unwritable)?;
    if !exe.ends_with(EXECUTABLE)
        || installed.extension().is_none_or(|s| s != "app")
        || installed.starts_with("/Volumes")
        || installed.iter().any(|s| s == "AppTranslocation")
    {
        return Err(unwritable());
    }
    prepare_at(pkg, received, installed, CURRENT)
}

fn prepare_at(
    pkg: &Package,
    received: &AtomicU64,
    installed: &Path,
    current: &str,
) -> Result<Prepared, String> {
    stage_update(pkg, installed, current, |file| {
        download(pkg, file, received)
    })
}

fn stage_update(
    pkg: &Package,
    installed: &Path,
    current: &str,
    fetch: impl FnOnce(fs::File) -> Result<(), String>,
) -> Result<Prepared, String> {
    if super::version(&pkg.version)
        .zip(super::version(current))
        .is_none_or(|(new, old)| new <= old)
    {
        return Err(invalid());
    }
    let inode = identity(installed)?;
    validate_bundle(installed, current, None)?;
    let dr = signing_requirement(installed)?;
    let scratch = Scratch::create(&std::env::temp_dir())?;
    let file = fs::File::create_new(scratch.0.join("update.dmg")).map_err(|_| unwritable())?;
    fetch(file)?;
    // 同一文件系统中交换两个完整的 .app，不递归覆盖正在运行的安装目录。
    let staging = Scratch::create(installed.parent().ok_or_else(unwritable)?)?;
    let candidate = staging.0.join("岛仔.app");
    extract(scratch, &candidate)?;
    validate_bundle(&candidate, &pkg.version, Some(&dr))?;
    Ok(Prepared {
        staging,
        installed: installed.to_owned(),
        inode,
    })
}

fn swap(a: &Path, b: &Path) -> Result<(), String> {
    let a = CString::new(a.as_os_str().as_bytes()).map_err(|_| unwritable())?;
    let b = CString::new(b.as_os_str().as_bytes()).map_err(|_| unwritable())?;
    // SAFETY: two distinct, NUL-terminated paths held alive through the atomic exchange.
    if unsafe { libc::renamex_np(a.as_ptr(), b.as_ptr(), libc::RENAME_SWAP) } != 0 {
        return Err(unwritable());
    }
    Ok(())
}

fn launch(exe: &Path) -> std::io::Result<()> {
    let mut child = crate::child_process::spawn(
        Command::new(exe)
            .arg("--restart-after")
            .arg(std::process::id().to_string())
            .env_remove("DAOZAI_TEST_CRASH")
            .current_dir(exe.parent().unwrap()),
    )?;
    // 新进程要等当前 PID 退出才会获取单实例锁。提前结束表示系统没有成功加载它。
    std::thread::sleep(Duration::from_millis(200));
    if child.try_wait()?.is_some() {
        return Err(std::io::Error::other("launch failed"));
    }
    Ok(())
}

impl Prepared {
    fn install(self, restart: impl FnOnce(&Path) -> std::io::Result<()>) -> Result<(), String> {
        let candidate = self.staging.0.join("岛仔.app");
        if identity(&self.installed)? != self.inode {
            return Err(unwritable());
        }
        swap(&candidate, &self.installed)?;
        if restart(&self.installed.join(EXECUTABLE)).is_err() {
            if swap(&candidate, &self.installed).is_err() {
                let backup = candidate.display().to_string();
                std::mem::forget(self.staging);
                return Err(
                    crate::tr!("无法自动恢复，已保留原应用于 {}", "Could not restore automatically. Previous app retained at {}";backup),
                );
            }
            return Err(crate::tr!(
                "无法启动新版，已恢复原应用。",
                "Could not start the update. Restored the previous app."
            )
            .into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use signature::KeyPair;
    #[test]
    fn manifest_binds_the_digest_length_version_and_architecture() {
        let bytes = signature::Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let key = signature::Ed25519KeyPair::from_pkcs8(bytes.as_ref()).unwrap();
        let public = key.public_key().as_ref();
        let sig = key.sign(b"Daozai macOS\nname.dmg\n123\nsha256:123");
        assert!(valid_signature(
            public,
            sig.as_ref(),
            "name.dmg",
            123,
            "sha256:123"
        ));
        for (name, size, hash) in [
            ("other.dmg", 123, "sha256:123"),
            ("name.dmg", 1, "sha256:123"),
            ("name.dmg", 123, "sha256:321"),
        ] {
            assert!(!valid_signature(public, sig.as_ref(), name, size, hash));
        }
        assert!(!valid_signature(
            &[0; 32],
            sig.as_ref(),
            "name.dmg",
            123,
            "sha256:123"
        ));
        assert_eq!(STANDARD.decode(PUBLIC_KEY.trim()).unwrap().len(), 32);
    }

    #[test]
    fn corrupt_or_partial_payload_never_reaches_the_installer() {
        let pkg = Package {
            url: String::new(),
            version: "0.7.0".into(),
            size: 3,
            digest: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        for value in ["abc", "ab", "abcd", "acb", ""] {
            let mut output = vec![];
            assert_eq!(
                copy_verified(&pkg, value.as_bytes(), &mut output, &AtomicU64::default()).is_ok(),
                value == "abc"
            );
        }
        assert!(allowed_redirect(
            "https://release-assets.githubusercontent.com/asset?signature=abc"
        ));
        for url in [
            "http://objects.githubusercontent.com/asset",
            "https://release-assets.githubusercontent.com.example.org/",
            "https://user@objects.githubusercontent.com/",
            "file:///Volumes/Update",
            "https://objects.githubusercontent.com:9999/",
        ] {
            assert!(!allowed_redirect(url));
        }
    }

    #[test]
    fn failed_launch_restores_original_and_concurrent_replacement_is_untouched() {
        let tmp = Scratch::create(&std::env::temp_dir()).unwrap();
        let installed = tmp.0.join("Daozai.app");
        fs::create_dir(&installed).unwrap();
        let inode = identity(&installed).unwrap();
        for action in ["launch-failed", "changed", "ok"] {
            let staging = Scratch::create(&tmp.0).unwrap();
            let candidate = staging.0.join("岛仔.app");
            fs::create_dir(&candidate).unwrap();
            let fresh = identity(&candidate).unwrap();
            let mut prepared = Prepared {
                staging,
                installed: installed.clone(),
                inode,
            };
            if action == "changed" {
                prepared.inode.1 = 0;
            }
            let result = prepared.install(|file| {
                assert_eq!(file, installed.join(EXECUTABLE));
                assert_ne!(action, "changed");
                assert_eq!(identity(&installed).unwrap(), fresh);
                if action == "launch-failed" {
                    return Err(std::io::Error::other("failure"));
                }
                Ok(())
            });
            assert_eq!(result.is_ok(), action == "ok");
            assert_eq!(
                identity(&installed).unwrap(),
                if action == "ok" { fresh } else { inode }
            );
            assert!(!candidate.exists());
        }
    }

    #[test]
    #[ignore = "使用本次构建的 DMG 和隔离的旧版本样例验证完整安装及启动"]
    fn verified_dmg_replaces_only_an_isolated_app() {
        let home = std::env::var_os("DAOZAI_UPDATE_FIXTURE").expect("fixture directory");
        let home = Path::new(&home);
        let tmp = Scratch::create(home).unwrap();
        let installed = tmp.0.join("岛仔.app");
        assert!(run(Command::new("/usr/bin/ditto")
            .arg(home.join("fixture.app"))
            .arg(&installed)));
        let previous = field(&installed, "CFBundleVersion").unwrap();
        let stage = if std::env::var_os("DAOZAI_USE_PUBLIC_RELEASE").is_some() {
            let pkg = super::super::check(&previous)
                .unwrap()
                .unwrap()
                .package
                .unwrap();
            assert_eq!(pkg.version, CURRENT);
            prepare_at(&pkg, &AtomicU64::default(), &installed, &previous).unwrap()
        } else {
            let metadata: serde_json::Value =
                serde_json::from_slice(&fs::read(home.join("metadata.json")).unwrap()).unwrap();
            let pkg = super::super::release_info(&metadata, &previous)
                .unwrap()
                .unwrap()
                .package
                .unwrap();
            assert_eq!(pkg.version, CURRENT);
            stage_update(&pkg, &installed, &previous, |file| {
                copy_verified(
                    &pkg,
                    fs::File::open(home.join("release.dmg")).unwrap(),
                    file,
                    &AtomicU64::default(),
                )
            })
            .unwrap()
        };
        stage
            .install(|exe| {
                if Command::new("/usr/bin/python3")
                    .arg(home.join("run-smoke.py"))
                    .arg(exe)
                    .status()?
                    .success()
                {
                    Ok(())
                } else {
                    Err(std::io::Error::other("smoke failed"))
                }
            })
            .unwrap();
        assert_eq!(field(&installed, "CFBundleVersion").unwrap(), CURRENT);
    }
}
