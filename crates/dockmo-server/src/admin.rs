//! Admin listener: settings for this computer only. Bound to 127.0.0.1 and
//! ::1; never reachable from the phone.
//!
//! Login: the tray (or terminal) opens `/login#t=<one-time token>`; the page
//! posts the token to `/api/login`, which sets an HttpOnly SameSite=Strict
//! session cookie. Every API call needs that cookie, an allowed Host, and for
//! POST a matching Origin.

use crate::http::{cookie, error, security_headers, serve_asset};
use crate::lan::spawn_run;
use crate::netinfo;
use crate::state::{AppState, Outgoing, Shared};
use axum::extract::connect_info::Connected;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::header::{HOST, ORIGIN, SET_COOKIE};
use axum::http::{HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::serve::IncomingStream;
use axum::{Json, Router};
use dockmo_core::netpolicy::{self, Subnet};
use dockmo_core::permissions::{Ability, Answer, Grant};
use dockmo_core::protocol::ServerMsg;
use dockmo_core::{crypto, now_ms};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashSet;
use std::net::SocketAddr;
use std::time::Duration;

const SESSION_COOKIE: &str = "dockmo_admin";
/// Peer address on this listener. Its own type, because the push API takes a
/// `ConnectInfo<SocketAddr>` to mean "came in over the LAN listener".
#[derive(Clone, Copy)]
pub struct LocalPeer(SocketAddr);

impl Connected<IncomingStream<'_, tokio::net::TcpListener>> for LocalPeer {
    fn connect_info(s: IncomingStream<'_, tokio::net::TcpListener>) -> Self {
        Self(*s.remote_addr())
    }
}

pub const HOOK_PATH: &str = "/hook/v1";
/// A second `dockmo` start asks the running one to open its settings here.
pub const OPEN_PATH: &str = "/hook/v1/open";
/// `dockmo --install` and `--uninstall` ask the running copy to quit.
pub const QUIT_PATH: &str = "/hook/v1/quit";
pub const HOOK_HEADER: &str = "x-dockmo-hook";

pub fn router(state: Shared) -> Router {
    Router::new()
        .route("/api/login", post(login))
        .route("/api/open", post(open_from_page))
        .route("/api/status", get(status))
        .route("/api/wait", get(wait))
        .route("/api/pair/start", post(pair_start))
        .route("/api/pair/cancel", post(pair_cancel))
        .route("/api/pair/decide", post(pair_decide))
        .route("/api/phone/links", get(crate::phone::links))
        .route("/api/phone/open", post(crate::phone::open))
        .route("/api/devices/revoke", post(revoke))
        .route("/api/devices/rename", post(rename))
        .route("/api/devices/grant", post(grant))
        .route("/api/devices/orientation", post(set_orientation))
        .route("/api/approvals/answer", post(answer))
        .route("/api/settings", post(settings))
        .route("/api/lock_all", post(lock_all))
        .route(
            "/api/permissions",
            get(crate::consent::get).post(crate::consent::post),
        )
        .route("/api/update", post(crate::update::api))
        .route("/api/layout", get(get_layout).post(set_layout))
        .route("/api/templates", get(templates))
        .route("/api/everyday", get(everyday_get).post(everyday_set))
        .route("/api/photos/check", post(photos_check))
        .route("/api/photos/drive_key", post(photos_drive_key))
        .route("/api/profiles", get(profiles))
        .route("/api/ai", get(ai_status))
        .route("/api/ai/settings", post(ai_settings))
        .route("/api/ai/hooks", post(ai_hooks_set))
        .route("/api/ai/statusline", post(ai_statusline_set))
        .route("/api/ai/cli_read", post(ai_cli_read))
        .route("/api/ai/answer", post(ai_answer))
        .route("/api/integrations", get(int_status).post(int_save))
        .route("/api/integrations/test", post(int_test))
        .route(HOOK_PATH, post(hook))
        .route(OPEN_PATH, post(open_settings))
        .route(QUIT_PATH, post(crate::setup::quit))
        .route("/api/setup", post(crate::setup::api))
        .route("/api/automation", get(crate::automation::api_status))
        .route(
            "/api/automation/tokens",
            post(crate::automation::api_token_create),
        )
        .route(
            "/api/automation/tokens/revoke",
            post(crate::automation::api_token_revoke),
        )
        .route("/api/automation/rules", post(crate::automation::api_rules))
        .route(
            "/api/automation/rules/run",
            post(crate::automation::api_rule_run),
        )
        .route("/api/automation/addons", post(crate::automation::api_addon))
        .route(
            "/api/automation/settings",
            post(crate::automation::api_settings),
        )
        .route(
            "/ext/v1/values",
            get(crate::automation::ext_values_get).post(crate::automation::ext_values),
        )
        .route("/ext/v1/notify", post(crate::automation::ext_notify))
        .route("/ext/v1/page", post(crate::automation::ext_page))
        .route("/ext/v1/hook/{name}", post(crate::automation::ext_hook))
        .route("/ext/v1/events", get(crate::automation::ext_events))
        .route(
            "/desk/addons/{id}/{*path}",
            get(crate::automation::addon_file),
        )
        .merge(crate::desk::routes())
        .fallback(get(asset))
        .layer(axum::extract::DefaultBodyLimit::max(
            dockmo_core::layout::MAX_LAYOUT_BYTES,
        ))
        .layer(middleware::from_fn_with_state(state.clone(), guard))
        .with_state(state)
}

