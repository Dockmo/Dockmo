//! LAN listener: HTTPS panel, pairing API and the phone WebSocket.
//!
//! Order of checks for every connection:
//! 1. Peer address must pass the network policy, else the TCP connection is
//!    dropped before TLS.
//! 2. TLS handshake (10 s limit).
//! 3. Host header must be one of this computer's names (DNS rebinding).
//! 4. Origin must be our own origin for POST and WebSocket (CSRF).
//! 5. API and WebSocket need a valid device key cookie, except pairing.

use crate::actions::HOLD_MS;
use crate::http::{cookie, error, security_headers, serve_asset};
use crate::state::{AppState, Outgoing, Shared, Waiter};
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::{ConnectInfo, Request, State};
use axum::http::header::{HOST, ORIGIN, SET_COOKIE, USER_AGENT};
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use dockmo_core::netpolicy;
use dockmo_core::pairing::{BeginError, PollResult};
use dockmo_core::permissions::{decide, Decision};
use dockmo_core::protocol::{ClientMsg, ServerMsg, MAX_CLIENT_MSG, PROTOCOL_VERSION};
use dockmo_core::{crypto, now_ms};
use hyper::body::Incoming;
use hyper_util::rt::TokioIo;
use serde::Deserialize;
use serde_json::json;
use std::net::SocketAddr;
use std::time::Duration;
use tokio::net::TcpListener;
use tokio::sync::mpsc;
use tower_service::Service;

pub const KEY_COOKIE: &str = "__Host-dockmo";
/// Chrome caps cookie lifetime at 400 days; the panel refreshes it on load.
const KEY_MAX_AGE: u64 = 400 * 24 * 3600;
/// Phones in background tabs get their timers throttled (M0): allow long
/// silence before dropping a socket.
const IDLE_TIMEOUT: Duration = Duration::from_secs(90);

pub fn router(state: Shared) -> Router {
    Router::new()
        .route("/api/info", get(info))
        .route("/api/pair/begin", post(pair_begin))
        .route("/api/pair/poll", post(pair_poll))
        .route("/api/unpair", post(unpair))
        .route("/ws", get(ws_handler))
        .route("/addons/{id}/{*path}", get(crate::automation::addon_file))
        // Push API from other devices: off unless turned on, LAN tokens only.
        .route(
            "/ext/v1/values",
            get(crate::automation::ext_values_get).post(crate::automation::ext_values),
        )
        .route("/ext/v1/notify", post(crate::automation::ext_notify))
        .route("/ext/v1/page", post(crate::automation::ext_page))
        .route("/ext/v1/hook/{name}", post(crate::automation::ext_hook))
        .route("/api/photo/{album}/{n}", get(crate::photos::lan_photo))
        .route("/radio/{n}", get(crate::radio::stream))
        .fallback(get(asset))
        .layer(axum::extract::DefaultBodyLimit::max(64 * 1024))
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
}

/// Accept loop. Runs until the listener fails.
pub async fn serve(listener: TcpListener, state: Shared) {
    let app = router(state.clone());
    loop {
        let (tcp, peer) = match listener.accept().await {
            Ok(x) => x,
            Err(e) => {
                tracing::warn!("accept error: {e}");
                tokio::time::sleep(Duration::from_millis(50)).await;
                continue;
            }
        };
        if !state.policy_allows(peer.ip()) {
            tracing::info!("refused connection from {peer} (not a local address)");
            drop(tcp);
            continue;
        }
        let acceptor = state
            .net
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .acceptor
            .clone();
        let router = app.clone();
        tokio::spawn(async move {
            let stream =
                match tokio::time::timeout(Duration::from_secs(10), acceptor.accept(tcp)).await {
                    Ok(Ok(s)) => s,
                    // Normal while a phone is still on the certificate warning.
                    _ => return,
                };
            let svc = hyper::service::service_fn(move |mut req: hyper::Request<Incoming>| {
                req.extensions_mut().insert(ConnectInfo(peer));
                router.clone().call(req)
            });
            let _ = hyper::server::conn::http1::Builder::new()
                .timer(hyper_util::rt::TokioTimer::new())
                .header_read_timeout(Duration::from_secs(15))
                .serve_connection(TokioIo::new(stream), svc)
                .with_upgrades()
                .await;
        });
    }
}

fn host_of(headers: &HeaderMap) -> Option<String> {
    headers
        .get(HOST)
        .and_then(|h| h.to_str().ok())
        .map(|s| s.trim().to_ascii_lowercase())
}

