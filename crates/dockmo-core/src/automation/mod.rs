//! v0.5 automation: tokens for the local push API, rules that react to PC
//! activity, add-on manifests and pushed values. Pure logic, no I/O.
//!
//! Stored on the PC as `automation.json` (owner-only). Token secrets are kept
//! only as hashes.

pub mod addons;
pub mod rules;
pub mod tokens;
pub mod values;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Automation {
    pub tokens: tokens::TokenStore,
    pub rules: Vec<rules::Rule>,
    /// Add-on ids the user turned on. Others are listed but never served.
    pub enabled_addons: Vec<String>,
    /// Accept push API calls from other devices on the local network (LAN
    /// tokens only). Off by default.
    pub allow_lan_push: bool,
}

impl Automation {
    pub fn from_json(s: &str) -> Result<Self, String> {
        let a: Automation = serde_json::from_str(s).map_err(|e| e.to_string())?;
        rules::validate(&a.rules)?;
        Ok(a)
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

/// Ids for tokens, rules, add-ons and value keys: short, ASCII, no dots or
/// slashes, so they are safe in topics, paths and URLs.
pub fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 32
        && s.chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_')
}