fn admin_hosts(port: u16) -> HashSet<String> {
    ["127.0.0.1", "localhost", "[::1]"]
        .iter()
        .map(|h| format!("{h}:{port}"))
        .collect()
}

async fn guard(State(st): State<Shared>, req: Request, next: Next) -> Response {
    let port = *st.admin_port.read().unwrap_or_else(|e| e.into_inner());
    let host = req
        .headers()
        .get(HOST)
        .and_then(|h| h.to_str().ok())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|h| admin_hosts(port).contains(h));
    let Some(host) = host else {
        return error(StatusCode::MISDIRECTED_REQUEST, "unknown_host");
    };
    let path = req.uri().path().to_string();
    if [HOOK_PATH, OPEN_PATH, QUIT_PATH].contains(&path.as_str()) {
        // `dockmo` itself on this computer: no browser involved, so a request
        // with an Origin header is refused, and the per-run secret from the
        // private hook.json file is required.
        let token_ok = req
            .headers()
            .get(HOOK_HEADER)
            .and_then(|h| h.to_str().ok())
            .is_some_and(|t| st.ai.token_ok(t));
        if req.headers().contains_key(ORIGIN) || !token_ok {
            return error(StatusCode::FORBIDDEN, "bad_hook_token");
        }
        return next.run(req).await;
    }
    if path.starts_with(crate::automation::EXT_PREFIX) {
        // Push API: programs on this computer, never browsers. The handlers
        // refuse an Origin header and check the bearer token.
        let mut resp = next.run(req).await;
        security_headers(&mut resp, "default-src 'none'; frame-ancestors 'none'");
        return resp;
    }
    let desk_ws = path == "/desk/ws";
    if req.method() != Method::GET && req.method() != Method::HEAD || desk_ws {
        let ok = req
            .headers()
            .get(ORIGIN)
            .and_then(|h| h.to_str().ok())
            .is_some_and(|o| netpolicy::origin_allowed(o, "http", &host));
        if !ok {
            return error(StatusCode::FORBIDDEN, "bad_origin");
        }
    }
    if (path.starts_with("/api/") && path != "/api/login" && path != "/api/open")
        || crate::desk::needs_login(&path)
    {
        let ok = cookie(req.headers(), SESSION_COOKIE).is_some_and(|s| {
            st.admin
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .valid_session(&s)
        });
        if !ok {
            return error(StatusCode::UNAUTHORIZED, "login_required");
        }
    }
    let is_desk = path == "/desk" || path.starts_with("/desk/");
    let mut resp = next.run(req).await;
    if path.starts_with(crate::automation::DESK_ADDON_PREFIX) {
        crate::automation::addon_headers(
            &mut resp,
            &format!("http://{host}"),
            crate::automation::DESK_ADDON_PREFIX,
            &path,
        );
        return resp;
    }
    if is_desk {
        // Same rules as the phone panel, over plain http on loopback.
        let csp = format!(
            "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data: blob:; \
             media-src 'self' blob:; connect-src 'self' ws://{host}; worker-src 'none'; \
             manifest-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; \
             frame-ancestors 'self'"
        );
        security_headers(&mut resp, &csp);
        // The settings page shows Desk View as a live preview in a frame.
        resp.headers_mut().insert(
            axum::http::header::X_FRAME_OPTIONS,
            HeaderValue::from_static("SAMEORIGIN"),
        );
        return resp;
    }
    security_headers(
        &mut resp,
        "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self' data:; \
         connect-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'; \
         frame-ancestors 'none'",
    );
    resp
}

/// Opens the settings page from this process, so the login link never leaves
/// it and the hook secret alone can't be used to log in.
async fn open_settings(State(st): State<Shared>) -> Response {
    st.open_settings.notify_one();
    Json(json!({ "out": "ok" })).into_response()
}

