//! Dockmo listeners: the LAN HTTPS panel server and the localhost admin server.

pub mod actions;
pub mod admin;
pub mod ai;
pub mod ai_cli;
pub mod ai_hooks;
mod assets;
pub mod automation;
pub mod cert;
pub mod consent;
pub mod control;
pub mod desk;
pub mod everyday;
pub mod files;
mod http;
pub mod input;
pub mod integrations;
pub mod lan;
pub mod netinfo;
pub mod obs;
pub mod online;
mod phone;
pub mod photos;
pub mod radio;
mod same_user;
pub mod setup;
pub mod state;
pub mod templates;
pub mod update;
pub mod widgets;

use dockmo_core::now_ms;
use state::{AppState, Shared};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::path::PathBuf;
use std::time::Duration;
use tokio::net::TcpListener;

pub struct Options {
    pub data_dir: PathBuf,
    /// Overrides the configured LAN port (0 = any free port, for tests).
    pub port: Option<u16>,
    pub admin_port: Option<u16>,
    /// Address for the LAN listener; 0.0.0.0 normally, 127.0.0.1 in tests.
    pub bind: IpAddr,
    pub pc_name: Option<String>,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            data_dir: dockmo_core::config::data_dir(),
            port: None,
            admin_port: None,
            bind: IpAddr::V4(Ipv4Addr::UNSPECIFIED),
            pc_name: None,
        }
    }
}

pub struct Running {
    pub state: Shared,
    pub lan_addr: SocketAddr,
    pub admin_addr: SocketAddr,
}

pub type BoxError = Box<dyn std::error::Error + Send + Sync>;

/// Starts both listeners and background tasks on the current tokio runtime.
pub async fn start(opts: Options) -> Result<Running, BoxError> {
    let pc_name = opts.pc_name.unwrap_or_else(netinfo::local_name);
    let cfg_port = {
        let p = opts.data_dir.join("config.toml");
        std::fs::read_to_string(p)
            .ok()
            .and_then(|s| dockmo_core::config::Config::parse(&s).ok())
            .unwrap_or_default()
    };
    let want_port = opts.port.unwrap_or(cfg_port.port);
    let lan = TcpListener::bind((opts.bind, want_port))
        .await
        .map_err(|e| {
            format!("could not listen on port {want_port}: {e} (is Dockmo already running?)")
        })?;
    let lan_addr = lan.local_addr()?;
    let state = AppState::load(opts.data_dir, pc_name, lan_addr.port())?;

    // Admin: loopback only, IPv4 and (if available) IPv6 on the same port.
    let admin4 = match opts.admin_port.unwrap_or(cfg_port.admin_port) {
        0 if opts.admin_port.is_none() => {
            let usual = (Ipv4Addr::LOCALHOST, dockmo_core::config::DEFAULT_ADMIN_PORT);
            match TcpListener::bind(usual).await {
                Ok(l) => l,
                Err(e) => {
                    tracing::warn!(
                        "port {} is taken ({e}); the settings page gets another one this time",
                        usual.1
                    );
                    TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).await?
                }
            }
        }
        p => TcpListener::bind((Ipv4Addr::LOCALHOST, p)).await?,
    };
    let admin_addr = admin4.local_addr()?;
    *state.admin_port.write().unwrap_or_else(|e| e.into_inner()) = admin_addr.port();
    write_hook_info(&state, admin_addr.port());
    state.ai.load_limits(&state.data_dir);
    let admin_app =
        admin::router(state.clone()).into_make_service_with_connect_info::<admin::LocalPeer>();
    {
        let app = admin_app.clone();
        tokio::spawn(async move {
            let _ = axum::serve(admin4, app).await;
        });
    }
    if let Ok(admin6) = TcpListener::bind((Ipv6Addr::LOCALHOST, admin_addr.port())).await {
        tokio::spawn(async move {
            let _ = axum::serve(admin6, admin_app).await;
        });
    }

    tokio::spawn(lan::serve(lan, state.clone()));
    tokio::spawn(housekeeping(state.clone()));
    tokio::spawn(widgets::sampler(state.clone()));
    tokio::spawn(ai_cli::refresher(state.clone()));
    obs::start(state.clone());
    tokio::spawn(integrations::run(state.clone()));
    tokio::spawn(widgets::levels_loop(state.clone()));
    tokio::spawn(widgets::presence_loop(state.clone()));
    tokio::spawn(automation::watcher(state.clone()));
    update::started(&state);
    tokio::spawn(update::daily(state.clone()));
    Ok(Running {
        state,
        lan_addr,
        admin_addr,
    })
}

/// Every few seconds: expire approvals (tell waiting phones), and every 10 s
/// re-read network interfaces (IP change, Wi-Fi switch).
async fn housekeeping(st: Shared) {
    let mut tick: u64 = 0;
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        tick += 1;
        let expired = {
            let mut g = st.lock();
            let gone = g.approvals.expire(now_ms());
            let mut msgs = Vec::new();
            for r in &gone {
                for w in g.waiters.remove(&r.id).unwrap_or_default() {
                    let m = serde_json::to_string(&dockmo_core::protocol::ServerMsg::Result {
                        req: w.req,
                        ok: false,
                        error: Some("approval_timeout"),
                        data: None,
                    })
                    .unwrap_or_default();
                    msgs.push((w.tx, m));
                }
            }
            msgs
        };
        if !expired.is_empty() {
            for (tx, m) in expired {
                let _ = tx.try_send(state::Outgoing::Text(m));
            }
            st.notify();
        }
        if tick.is_multiple_of(5) {
            st.refresh_network();
        }
    }
}

/// Where `dockmo hook` finds the helper: admin port and a per-run secret.
/// Private file in the data folder (same user only).
pub const HOOK_INFO_FILE: &str = "hook.json";

fn write_hook_info(st: &AppState, port: u16) {
    let info = serde_json::json!({ "port": port, "token": st.ai.hook_token });
    if let Err(e) = files::write_private(
        &st.data_dir.join(HOOK_INFO_FILE),
        info.to_string().as_bytes(),
    ) {
        tracing::warn!("could not write {HOOK_INFO_FILE}: {e}");
    }
}

/// Tell phones the PC is going away (quit, sleep, shutdown).
pub fn announce_sleep(st: &AppState) {
    st.broadcast(
        &serde_json::to_string(&dockmo_core::protocol::ServerMsg::Sleeping).unwrap_or_default(),
    );
}
