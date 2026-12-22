//! Everyday widgets that need the PC: notes, checklists and counters that
//! every phone shares, the agenda from local `.ics` files, the photo frame,
//! and the optional internet widgets (see `online`).
//!
//! The store is one small JSON file in the data folder. Phones can only touch
//! keys under four fixed prefixes, with size limits, so a phone cannot fill
//! the disk or write anywhere else.

use crate::files::write_private;
use crate::state::AppState;
use base64::Engine;
use dockmo_core::ics;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const TOPIC_STORE: &str = "ed_store";
pub const TOPIC_AGENDA: &str = "ed_agenda";
pub const TOPIC_PHOTOS: &str = "ed_photos";
pub const TOPIC_WEATHER: &str = "ed_weather";
pub const TOPIC_AIR: &str = "ed_air";
pub const TOPIC_RADIO: &str = "ed_radio";
pub const TOPIC_NEWS: &str = "ed_news";
pub const TOPIC_RATES: &str = "ed_rates";

const MAX_KEYS: usize = 1200;
const MAX_VALUE: usize = 32 * 1024;
const MAX_TOTAL: usize = 512 * 1024;
const MAX_KEY: usize = 80;
/// Day counters ("focus.2026-12-21") older than this many are dropped.
const KEEP_FOCUS_DAYS: usize = 400;
const MAX_ICS_FILES: usize = 50;
const MAX_ICS_BYTES: u64 = 2 * 1024 * 1024;
const MAX_PHOTO_BYTES: u64 = 6 * 1024 * 1024;
const AGENDA_DAYS: i64 = 31;

const TEXT_PREFIXES: &[&str] = &["notes.", "list."];
const NUMBER_PREFIXES: &[&str] = &["count.", "focus."];

#[derive(Default)]
pub struct Everyday {
    store: Mutex<BTreeMap<String, Value>>,
    pub online: crate::online::Online,
}

fn valid_key(k: &str, prefixes: &[&str]) -> bool {
    k.len() <= MAX_KEY
        && prefixes
            .iter()
            .any(|p| k.starts_with(p) && k.len() > p.len())
        && k.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
}

impl Everyday {
    pub fn load(dir: &Path) -> Self {
        let store = std::fs::read_to_string(dir.join("everyday.json"))
            .ok()
            .and_then(|s| serde_json::from_str::<BTreeMap<String, Value>>(&s).ok())
            .unwrap_or_default();
        Self {
            store: Mutex::new(store),
            ..Default::default()
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Value>> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn snapshot(&self) -> Value {
        let g = self.lock();
        Value::Object(
            g.iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect::<Map<_, _>>(),
        )
    }

    /// Sets a note or list. `Null` removes the key.
    pub fn set(&self, key: &str, value: Value) -> Result<(), String> {
        if !valid_key(key, TEXT_PREFIXES) {
            return Err("bad key".into());
        }
        let mut g = self.lock();
        if value.is_null() {
            g.remove(key);
            return Ok(());
        }
        let size = serde_json::to_string(&value)
            .map_err(|e| e.to_string())?
            .len();
        if size > MAX_VALUE {
            return Err("too big".into());
        }
        let others: usize = g
            .iter()
            .filter(|(k, _)| *k != key)
            .map(|(k, v)| k.len() + v.to_string().len())
            .sum();
        if (!g.contains_key(key) && g.len() >= MAX_KEYS) || others + size > MAX_TOTAL {
            return Err("store full".into());
        }
        g.insert(key.to_string(), value);
        Ok(())
    }

    /// Adds to a counter. Done here so two phones never overwrite each other.
    pub fn add(&self, key: &str, by: i64) -> Result<i64, String> {
        if !valid_key(key, NUMBER_PREFIXES) {
            return Err("bad key".into());
        }
        let mut g = self.lock();
        let now = g.get(key).and_then(Value::as_i64).unwrap_or(0);
        let n = now
            .saturating_add(by.clamp(-1_000_000, 1_000_000))
            .clamp(-1_000_000_000, 1_000_000_000);
        if !g.contains_key(key) && g.len() >= MAX_KEYS {
            return Err("store full".into());
        }
        g.insert(key.to_string(), json!(n));
        if key.starts_with("focus.") {
            let days: Vec<String> = g
                .keys()
                .filter(|k| k.starts_with("focus."))
                .cloned()
                .collect();
            for old in days.iter().take(days.len().saturating_sub(KEEP_FOCUS_DAYS)) {
                g.remove(old);
            }
        }
        Ok(n)
    }

    fn save(&self, dir: &Path) {
        let data = serde_json::to_string(&*self.lock()).unwrap_or_default();
        if let Err(e) = write_private(&dir.join("everyday.json"), data.as_bytes()) {
            tracing::error!("could not save notes and counters: {e}");
        }
    }
}

fn changed(st: &AppState) {
    st.ed.save(&st.data_dir);
    crate::widgets::publish(st, vec![(TOPIC_STORE.into(), st.ed.snapshot())]);
}

pub fn store_set(st: &AppState, a: &Value) -> Result<Value, String> {
    let key = a.get("key").and_then(Value::as_str).ok_or("key missing")?;
    st.ed
        .set(key, a.get("value").cloned().unwrap_or(Value::Null))?;
    changed(st);
    Ok(json!({}))
}

pub fn store_add(st: &AppState, a: &Value) -> Result<Value, String> {
    let key = a.get("key").and_then(Value::as_str).ok_or("key missing")?;
    let by = a.get("by").and_then(Value::as_i64).unwrap_or(1);
    let n = st.ed.add(key, by)?;
    changed(st);
    Ok(json!({ "value": n }))
}

// ---------------- agenda ----------------

fn today_utc() -> i64 {
    (dockmo_core::now_ms() / 86_400_000) as i64
}

pub fn agenda_value(dir: &str) -> Value {
    if dir.trim().is_empty() {
        return json!({ "configured": false, "events": [] });
    }
    let Ok(rd) = std::fs::read_dir(dir) else {
        return json!({ "configured": true, "error": "folder", "events": [] });
    };
    let today = today_utc();
    let mut events = Vec::new();
    let mut files = 0;
    for e in rd.flatten() {
        let p = e.path();
        let is_ics = p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ics"));
        let ok = e
            .metadata()
            .is_ok_and(|m| m.is_file() && m.len() <= MAX_ICS_BYTES);
        if !is_ics || !ok {
            continue;
        }
        files += 1;
        if files > MAX_ICS_FILES {
            break;
        }
        if let Ok(text) = std::fs::read_to_string(&p) {
            events.extend(ics::upcoming(&text, today - 1, today + AGENDA_DAYS, 200));
        }
    }
    events.sort_by(|a, b| a.start.cmp(&b.start));
    events.truncate(150);
    json!({ "configured": true, "files": files.min(MAX_ICS_FILES), "events": events })
}

// ---------------- photos ----------------

fn photo_files(dir: &str) -> Vec<PathBuf> {
    if dir.trim().is_empty() {
        return Vec::new();
    }
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let p = e.path();
            mime_of(&p).is_some()
                && std::fs::symlink_metadata(&p)
                    .is_ok_and(|m| m.is_file() && m.len() <= MAX_PHOTO_BYTES)
        })
        .map(|e| e.path())
        .collect();
    v.sort();
    v.truncate(500);
    v
}