/// The button on the signed-out page. Needs no login, because the caller gets
/// nothing back: this process opens the user's own browser with a one-time
/// link. Other sites can't press it (Origin check, no framing). Other accounts
/// on this computer can't either: they could read the link from the browser's
/// command line in the process list.
async fn open_from_page(
    State(st): State<Shared>,
    ConnectInfo(LocalPeer(peer)): ConnectInfo<LocalPeer>,
) -> Response {
    let port = *st.admin_port.read().unwrap_or_else(|e| e.into_inner());
    let same =
        tokio::task::spawn_blocking(move || crate::same_user::is_same_user(peer, port)).await;
    if !same.unwrap_or(false) {
        return error(StatusCode::FORBIDDEN, "other_user");
    }
    let ok = st
        .admin
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .may_open(now_ms());
    if ok {
        st.open_settings.notify_one();
    }
    Json(json!({ "ok": true })).into_response()
}

async fn asset(req: Request) -> Response {
    serve_asset(crate::assets::ADMIN, req.uri().path())
}

#[derive(Deserialize)]
struct LoginReq {
    token: String,
}

async fn login(State(st): State<Shared>, Json(b): Json<LoginReq>) -> Response {
    let s = st
        .admin
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .redeem(&b.token, now_ms());
    match s {
        Some(session) => {
            let mut resp = Json(json!({ "ok": true })).into_response();
            if let Ok(v) = HeaderValue::from_str(&format!(
                "{SESSION_COOKIE}={session}; Path=/; HttpOnly; SameSite=Strict"
            )) {
                resp.headers_mut().insert(SET_COOKIE, v);
            }
            resp
        }
        None => error(StatusCode::UNAUTHORIZED, "link_expired"),
    }
}

fn status_json(st: &AppState) -> serde_json::Value {
    let now = now_ms();
    let lan_port = *st.lan_port.read().unwrap_or_else(|e| e.into_inner());
    let (advertised, trustable, spki, cert) = {
        let net = st.net.read().unwrap_or_else(|e| e.into_inner());
        (
            net.advertised.clone(),
            netinfo::trustable(&net.ifaces),
            crypto::b64(&net.spki),
            crate::cert::colon_hex(&net.cert_sha256),
        )
    };
    let bookmark = st.bookmark_url();
    let mut g = st.lock();
    let offer = g.pairing.active_offer(now);
    let pending = g.pairing.pending(now);
    let approvals = g.approvals.list(now);
    let conns: HashSet<String> = g.conns.keys().cloned().collect();
    let devices = g.devices.views(|id| conns.contains(id));
    let trusted = g.config.trusted_subnets.clone();
    let urls: Vec<String> = advertised
        .iter()
        .map(|ip| format!("https://{ip}:{lan_port}"))
        .chain(std::iter::once(format!(
            "https://{}.local:{lan_port}",
            st.pc_name
        )))
        .collect();
    json!({
        "pc_name": st.pc_name,
        "version": crate::update::version(),
        "setup": st.setup.view(),
        "update": st.update.view(g.config.update_check),
        "boot": st.boot,
        "port": lan_port,
        "urls": urls,
        "fingerprint": spki,
        "cert_sha256": cert,
        "paused": g.config.paused,
        "allow_vpn": g.config.allow_vpn,
        "autostart": dockmo_platform::autostart::enabled(),
        "bookmark": bookmark,
        // The password itself never leaves the config file.
        "obs": {
            "enabled": g.config.obs.enabled,
            "port": g.config.obs.port,
            "has_password": !g.config.obs.password.is_empty(),
            "status": st.obs.status(),
        },
        "trusted_subnets": trusted.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        "trustable": trustable.iter().map(|(name, ip, s)| json!({
            "iface": name, "ip": ip.to_string(), "subnet": s.to_string(),
            "trusted": trusted.contains(s),
        })).collect::<Vec<_>>(),
        "offer": offer.map(|o| {
            let links = pair_links(&urls, &o.code, &spki);
            json!({ "expires_at": o.expires_at, "links": links })
        }),
        "pending": pending,
        "approvals": approvals,
        "devices": devices,
        "abilities": Ability::ALL.iter().map(|a| json!({
            "id": a, "label": a.label(), "risky": a.is_risky(),
        })).collect::<Vec<_>>(),
        "server_time": now,
    })
}

pub(crate) fn qr_svg(text: &str) -> String {
    match qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M) {
        Ok(code) => code
            .render::<qrcode::render::svg::Color<'_>>()
            .min_dimensions(240, 240)
            .quiet_zone(true)
            .build(),
        Err(_) => String::new(),
    }
}

fn pair_links(urls: &[String], code: &str, spki: &str) -> Vec<serde_json::Value> {
    urls.iter()
        .map(|u| {
            // Secrets after '#': never sent to a server or in a Referer.
            let link = format!("{u}/pair#c={code}&f={spki}");
            json!({ "url": link, "svg": qr_svg(&link) })
        })
        .collect()
}

async fn status(State(st): State<Shared>) -> Json<serde_json::Value> {
    Json(status_json(&st))
}

