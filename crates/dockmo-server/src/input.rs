//! Trackpad, keyboard and dictation typing from the phone.
//!
//! Every input action is queued, in arrival order, to one worker thread that
//! owns the OS input. Order matters (button down, moves, button up), so these
//! actions are not run on the blocking pool like other actions; the handler
//! only queues and returns. Consecutive moves and scrolls are merged so a fast
//! trackpad doesn't build a backlog. Buttons and keys that stay pressed with
//! no input for a few seconds, or when the phone disconnects, are released.
//!
//! The phone sends `req: 0` for streamed events (moves, scrolls) and gets no
//! reply unless something failed. OS errors (e.g. no Accessibility permission
//! on macOS) are reported on the next action.

use crate::state::AppState;
use dockmo_platform::input::{self, Direction};
use serde_json::{json, Value};
use std::collections::{HashSet, VecDeque};
use std::sync::mpsc::{sync_channel, RecvTimeoutError, SyncSender, TrySendError};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Longest text typed in one action.
pub const MAX_TEXT: usize = 1000;
/// Queue length; past this, events are dropped and the phone told "busy".
const QUEUE: usize = 256;
/// Pressed buttons/keys are released after this long without input.
const STUCK_AFTER: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, PartialEq)]
pub enum Ev {
    Move(i32, i32),
    Scroll(i32, i32),
    Button(String, bool),
    Click(String, u8),
    Combo(String),
    Text(String),
    ReleaseAll,
}

static TX: OnceLock<SyncSender<Ev>> = OnceLock::new();
static LAST_ERROR: Mutex<Option<String>> = Mutex::new(None);

fn queue() -> &'static SyncSender<Ev> {
    TX.get_or_init(|| {
        let (tx, rx) = sync_channel::<Ev>(QUEUE);
        std::thread::Builder::new()
            .name("dockmo-input".into())
            .spawn(move || worker(rx))
            .expect("spawn input thread");
        tx
    })
}

fn worker(rx: std::sync::mpsc::Receiver<Ev>) {
    let mut held_buttons: HashSet<String> = HashSet::new();
    let mut last = Instant::now();
    let mut buf: VecDeque<Ev> = VecDeque::new();
    loop {
        match rx.recv_timeout(Duration::from_millis(500)) {
            Ok(ev) => {
                buf.push_back(ev);
                while let Ok(ev) = rx.try_recv() {
                    buf.push_back(ev);
                }
                last = Instant::now();
            }
            Err(RecvTimeoutError::Timeout) => {
                if !held_buttons.is_empty() && last.elapsed() >= STUCK_AFTER {
                    buf.push_back(Ev::ReleaseAll);
                }
            }
            Err(RecvTimeoutError::Disconnected) => return,
        }
        for ev in merge(buf.drain(..)) {
            let r = apply(&ev, &mut held_buttons);
            if let Err(e) = r {
                tracing::warn!("input failed: {e}");
                *LAST_ERROR.lock().unwrap_or_else(|p| p.into_inner()) = Some(e);
            }
        }
    }
}

/// Merges runs of moves and runs of scrolls.
pub fn merge(evs: impl Iterator<Item = Ev>) -> Vec<Ev> {
    let mut out: Vec<Ev> = Vec::new();
    for ev in evs {
        match (out.last_mut(), &ev) {
            (Some(Ev::Move(x, y)), Ev::Move(dx, dy)) => {
                *x = x.saturating_add(*dx);
                *y = y.saturating_add(*dy);
            }
            (Some(Ev::Scroll(x, y)), Ev::Scroll(dx, dy)) => {
                *x = x.saturating_add(*dx);
                *y = y.saturating_add(*dy);
            }
            _ => out.push(ev),
        }
    }
    out
}

fn apply(ev: &Ev, held: &mut HashSet<String>) -> Result<(), String> {
    match ev {
        Ev::Move(dx, dy) => input::move_rel(*dx, *dy),
        Ev::Scroll(dx, dy) => input::scroll(*dx, *dy),
        Ev::Button(b, down) => {
            if *down {
                held.insert(b.clone());
            } else {
                held.remove(b);
            }
            input::button(
                b,
                if *down {
                    Direction::Press
                } else {
                    Direction::Release
                },
            )
        }
        Ev::Click(b, n) => {
            for _ in 0..*n {
                input::button(b, Direction::Click)?;
            }
            Ok(())
        }
        Ev::Combo(c) => input::press_combo(c),
        Ev::Text(t) => input::type_text(t),
        Ev::ReleaseAll => {
            for b in held.drain() {
                let _ = input::button(&b, Direction::Release);
            }
            Ok(())
        }
    }
}

fn push(ev: Ev) -> Result<Value, String> {
    if let Some(e) = LAST_ERROR.lock().unwrap_or_else(|p| p.into_inner()).take() {
        return Err(e);
    }
    match queue().try_send(ev) {
        Ok(()) => Ok(json!({})),
        Err(TrySendError::Full(_)) => Err("busy".into()),
        Err(TrySendError::Disconnected(_)) => Err("input unavailable".into()),
    }
}

