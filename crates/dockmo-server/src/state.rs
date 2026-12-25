//! Shared helper state: config, devices, pairing, approvals, live
//! connections, and the current network view (names, cert, policy).

use crate::actions::Registry;
use crate::cert::{self, CertBundle};
use crate::files::write_private;
use crate::netinfo::{self, Iface};
use dockmo_core::config::Config;
use dockmo_core::devices::DeviceStore;
use dockmo_core::layout::Layout;
use dockmo_core::netpolicy::{self, NetPolicy};
use dockmo_core::pairing::Pairing;
use dockmo_core::permissions::Approvals;
use dockmo_core::{crypto, now_ms};
use std::collections::{HashMap, HashSet};
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, RwLock};
use tokio::sync::{mpsc, Notify};

pub type Shared = Arc<AppState>;

/// Messages queued to one phone connection.
#[derive(Debug)]
pub enum Outgoing {
    Text(String),
    /// Send this text, then close the socket.
    Close(String),
}

pub struct Conn {
    pub id: u64,
    pub tx: mpsc::Sender<Outgoing>,
    /// Data topics this connection subscribed to (already permission-checked).
    pub topics: HashSet<String>,
    /// Continuous abilities allowed "once" for this connection only.
    pub session_grants: HashSet<dockmo_core::permissions::Ability>,
}

/// One action waiting for an approval on the PC.
pub struct Waiter {
    pub conn_id: u64,
    pub device_id: String,
    pub tx: mpsc::Sender<Outgoing>,
    pub req: u64,
    pub action: String,
    pub args: serde_json::Value,
}

pub struct Inner {
    pub config: Config,
    pub devices: DeviceStore,
    pub pairing: Pairing,
    pub approvals: Approvals,
    pub waiters: HashMap<String, Vec<Waiter>>,
    pub conns: HashMap<String, Vec<Conn>>,
    pub layout: Layout,
    /// Last value per data topic, sent to new subscribers right away.
    pub last_data: HashMap<String, serde_json::Value>,
    /// Push-to-talk holder (device id, connection id). The mic is muted again
    /// when that connection goes away while still holding.
    pub ptt: Option<(String, u64)>,
    next_conn: u64,
}

pub struct NetView {
    pub ifaces: Vec<Iface>,
    pub policy: NetPolicy,
    pub advertised: Vec<IpAddr>,
    pub lan_hosts: HashSet<String>,
    pub spki: [u8; 32],
    pub cert_sha256: [u8; 32],
    pub acceptor: tokio_rustls::TlsAcceptor,
}

/// Admin login: one-time links (10 min) that turn into session cookies.
#[derive(Default)]
pub struct AdminAuth {
    links: Vec<(String, u64)>,
    sessions: HashSet<String>,
    last_open_ms: u64,
}

/// Long enough to copy the link printed at startup; still single use.
pub const ADMIN_LINK_TTL_MS: u64 = 10 * 60_000;

impl AdminAuth {
    pub fn mint_link_token(&mut self, now: u64) -> String {
        self.links.retain(|(_, exp)| *exp > now);
        let t = crypto::random_token(32);
        self.links
            .push((crypto::hash_token(&t), now + ADMIN_LINK_TTL_MS));
        t
    }

    /// Uses up a link token and returns a new session token.
    pub fn redeem(&mut self, token: &str, now: u64) -> Option<String> {
        self.links.retain(|(_, exp)| *exp > now);
        let h = crypto::hash_token(token);
        let i = self
            .links
            .iter()
            .position(|(lh, _)| crypto::ct_eq(lh.as_bytes(), h.as_bytes()))?;
        self.links.remove(i);
        let s = crypto::random_token(32);
        if self.sessions.len() > 64 {
            self.sessions.clear();
        }
        self.sessions.insert(crypto::hash_token(&s));
        Some(s)
    }

    /// Limits how often the signed-out page can open browser tabs.
    pub fn may_open(&mut self, now: u64) -> bool {
        let ok = now.saturating_sub(self.last_open_ms) >= 2_000;
        if ok {
            self.last_open_ms = now;
        }
        ok
    }

    pub fn valid_session(&self, token: &str) -> bool {
        self.sessions.contains(&crypto::hash_token(token))
    }
}

pub struct AppState {
    pub data_dir: PathBuf,
    pub pc_name: String,
    pub boot: u64,
    pub inner: Mutex<Inner>,
    pub net: RwLock<NetView>,
    pub admin: Mutex<AdminAuth>,
    pub admin_port: RwLock<u16>,
    pub lan_port: RwLock<u16>,
    pub registry: Registry,
    pub obs: crate::obs::ObsHandle,
    /// AI coding sessions, usage and hook prompts.
    pub ai: crate::ai::Ai,
    /// Push API tokens, rules, add-ons (v0.5).
    pub auto: crate::automation::Auto,
    /// Notes, counters, agenda, photos and the optional internet widgets.
    pub ed: crate::everyday::Everyday,
    /// v0.4 integrations: secrets, health, live connections.
    pub integrations: crate::integrations::Hub,
    /// Last opt-in CLI limit read per tool.
    pub ai_cli: crate::ai_cli::CliStatus,
    /// Looking for and installing new versions.
    pub update: crate::update::Updates,
    /// Installing, removing and quitting this copy.
    pub setup: crate::setup::Setup,
    /// Woken when anything the admin page shows changes.
    pub changed: Notify,
    /// Asks the main program to open the settings page in the browser.
    pub open_settings: Notify,
}

