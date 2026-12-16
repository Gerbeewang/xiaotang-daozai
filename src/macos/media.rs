//! macOS 的媒体会话：读取正在播放的曲目，并控制播放。
//!
//! macOS 没有 Windows 的 SMTC；这里用 AppleScript 问 Music 和 Spotify。
//! 首次使用时系统会询问「允许访问」，拒绝后读不到播放信息，其余功能不受影响。

use std::time::{Duration, Instant};

/// 一次查询的原始结果。
pub struct Raw {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub source: &'static str,
    pub playing: bool,
    pub position: f64,
    pub duration: f64,
}

/// 支持的播放器。顺序即优先级。
const PLAYERS: [&str; 2] = ["Music", "Spotify"];

/// 读一次正在播放的曲目；没有任何播放器在播时返回 None。
pub fn now_playing() -> Option<Raw> {
    // 先看哪个播放器在运行，避免对没开的应用发脚本（会被系统当成启动应用）。
    let running = running_players();
    for name in PLAYERS {
        if !running.iter().any(|player| player == name) {
            continue;
        }
        if let Some(raw) = query_player(name) {
            return Some(raw);
        }
    }
    None
}

fn running_players() -> Vec<String> {
    let output = std::process::Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg("tell application \"System Events\" to return name of every process whose background only is false")
        .output();
    let Ok(output) = output else { return Vec::new() };
    if !output.status.success() {
        return Vec::new();
    }
    String::from_utf8_lossy(&output.stdout)
        .split(',')
        .map(|name| name.trim().to_string())
        .filter(|name| PLAYERS.contains(&name.as_str()))
        .collect()
}

fn query_player(name: &str) -> Option<Raw> {
    // 字段之间用竖线分隔；AppleScript 的列表在遇到空值时会报错，所以逐项兜底。
    let script = format!(
        "tell application \"{name}\"\n\
         \tif player state is stopped then return \"\"\n\
         \tset t to current track\n\
         \tset p to (name of t)\n\
         \tset a to (artist of t)\n\
         \tset al to (album of t)\n\
         \tset s to (player state as text)\n\
         \tset pos to (player position as text)\n\
         \tset d to (duration of t as text)\n\
         \treturn p & \"|\" & a & \"|\" & al & \"|\" & s & \"|\" & pos & \"|\" & d\n\
         end tell"
    );
    let output = run_script(&script)?;
    let text = output.trim();
    if text.is_empty() {
        return None;
    }
    let mut parts = text.splitn(6, '|');
    let title = parts.next()?.trim().to_string();
    if title.is_empty() {
        return None;
    }
    let artist = parts.next().unwrap_or_default().trim().to_string();
    let album = parts.next().unwrap_or_default().trim().to_string();
    let state = parts.next().unwrap_or_default().trim().to_ascii_lowercase();
    let position = parts.next().unwrap_or_default().trim().parse::<f64>().unwrap_or(0.0);
    let duration = parts.next().unwrap_or_default().trim().parse::<f64>().unwrap_or(0.0);
    Some(Raw {
        title,
        artist,
        album,
        source: if name == "Music" { "com.apple.Music" } else { "Spotify" },
        playing: state == "playing",
        position,
        duration,
    })
}

/// 读当前曲目的封面图片字节；读不到时返回 None。
pub fn artwork_bytes(source: &str) -> Option<Vec<u8>> {
    if source != "com.apple.Music" {
        // Spotify 的封面要经 Web API 取，需要凭据；暂不实现。
        return None;
    }
    let path = std::env::temp_dir().join(format!("daozai-artwork-{}.png", std::process::id()));
    let _ = std::fs::remove_file(&path);
    let script = format!(
        "tell application \"Music\"\n\
         \tset t to current track\n\
         \tif (count of artworks of t) is 0 then return \"none\"\n\
         \tset d to data of artwork 1 of t\n\
         \tset f to open for access POSIX file \"{}\" with write permission\n\
         \twrite d to f\n\
         \tclose access f\n\
         \treturn \"ok\"\n\
         end tell",
        path.to_string_lossy()
    );
    let result = run_script(&script)?;
    if result.trim() != "ok" {
        return None;
    }
    let bytes = std::fs::read(&path).ok();
    let _ = std::fs::remove_file(&path);
    bytes.filter(|bytes| !bytes.is_empty() && bytes.len() <= 8 * 1024 * 1024)
}

// ---------------------------------------------------------------- 控制

/// 播放 / 暂停。
pub fn toggle(source: &str) -> bool {
    player_script(source, "playpause")
}

/// 下一首。
pub fn next(source: &str) -> bool {
    player_script(source, "next track")
}

/// 上一首。
pub fn previous(source: &str) -> bool {
    player_script(source, "previous track")
}

/// 跳到第几秒。返回是否已发出指令（实际位置由下一轮采样确认）。
pub fn seek(source: &str, seconds: f64) -> bool {
    let name = player_name(source);
    let seconds = seconds.max(0.0);
    run_script(&format!(
        "tell application \"{name}\" to set player position to {seconds}"
    ))
    .is_some()
}

fn player_script(source: &str, command: &str) -> bool {
    let name = player_name(source);
    run_script(&format!("tell application \"{name}\" to {command}")).is_some()
}

fn player_name(source: &str) -> &'static str {
    if source.eq_ignore_ascii_case("Spotify") {
        "Spotify"
    } else {
        "Music"
    }
}

/// 跑一段 AppleScript，返回标准输出。失败（未授权、未安装）时返回 None。
fn run_script(script: &str) -> Option<String> {
    let output = std::process::Command::new("/usr/bin/osascript")
        .arg("-e")
        .arg(script)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// 采样时刻；让调用方统一用同一个时钟。
pub fn now() -> Instant {
    Instant::now()
}

/// 采样间隔上限，避免频繁拉起脚本。
pub const MIN_INTERVAL: Duration = Duration::from_millis(250);