/// Long poll: returns when something changes or after 25 s.
async fn wait(State(st): State<Shared>) -> Json<serde_json::Value> {
    let _ = tokio::time::timeout(Duration::from_secs(25), st.changed.notified()).await;
    Json(status_json(&st))
}

async fn pair_start(State(st): State<Shared>) -> Json<serde_json::Value> {
    st.lock().pairing.start(now_ms());
    st.notify();
    Json(status_json(&st))
}

async fn pair_cancel(State(st): State<Shared>) -> Json<serde_json::Value> {
    st.lock().pairing.cancel();
    st.notify();
    Json(status_json(&st))
}

#[derive(Deserialize)]
struct DecideReq {
    id: String,
    confirm: bool,
}

async fn pair_decide(State(st): State<Shared>, Json(b): Json<DecideReq>) -> Response {
    let ok = st.lock().pairing.decide(&b.id, b.confirm, now_ms());
    st.notify();
    if ok {
        Json(status_json(&st)).into_response()
    } else {
        error(StatusCode::GONE, "expired")
    }
}

#[derive(Deserialize)]
struct IdReq {
    id: String,
}

async fn revoke(State(st): State<Shared>, Json(b): Json<IdReq>) -> Response {
    let ok = {
        let mut g = st.lock();
        let ok = g.devices.revoke(&b.id);
        if ok {
            AppState::kick_device(
                &mut g,
                &b.id,
                &serde_json::to_string(&ServerMsg::Revoked).unwrap_or_default(),
            );
            st.save_devices(&g);
        }
        ok
    };
    st.notify();
    if ok {
        tracing::info!("device {} revoked", b.id);
        Json(status_json(&st)).into_response()
    } else {
        error(StatusCode::NOT_FOUND, "unknown_device")
    }
}

#[derive(Deserialize)]
struct RenameReq {
    id: String,
    name: String,
}

async fn rename(State(st): State<Shared>, Json(b): Json<RenameReq>) -> Response {
    let ok = {
        let mut g = st.lock();
        let ok = g.devices.rename(&b.id, &b.name);
        if ok {
            st.save_devices(&g);
        }
        ok
    };
    st.notify();
    if ok {
        Json(status_json(&st)).into_response()
    } else {
        error(StatusCode::BAD_REQUEST, "bad_name")
    }
}

#[derive(Deserialize)]
struct OrientationReq {
    id: String,
    orientation: dockmo_core::devices::Orientation,
}

async fn set_orientation(State(st): State<Shared>, Json(b): Json<OrientationReq>) -> Response {
    let ok = {
        let mut g = st.lock();
        let ok = g.devices.set_orientation(&b.id, b.orientation);
        if ok {
            st.save_devices(&g);
            let msg = serde_json::to_string(&ServerMsg::Device {
                orientation: b.orientation,
            })
            .unwrap_or_default();
            for c in g.conns.get(&b.id).into_iter().flatten() {
                let _ = c.tx.try_send(Outgoing::Text(msg.clone()));
            }
        }
        ok
    };
    st.notify();
    if ok {
        Json(status_json(&st)).into_response()
    } else {
        error(StatusCode::BAD_REQUEST, "unknown_device")
    }
}

#[derive(Deserialize)]
struct GrantReq {
    id: String,
    ability: Ability,
    /// null = back to default
    grant: Option<Grant>,
}

async fn grant(State(st): State<Shared>, Json(b): Json<GrantReq>) -> Response {
    let ok = {
        let mut g = st.lock();
        let ok = g.devices.set_grant(&b.id, b.ability, b.grant);
        if ok {
            // Any change on the PC ends "allow once" for open connections.
            if let Some(v) = g.conns.get_mut(&b.id) {
                for c in v.iter_mut() {
                    c.session_grants.remove(&b.ability);
                }
            }
            st.save_devices(&g);
        }
        ok
    };
    st.notify();
    if ok {
        Json(status_json(&st)).into_response()
    } else {
        error(StatusCode::NOT_FOUND, "unknown_device")
    }
}

#[derive(Deserialize)]
struct AnswerReq {
    id: String,
    answer: Answer,
}