impl AppState {
    pub fn load(
        data_dir: PathBuf,
        pc_name: String,
        lan_port: u16,
    ) -> Result<Shared, Box<dyn std::error::Error + Send + Sync>> {
        crate::files::ensure_private_dir(&data_dir)?;
        let integrations = crate::integrations::Hub::load(&data_dir);
        let config = match std::fs::read_to_string(data_dir.join("config.toml")) {
            Ok(s) => Config::parse(&s).map_err(|e| format!("config.toml: {e}"))?,
            Err(_) => Config::default(),
        };
        let devices = match std::fs::read_to_string(data_dir.join("devices.json")) {
            Ok(s) => DeviceStore::from_json(&s).map_err(|e| format!("devices.json: {e}"))?,
            Err(_) => DeviceStore::default(),
        };
        let layout = match std::fs::read_to_string(data_dir.join("layout.json")) {
            Ok(s) => Layout::from_json(&s).map_err(|e| format!("layout.json: {e}"))?,
            Err(_) => crate::templates::default_layout(),
        };
        let auto = crate::automation::Auto::load(&data_dir)?;
        let update = crate::update::Updates::load(&data_dir);
        let ed = crate::everyday::Everyday::load(&data_dir);
        let policy = config.net_policy();
        let ifaces = netinfo::interfaces();
        let (view, _) = build_net_view(&data_dir, &pc_name, lan_port, ifaces, policy)?;
        let spki = view.spki.to_vec();
        Ok(Arc::new(AppState {
            data_dir,
            pc_name,
            boot: now_ms(),
            inner: Mutex::new(Inner {
                config,
                devices,
                pairing: Pairing::new(spki),
                approvals: Approvals::default(),
                waiters: HashMap::new(),
                conns: HashMap::new(),
                layout,
                last_data: HashMap::new(),
                ptt: None,
                next_conn: 1,
            }),
            net: RwLock::new(view),
            admin: Mutex::new(AdminAuth::default()),
            admin_port: RwLock::new(0),
            lan_port: RwLock::new(lan_port),
            registry: Registry::default(),
            obs: Default::default(),
            ai: crate::ai::Ai::default(),
            auto,
            ed,
            integrations,
            ai_cli: crate::ai_cli::CliStatus::default(),
            update,
            setup: crate::setup::Setup::load(),
            changed: Notify::new(),
            open_settings: Notify::new(),
        }))
    }

    pub fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn save_devices(&self, inner: &Inner) {
        if let Err(e) = write_private(
            &self.data_dir.join("devices.json"),
            inner.devices.to_json().as_bytes(),
        ) {
            tracing::error!("could not save devices: {e}");
        }
    }

    pub fn save_layout(&self, inner: &Inner) {
        let data = serde_json::to_string_pretty(&inner.layout).unwrap_or_default();
        if let Err(e) = write_private(&self.data_dir.join("layout.json"), data.as_bytes()) {
            tracing::error!("could not save layout: {e}");
        }
    }

    /// Sends the public layout to every phone.
    pub fn push_layout(&self) {
        let g = self.lock();
        let public = g.layout.public();
        let msg =
            serde_json::to_string(&dockmo_core::protocol::ServerMsg::Layout { layout: &public })
                .unwrap_or_default();
        for conns in g.conns.values() {
            for c in conns {
                let _ = c.tx.try_send(Outgoing::Text(msg.clone()));
            }
        }
    }

    pub fn save_config(&self, inner: &Inner) {
        if let Err(e) = write_private(
            &self.data_dir.join("config.toml"),
            inner.config.to_toml().as_bytes(),
        ) {
            tracing::error!("could not save config: {e}");
        }
    }

    pub fn notify(&self) {
        self.changed.notify_waiters();
    }

    /// Recomputes interfaces, policy, accepted hosts and (if names changed) the
    /// certificate. Returns true if anything changed.
    pub fn refresh_network(&self) -> bool {
        let policy = self.lock().config.net_policy();
        let ifaces = netinfo::interfaces();
        {
            let net = self.net.read().unwrap_or_else(|e| e.into_inner());
            if net.ifaces == ifaces
                && net.policy.allow_vpn == policy.allow_vpn
                && net.policy.trusted == policy.trusted
            {
                return false;
            }
        }
        let port = *self.lan_port.read().unwrap_or_else(|e| e.into_inner());
        match build_net_view(&self.data_dir, &self.pc_name, port, ifaces, policy) {
            Ok((view, reissued)) => {
                if reissued {
                    tracing::info!("network changed; certificate re-issued (same key, phones may see the warning again)");
                }
                tracing::info!("phones can connect at: {:?}", view.advertised);
                *self.net.write().unwrap_or_else(|e| e.into_inner()) = view;
                self.notify();
                true
            }
            Err(e) => {
                tracing::error!("network refresh failed: {e}");
                false
            }
        }
    }

