//! Media: now playing, play/pause/next/previous, master volume and mute.
//!
//! - Controls: Linux via MPRIS; macOS by telling Spotify or Music if one is
//!   playing, else the media key, which macOS hands to whatever played last
//!   (a browser tab, for example); Windows via the system media session.
//!   Media keys are the fallback everywhere.
//! - Now playing: Linux via MPRIS (D-Bus); macOS by asking Music and Spotify
//!   with AppleScript; Windows via the system media session.
//! - Volume: Linux via wpctl (PipeWire), pactl (PulseAudio) or amixer (ALSA);
//!   macOS via AppleScript; Windows via the default device's endpoint volume.

#[cfg(any(target_os = "linux", target_os = "macos"))]
use crate::run;
use crate::{input, Result};
use serde::Serialize;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub app: String,
    pub playing: bool,
    pub position_s: Option<f64>,
    pub duration_s: Option<f64>,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Volume {
    /// 0..100
    pub level: u8,
    pub muted: bool,
    /// false when only up/down/mute keys are available.
    pub exact: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaCmd {
    PlayPause,
    Next,
    Prev,
}

/// Error when there is nothing to control; the phone shows its own text.
pub const NOTHING_PLAYING: &str = "nothing is playing";

pub fn command(cmd: MediaCmd) -> Result<()> {
    #[cfg(target_os = "linux")]
    if linux::mpris_command(cmd).is_ok() {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if macos::command(cmd, "playing") {
        return Ok(());
    }
    #[cfg(windows)]
    if crate::win::command(cmd).is_ok() {
        return Ok(());
    }
    // macOS opens Music when a media key arrives and nothing can play.
    #[cfg(target_os = "macos")]
    if macos::key_would_open_music() {
        return Err(NOTHING_PLAYING.into());
    }
    let sent = input::press_combo(match cmd {
        MediaCmd::PlayPause => "media_play_pause",
        MediaCmd::Next => "media_next",
        MediaCmd::Prev => "media_prev",
    });
    // The media key needs the Accessibility permission. Without it, a paused
    // music app can still be told directly.
    #[cfg(target_os = "macos")]
    if sent.is_err() && macos::command(cmd, "paused") {
        return Ok(());
    }
    sent
}

/// Picks the player a command goes to from `(id, state)` pairs: one that is
/// playing, else the one used last (so play resumes what pause stopped), else
/// the first paused one.
#[cfg(any(target_os = "linux", windows, test))]
pub(crate) fn pick_player<'a>(
    players: &'a [(String, PlayState)],
    last: Option<&str>,
) -> Option<&'a str> {
    let find = |want: PlayState| players.iter().filter(move |(_, s)| *s == want);
    find(PlayState::Playing)
        .next()
        .or_else(|| find(PlayState::Paused).find(|(id, _)| Some(id.as_str()) == last))
        .or_else(|| find(PlayState::Paused).next())
        .map(|(id, _)| id.as_str())
}

#[cfg(any(target_os = "linux", windows, test))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PlayState {
    Playing,
    Paused,
    Other,
}

/// The player that was last seen playing or given a command.
#[cfg(any(target_os = "linux", windows))]
pub(crate) static LAST_PLAYER: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// [`pick_player`] with the remembered player, remembering the new pick.
#[cfg(any(target_os = "linux", windows))]
pub(crate) fn pick_and_remember(players: &[(String, PlayState)]) -> Option<String> {
    let mut last = LAST_PLAYER.lock().unwrap_or_else(|e| e.into_inner());
    let id = pick_player(players, last.as_deref())?.to_string();
    *last = Some(id.clone());
    Some(id)
}

pub fn now_playing() -> Option<NowPlaying> {
    #[cfg(target_os = "linux")]
    return linux::now_playing();
    #[cfg(target_os = "macos")]
    return macos::now_playing();
    #[cfg(windows)]
    return crate::win::now_playing();
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    None
}

pub fn volume() -> Option<Volume> {
    #[cfg(target_os = "linux")]
    return linux::volume();
    #[cfg(target_os = "macos")]
    return macos::volume();
    #[cfg(windows)]
    return crate::win::volume();
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    None
}

pub fn set_volume(level: u8) -> Result<()> {
    let level = level.min(100);
    #[cfg(target_os = "linux")]
    return linux::set_volume(level);
    #[cfg(target_os = "macos")]
    return run(
        "osascript",
        &["-e", &format!("set volume output volume {level}")],
    )
    .map(|_| ())
    .ok_or_else(|| "osascript failed".into());
    #[cfg(windows)]
    return crate::win::set_volume(level);
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        let _ = level;
        Err("setting an exact volume is not supported here yet".into())
    }
}

