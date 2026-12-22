//! WebSocket messages between the panel and the helper. JSON, tagged by "t".
//! The TypeScript copy lives in `web/shared/protocol.ts`; keep both in sync.

use serde::{Deserialize, Serialize};

pub const PROTOCOL_VERSION: u32 = 1;

/// Phone to PC. The phone only ever names an action ID and small arguments;
/// what the action does is decided on the PC.
#[derive(Debug, Deserialize, PartialEq)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ClientMsg {
    Ping {
        #[serde(default)]
        n: u64,
    },
    /// Replace the set of data topics this phone wants (e.g. "cpu", "media").
    Sub {
        #[serde(default)]
        topics: Vec<String>,
    },
    Action {
        /// Request id chosen by the phone, echoed in the result.
        #[serde(default)]
        req: u64,
        action: String,
        #[serde(default)]
        args: serde_json::Value,
        /// How long the button was held, for hold-to-confirm actions.
        #[serde(default)]
        held_ms: u64,
    },
    /// The dock's size on this device, so the PC editor can preview it.
    Screen(crate::devices::ScreenInfo),
}

/// PC to phone.
#[derive(Debug, Serialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum ServerMsg<'a> {
    Hello {
        v: u32,
        boot: u64,
        device_id: &'a str,
        device_name: &'a str,
        pc_name: &'a str,
        orientation: crate::devices::Orientation,
    },
    /// This device's settings changed on the PC.
    Device {
        orientation: crate::devices::Orientation,
    },
    Pong {
        n: u64,
        server: u64,
    },
    Result {
        req: u64,
        ok: bool,
        #[serde(skip_serializing_if = "Option::is_none")]
        error: Option<&'a str>,
        #[serde(skip_serializing_if = "Option::is_none")]
        data: Option<serde_json::Value>,
    },
    /// The public panel layout (sent after hello and whenever it changes).
    Layout {
        layout: &'a crate::layout::Layout,
    },
    /// A data update for a subscribed topic.
    Data {
        topic: &'a str,
        value: &'a serde_json::Value,
    },
    /// An action is waiting for approval on the PC.
    Approval {
        req: u64,
        state: &'a str,
    },
    /// Switch page after a countdown the user can cancel (rules, push API).
    /// `back` = return to the page before the last automatic switch.
    Goto {
        page: &'a str,
        back: bool,
        countdown_s: u8,
        reason: &'a str,
    },
    /// In-page notification (rules, push API). Shown as text, never HTML.
    Notify {
        title: &'a str,
        body: &'a str,
        level: crate::automation::rules::Level,
    },
    /// The PC is going to sleep or shutting down.
    Sleeping,
    /// Phones were locked from the tray; reconnects are refused until unlocked.
    Paused,
    /// This device was revoked; forget the key.
    Revoked,
}

pub const MAX_CLIENT_MSG: usize = 16 * 1024;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_client() {
        let m: ClientMsg = serde_json::from_str(r#"{"t":"ping","n":3}"#).unwrap();
        assert_eq!(m, ClientMsg::Ping { n: 3 });
        let m: ClientMsg =
            serde_json::from_str(r#"{"t":"action","req":1,"action":"power.sleep","held_ms":1600}"#)
                .unwrap();
        assert!(matches!(m, ClientMsg::Action { held_ms: 1600, .. }));
        assert!(serde_json::from_str::<ClientMsg>(r#"{"t":"exec","cmd":"rm -rf"}"#).is_err());
        let m: ClientMsg = serde_json::from_str(r#"{"t":"sub","topics":["cpu"]}"#).unwrap();
        assert_eq!(
            m,
            ClientMsg::Sub {
                topics: vec!["cpu".into()]
            }
        );
    }

    #[test]
    fn serialize_server() {
        let s = serde_json::to_string(&ServerMsg::Pong { n: 1, server: 2 }).unwrap();
        assert_eq!(s, r#"{"t":"pong","n":1,"server":2}"#);
        let s = serde_json::to_string(&ServerMsg::Revoked).unwrap();
        assert_eq!(s, r#"{"t":"revoked"}"#);
    }
}
