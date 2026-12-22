//! OBS Studio control through obs-websocket (protocol v5).
//!
//! Off by default. When turned on in the PC settings, the helper connects to
//! `ws://127.0.0.1:<port>` only while a phone shows an OBS widget or just
//! pressed one, and drops the connection again after 30 s without interest.
//! Nothing but 127.0.0.1 is ever contacted. The password stays in the
//! private config file on the PC.
//!
//! Status goes to phones on the "obs" data topic; actions are `obs.*`.

use crate::state::Shared;
use base64::Engine;
use dockmo_core::now_ms;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc as stdmpsc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite_obs::tungstenite::Message;

/// How long after the last phone interest the connection is kept.
const LINGER_MS: u64 = 30_000;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);
/// Most scenes sent to phones.
const MAX_SCENES: usize = 60;

// Event subscription bits (obs-websocket protocol.md).
const SUB_GENERAL: u32 = 1 << 0;
const SUB_SCENES: u32 = 1 << 2;
const SUB_OUTPUTS: u32 = 1 << 6;

struct Cmd {
    request_type: &'static str,
    data: Value,
    reply: stdmpsc::Sender<Result<Value, String>>,
}

/// Per-helper OBS state, kept in `AppState`.
pub struct ObsHandle {
    tx: mpsc::Sender<Cmd>,
    rx: Mutex<Option<mpsc::Receiver<Cmd>>>,
    status: Mutex<Value>,
    wanted_until: AtomicU64,
}

impl Default for ObsHandle {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel(32);
        Self {
            tx,
            rx: Mutex::new(Some(rx)),
            status: Mutex::new(off_status()),
            wanted_until: AtomicU64::new(0),
        }
    }
}

fn off_status() -> Value {
    json!({ "state": "off" })
}

