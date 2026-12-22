//! v0.5 automation on the PC: the local push API, rules, add-ons.
//!
//! - Push API: `/ext/v1/...` on the admin listener (127.0.0.1/::1 only).
//!   Needs `Authorization: Bearer dkm_...` from a token made on the settings
//!   page; requests with an Origin header (any web page) are refused, so a
//!   site open in a browser can't call it even on this computer.
//! - Rules run on the PC from `automation.json`; phones only receive the
//!   resulting Goto/Notify messages.
//! - Add-ons are static folders served to the phone under `/addons/<id>/`
//!   with their own strict CSP and a sandbox. Dockmo never runs add-on code
//!   on the PC.

use crate::files;
use crate::http::error;
use crate::state::{AppState, Shared};
use axum::body::Bytes;
use axum::extract::ConnectInfo;
use axum::extract::{Path, Query, Request, State};
use axum::http::header::{
    CACHE_CONTROL, CONTENT_SECURITY_POLICY, CONTENT_TYPE, REFERRER_POLICY, X_CONTENT_TYPE_OPTIONS,
};
use axum::http::{HeaderName, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Extension;
use axum::Json;
use dockmo_core::automation::addons::{self, Manifest};
use dockmo_core::automation::rules::{self, Event, Fired, HookMethod, Level, RuleAction};
use dockmo_core::automation::tokens::{ApiToken, Scope};
use dockmo_core::automation::{values, Automation};
use dockmo_core::now_ms;
use dockmo_core::protocol::ServerMsg;
use dockmo_core::ratelimit::RateLimiter;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::Notify;

pub const EXT_PREFIX: &str = "/ext/";
pub const ADDON_PREFIX: &str = "/addons/";
/// The same files for Desk View (the panel on the loopback settings port).
pub const DESK_ADDON_PREFIX: &str = "/desk/addons/";
pub const TOPIC_ADDONS: &str = "addons";
pub const AUTOMATION_FILE: &str = "automation.json";
pub const ADDONS_DIR: &str = "addons";
const MAX_BODY: usize = 64 * 1024;
const MAX_QUEUED_EVENTS: usize = 100;
const EVENTS_WAIT: Duration = Duration::from_secs(25);

pub struct AddonEntry {
    pub folder: String,
    pub manifest: Result<Manifest, String>,
}

#[derive(Clone)]
pub struct QueuedEvent {
    pub seq: u64,
    pub value: Value,
}

pub struct AutoInner {
    pub cfg: Automation,
    pub addons: Vec<AddonEntry>,
    /// Pushed values per namespace (topic `ext.<ns>`).
    pub values: HashMap<String, Map<String, Value>>,
    pub events: HashMap<String, VecDeque<QueuedEvent>>,
    pub seq: u64,
    pub active_app: Option<String>,
    requests: RateLimiter<String>,
    notifications: RateLimiter<String>,
    lan_requests: RateLimiter<IpAddr>,
    webhooks: RateLimiter<String>,
    /// Last result per outgoing webhook URL, shown in settings.
    pub webhook_last: HashMap<String, String>,
}

pub struct Auto {
    pub inner: Mutex<AutoInner>,
    pub events_changed: Notify,
}

impl Auto {
    pub fn load(data_dir: &std::path::Path) -> Result<Auto, String> {
        let cfg = match std::fs::read_to_string(data_dir.join(AUTOMATION_FILE)) {
            Ok(s) => Automation::from_json(&s).map_err(|e| format!("{AUTOMATION_FILE}: {e}"))?,
            Err(_) => Automation::default(),
        };
        let addons = scan_addons(&data_dir.join(ADDONS_DIR));
        Ok(Auto {
            inner: Mutex::new(AutoInner {
                cfg,
                addons,
                values: HashMap::new(),
                events: HashMap::new(),
                seq: 0,
                active_app: None,
                requests: RateLimiter::new(50, 1000),
                notifications: RateLimiter::new(10, 60_000),
                lan_requests: RateLimiter::new(20, 1000),
                webhooks: RateLimiter::new(30, 60_000),
                webhook_last: HashMap::new(),
            }),
            events_changed: Notify::new(),
        })
    }

    pub fn lock(&self) -> std::sync::MutexGuard<'_, AutoInner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
}

impl AutoInner {
    pub fn enabled_addon(&self, id: &str) -> Option<&Manifest> {
        if !self.cfg.enabled_addons.iter().any(|a| a == id) {
            return None;
        }
        self.addons
            .iter()
            .find(|a| a.folder == id)
            .and_then(|a| a.manifest.as_ref().ok())
    }
}

/// Reads every `<dir>/<id>/dockmo-addon.json`. The folder name must match
/// the manifest id.
pub fn scan_addons(dir: &std::path::Path) -> Vec<AddonEntry> {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out: Vec<AddonEntry> = rd
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|e| {
            let folder = e.file_name().to_str()?.to_string();
            if folder.starts_with('.') {
                return None;
            }
            let path = e.path().join(addons::MANIFEST);
            let manifest = match std::fs::metadata(&path) {
                Ok(m) if m.len() > 64 * 1024 => Err("manifest is larger than 64 KB".to_string()),
                Ok(_) => std::fs::read_to_string(&path)
                    .map_err(|e| e.to_string())
                    .and_then(|s| Manifest::parse(&s))
                    .and_then(|m| {
                        if m.id == folder {
                            Ok(m)
                        } else {
                            Err(format!("folder name must be the add-on id {:?}", m.id))
                        }
                    }),
                Err(_) => Err(format!("no {} file", addons::MANIFEST)),
            };
            Some(AddonEntry { folder, manifest })
        })
        .collect();
    out.sort_by(|a, b| a.folder.cmp(&b.folder));
    out
}

