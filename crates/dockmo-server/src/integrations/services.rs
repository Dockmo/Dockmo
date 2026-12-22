//! Per-service refresh, live connections, phone actions and PC settings.

use super::net::{self, check, get_json, request, Via};
use super::{block_on, lock, mqtt, Hub, Publish};
use crate::state::AppState;
use dockmo_core::integrations::parse;
use dockmo_core::integrations::{
    magic_packet, osc_message, parse_mac, valid_id, valid_repo, IntegrationsConfig, PrinterConfig,
    PrinterKind,
};
use dockmo_core::layout::Widget;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::sync::{mpsc, oneshot};

fn cfg(st: &AppState) -> IntegrationsConfig {
    st.lock().config.integrations.clone()
}

/// (page/widget key, widget) for every widget of `kind` in the layout.
fn widgets_of(st: &AppState, kind: &str) -> Vec<(String, Widget)> {
    let g = st.lock();
    g.layout
        .pages
        .iter()
        .flat_map(|p| {
            p.widgets
                .iter()
                .filter(|w| w.kind == kind)
                .map(move |w| (format!("{}/{}", p.id, w.id), w.clone()))
        })
        .collect()
}

fn cs<'a>(w: &'a Widget, k: &str) -> &'a str {
    w.config.get(k).and_then(Value::as_str).unwrap_or("")
}

fn off(why: &str) -> Value {
    json!({ "state": "off", "error": why })
}

fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

/// Refreshes one topic and returns its value for phones.
pub(super) async fn refresh(st: &AppState, topic: &str) -> Value {
    let c = cfg(st);
    let hub = &st.integrations;
    let (id, r): (&str, Result<Value, String>) = match topic {
        "ha" if c.home_assistant.enabled => ("home_assistant", ha(st, &c).await),
        "mqtt" if c.mqtt.enabled => ("mqtt", Ok(mqtt_values(st))),
        "printers" => ("printers", Ok(printers(st, &c).await)),
        "jellyfin" if c.jellyfin.enabled => ("jellyfin", jellyfin(st, &c).await),
        "sites" if c.sites.enabled => ("sites", Ok(sites(&c).await)),
        "github" if c.github.enabled => ("github", github(hub, &c).await),
        "gitea" if c.gitea.enabled => ("gitea", gitea(hub, &c).await),
        "containers" if c.containers.enabled => ("containers", containers(st, &c).await),
        _ => return off("disabled"),
    };
    if topic != "printers" && topic != "mqtt" {
        hub.set_health(id, &r.as_ref().map(|_| ()).map_err(Clone::clone));
    }
    match r {
        Ok(mut v) => {
            if v.get("state").is_none() {
                v["state"] = json!("ok");
            }
            v
        }
        Err(e) => json!({ "state": "error", "error": e }),
    }
}

// ---- Home Assistant ----

async fn ha(st: &AppState, c: &IntegrationsConfig) -> Result<Value, String> {
    let h = &c.home_assistant;
    let token = st.integrations.secret("home_assistant");
    if token.is_empty() {
        return Err("token_needed".into());
    }
    let auth = bearer(&token);
    let mut items = Map::new();
    let mut cache: BTreeMap<String, Value> = BTreeMap::new();
    let mut last_err = None;
    for (key, w) in widgets_of(st, "ha_entity") {
        let e = cs(&w, "entity");
        if !parse::valid_entity(e) {
            items.insert(key, json!({ "error": "bad_entity" }));
            continue;
        }
        if !cache.contains_key(e) {
            let v = match get_json(
                Via::Url(&h.url),
                &h.cert_sha256,
                &format!("/api/states/{e}"),
                &[("authorization", &auth)],
            )
            .await
            {
                Ok(v) => parse::ha_state(&v),
                Err(err) => {
                    if err != "not_found" {
                        last_err = Some(err.clone());
                    }
                    json!({ "error": err })
                }
            };
            cache.insert(e.to_string(), v);
        }
        let mut v = cache[e].clone();
        v["tap"] = json!(parse::ha_tap_service(e).is_some());
        items.insert(key, v);
    }
    match last_err {
        Some(e) if items.values().all(|v| v.get("error").is_some()) => Err(e),
        _ => Ok(json!({ "items": items })),
    }
}