impl ObsHandle {
    /// Current status for the "obs" topic.
    pub fn status(&self) -> Value {
        self.status
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    fn set_status(&self, v: Value) {
        *self.status.lock().unwrap_or_else(|e| e.into_inner()) = v;
    }

    /// Sends one request to OBS and waits for the answer. Blocking; call from
    /// an action handler (blocking pool), never from async code.
    pub fn request(&self, request_type: &'static str, data: Value) -> Result<Value, String> {
        self.wanted_until
            .store(now_ms() + LINGER_MS, Ordering::Relaxed);
        let (reply, rx) = stdmpsc::channel();
        self.tx
            .try_send(Cmd {
                request_type,
                data,
                reply,
            })
            .map_err(|e| match e {
                mpsc::error::TrySendError::Full(_) => "obs_busy",
                mpsc::error::TrySendError::Closed(_) => "obs_off",
            })?;
        rx.recv_timeout(REQUEST_TIMEOUT + Duration::from_secs(3))
            .map_err(|_| "obs_timeout".to_string())?
    }
}

/// Starts the background task. Only the first call does anything.
pub fn start(st: Shared) {
    let rx = st.obs.rx.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(rx) = rx {
        tokio::spawn(run(st, rx));
    }
}

fn wanted(st: &Shared) -> bool {
    let until = st.obs.wanted_until.load(Ordering::Relaxed);
    if now_ms() < until {
        return true;
    }
    st.lock()
        .conns
        .values()
        .flatten()
        .any(|c| c.topics.contains("obs"))
}

/// obs-websocket auth: base64(sha256(base64(sha256(password + salt)) + challenge)).
pub fn auth_string(password: &str, salt: &str, challenge: &str) -> String {
    use ring::digest::{digest, SHA256};
    let b64 = base64::engine::general_purpose::STANDARD;
    let secret = b64.encode(digest(&SHA256, format!("{password}{salt}").as_bytes()));
    b64.encode(digest(&SHA256, format!("{secret}{challenge}").as_bytes()))
}

async fn run(st: Shared, mut rx: mpsc::Receiver<Cmd>) {
    let mut failures: u32 = 0;
    let mut held: Option<Cmd> = None;
    loop {
        // Wait for interest or a command.
        if held.is_none() && !wanted(&st) {
            if !matches!(
                st.obs.status().get("state").and_then(|v| v.as_str()),
                Some("off" | "error")
            ) {
                st.obs.set_status(off_status());
            }
            tokio::select! {
                c = rx.recv() => match c { Some(c) => held = Some(c), None => return },
                _ = tokio::time::sleep(Duration::from_secs(1)) => continue,
            }
        }
        let cfg = st.lock().config.obs.clone();
        if !cfg.enabled {
            st.obs
                .set_status(json!({ "state": "off", "error": "disabled" }));
            if let Some(c) = held.take() {
                let _ = c.reply.send(Err("obs_disabled".into()));
            }
            while let Ok(c) = rx.try_recv() {
                let _ = c.reply.send(Err("obs_disabled".into()));
            }
            tokio::time::sleep(Duration::from_secs(1)).await;
            continue;
        }
        st.obs.set_status(json!({ "state": "connecting" }));
        match connect(cfg.port, &cfg.password).await {
            Ok(ws) => {
                failures = 0;
                tracing::info!("connected to OBS on 127.0.0.1:{}", cfg.port);
                session(&st, ws, &mut rx, held.take(), &cfg).await;
                tracing::info!("OBS connection closed");
            }
            Err(e) => {
                failures += 1;
                st.obs.set_status(json!({ "state": "error", "error": e }));
                if let Some(c) = held.take() {
                    let _ = c.reply.send(Err(format!("obs_{e}")));
                }
                // Back off, but answer commands that arrive meanwhile.
                let wait = Duration::from_secs((2u64 << failures.min(3)).min(15));
                let deadline = tokio::time::Instant::now() + wait;
                loop {
                    tokio::select! {
                        c = rx.recv() => match c {
                            Some(c) => { let _ = c.reply.send(Err(format!("obs_{e}"))); }
                            None => return,
                        },
                        _ = tokio::time::sleep_until(deadline) => break,
                    }
                }
            }
        }
    }
}

type Ws = tokio_tungstenite_obs::WebSocketStream<
    tokio_tungstenite_obs::MaybeTlsStream<tokio::net::TcpStream>,
>;

async fn next_json(ws: &mut Ws) -> Result<Value, &'static str> {
    loop {
        match ws.next().await {
            Some(Ok(Message::Text(t))) => {
                return serde_json::from_str(t.as_str()).map_err(|_| "protocol")
            }
            Some(Ok(Message::Close(f))) => {
                // 4009 = AuthenticationFailed.
                return Err(match f.map(|f| u16::from(f.code)) {
                    Some(4009) => "bad_password",
                    Some(4006) | Some(4010) => "unsupported",
                    _ => "closed",
                });
            }
            Some(Ok(_)) => continue,
            Some(Err(_)) | None => return Err("closed"),
        }
    }
}

async fn connect(port: u16, password: &str) -> Result<Ws, &'static str> {
    let url = format!("ws://127.0.0.1:{port}");
    let (mut ws, _) = tokio::time::timeout(
        Duration::from_secs(3),
        tokio_tungstenite_obs::connect_async(url.as_str()),
    )
    .await
    .map_err(|_| "not_running")?
    .map_err(|_| "not_running")?;
    let hello = tokio::time::timeout(REQUEST_TIMEOUT, next_json(&mut ws))
        .await
        .map_err(|_| "protocol")??;
    if hello["op"] != 0 {
        return Err("protocol");
    }
    let mut identify = json!({
        "rpcVersion": 1,
        "eventSubscriptions": SUB_GENERAL | SUB_SCENES | SUB_OUTPUTS,
    });
    if let Some(a) = hello["d"].get("authentication") {
        if password.is_empty() {
            return Err("password_needed");
        }
        let (Some(salt), Some(ch)) = (a["salt"].as_str(), a["challenge"].as_str()) else {
            return Err("protocol");
        };
        identify["authentication"] = json!(auth_string(password, salt, ch));
    }
    ws.send(Message::Text(
        json!({ "op": 1, "d": identify }).to_string().into(),
    ))
    .await
    .map_err(|_| "closed")?;
    let ack = tokio::time::timeout(REQUEST_TIMEOUT, next_json(&mut ws))
        .await
        .map_err(|_| "protocol")??;
    if ack["op"] != 2 {
        return Err("protocol");
    }
    Ok(ws)
}

