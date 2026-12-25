//! v0.4 integrations: Home Assistant, MQTT, 3D printers (OctoPrint,
//! Moonraker, Bambu Lab LAN), Jellyfin, website status, GitHub, Gitea,
//! Docker/Podman, Wake-on-LAN and OSC.
//!
//! Rules:
//! - Each one is off until turned on in the PC settings.
//! - A service is only contacted while a phone shows a widget that needs it
//!   (or just pressed one), at the topic's rate. Nothing runs in the
//!   background otherwise.
//! - The helper connects straight to the address the user typed. Tokens stay
//!   in `secrets.toml` (owner-only) and are never sent to phones.
//! - Phones get only the fields a widget shows (see core `parse`), and
//!   address widgets by page/widget ID; entity IDs, topics, MACs and OSC
//!   addresses stay in the PC's layout file.

pub mod mqtt;
pub mod net;
mod services;

use crate::state::{AppState, Shared};
use dockmo_core::integrations::{IntegrationsConfig, Secrets};
use dockmo_core::now_ms;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

pub use services::{actions, admin_view, save_section, test};

/// Topic, refresh period in seconds (0 = pushed by a live connection).
pub const TOPICS: &[(&str, u64)] = &[
    ("ha", 5),
    ("mqtt", 1),
    ("printers", 5),
    ("jellyfin", 5),
    ("sites", 10),
    ("github", 120),
    ("gitea", 60),
    ("containers", 3),
];

pub fn is_topic(t: &str) -> bool {
    TOPICS.iter().any(|(n, _)| *n == t)
}

/// How long a live connection (MQTT, Bambu) stays up after the last interest.
const LINGER_MS: u64 = 30_000;

pub(crate) struct Publish {
    pub topic: String,
    pub payload: Vec<u8>,
    pub reply: oneshot::Sender<Result<(), String>>,
}

