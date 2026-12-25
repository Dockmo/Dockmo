//! Keyboard and mouse input: key combos ("ctrl+shift+m", "cmd+space", "f5"),
//! text, and relative mouse moves, buttons and scrolling. Uses enigo.
//!
//! Limits: on Linux this uses X11 (XTest). Under Wayland it only reaches apps
//! running through XWayland; see [`session_note`]. macOS needs the
//! Accessibility permission for the helper.

use crate::Result;
pub use enigo::Direction;
use enigo::{Axis, Button, Coordinate, Enigo, Key, Keyboard, Mouse, Settings};
use std::sync::Mutex;

static ENIGO: Mutex<Option<Enigo>> = Mutex::new(None);

/// Makes macOS ask for the Accessibility permission, which also adds Dockmo to
/// the list there. An error means it isn't allowed yet.
#[cfg(target_os = "macos")]
pub(crate) fn ask_permission() -> Result<()> {
    Enigo::new(&Settings::default())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn with_enigo<T>(f: impl FnOnce(&mut Enigo) -> Result<T>) -> Result<T> {
    // Without the permission macOS drops the keys silently, also when it was
    // taken away after the first key.
    #[cfg(target_os = "macos")]
    if !crate::consent::input_trusted() {
        *ENIGO.lock().unwrap_or_else(|e| e.into_inner()) = None;
    }
    let mut g = ENIGO.lock().unwrap_or_else(|e| e.into_inner());
    if g.is_none() {
        *g = Some(
            Enigo::new(&Settings::default())
                .map_err(|e| format!("keyboard input unavailable: {e}"))?,
        );
    }
    f(g.as_mut().expect("set above"))
}

/// Parses one key name. Case-insensitive.
pub fn parse_key(name: &str) -> Option<Key> {
    let n = name.trim().to_ascii_lowercase();
    Some(match n.as_str() {
        "ctrl" | "control" => Key::Control,
        "shift" => Key::Shift,
        "alt" | "option" | "opt" => Key::Alt,
        "cmd" | "command" | "win" | "super" | "meta" => Key::Meta,
        // "mod" = Cmd on macOS, Ctrl elsewhere, so one shortcut works on both.
        "mod" => {
            if cfg!(target_os = "macos") {
                Key::Meta
            } else {
                Key::Control
            }
        }
        "enter" | "return" => Key::Return,
        "tab" => Key::Tab,
        "space" => Key::Space,
        "esc" | "escape" => Key::Escape,
        "backspace" => Key::Backspace,
        "delete" | "del" => Key::Delete,
        "up" => Key::UpArrow,
        "down" => Key::DownArrow,
        "left" => Key::LeftArrow,
        "right" => Key::RightArrow,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        "capslock" => Key::CapsLock,
        "play" | "playpause" | "media_play_pause" => Key::MediaPlayPause,
        "next" | "media_next" => Key::MediaNextTrack,
        "prev" | "previous" | "media_prev" => Key::MediaPrevTrack,
        "volumeup" | "volume_up" => Key::VolumeUp,
        "volumedown" | "volume_down" => Key::VolumeDown,
        "mute" | "volume_mute" => Key::VolumeMute,
        "f1" => Key::F1,
        "f2" => Key::F2,
        "f3" => Key::F3,
        "f4" => Key::F4,
        "f5" => Key::F5,
        "f6" => Key::F6,
        "f7" => Key::F7,
        "f8" => Key::F8,
        "f9" => Key::F9,
        "f10" => Key::F10,
        "f11" => Key::F11,
        "f12" => Key::F12,
        "f13" => Key::F13,
        "f14" => Key::F14,
        "f15" => Key::F15,
        "f16" => Key::F16,
        "f17" => Key::F17,
        "f18" => Key::F18,
        "f19" => Key::F19,
        "f20" => Key::F20,
        "num0" => Key::Numpad0,
        "num1" => Key::Numpad1,
        "num2" => Key::Numpad2,
        "num3" => Key::Numpad3,
        "num4" => Key::Numpad4,
        "num5" => Key::Numpad5,
        "num6" => Key::Numpad6,
        "num7" => Key::Numpad7,
        "num8" => Key::Numpad8,
        "num9" => Key::Numpad9,
        "numadd" => Key::Add,
        "numsub" => Key::Subtract,
        "nummul" => Key::Multiply,
        "numdiv" => Key::Divide,
        "numdot" => Key::Decimal,
        #[cfg(not(target_os = "macos"))]
        "printscreen" | "prtsc" => Key::PrintScr,
        #[cfg(not(target_os = "macos"))]
        "insert" | "ins" => Key::Insert,
        #[cfg(not(target_os = "macos"))]
        "numlock" => Key::Numlock,
        "plus" => Key::Unicode('+'),
        "minus" => Key::Unicode('-'),
        _ => {
            let mut chars = n.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if !c.is_control() => Key::Unicode(c),
                _ => return None,
            }
        }
    })
}

