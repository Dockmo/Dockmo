//! Panel layout: pages of widgets on a grid. Stored on the PC as
//! layout.json. The phone gets a *public* copy: shortcut details (URLs, app
//! paths, key combos, macro steps) never leave the PC; the phone only learns
//! a label, icon, colour and image, and presses by widget ID.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

pub const MAX_PAGES: usize = 30;
pub const MAX_WIDGETS: usize = 64;
pub const MAX_GRID: u8 = 12;
pub const MAX_IMAGE_BYTES: usize = 256 * 1024;
pub const MAX_LAYOUT_BYTES: usize = 8 * 1024 * 1024;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Layout {
    #[serde(default = "one")]
    pub version: u32,
    pub pages: Vec<Page>,
    #[serde(default)]
    pub home: String,
    #[serde(default)]
    pub settings: PanelSettings,
}

fn one() -> u32 {
    1
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Page {
    pub id: String,
    pub name: String,
    #[serde(default = "four")]
    pub cols: u8,
    #[serde(default = "six")]
    pub rows: u8,
    #[serde(default)]
    pub widgets: Vec<Widget>,
}

fn four() -> u8 {
    4
}
fn six() -> u8 {
    6
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Widget {
    pub id: String,
    pub kind: String,
    pub x: u8,
    pub y: u8,
    pub w: u8,
    pub h: u8,
    #[serde(default)]
    pub config: Map<String, Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PanelSettings {
    /// auto (follow phone), dark, black (AMOLED), light
    pub theme: String,
    /// Visual style: one of LOOKS, or "my:<id>" for one of `themes`.
    pub look: String,
    /// Themes made by the user (web/shared/theme.ts).
    pub themes: Vec<CustomTheme>,
    /// Falling effect behind built-in styles, "" for the style's own.
    pub effect: String,
    /// 1 light, 2 normal, 3 heavy.
    pub effect_amount: u8,
    /// Return to the home page after this many seconds without touch; 0 = off.
    pub idle_home_s: u32,
    pub night_dim: bool,
    /// "HH:MM" local time on the phone.
    pub night_from: String,
    pub night_to: String,
    /// 0.05 .. 1.0 brightness while dimmed.
    pub night_level: f32,
    /// Move content by a few pixels every few minutes (OLED burn-in).
    pub pixel_shift: bool,
    pub large_text: bool,
    pub high_contrast: bool,
    /// Accent colour, "#rrggbb", or "" for the style's own.
    pub accent: String,
    /// Starter profile the layout came from (web/templates/profiles.json),
    /// "" = not picked yet (the PC page offers the picker).
    pub profile: String,
    /// Seconds of visible countdown before an automatic page switch (idle
    /// return, push API). 0 = switch at once.
    pub switch_countdown_s: u8,
    /// Picture frames the user designed (photo frame widget).
    pub frames: Vec<Frame>,
}

pub const MAX_FRAMES: usize = 24;
/// Frame materials the panel can draw (web/shared/frames.ts).
pub const FRAME_STYLES: &[&str] = &[
    "solid", "gradient", "wood", "metal", "double", "stripes", "dots", "film",
];

/// A picture frame. Sizes are percent of the picture area's shorter side.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Frame {
    pub id: String,
    pub name: String,
    pub style: String,
    pub color: String,
    pub color2: String,
    pub width: u8,
    /// Extra room below the picture, like an instant photo.
    pub bottom: u8,
    pub mat: u8,
    pub mat_color: String,
    pub radius: u8,
    pub shadow: bool,
    /// A short text or emoji on each corner.
    pub corner: String,
    /// The user's own frame picture, laid over the photo ("" = none).
    pub image: String,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            style: "solid".into(),
            color: "#1c1c1e".into(),
            color2: "#48484a".into(),
            width: 5,
            bottom: 0,
            mat: 0,
            mat_color: "#f7f4ee".into(),
            radius: 0,
            shadow: true,
            corner: String::new(),
            image: String::new(),
        }
    }
}