async fn answer(State(st): State<Shared>, Json(b): Json<AnswerReq>) -> Response {
    let (req, waiters) = {
        let mut g = st.lock();
        let Some(req) = g.approvals.take(&b.id) else {
            return error(StatusCode::GONE, "expired");
        };
        let waiters = g.waiters.remove(&b.id).unwrap_or_default();
        if b.answer == Answer::AllowOnce && req.ability.is_continuous() {
            // Trackpad and typing: "once" lasts for this connection.
            let conn_ids: Vec<u64> = waiters.iter().map(|w| w.conn_id).collect();
            if let Some(v) = g.conns.get_mut(&req.device_id) {
                for c in v.iter_mut().filter(|c| conn_ids.contains(&c.id)) {
                    c.session_grants.insert(req.ability);
                }
            }
        }
        if b.answer == Answer::AlwaysAllow {
            g.devices
                .set_grant(&req.device_id, req.ability, Some(Grant::Allow));
            st.save_devices(&g);
        }
        (req, waiters)
    };
    tracing::info!(
        "approval for {} / {:?}: {:?}",
        req.device_name,
        req.ability,
        b.answer
    );
    for w in waiters {
        let msg = match b.answer {
            Answer::Deny => serde_json::to_string(&ServerMsg::Result {
                req: w.req,
                ok: false,
                error: Some("denied"),
                data: None,
            })
            .unwrap_or_default(),
            _ => match st.registry.get(&w.action) {
                Some(def) => {
                    spawn_run(st.clone(), def, w.req, w.args, w.tx);
                    continue;
                }
                None => continue,
            },
        };
        let _ = w.tx.try_send(Outgoing::Text(msg));
    }
    st.notify();
    Json(status_json(&st)).into_response()
}

#[derive(Deserialize)]
struct SettingsReq {
    allow_vpn: Option<bool>,
    /// Start Dockmo when this user signs in to the PC.
    autostart: Option<bool>,
    paused: Option<bool>,
    /// Trust or untrust one subnet, e.g. {"subnet":"11.22.0.0/16","trusted":true}.
    trust: Option<TrustReq>,
    obs: Option<ObsReq>,
}

#[derive(Deserialize)]
struct ObsReq {
    enabled: Option<bool>,
    port: Option<u16>,
    /// New password; "" clears it. Leave out to keep the current one.
    password: Option<String>,
}

#[derive(Deserialize)]
struct TrustReq {
    subnet: String,
    trusted: bool,
}

fn parse_subnet(s: &str) -> Option<Subnet> {
    let (net, prefix) = s.split_once('/')?;
    let network: std::net::Ipv4Addr = net.parse().ok()?;
    let prefix: u8 = prefix.parse().ok()?;
    if !(8..=32).contains(&prefix) {
        return None;
    }
    let mask = if prefix == 32 {
        u32::MAX
    } else {
        !(u32::MAX >> prefix)
    };
    Subnet::from_addr_mask(network, std::net::Ipv4Addr::from(mask))
}

async fn settings(State(st): State<Shared>, Json(b): Json<SettingsReq>) -> Response {
    if let Some(on) = b.autostart {
        let r = tokio::task::spawn_blocking(move || dockmo_platform::autostart::set(on)).await;
        if let Ok(Err(e)) | Err(e) = r.map_err(|e| e.to_string()) {
            tracing::warn!("start at sign-in: {e}");
            return error(StatusCode::INTERNAL_SERVER_ERROR, "autostart_failed");
        }
    }
    {
        let mut g = st.lock();
        if let Some(v) = b.allow_vpn {
            g.config.allow_vpn = v;
        }
        if let Some(p) = b.paused {
            g.config.paused = p;
            if p {
                AppState::kick_all(
                    &mut g,
                    &serde_json::to_string(&ServerMsg::Paused).unwrap_or_default(),
                );
            }
        }
        if let Some(t) = b.trust {
            let Some(s) = parse_subnet(&t.subnet) else {
                return error(StatusCode::BAD_REQUEST, "bad_subnet");
            };
            if !netpolicy::subnet_trustable(s.network) {
                return error(StatusCode::BAD_REQUEST, "not_trustable");
            }
            g.config.trusted_subnets.retain(|x| *x != s);
            if t.trusted {
                g.config.trusted_subnets.push(s);
                tracing::warn!("trusting non-private network {s} (set on this PC)");
            }
        }
        if let Some(o) = b.obs {
            if let Some(v) = o.enabled {
                g.config.obs.enabled = v;
            }
            if let Some(p) = o.port {
                if p < 1024 {
                    return error(StatusCode::BAD_REQUEST, "bad_port");
                }
                g.config.obs.port = p;
            }
            if let Some(pw) = o.password {
                if pw.len() > 256 {
                    return error(StatusCode::BAD_REQUEST, "bad_password");
                }
                g.config.obs.password = pw;
            }
        }
        st.save_config(&g);
    }
    st.refresh_network();
    st.notify();
    Json(status_json(&st)).into_response()
}

async fn get_layout(State(st): State<Shared>) -> Json<serde_json::Value> {
    Json(serde_json::to_value(&st.lock().layout).unwrap_or_default())
}

