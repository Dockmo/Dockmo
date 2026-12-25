//! Settings, stored as TOML in the user's config folder.

use crate::netpolicy::{NetPolicy, Subnet};
use crate::photos::PhotoAlbum;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const DEFAULT_PORT: u16 = 8765;
/// Settings page port, so its address can be bookmarked.
pub const DEFAULT_ADMIN_PORT: u16 = 8766;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    /// LAN listener port (HTTPS).
    pub port: u16,
    /// Admin listener port on 127.0.0.1/::1. 0 = 8766, or any free
    /// port if that one is taken.
    pub admin_port: u16,
    /// Also accept CGNAT/VPN addresses (100.64.0.0/10). Off by default.
    pub allow_vpn: bool,
    /// Non-private subnets the user chose to trust ("Trust this network").
    pub trusted_subnets: Vec<Subnet>,
    /// When true, phones are refused (tray "Pause").
    pub paused: bool,
    /// Open the settings page in the browser on start.
    pub open_admin_on_start: bool,
    /// OBS Studio control through obs-websocket on this PC. Off by default.
    pub obs: ObsConfig,
    /// Read local AI tool logs (Claude Code, Codex, OpenCode) while an AI
    /// widget is on a phone screen. Local files only, never uploaded.
    pub ai_read_logs: bool,
    /// How long a hook waits for a phone answer before the normal PC prompt.
    pub ai_hook_wait_s: u64,
    /// At the end of each Claude Code / Codex turn, wait for a phone reply.
    pub ai_reply_at_turn_end: bool,
    /// Claude Code 5-hour limit in tokens for the quota ring; 0 = estimate
    /// from the busiest past block.
    pub ai_claude_limit_tokens: u64,
    /// Everyday widgets: local calendar and photo folders, and the optional
    /// internet widgets (all off by default).
    pub everyday: EverydayConfig,
    /// v0.4 integrations (MQTT, Home Assistant, printers...). All off by
    /// default; tokens are kept in `secrets.toml`, not here.
    pub integrations: crate::integrations::IntegrationsConfig,
    /// Refresh usage limits by running the tools' own CLIs (Codex
    /// app-server rate-limit read, `agy usage --json`). Off by default: the
    /// CLIs contact their provider with the user's own sign-in.
    pub ai_cli_refresh: bool,
    /// Minutes between CLI reads (at least 2).
    pub ai_cli_refresh_min: u64,
    /// Look for a new version on GitHub once a day. Not set = the user has
    /// not been asked yet, which counts as off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub update_check: Option<bool>,
    /// The user has been through the permissions step on the settings page.
    pub permissions_seen: bool,
    /// System permissions that were on at the last look, to notice when one
    /// is lost (macOS drops them when the program file changes).
    pub permissions_had: Vec<String>,
}

/// Settings for the everyday widgets (v0.4).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct EverydayConfig {
    /// Folder with `.ics` calendar files for the agenda widget ("" = none).
    pub ics_dir: String,
    /// The one picture folder of v0.1; `normalize` turns it into an album.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub photo_dir: String,
    /// Albums for the photo frame widget: folders and links.
    pub photo_albums: Vec<PhotoAlbum>,
    pub online: OnlineConfig,
}

/// The album made from the v0.1 photo folder.
pub const FIRST_ALBUM: &str = "main";

impl EverydayConfig {
    /// Moves the v0.1 photo folder into the album list.
    pub fn normalize(&mut self) {
        let dir = std::mem::take(&mut self.photo_dir);
        if dir.trim().is_empty() {
            return;
        }
        if let Some(a) = self.photo_albums.iter_mut().find(|a| a.id == FIRST_ALBUM) {
            if !a.sources.contains(&dir) {
                a.sources.push(dir);
            }
            return;
        }
        self.photo_albums.insert(
            0,
            PhotoAlbum {
                id: FIRST_ALBUM.into(),
                name: "Photos".into(),
                sources: vec![dir],
                subfolders: false,
            },
        );
    }
}

/// Internet widgets. Every switch is off by default. When one is on, this
/// PC (not the phone) asks the named service directly; see docs/PRIVACY.md.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct OnlineConfig {
    /// Weather from open-meteo.com. Sends the coordinates below.
    pub weather: bool,
    pub weather_lat: f64,
    pub weather_lon: f64,
    pub weather_fahrenheit: bool,
    /// Air quality from open-meteo.com (same coordinates as the weather).
    pub air: bool,
    /// Front-page headlines from hn.algolia.com.
    pub news: bool,
    /// Exchange rates from api.frankfurter.dev.
    pub rates: bool,
    pub rates_base: String,
    pub rates_symbols: Vec<String>,
    /// Internet radio, relayed by this PC (the phone never contacts the
    /// station). Off by default.
    pub radio: bool,
    pub radio_stations: Vec<RadioStation>,
    /// Load pictures from the links in the photo albums. Folders on this PC
    /// work without it.
    pub photos: bool,
}

