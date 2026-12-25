//! End-to-end security tests: a real helper in-process on loopback, a fake
//! phone (HTTPS + WebSocket) and the admin page API.

use dockmo_core::crypto;
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::sync::Arc;
use std::time::Duration;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

struct Env {
    _dir: tempfile::TempDir,
    run: dockmo_server::Running,
    phone: reqwest::Client,
    admin: reqwest::Client,
}

impl Env {
    async fn new() -> Env {
        let dir = tempfile::tempdir().unwrap();
        let run = dockmo_server::start(dockmo_server::Options {
            data_dir: dir.path().to_path_buf(),
            port: Some(0),
            admin_port: Some(0),
            bind: "127.0.0.1".parse().unwrap(),
            pc_name: Some("testpc".into()),
        })
        .await
        .unwrap();
        let phone = reqwest::Client::builder()
            .danger_accept_invalid_certs(true)
            .build()
            .unwrap();
        let admin = reqwest::Client::builder()
            .cookie_store(true)
            .build()
            .unwrap();
        let env = Env {
            _dir: dir,
            run,
            phone,
            admin,
        };
        env.admin_login().await;
        env
    }

    fn lan(&self, path: &str) -> String {
        format!("https://127.0.0.1:{}{path}", self.run.lan_addr.port())
    }
    fn lan_origin(&self) -> String {
        format!("https://127.0.0.1:{}", self.run.lan_addr.port())
    }
    fn adm(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.run.admin_addr.port())
    }
    fn adm_origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.run.admin_addr.port())
    }

    async fn admin_login(&self) {
        let link = self.run.state.admin_link();
        let token = link.split("#t=").nth(1).unwrap().to_string();
        let r = self
            .admin
            .post(self.adm("/api/login"))
            .header("Origin", self.adm_origin())
            .json(&json!({ "token": token }))
            .send()
            .await
            .unwrap();
        assert_eq!(r.status(), 200);
    }

    async fn admin_post(&self, path: &str, body: Value) -> reqwest::Response {
        self.admin
            .post(self.adm(path))
            .header("Origin", self.adm_origin())
            .json(&body)
            .send()
            .await
            .unwrap()
    }

    async fn status(&self) -> Value {
        self.admin
            .get(self.adm("/api/status"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }

    async fn phone_post(&self, path: &str, body: Value, cookie: Option<&str>) -> reqwest::Response {
        let mut rb = self
            .phone
            .post(self.lan(path))
            .header("Origin", self.lan_origin())
            .json(&body);
        if let Some(c) = cookie {
            rb = rb.header("Cookie", c);
        }
        rb.send().await.unwrap()
    }

    /// Starts an offer and returns (code, fingerprint) from the pairing link.
    async fn offer(&self) -> (String, String) {
        let s: Value = self
            .admin_post("/api/pair/start", json!({}))
            .await
            .json()
            .await
            .unwrap();
        let url = s["offer"]["links"][0]["url"].as_str().unwrap().to_string();
        assert!(s["offer"]["links"][0]["svg"]
            .as_str()
            .unwrap()
            .starts_with("<?xml"));
        let frag = url.split('#').nth(1).unwrap();
        let mut code = String::new();
        let mut fp = String::new();
        for kv in frag.split('&') {
            let (k, v) = kv.split_once('=').unwrap();
            match k {
                "c" => code = v.into(),
                "f" => fp = v.into(),
                _ => {}
            }
        }
        (code, fp)
    }

    /// Full pairing; returns the Cookie header value for the device key.
    async fn pair(&self, name: &str) -> String {
        let (code, fp) = self.offer().await;
        let nonce = crypto::random_token(16);
        let r = self
            .phone_post(
                "/api/pair/begin",
                json!({ "code": code, "nonce": nonce, "name": name }),
                None,
            )
            .await;
        assert_eq!(r.status(), 200);
        let b: Value = r.json().await.unwrap();
        assert_eq!(
            b["fingerprint"].as_str().unwrap(),
            fp,
            "fingerprint matches the QR"
        );
        // The phone computes the check code itself.
        let mine = crypto::check_code(
            &crypto::b64_decode(&code).unwrap(),
            &crypto::b64_decode(&fp).unwrap(),
            &crypto::b64_decode(&nonce).unwrap(),
            &crypto::b64_decode(b["pc_nonce"].as_str().unwrap()).unwrap(),
        );
        let s = self.status().await;
        let pending = &s["pending"][0];
        assert_eq!(
            pending["check_code"].as_str().unwrap(),
            mine,
            "both screens show the same code"
        );
        let id = pending["id"].as_str().unwrap().to_string();
        let token = b["pending_token"].as_str().unwrap().to_string();
        // Poll in the background while the PC confirms.
        let phone = self.phone.clone();
        let url = self.lan("/api/pair/poll");
        let origin = self.lan_origin();
        let poll = tokio::spawn(async move {
            phone
                .post(url)
                .header("Origin", origin)
                .json(&json!({ "pending_token": token }))
                .send()
                .await
                .unwrap()
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(
            self.admin_post("/api/pair/decide", json!({ "id": id, "confirm": true }))
                .await
                .status(),
            200
        );
        let r = poll.await.unwrap();
        assert_eq!(r.status(), 200);
        let set_cookie = r.headers()["set-cookie"].to_str().unwrap().to_string();
        assert!(set_cookie.contains("HttpOnly"));
        assert!(set_cookie.contains("Secure"));
        assert!(set_cookie.contains("SameSite=Strict"));
        let b: Value = r.json().await.unwrap();
        assert_eq!(b["state"], "paired");
        set_cookie.split(';').next().unwrap().to_string()
    }

    async fn ws(&self, cookie: Option<&str>) -> Result<Ws, u16> {
        let mut req = format!("wss://127.0.0.1:{}/ws", self.run.lan_addr.port())
            .into_client_request()
            .unwrap();
        req.headers_mut()
            .insert("Origin", self.lan_origin().parse().unwrap());
        if let Some(c) = cookie {
            req.headers_mut().insert("Cookie", c.parse().unwrap());
        }
        let connector = tokio_tungstenite::Connector::Rustls(Arc::new(insecure_tls()));
        match tokio_tungstenite::connect_async_tls_with_config(req, None, false, Some(connector))
            .await
        {
            Ok((s, _)) => Ok(Ws(s)),
            Err(tokio_tungstenite::tungstenite::Error::Http(resp)) => Err(resp.status().as_u16()),
            Err(e) => panic!("ws error {e}"),
        }
    }
}

struct Ws(
    tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>,
);

impl Ws {
    /// Next data push for a topic (skips everything else).
    async fn data(&mut self, topic: &str) -> Option<Value> {
        loop {
            match tokio::time::timeout(Duration::from_secs(5), self.0.next())
                .await
                .ok()??
            {
                Ok(Message::Text(t)) => {
                    let v: Value = serde_json::from_str(t.as_str()).unwrap();
                    if v["t"] == "data" && v["topic"] == topic {
                        return Some(v["value"].clone());
                    }
                }
                Ok(Message::Close(_)) | Err(_) => return None,
                _ => {}
            }
        }
    }
    async fn send(&mut self, v: Value) {
        self.0
            .send(Message::Text(v.to_string().into()))
            .await
            .unwrap();
    }
    async fn recv(&mut self) -> Option<Value> {
        loop {
            match tokio::time::timeout(Duration::from_secs(5), self.0.next())
                .await
                .ok()??
            {
                Ok(Message::Text(t)) => {
                    let v: Value = serde_json::from_str(t.as_str()).unwrap();
                    // Layout and data pushes are tested separately.
                    if v["t"] == "layout" || v["t"] == "data" {
                        continue;
                    }
                    return Some(v);
                }
                Ok(Message::Close(_)) | Err(_) => return None,
                _ => {}
            }
        }
    }
}

#[derive(Debug)]
struct NoVerify;
impl rustls::client::danger::ServerCertVerifier for NoVerify {
    fn verify_server_cert(
        &self,
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &[rustls::pki_types::CertificateDer<'_>],
        _: &rustls::pki_types::ServerName<'_>,
        _: &[u8],
        _: rustls::pki_types::UnixTime,
    ) -> Result<rustls::client::danger::ServerCertVerified, rustls::Error> {
        Ok(rustls::client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }
    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &rustls::pki_types::CertificateDer<'_>,
        _: &rustls::DigitallySignedStruct,
    ) -> Result<rustls::client::danger::HandshakeSignatureValid, rustls::Error> {
        Ok(rustls::client::danger::HandshakeSignatureValid::assertion())
    }
    fn supported_verify_schemes(&self) -> Vec<rustls::SignatureScheme> {
        vec![
            rustls::SignatureScheme::ECDSA_NISTP256_SHA256,
            rustls::SignatureScheme::ECDSA_NISTP384_SHA384,
            rustls::SignatureScheme::ED25519,
        ]
    }
}

#[allow(deprecated)]
fn insecure_tls() -> rustls::ClientConfig {
    rustls::ClientConfig::builder_with_provider(Arc::new(rustls::crypto::ring::default_provider()))
        .with_safe_default_protocol_versions()
        .unwrap()
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(NoVerify))
        .with_no_client_auth()
}

#[tokio::test]
async fn host_and_origin_checks() {
    let e = Env::new().await;
    // DNS rebinding: unknown Host refused on both listeners.
    let r = e
        .phone
        .get(e.lan("/api/info"))
        .header("Host", "evil.example:8765")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 421);
    let r = e
        .admin
        .get(e.adm("/api/status"))
        .header("Host", "evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 421);
    // CSRF: POST without or with a foreign Origin refused.
    let r = e
        .phone
        .post(e.lan("/api/pair/begin"))
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    let r = e
        .phone
        .post(e.lan("/api/pair/begin"))
        .header("Origin", "https://evil.example")
        .json(&json!({}))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    let r = e
        .admin
        .post(e.adm("/api/pair/start"))
        .header("Origin", "http://evil.example")
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    // Security headers.
    let r = e.phone.get(e.lan("/")).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let csp = r.headers()["content-security-policy"].to_str().unwrap();
    assert!(csp.contains("default-src 'self'") && csp.contains("frame-ancestors 'none'"));
    assert!(!csp.contains("unsafe-inline") && !csp.contains("unsafe-eval"));
    assert_eq!(r.headers()["x-frame-options"], "DENY");
}

#[tokio::test]
async fn admin_needs_login() {
    let e = Env::new().await;
    let fresh = reqwest::Client::builder()
        .cookie_store(true)
        .build()
        .unwrap();
    let r = fresh.get(e.adm("/api/status")).send().await.unwrap();
    assert_eq!(r.status(), 401);
    let r = fresh
        .post(e.adm("/api/login"))
        .header("Origin", e.adm_origin())
        .json(&json!({ "token": "made-up" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    // A link works once.
    let link = e.run.state.admin_link();
    let token = link.split("#t=").nth(1).unwrap();
    let login = |c: &reqwest::Client| {
        c.post(e.adm("/api/login"))
            .header("Origin", e.adm_origin())
            .json(&json!({ "token": token }))
            .send()
    };
    assert_eq!(login(&fresh).await.unwrap().status(), 200);
    assert_eq!(
        fresh
            .get(e.adm("/api/status"))
            .send()
            .await
            .unwrap()
            .status(),
        200
    );
    let other = reqwest::Client::builder()
        .cookie_store(true)
        .build()
        .unwrap();
    assert_eq!(login(&other).await.unwrap().status(), 401);
}

/// True if Dockmo was asked to open the settings page since the last look.
async fn open_asked(e: &Env) -> bool {
    let wait = std::time::Duration::from_millis(100);
    tokio::time::timeout(wait, e.run.state.open_settings.notified())
        .await
        .is_ok()
}

#[tokio::test]
async fn settings_open_without_the_tray() {
    let e = Env::new().await;
    let http = reqwest::Client::new();
    // The signed-out page's button: no login needed, own origin only.
    let press = |origin: Option<String>| {
        let mut r = http.post(e.adm("/api/open"));
        if let Some(o) = origin {
            r = r.header("Origin", o);
        }
        r.send()
    };
    assert_eq!(press(None).await.unwrap().status(), 403);
    let evil = Some("https://evil.example".to_string());
    assert_eq!(press(evil).await.unwrap().status(), 403);
    assert!(!open_asked(&e).await);
    let r = press(Some(e.adm_origin())).await.unwrap();
    assert_eq!(r.status(), 200);
    assert!(!r.headers().contains_key("set-cookie"));
    assert_eq!(r.text().await.unwrap(), r#"{"ok":true}"#);
    assert!(open_asked(&e).await);
    // Pressing again right away doesn't pile up tabs.
    press(Some(e.adm_origin())).await.unwrap();
    assert!(!open_asked(&e).await);

    // A second `dockmo` start: needs the private file's secret, no browsers.
    let info: Value = serde_json::from_str(
        &std::fs::read_to_string(e._dir.path().join(dockmo_server::HOOK_INFO_FILE)).unwrap(),
    )
    .unwrap();
    let token = info["token"].as_str().unwrap();
    let start = |tok: &str, origin: bool| {
        let mut r = http
            .post(e.adm("/hook/v1/open"))
            .header("x-dockmo-hook", tok);
        if origin {
            r = r.header("Origin", e.adm_origin());
        }
        r.send()
    };
    assert_eq!(start("nope", false).await.unwrap().status(), 403);
    assert_eq!(start(token, true).await.unwrap().status(), 403);
    assert!(!open_asked(&e).await);
    let r = start(token, false).await.unwrap();
    assert_eq!(r.text().await.unwrap(), r#"{"out":"ok"}"#);
    assert!(open_asked(&e).await);
}

#[tokio::test]
async fn pairing_and_session() {
    let e = Env::new().await;
    // Not paired: info says so, WebSocket refused.
    let info: Value = e
        .phone
        .get(e.lan("/api/info"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info["paired"], false);
    assert_eq!(e.ws(None).await.err(), Some(401));

    let cookie = e.pair("Test phone").await;
    let info: Value = e
        .phone
        .get(e.lan("/api/info"))
        .header("Cookie", &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info["paired"], true);
    assert_eq!(info["device_name"], "Test phone");

    // Device key is not stored in plain text on the PC.
    let key = cookie.split_once('=').unwrap().1;
    let stored = std::fs::read_to_string(e._dir.path().join("devices.json")).unwrap();
    assert!(!stored.contains(key));

    let mut ws = e.ws(Some(&cookie)).await.unwrap();
    let hello = ws.recv().await.unwrap();
    assert_eq!(hello["t"], "hello");
    assert_eq!(hello["pc_name"], "testpc");
    ws.send(json!({"t":"ping","n":7})).await;
    let pong = ws.recv().await.unwrap();
    assert_eq!(
        (pong["t"].as_str(), pong["n"].as_u64()),
        (Some("pong"), Some(7))
    );

    // Safe action runs; unknown action and junk refused.
    ws.send(json!({"t":"action","req":1,"action":"test.safe"}))
        .await;
    let r = ws.recv().await.unwrap();
    assert_eq!(
        (r["req"].as_u64(), r["ok"].as_bool()),
        (Some(1), Some(true))
    );
    ws.send(json!({"t":"action","req":2,"action":"shell.exec","args":{"cmd":"rm -rf /"}}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["error"], "unknown_action");
    ws.send(json!({"t":"exec"})).await;
    assert_eq!(ws.recv().await.unwrap()["error"], "bad_message");

    let s = e.status().await;
    assert_eq!(s["devices"][0]["online"], true);
}

#[tokio::test]
async fn permissions_and_approvals() {
    let e = Env::new().await;
    let cookie = e.pair("Phone").await;
    let mut ws = e.ws(Some(&cookie)).await.unwrap();
    ws.recv().await.unwrap();

    // Power needs hold-to-confirm, checked before anything else.
    ws.send(json!({"t":"action","req":1,"action":"test.power","held_ms":200}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["error"], "hold_to_confirm");

    // Risky action: waits for the PC.
    ws.send(json!({"t":"action","req":2,"action":"test.risky"}))
        .await;
    let r = ws.recv().await.unwrap();
    assert_eq!(
        (r["t"].as_str(), r["state"].as_str()),
        (Some("approval"), Some("waiting"))
    );
    let s = e.status().await;
    let ap = s["approvals"][0]["id"].as_str().unwrap().to_string();
    assert_eq!(s["approvals"][0]["ability"], "run_commands");
    e.admin_post(
        "/api/approvals/answer",
        json!({"id": ap, "answer": "allow_once"}),
    )
    .await;
    let r = ws.recv().await.unwrap();
    assert_eq!(
        (r["req"].as_u64(), r["ok"].as_bool()),
        (Some(2), Some(true))
    );

    // Allow once does not stick; deny refuses.
    ws.send(json!({"t":"action","req":3,"action":"test.risky"}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["t"], "approval");
    let ap = e.status().await["approvals"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    e.admin_post("/api/approvals/answer", json!({"id": ap, "answer": "deny"}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["error"], "denied");

    // Always allow sticks.
    ws.send(json!({"t":"action","req":4,"action":"test.risky"}))
        .await;
    ws.recv().await.unwrap();
    let ap = e.status().await["approvals"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    e.admin_post(
        "/api/approvals/answer",
        json!({"id": ap, "answer": "always_allow"}),
    )
    .await;
    assert_eq!(ws.recv().await.unwrap()["ok"], true);
    ws.send(json!({"t":"action","req":5,"action":"test.risky"}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["ok"], true);

    // PC sets a hard deny.
    let id = e.status().await["devices"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    e.admin_post(
        "/api/devices/grant",
        json!({"id": id, "ability": "run_commands", "grant": "deny"}),
    )
    .await;
    ws.send(json!({"t":"action","req":6,"action":"test.risky"}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["error"], "not_allowed");

    // Power with a long enough hold goes to approval.
    ws.send(json!({"t":"action","req":7,"action":"test.power","held_ms":1600}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["t"], "approval");
}

#[tokio::test]
async fn revoke_is_instant() {
    let e = Env::new().await;
    let cookie = e.pair("Phone").await;
    let mut ws = e.ws(Some(&cookie)).await.unwrap();
    ws.recv().await.unwrap();
    let id = e.status().await["devices"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        e.admin_post("/api/devices/revoke", json!({"id": id}))
            .await
            .status(),
        200
    );
    assert_eq!(ws.recv().await.unwrap()["t"], "revoked");
    assert!(ws.recv().await.is_none(), "socket closed");
    assert_eq!(e.ws(Some(&cookie)).await.err(), Some(401));
    let info: Value = e
        .phone
        .get(e.lan("/api/info"))
        .header("Cookie", &cookie)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(info["paired"], false);
}

#[tokio::test]
async fn lock_all_phones() {
    let e = Env::new().await;
    let cookie = e.pair("Phone").await;
    let mut ws = e.ws(Some(&cookie)).await.unwrap();
    ws.recv().await.unwrap();
    e.admin_post("/api/lock_all", json!({})).await;
    assert_eq!(ws.recv().await.unwrap()["t"], "paused");
    assert_eq!(e.ws(Some(&cookie)).await.err(), Some(503));
    e.admin_post("/api/settings", json!({"paused": false}))
        .await;
    assert!(e.ws(Some(&cookie)).await.is_ok());
}

#[tokio::test]
async fn permissions_need_login_and_remember_the_first_run() {
    let e = Env::new().await;
    let anyone = reqwest::Client::new();
    let r = anyone.get(e.adm("/api/permissions")).send().await.unwrap();
    assert_eq!(r.status(), 401);
    // Unknown ids and actions do nothing.
    let r = e
        .admin_post(
            "/api/permissions",
            json!({"action": "request", "ids": ["x"]}),
        )
        .await;
    assert_eq!(r.status(), 200);
    let r = e
        .admin_post("/api/permissions", json!({"action": "run"}))
        .await;
    assert_eq!(r.status(), 422);
    let v: Value = e
        .admin_post("/api/permissions", json!({"action": "seen"}))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(v["seen"], true);
    assert_eq!(v["lost"], json!([]));
    assert!(v["items"].as_array().unwrap().len() >= 2, "{v}");
}

#[tokio::test]
async fn pairing_brute_force_and_single_use() {
    let e = Env::new().await;
    let (code, _) = e.offer().await;
    let n = || crypto::random_token(16);
    for _ in 0..5 {
        let r = e
            .phone_post(
                "/api/pair/begin",
                json!({"code":"AAAAAAAAAAAAAAAAAAAAAA","nonce":n()}),
                None,
            )
            .await;
        assert_eq!(r.status(), 403);
    }
    let r = e
        .phone_post("/api/pair/begin", json!({"code": code, "nonce": n()}), None)
        .await;
    assert_eq!(r.status(), 429, "rate limited even with the right code");

    // Fresh helper: code works once only.
    let e = Env::new().await;
    let (code, _) = e.offer().await;
    let r = e
        .phone_post("/api/pair/begin", json!({"code": code, "nonce": n()}), None)
        .await;
    assert_eq!(r.status(), 200);
    let r = e
        .phone_post("/api/pair/begin", json!({"code": code, "nonce": n()}), None)
        .await;
    assert_eq!(r.status(), 410);
    // Denied pairing gives no key.
    let s = e.status().await;
    let id = s["pending"][0]["id"].as_str().unwrap().to_string();
    e.admin_post("/api/pair/decide", json!({"id": id, "confirm": false}))
        .await;
    assert!(e.status().await["devices"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn trust_network_toggle_validates() {
    let e = Env::new().await;
    let r = e
        .admin_post(
            "/api/settings",
            json!({"trust": {"subnet": "192.168.0.0/16", "trusted": true}}),
        )
        .await;
    assert_eq!(r.status(), 400, "private ranges are already allowed");
    let r = e
        .admin_post(
            "/api/settings",
            json!({"trust": {"subnet": "0.0.0.0/0", "trusted": true}}),
        )
        .await;
    assert_eq!(r.status(), 400);
    let r = e
        .admin_post(
            "/api/settings",
            json!({"trust": {"subnet": "100.64.0.0/10", "trusted": true}}),
        )
        .await;
    assert_eq!(r.status(), 400, "VPN has its own toggle");
    let s: Value = e
        .admin_post(
            "/api/settings",
            json!({"trust": {"subnet": "11.22.0.0/16", "trusted": true}, "allow_vpn": true}),
        )
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(s["trusted_subnets"][0], "11.22.0.0/16");
    assert_eq!(s["allow_vpn"], true);
    let cfg = std::fs::read_to_string(e._dir.path().join("config.toml")).unwrap();
    assert!(cfg.contains("11.22.0.0"));
}

#[tokio::test]
async fn layout_is_public_and_shortcuts_resolve_on_pc() {
    let e = Env::new().await;
    let cookie = e.pair("Phone").await;
    let mut req = format!("wss://127.0.0.1:{}/ws", e.run.lan_addr.port())
        .into_client_request()
        .unwrap();
    req.headers_mut()
        .insert("Origin", e.lan_origin().parse().unwrap());
    req.headers_mut().insert("Cookie", cookie.parse().unwrap());
    let connector = tokio_tungstenite::Connector::Rustls(Arc::new(insecure_tls()));
    let (mut raw, _) =
        tokio_tungstenite::connect_async_tls_with_config(req, None, false, Some(connector))
            .await
            .unwrap();
    let mut got_layout = None;
    for _ in 0..3 {
        if let Some(Ok(Message::Text(t))) = raw.next().await {
            let v: Value = serde_json::from_str(t.as_str()).unwrap();
            if v["t"] == "layout" {
                got_layout = Some(v);
                break;
            }
        }
    }
    let l = got_layout.expect("layout sent after hello");
    let s = l.to_string();
    assert!(s.contains("\"shortcut\""), "has shortcut widgets");
    assert!(
        !s.contains("\"action\""),
        "shortcut actions never reach the phone"
    );
    // Pressing a non-shortcut widget or unknown widget is refused by the PC.
    let mut ws = Ws(raw);
    ws.send(
        json!({"t":"action","req":1,"action":"deck.press","args":{"page":"home","widget":"clock"}}),
    )
    .await;
    let r = ws.recv().await.unwrap();
    assert_eq!(r["ok"], false);
    ws.send(
        json!({"t":"action","req":2,"action":"deck.press","args":{"page":"home","widget":"nope"}}),
    )
    .await;
    assert_eq!(ws.recv().await.unwrap()["ok"], false);
    // A phone can't fake the hold time through args.
    ws.send(json!({"t":"action","req":3,"action":"test.power","args":{"_held_ms":5000}}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["error"], "hold_to_confirm");
    // Topics: unknown ones ignored, known ones accepted (no error reply).
    ws.send(json!({"t":"sub","topics":["cpu","evil"]})).await;
    ws.send(json!({"t":"ping","n":1})).await;
    assert_eq!(ws.recv().await.unwrap()["t"], "pong");
}

#[tokio::test]
async fn input_allow_once_lasts_for_the_connection() {
    let e = Env::new().await;
    let cookie = e.pair("Phone").await;
    let mut ws = e.ws(Some(&cookie)).await.unwrap();
    ws.recv().await.unwrap();

    // Streamed events before approval are dropped silently.
    ws.send(json!({"t":"action","req":0,"action":"input.move","args":{"dx":5,"dy":5}}))
        .await;
    ws.send(json!({"t":"action","req":1,"action":"input.check"}))
        .await;
    let r = ws.recv().await.unwrap();
    assert_eq!(
        (r["t"].as_str(), r["req"].as_u64()),
        (Some("approval"), Some(1))
    );
    let s = e.status().await;
    assert_eq!(s["approvals"].as_array().unwrap().len(), 1);
    assert_eq!(s["approvals"][0]["ability"], "input");
    let ap = s["approvals"][0]["id"].as_str().unwrap().to_string();
    e.admin_post(
        "/api/approvals/answer",
        json!({"id": ap, "answer": "allow_once"}),
    )
    .await;
    assert_eq!(ws.recv().await.unwrap()["ok"], true);

    // Same connection: no new prompt. Bad keys are refused on the PC.
    ws.send(json!({"t":"action","req":2,"action":"input.check"}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["ok"], true);
    ws.send(json!({"t":"action","req":3,"action":"input.key","args":{"combo":"ctrl+banana"}}))
        .await;
    let r = ws.recv().await.unwrap();
    assert_eq!(
        (r["req"].as_u64(), r["ok"].as_bool()),
        (Some(3), Some(false))
    );

    // Dictation is a separate ability with its own prompt.
    ws.send(json!({"t":"action","req":4,"action":"dictation.check"}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["t"], "approval");

    // A change on the PC ends the one-time grant.
    let id = e.status().await["devices"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    e.admin_post(
        "/api/devices/grant",
        json!({"id": id, "ability": "input", "grant": null}),
    )
    .await;
    ws.send(json!({"t":"action","req":5,"action":"input.check"}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["t"], "approval");

    // A new connection asks again.
    drop(ws);
    let mut ws2 = e.ws(Some(&cookie)).await.unwrap();
    ws2.recv().await.unwrap();
    ws2.send(json!({"t":"action","req":6,"action":"input.check"}))
        .await;
    assert_eq!(ws2.recv().await.unwrap()["t"], "approval");

    // OBS is safe by default but off until set up on the PC.
    ws2.send(json!({"t":"action","req":7,"action":"obs.record_toggle"}))
        .await;
    let r = ws2.recv().await.unwrap();
    assert_eq!(r["data"]["detail"], "obs_disabled");
    ws2.send(json!({"t":"action","req":8,"action":"obs.stream_toggle","held_ms":100}))
        .await;
    assert_eq!(ws2.recv().await.unwrap()["error"], "hold_to_confirm");
}

#[tokio::test]
async fn ai_hook_prompt_answered_from_phone() {
    let e = Env::new().await;
    let info: Value = serde_json::from_str(
        &std::fs::read_to_string(e._dir.path().join(dockmo_server::HOOK_INFO_FILE)).unwrap(),
    )
    .unwrap();
    assert_eq!(info["port"], e.run.admin_addr.port());
    let token = info["token"].as_str().unwrap().to_string();
    let hook = |body: Value, tok: &str, origin: bool| {
        let mut r = reqwest::Client::new()
            .post(e.adm("/hook/v1"))
            .header("x-dockmo-hook", tok)
            .json(&body);
        if origin {
            r = r.header("Origin", e.adm_origin());
        }
        r.send()
    };
    let perm = json!({"tool":"claude","payload":{"hook_event_name":"PermissionRequest",
        "session_id":"s1","cwd":"/p/Dockmo","tool_name":"Bash","tool_input":{"command":"cargo test"}}});

    // Wrong secret, or a browser (Origin header): refused.
    assert_eq!(
        hook(perm.clone(), "nope", false).await.unwrap().status(),
        403
    );
    assert_eq!(
        hook(perm.clone(), &token, true).await.unwrap().status(),
        403
    );

    // No phone listening: answers at once with nothing (normal PC prompt).
    let r: Value = hook(perm.clone(), &token, false)
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(r["out"].is_null());

    // A phone showing AI prompts.
    let cookie = e.pair("Phone").await;
    let mut ws = e.ws(Some(&cookie)).await.unwrap();
    ws.recv().await.unwrap();
    ws.send(json!({"t":"sub","topics":["ai_prompts"]})).await;
    assert_eq!(ws.data("ai_prompts").await.unwrap()["prompts"], json!([]));

    let waiting = tokio::spawn(hook(perm.clone(), &token, false));
    let v = ws.data("ai_prompts").await.unwrap();
    let p = &v["prompts"][0];
    assert_eq!(p["title"], "Bash");
    assert_eq!(p["detail"], "cargo test");
    assert_eq!(p["project"], "Dockmo");
    let id = p["id"].as_str().unwrap().to_string();

    // Answering is risky: the first time the PC approves it.
    ws.send(json!({"t":"action","req":1,"action":"ai.answer","args":{"id":id,"reply":{"type":"allow"}}}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["t"], "approval");
    let ap = e.status().await["approvals"][0]["id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(e.status().await["approvals"][0]["ability"], "ai_answer");
    e.admin_post(
        "/api/approvals/answer",
        json!({"id": ap, "answer": "always_allow"}),
    )
    .await;
    assert_eq!(ws.recv().await.unwrap()["ok"], true);
    let r: Value = waiting.await.unwrap().unwrap().json().await.unwrap();
    let out: Value = serde_json::from_str(r["out"].as_str().unwrap()).unwrap();
    assert_eq!(out["hookSpecificOutput"]["decision"]["behavior"], "allow");

    // A stale id is refused.
    ws.send(json!({"t":"action","req":2,"action":"ai.answer","args":{"id":id,"reply":{"type":"allow"}}}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["ok"], false);

    // Deny goes straight through now; Cursor gets its own format.
    let cur = json!({"tool":"cursor","payload":{"hook_event_name":"beforeShellExecution",
        "conversation_id":"c1","command":"rm -rf dist","workspace_roots":["/w/site"]}});
    let waiting = tokio::spawn(hook(cur, &token, false));
    let id = loop {
        let v = ws.data("ai_prompts").await.unwrap();
        if let Some(id) = v["prompts"][0]["id"].as_str() {
            break id.to_string();
        }
    };
    ws.send(
        json!({"t":"action","req":3,"action":"ai.answer","args":{"id":id,"reply":{"type":"deny"}}}),
    )
    .await;
    assert_eq!(ws.recv().await.unwrap()["ok"], true);
    let r: Value = waiting.await.unwrap().unwrap().json().await.unwrap();
    let out: Value = serde_json::from_str(r["out"].as_str().unwrap()).unwrap();
    assert_eq!(out["permission"], "deny");

    // The admin AI page lists the tools and settings.
    let a: Value = e
        .admin
        .get(e.adm("/api/ai"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(a["settings"]["hook_wait_s"], 90);
    assert_eq!(a["tools"].as_array().unwrap().len(), 5);
}

#[tokio::test]
async fn open_on_phone_needs_login_and_only_takes_own_addresses() {
    let e = Env::new().await;
    let anon = reqwest::Client::new();
    let r = anon.get(e.adm("/api/phone/links")).send().await.unwrap();
    assert_eq!(r.status(), 401);
    let r = anon
        .post(e.adm("/api/phone/open"))
        .header("Origin", e.adm_origin())
        .json(&json!({ "url": "https://testpc.local/" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 401);
    let r = e.admin.get(e.adm("/api/phone/links")).send().await.unwrap();
    let links: Value = r.json().await.unwrap();
    let links = links["links"].as_array().unwrap();
    assert!(!links.is_empty());
    // No pairing code or other secret in the QR code.
    assert!(links
        .iter()
        .all(|l| !l["url"].as_str().unwrap().contains('#')));
    let r = e
        .admin_post("/api/phone/open", json!({ "url": "https://example.com/" }))
        .await;
    assert_eq!(r.status(), 400);
}

#[tokio::test]
async fn desk_view_needs_settings_login_and_acts_as_a_device() {
    let e = Env::new().await;
    // Panel files are public; the API and socket need the settings login.
    let anon = reqwest::Client::new();
    assert_eq!(
        anon.get(e.adm("/desk/")).send().await.unwrap().status(),
        200
    );
    assert_eq!(
        anon.get(e.adm("/desk/api/info"))
            .send()
            .await
            .unwrap()
            .status(),
        401
    );
    let info: Value = e
        .admin
        .get(e.adm("/desk/api/info"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        (info["paired"].as_bool(), info["desk"].as_bool()),
        (Some(true), Some(true))
    );

    let session = {
        let mut a = e.run.state.admin.lock().unwrap();
        let t = a.mint_link_token(dockmo_core::now_ms());
        a.redeem(&t, dockmo_core::now_ms()).unwrap()
    };
    let port = e.run.admin_addr.port();
    let connect = |origin: Option<String>, cookie: Option<String>| async move {
        let mut req = format!("ws://127.0.0.1:{port}/desk/ws")
            .into_client_request()
            .unwrap();
        if let Some(o) = origin {
            req.headers_mut().insert("Origin", o.parse().unwrap());
        }
        if let Some(c) = cookie {
            req.headers_mut().insert("Cookie", c.parse().unwrap());
        }
        match tokio_tungstenite::connect_async(req).await {
            Ok((s, _)) => Ok(Ws(s)),
            Err(tokio_tungstenite::tungstenite::Error::Http(r)) => Err(r.status().as_u16()),
            Err(err) => panic!("ws error {err}"),
        }
    };
    let cookie = format!("dockmo_admin={session}");
    // No login, or another site's page on this computer: refused.
    assert_eq!(connect(Some(e.adm_origin()), None).await.err(), Some(401));
    assert_eq!(
        connect(Some("http://127.0.0.1:1".into()), Some(cookie.clone()))
            .await
            .err(),
        Some(403)
    );
    assert_eq!(connect(None, Some(cookie.clone())).await.err(), Some(403));

    let mut ws = connect(Some(e.adm_origin()), Some(cookie.clone()))
        .await
        .unwrap();
    assert_eq!(ws.recv().await.unwrap()["t"], "hello");
    let s = e.status().await;
    let dev = s["devices"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["name"] == "This PC (Desk View)")
        .unwrap()
        .clone();
    // Risky actions still ask on the PC.
    ws.send(json!({"t":"action","req":1,"action":"test.risky"}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["t"], "approval");

    // Revoking it closes the window like a phone; a new open makes it again.
    e.admin_post("/api/devices/revoke", json!({"id": dev["id"]}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["t"], "revoked");
    let mut ws2 = connect(Some(e.adm_origin()), Some(cookie)).await.unwrap();
    assert_eq!(ws2.recv().await.unwrap()["t"], "hello");
}

// ---------------- v0.5: push API, rules, add-ons ----------------

impl Env {
    async fn ext(
        &self,
        method: reqwest::Method,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> reqwest::Response {
        let mut rb = reqwest::Client::new().request(method, self.adm(path));
        if let Some(t) = token {
            rb = rb.header("Authorization", format!("Bearer {t}"));
        }
        if let Some(b) = body {
            rb = rb.json(&b);
        }
        rb.send().await.unwrap()
    }

    async fn new_token(&self, scopes: &[&str]) -> (String, String) {
        let r: Value = self
            .admin_post(
                "/api/automation/tokens",
                json!({"name": "Test", "scopes": scopes}),
            )
            .await
            .json()
            .await
            .unwrap();
        (
            r["token"].as_str().unwrap().to_string(),
            r["ns"].as_str().unwrap().to_string(),
        )
    }
}

#[tokio::test]
async fn push_api_needs_token_scope_and_no_browser() {
    use reqwest::Method;
    let e = Env::new().await;
    let (all, ns) = e.new_token(&["values", "notify", "page", "webhook"]).await;
    let (only_values, _) = e.new_token(&["values"]).await;
    // Settings API still needs the login cookie.
    let r = reqwest::get(e.adm("/api/automation")).await.unwrap();
    assert_eq!(r.status(), 401);
    // Add-on event scope can't be given to a free-standing token.
    let r = e
        .admin_post(
            "/api/automation/tokens",
            json!({"name": "x", "scopes": ["events"]}),
        )
        .await;
    assert_eq!(r.status(), 400);

    let v = json!({"values": {"temp": 21}});
    let r = e
        .ext(Method::POST, "/ext/v1/values", None, Some(v.clone()))
        .await;
    assert_eq!(r.status(), 401);
    let r = e
        .ext(
            Method::POST,
            "/ext/v1/values",
            Some("dkm_nope"),
            Some(v.clone()),
        )
        .await;
    assert_eq!(r.status(), 401);
    // A web page (any Origin) is refused even with a valid token.
    let r = reqwest::Client::new()
        .post(e.adm("/ext/v1/values"))
        .header("Authorization", format!("Bearer {all}"))
        .header("Origin", e.adm_origin())
        .json(&v)
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 403);
    let r = e
        .ext(
            Method::POST,
            "/ext/v1/notify",
            Some(&only_values),
            Some(json!({"title": "x"})),
        )
        .await;
    assert_eq!(r.status(), 403, "missing scope");
    let r = e
        .ext(
            Method::POST,
            "/ext/v1/values",
            Some(&all),
            Some(json!({"values": {"Bad Key": 1}})),
        )
        .await;
    assert_eq!(r.status(), 400);

    // Values reach a subscribed phone.
    let cookie = e.pair("Phone").await;
    let mut ws = e.ws(Some(&cookie)).await.unwrap();
    ws.recv().await.unwrap();
    let topic = format!("ext.{ns}");
    ws.send(json!({"t": "sub", "topics": [topic]})).await;
    tokio::time::sleep(Duration::from_millis(100)).await;
    let r = e
        .ext(Method::POST, "/ext/v1/values", Some(&all), Some(v))
        .await;
    assert_eq!(r.status(), 200);
    assert_eq!(ws.data(&topic).await.unwrap(), json!({"temp": 21}));
    let r: Value = e
        .ext(Method::GET, "/ext/v1/values", Some(&all), None)
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(r["values"]["temp"], 21);

    // Notification and page switch.
    let r = e
        .ext(
            Method::POST,
            "/ext/v1/notify",
            Some(&all),
            Some(json!({"title": "Hi", "body": "<b>text</b>", "level": "warning"})),
        )
        .await;
    assert_eq!(r.status(), 200);
    let m = ws.recv().await.unwrap();
    assert_eq!(
        (m["t"].as_str(), m["body"].as_str()),
        (Some("notify"), Some("<b>text</b>"))
    );
    let r = e
        .ext(
            Method::POST,
            "/ext/v1/page",
            Some(&all),
            Some(json!({"page": "nope"})),
        )
        .await;
    assert_eq!(r.status(), 404);
    let r = e
        .ext(
            Method::POST,
            "/ext/v1/page",
            Some(&all),
            Some(json!({"page": "home", "countdown_s": 5})),
        )
        .await;
    assert_eq!(r.status(), 200);
    let m = ws.recv().await.unwrap();
    assert_eq!(
        (
            m["t"].as_str(),
            m["page"].as_str(),
            m["countdown_s"].as_u64()
        ),
        (Some("goto"), Some("home"), Some(5))
    );

    // Webhook rule.
    let r = e
        .admin_post(
            "/api/automation/rules",
            json!({"rules": [{"id": "b", "name": "Build", "when": {"type": "webhook", "name": "build"},
                "then": [{"type": "notify", "title": "Build", "body": "{text}"}]}]}),
        )
        .await;
    assert_eq!(r.status(), 200);
    let r: Value = e
        .ext(
            Method::POST,
            "/ext/v1/hook/build",
            Some(&all),
            Some(json!({"text": "passed"})),
        )
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(r["actions"], 1);
    assert_eq!(ws.recv().await.unwrap()["body"], "passed");
    let r = e
        .admin_post("/api/automation/rules", json!({"rules": [{"id": "../x"}]}))
        .await;
    assert_eq!(r.status(), 400);

    // Revoked tokens stop working.
    let status: Value = e
        .admin
        .get(e.adm("/api/automation"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    let id = status["tokens"][0]["id"].as_str().unwrap().to_string();
    let stored = std::fs::read_to_string(e._dir.path().join("automation.json")).unwrap();
    assert!(!stored.contains(&all), "secret never stored");
    e.admin_post("/api/automation/tokens/revoke", json!({"id": id}))
        .await;
    let r = e.ext(Method::GET, "/ext/v1/values", Some(&all), None).await;
    assert_eq!(r.status(), 401);
}

#[tokio::test]
async fn addons_are_sandboxed_and_events_need_approval() {
    use reqwest::Method;
    let e = Env::new().await;
    let dir = e._dir.path().join("addons").join("hello");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("dockmo-addon.json"),
        json!({"id": "hello", "name": "Hello", "version": "1.0.0",
               "widgets": [{"id": "main", "name": "Hello", "entry": "widget.html"}],
               "topics": ["cpu"], "events": ["press"]})
        .to_string(),
    )
    .unwrap();
    std::fs::write(dir.join("widget.html"), "<p>hi</p>").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(e._dir.path().join("automation.json"), dir.join("leak.json"))
        .unwrap();

    let url = e.lan("/addons/hello/widget.html");
    assert_eq!(
        e.phone.get(&url).send().await.unwrap().status(),
        404,
        "off by default"
    );
    let r: Value = e
        .admin_post(
            "/api/automation/addons",
            json!({"id": "hello", "enabled": true}),
        )
        .await
        .json()
        .await
        .unwrap();
    let token = r["token"].as_str().unwrap().to_string();

    let r = e.phone.get(&url).send().await.unwrap();
    assert_eq!(r.status(), 200);
    let csp = r.headers()["content-security-policy"]
        .to_str()
        .unwrap()
        .to_string();
    assert!(csp.contains("sandbox allow-scripts"), "{csp}");
    assert!(csp.contains("connect-src 'none'"));
    assert!(csp.contains("default-src 'none'"));
    assert!(csp.contains(&format!("script-src {}/addons/hello/;", e.lan_origin())));
    assert!(r.headers().get("x-frame-options").is_none());
    // Desk View (the panel on the loopback settings port) gets the same files.
    let r = reqwest::get(e.adm("/desk/addons/hello/widget.html"))
        .await
        .unwrap();
    assert_eq!(r.status(), 200);
    let csp = r.headers()["content-security-policy"].to_str().unwrap();
    assert!(
        csp.contains(&format!("frame-ancestors {};", e.adm_origin())),
        "{csp}"
    );
    assert!(csp.contains("sandbox allow-scripts"));
    for bad in [
        "/addons/hello/%2e%2e/%2e%2e/automation.json",
        "/addons/hello/leak.json",
        "/addons/hello/dockmo-addon.sh",
        "/addons/other/widget.html",
    ] {
        let r = e.phone.get(e.lan(bad)).send().await.unwrap();
        assert_eq!(r.status(), 404, "{bad}");
    }

    // Phones see the add-on list; button events wait for PC approval.
    let cookie = e.pair("Phone").await;
    let mut ws = e.ws(Some(&cookie)).await.unwrap();
    ws.recv().await.unwrap();
    ws.send(json!({"t": "sub", "topics": ["addons"]})).await;
    let list = ws.data("addons").await.unwrap();
    assert_eq!(list[0]["widgets"][0]["entry"], "widget.html");
    assert!(!list.to_string().contains("dkm_"));

    ws.send(json!({"t": "action", "req": 1, "action": "addon.event",
                   "args": {"addon": "hello", "event": "press", "data": {"n": 1}}}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["t"], "approval");
    let s = e.status().await;
    assert_eq!(s["approvals"][0]["ability"], "addon_events");
    let ap = s["approvals"][0]["id"].as_str().unwrap().to_string();
    e.admin_post(
        "/api/approvals/answer",
        json!({"id": ap, "answer": "always_allow"}),
    )
    .await;
    assert_eq!(ws.recv().await.unwrap()["ok"], true);
    ws.send(json!({"t": "action", "req": 2, "action": "addon.event",
                   "args": {"addon": "hello", "event": "undeclared"}}))
        .await;
    assert_eq!(ws.recv().await.unwrap()["ok"], false);

    let r: Value = e
        .ext(Method::GET, "/ext/v1/events?after=0", Some(&token), None)
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(r["events"][0]["event"], "press");
    assert_eq!(r["events"][0]["data"]["n"], 1);
    assert_eq!(r["events"][0]["device"], "Phone");

    // Turning it off stops serving and kills the token.
    e.admin_post(
        "/api/automation/addons",
        json!({"id": "hello", "enabled": false}),
    )
    .await;
    assert_eq!(e.phone.get(&url).send().await.unwrap().status(), 404);
    let r = e
        .ext(Method::GET, "/ext/v1/events", Some(&token), None)
        .await;
    assert_eq!(r.status(), 401);
}

/// Accepts one HTTP request and returns it (headers + body) as text.
async fn one_request(l: tokio::net::TcpListener, reply: &'static str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (mut s, _) = l.accept().await.unwrap();
    let mut buf = vec![0u8; 8192];
    let mut got = Vec::new();
    loop {
        let n = s.read(&mut buf).await.unwrap();
        got.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&got).to_string();
        if let Some(i) = text.find("\r\n\r\n") {
            let len = text
                .lines()
                .find_map(|l| {
                    l.to_ascii_lowercase()
                        .strip_prefix("content-length:")
                        .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                })
                .unwrap_or(0);
            if got.len() >= i + 4 + len {
                break;
            }
        }
        if n == 0 {
            break;
        }
    }
    s.write_all(reply.as_bytes()).await.unwrap();
    String::from_utf8_lossy(&got).to_string()
}

#[tokio::test]
async fn outgoing_webhooks_only_from_rules_and_no_redirects() {
    use reqwest::Method;
    let e = Env::new().await;
    let target = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let other = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!(
        "http://127.0.0.1:{}/in?k=1",
        target.local_addr().unwrap().port()
    );
    let redirect_to = format!("http://127.0.0.1:{}/", other.local_addr().unwrap().port());
    let r = e
        .admin_post(
            "/api/automation/rules",
            json!({"rules": [{"id": "p", "name": "Ping", "when": {"type": "webhook", "name": "ping"},
                "then": [{"type": "webhook", "url": url}]}]}),
        )
        .await;
    assert_eq!(r.status(), 200);
    let bad = e
        .admin_post(
            "/api/automation/rules",
            json!({"rules": [{"id": "p", "name": "P", "when": {"type": "webhook", "name": "ping"},
                "then": [{"type": "webhook", "url": "file:///etc/passwd"}]}]}),
        )
        .await;
    assert_eq!(bad.status(), 400);
    let status: Value = e
        .admin
        .get(e.adm("/api/automation"))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        status["outbound"][0]["url"],
        url.as_str(),
        "listed for privacy"
    );

    let (tok, _) = e.new_token(&["webhook"]).await;
    // The target answers with a redirect, which must not be followed.
    let reply: &'static str = Box::leak(
        format!("HTTP/1.1 302 Found\r\nLocation: {redirect_to}\r\nContent-Length: 0\r\n\r\n")
            .into_boxed_str(),
    );
    let got = tokio::spawn(one_request(target, reply));
    let r = e
        .ext(
            Method::POST,
            "/ext/v1/hook/ping",
            Some(&tok),
            Some(json!({"text": "hi"})),
        )
        .await;
    assert_eq!(r.status(), 200);
    let req = tokio::time::timeout(Duration::from_secs(5), got)
        .await
        .unwrap()
        .unwrap();
    assert!(req.starts_with("POST /in?k=1 "), "{req}");
    assert!(req.contains("\"rule\":\"Ping\""), "{req}");
    assert!(req.contains("\"text\":\"hi\""), "{req}");
    let followed = tokio::time::timeout(Duration::from_millis(800), other.accept()).await;
    assert!(followed.is_err(), "redirect was followed");
}

#[tokio::test]
async fn lan_push_is_off_by_default_and_needs_a_lan_token() {
    let e = Env::new().await;
    let (local_only, _) = e.new_token(&["values"]).await;
    let r: Value = e
        .admin_post(
            "/api/automation/tokens",
            json!({"name": "Pi", "scopes": ["values"], "lan": true}),
        )
        .await
        .json()
        .await
        .unwrap();
    let lan_tok = r["token"].as_str().unwrap().to_string();
    let push = |tok: String, origin: bool| {
        let mut rb = e
            .phone
            .post(e.lan("/ext/v1/values"))
            .header("Authorization", format!("Bearer {tok}"))
            .json(&json!({"values": {"t": 1}}));
        if origin {
            rb = rb.header("Origin", e.lan_origin());
        }
        rb.send()
    };
    assert_eq!(
        push(lan_tok.clone(), false).await.unwrap().status(),
        404,
        "off by default"
    );
    let s: Value = e
        .admin_post("/api/automation/settings", json!({"allow_lan_push": true}))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(s["allow_lan_push"], true);
    assert!(s["lan_pin"].as_str().unwrap().starts_with("sha256//"));
    assert_eq!(
        push(local_only.clone(), false).await.unwrap().status(),
        403,
        "local token"
    );
    assert_eq!(
        push(lan_tok.clone(), true).await.unwrap().status(),
        403,
        "browser"
    );
    assert_eq!(push("dkm_nope".into(), false).await.unwrap().status(), 401);
    assert_eq!(push(lan_tok.clone(), false).await.unwrap().status(), 200);
    // LAN tokens still work on this computer; turning it off stops LAN use.
    e.admin_post("/api/automation/settings", json!({"allow_lan_push": false}))
        .await;
    assert_eq!(push(lan_tok.clone(), false).await.unwrap().status(), 404);
    let r = e
        .ext(reqwest::Method::GET, "/ext/v1/values", Some(&lan_tok), None)
        .await;
    assert_eq!(r.status(), 200);
}