pub fn toggle_mute() -> Result<()> {
    #[cfg(target_os = "linux")]
    if run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"]).is_some()
        || run("pactl", &["set-sink-mute", "@DEFAULT_SINK@", "toggle"]).is_some()
        || run("amixer", &["-q", "sset", "Master", "toggle"]).is_some()
    {
        return Ok(());
    }
    #[cfg(target_os = "macos")]
    if run(
        "osascript",
        &[
            "-e",
            "set volume output muted (not (output muted of (get volume settings)))",
        ],
    )
    .is_some()
    {
        return Ok(());
    }
    #[cfg(windows)]
    if crate::win::toggle_mute().is_ok() {
        return Ok(());
    }
    input::press_combo("volume_mute")
}

pub fn step_volume(up: bool) -> Result<()> {
    if let Some(v) = volume().filter(|v| v.exact) {
        let l = if up {
            v.level.saturating_add(5).min(100)
        } else {
            v.level.saturating_sub(5)
        };
        if set_volume(l).is_ok() {
            return Ok(());
        }
    }
    input::press_combo(if up { "volume_up" } else { "volume_down" })
}

/// Parses `wpctl get-volume` output: "Volume: 0.45 [MUTED]".
pub fn parse_wpctl(s: &str) -> Option<Volume> {
    let v: f32 = s.split_whitespace().nth(1)?.parse().ok()?;
    Some(Volume {
        level: (v * 100.0).round().clamp(0.0, 150.0).min(100.0) as u8,
        muted: s.contains("MUTED"),
        exact: true,
    })
}

/// Parses `pactl get-sink-volume` ("Volume: front-left: 29491 /  45% / ...")
/// plus whether `pactl get-sink-mute` said "yes".
pub fn parse_pactl(vol: &str, muted: bool) -> Option<Volume> {
    let pct: u16 = vol
        .split('/')
        .nth(1)?
        .trim()
        .trim_end_matches('%')
        .trim()
        .parse()
        .ok()?;
    Some(Volume {
        level: pct.min(100) as u8,
        muted,
        exact: true,
    })
}

/// Parses `amixer sget Master`: the first "[45%]" and "[on]"/"[off]".
pub fn parse_amixer(s: &str) -> Option<Volume> {
    let line = s.lines().find(|l| l.contains('%') && l.contains('['))?;
    let pct: u16 = line
        .split('[')
        .find_map(|p| p.split_once("%]").map(|(n, _)| n))?
        .parse()
        .ok()?;
    Some(Volume {
        level: pct.min(100) as u8,
        muted: line.contains("[off]"),
        exact: true,
    })
}

