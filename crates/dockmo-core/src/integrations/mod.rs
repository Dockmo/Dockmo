//! v0.4 integrations: settings, secrets and response parsing (no networking).
//!
//! Every integration is off by default. When one is on, the helper talks
//! straight to the service the user configured; nothing goes through a relay.
//! Tokens and passwords live in `secrets.toml` (owner-only) next to the
//! config, never in `config.toml` and never on a phone.

pub mod parse;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct IntegrationsConfig {
    pub mqtt: MqttConfig,
    pub home_assistant: ServiceConfig,
    pub printers: Vec<PrinterConfig>,
    pub jellyfin: ServiceConfig,
    pub sites: SitesConfig,
    pub github: GithubConfig,
    pub gitea: GiteaConfig,
    pub containers: ContainersConfig,
    pub wol: WolConfig,
    pub osc: OscConfig,
}

/// A service reached by URL (Home Assistant, Jellyfin...).
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ServiceConfig {
    pub enabled: bool,
    /// Base URL, e.g. `http://homeassistant.local:8123`.
    pub url: String,
    /// SHA-256 of a self-signed certificate the user chose to trust (hex).
    pub cert_sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct MqttConfig {
    pub enabled: bool,
    pub host: String,
    pub port: u16,
    pub tls: bool,
    pub username: String,
    pub cert_sha256: String,
}

impl Default for MqttConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            host: String::new(),
            port: 1883,
            tls: false,
            username: String::new(),
            cert_sha256: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum PrinterKind {
    #[default]
    Octoprint,
    Moonraker,
    Bambu,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PrinterConfig {
    /// Short ID used by widgets and actions.
    pub id: String,
    pub name: String,
    pub kind: PrinterKind,
    pub enabled: bool,
    /// OctoPrint/Moonraker: base URL. Bambu: printer IP or host name.
    pub url: String,
    /// Bambu only: printer serial number (MQTT topic).
    pub serial: String,
    pub cert_sha256: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Site {
    pub name: String,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct SitesConfig {
    pub enabled: bool,
    pub sites: Vec<Site>,
    pub every_s: u64,
}

impl Default for SitesConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            sites: Vec::new(),
            every_s: 60,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GithubConfig {
    pub enabled: bool,
    /// `owner/name` repositories for CI and stars.
    pub repos: Vec<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct GiteaConfig {
    pub enabled: bool,
    pub url: String,
    pub repos: Vec<String>,
    pub cert_sha256: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ContainersConfig {
    pub enabled: bool,
    /// Engine socket. Empty = first of Docker, rootless Docker, Podman.
    pub socket: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WolTarget {
    pub name: String,
    /// `aa:bb:cc:dd:ee:ff` (or with dashes).
    pub mac: String,
    /// Broadcast address; empty = 255.255.255.255.
    pub broadcast: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct WolConfig {
    pub enabled: bool,
    pub targets: Vec<WolTarget>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct OscConfig {
    pub enabled: bool,
    /// Where OSC messages go (UDP), e.g. a mixing desk or show software.
    pub host: String,
    pub port: u16,
}

/// Secret keys: "mqtt", "home_assistant", "jellyfin", "github", "gitea",
/// "printer:<id>".
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Secrets {
    pub tokens: BTreeMap<String, String>,
}

impl Secrets {
    pub fn parse(s: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(s)
    }
    pub fn to_toml(&self) -> String {
        toml::to_string_pretty(self).unwrap_or_default()
    }
    pub fn get(&self, key: &str) -> &str {
        self.tokens.get(key).map(String::as_str).unwrap_or("")
    }
    pub fn has(&self, key: &str) -> bool {
        !self.get(key).is_empty()
    }
    /// Empty value removes the secret.
    pub fn set(&mut self, key: &str, value: &str) {
        if value.is_empty() {
            self.tokens.remove(key);
        } else {
            self.tokens.insert(key.to_string(), value.to_string());
        }
    }
}

/// Parses a MAC address (`:` or `-` separated, or 12 hex digits).
pub fn parse_mac(s: &str) -> Option<[u8; 6]> {
    let hex: String = s
        .chars()
        .filter(|c| !matches!(c, ':' | '-' | '.'))
        .collect();
    if hex.len() != 12 {
        return None;
    }
    let mut out = [0u8; 6];
    for (i, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&hex[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(out)
}

/// Wake-on-LAN magic packet: 6 x 0xFF then the MAC 16 times.
pub fn magic_packet(mac: [u8; 6]) -> [u8; 102] {
    let mut p = [0xFFu8; 102];
    for i in 0..16 {
        p[6 + i * 6..12 + i * 6].copy_from_slice(&mac);
    }
    p
}

/// One OSC 1.0 message. Args: integers (i), floats (f), strings (s), bools (T/F).
pub fn osc_message(address: &str, args: &[serde_json::Value]) -> Result<Vec<u8>, String> {
    if !address.starts_with('/') || address.len() > 256 {
        return Err("bad OSC address".into());
    }
    fn pad(out: &mut Vec<u8>, s: &[u8]) {
        out.extend_from_slice(s);
        out.push(0);
        while !out.len().is_multiple_of(4) {
            out.push(0);
        }
    }
    let mut tags = String::from(",");
    let mut data = Vec::new();
    for a in args.iter().take(16) {
        match a {
            serde_json::Value::Bool(true) => tags.push('T'),
            serde_json::Value::Bool(false) => tags.push('F'),
            serde_json::Value::Number(n) if n.is_i64() => {
                let v = n
                    .as_i64()
                    .unwrap_or(0)
                    .clamp(i32::MIN as i64, i32::MAX as i64) as i32;
                tags.push('i');
                data.extend_from_slice(&v.to_be_bytes());
            }
            serde_json::Value::Number(n) => {
                tags.push('f');
                data.extend_from_slice(&(n.as_f64().unwrap_or(0.0) as f32).to_be_bytes());
            }
            serde_json::Value::String(s) if s.len() <= 256 => {
                tags.push('s');
                pad(&mut data, s.as_bytes());
            }
            _ => return Err("bad OSC argument".into()),
        }
    }
    let mut out = Vec::new();
    pad(&mut out, address.as_bytes());
    pad(&mut out, tags.as_bytes());
    out.extend_from_slice(&data);
    Ok(out)
}

/// Checks a short ID (printers, widgets): 1-32 of a-z, 0-9, '-', '_'.
pub fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 32
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}

/// `owner/name` with GitHub/Gitea-safe characters.
pub fn valid_repo(s: &str) -> bool {
    let mut parts = s.split('/');
    let ok = |p: Option<&str>| {
        p.is_some_and(|p| {
            !p.is_empty()
                && p.len() <= 100
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
                && p != "."
                && p != ".."
        })
    };
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn off_by_default_and_roundtrip() {
        let c = IntegrationsConfig::default();
        assert!(!c.mqtt.enabled && !c.home_assistant.enabled && !c.github.enabled);
        assert!(!c.containers.enabled && !c.wol.enabled && !c.osc.enabled);
        let s = toml::to_string(&c).unwrap();
        assert_eq!(toml::from_str::<IntegrationsConfig>(&s).unwrap(), c);
    }

    #[test]
    fn secrets_set_and_clear() {
        let mut s = Secrets::default();
        s.set("github", "tok");
        assert!(s.has("github"));
        let back = Secrets::parse(&s.to_toml()).unwrap();
        assert_eq!(back.get("github"), "tok");
        s.set("github", "");
        assert!(!s.has("github"));
    }

    #[test]
    fn mac_and_magic_packet() {
        let m = parse_mac("AA:bb-cc:dd:ee:01").unwrap();
        assert_eq!(m, [0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0x01]);
        assert!(parse_mac("aa:bb").is_none());
        assert!(parse_mac("zz:bb:cc:dd:ee:ff").is_none());
        let p = magic_packet(m);
        assert_eq!(&p[..6], &[0xff; 6]);
        assert_eq!(&p[96..], &m);
    }

    #[test]
    fn osc_encoding() {
        // "/a" -> "/a\0\0", ",if\0", int 1, float 0.5
        let m = osc_message("/a", &[json!(1), json!(0.5)]).unwrap();
        assert_eq!(
            m,
            [b'/', b'a', 0, 0, b',', b'i', b'f', 0, 0, 0, 0, 1, 0x3f, 0, 0, 0]
        );
        let s = osc_message("/x/y", &[json!("hi"), json!(true)]).unwrap();
        assert_eq!(&s[8..12], b",sT\0");
        assert_eq!(&s[12..16], b"hi\0\0");
        assert!(osc_message("nope", &[]).is_err());
        assert!(osc_message("/a", &[json!({})]).is_err());
    }

    #[test]
    fn ids_and_repos() {
        assert!(valid_id("ender-3"));
        assert!(!valid_id("Bad ID"));
        assert!(valid_repo("dockmo/dockmo"));
        assert!(!valid_repo("dockmo"));
        assert!(!valid_repo("a/b/c"));
        assert!(!valid_repo("../x"));
        assert!(!valid_repo("a/.."));
    }
}