fn hex_color(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn check_image(s: &str) -> Result<(), LayoutError> {
    if !s.is_empty() && (!s.starts_with("data:image/") || s.len() > MAX_IMAGE_BYTES * 4 / 3 + 64) {
        return err("image must be a data:image URL under 256 KB");
    }
    if s.starts_with("data:image/svg") {
        return err("SVG images are not allowed (they can contain scripts)");
    }
    Ok(())
}

impl Frame {
    fn validate(&self) -> Result<(), LayoutError> {
        if !valid_id(&self.id) || self.name.chars().count() > 40 {
            return err("bad frame name");
        }
        if !FRAME_STYLES.contains(&self.style.as_str()) {
            return err("bad frame style");
        }
        if ![&self.color, &self.color2, &self.mat_color]
            .iter()
            .all(|c| hex_color(c))
        {
            return err("bad frame colour");
        }
        if self.width > 25 || self.mat > 25 || self.bottom > 25 || self.radius > 50 {
            return err("frame size out of range");
        }
        if self.corner.chars().count() > 8 {
            return err("frame corner text too long");
        }
        check_image(&self.image)
    }
}

impl Default for PanelSettings {
    fn default() -> Self {
        Self {
            theme: "auto".into(),
            look: "haze".into(),
            themes: Vec::new(),
            effect: String::new(),
            effect_amount: 2,
            idle_home_s: 0,
            night_dim: false,
            night_from: "22:00".into(),
            night_to: "07:00".into(),
            night_level: 0.35,
            pixel_shift: true,
            large_text: false,
            high_contrast: false,
            accent: String::new(),
            profile: String::new(),
            switch_countdown_s: 3,
            frames: Vec::new(),
        }
    }
}

/// Visual styles the panel knows (web/shared/look.ts).
pub const LOOKS: &[&str] = &["haze", "instrument", "sunday", "christmas", "classic"];
/// Falling effects the panel can draw (web/shared/effects.ts).
pub const EFFECTS: &[&str] = &["none", "snow", "leaves", "petals", "rain", "stars"];
pub const MAX_THEMES: usize = 12;

/// A theme someone made. Its values end up in CSS on every paired phone, so
/// each one is checked strictly: colours are #rrggbb, choices come from fixed
/// lists, and the picture is plain base64 image data, never a link.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    /// Built-in style whose shapes it uses.
    pub base: String,
    pub bg: String,
    pub card: String,
    pub fg: String,
    pub accent: String,
    /// "" = the base style's own.
    #[serde(default)]
    pub font: String,
    /// Corner radius in px, 0..=40.
    pub radius: u8,
    /// See-through cards.
    pub glass: bool,
    pub backdrop: String,
    /// data:image/(png|jpeg|webp);base64,... for the picture backdrop.
    #[serde(default)]
    pub image: String,
    /// 0..=90: how much of the background colour covers the picture.
    #[serde(default)]
    pub dim: u8,
    pub effect: String,
    /// 1 light, 2 normal, 3 heavy.
    pub amount: u8,
}

