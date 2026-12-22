//! Add-on manifests (`dockmo-addon.json`). An add-on is a folder of static
//! files: HTML widgets that run in a locked sandbox on the phone. Dockmo never
//! runs add-on code on the PC. See docs/ADDONS.md.

use serde::{Deserialize, Serialize};

pub const MANIFEST: &str = "dockmo-addon.json";
pub const MAX_FILE_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_WIDGETS: usize = 16;
pub const MAX_EVENTS: usize = 32;
pub const MAX_EVENT_BYTES: usize = 2 * 1024;

/// Built-in data topics an add-on widget may ask to read. Only display data:
/// no processes, AI sessions, prompts or anything with file paths.
pub const READABLE_TOPICS: &[&str] = &[
    "cpu", "ram", "net", "gpu", "disk", "ping", "system", "media", "volume",
];

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub homepage: String,
    pub widgets: Vec<AddonWidget>,
    /// Built-in topics the widgets may read (from READABLE_TOPICS).
    #[serde(default)]
    pub topics: Vec<String>,
    /// Event names the widgets may send to the add-on's own PC program.
    #[serde(default)]
    pub events: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct AddonWidget {
    pub id: String,
    pub name: String,
    /// HTML file inside the add-on folder, e.g. "widget.html".
    pub entry: String,
    #[serde(default = "two")]
    pub w: u8,
    #[serde(default = "two")]
    pub h: u8,
}

fn two() -> u8 {
    2
}

/// File types an add-on may contain. Served with a fixed content type.
pub fn content_type(path: &str) -> Option<&'static str> {
    let ext = path.rsplit('.').next()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "html" => "text/html; charset=utf-8",
        "js" => "text/javascript; charset=utf-8",
        "css" => "text/css; charset=utf-8",
        "json" => "application/json",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "woff2" => "font/woff2",
        "mp3" => "audio/mpeg",
        "ogg" => "audio/ogg",
        _ => return None,
    })
}

/// A relative path that stays inside the add-on folder: no "..", no
/// absolute paths, no backslashes, no hidden files, known file type.
pub fn safe_rel_path(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 200
        && !p.starts_with('/')
        && !p.contains('\\')
        && !p.contains(':')
        && !p.contains('\0')
        && p.split('/').all(|seg| {
            !seg.is_empty()
                && !seg.starts_with('.')
                && seg
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
        && content_type(p).is_some()
}

impl Manifest {
    pub fn parse(s: &str) -> Result<Manifest, String> {
        let m: Manifest = serde_json::from_str(s).map_err(|e| e.to_string())?;
        m.validate()?;
        Ok(m)
    }

    pub fn validate(&self) -> Result<(), String> {
        if !super::valid_id(&self.id) {
            return Err("id must be 1-32 of a-z, 0-9, - or _".into());
        }
        for (v, max, what) in [
            (&self.name, 40, "name"),
            (&self.version, 20, "version"),
            (&self.author, 60, "author"),
            (&self.description, 300, "description"),
            (&self.homepage, 200, "homepage"),
        ] {
            if v.chars().count() > max {
                return Err(format!("{what} is too long"));
            }
        }
        if self.name.trim().is_empty() {
            return Err("name is empty".into());
        }
        if self.widgets.is_empty() || self.widgets.len() > MAX_WIDGETS {
            return Err(format!("1 to {MAX_WIDGETS} widgets"));
        }
        let mut ids = std::collections::HashSet::new();
        for w in &self.widgets {
            if !super::valid_id(&w.id) || !ids.insert(w.id.as_str()) {
                return Err(format!("bad or duplicate widget id {:?}", w.id));
            }
            if w.name.trim().is_empty() || w.name.chars().count() > 40 {
                return Err(format!("widget {}: name must be 1-40 characters", w.id));
            }
            if !safe_rel_path(&w.entry) || !w.entry.to_ascii_lowercase().ends_with(".html") {
                return Err(format!(
                    "widget {}: entry must be an .html file in the folder",
                    w.id
                ));
            }
            if w.w == 0 || w.h == 0 || w.w > 12 || w.h > 12 {
                return Err(format!("widget {}: size must be 1..12", w.id));
            }
        }
        for t in &self.topics {
            if !READABLE_TOPICS.contains(&t.as_str()) {
                return Err(format!("topic {t:?} can't be read by add-ons"));
            }
        }
        if self.events.len() > MAX_EVENTS {
            return Err(format!("at most {MAX_EVENTS} events"));
        }
        for e in &self.events {
            if !super::valid_id(e) {
                return Err(format!("bad event name {e:?}"));
            }
        }
        Ok(())
    }

    pub fn widget(&self, id: &str) -> Option<&AddonWidget> {
        self.widgets.iter().find(|w| w.id == id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> serde_json::Value {
        json!({
            "id": "hello", "name": "Hello", "version": "1.0.0",
            "widgets": [{"id": "main", "name": "Hello", "entry": "widget.html"}],
            "topics": ["cpu"], "events": ["press"]
        })
    }

    #[test]
    fn parses_sample() {
        let m = Manifest::parse(&sample().to_string()).unwrap();
        assert_eq!(m.widget("main").unwrap().w, 2);
    }

    #[test]
    fn rejects_bad_manifests() {
        for (k, v) in [
            ("id", json!("../evil")),
            ("topics", json!(["ai_prompts"])),
            ("topics", json!(["procs"])),
            ("events", json!(["Bad Name"])),
            ("widgets", json!([])),
            (
                "widgets",
                json!([{"id": "m", "name": "M", "entry": "../x.html"}]),
            ),
            (
                "widgets",
                json!([{"id": "m", "name": "M", "entry": "/etc/x.html"}]),
            ),
            (
                "widgets",
                json!([{"id": "m", "name": "M", "entry": "script.js"}]),
            ),
        ] {
            let mut s = sample();
            s[k] = v.clone();
            assert!(Manifest::parse(&s.to_string()).is_err(), "{k} = {v}");
        }
    }

    #[test]
    fn paths() {
        assert!(safe_rel_path("widget.html"));
        assert!(safe_rel_path("img/icon.png"));
        for bad in [
            "",
            "../a.html",
            "a/../b.html",
            "/a.html",
            "a\\b.html",
            ".hidden.js",
            "a//b.js",
            "C:x.js",
            "run.exe",
            "a b.js",
            "x.sh",
        ] {
            assert!(!safe_rel_path(bad), "{bad}");
        }
    }
}