pub fn save(st: &AppState, a: &AutoInner) {
    if let Err(e) = files::write_private(
        &st.data_dir.join(AUTOMATION_FILE),
        a.cfg.to_json().as_bytes(),
    ) {
        tracing::warn!("could not save {AUTOMATION_FILE}: {e}");
    }
}

/// What phones learn about enabled add-ons: ids, names, widget entries and
/// the topics each may read. Nothing about tokens.
pub fn addons_public(a: &AutoInner) -> Value {
    let list: Vec<Value> = a
        .addons
        .iter()
        .filter_map(|e| a.enabled_addon(&e.folder))
        .map(|m| {
            json!({
                "id": m.id, "name": m.name, "version": m.version,
                "widgets": m.widgets, "topics": m.topics, "events": m.events,
            })
        })
        .collect();
    json!(list)
}

pub fn publish_addons(st: &AppState) {
    let v = addons_public(&st.auto.lock());
    crate::widgets::publish(st, vec![(TOPIC_ADDONS.to_string(), v)]);
}

/// Current values for newly subscribed automation topics.
pub fn cached(st: &AppState, topics: &std::collections::HashSet<String>) -> Vec<String> {
    let a = st.auto.lock();
    topics
        .iter()
        .filter_map(|t| {
            let v = if t == TOPIC_ADDONS {
                addons_public(&a)
            } else {
                Value::Object(a.values.get(values::ns_of(t)?)?.clone())
            };
            Some(
                serde_json::to_string(&ServerMsg::Data {
                    topic: t,
                    value: &v,
                })
                .unwrap_or_default(),
            )
        })
        .collect()
}

fn page_exists(st: &AppState, page: &str) -> bool {
    st.lock().layout.pages.iter().any(|p| p.id == page)
}

/// An action that didn't come from a rule event (API, "Try it").
pub fn plain(rule: &str, action: RuleAction) -> Fired {
    Fired {
        rule: rule.to_string(),
        app: String::new(),
        text: String::new(),
        action,
    }
}

/// Runs rule or API actions: page switches and notifications go to every
/// connected phone; webhooks are called from this PC.
pub fn run_actions(st: &Shared, actions: Vec<Fired>, reason: &str) {
    for f in actions {
        let msg = match &f.action {
            RuleAction::Webhook { url, method } => {
                call_webhook(st, url.clone(), *method, &f);
                continue;
            }
            RuleAction::SwitchPage { page, countdown_s } => {
                if !page_exists(st, page) {
                    tracing::warn!("rule wants page {page:?}, which doesn't exist");
                    continue;
                }
                serde_json::to_string(&ServerMsg::Goto {
                    page,
                    back: false,
                    countdown_s: *countdown_s,
                    reason,
                })
            }
            RuleAction::ReturnPage { countdown_s } => serde_json::to_string(&ServerMsg::Goto {
                page: "",
                back: true,
                countdown_s: *countdown_s,
                reason,
            }),
            RuleAction::Notify { title, body, level } => {
                serde_json::to_string(&ServerMsg::Notify {
                    title,
                    body,
                    level: *level,
                })
            }
        };
        if let Ok(m) = msg {
            st.broadcast(&m);
        }
    }
}