/// Releases held buttons (phone disconnected).
pub fn release_all() {
    if let Some(tx) = TX.get() {
        let _ = tx.try_send(Ev::ReleaseAll);
    }
}

fn int(a: &Value, k: &str) -> i32 {
    a.get(k)
        .and_then(|v| v.as_f64())
        .filter(|v| v.is_finite())
        .map(|v| {
            v.round()
                .clamp(-(input::MAX_STEP as f64), input::MAX_STEP as f64) as i32
        })
        .unwrap_or(0)
}

fn button_arg(a: &Value) -> Result<String, String> {
    let b = a.get("button").and_then(|v| v.as_str()).unwrap_or("left");
    input::parse_button(b).ok_or("bad button")?;
    Ok(b.to_string())
}

fn text_arg(a: &Value) -> Result<String, String> {
    let t = a
        .get("text")
        .and_then(|v| v.as_str())
        .ok_or("text missing")?;
    if t.chars().count() > MAX_TEXT {
        return Err("text too long".into());
    }
    // Drop control characters other than newline and tab.
    Ok(t.chars()
        .filter(|c| !c.is_control() || *c == '\n' || *c == '\t')
        .collect())
}

// ---- handlers ----

/// First touch on a trackpad/keyboard: asks for approval if needed and tells
/// the phone about desktop limits.
pub fn check(_: &AppState, _: &Value) -> Result<Value, String> {
    Ok(json!({ "note": input::session_note() }))
}

pub fn mouse_move(_: &AppState, a: &Value) -> Result<Value, String> {
    push(Ev::Move(int(a, "dx"), int(a, "dy")))
}

pub fn mouse_scroll(_: &AppState, a: &Value) -> Result<Value, String> {
    let (dx, dy) = (int(a, "dx").clamp(-50, 50), int(a, "dy").clamp(-50, 50));
    push(Ev::Scroll(dx, dy))
}

pub fn mouse_button(_: &AppState, a: &Value) -> Result<Value, String> {
    let down = a
        .get("down")
        .and_then(|v| v.as_bool())
        .ok_or("down missing")?;
    push(Ev::Button(button_arg(a)?, down))
}

pub fn mouse_click(_: &AppState, a: &Value) -> Result<Value, String> {
    let n = a
        .get("count")
        .and_then(|v| v.as_u64())
        .unwrap_or(1)
        .clamp(1, 3) as u8;
    push(Ev::Click(button_arg(a)?, n))
}

pub fn key(_: &AppState, a: &Value) -> Result<Value, String> {
    let c = a
        .get("combo")
        .and_then(|v| v.as_str())
        .ok_or("combo missing")?;
    input::parse_combo(c).ok_or("unknown key")?;
    push(Ev::Combo(c.to_string()))
}

pub fn text(_: &AppState, a: &Value) -> Result<Value, String> {
    push(Ev::Text(text_arg(a)?))
}

/// Keys a dictation box may send besides text.
const DICTATION_KEYS: &[&str] = &["backspace", "enter", "space", "tab"];

pub fn dictation_text(st: &AppState, a: &Value) -> Result<Value, String> {
    text(st, a)
}

pub fn dictation_key(_: &AppState, a: &Value) -> Result<Value, String> {
    let k = a.get("key").and_then(|v| v.as_str()).ok_or("key missing")?;
    if !DICTATION_KEYS.contains(&k) {
        return Err("key not allowed".into());
    }
    push(Ev::Combo(k.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_runs() {
        let evs = vec![
            Ev::Move(1, 2),
            Ev::Move(3, 4),
            Ev::Button("left".into(), true),
            Ev::Move(5, 5),
            Ev::Scroll(0, 1),
            Ev::Scroll(0, 2),
            Ev::Button("left".into(), false),
        ];
        assert_eq!(
            merge(evs.into_iter()),
            vec![
                Ev::Move(4, 6),
                Ev::Button("left".into(), true),
                Ev::Move(5, 5),
                Ev::Scroll(0, 3),
                Ev::Button("left".into(), false),
            ]
        );
    }

    #[test]
    fn args() {
        assert_eq!(int(&json!({"dx": 2.6}), "dx"), 3);
        assert_eq!(int(&json!({"dx": 1e12}), "dx"), input::MAX_STEP);
        assert_eq!(int(&json!({"dx": "x"}), "dx"), 0);
        assert!(button_arg(&json!({"button": "scrollup"})).is_err());
        assert_eq!(text_arg(&json!({"text": "a\u{1b}b\nc"})).unwrap(), "ab\nc");
        assert!(text_arg(&json!({"text": "x".repeat(MAX_TEXT + 1)})).is_err());
    }
}
