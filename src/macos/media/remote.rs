//! 向系统「正在播放」查询音乐客户端。只处理支持的音乐应用，避免把浏览器或视频标题发送到歌词服务。
use super::{Raw, MUSIC, SPOTIFY};
use std::{
    path::Path,
    process::{Command, Stdio},
};

const PLAYERS: &[(&str, &str)] = &[
    ("com.netease.163music", "cloudmusic"),
    ("com.tencent.QQMusicMac", "QQMusic"),
    ("com.kugou.KuGouMusic", "KuGouMusic"),
    ("com.kugou.mac", "KuGouMusic"),
    ("com.tidal.desktop", "TIDAL"),
    ("com.foobar2000.mac", "foobar2000"),
    ("com.apple.Music", MUSIC),
    ("com.spotify.client", SPOTIFY),
];

pub(super) fn supported(source: &str) -> bool {
    PLAYERS
        .iter()
        .any(|&(_, name)| name == source && !matches!(name, MUSIC | SPOTIFY))
}

fn adapter(contents: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let script = contents.join("Resources/mediaremote-adapter.pl");
    let framework = contents.join("Frameworks/MediaRemoteAdapter.framework");
    if !script.is_file() || !framework.join("MediaRemoteAdapter").is_file() {
        return None;
    }
    let output = Command::new("/usr/bin/perl")
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .arg(script)
        .arg(framework)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    (output.status.success() && output.stdout.len() <= 256 * 1024).then_some(output.stdout)
}

fn invoke(args: &[&str]) -> Option<Vec<u8>> {
    let path = std::env::current_exe().ok()?;
    let contents = path.parent()?.parent()?;
    if !path.ends_with("Contents/MacOS/daozai") {
        return None;
    }
    adapter(contents, args)
}

fn parse(value: &serde_json::Value) -> Option<Raw> {
    let text = |field: &str| value[field].as_str().unwrap_or_default().trim();
    let source = PLAYERS
        .iter()
        .find(|(id, _)| {
            [
                text("bundleIdentifier"),
                text("parentApplicationBundleIdentifier"),
            ]
            .contains(id)
        })?
        .1;
    if value["isAdvertisement"] == true || text("mediaType").to_ascii_lowercase().contains("video")
    {
        return None;
    }
    let mut title = text("title");
    let mut artist = text("artist");
    if artist.is_empty() && matches!(source, "cloudmusic" | "QQMusic") {
        if let Some((song, singer)) = title.rsplit_once(" - ") {
            title = song.trim();
            artist = singer.trim();
        }
    }
    if title.is_empty() || title.len() > 2048 || artist.len() > 2048 {
        return None;
    }
    let seconds = |name: &str| {
        value[name]
            .as_f64()
            .filter(|v| v.is_finite() && *v >= 0.0 && *v < 86400.)
    };
    let duration = seconds("duration").unwrap_or_default();
    let playing = value["playing"].as_bool()?;
    let reported = seconds("elapsedTime");
    let estimated = seconds("elapsedTimeNow");
    let mut position = if playing {
        estimated.or(reported)
    } else {
        reported.or(estimated)
    }
    .unwrap_or_default();
    if duration > 0. {
        position = position.min(duration);
    }
    // 系统的 uniqueIdentifier 和普通 UUID 并非网易云曲目编号。
    let song_id = (source == "cloudmusic")
        .then(|| {
            let id = text("contentItemIdentifier");
            let id = id
                .strip_prefix("orpheus://song/")
                .or_else(|| id.strip_prefix("https://music.163.com/song?id="))?;
            id.parse::<u64>().ok().filter(|n| *n > 0)
        })
        .flatten();
    Some(Raw {
        title: title.into(),
        artist: artist.into(),
        album: text("album").into(),
        source,
        playing,
        position,
        duration,
        volume: None,
        song_id,
    })
}

fn active() -> Option<Raw> {
    parse(&serde_json::from_slice(&invoke(&["get", "--now", "--no-artwork"])?).ok()?)
}

fn by_id(id: &str) -> Option<Raw> {
    let bytes = invoke(&["get", "--now", "--no-artwork", &format!("--bundle-id={id}")])?;
    let list: Vec<serde_json::Value> = serde_json::from_slice(&bytes).ok()?;
    list.iter().filter_map(parse).max_by_key(|r| r.playing)
}