// ring is deprecated only for lacking post-quantum key exchange (same as cert.rs).
#[allow(deprecated)]
fn http_agent() -> ureq::Agent {
    static PROVIDER: std::sync::Once = std::sync::Once::new();
    PROVIDER.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(10)))
        .max_redirects(0)
        .http_status_as_error(false)
        .user_agent("Dockmo")
        .build()
        .into()
}

/// Calls an outgoing webhook in the background. Only URLs from the user's
/// own rules get here; at most 30 calls a minute per URL.
fn call_webhook(st: &Shared, url: String, method: HookMethod, f: &Fired) {
    if rules::url_host(&url).is_none() {
        return;
    }
    if !st.auto.lock().webhooks.check(&url, now_ms()) {
        tracing::warn!("webhook {url}: more than 30 calls a minute, skipped");
        return;
    }
    let body = json!({ "rule": f.rule, "app": f.app, "text": f.text, "at": now_ms() }).to_string();
    let st = st.clone();
    tokio::task::spawn_blocking(move || {
        let agent = http_agent();
        let r = match method {
            HookMethod::Post => agent
                .post(&url)
                .header("Content-Type", "application/json")
                .send(body.as_str()),
            HookMethod::Get => agent.get(&url).call(),
        };
        let status = match r {
            Ok(resp) => format!("HTTP {}", resp.status().as_u16()),
            Err(e) => format!("failed: {e}"),
        };
        tracing::info!("webhook {url}: {status}");
        let at = now_ms();
        st.auto
            .lock()
            .webhook_last
            .insert(url, format!("{status} ({at})"));
    });
}

pub fn fire(st: &Shared, ev: Event<'_>, reason: &str) -> usize {
    let actions = rules::fire(&st.auto.lock().cfg.rules, ev);
    let n = actions.len();
    run_actions(st, actions, reason);
    n
}

/// Watches which app is in front, once a second, only while a rule needs it.
pub async fn watcher(st: Shared) {
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if !rules::needs_app_watch(&st.auto.lock().cfg.rules) {
            st.auto.lock().active_app = None;
            continue;
        }
        let now = tokio::task::spawn_blocking(dockmo_platform::active::active_app)
            .await
            .ok()
            .flatten();
        let before = {
            let mut a = st.auto.lock();
            if a.active_app == now {
                continue;
            }
            std::mem::replace(&mut a.active_app, now.clone())
        };
        let reason = now.clone().unwrap_or_default();
        fire(
            &st,
            Event::AppChanged {
                from: before.as_deref(),
                to: now.as_deref(),
            },
            &reason,
        );
    }
}

// ---------------- Push API (admin listener, token auth) ----------------

/// Checks a push API request: no browsers, a valid token, within the rate
/// limit. Returns the token on success.
/// `lan` is the caller's address when the request came over the LAN listener.
pub fn check_ext(
    st: &AppState,
    headers: &axum::http::HeaderMap,
    lan: Option<IpAddr>,
) -> Result<ApiToken, Response> {
    if headers.contains_key(axum::http::header::ORIGIN) {
        return Err(error(StatusCode::FORBIDDEN, "browsers_not_allowed"));
    }
    if let Some(ip) = lan {
        let mut a = st.auto.lock();
        if !a.cfg.allow_lan_push {
            return Err(error(StatusCode::NOT_FOUND, "lan_push_off"));
        }
        if !a.lan_requests.check(&ip, now_ms()) {
            return Err(error(StatusCode::TOO_MANY_REQUESTS, "rate_limited"));
        }
    }
    let secret = headers
        .get(axum::http::header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|h| h.strip_prefix("Bearer "))
        .map(str::trim)
        .unwrap_or("");
    let now = now_ms();
    let mut a = st.auto.lock();
    let Some(t) = a.cfg.tokens.verify(secret).cloned() else {
        return Err(error(StatusCode::UNAUTHORIZED, "bad_token"));
    };
    if lan.is_some() && !t.lan {
        return Err(error(StatusCode::FORBIDDEN, "not_a_lan_token"));
    }
    if !a.requests.check(&t.id, now) {
        return Err(error(StatusCode::TOO_MANY_REQUESTS, "rate_limited"));
    }
    // Add-on tokens stop working when the add-on is turned off.
    if let Some(addon) = &t.addon {
        if a.enabled_addon(addon).is_none() {
            return Err(error(StatusCode::FORBIDDEN, "addon_disabled"));
        }
    }
    a.cfg.tokens.touch(&t.id, now);
    Ok(t)
}