/// A radio station the owner typed: a name and a direct http(s) stream URL
/// (MP3, AAC or Ogg; playlists such as .m3u8 are not supported).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct RadioStation {
    pub name: String,
    pub url: String,
}

pub const MAX_STATIONS: usize = 20;

impl RadioStation {
    pub fn valid(&self) -> bool {
        let u = self.url.as_str();
        !self.name.trim().is_empty()
            && self.name.chars().count() <= 40
            && u.len() <= 400
            && (u.starts_with("https://") || u.starts_with("http://"))
            && !u.chars().any(|c| c.is_whitespace() || c.is_control())
            && !u.split('/').nth(2).unwrap_or("").contains('@')
    }
}

impl Default for OnlineConfig {
    fn default() -> Self {
        Self {
            weather: false,
            weather_lat: 0.0,
            weather_lon: 0.0,
            weather_fahrenheit: false,
            air: false,
            news: false,
            rates: false,
            rates_base: "USD".into(),
            rates_symbols: vec!["EUR".into(), "GBP".into(), "JPY".into()],
            radio: false,
            radio_stations: Vec::new(),
            photos: false,
        }
    }
}

/// obs-websocket settings. Only 127.0.0.1 is ever contacted.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ObsConfig {
    pub enabled: bool,
    pub port: u16,
    /// obs-websocket server password ("" = authentication off in OBS).
    /// Kept only in the private config file; never sent to phones.
    pub password: String,
}

impl Default for ObsConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            port: 4455,
            password: String::new(),
        }
    }
}

pub const MAX_HOOK_WAIT_S: u64 = 600;

impl Default for Config {
    fn default() -> Self {
        Self {
            port: DEFAULT_PORT,
            admin_port: 0,
            allow_vpn: false,
            trusted_subnets: Vec::new(),
            paused: false,
            open_admin_on_start: true,
            obs: ObsConfig::default(),
            ai_read_logs: true,
            ai_hook_wait_s: 90,
            ai_reply_at_turn_end: false,
            ai_claude_limit_tokens: 0,
            everyday: EverydayConfig::default(),
            integrations: Default::default(),
            ai_cli_refresh: false,
            ai_cli_refresh_min: 5,
            update_check: None,
            permissions_seen: false,
            permissions_had: Vec::new(),
        }
    }
}

impl Config {
    pub fn parse(s: &str) -> Result<Self, toml::de::Error> {
        let mut c: Self = toml::from_str(s)?;
        c.everyday.normalize();
        Ok(c)
    }

    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }

    pub fn net_policy(&self) -> NetPolicy {
        NetPolicy {
            allow_vpn: self.allow_vpn,
            trusted: self.trusted_subnets.clone(),
        }
    }
}

/// Per-user folder for config, keys and the device list.
/// `DOCKMO_HOME` overrides it (used by tests and portable setups).
pub fn data_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("DOCKMO_HOME") {
        return PathBuf::from(d);
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default();
    let base = if cfg!(target_os = "macos") {
        home.join("Library/Application Support")
    } else if cfg!(windows) {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or(home)
    } else {
        std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
    };
    base.join("dockmo")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_roundtrip() {
        let c = Config::parse("").unwrap();
        assert_eq!(c, Config::default());
        assert!(!c.allow_vpn);
        assert!(c.trusted_subnets.is_empty());
        assert_eq!(c.update_check, None, "no connection before the user agrees");
        let mut c2 = c.clone();
        c2.trusted_subnets.push(Subnet {
            network: "11.22.0.0".parse().unwrap(),
            prefix: 16,
        });
        c2.allow_vpn = true;
        c2.update_check = Some(true);
        assert_eq!(Config::parse(&c2.to_toml()).unwrap(), c2);
    }

    #[test]
    fn old_photo_folder_becomes_an_album() {
        let c = Config::parse("[everyday]\nphoto_dir = \"/pics\"\n").unwrap();
        assert_eq!(c.everyday.photo_albums[0].id, FIRST_ALBUM);
        assert_eq!(c.everyday.photo_albums[0].sources, ["/pics"]);
        assert!(!c.everyday.online.photos);
        assert_eq!(Config::parse(&c.to_toml()).unwrap(), c);
    }

    #[test]
    fn partial_file() {
        let c = Config::parse("port = 9000\n").unwrap();
        assert_eq!(c.port, 9000);
        assert!(!c.allow_vpn);
    }
}