/// Saves the full layout (from the editor) and pushes the public copy to phones.
async fn set_layout(State(st): State<Shared>, body: axum::body::Bytes) -> Response {
    let text = String::from_utf8_lossy(&body);
    match dockmo_core::layout::Layout::from_json(&text) {
        Ok(l) => {
            {
                let mut g = st.lock();
                g.layout = l;
                st.save_layout(&g);
            }
            st.push_layout();
            Json(json!({ "ok": true })).into_response()
        }
        Err(e) => (
            StatusCode::BAD_REQUEST,
            Json(json!({ "error": "invalid_layout", "detail": e.0 })),
        )
            .into_response(),
    }
}

async fn templates() -> Json<serde_json::Value> {
    let list: Vec<serde_json::Value> = crate::templates::TEMPLATES
        .iter()
        .filter_map(|(name, _)| {
            crate::templates::page(name).map(|p| json!({ "name": name, "page": p }))
        })
        .collect();
    Json(json!(list))
}

/// Starter profiles with their pages, for the picker and its preview.
async fn profiles() -> Json<serde_json::Value> {
    let list: Vec<serde_json::Value> = crate::templates::profiles()
        .into_iter()
        .filter_map(|p| {
            let pages = crate::templates::profile_pages(&p.id)?;
            Some(json!({ "id": p.id, "icon": p.icon, "pages": pages }))
        })
        .collect();
    Json(json!(list))
}

/// Emergency: pause and disconnect every phone (tray "Lock all phones").
async fn lock_all(State(st): State<Shared>) -> Json<serde_json::Value> {
    lock_all_phones(&st);
    Json(status_json(&st))
}

/// Pause or resume phone connections (tray "Pause phones").
pub fn set_paused(st: &AppState, paused: bool) {
    let mut g = st.lock();
    g.config.paused = paused;
    if paused {
        AppState::kick_all(
            &mut g,
            &serde_json::to_string(&ServerMsg::Paused).unwrap_or_default(),
        );
    }
    st.save_config(&g);
    drop(g);
    st.notify();
}

pub fn lock_all_phones(st: &AppState) {
    let mut g = st.lock();
    g.config.paused = true;
    AppState::kick_all(
        &mut g,
        &serde_json::to_string(&ServerMsg::Paused).unwrap_or_default(),
    );
    st.save_config(&g);
    drop(g);
    st.notify();
    tracing::warn!("all phones locked");
}

// ---------------- AI coding ----------------

#[derive(Deserialize)]
struct HookReq {
    tool: String,
    /// "statusline" for `dockmo statusline`; empty for hooks.
    #[serde(default)]
    kind: String,
    payload: serde_json::Value,
}

async fn hook(State(st): State<Shared>, Json(b): Json<HookReq>) -> Response {
    let Some(tool) = dockmo_core::ai::Tool::parse(&b.tool) else {
        return error(StatusCode::BAD_REQUEST, "unknown_tool");
    };
    if b.kind == "statusline" {
        crate::ai::handle_statusline(&st, tool, &b.payload);
        return Json(json!({ "out": null })).into_response();
    }
    let out = crate::ai::handle_hook(st, tool, b.payload).await;
    Json(json!({ "out": out })).into_response()
}

fn ai_json(st: &AppState) -> serde_json::Value {
    use dockmo_core::ai::Tool;
    let c = st.lock().config.clone();
    let detected = crate::ai::detected_tools();
    let tools: Vec<_> = [
        Tool::Claude,
        Tool::Codex,
        Tool::Cursor,
        Tool::Opencode,
        Tool::Antigravity,
    ]
        .iter()
        .map(|t| {
            json!({
                "id": t,
                "label": t.label(),
                "detected": detected.contains(t),
                "hooks": crate::ai_hooks::config_path(*t).is_some(),
                "hook_installed": crate::ai_hooks::installed(*t),
                "config_path": crate::ai_hooks::config_path(*t).map(|p| p.display().to_string()),
                "statusline": crate::ai_hooks::statusline_path(*t).is_some(),
                "statusline_installed": crate::ai_hooks::statusline_installed(*t),
                "statusline_path": crate::ai_hooks::statusline_path(*t).map(|p| p.display().to_string()),
            })
        })
        .collect();
    json!({
        "settings": {
            "read_logs": c.ai_read_logs,
            "hook_wait_s": c.ai_hook_wait_s,
            "reply_at_turn_end": c.ai_reply_at_turn_end,
            "claude_limit_tokens": c.ai_claude_limit_tokens,
            "cli_refresh": c.ai_cli_refresh,
            "cli_refresh_min": c.ai_cli_refresh_min,
        },
        "cli": st.ai_cli.json(),
        "tools": tools,
        "prompts": st.ai.prompts_json()["prompts"],
    })
}

async fn ai_status(State(st): State<Shared>) -> Json<serde_json::Value> {
    Json(ai_json(&st))
}