pub(super) fn current(native: Option<Raw>) -> Option<Raw> {
    if native.as_ref().is_some_and(|n| n.playing) {
        return native;
    }
    let running: Vec<_> = PLAYERS
        .iter()
        .copied()
        .filter(|(id, source)| {
            native.as_ref().is_none_or(|n| n.source != *source) && super::running_id(id)
        })
        .collect();
    if running.is_empty() {
        return native;
    }
    let mut fallback = native;
    let mut missing = false;
    for (id, _) in running {
        if let Some(track) = by_id(id) {
            if track.playing {
                return Some(track);
            }
            fallback.get_or_insert(track);
        } else {
            missing = true;
        }
    }
    // 旧系统可能只支持全局会话。暂停中的音乐或 Spotify 不能遮住正在播放的网易云。
    if missing {
        if let Some(track) = active() {
            if track.playing || fallback.is_none() {
                return Some(track);
            }
        }
    }
    fallback
}

pub(super) fn command(source: &str, action: &str, value: &str) -> bool {
    // 只向当前目标发送指令，防止切到其他播放器后操作到无关媒体。
    supported(source)
        && active().is_some_and(|track| track.source == source)
        && invoke(&[action, value]).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn music_metadata_keeps_seconds_and_ignores_unrelated_sessions() {
        let mut v = json!({"bundleIdentifier":"com.netease.163music","title":"Test","artist":"Artist",
            "playing":true,"duration":235.9,"elapsedTime":21.5,"elapsedTimeNow":46.3,
            "contentItemIdentifier":"c18729d7-ad56-4c12-8384-c0f6c0c61144"});
        for (id, source) in PLAYERS {
            v["bundleIdentifier"] = json!(id);
            let raw = parse(&v).unwrap();
            assert_eq!(
                (raw.source, raw.position, raw.duration, raw.song_id),
                (*source, 46.3, 235.9, None)
            );
        }
        v["bundleIdentifier"] = json!("com.apple.Safari");
        assert!(parse(&v).is_none());
        v["parentApplicationBundleIdentifier"] = json!("com.netease.163music");
        v["playing"] = false.into();
        v["contentItemIdentifier"] = json!("orpheus://song/4321");
        let raw = parse(&v).unwrap();
        assert_eq!(
            (raw.source, raw.position, raw.song_id),
            ("cloudmusic", 21.5, Some(4321))
        );
        v["isAdvertisement"] = true.into();
        assert!(parse(&v).is_none());
    }

    #[test]
    fn qq_music_reports_combined_titles_and_late_artist() {
        let v = json!({"bundleIdentifier":"com.tencent.QQMusicMac","title":"Test - Artist","playing":true,"elapsedTime":-1});
        let raw = parse(&v).unwrap();
        assert_eq!(
            ("QQMusic", "Test", "Artist", 0.),
            (
                raw.source,
                raw.title.as_str(),
                raw.artist.as_str(),
                raw.position
            )
        );
    }

    #[test]
    #[ignore = "使用本机已运行的网易云播放器检查打包的读取组件，不输出曲目内容"]
    fn live_netease_metadata() {
        let dir = std::env::var_os("DAOZAI_TEST_CONTENTS").unwrap();
        let read = || {
            let bytes = adapter(
                Path::new(&dir),
                &[
                    "get",
                    "--now",
                    "--no-artwork",
                    "--bundle-id=com.netease.163music",
                ],
            )
            .unwrap();
            let list: Vec<serde_json::Value> = serde_json::from_slice(&bytes).unwrap();
            list.iter()
                .filter_map(parse)
                .max_by_key(|r| r.playing)
                .unwrap()
        };
        let a = read();
        assert_eq!(a.source, "cloudmusic");
        assert!(!a.artist.is_empty() && a.duration > 0.);
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let b = read();
        if a.playing && b.playing && a.title == b.title {
            assert!(b.position > a.position);
            println!("NetEase playback clock advanced");
        } else {
            println!("NetEase metadata available, no continuous playback");
        }
    }
}