fn widget_for(st: &AppState, a: &Value, kind: &str) -> Result<Widget, String> {
    let page = a
        .get("page")
        .and_then(Value::as_str)
        .ok_or("page missing")?;
    let id = a
        .get("widget")
        .and_then(Value::as_str)
        .ok_or("widget missing")?;
    let g = st.lock();
    let w = g.layout.widget(page, id).ok_or("no such widget")?;
    if w.kind != kind {
        return Err("wrong widget".into());
    }
    Ok(w.clone())
}

fn ha_tap(st: &AppState, a: &Value) -> Result<Value, String> {
    let c = cfg(st);
    if !c.home_assistant.enabled {
        return Err("disabled".into());
    }
    let w = widget_for(st, a, "ha_entity")?;
    let e = cs(&w, "entity");
    if !parse::valid_entity(e) {
        return Err("bad_entity".into());
    }
    let (domain, svc) = parse::ha_tap_service(e).ok_or("read_only")?;
    let auth = bearer(&st.integrations.secret("home_assistant"));
    let body = serde_json::to_vec(&json!({ "entity_id": e })).unwrap_or_default();
    let h = &c.home_assistant;
    let r = block_on(request(
        Via::Url(&h.url),
        &h.cert_sha256,
        "POST",
        &format!("/api/services/{domain}/{svc}"),
        &[("authorization", &auth)],
        Some(body),
    ))?;
    check(&r)?;
    st.integrations.stale("ha");
    Ok(json!({}))
}

// ---- MQTT ----

fn mqtt_values(st: &AppState) -> Value {
    let vals = lock(&st.integrations.mqtt_values);
    let mut items = Map::new();
    for (key, w) in widgets_of(st, "mqtt") {
        let t = cs(&w, "state_topic");
        if t.is_empty() {
            continue;
        }
        let v = vals.get(t).cloned();
        let on = v.as_deref().map(|v| {
            v == cs(&w, "payload_on")
                || (cs(&w, "payload_on").is_empty() && matches!(v, "1" | "on" | "ON" | "true"))
        });
        items.insert(key, json!({ "value": v, "on": on }));
    }
    let connected = lock(&st.integrations.mqtt_tx).is_some();
    json!({ "items": items, "connected": connected })
}

fn mqtt_tap(st: &AppState, a: &Value) -> Result<Value, String> {
    let c = cfg(st);
    if !c.mqtt.enabled {
        return Err("disabled".into());
    }
    let w = widget_for(st, a, "mqtt")?;
    let topic = cs(&w, "command_topic");
    if topic.is_empty() || topic.contains(['#', '+']) {
        return Err("no_command_topic".into());
    }
    // Toggle between payload_on / payload_off when both are set, else send payload.
    let (on, offp) = (cs(&w, "payload_on"), cs(&w, "payload_off"));
    let payload = if !on.is_empty() && !offp.is_empty() {
        let cur = lock(&st.integrations.mqtt_values)
            .get(cs(&w, "state_topic"))
            .cloned();
        if cur.as_deref() == Some(on) {
            offp
        } else {
            on
        }
    } else {
        cs(&w, "payload")
    };
    publish_via(&st.integrations, None, topic, payload.as_bytes())?;
    Ok(json!({}))
}