async fn guard(State(st): State<Shared>, req: Request, next: Next) -> Response {
    let host = {
        let net = st.net.read().unwrap_or_else(|e| e.into_inner());
        host_of(req.headers()).filter(|h| netpolicy::host_allowed(h, &net.lan_hosts))
    };
    let Some(host) = host else {
        return error(StatusCode::MISDIRECTED_REQUEST, "unknown_host");
    };
    let path = req.uri().path().to_string();
    if path.starts_with(crate::automation::EXT_PREFIX) {
        // Push API from other devices (programs, not browsers): the handlers
        // refuse an Origin header, check the toggle and a LAN token.
        let mut resp = next.run(req).await;
        security_headers(&mut resp, "default-src 'none'; frame-ancestors 'none'");
        return resp;
    }
    if req.method() != Method::GET && req.method() != Method::HEAD || path == "/ws" {
        let ok = req
            .headers()
            .get(ORIGIN)
            .and_then(|h| h.to_str().ok())
            .is_some_and(|o| netpolicy::origin_allowed(o, "https", &host));
        if !ok {
            return error(StatusCode::FORBIDDEN, "bad_origin");
        }
    }
    let mut resp = next.run(req).await;
    if path.starts_with(crate::automation::ADDON_PREFIX) {
        crate::automation::addon_headers(
            &mut resp,
            &format!("https://{host}"),
            crate::automation::ADDON_PREFIX,
            &path,
        );
        return resp;
    }
    let csp = format!(
        "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; \
         media-src 'self' blob:; connect-src 'self' wss://{host}; worker-src 'none'; \
         manifest-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; \
         frame-ancestors 'none'"
    );
    security_headers(&mut resp, &csp);
    resp
}

async fn asset(req: Request) -> Response {
    serve_asset(crate::assets::PANEL, req.uri().path())
}

fn key_cookie(value: &str, max_age: u64) -> HeaderValue {
    HeaderValue::from_str(&format!(
        "{KEY_COOKIE}={value}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age={max_age}"
    ))
    .expect("cookie is ASCII")
}

/// Device id for the key cookie, if it is valid.
pub(crate) fn device_of(st: &AppState, headers: &HeaderMap) -> Option<(String, String)> {
    let key = cookie(headers, KEY_COOKIE)?;
    let g = st.lock();
    g.devices.verify(&key).map(|d| (d.id.clone(), key))
}

async fn info(State(st): State<Shared>, headers: HeaderMap) -> Response {
    let paired = device_of(&st, &headers);
    let (spki, cert) = {
        let net = st.net.read().unwrap_or_else(|e| e.into_inner());
        (
            crypto::b64(&net.spki),
            crate::cert::colon_hex(&net.cert_sha256),
        )
    };
    let paused = st.lock().config.paused;
    let device_name = paired
        .as_ref()
        .and_then(|(id, _)| st.lock().devices.get(id).map(|d| d.name.clone()));
    let mut resp = Json(json!({
        "app": "dockmo",
        "version": env!("CARGO_PKG_VERSION"),
        "protocol": PROTOCOL_VERSION,
        "pc_name": st.pc_name,
        "boot": st.boot,
        "fingerprint": spki,
        "cert_sha256": cert,
        "paired": paired.is_some(),
        "device_name": device_name,
        "paused": paused,
        "server_time": now_ms(),
    }))
    .into_response();
    if let Some((_, key)) = paired {
        // Refresh the cookie lifetime.
        resp.headers_mut()
            .insert(SET_COOKIE, key_cookie(&key, KEY_MAX_AGE));
    }
    resp
}

#[derive(Deserialize)]
struct BeginReq {
    code: String,
    nonce: String,
    #[serde(default)]
    name: String,
}

