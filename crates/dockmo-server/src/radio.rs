//! Internet radio, relayed by this PC.
//!
//! Off by default. The owner types station stream URLs into the PC settings.
//! A paired phone asks `/radio/<n>` for the n-th station; this PC connects to
//! the station and passes the audio on, so the phone never contacts the
//! station and its content security policy stays strict. Only the owner's own
//! URLs are ever fetched: the phone sends an index, never an address.

use crate::state::Shared;
use axum::body::Body;
use axum::extract::{Path, State};
use axum::http::header::{CACHE_CONTROL, CONTENT_TYPE};
use axum::http::{HeaderMap, HeaderValue, StatusCode};
use axum::response::{IntoResponse, Response};
use dockmo_core::config::OnlineConfig;
use dockmo_core::permissions::{decide, Ability, Decision};
use serde_json::{json, Value};
use std::io::Read;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;

/// Streams open at once, across all phones.
const MAX_STREAMS: usize = 3;
static OPEN: AtomicUsize = AtomicUsize::new(0);

/// Topic value: station names only. Addresses stay on the PC.
pub fn stations_value(c: &OnlineConfig) -> Value {
    if !c.radio {
        return json!({ "off": true });
    }
    json!({ "stations": c.radio_stations.iter().map(|s| json!({ "name": s.name })).collect::<Vec<_>>() })
}

struct Slot;
impl Drop for Slot {
    fn drop(&mut self) {
        OPEN.fetch_sub(1, Ordering::SeqCst);
    }
}

// ring is deprecated only for lacking post-quantum key exchange (same as cert.rs).
#[allow(deprecated)]
fn connect(url: &str) -> Result<(String, Box<dyn Read + Send>), String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(8)))
        .timeout_recv_response(Some(Duration::from_secs(10)))
        .https_only(false)
        .build()
        .into();
    let resp = agent.get(url).call().map_err(|e| e.to_string())?;
    let ct = resp
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    let ct = if ct.starts_with("audio/") || ct.starts_with("application/ogg") {
        ct.split(';').next().unwrap_or("audio/mpeg").to_string()
    } else {
        "audio/mpeg".to_string()
    };
    let (_, body) = resp.into_parts();
    Ok((ct, Box::new(body.into_reader())))
}

pub async fn stream(
    State(st): State<Shared>,
    Path(n): Path<usize>,
    headers: HeaderMap,
) -> Response {
    let Some((device_id, _)) = crate::lan::device_of(&st, &headers) else {
        return (StatusCode::UNAUTHORIZED, "not paired").into_response();
    };
    let url = {
        let g = st.lock();
        let allowed = !g.config.paused
            && g.devices
                .get(&device_id)
                .is_some_and(|d| decide(&d.grants, Ability::Everyday) == Decision::Allow);
        let c = &g.config.everyday.online;
        if !allowed || !c.radio {
            return (StatusCode::FORBIDDEN, "radio is off").into_response();
        }
        match c.radio_stations.get(n) {
            Some(s) if s.valid() => s.url.clone(),
            _ => return (StatusCode::NOT_FOUND, "no such station").into_response(),
        }
    };
    if OPEN.fetch_add(1, Ordering::SeqCst) >= MAX_STREAMS {
        OPEN.fetch_sub(1, Ordering::SeqCst);
        return (StatusCode::SERVICE_UNAVAILABLE, "too many streams").into_response();
    }
    let slot = Slot;
    let opened = tokio::task::spawn_blocking(move || connect(&url).map(|r| (r, slot))).await;
    let ((ct, mut reader), slot) = match opened {
        Ok(Ok(v)) => v,
        _ => return (StatusCode::BAD_GATEWAY, "station unreachable").into_response(),
    };
    let (tx, rx) = mpsc::channel::<Result<Vec<u8>, std::io::Error>>(8);
    // Pumps until the phone stops listening (receiver dropped) or the
    // station ends. The slot is freed when the thread ends.
    tokio::task::spawn_blocking(move || {
        let _slot = slot;
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            match reader.read(&mut buf) {
                Ok(0) | Err(_) => break,
                Ok(k) => {
                    if tx.blocking_send(Ok(buf[..k].to_vec())).is_err() {
                        break;
                    }
                }
            }
        }
    });
    let body = Body::from_stream(futures_util::stream::unfold(rx, |mut rx| async move {
        rx.recv().await.map(|c| (c, rx))
    }));
    let mut resp = Response::new(body);
    let h = resp.headers_mut();
    h.insert(
        CONTENT_TYPE,
        HeaderValue::from_str(&ct).unwrap_or(HeaderValue::from_static("audio/mpeg")),
    );
    h.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
    resp
}

#[cfg(test)]
mod tests {
    use super::*;
    use dockmo_core::config::RadioStation;

    #[test]
    fn off_and_names_only() {
        let mut c = OnlineConfig::default();
        assert_eq!(stations_value(&c), json!({ "off": true }));
        c.radio = true;
        c.radio_stations.push(RadioStation {
            name: "A".into(),
            url: "http://x.test/s".into(),
        });
        assert_eq!(stations_value(&c), json!({ "stations": [{ "name": "A" }] }));
    }

    #[test]
    fn station_urls_are_checked() {
        let s = |n: &str, u: &str| {
            RadioStation {
                name: n.into(),
                url: u.into(),
            }
            .valid()
        };
        assert!(s("A", "https://stream.example/live.mp3"));
        assert!(s("A", "http://stream.example:8000/live"));
        assert!(!s("", "https://x.test/a"));
        assert!(!s("A", "file:///etc/passwd"));
        assert!(!s("A", "ftp://x.test/a"));
        assert!(!s("A", "https://user:pw@x.test/a"));
        assert!(!s("A", "https://x.test/a b"));
    }
}