/// Sends through the live MQTT (or Bambu) connection, starting it if needed.
fn publish_via(hub: &Hub, bambu: Option<&str>, topic: &str, payload: &[u8]) -> Result<(), String> {
    hub.want_live();
    // The refresh loop starts the connection within a second or two.
    let mut tx = None;
    for _ in 0..50 {
        tx = match bambu {
            None => lock(&hub.mqtt_tx).clone(),
            Some(id) => lock(&hub.bambu_tx).get(id).cloned(),
        };
        if tx.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let tx = tx.ok_or("not_connected")?;
    let (reply, rx) = oneshot::channel();
    tx.blocking_send(Publish {
        topic: topic.into(),
        payload: payload.to_vec(),
        reply,
    })
    .map_err(|_| "not_connected")?;
    block_on(async { tokio::time::timeout(net::TIMEOUT, rx).await })
        .map_err(|_| "timeout")?
        .map_err(|_| "not_connected")?
}

/// A live connection: "mqtt" or "bambu:<printer id>". Reconnects with backoff.
pub(super) async fn live(st: crate::state::Shared, key: String) {
    let mut wait = 1u64;
    loop {
        let r = live_once(&st, &key).await;
        let id = if key == "mqtt" {
            "mqtt".to_string()
        } else {
            key.replace("bambu:", "printer:")
        };
        st.integrations.set_health(&id, &r);
        if key == "mqtt" {
            *lock(&st.integrations.mqtt_tx) = None;
        }
        tokio::time::sleep(Duration::from_secs(wait)).await;
        wait = (wait * 2).min(30);
    }
}

async fn live_once(st: &AppState, key: &str) -> Result<(), String> {
    let c = cfg(st);
    let (host, port, tls, pin, user, pass, subs, bambu_id) = if key == "mqtt" {
        let m = &c.mqtt;
        let subs: Vec<String> = widgets_of(st, "mqtt")
            .iter()
            .map(|(_, w)| cs(w, "state_topic").to_string())
            .filter(|t| !t.is_empty())
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        (
            m.host.clone(),
            m.port,
            m.tls,
            m.cert_sha256.clone(),
            m.username.clone(),
            st.integrations.secret("mqtt"),
            subs,
            None,
        )
    } else {
        let id = key.trim_start_matches("bambu:");
        let p = c.printers.iter().find(|p| p.id == id).ok_or("disabled")?;
        // Bambu LAN mode: MQTT over TLS on 8883, user "bblp", access code as password.
        let host = p
            .url
            .trim_start_matches("mqtts://")
            .trim_end_matches('/')
            .to_string();
        (
            host,
            8883,
            true,
            p.cert_sha256.clone(),
            "bblp".into(),
            st.integrations.secret(&format!("printer:{id}")),
            vec![format!("device/{}/report", p.serial)],
            Some((id.to_string(), p.serial.clone())),
        )
    };
    if pass.is_empty() && bambu_id.is_some() {
        return Err("token_needed".into());
    }
    let io = net::connect(&host, port, tls, &pin).await?;
    let client_id = format!("dockmo-{:08x}", dockmo_core::now_ms() as u32);
    let mut cl = mqtt::handshake(io, &client_id, &user, &pass).await?;
    if !subs.is_empty() {
        cl.send(&mqtt::subscribe_packet(1, &subs)).await?;
    }
    let (tx, mut rx) = mpsc::channel::<Publish>(16);
    match &bambu_id {
        None => *lock(&st.integrations.mqtt_tx) = Some(tx),
        Some((id, serial)) => {
            lock(&st.integrations.bambu_tx).insert(id.clone(), tx);
            // Ask for a full report once; later reports are partial.
            let full = json!({ "pushing": { "sequence_id": "0", "command": "pushall" } });
            cl.send(&mqtt::publish_packet(
                &format!("device/{serial}/request"),
                full.to_string().as_bytes(),
                false,
            ))
            .await?;
        }
    }
    let health_id = match &bambu_id {
        None => "mqtt".to_string(),
        Some((id, _)) => format!("printer:{id}"),
    };
    st.integrations.set_health(&health_id, &Ok(()));
    let mut ping = tokio::time::interval(Duration::from_secs(20));
    loop {
        tokio::select! {
            p = mqtt::read_packet(&mut cl.rd) => {
                if let mqtt::Packet::Publish { topic, payload } = p? {
                    match &bambu_id {
                        None => {
                            let v: String = String::from_utf8_lossy(&payload).chars().take(200).collect();
                            lock(&st.integrations.mqtt_values).insert(topic, v);
                        }
                        Some((id, _)) => {
                            if let Ok(v) = serde_json::from_slice::<Value>(&payload) {
                                if let Some(pr) = v.get("print") {
                                    let mut m = lock(&st.integrations.bambu);
                                    parse::merge(m.entry(id.clone()).or_insert(json!({})), pr);
                                }
                            }
                        }
                    }
                }
            }
            Some(cmd) = rx.recv() => {
                let r = cl.send(&mqtt::publish_packet(&cmd.topic, &cmd.payload, false)).await;
                let _ = cmd.reply.send(r.clone());
                r?;
            }
            _ = ping.tick() => cl.send(&mqtt::PINGREQ).await?,
        }
    }
}

// ---- 3D printers ----

async fn printer_status(st: &AppState, p: &PrinterConfig) -> Result<Value, String> {
    let key = st.integrations.secret(&format!("printer:{}", p.id));
    let hdr: Vec<(&str, &str)> = if key.is_empty() {
        vec![]
    } else {
        vec![("x-api-key", key.as_str())]
    };
    match p.kind {
        PrinterKind::Octoprint => {
            let job = get_json(Via::Url(&p.url), &p.cert_sha256, "/api/job", &hdr).await?;
            // 409 = printer not connected to OctoPrint.
            let pr = match get_json(Via::Url(&p.url), &p.cert_sha256, "/api/printer", &hdr).await {
                Ok(v) => v,
                Err(e) if e == "http_409" => Value::Null,
                Err(e) => return Err(e),
            };
            Ok(parse::octoprint(&job, &pr))
        }
        PrinterKind::Moonraker => {
            let v = get_json(
                Via::Url(&p.url),
                &p.cert_sha256,
                "/printer/objects/query?print_stats&virtual_sdcard&extruder&heater_bed",
                &hdr,
            )
            .await?;
            Ok(parse::moonraker(&v))
        }
        PrinterKind::Bambu => {
            let m = lock(&st.integrations.bambu);
            Ok(m.get(&p.id)
                .map(parse::bambu)
                .unwrap_or_else(|| json!({ "state": "connecting" })))
        }
    }
}

async fn printers(st: &AppState, c: &IntegrationsConfig) -> Value {
    let mut out = Vec::new();
    for p in c.printers.iter().filter(|p| p.enabled) {
        let r = printer_status(st, p).await;
        if p.kind != PrinterKind::Bambu {
            st.integrations.set_health(
                &format!("printer:{}", p.id),
                &r.as_ref().map(|_| ()).map_err(Clone::clone),
            );
        }
        let mut v = r.unwrap_or_else(|e| json!({ "state": "error", "error": e }));
        v["id"] = json!(p.id);
        v["name"] = json!(if p.name.is_empty() { &p.id } else { &p.name });
        v["kind"] = json!(p.kind);
        out.push(v);
    }
    json!({ "printers": out, "state": "ok" })
}

fn printer_cmd(st: &AppState, a: &Value, cmd: &str) -> Result<Value, String> {
    let id = a
        .get("printer")
        .and_then(Value::as_str)
        .ok_or("printer missing")?;
    let c = cfg(st);
    let p = c
        .printers
        .iter()
        .find(|p| p.id == id && p.enabled)
        .ok_or("no such printer")?;
    let key = st.integrations.secret(&format!("printer:{id}"));
    let hdr: Vec<(&str, &str)> = if key.is_empty() {
        vec![]
    } else {
        vec![("x-api-key", key.as_str())]
    };
    match p.kind {
        PrinterKind::Octoprint => {
            let body = match cmd {
                "cancel" => json!({ "command": "cancel" }),
                c => json!({ "command": "pause", "action": c }),
            };
            let r = block_on(request(
                Via::Url(&p.url),
                &p.cert_sha256,
                "POST",
                "/api/job",
                &hdr,
                Some(body.to_string().into_bytes()),
            ))?;
            check(&r)?;
        }
        PrinterKind::Moonraker => {
            let r = block_on(request(
                Via::Url(&p.url),
                &p.cert_sha256,
                "POST",
                &format!("/printer/print/{cmd}"),
                &hdr,
                None,
            ))?;
            check(&r)?;
        }
        PrinterKind::Bambu => {
            let c = if cmd == "cancel" { "stop" } else { cmd };
            let body = json!({ "print": { "sequence_id": "0", "command": c, "param": "" } });
            publish_via(
                &st.integrations,
                Some(id),
                &format!("device/{}/request", p.serial),
                body.to_string().as_bytes(),
            )?;
        }
    }
    st.integrations.stale("printers");
    Ok(json!({}))
}

fn held(a: &Value) -> bool {
    a.get("_held_ms").and_then(Value::as_u64).unwrap_or(0) >= crate::actions::HOLD_MS
}

fn printer_pause(st: &AppState, a: &Value) -> Result<Value, String> {
    printer_cmd(st, a, "pause")
}
fn printer_resume(st: &AppState, a: &Value) -> Result<Value, String> {
    printer_cmd(st, a, "resume")
}
/// Cancelling a print always needs hold-to-confirm.
fn printer_cancel(st: &AppState, a: &Value) -> Result<Value, String> {
    if !held(a) {
        return Err("hold_to_confirm".into());
    }
    printer_cmd(st, a, "cancel")
}

// ---- Jellyfin ----

fn jf_auth(token: &str) -> String {
    format!("MediaBrowser Client=\"Dockmo\", Device=\"Dockmo\", DeviceId=\"dockmo\", Version=\"{}\", Token=\"{token}\"", env!("CARGO_PKG_VERSION"))
}

async fn jellyfin(st: &AppState, c: &IntegrationsConfig) -> Result<Value, String> {
    let token = st.integrations.secret("jellyfin");
    if token.is_empty() {
        return Err("token_needed".into());
    }
    let j = &c.jellyfin;
    let v = get_json(
        Via::Url(&j.url),
        &j.cert_sha256,
        "/Sessions?ActiveWithinSeconds=900",
        &[("authorization", &jf_auth(&token))],
    )
    .await?;
    Ok(json!({ "sessions": parse::jellyfin(&v) }))
}

fn jellyfin_playpause(st: &AppState, a: &Value) -> Result<Value, String> {
    let c = cfg(st);
    if !c.jellyfin.enabled {
        return Err("disabled".into());
    }
    let id = a
        .get("session")
        .and_then(Value::as_str)
        .ok_or("session missing")?;
    if !parse::valid_session_id(id) {
        return Err("bad session".into());
    }
    let j = &c.jellyfin;
    let auth = jf_auth(&st.integrations.secret("jellyfin"));
    let r = block_on(request(
        Via::Url(&j.url),
        &j.cert_sha256,
        "POST",
        &format!("/Sessions/{id}/Playing/PlayPause"),
        &[("authorization", &auth)],
        None,
    ))?;
    check(&r)?;
    st.integrations.stale("jellyfin");
    Ok(json!({}))
}

// ---- Website status ----

async fn sites(c: &IntegrationsConfig) -> Value {
    let mut out = Vec::new();
    for s in c.sites.sites.iter().take(20) {
        let start = std::time::Instant::now();
        let r = request(Via::Url(&s.url), "", "GET", "", &[], None).await;
        let ms = start.elapsed().as_millis() as u64;
        let name = if s.name.is_empty() { &s.url } else { &s.name };
        out.push(match r {
            Ok(r) => json!({ "name": name, "up": r.status < 500, "code": r.status, "ms": ms }),
            Err(e) => json!({ "name": name, "up": false, "error": e }),
        });
    }
    json!({ "sites": out })
}

// ---- GitHub / Gitea ----

async fn github(hub: &Hub, c: &IntegrationsConfig) -> Result<Value, String> {
    const API: &str = "https://api.github.com";
    let token = hub.secret("github");
    let auth = bearer(&token);
    let mut hdr = vec![("x-github-api-version", "2022-11-28")];
    if !token.is_empty() {
        hdr.push(("authorization", auth.as_str()));
    }
    let reviews = if token.is_empty() {
        Value::Null // needs to know who "me" is
    } else {
        json!(parse::reviews(
            &get_json(
                Via::Url(API),
                "",
                "/search/issues?q=is%3Aopen+is%3Apr+review-requested%3A%40me&per_page=20",
                &hdr
            )
            .await?
        ))
    };
    let (mut runs, mut stars) = (Vec::new(), Vec::new());
    for r in c.github.repos.iter().filter(|r| valid_repo(r)).take(10) {
        if let Ok(v) = get_json(Via::Url(API), "", &format!("/repos/{r}"), &hdr).await {
            stars.extend(parse::stars(r, &v));
        }
        match get_json(
            Via::Url(API),
            "",
            &format!("/repos/{r}/actions/runs?per_page=1"),
            &hdr,
        )
        .await
        {
            Ok(v) => runs.extend(parse::latest_run(r, &v)),
            Err(e) if e == "auth" => return Err(e),
            Err(_) => {}
        }
    }
    Ok(json!({ "reviews": reviews, "runs": runs, "stars": stars }))
}

async fn gitea(hub: &Hub, c: &IntegrationsConfig) -> Result<Value, String> {
    let g = &c.gitea;
    let token = hub.secret("gitea");
    let auth = format!("token {token}");
    let hdr: Vec<(&str, &str)> = if token.is_empty() {
        vec![]
    } else {
        vec![("authorization", auth.as_str())]
    };
    let base = format!("{}/api/v1", g.url.trim_end_matches('/'));
    let reviews = if token.is_empty() {
        Value::Null
    } else {
        json!(parse::reviews(
            &get_json(
                Via::Url(&base),
                &g.cert_sha256,
                "/repos/issues/search?type=pulls&state=open&review_requested=true&limit=20",
                &hdr
            )
            .await?
        ))
    };
    let (mut runs, mut stars) = (Vec::new(), Vec::new());
    for r in g.repos.iter().filter(|r| valid_repo(r)).take(10) {
        match get_json(
            Via::Url(&base),
            &g.cert_sha256,
            &format!("/repos/{r}"),
            &hdr,
        )
        .await
        {
            Ok(v) => stars.extend(parse::stars(r, &v)),
            Err(e) if e.starts_with("untrusted_cert") || e == "unreachable" => return Err(e),
            Err(_) => {}
        }
        // Gitea Actions (1.22+); older servers just have no runs.
        if let Ok(v) = get_json(
            Via::Url(&base),
            &g.cert_sha256,
            &format!("/repos/{r}/actions/tasks?limit=1"),
            &hdr,
        )
        .await
        {
            runs.extend(parse::latest_run(r, &v));
        }
    }
    Ok(json!({ "reviews": reviews, "runs": runs, "stars": stars }))
}

// ---- Containers ----

fn engine_sockets(configured: &str) -> Vec<String> {
    if !configured.is_empty() {
        return vec![configured.to_string()];
    }
    if cfg!(windows) {
        return vec![
            r"\\.\pipe\docker_engine".into(),
            r"\\.\pipe\podman-machine-default".into(),
        ];
    }
    let mut v = vec!["/var/run/docker.sock".to_string()];
    if let Some(h) = std::env::var_os("HOME") {
        v.push(format!("{}/.docker/run/docker.sock", h.to_string_lossy()));
    }
    if let Some(r) = std::env::var_os("XDG_RUNTIME_DIR") {
        let r = r.to_string_lossy();
        v.push(format!("{r}/docker.sock"));
        v.push(format!("{r}/podman/podman.sock"));
    }
    v.push("/run/podman/podman.sock".into());
    v
}

async fn engine(c: &IntegrationsConfig, method: &str, path: &str) -> Result<net::Response, String> {
    let mut last = "not_running".to_string();
    for s in engine_sockets(&c.containers.socket) {
        match request(Via::Socket(&s), "", method, path, &[], None).await {
            Ok(r) => return Ok(r),
            Err(e) => {
                if e == "no_access" {
                    last = e;
                }
            }
        }
    }
    Err(last)
}

async fn containers(st: &AppState, c: &IntegrationsConfig) -> Result<Value, String> {
    let r = engine(c, "GET", "/containers/json?all=1").await?;
    check(&r)?;
    let list = parse::containers(&r.json()?);
    let ids = list
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| x["id"].as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    *lock(&st.integrations.container_ids) = ids;
    Ok(json!({ "containers": list }))
}

fn container_op(st: &AppState, a: &Value, op: &str) -> Result<Value, String> {
    let c = cfg(st);
    if !c.containers.enabled {
        return Err("disabled".into());
    }
    let id = a.get("id").and_then(Value::as_str).ok_or("id missing")?;
    if !parse::valid_container_id(id) || !lock(&st.integrations.container_ids).contains(id) {
        return Err("no such container".into());
    }
    let r = block_on(engine(&c, "POST", &format!("/containers/{id}/{op}")))?;
    // 304 = already in that state.
    if r.status != 304 {
        check(&r)?;
    }
    st.integrations.stale("containers");
    Ok(json!({}))
}

fn container_start(st: &AppState, a: &Value) -> Result<Value, String> {
    container_op(st, a, "start")
}
fn container_stop(st: &AppState, a: &Value) -> Result<Value, String> {
    container_op(st, a, "stop")
}
fn container_restart(st: &AppState, a: &Value) -> Result<Value, String> {
    container_op(st, a, "restart")
}

// ---- Wake-on-LAN and OSC ----

fn wol_wake(st: &AppState, a: &Value) -> Result<Value, String> {
    let c = cfg(st);
    if !c.wol.enabled {
        return Err("disabled".into());
    }
    let w = widget_for(st, a, "wol")?;
    let t = c
        .wol
        .targets
        .iter()
        .find(|t| t.name == cs(&w, "target"))
        .ok_or("no such target")?;
    let mac = parse_mac(&t.mac).ok_or("bad MAC")?;
    let dest: std::net::Ipv4Addr = if t.broadcast.is_empty() {
        std::net::Ipv4Addr::BROADCAST
    } else {
        t.broadcast.parse().map_err(|_| "bad broadcast address")?
    };
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    sock.set_broadcast(true).map_err(|e| e.to_string())?;
    let p = magic_packet(mac);
    for port in [9u16, 7] {
        sock.send_to(&p, (dest, port)).map_err(|e| e.to_string())?;
    }
    Ok(json!({}))
}

fn osc_send(st: &AppState, a: &Value) -> Result<Value, String> {
    let c = cfg(st);
    if !c.osc.enabled || c.osc.host.is_empty() || c.osc.port == 0 {
        return Err("disabled".into());
    }
    let w = widget_for(st, a, "osc")?;
    let args = w
        .config
        .get("args")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let msg = osc_message(cs(&w, "address"), &args)?;
    let sock = std::net::UdpSocket::bind("0.0.0.0:0").map_err(|e| e.to_string())?;
    sock.send_to(&msg, (c.osc.host.as_str(), c.osc.port))
        .map_err(|_| "unreachable")?;
    Ok(json!({}))
}

// ---- Registry ----

use crate::actions::ActionDef;
use dockmo_core::permissions::Ability;

pub fn actions() -> &'static [ActionDef] {
    const fn d(id: &'static str, ability: Ability, handler: crate::actions::Handler) -> ActionDef {
        ActionDef {
            id,
            ability,
            handler,
        }
    }
    const SH: Ability = Ability::SmartHome;
    static DEFS: [ActionDef; 12] = [
        d("ha.tap", SH, ha_tap),
        d("mqtt.tap", SH, mqtt_tap),
        d("printer.pause", SH, printer_pause),
        d("printer.resume", SH, printer_resume),
        d("printer.cancel", SH, printer_cancel),
        d("jellyfin.playpause", SH, jellyfin_playpause),
        d("wol.wake", SH, wol_wake),
        d("osc.send", SH, osc_send),
        d("container.start", Ability::Containers, container_start),
        d("container.stop", Ability::Containers, container_stop),
        d("container.restart", Ability::Containers, container_restart),
        d("integrations.ping", Ability::Integrations, |_, _| {
            Ok(json!({}))
        }),
    ];
    &DEFS
}