/// Parses AppleScript `get volume settings`:
/// "output volume:44, input volume:50, alert volume:100, output muted:false".
/// "output volume:missing value" means the device has no volume control.
pub fn parse_mac_volume(s: &str) -> Option<Volume> {
    let level = s
        .split("output volume:")
        .nth(1)?
        .split(',')
        .next()?
        .trim()
        .parse::<u16>()
        .ok()?;
    Some(Volume {
        level: level.min(100) as u8,
        muted: s.contains("output muted:true"),
        exact: true,
    })
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::collections::HashMap;
    use zbus::blocking::Connection;
    use zbus::zvariant::OwnedValue;

    const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

    fn players(conn: &Connection) -> Vec<String> {
        let reply = conn.call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "ListNames",
            &(),
        );
        let Ok(reply) = reply else { return Vec::new() };
        let names: Vec<String> = reply.body().deserialize().unwrap_or_default();
        names
            .into_iter()
            .filter(|n| n.starts_with("org.mpris.MediaPlayer2."))
            .collect()
    }

    fn prop(conn: &Connection, dest: &str, name: &str) -> Option<OwnedValue> {
        let r = conn
            .call_method(
                Some(dest),
                "/org/mpris/MediaPlayer2",
                Some("org.freedesktop.DBus.Properties"),
                "Get",
                &(PLAYER, name),
            )
            .ok()?;
        let v: zbus::zvariant::OwnedValue = r.body().deserialize().ok()?;
        Some(v)
    }

    fn status(conn: &Connection, dest: &str) -> String {
        prop(conn, dest, "PlaybackStatus")
            .and_then(|v| String::try_from(v).ok())
            .unwrap_or_default()
    }

    fn active(conn: &Connection) -> Option<String> {
        let ps: Vec<_> = players(conn)
            .into_iter()
            .map(|p| {
                let state = match status(conn, &p).as_str() {
                    "Playing" => PlayState::Playing,
                    "Paused" => PlayState::Paused,
                    _ => PlayState::Other,
                };
                (p, state)
            })
            .collect();
        pick_and_remember(&ps)
    }

    pub fn now_playing() -> Option<NowPlaying> {
        let conn = Connection::session().ok()?;
        let dest = active(&conn)?;
        let meta = prop(&conn, &dest, "Metadata")?;
        let map: HashMap<String, OwnedValue> = HashMap::try_from(meta).ok()?;
        let s = |k: &str| {
            map.get(k)
                .and_then(|v| String::try_from(v.try_clone().ok()?).ok())
                .unwrap_or_default()
        };
        let artist = map
            .get("xesam:artist")
            .and_then(|v| Vec::<String>::try_from(v.try_clone().ok()?).ok())
            .map(|v| v.join(", "))
            .unwrap_or_default();
        let duration_s = map
            .get("mpris:length")
            .and_then(|v| {
                i64::try_from(v.try_clone().ok()?)
                    .ok()
                    .or_else(|| u64::try_from(v.try_clone().ok()?).ok().map(|u| u as i64))
            })
            .map(|us| us as f64 / 1e6);
        let position_s = prop(&conn, &dest, "Position")
            .and_then(|v| i64::try_from(v).ok())
            .map(|us| us as f64 / 1e6);
        Some(NowPlaying {
            title: s("xesam:title"),
            artist,
            album: s("xesam:album"),
            app: dest
                .trim_start_matches("org.mpris.MediaPlayer2.")
                .split('.')
                .next()
                .unwrap_or("")
                .to_string(),
            playing: status(&conn, &dest) == "Playing",
            position_s,
            duration_s,
        })
    }

    pub fn mpris_command(cmd: MediaCmd) -> Result<()> {
        let conn = Connection::session().map_err(|e| e.to_string())?;
        let dest = active(&conn).ok_or("no MPRIS player")?;
        let method = match cmd {
            MediaCmd::PlayPause => "PlayPause",
            MediaCmd::Next => "Next",
            MediaCmd::Prev => "Previous",
        };
        conn.call_method(
            Some(dest.as_str()),
            "/org/mpris/MediaPlayer2",
            Some(PLAYER),
            method,
            &(),
        )
        .map(|_| ())
        .map_err(|e| e.to_string())
    }

    pub fn volume() -> Option<Volume> {
        if let Some(v) =
            run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SINK@"]).and_then(|s| parse_wpctl(&s))
        {
            return Some(v);
        }
        if let Some(vol) = run("pactl", &["get-sink-volume", "@DEFAULT_SINK@"]) {
            let muted = run("pactl", &["get-sink-mute", "@DEFAULT_SINK@"])
                .is_some_and(|m| m.contains("yes"));
            if let Some(v) = parse_pactl(&vol, muted) {
                return Some(v);
            }
        }
        run("amixer", &["sget", "Master"]).and_then(|s| parse_amixer(&s))
    }

    pub fn set_volume(level: u8) -> Result<()> {
        let f = format!("{:.2}", level as f32 / 100.0);
        if run("wpctl", &["set-volume", "@DEFAULT_AUDIO_SINK@", &f]).is_some() {
            return Ok(());
        }
        let pct = format!("{level}%");
        if run("pactl", &["set-sink-volume", "@DEFAULT_SINK@", &pct]).is_some() {
            return Ok(());
        }
        run("amixer", &["-q", "sset", "Master", &pct])
            .map(|_| ())
            .ok_or_else(|| "no wpctl, pactl or amixer".into())
    }
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;

    pub fn volume() -> Option<Volume> {
        parse_mac_volume(&run("osascript", &["-e", "get volume settings"])?)
    }

    /// True if Music is closed and macOS knows no other app to send a media
    /// key to: the key would then open Music. Asks the system's "now playing"
    /// service, which has no public API, so any failure counts as false and
    /// the key is sent as usual.
    pub fn key_would_open_music() -> bool {
        const SCRIPT: &str = r#"
            function run() {
                if (Application("com.apple.Music").running()) return "send";
                $.NSBundle.bundleWithPath("/System/Library/PrivateFrameworks/MediaRemote.framework/").load;
                const request = $.NSClassFromString("MRNowPlayingRequest");
                if (request.isNil()) return "send";
                const path = request.localNowPlayingPlayerPath;
                if (path.isNil() || path.client.isNil()) return "none";
                return path.client.bundleIdentifier.js === "com.apple.Music" ? "none" : "send";
            }"#;
        run("osascript", &["-l", "JavaScript", "-e", SCRIPT]).as_deref() == Some("none")
    }

    /// Tells Spotify or Music, whichever is in `state` ("playing" or
    /// "paused"). False if neither is, so a music app that is merely open
    /// doesn't take commands meant for a browser. Never launches an app.
    /// Needs the one-time Automation consent.
    pub fn command(cmd: MediaCmd, state: &str) -> bool {
        let verb = match cmd {
            MediaCmd::PlayPause => "playpause",
            MediaCmd::Next => "next track",
            MediaCmd::Prev => "previous track",
        };
        ["Spotify", "Music"].iter().any(|app| {
            let script = format!(
                "if application \"{app}\" is running then\n\
                 tell application \"{app}\"\n\
                 if player state is {state} then\n\
                 {verb}\n\
                 return \"ok\"\n\
                 end if\n\
                 end tell\n\
                 end if\n\
                 return \"no\""
            );
            run("osascript", &["-e", &script]).as_deref() == Some("ok")
        })
    }

    pub fn now_playing() -> Option<NowPlaying> {
        for app in ["Spotify", "Music"] {
            // Only ask apps that are running, so we never launch them.
            let script = format!(
                "if application \"{app}\" is running then\n\
                 tell application \"{app}\"\n\
                 if player state is stopped then return \"\"\n\
                 set t to current track\n\
                 return (name of t) & \"\\n\" & (artist of t) & \"\\n\" & (album of t) & \"\\n\" & (player state as string) & \"\\n\" & (player position as string) & \"\\n\" & (duration of t as string)\n\
                 end tell\n\
                 end if\n\
                 return \"\""
            );
            let Some(out) = run("osascript", &["-e", &script]) else {
                continue;
            };
            let parts: Vec<&str> = out.split('\n').collect();
            if parts.len() < 6 {
                continue;
            }
            let mut dur: Option<f64> = parts[5].replace(',', ".").parse().ok();
            if app == "Spotify" {
                dur = dur.map(|ms| ms / 1000.0);
            }
            return Some(NowPlaying {
                title: parts[0].into(),
                artist: parts[1].into(),
                album: parts[2].into(),
                app: app.into(),
                playing: parts[3] == "playing",
                position_s: parts[4].replace(',', ".").parse().ok(),
                duration_s: dur,
            });
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_right_player() {
        use PlayState::*;
        let list = |a, b| vec![("music".to_string(), a), ("browser".to_string(), b)];
        // A paused music app never takes commands from a playing browser.
        assert_eq!(pick_player(&list(Paused, Playing), None), Some("browser"));
        assert_eq!(
            pick_player(&list(Paused, Playing), Some("music")),
            Some("browser")
        );
        // Play resumes what pause stopped.
        assert_eq!(
            pick_player(&list(Paused, Paused), Some("browser")),
            Some("browser")
        );
        assert_eq!(pick_player(&list(Paused, Paused), None), Some("music"));
        assert_eq!(
            pick_player(&list(Paused, Other), Some("browser")),
            Some("music")
        );
        assert_eq!(pick_player(&list(Other, Other), Some("browser")), None);
    }

    #[test]
    fn wpctl() {
        assert_eq!(
            parse_wpctl("Volume: 0.45"),
            Some(Volume {
                level: 45,
                muted: false,
                exact: true
            })
        );
        assert_eq!(
            parse_wpctl("Volume: 1.20 [MUTED]"),
            Some(Volume {
                level: 100,
                muted: true,
                exact: true
            })
        );
        assert_eq!(parse_wpctl("nope"), None);
    }

    #[test]
    fn pactl() {
        let s = "Volume: front-left: 29491 /  45% / -20.81 dB,   front-right: 29491 /  45% / -20.81 dB\n        balance 0.00";
        assert_eq!(parse_pactl(s, true).unwrap().level, 45);
        assert!(parse_pactl(s, true).unwrap().muted);
        assert_eq!(
            parse_pactl("Volume: mono: 98304 / 150% / 10 dB", false)
                .unwrap()
                .level,
            100
        );
        assert_eq!(parse_pactl("nope", false), None);
    }

    #[test]
    fn amixer() {
        let s = "Simple mixer control 'Master',0\n  Capabilities: pvolume pswitch\n  Mono: Playback 40 [63%] [-24.00dB] [off]\n";
        assert_eq!(
            parse_amixer(s),
            Some(Volume {
                level: 63,
                muted: true,
                exact: true
            })
        );
        let s =
            "  Front Left: Playback 65536 [100%] [on]\n  Front Right: Playback 65536 [100%] [on]";
        assert_eq!(parse_amixer(s).unwrap().level, 100);
        assert!(!parse_amixer(s).unwrap().muted);
        assert_eq!(parse_amixer("Simple mixer control"), None);
    }

    #[test]
    fn mac_volume() {
        assert_eq!(
            parse_mac_volume(
                "output volume:44, input volume:50, alert volume:100, output muted:false"
            ),
            Some(Volume {
                level: 44,
                muted: false,
                exact: true
            })
        );
        assert!(
            parse_mac_volume("output volume:0, output muted:true")
                .unwrap()
                .muted
        );
        assert_eq!(
            parse_mac_volume("output volume:missing value, output muted:missing value"),
            None
        );
    }
}