async fn pair_begin(
    State(st): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    Json(body): Json<BeginReq>,
) -> Response {
    let ua = headers
        .get(USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("");
    let res = {
        let mut g = st.lock();
        g.pairing
            .begin(peer.ip(), &body.code, &body.nonce, &body.name, ua, now_ms())
    };
    match res {
        Ok(ok) => {
            tracing::info!("pairing request from {peer}, check code {}", ok.check_code);
            st.notify();
            let fp = crypto::b64(&st.net.read().unwrap_or_else(|e| e.into_inner()).spki);
            Json(json!({
                "pending_token": ok.pending_token,
                "pc_nonce": ok.pc_nonce,
                "fingerprint": fp,
                "pc_name": st.pc_name,
            }))
            .into_response()
        }
        Err(e) => {
            tracing::info!("pairing attempt from {peer} refused: {e:?}");
            st.notify();
            let (status, code) = match e {
                BeginError::RateLimited => (StatusCode::TOO_MANY_REQUESTS, "rate_limited"),
                BeginError::NoOffer => (StatusCode::GONE, "no_offer"),
                BeginError::Expired => (StatusCode::GONE, "expired"),
                BeginError::WrongCode => (StatusCode::FORBIDDEN, "wrong_code"),
                BeginError::LockedOut => (StatusCode::GONE, "locked_out"),
                BeginError::TooManyPending => (StatusCode::TOO_MANY_REQUESTS, "too_many_pending"),
                BeginError::BadInput => (StatusCode::BAD_REQUEST, "bad_input"),
            };
            error(status, code)
        }
    }
}

#[derive(Deserialize)]
struct PollReq {
    pending_token: String,
}

async fn pair_poll(
    State(st): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    Json(body): Json<PollReq>,
) -> Response {
    // Wait up to 20 s for a decision (long poll), checking every 500 ms.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(20);
    loop {
        let res = st.lock().pairing.poll(&body.pending_token, now_ms());
        match res {
            PollResult::Waiting if tokio::time::Instant::now() < deadline => {
                let _ =
                    tokio::time::timeout(Duration::from_millis(500), st.changed.notified()).await;
            }
            PollResult::Waiting => return Json(json!({ "state": "waiting" })).into_response(),
            PollResult::Denied => return Json(json!({ "state": "denied" })).into_response(),
            PollResult::Unknown => return error(StatusCode::GONE, "unknown"),
            PollResult::Confirmed { name, user_agent } => {
                let added = {
                    let mut g = st.lock();
                    let r = g.devices.add(&name, &user_agent, now_ms());
                    if let Some((id, _)) = &r {
                        g.devices.touch(id, &peer.ip().to_string(), now_ms());
                        st.save_devices(&g);
                    }
                    r
                };
                st.notify();
                return match added {
                    Some((id, key)) => {
                        tracing::info!("paired new device {name} ({id}) from {peer}");
                        let mut resp = Json(
                            json!({ "state": "paired", "device_id": id, "device_name": name }),
                        )
                        .into_response();
                        resp.headers_mut()
                            .insert(SET_COOKIE, key_cookie(&key, KEY_MAX_AGE));
                        resp
                    }
                    None => error(StatusCode::INSUFFICIENT_STORAGE, "too_many_devices"),
                };
            }
        }
    }
}

/// The phone forgets this PC: revoke its own key.
async fn unpair(State(st): State<Shared>, headers: HeaderMap) -> Response {
    let Some((id, _)) = device_of(&st, &headers) else {
        return error(StatusCode::UNAUTHORIZED, "not_paired");
    };
    {
        let mut g = st.lock();
        g.devices.revoke(&id);
        AppState::kick_device(&mut g, &id, &json!({"t": "revoked"}).to_string());
        st.save_devices(&g);
    }
    st.notify();
    let mut resp = Json(json!({ "ok": true })).into_response();
    resp.headers_mut().insert(SET_COOKIE, key_cookie("", 0));
    resp
}

async fn ws_handler(
    ws: WebSocketUpgrade,
    State(st): State<Shared>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> Response {
    let Some((device_id, _)) = device_of(&st, &headers) else {
        return error(StatusCode::UNAUTHORIZED, "not_paired");
    };
    if st.lock().config.paused {
        return error(StatusCode::SERVICE_UNAVAILABLE, "paused");
    }
    ws.max_message_size(MAX_CLIENT_MSG)
        .on_upgrade(move |socket| session(socket, st, device_id, peer))
        .into_response()
}

fn text(msg: &ServerMsg<'_>) -> String {
    serde_json::to_string(msg).unwrap_or_default()
}

pub(crate) async fn session(
    mut socket: WebSocket,
    st: Shared,
    device_id: String,
    peer: SocketAddr,
) {
    let (tx, mut rx) = mpsc::channel::<Outgoing>(64);
    let conn_id = st.add_conn(&device_id, tx.clone());
    let (name, orientation) = {
        let mut g = st.lock();
        g.devices
            .touch(&device_id, &peer.ip().to_string(), now_ms());
        st.save_devices(&g);
        g.devices
            .get(&device_id)
            .map(|d| (d.name.clone(), d.orientation))
            .unwrap_or_default()
    };
    tracing::info!("phone connected: {name} ({peer})");
    let hello = text(&ServerMsg::Hello {
        v: PROTOCOL_VERSION,
        boot: st.boot,
        device_id: &device_id,
        device_name: &name,
        pc_name: &st.pc_name,
        orientation,
    });
    let layout = {
        let g = st.lock();
        let public = g.layout.public();
        text(&ServerMsg::Layout { layout: &public })
    };
    if socket.send(Message::Text(hello.into())).await.is_err()
        || socket.send(Message::Text(layout.into())).await.is_err()
    {
        st.remove_conn(&device_id, conn_id);
        return;
    }
    let mut last_touch = now_ms();
    loop {
        tokio::select! {
            out = rx.recv() => match out {
                Some(Outgoing::Text(t)) => {
                    if socket.send(Message::Text(t.into())).await.is_err() { break; }
                }
                Some(Outgoing::Close(t)) => {
                    let _ = socket.send(Message::Text(t.into())).await;
                    let _ = socket.send(Message::Close(None)).await;
                    break;
                }
                None => break,
            },
            incoming = tokio::time::timeout(IDLE_TIMEOUT, socket.recv()) => match incoming {
                Err(_) => { tracing::info!("phone {name}: silent for 90 s, closing"); break; }
                Ok(None) | Ok(Some(Err(_))) | Ok(Some(Ok(Message::Close(_)))) => break,
                Ok(Some(Ok(Message::Text(t)))) => {
                    // The device may have been revoked meanwhile.
                    if st.lock().devices.get(&device_id).is_none() { break; }
                    let now = now_ms();
                    if now - last_touch > 30_000 {
                        st.lock().devices.touch(&device_id, &peer.ip().to_string(), now);
                        last_touch = now;
                    }
                    match serde_json::from_str::<ClientMsg>(t.as_str()) {
                        Ok(ClientMsg::Ping { n }) => {
                            let reply = text(&ServerMsg::Pong { n, server: now });
                            if socket.send(Message::Text(reply.into())).await.is_err() { break; }
                        }
                        Ok(ClientMsg::Sub { topics }) => {
                            let (cached, new_topics) = {
                                let mut g = st.lock();
                                let grants = g.devices.get(&device_id).map(|d| d.grants.clone()).unwrap_or_default();
                                let allowed = crate::widgets::allowed_topics(&grants, &topics);
                                let mut new_topics = std::collections::HashSet::new();
                                if let Some(c) = g.conns.get_mut(&device_id).and_then(|v| v.iter_mut().find(|c| c.id == conn_id)) {
                                    new_topics = allowed.difference(&c.topics).cloned().collect();
                                    c.topics = allowed;
                                }
                                (crate::widgets::cached(&g, &new_topics), new_topics)
                            };
                            let mut cached = cached;
                            cached.extend(crate::automation::cached(&st, &new_topics));
                            let mut failed = false;
                            for m in cached {
                                if socket.send(Message::Text(m.into())).await.is_err() { failed = true; break; }
                            }
                            if failed { break; }
                        }
                        Ok(ClientMsg::Screen(s)) => {
                            let changed = {
                                let mut g = st.lock();
                                let c = g.devices.set_screen(&device_id, s);
                                if c { st.save_devices(&g); }
                                c
                            };
                            if changed { st.notify(); }
                        }
                        Ok(ClientMsg::Action { req, action, args, held_ms }) => {
                            let reply = handle_action(&st, &device_id, conn_id, &tx, req, &action, args, held_ms);
                            if let Some(r) = reply {
                                if socket.send(Message::Text(r.into())).await.is_err() { break; }
                            }
                        }
                        Err(_) => {
                            let r = text(&ServerMsg::Result { req: 0, ok: false, error: Some("bad_message"), data: None });
                            if socket.send(Message::Text(r.into())).await.is_err() { break; }
                        }
                    }
                }
                Ok(Some(Ok(_))) => {}
            },
        }
    }
    {
        let mut g = st.lock();
        g.devices
            .touch(&device_id, &peer.ip().to_string(), now_ms());
        if g.devices.get(&device_id).is_some() {
            st.save_devices(&g);
        }
    }
    st.remove_conn(&device_id, conn_id);
    crate::input::release_all();
    tracing::info!("phone disconnected: {name} ({peer})");
}

/// Runs an action now, refuses it, or queues it for approval on the PC.
#[allow(clippy::too_many_arguments)]
pub(crate) fn handle_action(
    st: &Shared,
    device_id: &str,
    conn_id: u64,
    tx: &mpsc::Sender<Outgoing>,
    req: u64,
    action: &str,
    mut args: serde_json::Value,
    held_ms: u64,
) -> Option<String> {
    // Only the server sets the hold time seen by handlers.
    if args.is_null() {
        args = serde_json::json!({});
    }
    if let Some(o) = args.as_object_mut() {
        o.insert("_held_ms".into(), serde_json::json!(held_ms));
        o.insert("_device".into(), serde_json::json!(device_id));
        o.insert("_conn".into(), serde_json::json!(conn_id));
    } else {
        return Some(text(&ServerMsg::Result {
            req,
            ok: false,
            error: Some("bad_args"),
            data: None,
        }));
    }
    let fail = |e: &str| {
        Some(text(&ServerMsg::Result {
            req,
            ok: false,
            error: Some(e),
            data: None,
        }))
    };
    let Some(def) = st.registry.get(action) else {
        return fail("unknown_action");
    };
    if def.ability.needs_hold_to_confirm() && held_ms < HOLD_MS {
        return fail("hold_to_confirm");
    }
    let mut g = st.lock();
    let Some(dev) = g.devices.get(device_id) else {
        return fail("not_paired");
    };
    match decide(&dev.grants, def.ability) {
        Decision::Deny => fail("not_allowed"),
        Decision::Allow => {
            drop(g);
            spawn_run(st.clone(), def, req, args, tx.clone());
            None
        }
        Decision::Ask
            if def.ability.is_continuous()
                && g.conns
                    .get(device_id)
                    .and_then(|v| v.iter().find(|c| c.id == conn_id))
                    .is_some_and(|c| c.session_grants.contains(&def.ability)) =>
        {
            drop(g);
            spawn_run(st.clone(), def, req, args, tx.clone());
            None
        }
        // Streamed input (req 0) while not yet approved: drop it rather than
        // queue a burst to replay after approval.
        Decision::Ask if req == 0 && crate::actions::is_inline(def) => None,
        Decision::Ask => {
            let name = dev.name.clone();
            let (id, _) = g
                .approvals
                .request(device_id, &name, def.ability, def.id, now_ms());
            g.waiters.entry(id).or_default().push(Waiter {
                conn_id,
                device_id: device_id.to_string(),
                tx: tx.clone(),
                req,
                action: def.id.to_string(),
                args,
            });
            drop(g);
            st.notify();
            tracing::info!(
                "{name} asks to use {:?} ({}); approve on the PC",
                def.ability,
                def.id
            );
            Some(text(&ServerMsg::Approval {
                req,
                state: "waiting",
            }))
        }
    }
}

/// Runs an action off the async threads (it may start programs or press keys)
/// and sends the result to the phone.
pub(crate) fn spawn_run(
    st: Shared,
    def: &'static crate::actions::ActionDef,
    req: u64,
    args: serde_json::Value,
    tx: mpsc::Sender<Outgoing>,
) {
    if crate::actions::is_inline(def) {
        // Only queues the input, so it is quick; running it here keeps order.
        match (def.handler)(&st, &args) {
            // Streamed events (req 0) get no reply when they worked.
            Ok(_) if req == 0 => {}
            r => {
                let _ = tx.try_send(Outgoing::Text(result_msg(def, req, r)));
            }
        }
        return;
    }
    tokio::task::spawn_blocking(move || {
        let msg = run(&st, def, req, &args);
        let _ = tx.blocking_send(Outgoing::Text(msg));
    });
}

pub(crate) fn run(
    st: &AppState,
    def: &crate::actions::ActionDef,
    req: u64,
    args: &serde_json::Value,
) -> String {
    result_msg(def, req, (def.handler)(st, args))
}

fn result_msg(
    def: &crate::actions::ActionDef,
    req: u64,
    r: Result<serde_json::Value, String>,
) -> String {
    match r {
        Ok(data) => text(&ServerMsg::Result {
            req,
            ok: true,
            error: None,
            data: Some(data),
        }),
        Err(e) if e == "hold_to_confirm" => text(&ServerMsg::Result {
            req,
            ok: false,
            error: Some("hold_to_confirm"),
            data: None,
        }),
        Err(e) => {
            tracing::warn!("action {} failed: {e}", def.id);
            text(&ServerMsg::Result {
                req,
                ok: false,
                error: Some("action_failed"),
                data: Some(serde_json::json!({ "detail": e })),
            })
        }
    }
}