// ---- PC settings ----

/// Section IDs the PC page edits, with the secret each one keeps.
const SECTIONS: &[(&str, &str)] = &[
    ("home_assistant", "home_assistant"),
    ("mqtt", "mqtt"),
    ("printers", ""),
    ("jellyfin", "jellyfin"),
    ("sites", ""),
    ("github", "github"),
    ("gitea", "gitea"),
    ("containers", ""),
    ("wol", ""),
    ("osc", ""),
];

/// Settings and health for the PC page. Secrets show only as `has_secret`.
pub fn admin_view(st: &AppState) -> Value {
    let c = cfg(st);
    let hub = &st.integrations;
    let full = serde_json::to_value(&c).unwrap_or_default();
    let sections: Vec<Value> = SECTIONS
        .iter()
        .map(|(id, secret)| {
            let mut v = json!({ "id": id, "config": full[*id], "health": hub.health(id) });
            if !secret.is_empty() {
                v["has_secret"] = json!(hub.has_secret(secret));
            }
            v
        })
        .collect();
    let printers: Vec<Value> = c
        .printers
        .iter()
        .map(|p| json!({ "id": p.id, "has_secret": hub.has_secret(&format!("printer:{}", p.id)), "health": hub.health(&format!("printer:{}", p.id)) }))
        .collect();
    json!({ "sections": sections, "printers": printers })
}