/// What phones see.
#[derive(Default)]
struct State {
    streaming: bool,
    recording: bool,
    rec_paused: bool,
    virtualcam: bool,
    scene: Option<String>,
    scenes: Vec<String>,
}

impl State {
    fn to_json(&self) -> Value {
        json!({
            "state": "connected",
            "streaming": self.streaming,
            "recording": self.recording,
            "rec_paused": self.rec_paused,
            "virtualcam": self.virtualcam,
            "scene": self.scene,
            "scenes": self.scenes,
        })
    }

    /// Applies a response to one of the status requests.
    fn apply_response(&mut self, kind: &str, d: &Value) {
        let active = d["outputActive"].as_bool().unwrap_or(false);
        match kind {
            "GetStreamStatus" => self.streaming = active,
            "GetRecordStatus" => {
                self.recording = active;
                self.rec_paused = d["outputPaused"].as_bool().unwrap_or(false);
            }
            "GetVirtualCamStatus" => self.virtualcam = active,
            "GetSceneList" => {
                self.scene = d["currentProgramSceneName"].as_str().map(String::from);
                self.scenes = scene_names(&d["scenes"]);
            }
            _ => {}
        }
    }

    /// Applies an event; returns true when the scene list must be re-read.
    fn apply_event(&mut self, kind: &str, d: &Value) -> bool {
        let active = d["outputActive"].as_bool().unwrap_or(false);
        match kind {
            "StreamStateChanged" => self.streaming = active,
            "RecordStateChanged" => {
                self.recording = active;
                self.rec_paused = d["outputState"] == "OBS_WEBSOCKET_OUTPUT_PAUSED";
            }
            "VirtualcamStateChanged" => self.virtualcam = active,
            "CurrentProgramSceneChanged" => self.scene = d["sceneName"].as_str().map(String::from),
            "SceneListChanged" => self.scenes = scene_names(&d["scenes"]),
            "SceneCreated" | "SceneRemoved" | "SceneNameChanged" => return true,
            _ => {}
        }
        false
    }
}

/// OBS lists scenes bottom-up; phones show them top-down like the OBS dock.
fn scene_names(v: &Value) -> Vec<String> {
    let mut s: Vec<(i64, String)> = v
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    Some((
                        x["sceneIndex"].as_i64().unwrap_or(0),
                        x["sceneName"].as_str()?.chars().take(80).collect(),
                    ))
                })
                .collect()
        })
        .unwrap_or_default();
    s.sort_by_key(|x| std::cmp::Reverse(x.0));
    s.into_iter().map(|(_, n)| n).take(MAX_SCENES).collect()
}

const STATUS_REQUESTS: [&str; 4] = [
    "GetStreamStatus",
    "GetRecordStatus",
    "GetVirtualCamStatus",
    "GetSceneList",
];

fn req_msg(request_type: &str, id: &str, data: &Value) -> Message {
    let mut d = json!({ "requestType": request_type, "requestId": id });
    if !data.is_null() {
        d["requestData"] = data.clone();
    }
    Message::Text(json!({ "op": 6, "d": d }).to_string().into())
}