/// Set by the LAN listener (its connections carry the peer address).
type Lan = Option<Extension<ConnectInfo<SocketAddr>>>;

fn lan_ip(l: &Lan) -> Option<IpAddr> {
    l.as_ref().map(|Extension(ConnectInfo(a))| a.ip())
}

fn need(t: &ApiToken, s: Scope) -> Result<(), Response> {
    if t.has(s) {
        Ok(())
    } else {
        Err(error(StatusCode::FORBIDDEN, "missing_scope"))
    }
}

fn body_json(b: &Bytes) -> Result<Value, Response> {
    if b.len() > MAX_BODY {
        return Err(error(StatusCode::PAYLOAD_TOO_LARGE, "too_large"));
    }
    if b.is_empty() {
        return Ok(json!({}));
    }
    serde_json::from_slice(b).map_err(|_| error(StatusCode::BAD_REQUEST, "bad_json"))
}

fn bad(detail: impl Into<String>) -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({ "error": "invalid", "detail": detail.into() })),
    )
        .into_response()
}

macro_rules! tri {
    ($e:expr) => {
        match $e {
            Ok(v) => v,
            Err(r) => return r,
        }
    };
}

pub async fn ext_values_get(State(st): State<Shared>, req: Request) -> Response {
    let lan = req
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|c| c.0.ip());
    let t = tri!(check_ext(&st, req.headers(), lan));
    tri!(need(&t, Scope::Values));
    let v = st
        .auto
        .lock()
        .values
        .get(&t.ns)
        .cloned()
        .unwrap_or_default();
    Json(json!({ "topic": values::topic(&t.ns), "values": v })).into_response()
}

pub async fn ext_values(
    State(st): State<Shared>,
    lan: Lan,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    let t = tri!(check_ext(&st, &headers, lan_ip(&lan)));
    tri!(need(&t, Scope::Values));
    let b = tri!(body_json(&body));
    let Some(update) = b.get("values").and_then(|v| v.as_object()) else {
        return bad("send {\"values\": {\"key\": value}}");
    };
    let merged = {
        let mut a = st.auto.lock();
        let cur = a.values.get(&t.ns).cloned().unwrap_or_default();
        match values::merge(&cur, update) {
            Ok(m) => {
                a.values.insert(t.ns.clone(), m.clone());
                m
            }
            Err(e) => return bad(e),
        }
    };
    let topic = values::topic(&t.ns);
    crate::widgets::publish(&st, vec![(topic.clone(), Value::Object(merged))]);
    Json(json!({ "ok": true, "topic": topic })).into_response()
}

#[derive(Deserialize)]
struct NotifyReq {
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    level: Level,
}