#[derive(Deserialize)]
struct AiSettingsReq {
    read_logs: Option<bool>,
    hook_wait_s: Option<u64>,
    reply_at_turn_end: Option<bool>,
    claude_limit_tokens: Option<u64>,
    cli_refresh: Option<bool>,
    cli_refresh_min: Option<u64>,
}

async fn ai_settings(State(st): State<Shared>, Json(b): Json<AiSettingsReq>) -> Response {
    let rehook = {
        let mut g = st.lock();
        let old_wait = g.config.ai_hook_wait_s;
        if let Some(v) = b.read_logs {
            g.config.ai_read_logs = v;
        }
        if let Some(v) = b.hook_wait_s {
            g.config.ai_hook_wait_s = v.min(dockmo_core::config::MAX_HOOK_WAIT_S);
        }
        if let Some(v) = b.reply_at_turn_end {
            g.config.ai_reply_at_turn_end = v;
        }
        if let Some(v) = b.claude_limit_tokens {
            g.config.ai_claude_limit_tokens = v;
        }
        if let Some(v) = b.cli_refresh {
            g.config.ai_cli_refresh = v;
        }
        if let Some(v) = b.cli_refresh_min {
            g.config.ai_cli_refresh_min = v.clamp(2, 240);
        }
        st.save_config(&g);
        (g.config.ai_hook_wait_s != old_wait).then_some(g.config.ai_hook_wait_s)
    };
    // Hook timeouts follow the wait time: refresh installed hooks.
    if let Some(wait) = rehook {
        let _ = tokio::task::spawn_blocking(move || {
            for t in [
                dockmo_core::ai::Tool::Claude,
                dockmo_core::ai::Tool::Codex,
                dockmo_core::ai::Tool::Cursor,
            ] {
                if crate::ai_hooks::installed(t) {
                    if let Err(e) = crate::ai_hooks::set(t, true, wait) {
                        tracing::warn!("could not refresh {} hook: {e}", t.label());
                    }
                }
            }
        })
        .await;
    }
    Json(ai_json(&st)).into_response()
}

#[derive(Deserialize)]
struct AiHooksReq {
    tool: String,
    install: bool,
}

async fn ai_hooks_set(State(st): State<Shared>, Json(b): Json<AiHooksReq>) -> Response {
    let Some(tool) = dockmo_core::ai::Tool::parse(&b.tool) else {
        return error(StatusCode::BAD_REQUEST, "unknown_tool");
    };
    let wait = st.lock().config.ai_hook_wait_s;
    let r = tokio::task::spawn_blocking(move || crate::ai_hooks::set(tool, b.install, wait))
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
    match r {
        Ok(()) => Json(ai_json(&st)).into_response(),
        Err(e) => (
            StatusCode::CONFLICT,
            Json(json!({ "error": "hook_failed", "message": e })),
        )
            .into_response(),
    }
}

async fn ai_statusline_set(State(st): State<Shared>, Json(b): Json<AiHooksReq>) -> Response {
    let Some(tool) = dockmo_core::ai::Tool::parse(&b.tool) else {
        return error(StatusCode::BAD_REQUEST, "unknown_tool");
    };
    let dir = st.data_dir.clone();
    let r =
        tokio::task::spawn_blocking(move || crate::ai_hooks::set_statusline(tool, b.install, &dir))
            .await
            .unwrap_or_else(|e| Err(e.to_string()));
    match r {
        Ok(()) => Json(ai_json(&st)).into_response(),
        Err(e) => (
            StatusCode::CONFLICT,
            Json(json!({ "error": "statusline_failed", "message": e })),
        )
            .into_response(),
    }
}

fn everyday_json(st: &AppState) -> serde_json::Value {
    let c = st.lock().config.everyday.clone();
    json!({
        "settings": c,
        "has_drive_key": st.integrations.has_secret(crate::photos::DRIVE_SECRET),
        "hosts": {
            "weather": crate::online::WEATHER_HOST,
            "air": crate::online::AIR_HOST,
            "news": crate::online::NEWS_HOST,
            "rates": crate::online::RATES_HOST,
        },
    })
}

async fn everyday_get(State(st): State<Shared>) -> Json<serde_json::Value> {
    Json(everyday_json(&st))
}

