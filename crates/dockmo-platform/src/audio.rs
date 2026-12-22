//! Audio control beyond master volume: per-app volume, microphone, output and
//! input devices, and level meters.
//!
//! - Linux: PulseAudio or PipeWire through `pactl` (JSON output, pactl 16+)
//!   and `wpctl`; the output meter reads the default monitor with `parec`.
//! - Windows: Core Audio sessions and endpoints (per-app volume and meters,
//!   devices, mic). Switching the default device uses the policy interface
//!   that the Windows sound settings use.
//! - macOS: devices and mic through Core Audio. macOS has no public API for
//!   per-app volume or output meters, so those are reported as unavailable.
//!
//! The meters only compute a peak number from the audio and keep nothing.

#[cfg(target_os = "linux")]
use crate::run;
use crate::Result;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct AppStream {
    /// Backend id: pactl sink-input index on Linux, process id on Windows.
    pub id: String,
    pub name: String,
    pub pid: Option<u32>,
    /// 0..100
    pub level: u8,
    pub muted: bool,
}

#[derive(Serialize, Clone, Copy, Debug, Default, PartialEq)]
pub struct Caps {
    pub per_app: bool,
    pub meters: bool,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Mixer {
    pub caps: Caps,
    pub master: Option<crate::media::Volume>,
    pub apps: Vec<AppStream>,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub default: bool,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Devices {
    pub outputs: Vec<Device>,
    pub inputs: Vec<Device>,
    pub can_switch: bool,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Mic {
    /// 0..100, None when only mute is available.
    pub level: Option<u8>,
    pub muted: bool,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Levels {
    /// Peak 0..1 since the last read.
    pub out: Option<f32>,
    #[serde(rename = "in")]
    pub input: Option<f32>,
    pub apps: BTreeMap<String, f32>,
}

/// Ids come from the phone. They are passed to programs as single arguments
/// (never through a shell), and must not look like an option.
pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 256
        && !id.starts_with('-')
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-:{}#@".contains(c))
}

pub fn mixer() -> Mixer {
    let master = crate::media::volume();
    #[cfg(target_os = "linux")]
    return Mixer {
        caps: Caps {
            per_app: true,
            meters: linux::has_parec(),
        },
        master,
        apps: linux::apps(),
    };
    #[cfg(windows)]
    return Mixer {
        caps: Caps {
            per_app: true,
            meters: true,
        },
        master,
        apps: crate::win_audio::apps(),
    };
    #[cfg(not(any(target_os = "linux", windows)))]
    Mixer {
        caps: Caps::default(),
        master,
        apps: Vec::new(),
    }
}

pub fn set_app_volume(id: &str, level: u8) -> Result<()> {
    if !valid_id(id) {
        return Err("bad id".into());
    }
    let level = level.min(100);
    #[cfg(target_os = "linux")]
    return linux::set_app_volume(id, level);
    #[cfg(windows)]
    return crate::win_audio::set_app(id, Some(level), None);
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = level;
        Err("per-app volume is not available on this system".into())
    }
}

pub fn set_app_mute(id: &str, muted: bool) -> Result<()> {
    if !valid_id(id) {
        return Err("bad id".into());
    }
    #[cfg(target_os = "linux")]
    return linux::set_app_mute(id, muted);
    #[cfg(windows)]
    return crate::win_audio::set_app(id, None, Some(muted));
    #[cfg(not(any(target_os = "linux", windows)))]
    {
        let _ = muted;
        Err("per-app volume is not available on this system".into())
    }
}

pub fn devices() -> Devices {
    #[cfg(target_os = "linux")]
    return linux::devices();
    #[cfg(windows)]
    return crate::win_audio::devices();
    #[cfg(target_os = "macos")]
    return crate::mac_audio::devices();
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    Devices::default()
}

pub fn set_default_device(id: &str, input: bool) -> Result<()> {
    if !valid_id(id) {
        return Err("bad id".into());
    }
    // Only ids we listed ourselves.
    let d = devices();
    let list = if input { &d.inputs } else { &d.outputs };
    if !list.iter().any(|x| x.id == id) {
        return Err("unknown device".into());
    }
    #[cfg(target_os = "linux")]
    return linux::set_default(id, input);
    #[cfg(windows)]
    return crate::win_audio::set_default(id);
    #[cfg(target_os = "macos")]
    return crate::mac_audio::set_default(id, input);
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    Err("not available".into())
}

pub fn mic() -> Option<Mic> {
    #[cfg(target_os = "linux")]
    return linux::mic();
    #[cfg(windows)]
    return crate::win_audio::mic();
    #[cfg(target_os = "macos")]
    return crate::mac_audio::mic();
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    None
}

pub fn set_mic_mute(muted: bool) -> Result<()> {
    #[cfg(target_os = "linux")]
    return linux::set_mic_mute(muted);
    #[cfg(windows)]
    return crate::win_audio::set_mic(None, Some(muted));
    #[cfg(target_os = "macos")]
    return crate::mac_audio::set_mic(None, Some(muted));
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    {
        let _ = muted;
        Err("not available".into())
    }
}

pub fn set_mic_level(level: u8) -> Result<()> {
    let level = level.min(100);
    #[cfg(target_os = "linux")]
    return linux::set_mic_level(level);
    #[cfg(windows)]
    return crate::win_audio::set_mic(Some(level), None);
    #[cfg(target_os = "macos")]
    return crate::mac_audio::set_mic(Some(level), None);
    #[cfg(not(any(target_os = "linux", windows, target_os = "macos")))]
    {
        let _ = level;
        Err("not available".into())
    }
}

/// Mutes (or unmutes) the default output, without toggling.
pub fn set_output_mute(muted: bool) -> Result<()> {
    match crate::media::volume() {
        Some(v) if v.muted == muted => Ok(()),
        Some(_) => crate::media::toggle_mute(),
        None if muted => crate::media::toggle_mute(),
        None => Ok(()),
    }
}

/// Level meter. Create it while someone watches the meters and drop it when
/// nobody does; on Linux it runs a `parec` reader while alive.
pub struct Meter {
    #[cfg(target_os = "linux")]
    inner: Option<linux::Parec>,
}

impl Meter {
    pub fn new() -> Self {
        Self {
            #[cfg(target_os = "linux")]
            inner: linux::Parec::start(),
        }
    }

    pub fn read(&mut self) -> Levels {
        #[cfg(target_os = "linux")]
        return Levels {
            out: self.inner.as_ref().map(|p| p.take_peak()),
            input: None,
            apps: BTreeMap::new(),
        };
        #[cfg(windows)]
        return crate::win_audio::levels();
        #[cfg(not(any(target_os = "linux", windows)))]
        Levels::default()
    }
}

impl Default for Meter {
    fn default() -> Self {
        Self::new()
    }
}

/// Parses `pactl -f json list sink-inputs`.
pub fn parse_sink_inputs(json: &str) -> Vec<AppStream> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let Some(arr) = v.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|s| {
            let id = s.get("index")?.as_u64()?.to_string();
            let props = s.get("properties");
            let prop = |k: &str| {
                props
                    .and_then(|p| p.get(k))
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string()
            };
            let mut name = prop("application.name");
            if name.is_empty() {
                name = prop("application.process.binary");
            }
            if name.is_empty() {
                name = prop("media.name");
            }
            let pid = prop("application.process.id").parse().ok();
            Some(AppStream {
                id,
                name,
                pid,
                level: first_percent(s.get("volume")?).unwrap_or(100),
                muted: s.get("mute").and_then(|m| m.as_bool()).unwrap_or(false),
            })
        })
        .collect()
}

