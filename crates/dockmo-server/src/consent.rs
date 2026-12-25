//! The permissions step on the settings page: what the operating system lets
//! Dockmo do, read fresh each time so the page never shows a stale answer.

use crate::http::error;
use crate::state::{AppState, Shared};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use dockmo_platform::consent::{self, Item, State as Consent};
use serde::Deserialize;
use serde_json::{json, Value};
use std::net::IpAddr;

/// Only these are worth a warning when lost. The firewall answer also changes
/// with the network the computer is on.
const WATCHED: [&str; 2] = [consent::INPUT, consent::MUSIC];

fn is_on(items: &[Item], id: &str, state: Consent) -> bool {
    items.iter().any(|i| i.id == id && i.state == state)
}

/// A phone that is connected over the network proves the firewall lets it in,
/// whatever the system says or doesn't say.
fn phone_got_in(st: &AppState) -> bool {
    let own: Vec<IpAddr> = {
        let net = st.net.read().unwrap_or_else(|e| e.into_inner());
        net.advertised.clone()
    };
    let g = st.lock();
    let devices = g.devices.views(|id| g.conns.contains_key(id));
    devices.iter().filter(|d| d.online).any(|d| {
        d.last_ip
            .parse::<IpAddr>()
            .is_ok_and(|ip| !ip.is_loopback() && !own.contains(&ip))
    })
}

/// Updates the remembered permissions; returns those that were on and are off.
fn remember(had: &mut Vec<String>, items: &[Item]) -> Vec<String> {
    for id in WATCHED {
        if is_on(items, id, Consent::Granted) && !had.iter().any(|h| h == id) {
            had.push(id.to_string());
        }
    }
    had.iter()
        .filter(|id| is_on(items, id, Consent::Missing))
        .cloned()
        .collect()
}

fn view(st: &AppState) -> Value {
    let port = *st.lan_port.read().unwrap_or_else(|e| e.into_inner());
    let mut items = consent::check(port);
    if phone_got_in(st) {
        for i in items.iter_mut().filter(|i| i.id == consent::FIREWALL) {
            i.state = Consent::Granted;
            i.note = Some("phone_connected");
            i.command = None;
        }
    }
    let mut g = st.lock();
    let before = g.config.permissions_had.clone();
    let lost = remember(&mut g.config.permissions_had, &items);
    if g.config.permissions_had != before {
        st.save_config(&g);
    }
    json!({
        "os": std::env::consts::OS,
        "listed_as": consent::listed_as(),
        "seen": g.config.permissions_seen,
        "lost": lost,
        "items": items,
    })
}

async fn fresh(st: Shared) -> Response {
    match tokio::task::spawn_blocking(move || view(&st)).await {
        Ok(v) => Json(v).into_response(),
        Err(_) => error(StatusCode::INTERNAL_SERVER_ERROR, "check_failed"),
    }
}

pub async fn get(State(st): State<Shared>) -> Response {
    fresh(st).await
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum Req {
    /// Ask the system for these, one after the other.
    Request { ids: Vec<String> },
    /// The user is done with the first-run step or the "turned off" notice.
    Seen,
}

pub async fn post(State(st): State<Shared>, Json(b): Json<Req>) -> Response {
    match b {
        Req::Request { ids } => {
            // The system's question may stay open for minutes, so don't wait.
            tokio::task::spawn_blocking(move || {
                ids.iter().take(8).for_each(|id| consent::request(id));
            });
            Json(json!({ "ok": true })).into_response()
        }
        Req::Seen => {
            {
                let mut g = st.lock();
                g.config.permissions_seen = true;
                // Whatever is off now is off by choice.
                g.config.permissions_had.clear();
                st.save_config(&g);
            }
            fresh(st).await
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(state: Consent) -> Vec<Item> {
        vec![Item {
            id: consent::INPUT,
            state,
            note: None,
            can_open: true,
            command: None,
        }]
    }

    #[test]
    fn notices_a_lost_permission() {
        let mut had = Vec::new();
        assert!(remember(&mut had, &input(Consent::Missing)).is_empty());
        assert!(remember(&mut had, &input(Consent::Granted)).is_empty());
        assert_eq!(had, ["input"]);
        assert_eq!(remember(&mut had, &input(Consent::Missing)), ["input"]);
        assert!(remember(&mut had, &input(Consent::Granted)).is_empty());
    }
}