/// Replaces the everyday settings. Folders must exist; coordinates must make sense.
async fn everyday_set(
    State(st): State<Shared>,
    Json(mut c): Json<dockmo_core::config::EverydayConfig>,
) -> Response {
    for dir in [&c.ics_dir, &c.photo_dir] {
        if !dir.is_empty() && !std::path::Path::new(dir).is_dir() {
            return error(StatusCode::BAD_REQUEST, "not_a_folder");
        }
    }
    let o = &c.online;
    if !(-90.0..=90.0).contains(&o.weather_lat) || !(-180.0..=180.0).contains(&o.weather_lon) {
        return error(StatusCode::BAD_REQUEST, "bad_coordinates");
    }
    if o.radio_stations.len() > dockmo_core::config::MAX_STATIONS
        || o.radio_stations.iter().any(|s| !s.valid())
    {
        return error(StatusCode::BAD_REQUEST, "bad_station");
    }
    if c.ics_dir.len() > 1024 || c.photo_dir.len() > 1024 || o.rates_symbols.len() > 12 {
        return error(StatusCode::BAD_REQUEST, "too_long");
    }
    c.normalize();
    let ids: std::collections::HashSet<_> = c.photo_albums.iter().map(|a| &a.id).collect();
    if ids.len() != c.photo_albums.len()
        || c.photo_albums.len() > dockmo_core::photos::MAX_ALBUMS
        || !c.photo_albums.iter().all(|a| a.valid())
    {
        return error(StatusCode::BAD_REQUEST, "bad_album");
    }
    {
        let mut g = st.lock();
        g.config.everyday = c;
        st.save_config(&g);
        // Let the phones see the change (e.g. a switch turned off) right away.
        g.last_data.retain(|k, _| !k.starts_with("ed_"));
    }
    st.ed.photos.reset();
    Json(everyday_json(&st)).into_response()
}

#[derive(Deserialize)]
struct PhotosCheckReq {
    id: String,
}

/// Loads one album and says what each folder or link gave.
async fn photos_check(
    State(st): State<Shared>,
    Json(b): Json<PhotosCheckReq>,
) -> Json<serde_json::Value> {
    Json(crate::photos::check(st, b.id).await)
}

#[derive(Deserialize)]
struct DriveKeyReq {
    key: String,
}

/// Saves the owner's own Google Drive API key; "" removes it.
async fn photos_drive_key(State(st): State<Shared>, Json(b): Json<DriveKeyReq>) -> Response {
    let key = b.key.trim();
    if key.len() > 200 || !key.bytes().all(|c| c.is_ascii_graphic()) {
        return error(StatusCode::BAD_REQUEST, "bad_key");
    }
    st.integrations.set_secret(crate::photos::DRIVE_SECRET, key);
    crate::integrations::save_secrets(&st);
    st.ed.photos.reset();
    Json(everyday_json(&st)).into_response()
}

/// "Read now" on the settings page: one CLI read per tool, right away.
async fn ai_cli_read(State(st): State<Shared>) -> Response {
    if !st.lock().config.ai_cli_refresh {
        return error(StatusCode::CONFLICT, "cli_refresh_off");
    }
    for t in crate::ai_cli::CLI_TOOLS {
        crate::ai_cli::refresh_one(&st, t).await;
    }
    Json(ai_json(&st)).into_response()
}

async fn ai_answer(State(st): State<Shared>, Json(b): Json<serde_json::Value>) -> Response {
    match crate::ai::answer_prompt(&st, &b) {
        Ok(_) => Json(ai_json(&st)).into_response(),
        Err(e) => (StatusCode::GONE, Json(json!({ "error": e }))).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subnet_parsing() {
        assert_eq!(
            parse_subnet("11.22.0.0/16").unwrap().to_string(),
            "11.22.0.0/16"
        );
        assert_eq!(
            parse_subnet("11.22.3.4/16").unwrap().to_string(),
            "11.22.0.0/16"
        );
        assert!(parse_subnet("0.0.0.0/0").is_none());
        assert!(parse_subnet("11.0.0.0/7").is_none());
        assert!(parse_subnet("nope").is_none());
        assert_eq!(parse_subnet("1.2.3.4/32").unwrap().prefix, 32);
    }
}

// ---- v0.4 integrations ----

async fn int_status(State(st): State<Shared>) -> Json<serde_json::Value> {
    Json(crate::integrations::admin_view(&st))
}

#[derive(Deserialize)]
struct IntSaveReq {
    id: String,
    /// The whole section (replaces the stored one).
    config: Option<serde_json::Value>,
    /// New token/password; "" removes it. For printers, `secret_for` names the printer.
    secret: Option<String>,
    #[serde(default)]
    secret_for: String,
}

async fn int_save(State(st): State<Shared>, Json(b): Json<IntSaveReq>) -> Response {
    let secret = b.secret.as_deref().map(|s| (b.secret_for.as_str(), s));
    match crate::integrations::save_section(&st, &b.id, b.config, secret) {
        Ok(()) => Json(crate::integrations::admin_view(&st)).into_response(),
        Err(e) => error(StatusCode::BAD_REQUEST, &e),
    }
}

#[derive(Deserialize)]
struct IntTestReq {
    id: String,
}

async fn int_test(State(st): State<Shared>, Json(b): Json<IntTestReq>) -> Json<serde_json::Value> {
    Json(crate::integrations::test(&st, &b.id).await)
}