/// Parses `pactl -f json list sinks` (or sources) into devices.
pub fn parse_devices(json: &str, default: &str, skip_monitors: bool) -> Vec<Device> {
    let v: serde_json::Value = serde_json::from_str(json).unwrap_or_default();
    let Some(arr) = v.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|s| {
            let id = s.get("name")?.as_str()?.to_string();
            if skip_monitors && id.ends_with(".monitor") {
                return None;
            }
            let name = s
                .get("description")
                .and_then(|d| d.as_str())
                .unwrap_or(&id)
                .to_string();
            Some(Device {
                default: id == default,
                id,
                name,
            })
        })
        .collect()
}

/// Volume of the first channel, e.g. {"front-left":{"value_percent":"45%"}}.
fn first_percent(vol: &serde_json::Value) -> Option<u8> {
    let ch = vol.as_object()?.values().next()?;
    let p: u32 = ch
        .get("value_percent")?
        .as_str()?
        .trim()
        .trim_end_matches('%')
        .parse()
        .ok()?;
    Some(p.min(100) as u8)
}

/// Peak of signed 16-bit little-endian samples, 0..1.
pub fn peak_s16le(buf: &[u8]) -> f32 {
    buf.chunks_exact(2)
        .map(|b| (i16::from_le_bytes([b[0], b[1]]) as i32).unsigned_abs())
        .max()
        .map(|m| (m as f32 / 32768.0).min(1.0))
        .unwrap_or(0.0)
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use std::io::Read;
    use std::process::{Child, Command, Stdio};
    use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
    use std::sync::Arc;

    pub fn apps() -> Vec<AppStream> {
        run("pactl", &["-f", "json", "list", "sink-inputs"])
            .map(|s| parse_sink_inputs(&s))
            .unwrap_or_default()
    }

    pub fn set_app_volume(id: &str, level: u8) -> Result<()> {
        run(
            "pactl",
            &["set-sink-input-volume", id, &format!("{level}%")],
        )
        .map(|_| ())
        .ok_or_else(|| "pactl failed".into())
    }

    pub fn set_app_mute(id: &str, muted: bool) -> Result<()> {
        run(
            "pactl",
            &["set-sink-input-mute", id, if muted { "1" } else { "0" }],
        )
        .map(|_| ())
        .ok_or_else(|| "pactl failed".into())
    }

    pub fn devices() -> Devices {
        let ds = run("pactl", &["get-default-sink"]).unwrap_or_default();
        let dsrc = run("pactl", &["get-default-source"]).unwrap_or_default();
        let outputs = run("pactl", &["-f", "json", "list", "sinks"])
            .map(|s| parse_devices(&s, &ds, false))
            .unwrap_or_default();
        let inputs = run("pactl", &["-f", "json", "list", "sources"])
            .map(|s| parse_devices(&s, &dsrc, true))
            .unwrap_or_default();
        Devices {
            can_switch: !outputs.is_empty() || !inputs.is_empty(),
            outputs,
            inputs,
        }
    }

    pub fn set_default(id: &str, input: bool) -> Result<()> {
        let cmd = if input {
            "set-default-source"
        } else {
            "set-default-sink"
        };
        run("pactl", &[cmd, id])
            .map(|_| ())
            .ok_or_else(|| "pactl failed".into())
    }

    pub fn mic() -> Option<Mic> {
        if let Some(v) = run("wpctl", &["get-volume", "@DEFAULT_AUDIO_SOURCE@"])
            .and_then(|s| crate::media::parse_wpctl(&s))
        {
            return Some(Mic {
                level: Some(v.level),
                muted: v.muted,
            });
        }
        let vol = run("pactl", &["get-source-volume", "@DEFAULT_SOURCE@"])?;
        let level = vol
            .split('/')
            .nth(1)
            .and_then(|p| p.trim().trim_end_matches('%').trim().parse::<u32>().ok())
            .map(|p| p.min(100) as u8);
        let muted = run("pactl", &["get-source-mute", "@DEFAULT_SOURCE@"])
            .is_some_and(|m| m.contains("yes"));
        Some(Mic { level, muted })
    }

    pub fn set_mic_mute(muted: bool) -> Result<()> {
        let m = if muted { "1" } else { "0" };
        if run("wpctl", &["set-mute", "@DEFAULT_AUDIO_SOURCE@", m]).is_some()
            || run("pactl", &["set-source-mute", "@DEFAULT_SOURCE@", m]).is_some()
        {
            return Ok(());
        }
        Err("no wpctl or pactl".into())
    }

    pub fn set_mic_level(level: u8) -> Result<()> {
        let f = format!("{:.2}", level as f32 / 100.0);
        if run("wpctl", &["set-volume", "@DEFAULT_AUDIO_SOURCE@", &f]).is_some()
            || run(
                "pactl",
                &[
                    "set-source-volume",
                    "@DEFAULT_SOURCE@",
                    &format!("{level}%"),
                ],
            )
            .is_some()
        {
            return Ok(());
        }
        Err("no wpctl or pactl".into())
    }

    pub fn has_parec() -> bool {
        Command::new("parec")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }

    /// Reads the default output's monitor at a low rate and keeps the peak.
    pub struct Parec {
        child: Child,
        peak: Arc<AtomicU32>,
        stop: Arc<AtomicBool>,
    }

    impl Parec {
        pub fn start() -> Option<Self> {
            let mut child = Command::new("parec")
                .args([
                    "--device=@DEFAULT_MONITOR@",
                    "--format=s16le",
                    "--rate=8000",
                    "--channels=1",
                    "--latency-msec=50",
                    "--client-name=Dockmo",
                    "--stream-name=Dockmo level meter",
                ])
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()?;
            let mut out = child.stdout.take()?;
            let peak = Arc::new(AtomicU32::new(0));
            let stop = Arc::new(AtomicBool::new(false));
            let (p, s) = (peak.clone(), stop.clone());
            std::thread::spawn(move || {
                let mut buf = [0u8; 800];
                while !s.load(Ordering::Relaxed) {
                    match out.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => {
                            let v = peak_s16le(&buf[..n & !1]);
                            let cur = f32::from_bits(p.load(Ordering::Relaxed));
                            if v > cur {
                                p.store(v.to_bits(), Ordering::Relaxed);
                            }
                        }
                    }
                }
            });
            Some(Self { child, peak, stop })
        }

        pub fn take_peak(&self) -> f32 {
            f32::from_bits(self.peak.swap(0, Ordering::Relaxed))
        }
    }

    impl Drop for Parec {
        fn drop(&mut self) {
            self.stop.store(true, Ordering::Relaxed);
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids() {
        assert!(valid_id("42"));
        assert!(valid_id("alsa_output.pci-0000_00_1f.3.analog-stereo"));
        assert!(valid_id("{0.0.0.00000000}.{a1b2}"));
        assert!(!valid_id("-h"));
        assert!(!valid_id("a b"));
        assert!(!valid_id("a;rm"));
        assert!(!valid_id(""));
    }

    #[test]
    fn sink_inputs() {
        let j = r#"[{"index":57,"mute":false,"volume":{"front-left":{"value":32768,"value_percent":"50%","db":"-18 dB"},"front-right":{"value_percent":"50%"}},"properties":{"application.name":"Firefox","application.process.id":"1234"}},
                   {"index":60,"mute":true,"volume":{"mono":{"value_percent":"130%"}},"properties":{"media.name":"beep"}}]"#;
        let v = parse_sink_inputs(j);
        assert_eq!(v.len(), 2);
        assert_eq!(
            v[0],
            AppStream {
                id: "57".into(),
                name: "Firefox".into(),
                pid: Some(1234),
                level: 50,
                muted: false
            }
        );
        assert_eq!(v[1].name, "beep");
        assert_eq!(v[1].level, 100);
        assert!(v[1].muted);
        assert!(parse_sink_inputs("not json").is_empty());
    }

    #[test]
    fn devices_parse() {
        let j = r#"[{"name":"a.monitor","description":"Monitor"},{"name":"mic1","description":"USB Mic"}]"#;
        let d = parse_devices(j, "mic1", true);
        assert_eq!(
            d,
            vec![Device {
                id: "mic1".into(),
                name: "USB Mic".into(),
                default: true
            }]
        );
        assert_eq!(parse_devices(j, "", false).len(), 2);
    }

    #[test]
    fn peaks() {
        assert_eq!(peak_s16le(&[]), 0.0);
        let s: Vec<u8> = [0i16, -16384, 8000]
            .iter()
            .flat_map(|x| x.to_le_bytes())
            .collect();
        assert!((peak_s16le(&s) - 0.5).abs() < 1e-3);
        assert_eq!(peak_s16le(&i16::MIN.to_le_bytes()), 1.0);
    }
}