async fn session(
    st: &Shared,
    mut ws: Ws,
    rx: &mut mpsc::Receiver<Cmd>,
    first: Option<Cmd>,
    cfg: &dockmo_core::config::ObsConfig,
) {
    let mut state = State::default();
    let mut pending: HashMap<String, stdmpsc::Sender<Result<Value, String>>> = HashMap::new();
    let mut next_id: u64 = 0;
    for r in STATUS_REQUESTS {
        if ws
            .send(req_msg(r, &format!("s:{r}"), &Value::Null))
            .await
            .is_err()
        {
            return;
        }
    }
    let mut queued: Vec<Cmd> = first.into_iter().collect();
    let mut tick = tokio::time::interval(Duration::from_secs(1));
    let mut idle_since: Option<u64> = None;
    loop {
        for c in queued.drain(..) {
            next_id += 1;
            let id = format!("c:{next_id}");
            if ws
                .send(req_msg(c.request_type, &id, &c.data))
                .await
                .is_err()
            {
                let _ = c.reply.send(Err("obs_closed".into()));
                break;
            }
            pending.insert(id, c.reply);
        }
        tokio::select! {
            c = rx.recv() => match c {
                Some(c) => queued.push(c),
                None => break,
            },
            m = next_json(&mut ws) => {
                let Ok(m) = m else { break };
                let d = &m["d"];
                match m["op"].as_u64() {
                    Some(5) => {
                        let kind = d["eventType"].as_str().unwrap_or("");
                        if kind == "ExitStarted" { break; }
                        if state.apply_event(kind, &d["eventData"]) {
                            let _ = ws.send(req_msg("GetSceneList", "s:GetSceneList", &Value::Null)).await;
                        }
                        st.obs.set_status(state.to_json());
                    }
                    Some(7) => {
                        let id = d["requestId"].as_str().unwrap_or("");
                        let ok = d["requestStatus"]["result"].as_bool().unwrap_or(false);
                        if let Some(kind) = id.strip_prefix("s:") {
                            if ok { state.apply_response(kind, &d["responseData"]); }
                            st.obs.set_status(state.to_json());
                        } else if let Some(reply) = pending.remove(id) {
                            let r = if ok {
                                Ok(d.get("responseData").cloned().unwrap_or(json!({})))
                            } else {
                                Err(format!("obs: {}", d["requestStatus"]["comment"].as_str().unwrap_or("request failed")))
                            };
                            let _ = reply.send(r);
                        }
                    }
                    _ => {}
                }
            },
            _ = tick.tick() => {
                // Settings changed on the PC: reconnect with the new ones.
                if st.lock().config.obs != *cfg { break; }
                if wanted(st) {
                    idle_since = None;
                } else {
                    let now = now_ms();
                    let since = *idle_since.get_or_insert(now);
                    if now - since > LINGER_MS { break; }
                }
            },
        }
    }
    for (_, r) in pending {
        let _ = r.send(Err("obs_closed".into()));
    }
    let _ = ws.close(None).await;
    st.obs.set_status(off_status());
}

// ---- action handlers (blocking pool) ----

use crate::state::AppState;

fn held(a: &Value) -> bool {
    a.get("_held_ms").and_then(|v| v.as_u64()).unwrap_or(0) >= crate::actions::HOLD_MS
}

/// Going live or ending a stream always needs hold-to-confirm.
pub fn stream_toggle(st: &AppState, a: &Value) -> Result<Value, String> {
    if !held(a) {
        return Err("hold_to_confirm".into());
    }
    st.obs.request("ToggleStream", Value::Null)
}

pub fn record_toggle(st: &AppState, _: &Value) -> Result<Value, String> {
    st.obs.request("ToggleRecord", Value::Null)
}

pub fn record_pause(st: &AppState, _: &Value) -> Result<Value, String> {
    st.obs.request("ToggleRecordPause", Value::Null)
}

pub fn virtualcam_toggle(st: &AppState, _: &Value) -> Result<Value, String> {
    st.obs.request("ToggleVirtualCam", Value::Null)
}