    pub fn policy_allows(&self, ip: IpAddr) -> bool {
        self.net
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .policy
            .allows(ip)
    }

    // ---- connections ----

    pub fn add_conn(&self, device_id: &str, tx: mpsc::Sender<Outgoing>) -> u64 {
        let mut g = self.lock();
        let id = g.next_conn;
        g.next_conn += 1;
        g.conns
            .entry(device_id.to_string())
            .or_default()
            .push(Conn {
                id,
                tx,
                topics: HashSet::new(),
                session_grants: HashSet::new(),
            });
        drop(g);
        self.notify();
        id
    }

    pub fn remove_conn(&self, device_id: &str, conn_id: u64) {
        let mut g = self.lock();
        if let Some(v) = g.conns.get_mut(device_id) {
            v.retain(|c| c.id != conn_id);
            if v.is_empty() {
                g.conns.remove(device_id);
            }
        }
        for ws in g.waiters.values_mut() {
            ws.retain(|w| w.conn_id != conn_id);
        }
        let release_ptt = g.ptt.as_ref().is_some_and(|(_, c)| *c == conn_id);
        if release_ptt {
            g.ptt = None;
        }
        drop(g);
        if release_ptt {
            tracing::info!("push-to-talk released: phone disconnected while holding");
            std::thread::spawn(|| {
                if let Err(e) = dockmo_platform::audio::set_mic_mute(true) {
                    tracing::warn!("could not mute the mic again: {e}");
                }
            });
        }
        self.notify();
    }

    /// Sends a final message to every connection of a device and closes them.
    pub fn kick_device(inner: &mut Inner, device_id: &str, msg: &str) {
        if let Some(conns) = inner.conns.remove(device_id) {
            for c in conns {
                let _ = c.tx.try_send(Outgoing::Close(msg.to_string()));
            }
        }
        inner.approvals.drop_device(device_id);
        for ws in inner.waiters.values_mut() {
            ws.retain(|w| w.device_id != device_id);
        }
    }

    pub fn kick_all(inner: &mut Inner, msg: &str) {
        let ids: Vec<String> = inner.conns.keys().cloned().collect();
        for id in ids {
            if let Some(conns) = inner.conns.remove(&id) {
                for c in conns {
                    let _ = c.tx.try_send(Outgoing::Close(msg.to_string()));
                }
            }
        }
    }

    pub fn broadcast(&self, msg: &str) {
        let g = self.lock();
        for conns in g.conns.values() {
            for c in conns {
                let _ = c.tx.try_send(Outgoing::Text(msg.to_string()));
            }
        }
    }

    /// The settings address, if it stays the same between runs.
    pub fn bookmark_url(&self) -> Option<String> {
        let port = *self.admin_port.read().unwrap_or_else(|e| e.into_inner());
        let chosen = self.lock().config.admin_port;
        (port == chosen || port == dockmo_core::config::DEFAULT_ADMIN_PORT)
            .then(|| format!("http://127.0.0.1:{port}"))
    }

    /// A one-time link that opens the settings page and logs in.
    pub fn admin_link(&self) -> String {
        let t = self
            .admin
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .mint_link_token(now_ms());
        let port = *self.admin_port.read().unwrap_or_else(|e| e.into_inner());
        format!("http://127.0.0.1:{port}/login#t={t}")
    }
}

fn build_net_view(
    data_dir: &std::path::Path,
    pc_name: &str,
    port: u16,
    ifaces: Vec<Iface>,
    policy: NetPolicy,
) -> Result<(NetView, bool), Box<dyn std::error::Error + Send + Sync>> {
    let advertised = netinfo::advertised(&ifaces, &policy);
    // Host check accepts every address of this computer, not only advertised
    // ones; the peer filter decides who may connect.
    let all_ips: Vec<IpAddr> = ifaces.iter().map(|i| IpAddr::V4(i.ip)).collect();
    let lan_hosts = netpolicy::allowed_hosts(&all_ips, Some(pc_name), port);
    let mut sans: Vec<String> = vec![
        "localhost".into(),
        "127.0.0.1".into(),
        format!("{pc_name}.local"),
    ];
    sans.extend(advertised.iter().map(|ip| ip.to_string()));
    let bundle: CertBundle = cert::load_or_create(data_dir, &sans)?;
    let acceptor = cert::tls_acceptor(&bundle)?;
    Ok((
        NetView {
            ifaces,
            policy,
            advertised,
            lan_hosts,
            spki: bundle.spki_sha256,
            cert_sha256: bundle.cert_sha256,
            acceptor,
        },
        bundle.reissued,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn admin_links_are_one_time() {
        let mut a = AdminAuth::default();
        let t = a.mint_link_token(0);
        let s = a.redeem(&t, 10).unwrap();
        assert!(a.valid_session(&s));
        assert!(a.redeem(&t, 11).is_none());
        let t2 = a.mint_link_token(0);
        assert!(a.redeem(&t2, ADMIN_LINK_TTL_MS).is_none(), "expired");
        assert!(!a.valid_session("nope"));
    }
}