pub async fn ext_notify(
    State(st): State<Shared>,
    lan: Lan,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    let t = tri!(check_ext(&st, &headers, lan_ip(&lan)));
    tri!(need(&t, Scope::Notify));
    let b = tri!(body_json(&body));
    let Ok(n) = serde_json::from_value::<NotifyReq>(b) else {
        return bad("send {\"title\": \"...\", \"body\": \"...\", \"level\": \"info\"}");
    };
    if n.title.trim().is_empty() || n.title.chars().count() > 80 || n.body.chars().count() > 300 {
        return bad("title 1-80 characters, body up to 300");
    }
    if !st.auto.lock().notifications.check(&t.id, now_ms()) {
        return error(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
    }
    run_actions(
        &st,
        vec![plain(
            &t.name,
            RuleAction::Notify {
                title: n.title,
                body: n.body,
                level: n.level,
            },
        )],
        &t.name,
    );
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
struct PageReq {
    #[serde(default)]
    page: String,
    #[serde(default)]
    back: bool,
    countdown_s: Option<u8>,
}

pub async fn ext_page(
    State(st): State<Shared>,
    lan: Lan,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    let t = tri!(check_ext(&st, &headers, lan_ip(&lan)));
    tri!(need(&t, Scope::Page));
    let b = tri!(body_json(&body));
    let Ok(p) = serde_json::from_value::<PageReq>(b) else {
        return bad("send {\"page\": \"<page id>\"} or {\"back\": true}");
    };
    let countdown_s = p
        .countdown_s
        .unwrap_or_else(|| st.lock().layout.settings.switch_countdown_s)
        .min(rules::MAX_COUNTDOWN_S);
    let action = if p.back {
        RuleAction::ReturnPage { countdown_s }
    } else {
        if !page_exists(&st, &p.page) {
            return error(StatusCode::NOT_FOUND, "no_such_page");
        }
        RuleAction::SwitchPage {
            page: p.page,
            countdown_s,
        }
    };
    run_actions(&st, vec![plain(&t.name, action)], &t.name);
    Json(json!({ "ok": true })).into_response()
}

pub async fn ext_hook(
    State(st): State<Shared>,
    lan: Lan,
    Path(name): Path<String>,
    headers: axum::http::HeaderMap,
    body: Bytes,
) -> Response {
    let t = tri!(check_ext(&st, &headers, lan_ip(&lan)));
    tri!(need(&t, Scope::Webhook));
    if !dockmo_core::automation::valid_id(&name) {
        return error(StatusCode::NOT_FOUND, "bad_name");
    }
    let b = tri!(body_json(&body));
    let text: String = b
        .get("text")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .chars()
        .take(300)
        .collect();
    let n = fire(
        &st,
        Event::Webhook {
            name: &name,
            text: &text,
        },
        &name,
    );
    Json(json!({ "ok": true, "actions": n })).into_response()
}

#[derive(Deserialize)]
pub struct EventsQuery {
    #[serde(default)]
    after: u64,
}

/// Long poll for button events from this add-on's widgets (up to 25 s).
pub async fn ext_events(
    State(st): State<Shared>,
    lan: Lan,
    Query(q): Query<EventsQuery>,
    headers: axum::http::HeaderMap,
) -> Response {
    // Add-on events stay on this computer.
    if lan.is_some() {
        return error(StatusCode::NOT_FOUND, "not_found");
    }
    let t = tri!(check_ext(&st, &headers, None));
    tri!(need(&t, Scope::Events));
    let Some(addon) = t.addon.clone() else {
        return error(StatusCode::FORBIDDEN, "not_an_addon_token");
    };
    let deadline = tokio::time::Instant::now() + EVENTS_WAIT;
    loop {
        let waiter = st.auto.events_changed.notified();
        {
            let a = st.auto.lock();
            let list: Vec<Value> = a
                .events
                .get(&addon)
                .map(|q2| {
                    q2.iter()
                        .filter(|e| e.seq > q.after)
                        .map(|e| e.value.clone())
                        .collect()
                })
                .unwrap_or_default();
            if !list.is_empty() || tokio::time::Instant::now() >= deadline {
                return Json(json!({ "events": list, "next": a.seq })).into_response();
            }
        }
        let _ = tokio::time::timeout_at(deadline, waiter).await;
    }
}

/// Phone action `addon.event {addon, event, data}` from an add-on widget.
pub fn addon_event(st: &AppState, args: &Value) -> Result<Value, String> {
    let addon = args.get("addon").and_then(|v| v.as_str()).unwrap_or("");
    let event = args.get("event").and_then(|v| v.as_str()).unwrap_or("");
    let widget = args.get("widget").and_then(|v| v.as_str()).unwrap_or("");
    let data = args.get("data").cloned().unwrap_or(Value::Null);
    if serde_json::to_string(&data)
        .map(|s| s.len())
        .unwrap_or(usize::MAX)
        > addons::MAX_EVENT_BYTES
    {
        return Err("event data larger than 2 KB".into());
    }
    let device = args.get("_device").and_then(|v| v.as_str()).unwrap_or("");
    let device_name = st
        .lock()
        .devices
        .get(device)
        .map(|d| d.name.clone())
        .unwrap_or_default();
    {
        let mut a = st.auto.lock();
        let m = a.enabled_addon(addon).ok_or("addon_disabled")?;
        if !m.events.iter().any(|e| e == event) {
            return Err("unknown_event".into());
        }
        a.seq += 1;
        let seq = a.seq;
        let q = a.events.entry(addon.to_string()).or_default();
        q.push_back(QueuedEvent {
            seq,
            value: json!({
                "seq": seq, "event": event, "widget": widget.chars().take(32).collect::<String>(),
                "data": data, "device": device_name, "at": now_ms(),
            }),
        });
        while q.len() > MAX_QUEUED_EVENTS {
            q.pop_front();
        }
    }
    st.auto.events_changed.notify_waiters();
    Ok(json!({}))
}

// ---------------- Add-on files (LAN listener) ----------------

/// `GET /addons/<id>/<path>`: static files of an enabled add-on.
pub async fn addon_file(
    State(st): State<Shared>,
    Path((id, path)): Path<(String, String)>,
) -> Response {
    let ok = dockmo_core::automation::valid_id(&id)
        && addons::safe_rel_path(&path)
        && st.auto.lock().enabled_addon(&id).is_some();
    if !ok {
        return error(StatusCode::NOT_FOUND, "not_found");
    }
    let base = st.data_dir.join(ADDONS_DIR).join(&id);
    let file: PathBuf = base.join(&path);
    let read = tokio::task::spawn_blocking(move || -> Option<Vec<u8>> {
        // Symlinks may not lead outside the add-on folder.
        let base = std::fs::canonicalize(&base).ok()?;
        let real = std::fs::canonicalize(&file).ok()?;
        if !real.starts_with(&base) {
            return None;
        }
        let meta = std::fs::metadata(&real).ok()?;
        if !meta.is_file() || meta.len() > addons::MAX_FILE_BYTES {
            return None;
        }
        std::fs::read(&real).ok()
    })
    .await
    .ok()
    .flatten();
    let Some(bytes) = read else {
        return error(StatusCode::NOT_FOUND, "not_found");
    };
    let ct = addons::content_type(&path).unwrap_or("application/octet-stream");
    ([(CONTENT_TYPE, ct)], bytes).into_response()
}

/// Headers for add-on files: the add-on may load only its own files, can't
/// connect anywhere, runs sandboxed (opaque origin: no cookies, no panel
/// socket, no storage of the panel), and only the panel may frame it.
/// `origin` is the panel's own origin (https on the LAN, http for Desk View)
/// and `prefix` where add-on files are served there.
pub fn addon_headers(resp: &mut Response, origin: &str, prefix: &str, path: &str) {
    let id = path
        .strip_prefix(prefix)
        .and_then(|p| p.split('/').next())
        .filter(|id| dockmo_core::automation::valid_id(id))
        .unwrap_or("none");
    let own = format!("{origin}{prefix}{id}/");
    let csp = format!(
        "default-src 'none'; script-src {own}; style-src {own} 'unsafe-inline'; \
         img-src {own} data: blob:; font-src {own}; media-src {own}; connect-src 'none'; \
         worker-src 'none'; object-src 'none'; form-action 'none'; base-uri 'none'; \
         frame-ancestors {origin}; sandbox allow-scripts"
    );
    let h = resp.headers_mut();
    if let Ok(v) = HeaderValue::from_str(&csp) {
        h.insert(CONTENT_SECURITY_POLICY, v);
    }
    h.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    h.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    // Loaded by an opaque-origin (sandboxed) document, so not same-origin.
    h.insert(
        HeaderName::from_static("cross-origin-resource-policy"),
        HeaderValue::from_static("cross-origin"),
    );
    h.insert(
        HeaderName::from_static("permissions-policy"),
        HeaderValue::from_static(
            "camera=(), microphone=(), geolocation=(), payment=(), usb=(), \
             clipboard-read=(), clipboard-write=(), fullscreen=(), display-capture=()",
        ),
    );
}

// ---------------- Settings page (admin, session cookie) ----------------

pub fn status_json(st: &AppState) -> Value {
    let a = st.auto.lock();
    let tokens: Vec<Value> = a
        .cfg
        .tokens
        .tokens
        .iter()
        .map(|t| {
            json!({
                "id": t.id, "name": t.name, "ns": t.ns, "scopes": t.scopes, "lan": t.lan,
                "addon": t.addon, "created_ms": t.created_ms, "last_used_ms": t.last_used_ms,
            })
        })
        .collect();
    let addons: Vec<Value> = a
        .addons
        .iter()
        .map(|e| match &e.manifest {
            Ok(m) => json!({
                "id": e.folder, "ok": true, "manifest": m,
                "enabled": a.cfg.enabled_addons.contains(&e.folder),
            }),
            Err(err) => json!({ "id": e.folder, "ok": false, "error": err, "enabled": false }),
        })
        .collect();
    let port = *st.admin_port.read().unwrap_or_else(|e| e.into_inner());
    let outbound: Vec<Value> = rules::webhook_urls(&a.cfg.rules)
        .into_iter()
        .map(|(url, rule)| {
            json!({
                "host": rules::url_host(&url), "last": a.webhook_last.get(&url),
                "url": url, "rule": rule,
            })
        })
        .collect();
    let lan_port = *st.lan_port.read().unwrap_or_else(|e| e.into_inner());
    let (lan_urls, pin) = {
        let net = st.net.read().unwrap_or_else(|e| e.into_inner());
        let urls: Vec<String> = net
            .advertised
            .iter()
            .map(|ip| format!("https://{ip}:{lan_port}/ext/v1"))
            .collect();
        (urls, format!("sha256//{}", b64_std(&net.spki)))
    };
    json!({
        "outbound": outbound,
        "allow_lan_push": a.cfg.allow_lan_push,
        "lan_urls": lan_urls,
        "lan_pin": pin,
        "tokens": tokens,
        "rules": a.cfg.rules,
        "addons": addons,
        "addons_dir": st.data_dir.join(ADDONS_DIR).display().to_string(),
        "api_base": format!("http://127.0.0.1:{port}/ext/v1"),
        "active_app": a.active_app,
        "readable_topics": addons::READABLE_TOPICS,
    })
}

fn b64_std(b: &[u8]) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(b)
}

#[derive(Deserialize)]
pub struct AutoSettingsReq {
    allow_lan_push: Option<bool>,
}

pub async fn api_settings(State(st): State<Shared>, Json(b): Json<AutoSettingsReq>) -> Response {
    let mut a = st.auto.lock();
    if let Some(v) = b.allow_lan_push {
        a.cfg.allow_lan_push = v;
        tracing::info!(
            "push API from other devices: {}",
            if v { "on" } else { "off" }
        );
    }
    save(&st, &a);
    drop(a);
    Json(status_json(&st)).into_response()
}

pub async fn api_status(State(st): State<Shared>) -> Json<Value> {
    {
        let entries = scan_addons(&st.data_dir.join(ADDONS_DIR));
        st.auto.lock().addons = entries;
    }
    Json(status_json(&st))
}

#[derive(Deserialize)]
pub struct NewToken {
    name: String,
    scopes: Vec<String>,
    #[serde(default)]
    lan: bool,
}

pub async fn api_token_create(State(st): State<Shared>, Json(b): Json<NewToken>) -> Response {
    let mut scopes = Vec::new();
    for s in &b.scopes {
        match Scope::parse(s) {
            Some(Scope::Events) | None => return bad(format!("unknown permission {s:?}")),
            Some(sc) => scopes.push(sc),
        }
    }
    let mut a = st.auto.lock();
    match a.cfg.tokens.create(&b.name, &scopes, None, b.lan, now_ms()) {
        Ok((t, secret)) => {
            save(&st, &a);
            Json(json!({ "token": secret, "id": t.id, "ns": t.ns })).into_response()
        }
        Err(e) => bad(e),
    }
}

#[derive(Deserialize)]
pub struct IdReq {
    id: String,
}

pub async fn api_token_revoke(State(st): State<Shared>, Json(b): Json<IdReq>) -> Response {
    let mut a = st.auto.lock();
    if !a.cfg.tokens.revoke(&b.id) {
        return error(StatusCode::NOT_FOUND, "no_such_token");
    }
    save(&st, &a);
    drop(a);
    Json(status_json(&st)).into_response()
}

#[derive(Deserialize)]
pub struct RulesReq {
    rules: Vec<rules::Rule>,
}

pub async fn api_rules(State(st): State<Shared>, body: Bytes) -> Response {
    let r: RulesReq = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(e) => return bad(e.to_string()),
    };
    if let Err(e) = rules::validate(&r.rules) {
        return bad(e);
    }
    let mut a = st.auto.lock();
    a.cfg.rules = r.rules;
    save(&st, &a);
    drop(a);
    Json(status_json(&st)).into_response()
}