pub fn scene(st: &AppState, a: &Value) -> Result<Value, String> {
    let name = a
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or("name missing")?;
    if name.is_empty() || name.chars().count() > 80 {
        return Err("bad scene name".into());
    }
    st.obs
        .request("SetCurrentProgramScene", json!({ "sceneName": name }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auth_matches_reference() {
        // Computed independently: password "supersecretpassword", salt and
        // challenge from the obs-websocket docs example.
        let a = auth_string(
            "supersecretpassword",
            "lM1GncleQOaCu9lT1yeUZhFYnqhsLLP1G5lAGo3ixaI=",
            "+IxH4CnCiqpX1rM9scsNynZzbOe4KhDeYcTNS3PDaeY=",
        );
        assert_eq!(a, "1Ct943GAT+6YQUUX47Ia/ncufilbe6+oD6lY+5kaCu4=");
    }

    #[test]
    fn scenes_top_down() {
        let v = json!([
            {"sceneIndex": 0, "sceneName": "Bottom"},
            {"sceneIndex": 2, "sceneName": "Top"},
            {"sceneIndex": 1, "sceneName": "Middle"},
            {"sceneIndex": 3}
        ]);
        assert_eq!(scene_names(&v), vec!["Top", "Middle", "Bottom"]);
    }

    #[test]
    fn events_update_state() {
        let mut s = State::default();
        s.apply_event("StreamStateChanged", &json!({"outputActive": true}));
        s.apply_event(
            "RecordStateChanged",
            &json!({"outputActive": true, "outputState": "OBS_WEBSOCKET_OUTPUT_PAUSED"}),
        );
        s.apply_event("CurrentProgramSceneChanged", &json!({"sceneName": "Game"}));
        assert!(s.streaming && s.recording && s.rec_paused);
        assert_eq!(s.scene.as_deref(), Some("Game"));
        assert!(s.apply_event("SceneCreated", &json!({})));
        let j = s.to_json();
        assert_eq!(j["state"], "connected");
    }

    /// A minimal obs-websocket stand-in: hello with auth, then identify.
    async fn mock(password: &'static str) -> u16 {
        use tokio_tungstenite_obs::tungstenite::protocol::{frame::coding::CloseCode, CloseFrame};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            let (tcp, _) = l.accept().await.unwrap();
            let mut ws = tokio_tungstenite_obs::accept_async(tcp).await.unwrap();
            let (salt, ch) = ("c2FsdA==", "Y2hhbGxlbmdl");
            let hello = json!({"op": 0, "d": {"rpcVersion": 1,
                "authentication": {"salt": salt, "challenge": ch}}});
            ws.send(Message::Text(hello.to_string().into()))
                .await
                .unwrap();
            let Some(Ok(Message::Text(t))) = ws.next().await else {
                return;
            };
            let id: Value = serde_json::from_str(t.as_str()).unwrap();
            assert_eq!(id["op"], 1);
            assert_eq!(
                id["d"]["eventSubscriptions"],
                SUB_GENERAL | SUB_SCENES | SUB_OUTPUTS
            );
            if id["d"]["authentication"] == auth_string(password, salt, ch) {
                let ok = json!({"op": 2, "d": {"negotiatedRpcVersion": 1}});
                ws.send(Message::Text(ok.to_string().into())).await.unwrap();
            } else {
                let _ = ws
                    .send(Message::Close(Some(CloseFrame {
                        code: CloseCode::from(4009),
                        reason: "Authentication failed.".into(),
                    })))
                    .await;
            }
            while ws.next().await.is_some() {}
        });
        port
    }

    #[tokio::test]
    async fn connect_and_auth() {
        let port = mock("pw").await;
        assert!(connect(port, "pw").await.is_ok());
        let port = mock("pw").await;
        assert_eq!(connect(port, "wrong").await.err(), Some("bad_password"));
        let port = mock("pw").await;
        assert_eq!(connect(port, "").await.err(), Some("password_needed"));
        // Nothing listening.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let free = l.local_addr().unwrap().port();
        drop(l);
        assert_eq!(connect(free, "").await.err(), Some("not_running"));
    }
}
