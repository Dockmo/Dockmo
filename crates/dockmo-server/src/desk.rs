//! Desk View on this PC: the phone dock in a browser window on the computer
//! running Dockmo, with no pairing. It lives on the loopback-only settings
//! listener and rides on the settings login (admin session cookie), so only
//! someone who could already open settings can open it.
//!
//! Desk View acts as one built-in device ("This PC (Desk View)") so the usual
//! permission rules apply: risky actions still ask, and revoking it or "Lock
//! all phones" closes it like any phone. Desk View on another PC is simply a
//! browser paired like a phone; nothing here is involved.

use crate::http::{error, serve_asset};
use crate::state::{AppState, Shared};
use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{Request, State};
use axum::http::header::LOCATION;
use axum::http::{HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use dockmo_core::now_ms;
use dockmo_core::protocol::{MAX_CLIENT_MSG, PROTOCOL_VERSION};
use serde_json::json;
use std::net::{Ipv4Addr, SocketAddr};

pub const PREFIX: &str = "/desk";
/// Marks the built-in Desk View device (stored as its user agent).
pub const DEVICE_AGENT: &str = "dockmo-desk-view";
const DEVICE_NAME: &str = "This PC (Desk View)";

/// Paths that need the settings login (the rest are public panel files).
pub fn needs_login(path: &str) -> bool {
    path.starts_with("/desk/api/") || path == "/desk/ws"
}

pub fn routes() -> Router<Shared> {
    Router::new()
        .route("/desk", get(redirect))
        .route("/desk/api/info", get(info))
        .route(
            "/desk/api/photo/{album}/{n}",
            get(crate::photos::desk_photo),
        )
        .route("/desk/ws", get(ws_handler))
        .route("/desk/", get(asset))
        .route("/desk/{*rest}", get(asset))
}

async fn redirect() -> Response {
    let mut r = StatusCode::SEE_OTHER.into_response();
    r.headers_mut()
        .insert(LOCATION, HeaderValue::from_static("/desk/"));
    r
}

async fn asset(req: Request) -> Response {
    let path = req.uri().path();
    let rest = path.strip_prefix(PREFIX).unwrap_or("/");
    serve_asset(
        crate::assets::PANEL,
        if rest.is_empty() { "/" } else { rest },
    )
}

/// The Desk View device id, created on first use.
pub(crate) fn device_id(st: &AppState) -> Option<String> {
    let mut g = st.lock();
    if let Some(d) = g.devices.find_by_agent(DEVICE_AGENT) {
        return Some(d.id.clone());
    }
    // The key is thrown away: this device can never be used over the LAN.
    let (id, _key) = g.devices.add(DEVICE_NAME, DEVICE_AGENT, now_ms())?;
    // A computer screen: follow the window, don't rotate.
    g.devices
        .set_orientation(&id, dockmo_core::devices::Orientation::Auto);
    st.save_devices(&g);
    drop(g);
    st.changed.notify_waiters();
    Some(id)
}

async fn info(State(st): State<Shared>) -> Response {
    let paused = st.lock().config.paused;
    Json(json!({
        "app": "dockmo",
        "version": env!("CARGO_PKG_VERSION"),
        "protocol": PROTOCOL_VERSION,
        "pc_name": st.pc_name,
        "boot": st.boot,
        "paired": true,
        "desk": true,
        "device_name": DEVICE_NAME,
        "paused": paused,
        "server_time": now_ms(),
    }))
    .into_response()
}

async fn ws_handler(ws: WebSocketUpgrade, State(st): State<Shared>) -> Response {
    if st.lock().config.paused {
        return error(StatusCode::SERVICE_UNAVAILABLE, "paused");
    }
    let Some(id) = device_id(&st) else {
        return error(StatusCode::SERVICE_UNAVAILABLE, "too_many_devices");
    };
    let peer = SocketAddr::from((Ipv4Addr::LOCALHOST, 0));
    ws.max_message_size(MAX_CLIENT_MSG)
        .on_upgrade(move |socket| crate::lan::session(socket, st, id, peer))
        .into_response()
}