/// "Try it" button: runs a rule's actions now.
pub async fn api_rule_run(State(st): State<Shared>, Json(b): Json<IdReq>) -> Response {
    let actions = {
        let a = st.auto.lock();
        match a.cfg.rules.iter().find(|r| r.id == b.id) {
            Some(r) => r.then.iter().map(|x| plain(&r.name, x.clone())).collect(),
            None => return error(StatusCode::NOT_FOUND, "no_such_rule"),
        }
    };
    run_actions(&st, actions, "test");
    Json(json!({ "ok": true })).into_response()
}

#[derive(Deserialize)]
pub struct AddonReq {
    id: String,
    enabled: bool,
}

/// Turns an add-on on (making its token, shown once) or off (revoking it).
pub async fn api_addon(State(st): State<Shared>, Json(b): Json<AddonReq>) -> Response {
    let entries = scan_addons(&st.data_dir.join(ADDONS_DIR));
    let mut a = st.auto.lock();
    a.addons = entries;
    let mut out = json!({ "ok": true });
    if b.enabled {
        let Some(m) = a
            .addons
            .iter()
            .find(|e| e.folder == b.id)
            .and_then(|e| e.manifest.as_ref().ok())
            .cloned()
        else {
            return error(StatusCode::NOT_FOUND, "no_such_addon");
        };
        if !a.cfg.enabled_addons.contains(&m.id) {
            a.cfg.enabled_addons.push(m.id.clone());
        }
        a.cfg.tokens.revoke_addon(&m.id);
        let mut scopes = vec![Scope::Values];
        if !m.events.is_empty() {
            scopes.push(Scope::Events);
        }
        match a
            .cfg
            .tokens
            .create(&m.name, &scopes, Some(&m.id), false, now_ms())
        {
            Ok((_, secret)) => out["token"] = json!(secret),
            Err(e) => return bad(e),
        }
    } else {
        a.cfg.enabled_addons.retain(|x| x != &b.id);
        a.cfg.tokens.revoke_addon(&b.id);
        a.events.remove(&b.id);
    }
    save(&st, &a);
    drop(a);
    publish_addons(&st);
    out["status"] = status_json(&st);
    Json(out).into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scans_addon_folders() {
        let dir = std::env::temp_dir().join(format!("dockmo-addons-{}", now_ms()));
        let good = dir.join("hello");
        std::fs::create_dir_all(&good).unwrap();
        std::fs::write(
            good.join(addons::MANIFEST),
            r#"{"id":"hello","name":"Hello","version":"1","widgets":[{"id":"m","name":"M","entry":"w.html"}]}"#,
        )
        .unwrap();
        let wrong = dir.join("other");
        std::fs::create_dir_all(&wrong).unwrap();
        std::fs::write(
            wrong.join(addons::MANIFEST),
            r#"{"id":"hello","name":"Hello","version":"1","widgets":[{"id":"m","name":"M","entry":"w.html"}]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(dir.join("empty")).unwrap();
        let list = scan_addons(&dir);
        assert_eq!(list.len(), 3);
        assert!(list[1].manifest.is_ok(), "hello");
        assert!(list[0].manifest.is_err(), "empty");
        assert!(list[2].manifest.is_err(), "folder/id mismatch");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