/// "ctrl+shift+m" -> keys. The last key is tapped while the others are held.
pub fn parse_combo(combo: &str) -> Option<Vec<Key>> {
    let parts: Vec<&str> = combo.split('+').filter(|p| !p.trim().is_empty()).collect();
    if parts.is_empty() || parts.len() > 6 {
        return None;
    }
    parts.iter().map(|p| parse_key(p)).collect()
}

pub fn press_combo(combo: &str) -> Result<()> {
    let keys = parse_combo(combo).ok_or_else(|| format!("unknown key combo {combo:?}"))?;
    with_enigo(|e| {
        let (last, mods) = keys.split_last().expect("non-empty");
        for k in mods {
            e.key(*k, Direction::Press).map_err(|x| x.to_string())?;
        }
        let r = e.key(*last, Direction::Click).map_err(|x| x.to_string());
        for k in mods.iter().rev() {
            let _ = e.key(*k, Direction::Release);
        }
        r
    })
}

pub fn type_text(text: &str) -> Result<()> {
    if text.len() > 4096 {
        return Err("text too long".into());
    }
    with_enigo(|e| e.text(text).map_err(|x| x.to_string()))
}

/// Mouse button by name.
pub fn parse_button(name: &str) -> Option<Button> {
    Some(match name {
        "left" => Button::Left,
        "right" => Button::Right,
        "middle" => Button::Middle,
        "back" => Button::Back,
        "forward" => Button::Forward,
        _ => return None,
    })
}

/// Largest single relative move or scroll step accepted.
pub const MAX_STEP: i32 = 2000;

pub fn move_rel(dx: i32, dy: i32) -> Result<()> {
    let (dx, dy) = (dx.clamp(-MAX_STEP, MAX_STEP), dy.clamp(-MAX_STEP, MAX_STEP));
    if dx == 0 && dy == 0 {
        return Ok(());
    }
    with_enigo(|e| {
        e.move_mouse(dx, dy, Coordinate::Rel)
            .map_err(|x| x.to_string())
    })
}

pub fn button(name: &str, dir: Direction) -> Result<()> {
    let b = parse_button(name).ok_or_else(|| format!("unknown button {name:?}"))?;
    with_enigo(|e| e.button(b, dir).map_err(|x| x.to_string()))
}

/// Scrolls by whole steps (lines). Positive y scrolls down, positive x right.
pub fn scroll(dx: i32, dy: i32) -> Result<()> {
    let (dx, dy) = (dx.clamp(-100, 100), dy.clamp(-100, 100));
    with_enigo(|e| {
        if dy != 0 {
            e.scroll(dy, Axis::Vertical).map_err(|x| x.to_string())?;
        }
        if dx != 0 {
            e.scroll(dx, Axis::Horizontal).map_err(|x| x.to_string())?;
        }
        Ok(())
    })
}

/// Presses or releases one named key (for held modifiers and repeat keys).
pub fn key(name: &str, dir: Direction) -> Result<()> {
    let k = parse_key(name).ok_or_else(|| format!("unknown key {name:?}"))?;
    with_enigo(|e| e.key(k, dir).map_err(|x| x.to_string()))
}

/// A warning to show when input can only work partly on this desktop.
pub fn session_note() -> Option<&'static str> {
    if cfg!(all(unix, not(target_os = "macos"))) {
        let wayland = std::env::var("XDG_SESSION_TYPE").is_ok_and(|v| v == "wayland")
            || std::env::var_os("WAYLAND_DISPLAY").is_some();
        if wayland {
            return Some("wayland");
        }
        if std::env::var_os("DISPLAY").is_none() {
            return Some("no_display");
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos() {
        assert_eq!(parse_combo("ctrl+shift+m").unwrap().len(), 3);
        assert_eq!(
            parse_combo("Cmd+Space").unwrap(),
            vec![Key::Meta, Key::Space]
        );
        assert_eq!(parse_combo("f5").unwrap(), vec![Key::F5]);
        assert!(parse_combo("").is_none());
        assert!(parse_combo("ctrl+banana").is_none());
        assert!(parse_combo("a+b+c+d+e+f+g").is_none());
        assert_eq!(parse_combo("num5").unwrap(), vec![Key::Numpad5]);
        assert_eq!(
            parse_combo("shift+f13").unwrap(),
            vec![Key::Shift, Key::F13]
        );
    }

    #[test]
    fn buttons() {
        assert_eq!(parse_button("left"), Some(Button::Left));
        assert_eq!(parse_button("right"), Some(Button::Right));
        assert!(parse_button("scrollup").is_none());
    }
}