fn hex_colour(s: &str) -> bool {
    s.len() == 7 && s.starts_with('#') && s[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

fn base64_picture(s: &str) -> bool {
    let data = ["png", "jpeg", "webp"]
        .iter()
        .find_map(|t| s.strip_prefix(&format!("data:image/{t};base64,")));
    let Some(data) = data else { return false };
    let body = data.trim_end_matches('=');
    !body.is_empty()
        && data.len() - body.len() <= 2
        && data.len() <= MAX_IMAGE_BYTES * 4 / 3 + 4
        && body
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
}

impl CustomTheme {
    fn check(&self) -> Result<(), &'static str> {
        if !valid_id(&self.id) {
            return Err("bad theme id");
        }
        if self.name.chars().count() > 40 || self.name.chars().any(char::is_control) {
            return Err("theme name must be up to 40 characters");
        }
        if ![&self.bg, &self.card, &self.fg, &self.accent]
            .iter()
            .all(|c| hex_colour(c))
        {
            return Err("theme colours must be #rrggbb");
        }
        let known = ["haze", "instrument", "sunday", "christmas"].contains(&self.base.as_str())
            && ["", "inter", "plex", "mono", "dm", "serif"].contains(&self.font.as_str())
            && ["plain", "glow", "dots", "picture"].contains(&self.backdrop.as_str())
            && EFFECTS.contains(&self.effect.as_str());
        if !known {
            return Err("unknown theme option");
        }
        if self.radius > 40 || self.dim > 90 || !(1..=3).contains(&self.amount) {
            return Err("theme number out of range");
        }
        if !self.image.is_empty() && !base64_picture(&self.image) {
            return Err("theme picture must be a PNG, JPEG or WebP under 256 KB");
        }
        Ok(())
    }
}

/// Widget kinds the panel knows. Anything else is refused on save.
pub const KINDS: &[&str] = &[
    "clock",
    "analog_clock",
    "world_clock",
    "date",
    "timer",
    "stopwatch",
    "pomodoro",
    "cpu",
    "ram",
    "gpu",
    "disk",
    "network",
    "ping",
    "system",
    "shortcut",
    "media",
    "volume",
    "text",
    "trackpad",
    "keyboard",
    "numpad",
    "dictation",
    "obs",
    "mixer",
    "mic",
    "audio_devices",
    "processes",
    "ai_sessions",
    "ai_usage",
    "ai_prompts",
    "value",
    "addon",
    "ai_limits",
    "word_clock",
    "night_clock",
    "countdown",
    "time_progress",
    "prayer_times",
    "quick_timer",
    "counter",
    "breathing",
    "quotes",
    "notes",
    "checklist",
    "photo_frame",
    "agenda",
    "radio",
    "sun_moon",
    "air_quality",
    "weather",
    "news",
    "rates",
    "ha_entity",
    "mqtt",
    "printer",
    "jellyfin",
    "sites",
    "github",
    "gitea",
    "containers",
    "wol",
    "osc",
    "pet",
    "deskbot",
];

/// Config keys the phone may see, per kind. Everything else stays on the PC.
fn public_keys(kind: &str) -> &'static [&'static str] {
    match kind {
        "shortcut" => &["label", "icon", "color", "image", "hold"],
        "clock" | "date" => &["format", "seconds", "label", "hour12"],
        "analog_clock" => &["label", "seconds"],
        "world_clock" => &["zones", "hour12"],
        "timer" | "stopwatch" => &["label", "minutes"],
        "pomodoro" => &["focus_min", "break_min", "long_break_min", "rounds"],
        "cpu" | "ram" | "gpu" | "disk" | "network" | "ping" | "system" => {
            &["style", "label", "index"]
        }
        "media" | "volume" | "mixer" | "audio_devices" => &["style"],
        "mic" => &["ptt"],
        "processes" => &["count"],
        "text" => &["text", "size", "align"],
        "trackpad" => &["speed", "natural_scroll", "buttons"],
        "keyboard" => &["layout"],
        "numpad" => &["label"],
        "dictation" => &["label"],
        "obs" => &["label", "show_scenes"],
        "ai_sessions" => &["label", "tools", "max"],
        "ai_usage" => &["tool", "style", "size"],
        "ai_limits" => &["tools", "size"],
        "ai_prompts" => &["label"],
        "value" => &["label", "source", "unit", "decimals", "style", "max"],
        "addon" => &["addon", "widget"],
        "word_clock" => &["label"],
        "night_clock" => &["seconds", "hour12", "label"],
        "countdown" => &["label", "target"],
        "time_progress" => &["label", "bars"],
        "prayer_times" => &["label", "lat", "lon", "method", "asr", "hour12"],
        "quick_timer" => &["presets", "label"],
        "counter" => &["label", "step", "goal"],
        "breathing" => &["pattern", "label"],
        "quotes" => &["interval_s", "label"],
        "pet" => &[
            "character",
            "name",
            "color",
            "color2",
            "base",
            "base_color",
            "eye_color",
            "cheek_color",
            "eyes",
            "topper",
            "wear",
            "scene",
            "mood",
            "talk",
            "taps",
            "sound",
            "sleep_min",
            "lines",
            "follow",
            "breaks",
            "break_after",
            "break_len",
        ],
        "deskbot" => &[
            "face",
            "name",
            "skin",
            "iris",
            "eyes",
            "pupil",
            "mouth",
            "extra",
            "mood",
            "talk",
            "taps",
            "sound",
            "lines",
            "follow",
            "pc_moods",
            "breaks",
            "break_after",
            "break_len",
        ],
        "notes" | "checklist" => &["label"],
        "photo_frame" => &[
            "interval_s",
            "fit",
            "album",
            "order",
            "transition",
            "frame",
            "area",
        ],
        "agenda" => &["label", "days", "max"],
        "radio" => &["label"],
        "sun_moon" => &["label", "lat", "lon", "hour12"],
        "weather" | "air_quality" | "news" | "rates" => &["label", "max"],
        // Entity IDs, MQTT topics, payloads, MACs and OSC addresses stay on the PC.
        "ha_entity" | "mqtt" | "osc" => &["label", "icon", "color", "style", "unit"],
        "printer" => &["label", "printer"],
        "jellyfin" | "sites" | "containers" => &["label", "max"],
        "github" | "gitea" => &["label", "show"],
        "wol" => &["label", "icon", "color"],
        _ => &[],
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct LayoutError(pub String);

impl std::fmt::Display for LayoutError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 32
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn err<T>(m: impl Into<String>) -> Result<T, LayoutError> {
    Err(LayoutError(m.into()))
}

impl Layout {
    pub fn from_json(s: &str) -> Result<Self, LayoutError> {
        if s.len() > MAX_LAYOUT_BYTES {
            return err("layout too large");
        }
        let l: Layout = serde_json::from_str(s).map_err(|e| LayoutError(e.to_string()))?;
        l.validate()?;
        Ok(l)
    }

    pub fn validate(&self) -> Result<(), LayoutError> {
        if self.pages.is_empty() || self.pages.len() > MAX_PAGES {
            return err("need 1 to 30 pages");
        }
        let mut page_ids = std::collections::HashSet::new();
        for p in &self.pages {
            if !valid_id(&p.id) || !page_ids.insert(p.id.as_str()) {
                return err(format!("bad or duplicate page id {:?}", p.id));
            }
            if p.name.chars().count() > 40 {
                return err("page name too long");
            }
            if p.cols == 0 || p.rows == 0 || p.cols > MAX_GRID || p.rows > MAX_GRID {
                return err("grid must be 1..12 by 1..12");
            }
            if p.widgets.len() > MAX_WIDGETS {
                return err("too many widgets on a page");
            }
            let mut ids = std::collections::HashSet::new();
            for w in &p.widgets {
                if !valid_id(&w.id) || !ids.insert(w.id.as_str()) {
                    return err(format!("bad or duplicate widget id {:?}", w.id));
                }
                if !KINDS.contains(&w.kind.as_str()) {
                    return err(format!("unknown widget kind {:?}", w.kind));
                }
                if w.w == 0
                    || w.h == 0
                    || w.x as u16 + w.w as u16 > p.cols as u16
                    || w.y as u16 + w.h as u16 > p.rows as u16
                {
                    return err(format!("widget {} is outside the grid", w.id));
                }
                for (k, v) in &w.config {
                    if k == "image" {
                        check_image(v.as_str().unwrap_or(""))?;
                    } else if let Value::String(s) = v {
                        if s.len() > 4096 {
                            return err(format!("config value {k} too long"));
                        }
                    }
                }
            }
        }
        if !self.home.is_empty() && !page_ids.contains(self.home.as_str()) {
            return err("home page does not exist");
        }
        let s = &self.settings;
        if !["auto", "dark", "black", "light"].contains(&s.theme.as_str()) {
            return err("bad theme");
        }
        if s.themes.len() > MAX_THEMES {
            return err(format!("too many themes (max {MAX_THEMES})"));
        }
        let mut theme_ids = std::collections::HashSet::new();
        for t in &s.themes {
            if let Err(e) = t.check() {
                return err(e);
            }
            if !theme_ids.insert(t.id.as_str()) {
                return err("two themes have the same id");
            }
        }
        let known_look = match s.look.strip_prefix("my:") {
            Some(id) => theme_ids.contains(id),
            None => LOOKS.contains(&s.look.as_str()),
        };
        if !known_look {
            return err("bad style");
        }
        if !s.effect.is_empty() && !EFFECTS.contains(&s.effect.as_str()) {
            return err("bad effect");
        }
        if !(1..=3).contains(&s.effect_amount) {
            return err("effect amount must be 1..3");
        }
        if !s.profile.is_empty() && (s.profile.len() > 32 || !valid_id(&s.profile)) {
            return err("bad profile");
        }
        if s.switch_countdown_s > 30 {
            return err("countdown must be 0..30 s");
        }
        let mut frame_ids = std::collections::HashSet::new();
        if s.frames.len() > MAX_FRAMES {
            return err("too many frames");
        }
        for f in &s.frames {
            f.validate()?;
            if !frame_ids.insert(f.id.as_str()) {
                return err("duplicate frame");
            }
        }
        if !(0.05..=1.0).contains(&s.night_level) {
            return err("night level must be 0.05..1");
        }
        Ok(())
    }

    pub fn widget(&self, page: &str, id: &str) -> Option<&Widget> {
        self.pages
            .iter()
            .find(|p| p.id == page)?
            .widgets
            .iter()
            .find(|w| w.id == id)
    }

    /// Whether some Deskbot or Petdesk widget wants `key` ("follow" the mouse
    /// or "breaks" reminders). Both are on unless switched off.
    pub fn companion_wants(&self, key: &str) -> bool {
        self.companions()
            .any(|w| w.config.get(key).and_then(Value::as_bool) != Some(false))
    }

    /// The shortest idle time, in seconds, that counts as a break.
    pub fn break_len_s(&self) -> u64 {
        self.companions()
            .filter(|w| w.config.get("breaks").and_then(Value::as_bool) != Some(false))
            .map(|w| {
                let min = w.config.get("break_len").and_then(Value::as_u64);
                min.unwrap_or(5).clamp(1, 60) * 60
            })
            .min()
            .unwrap_or(300)
    }

    fn companions(&self) -> impl Iterator<Item = &Widget> {
        self.pages
            .iter()
            .flat_map(|p| &p.widgets)
            .filter(|w| matches!(w.kind.as_str(), "pet" | "deskbot"))
    }

    /// The copy sent to phones: only public config keys.
    pub fn public(&self) -> Layout {
        let mut l = self.clone();
        // Only the theme in use: the others may hold large pictures.
        let look = l.settings.look.clone();
        l.settings
            .themes
            .retain(|t| look.strip_prefix("my:") == Some(t.id.as_str()));
        for p in &mut l.pages {
            for w in &mut p.widgets {
                let keys = public_keys(&w.kind);
                w.config
                    .retain(|k, _| k == "hide_empty" || keys.contains(&k.as_str()));
            }
        }
        l
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn sample() -> Layout {
        serde_json::from_value(json!({
            "pages": [{
                "id": "home", "name": "Home", "cols": 4, "rows": 6,
                "widgets": [
                    {"id": "c", "kind": "clock", "x": 0, "y": 0, "w": 4, "h": 2},
                    {"id": "s", "kind": "shortcut", "x": 0, "y": 2, "w": 1, "h": 1,
                     "config": {"label": "Mail", "action": {"type": "url", "url": "https://mail.example"}}}
                ]
            }],
            "home": "home"
        }))
        .unwrap()
    }

    #[test]
    fn valid_sample() {
        assert!(sample().validate().is_ok());
    }

    #[test]
    fn companions_can_switch_mouse_and_breaks_off() {
        let mut l = sample();
        assert!(!l.companion_wants("follow") && !l.companion_wants("breaks"));
        l.pages[0].widgets[0].kind = "deskbot".into();
        assert!(l.companion_wants("follow") && l.companion_wants("breaks"));
        assert_eq!(l.break_len_s(), 300);
        let c = &mut l.pages[0].widgets[0].config;
        c.insert("follow".into(), json!(false));
        c.insert("break_len".into(), json!(10));
        assert!(!l.companion_wants("follow"));
        assert_eq!(l.break_len_s(), 600);
    }

    #[test]
    fn public_copy_hides_actions() {
        let p = sample().public();
        let s = serde_json::to_string(&p).unwrap();
        assert!(!s.contains("mail.example"));
        assert!(s.contains("Mail"));
    }

    #[test]
    fn rejects_bad_layouts() {
        let mut l = sample();
        l.pages[0].widgets[0].w = 5;
        assert!(l.validate().is_err());
        let mut l = sample();
        l.pages[0].widgets[1].id = "c".into();
        assert!(l.validate().is_err());
        let mut l = sample();
        l.pages[0].widgets[0].kind = "iframe".into();
        assert!(l.validate().is_err());
        let mut l = sample();
        l.pages[0].widgets[1].config.insert(
            "image".into(),
            json!("data:image/svg+xml,<svg onload=alert(1)>"),
        );
        assert!(l.validate().is_err());
        let mut l = sample();
        l.pages[0].widgets[1]
            .config
            .insert("image".into(), json!("https://tracker.example/x.png"));
        assert!(l.validate().is_err());
        let mut l = sample();
        l.home = "nope".into();
        assert!(l.validate().is_err());
        let mut l = sample();
        l.settings.theme = "neon".into();
        assert!(l.validate().is_err());
        let mut l = sample();
        l.settings.look = "vaporwave".into();
        assert!(l.validate().is_err());
        let mut l = sample();
        l.settings.look = "instrument".into();
        assert!(l.validate().is_ok());
    }

    fn theme(id: &str) -> CustomTheme {
        serde_json::from_value(json!({
            "id": id, "name": "Mine", "base": "haze", "bg": "#101820", "card": "#1C2630",
            "fg": "#f0f0f0", "accent": "#ffb070", "radius": 20, "glass": true,
            "backdrop": "plain", "effect": "snow", "amount": 2
        }))
        .unwrap()
    }

    #[test]
    fn custom_themes() {
        let mut l = sample();
        l.settings.themes = vec![theme("a"), theme("b")];
        l.settings.look = "my:b".into();
        assert!(l.validate().is_ok());
        // phones only get the theme in use
        let p = l.public();
        assert_eq!(p.settings.themes, vec![theme("b")]);
        assert!(p.validate().is_ok());
        l.settings.look = "haze".into();
        assert!(l.public().settings.themes.is_empty());

        l.settings.look = "my:gone".into();
        assert!(l.validate().is_err());
        l.settings.look = "christmas".into();
        l.settings.effect = "none".into();
        assert!(l.validate().is_ok());
        l.settings.effect = "lasers".into();
        assert!(l.validate().is_err());
        l.settings.effect.clear();
        l.settings.themes.push(theme("a"));
        assert!(l.validate().is_err(), "duplicate id");
        l.settings.themes = (0..=MAX_THEMES).map(|i| theme(&format!("t{i}"))).collect();
        assert!(l.validate().is_err(), "too many");
    }

    #[test]
    fn custom_themes_cannot_smuggle_css_or_links() {
        let bad: &[fn(&mut CustomTheme)] = &[
            |t| t.bg = "red;}*{".into(),
            |t| t.accent = "#12345\u{e9}".into(),
            |t| t.base = "classic\"]".into(),
            |t| t.font = "Comic Sans".into(),
            |t| t.backdrop = "url(x)".into(),
            |t| t.effect = "".into(),
            |t| t.radius = 41,
            |t| t.dim = 91,
            |t| t.amount = 0,
            |t| t.id = "a b".into(),
            |t| t.name = "x".repeat(41),
            |t| t.image = "https://tracker.example/x.png".into(),
            |t| t.image = "data:image/svg+xml;base64,AAAA".into(),
            |t| t.image = "data:image/png;base64,AA\");x:url(//e".into(),
            |t| t.image = "data:image/png;base64,".into(),
            |t| {
                t.image = format!(
                    "data:image/png;base64,{}",
                    "A".repeat(MAX_IMAGE_BYTES * 4 / 3 + 8)
                )
            },
        ];
        for (i, f) in bad.iter().enumerate() {
            let mut l = sample();
            let mut t = theme("a");
            f(&mut t);
            l.settings.themes = vec![t];
            assert!(l.validate().is_err(), "case {i} was accepted");
        }
        let mut l = sample();
        let mut t = theme("a");
        t.image = "data:image/jpeg;base64,/9j/4AA=".into();
        t.backdrop = "picture".into();
        l.settings.themes = vec![t];
        assert!(l.validate().is_ok());
    }

    #[test]
    fn frames_are_checked() {
        let with = |f: Frame| {
            let mut l = sample();
            l.settings.frames = vec![f];
            l.validate()
        };
        let ok = Frame {
            id: "my-1".into(),
            name: "Mine".into(),
            ..Frame::default()
        };
        assert!(with(ok.clone()).is_ok());
        let mut l = sample();
        l.settings.frames = vec![ok.clone(), ok.clone()];
        assert!(l.validate().is_err());
        for change in [
            (|f: &mut Frame| f.color = "red;}".into()) as fn(&mut Frame),
            |f| f.style = "lava".into(),
            |f| f.width = 60,
            |f| f.id = "../x".into(),
            |f| f.image = "https://tracker.example/x.png".into(),
            |f| f.image = "data:image/svg+xml,<svg/>".into(),
        ] {
            let mut f = ok.clone();
            change(&mut f);
            assert!(with(f).is_err());
        }
    }

    #[test]
    fn widget_lookup() {
        let l = sample();
        assert_eq!(l.widget("home", "s").unwrap().kind, "shortcut");
        assert!(l.widget("home", "zz").is_none());
        assert!(l.widget("x", "s").is_none());
    }
}