fn mime_of(p: &Path) -> Option<&'static str> {
    match p.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" => Some("image/jpeg"),
        "png" => Some("image/png"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        _ => None,
    }
}

pub fn photos_value(dir: &str) -> Value {
    json!({ "configured": !dir.trim().is_empty(), "count": photo_files(dir).len() })
}

/// One picture by its position in the folder's sorted list. The phone never
/// names a path, so it cannot read anything outside the folder.
pub fn photo_get(st: &AppState, a: &Value) -> Result<Value, String> {
    let dir = st.lock().config.everyday.photo_dir.clone();
    let i = a.get("i").and_then(Value::as_u64).ok_or("i missing")? as usize;
    let files = photo_files(&dir);
    let p = files.get(i).ok_or("no such photo")?;
    let bytes = std::fs::read(p).map_err(|_| "unreadable")?;
    Ok(json!({
        "count": files.len(),
        "mime": mime_of(p).unwrap_or("image/jpeg"),
        "b64": base64::engine::general_purpose::STANDARD.encode(bytes),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_checked() {
        assert!(valid_key("notes.home.n1", TEXT_PREFIXES));
        assert!(!valid_key("notes.", TEXT_PREFIXES));
        assert!(!valid_key("../x", TEXT_PREFIXES));
        assert!(!valid_key("count.a", TEXT_PREFIXES));
        assert!(!valid_key("notes.a b", TEXT_PREFIXES));
    }

    #[test]
    fn set_add_and_limits() {
        let e = Everyday::default();
        e.set("notes.a", json!("hello")).unwrap();
        assert_eq!(e.snapshot()["notes.a"], "hello");
        e.set("notes.a", Value::Null).unwrap();
        assert!(e.snapshot().as_object().unwrap().is_empty());
        assert!(e
            .set("notes.big", json!("x".repeat(MAX_VALUE + 1)))
            .is_err());
        assert!(e.set("count.a", json!(1)).is_err());
        assert_eq!(e.add("count.a", 2).unwrap(), 2);
        assert_eq!(e.add("count.a", -5).unwrap(), -3);
        assert!(e.add("notes.a", 1).is_err());
        assert_eq!(e.add("count.b", i64::MAX).unwrap(), 1_000_000);
    }

    #[test]
    fn old_focus_days_are_dropped() {
        let e = Everyday::default();
        for i in 0..(KEEP_FOCUS_DAYS + 5) {
            e.add(&format!("focus.2025-{:04}", i), 1).unwrap();
        }
        let n = e
            .snapshot()
            .as_object()
            .unwrap()
            .keys()
            .filter(|k| k.starts_with("focus."))
            .count();
        assert_eq!(n, KEEP_FOCUS_DAYS);
        assert!(e.snapshot().get("focus.2025-0000").is_none());
    }

    #[test]
    fn agenda_and_photos_from_folders() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(agenda_value("")["configured"], false);
        assert_eq!(agenda_value("/definitely/not/here")["error"], "folder");
        let today = ics::civil_from_days(today_utc() + 1);
        let ics_text = format!(
            "BEGIN:VEVENT\nSUMMARY:Soon\nDTSTART:{:04}{:02}{:02}T100000\nEND:VEVENT\n",
            today.y, today.m, today.d
        );
        std::fs::write(d.path().join("a.ics"), ics_text).unwrap();
        std::fs::write(d.path().join("notes.txt"), "x").unwrap();
        let v = agenda_value(d.path().to_str().unwrap());
        assert_eq!(v["events"][0]["title"], "Soon");
        std::fs::write(d.path().join("p.JPG"), [1, 2, 3]).unwrap();
        std::fs::write(d.path().join("q.png"), [1]).unwrap();
        assert_eq!(photos_value(d.path().to_str().unwrap())["count"], 2);
    }
}
