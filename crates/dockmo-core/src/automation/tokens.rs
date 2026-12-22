//! API tokens for the local push API (`/ext/v1/...` on the admin listener).
//!
//! Each token has a name, a namespace for the values it pushes, and scopes.
//! The secret is shown once when created; only its hash is stored. An add-on
//! token is bound to one add-on and its namespace is the add-on id.

use crate::crypto;
use serde::{Deserialize, Serialize};

pub const MAX_TOKENS: usize = 50;
pub const PREFIX: &str = "dkm_";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scope {
    /// Push display values into the token's own namespace.
    Values,
    /// Show a notification on the phones.
    Notify,
    /// Ask phones to switch page (with the countdown).
    Page,
    /// Fire webhook rules.
    Webhook,
    /// Read button events sent by this add-on's widgets.
    Events,
}

impl Scope {
    pub fn parse(s: &str) -> Option<Scope> {
        serde_json::from_value(serde_json::Value::String(s.into())).ok()
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ApiToken {
    pub id: String,
    pub name: String,
    /// Namespace for pushed values: topic `ext.<ns>`.
    pub ns: String,
    pub scopes: Vec<Scope>,
    /// SHA-256 of the secret (base64url).
    pub hash: String,
    #[serde(default)]
    pub addon: Option<String>,
    /// May also be used from other devices on the network (when LAN push is on).
    #[serde(default)]
    pub lan: bool,
    #[serde(default)]
    pub created_ms: u64,
    #[serde(default)]
    pub last_used_ms: u64,
}

impl ApiToken {
    pub fn has(&self, s: Scope) -> bool {
        self.scopes.contains(&s)
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(transparent)]
pub struct TokenStore {
    pub tokens: Vec<ApiToken>,
}

/// Lowercase slug of a name, for the namespace.
pub fn slug(name: &str) -> String {
    let mut s = String::new();
    for c in name.chars() {
        let c = c.to_ascii_lowercase();
        if c.is_ascii_alphanumeric() {
            s.push(c);
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
        if s.len() >= 24 {
            break;
        }
    }
    let s = s.trim_end_matches('-').to_string();
    if s.is_empty() {
        "token".into()
    } else {
        s
    }
}

impl TokenStore {
    /// Creates a token and returns it with its secret (shown once).
    pub fn create(
        &mut self,
        name: &str,
        scopes: &[Scope],
        addon: Option<&str>,
        lan: bool,
        now: u64,
    ) -> Result<(ApiToken, String), String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 {
            return Err("name must be 1 to 40 characters".into());
        }
        if self.tokens.len() >= MAX_TOKENS {
            return Err("too many tokens".into());
        }
        if scopes.is_empty() {
            return Err("pick at least one permission".into());
        }
        if scopes.contains(&Scope::Events) && addon.is_none() {
            return Err("only add-on tokens can read add-on events".into());
        }
        if lan && addon.is_some() {
            return Err("add-on tokens work on this computer only".into());
        }
        let ns = match addon {
            Some(a) => {
                if !super::valid_id(a) {
                    return Err("bad add-on id".into());
                }
                a.to_string()
            }
            None => {
                // Free-standing tokens get their own namespace, never an
                // add-on's, so they can't overwrite an add-on's values.
                let base = format!("t-{}", slug(name));
                let mut ns = base.clone();
                let mut n = 2;
                while self.tokens.iter().any(|t| t.ns == ns) {
                    ns = format!("{base}-{n}");
                    n += 1;
                }
                ns.truncate(32);
                ns
            }
        };
        let secret = format!("{PREFIX}{}", crypto::random_token(32));
        let mut scopes: Vec<Scope> = scopes.to_vec();
        scopes.sort_by_key(|s| *s as u8);
        scopes.dedup();
        let t = ApiToken {
            id: crypto::random_token(9),
            name: name.to_string(),
            ns,
            scopes,
            hash: crypto::hash_token(&secret),
            addon: addon.map(str::to_string),
            lan,
            created_ms: now,
            last_used_ms: 0,
        };
        self.tokens.push(t.clone());
        Ok((t, secret))
    }

    /// Finds the token for a secret (constant-time compare of hashes).
    pub fn verify(&self, secret: &str) -> Option<&ApiToken> {
        if !secret.starts_with(PREFIX) || secret.len() > 128 {
            return None;
        }
        let h = crypto::hash_token(secret);
        self.tokens
            .iter()
            .find(|t| crypto::ct_eq(t.hash.as_bytes(), h.as_bytes()))
    }

    pub fn touch(&mut self, id: &str, now: u64) {
        if let Some(t) = self.tokens.iter_mut().find(|t| t.id == id) {
            t.last_used_ms = now;
        }
    }

    pub fn revoke(&mut self, id: &str) -> bool {
        let n = self.tokens.len();
        self.tokens.retain(|t| t.id != id);
        n != self.tokens.len()
    }

    pub fn revoke_addon(&mut self, addon: &str) {
        self.tokens.retain(|t| t.addon.as_deref() != Some(addon));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn create_verify_revoke() {
        let mut s = TokenStore::default();
        let (t, secret) = s
            .create("Home server", &[Scope::Values], None, false, 1)
            .unwrap();
        assert!(secret.starts_with(PREFIX));
        assert_eq!(t.ns, "t-home-server");
        assert!(!serde_json::to_string(&s).unwrap().contains(&secret));
        assert_eq!(s.verify(&secret).unwrap().id, t.id);
        assert!(s.verify("dkm_wrong").is_none());
        assert!(s.verify("").is_none());
        let (t2, _) = s
            .create("Home server", &[Scope::Notify], None, false, 1)
            .unwrap();
        assert_eq!(t2.ns, "t-home-server-2");
        assert!(s.revoke(&t.id));
        assert!(s.verify(&secret).is_none());
    }

    #[test]
    fn rules_for_scopes_and_addons() {
        let mut s = TokenStore::default();
        assert!(s.create("x", &[], None, false, 0).is_err());
        assert!(s.create("x", &[Scope::Events], None, false, 0).is_err());
        assert!(s.create("", &[Scope::Values], None, false, 0).is_err());
        let (t, _) = s
            .create(
                "Weather",
                &[Scope::Values, Scope::Events],
                Some("weather"),
                false,
                0,
            )
            .unwrap();
        assert_eq!(t.ns, "weather");
        assert!(s.create("W", &[Scope::Values], Some("w"), true, 0).is_err());
        assert!(s
            .create("x", &[Scope::Values], Some("../x"), false, 0)
            .is_err());
        s.revoke_addon("weather");
        assert!(s.tokens.is_empty());
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("Home Assistant!"), "home-assistant");
        assert_eq!(slug("***"), "token");
    }
}
