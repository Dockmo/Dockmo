//! Paired devices. Each phone has its own 256-bit key; only its SHA-256 is
//! stored. Revoking a device deletes it, so its key stops working at once.

use crate::crypto;
use crate::permissions::{Ability, Grant, Grants};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub user_agent: String,
    pub key_hash: String,
    pub paired_at: u64,
    #[serde(default)]
    pub last_seen: u64,
    #[serde(default)]
    pub last_ip: String,
    #[serde(default)]
    pub grants: Grants,
    /// How the dock is held on this device (set on the PC).
    #[serde(default)]
    pub orientation: Orientation,
    /// The dock's last reported size on this device (for the editor preview).
    #[serde(default)]
    pub screen: Option<ScreenInfo>,
}

/// Size of the dock area on a device in CSS pixels, its pixel ratio and safe
/// area insets (top, right, bottom, left). Values are clamped on arrival.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ScreenInfo {
    pub w: u32,
    pub h: u32,
    #[serde(default)]
    pub dpr: f32,
    #[serde(default)]
    pub insets: [u16; 4],
}

impl ScreenInfo {
    pub fn clamped(self) -> ScreenInfo {
        ScreenInfo {
            w: self.w.clamp(100, 8000),
            h: self.h.clamp(100, 8000),
            dpr: if self.dpr.is_finite() {
                self.dpr.clamp(0.5, 6.0)
            } else {
                1.0
            },
            insets: self.insets.map(|v| v.min(400)),
        }
    }
}

/// Screen orientation for a device's dock. Landscape unless the owner
/// picks otherwise on the PC.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Orientation {
    #[default]
    Landscape,
    Portrait,
    /// Follow how the device is held.
    Auto,
}

/// What the admin page sees (no key hash).
#[derive(Clone, Debug, Serialize)]
pub struct DeviceView {
    pub id: String,
    pub name: String,
    pub user_agent: String,
    pub paired_at: u64,
    pub last_seen: u64,
    pub last_ip: String,
    pub online: bool,
    pub grants: Grants,
    pub orientation: Orientation,
    pub screen: Option<ScreenInfo>,
}

#[derive(Default, Debug, Serialize, Deserialize)]
pub struct DeviceStore {
    #[serde(default)]
    pub devices: Vec<Device>,
}

pub const MAX_DEVICES: usize = 32;

impl DeviceStore {
    pub fn from_json(s: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(s)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_else(|_| "{}".into())
    }

    /// Adds a device and returns `(device id, key)`. The key is shown to the
    /// phone once and never stored.
    pub fn add(&mut self, name: &str, user_agent: &str, now: u64) -> Option<(String, String)> {
        if self.devices.len() >= MAX_DEVICES {
            return None;
        }
        let key = crypto::random_token(32);
        let id = crypto::random_token(9);
        self.devices.push(Device {
            id: id.clone(),
            name: name.into(),
            user_agent: user_agent.into(),
            key_hash: crypto::hash_token(&key),
            paired_at: now,
            last_seen: now,
            last_ip: String::new(),
            grants: Grants::new(),
            orientation: Orientation::default(),
            screen: None,
        });
        Some((id, key))
    }

    /// Finds the device a key belongs to.
    pub fn verify(&self, key: &str) -> Option<&Device> {
        if key.len() < 40 || key.len() > 64 {
            return None;
        }
        let h = crypto::hash_token(key);
        self.devices
            .iter()
            .find(|d| crypto::ct_eq(d.key_hash.as_bytes(), h.as_bytes()))
    }

    /// The first device whose user agent is exactly `agent`.
    pub fn find_by_agent(&self, agent: &str) -> Option<&Device> {
        self.devices.iter().find(|d| d.user_agent == agent)
    }

    pub fn get(&self, id: &str) -> Option<&Device> {
        self.devices.iter().find(|d| d.id == id)
    }

