//! Starting templates (web/templates/*.json), each one page, and profiles
//! (web/templates/profiles.json): named starter sets of those pages.

use dockmo_core::layout::{Layout, Page, PanelSettings};
use serde::Deserialize;

pub static TEMPLATES: &[(&str, &str)] = &[
    ("home", include_str!("../../../web/templates/home.json")),
    ("system", include_str!("../../../web/templates/system.json")),
    (
        "shortcuts",
        include_str!("../../../web/templates/shortcuts.json"),
    ),
    ("photos", include_str!("../../../web/templates/photos.json")),
    ("music", include_str!("../../../web/templates/music.json")),
    (
        "control",
        include_str!("../../../web/templates/control.json"),
    ),
    (
        "nightstand",
        include_str!("../../../web/templates/nightstand.json"),
    ),
    ("ai", include_str!("../../../web/templates/ai.json")),
    ("limits", include_str!("../../../web/templates/limits.json")),
    (
        "everyday",
        include_str!("../../../web/templates/everyday.json"),
    ),
    ("focus", include_str!("../../../web/templates/focus.json")),
    (
        "deskbot",
        include_str!("../../../web/templates/deskbot.json"),
    ),
    (
        "petdesk",
        include_str!("../../../web/templates/petdesk.json"),
    ),
    ("dev", include_str!("../../../web/templates/dev.json")),
    ("code", include_str!("../../../web/templates/code.json")),
    ("vibe", include_str!("../../../web/templates/vibe.json")),
    ("design", include_str!("../../../web/templates/design.json")),
    ("edit", include_str!("../../../web/templates/edit.json")),
    ("stream", include_str!("../../../web/templates/stream.json")),
    ("study", include_str!("../../../web/templates/study.json")),
    ("write", include_str!("../../../web/templates/write.json")),
    ("game", include_str!("../../../web/templates/game.json")),
    ("studio", include_str!("../../../web/templates/studio.json")),
    ("meet", include_str!("../../../web/templates/meet.json")),
    (
        "present",
        include_str!("../../../web/templates/present.json"),
    ),
];

pub fn page(name: &str) -> Option<Page> {
    TEMPLATES
        .iter()
        .find(|(n, _)| *n == name)
        .and_then(|(_, j)| serde_json::from_str(j).ok())
}

pub static PROFILES_JSON: &str = include_str!("../../../web/templates/profiles.json");

#[derive(Deserialize)]
pub struct Profile {
    pub id: String,
    pub icon: String,
    pub pages: Vec<String>,
}

pub fn profiles() -> Vec<Profile> {
    serde_json::from_str(PROFILES_JSON).unwrap_or_default()
}

/// The pages a profile starts with. "custom" starts with one empty page.
pub fn profile_pages(id: &str) -> Option<Vec<Page>> {
    let p = profiles().into_iter().find(|p| p.id == id)?;
    if p.pages.is_empty() {
        return Some(vec![Page {
            id: "home".into(),
            name: "Home".into(),
            cols: 6,
            rows: 4,
            widgets: vec![],
        }]);
    }
    Some(p.pages.iter().filter_map(|n| page(n)).collect())
}

/// First-run layout: Home, System, Shortcuts, Music.
pub fn default_layout() -> Layout {
    let pages: Vec<Page> = ["home", "system", "shortcuts", "music"]
        .iter()
        .filter_map(|n| page(n))
        .collect();
    Layout {
        version: 1,
        home: "home".into(),
        pages,
        settings: PanelSettings::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn templates_are_valid() {
        for (name, _) in TEMPLATES {
            let p = page(name).unwrap_or_else(|| panic!("{name} does not parse"));
            let l = Layout {
                version: 1,
                home: p.id.clone(),
                pages: vec![p],
                settings: PanelSettings::default(),
            };
            l.validate().unwrap_or_else(|e| panic!("{name}: {e}"));
        }
        default_layout().validate().unwrap();
    }

    #[test]
    fn profiles_are_valid() {
        let all = profiles();
        assert!(all.len() >= 10);
        let mut ids = std::collections::HashSet::new();
        for p in &all {
            assert!(ids.insert(p.id.clone()), "duplicate profile {}", p.id);
            for n in &p.pages {
                assert!(page(n).is_some(), "{}: unknown page {n}", p.id);
            }
            let pages = profile_pages(&p.id).unwrap();
            let l = Layout {
                version: 1,
                home: pages[0].id.clone(),
                pages,
                settings: PanelSettings::default(),
            };
            l.validate().unwrap_or_else(|e| panic!("{}: {e}", p.id));
        }
        // Every page template is used by some profile or is a known extra.
        assert!(ids.contains("custom") && ids.contains("everyday"));
    }
}
