//! v0.2 control deck actions: per-app mixer, microphone and push-to-talk,
//! default devices, emergency mute, and ending a process.

use crate::state::AppState;
use dockmo_platform::{audio, processes::Processes};
use serde_json::{json, Value};

fn ok() -> Result<Value, String> {
    Ok(json!({}))
}

fn str_arg<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> {
    a.get(k)
        .and_then(|v| v.as_str())
        .ok_or_else(|| format!("{k} missing"))
}

fn level_arg(a: &Value) -> Result<u8, String> {
    a.get("level")
        .and_then(|v| v.as_u64())
        .map(|l| l.min(100) as u8)
        .ok_or_else(|| "level missing".into())
}

pub fn mixer_set(_: &AppState, a: &Value) -> Result<Value, String> {
    audio::set_app_volume(str_arg(a, "id")?, level_arg(a)?).and_then(|_| ok())
}

pub fn mixer_mute(_: &AppState, a: &Value) -> Result<Value, String> {
    let muted = a
        .get("muted")
        .and_then(|v| v.as_bool())
        .ok_or("muted missing")?;
    audio::set_app_mute(str_arg(a, "id")?, muted).and_then(|_| ok())
}

/// `{muted: bool}` sets, no argument toggles.
pub fn mic_mute(_: &AppState, a: &Value) -> Result<Value, String> {
    let muted = match a.get("muted").and_then(|v| v.as_bool()) {
        Some(m) => m,
        None => !audio::mic().ok_or("no microphone")?.muted,
    };
    audio::set_mic_mute(muted).map(|_| json!({ "muted": muted }))
}

pub fn mic_set(_: &AppState, a: &Value) -> Result<Value, String> {
    audio::set_mic_level(level_arg(a)?).and_then(|_| ok())
}

/// Push-to-talk: `{down: true}` unmutes and remembers this connection;
/// `{down: false}` mutes. If the connection drops while holding, the mic
/// is muted again (see `AppState::remove_conn`).
pub fn mic_ptt(st: &AppState, a: &Value) -> Result<Value, String> {
    let down = a
        .get("down")
        .and_then(|v| v.as_bool())
        .ok_or("down missing")?;
    let device = a.get("_device").and_then(|v| v.as_str()).unwrap_or("");
    let conn = a.get("_conn").and_then(|v| v.as_u64()).unwrap_or(0);
    {
        let mut g = st.lock();
        if down {
            g.ptt = Some((device.to_string(), conn));
        } else if g.ptt.as_ref().is_some_and(|(_, c)| *c == conn) || g.ptt.is_none() {
            g.ptt = None;
        } else {
            // Another phone is holding; leave the mic to it.
            return ok();
        }
    }
    audio::set_mic_mute(!down).and_then(|_| ok())
}

pub fn audio_default(_: &AppState, a: &Value) -> Result<Value, String> {
    let input = a.get("input").and_then(|v| v.as_bool()).unwrap_or(false);
    audio::set_default_device(str_arg(a, "id")?, input).and_then(|_| ok())
}

/// Emergency mute: speakers and mic off. Both are tried even if one fails.
pub fn audio_panic(st: &AppState, _: &Value) -> Result<Value, String> {
    st.lock().ptt = None;
    let out = audio::set_output_mute(true);
    let mic = audio::set_mic_mute(true);
    match (out, mic) {
        (Ok(()), _) | (_, Ok(())) => Ok(
            json!({ "speakers": "muted", "mic": if audio::mic().is_some() { "muted" } else { "none" } }),
        ),
        (Err(a), Err(b)) => Err(format!("{a}; {b}")),
    }
}

/// Ends a process. The phone names it by pid, name and start time (from the
/// process list) and must say the user confirmed on the phone. The device
/// also needs the EndProcess ability, which is asked on the PC.
pub fn process_end(_: &AppState, a: &Value) -> Result<Value, String> {
    end_process(a)
}

fn end_process(a: &Value) -> Result<Value, String> {
    if a.get("confirmed").and_then(|v| v.as_bool()) != Some(true) {
        return Err("not confirmed".into());
    }
    let pid = a
        .get("pid")
        .and_then(|v| v.as_u64())
        .and_then(|p| u32::try_from(p).ok())
        .ok_or("pid missing")?;
    let name = str_arg(a, "name")?;
    let start = a
        .get("start")
        .and_then(|v| v.as_u64())
        .ok_or("start missing")?;
    Processes::new().end(pid, name, start)?;
    tracing::info!("ended process {name} ({pid}) from the phone");
    ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_end_needs_confirmation_and_identity() {
        let me = std::process::id();
        assert_eq!(
            end_process(&json!({"pid": me, "name": "x", "start": 0})),
            Err("not confirmed".into())
        );
        assert_eq!(
            end_process(&json!({"pid": me, "name": "x", "start": 0, "confirmed": true})),
            Err("protected".into())
        );
        assert!(end_process(&json!({"pid": 999999999u64, "confirmed": true})).is_err());
    }
}