#[derive(Default)]
pub struct Hub {
    pub(crate) secrets: Mutex<Secrets>,
    /// Last refresh time per topic.
    fetched: Mutex<HashMap<&'static str, u64>>,
    in_flight: Mutex<HashSet<&'static str>>,
    /// Per-integration health for the PC page: id -> {state, error, at}.
    health: Mutex<HashMap<String, Value>>,
    /// MQTT: last payload per subscribed topic.
    pub(crate) mqtt_values: Mutex<HashMap<String, String>>,
    pub(crate) mqtt_tx: Mutex<Option<mpsc::Sender<Publish>>>,
    /// Bambu: merged `print` report per printer ID, and its publish channel.
    pub(crate) bambu: Mutex<HashMap<String, Value>>,
    pub(crate) bambu_tx: Mutex<HashMap<String, mpsc::Sender<Publish>>>,
    /// Live connections are wanted until this time (ms) after an action.
    pub(crate) live_until: Mutex<u64>,
    /// Last known container IDs (actions only accept these).
    pub(crate) container_ids: Mutex<HashSet<String>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Hub {
    pub fn load(data_dir: &std::path::Path) -> Self {
        let secrets = std::fs::read_to_string(data_dir.join("secrets.toml"))
            .ok()
            .and_then(|s| Secrets::parse(&s).ok())
            .unwrap_or_default();
        Self {
            secrets: Mutex::new(secrets),
            ..Default::default()
        }
    }

    pub fn secret(&self, key: &str) -> String {
        lock(&self.secrets).get(key).to_string()
    }

    pub fn set_secret(&self, key: &str, value: &str) {
        lock(&self.secrets).set(key, value);
    }

    pub fn has_secret(&self, key: &str) -> bool {
        lock(&self.secrets).has(key)
    }

    pub fn set_health(&self, id: &str, r: &Result<(), String>) {
        let v = match r {
            Ok(()) => json!({ "state": "ok", "at": now_ms() }),
            Err(e) => json!({ "state": "error", "error": e, "at": now_ms() }),
        };
        lock(&self.health).insert(id.to_string(), v);
    }

    pub fn health(&self, id: &str) -> Value {
        lock(&self.health)
            .get(id)
            .cloned()
            .unwrap_or_else(|| json!({ "state": "idle" }))
    }

    /// Forces the next tick to refresh `topic` (after an action).
    pub fn stale(&self, topic: &str) {
        lock(&self.fetched).retain(|k, _| *k != topic);
    }

    pub(crate) fn want_live(&self) {
        *lock(&self.live_until) = now_ms() + LINGER_MS;
    }
}

/// Saves secrets to the owner-only file.
pub fn save_secrets(st: &AppState) {
    let s = lock(&st.integrations.secrets).to_toml();
    if let Err(e) = crate::files::write_private(&st.data_dir.join("secrets.toml"), s.as_bytes()) {
        tracing::error!("could not save secrets: {e}");
    }
}

fn wanted_topics(st: &AppState) -> HashSet<String> {
    let g = st.lock();
    g.conns
        .values()
        .flatten()
        .flat_map(|c| c.topics.iter().filter(|t| is_topic(t)).cloned())
        .collect()
}

/// Refresh loop: every second, refresh the wanted topics that are due, and
/// keep live connections (MQTT, Bambu) up only while they are wanted.
pub async fn run(st: Shared) {
    let mut live: HashMap<String, tokio::task::JoinHandle<()>> = HashMap::new();
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        let wanted = wanted_topics(&st);
        let cfg: IntegrationsConfig = st.lock().config.integrations.clone();
        let now = now_ms();
        let live_wanted = *lock(&st.integrations.live_until) > now;

        // Live connections.
        let mut want_live: HashSet<String> = HashSet::new();
        if cfg.mqtt.enabled && !cfg.mqtt.host.is_empty() && (wanted.contains("mqtt") || live_wanted)
        {
            want_live.insert("mqtt".into());
        }
        if wanted.contains("printers") || live_wanted {
            for p in cfg
                .printers
                .iter()
                .filter(|p| p.enabled && p.kind == dockmo_core::integrations::PrinterKind::Bambu)
            {
                want_live.insert(format!("bambu:{}", p.id));
            }
        }
        live.retain(|k, h| {
            let keep = want_live.contains(k) && !h.is_finished();
            if !keep {
                h.abort();
                if k == "mqtt" {
                    *lock(&st.integrations.mqtt_tx) = None;
                } else if let Some(id) = k.strip_prefix("bambu:") {
                    lock(&st.integrations.bambu_tx).remove(id);
                }
            }
            keep
        });
        for k in want_live {
            live.entry(k.clone())
                .or_insert_with(|| tokio::spawn(services::live(st.clone(), k)));
        }

        // Polled topics.
        for (topic, every) in TOPICS {
            if !wanted.contains(*topic) {
                continue;
            }
            let every = if *topic == "sites" {
                cfg.sites.every_s.clamp(10, 3600)
            } else if *topic == "github" && !st.integrations.has_secret("github") {
                900 // 60 requests an hour without a token
            } else {
                *every
            };
            let due = lock(&st.integrations.fetched)
                .get(topic)
                .is_none_or(|t| now.saturating_sub(*t) >= every * 1000);
            if !due || !lock(&st.integrations.in_flight).insert(topic) {
                continue;
            }
            lock(&st.integrations.fetched).insert(topic, now);
            let st2 = st.clone();
            tokio::spawn(async move {
                let v = services::refresh(&st2, topic).await;
                lock(&st2.integrations.in_flight).remove(topic);
                crate::widgets::publish(&st2, vec![(topic.to_string(), v)]);
            });
        }
    }
}

/// Runs async integration code from an action handler (blocking pool).
pub(crate) fn block_on<F: std::future::Future>(f: F) -> F::Output {
    tokio::runtime::Handle::current().block_on(f)
}