fn url_ok(u: &str) -> bool {
    u.is_empty() || net::parse_url(u).is_ok()
}

fn trim_url(u: &mut String) {
    *u = u.trim().trim_end_matches('/').to_string();
}

/// Replaces one settings section (validated), and optionally a secret.
/// `secret_key` for printers is the printer ID.
pub fn save_section(
    st: &AppState,
    id: &str,
    value: Option<Value>,
    secret: Option<(&str, &str)>,
) -> Result<(), String> {
    if let Some(value) = value {
        let mut g = st.lock();
        let mut c = g.config.integrations.clone();
        let bad = |what: &str| Err::<(), String>(format!("bad {what}"));
        macro_rules! set {
            ($field:ident) => {
                c.$field =
                    serde_json::from_value(value).map_err(|e| format!("bad settings: {e}"))?
            };
        }
        match id {
            "home_assistant" => set!(home_assistant),
            "jellyfin" => set!(jellyfin),
            "mqtt" => set!(mqtt),
            "printers" => set!(printers),
            "sites" => set!(sites),
            "github" => set!(github),
            "gitea" => set!(gitea),
            "containers" => set!(containers),
            "wol" => set!(wol),
            "osc" => set!(osc),
            _ => return bad("section"),
        }
        trim_url(&mut c.home_assistant.url);
        trim_url(&mut c.jellyfin.url);
        trim_url(&mut c.gitea.url);
        if ![&c.home_assistant.url, &c.jellyfin.url, &c.gitea.url]
            .iter()
            .all(|u| url_ok(u))
        {
            return bad("URL");
        }
        if c.printers.len() > 10 || c.sites.sites.len() > 20 || c.wol.targets.len() > 20 {
            return bad("list (too long)");
        }
        let mut seen = std::collections::HashSet::new();
        for p in &mut c.printers {
            trim_url(&mut p.url);
            if !valid_id(&p.id) || !seen.insert(p.id.clone()) {
                return bad("printer ID");
            }
            let ok = match p.kind {
                PrinterKind::Bambu => {
                    !p.url.contains(['/', ' '])
                        && p.serial.chars().all(|c| c.is_ascii_alphanumeric())
                }
                _ => url_ok(&p.url),
            };
            if !ok {
                return bad("printer address");
            }
        }
        for s in &mut c.sites.sites {
            s.url = s.url.trim().to_string();
            if net::parse_url(&s.url).is_err() {
                return bad("site URL");
            }
        }
        c.github.repos.retain(|r| !r.trim().is_empty());
        c.gitea.repos.retain(|r| !r.trim().is_empty());
        if !c
            .github
            .repos
            .iter()
            .chain(&c.gitea.repos)
            .all(|r| valid_repo(r))
            || c.github.repos.len() > 10
            || c.gitea.repos.len() > 10
        {
            return bad("repository (use owner/name)");
        }
        if c.wol
            .targets
            .iter()
            .any(|t| parse_mac(&t.mac).is_none() || t.name.is_empty())
        {
            return bad("MAC address");
        }
        if c.mqtt.host.contains(['/', ' ']) || c.osc.host.contains(['/', ' ']) {
            return bad("host");
        }
        if c.containers.socket.contains('\n') {
            return bad("socket");
        }
        g.config.integrations = c;
        st.save_config(&g);
    }
    if let Some((key, val)) = secret {
        let key = match id {
            "printers" if valid_id(key) => format!("printer:{key}"),
            _ => match SECTIONS.iter().find(|(s, _)| *s == id) {
                Some((_, k)) if !k.is_empty() => k.to_string(),
                _ => return Err("no secret for this section".into()),
            },
        };
        lock(&st.integrations.secrets).set(&key, val.trim());
        super::save_secrets(st);
    }
    // Drop cached values so phones see the change at the next tick.
    for (t, _) in super::TOPICS {
        st.integrations.stale(t);
    }
    st.notify();
    Ok(())
}

/// "Test" button on the PC page: one refresh of the section's topic.
pub async fn test(st: &AppState, id: &str) -> Value {
    let topic = match id {
        "home_assistant" => "ha",
        "printers" => "printers",
        "jellyfin" => "jellyfin",
        "sites" => "sites",
        "github" => "github",
        "gitea" => "gitea",
        "containers" => "containers",
        "mqtt" => {
            let c = cfg(st);
            let r = async {
                let io = net::connect(&c.mqtt.host, c.mqtt.port, c.mqtt.tls, &c.mqtt.cert_sha256)
                    .await?;
                mqtt::handshake(
                    io,
                    "dockmo-test",
                    &c.mqtt.username,
                    &st.integrations.secret("mqtt"),
                )
                .await
                .map(|_| ())
            }
            .await;
            st.integrations.set_health("mqtt", &r);
            return match r {
                Ok(()) => json!({ "state": "ok" }),
                Err(e) => json!({ "state": "error", "error": e }),
            };
        }
        _ => return json!({ "state": "ok" }),
    };
    let v = refresh(st, topic).await;
    st.notify();
    v
}