    pub fn get_mut(&mut self, id: &str) -> Option<&mut Device> {
        self.devices.iter_mut().find(|d| d.id == id)
    }

    pub fn revoke(&mut self, id: &str) -> bool {
        let before = self.devices.len();
        self.devices.retain(|d| d.id != id);
        before != self.devices.len()
    }

    pub fn revoke_all(&mut self) -> usize {
        let n = self.devices.len();
        self.devices.clear();
        n
    }

    /// Records the dock size a device reports. True if it changed.
    pub fn set_screen(&mut self, id: &str, s: ScreenInfo) -> bool {
        let s = s.clamped();
        match self.get_mut(id) {
            Some(d) if d.screen != Some(s) => {
                d.screen = Some(s);
                true
            }
            _ => false,
        }
    }

    pub fn set_orientation(&mut self, id: &str, o: Orientation) -> bool {
        match self.get_mut(id) {
            Some(d) => {
                d.orientation = o;
                true
            }
            None => false,
        }
    }

    pub fn rename(&mut self, id: &str, name: &str) -> bool {
        let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
        let name = name.trim();
        match (self.get_mut(id), name.is_empty()) {
            (Some(d), false) => {
                d.name = name.into();
                true
            }
            _ => false,
        }
    }

    /// `grant = None` resets the ability to its default.
    pub fn set_grant(&mut self, id: &str, ability: Ability, grant: Option<Grant>) -> bool {
        match self.get_mut(id) {
            Some(d) => {
                match grant {
                    Some(g) => d.grants.insert(ability, g),
                    None => d.grants.remove(&ability),
                };
                true
            }
            None => false,
        }
    }

    pub fn touch(&mut self, id: &str, ip: &str, now: u64) {
        if let Some(d) = self.get_mut(id) {
            d.last_seen = now;
            d.last_ip = ip.into();
        }
    }

    pub fn views(&self, online: impl Fn(&str) -> bool) -> Vec<DeviceView> {
        self.devices
            .iter()
            .map(|d| DeviceView {
                id: d.id.clone(),
                name: d.name.clone(),
                user_agent: d.user_agent.clone(),
                paired_at: d.paired_at,
                last_seen: d.last_seen,
                last_ip: d.last_ip.clone(),
                online: online(&d.id),
                grants: d.grants.clone(),
                orientation: d.orientation,
                screen: d.screen,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_verify_revoke() {
        let mut s = DeviceStore::default();
        let (id, key) = s.add("Phone", "UA", 1).unwrap();
        assert_eq!(s.verify(&key).unwrap().id, id);
        assert!(s
            .verify("not-a-key-at-all-but-long-enough-to-pass-length")
            .is_none());
        // Key not stored in plain text.
        assert!(!s.to_json().contains(&key));
        assert!(s.revoke(&id));
        assert!(s.verify(&key).is_none());
        assert!(!s.revoke(&id));
    }

    #[test]
    fn roundtrip_json() {
        let mut s = DeviceStore::default();
        let (id, key) = s.add("Phone", "UA", 1).unwrap();
        s.set_grant(&id, Ability::Power, Some(Grant::Allow));
        let s2 = DeviceStore::from_json(&s.to_json()).unwrap();
        assert_eq!(
            s2.verify(&key).unwrap().grants.get(&Ability::Power),
            Some(&Grant::Allow)
        );
    }

    #[test]
    fn rename_cleans() {
        let mut s = DeviceStore::default();
        let (id, _) = s.add("Phone", "", 1).unwrap();
        assert!(!s.rename(&id, "  \n "));
        assert!(s.rename(&id, "Desk\ttablet"));
        assert_eq!(s.get(&id).unwrap().name, "Desktablet");
    }

    #[test]
    fn device_limit() {
        let mut s = DeviceStore::default();
        for _ in 0..MAX_DEVICES {
            assert!(s.add("p", "", 0).is_some());
        }
        assert!(s.add("p", "", 0).is_none());
    }
}
