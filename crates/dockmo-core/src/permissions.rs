//! Per-device abilities and the approval queue.
//!
//! Safe abilities are granted on pairing. Risky ones are asked on the PC the
//! first time a phone tries them: allow once, always allow, or deny.
//! Power actions additionally need hold-to-confirm on the phone
//! every time; that is checked by the caller.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ability {
    // Granted on pairing.
    ViewWidgets,
    Shortcuts,
    Media,
    Monitoring,
    /// OBS Studio on this PC (added in v0.2). Going live also needs a hold.
    Obs,
    /// See AI coding sessions, usage and waiting prompts.
    AiSessions,
    /// Notes, checklists, counters, agenda, photos and the optional
    /// internet widgets (added in v0.4).
    Everyday,
    /// See smart home, printer, media server, site, GitHub/Gitea and
    /// container status from integrations turned on in the PC settings.
    Integrations,
    // Asked on first use.
    RunCommands,
    EndProcess,
    Power,
    Input,
    Dictation,
    EditLayout,
    /// Answer AI coding prompts (allow/deny tool calls, answer questions, reply).
    AiAnswer,
    /// Control smart home devices, MQTT, printers, Jellyfin, Wake-on-LAN, OSC.
    SmartHome,
    /// Start, stop and restart Docker/Podman containers.
    Containers,
    /// Send button presses from add-on widgets to the add-on's own program
    /// on the PC (v0.5). Asked because that program may act on them.
    AddonEvents,
}

impl Ability {
    pub const ALL: [Ability; 18] = [
        Ability::ViewWidgets,
        Ability::Shortcuts,
        Ability::Media,
        Ability::Monitoring,
        Ability::Obs,
        Ability::AiSessions,
        Ability::Everyday,
        Ability::Integrations,
        Ability::RunCommands,
        Ability::EndProcess,
        Ability::Power,
        Ability::Input,
        Ability::Dictation,
        Ability::EditLayout,
        Ability::AiAnswer,
        Ability::SmartHome,
        Ability::Containers,
        Ability::AddonEvents,
    ];

    pub fn is_risky(self) -> bool {
        !matches!(
            self,
            Ability::ViewWidgets
                | Ability::Shortcuts
                | Ability::Media
                | Ability::Monitoring
                | Ability::Obs
                | Ability::AiSessions
                | Ability::Everyday
                | Ability::Integrations
        )
    }

    /// Continuous abilities (trackpad, typing): "allow once" lasts until the
    /// phone disconnects instead of covering a single request.
    pub fn is_continuous(self) -> bool {
        matches!(self, Ability::Input | Ability::Dictation)
    }

    pub fn needs_hold_to_confirm(self) -> bool {
        self == Ability::Power
    }

    pub fn label(self) -> &'static str {
        match self {
            Ability::ViewWidgets => "See widgets",
            Ability::Shortcuts => "Use shortcuts",
            Ability::Media => "Control media and volume",
            Ability::Monitoring => "See system stats",
            Ability::Obs => "Control OBS Studio",
            Ability::RunCommands => "Run commands",
            Ability::EndProcess => "End processes",
            Ability::Power => "Sleep, restart, shut down",
            Ability::Input => "Trackpad and keyboard",
            Ability::Dictation => "Type dictated text",
            Ability::EditLayout => "Edit the layout from the phone",
            Ability::AiSessions => "See AI coding sessions and usage",
            Ability::Everyday => "Use notes, counters, agenda and photos",
            Ability::AiAnswer => "Answer AI coding prompts",
            Ability::Integrations => "See smart home and service status",
            Ability::SmartHome => "Control smart home, printers and media",
            Ability::Containers => "Start and stop containers",
            Ability::AddonEvents => "Send add-on button presses to this PC",
        }
    }
}

/// What the user set for a device and ability.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grant {
    Allow,
    Deny,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    Allow,
    Deny,
    Ask,
}

/// Stored grants for one device. Missing entries fall back to the default:
/// allow for safe abilities, ask for risky ones.
pub type Grants = BTreeMap<Ability, Grant>;

pub fn decide(grants: &Grants, ability: Ability) -> Decision {
    match grants.get(&ability) {
        Some(Grant::Allow) => Decision::Allow,
        Some(Grant::Deny) => Decision::Deny,
        None if ability.is_risky() => Decision::Ask,
        None => Decision::Allow,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    AllowOnce,
    AlwaysAllow,
    Deny,
}

#[derive(Clone, Debug, Serialize)]
pub struct ApprovalRequest {
    pub id: String,
    pub device_id: String,
    pub device_name: String,
    pub ability: Ability,
    pub label: &'static str,
    /// The action the phone asked for, e.g. "power.sleep".
    pub action: String,
    pub created_at: u64,
}

pub const APPROVAL_TTL_MS: u64 = 2 * 60 * 1000;

/// Open approval prompts. One open prompt per device and ability; a second
/// request for the same pair joins the first.
#[derive(Default)]
pub struct Approvals {
    open: Vec<ApprovalRequest>,
}

impl Approvals {
    /// Returns the request id and whether it is new.
    pub fn request(
        &mut self,
        device_id: &str,
        device_name: &str,
        ability: Ability,
        action: &str,
        now: u64,
    ) -> (String, bool) {
        self.expire(now);
        if let Some(r) = self
            .open
            .iter()
            .find(|r| r.device_id == device_id && r.ability == ability)
        {
            return (r.id.clone(), false);
        }
        let id = crate::crypto::random_token(9);
        self.open.push(ApprovalRequest {
            id: id.clone(),
            device_id: device_id.into(),
            device_name: device_name.into(),
            ability,
            label: ability.label(),
            action: action.chars().take(64).collect(),
            created_at: now,
        });
        (id, true)
    }

    pub fn expire(&mut self, now: u64) -> Vec<ApprovalRequest> {
        let (gone, keep): (Vec<_>, Vec<_>) = std::mem::take(&mut self.open)
            .into_iter()
            .partition(|r| now.saturating_sub(r.created_at) >= APPROVAL_TTL_MS);
        self.open = keep;
        gone
    }

    pub fn list(&mut self, now: u64) -> Vec<ApprovalRequest> {
        self.expire(now);
        self.open.clone()
    }

    pub fn take(&mut self, id: &str) -> Option<ApprovalRequest> {
        let i = self.open.iter().position(|r| r.id == id)?;
        Some(self.open.remove(i))
    }

    /// Drops every request of a device (on revoke).
    pub fn drop_device(&mut self, device_id: &str) {
        self.open.retain(|r| r.device_id != device_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let g = Grants::new();
        assert_eq!(decide(&g, Ability::Media), Decision::Allow);
        assert_eq!(decide(&g, Ability::Monitoring), Decision::Allow);
        assert_eq!(decide(&g, Ability::Integrations), Decision::Allow);
        for a in [
            Ability::RunCommands,
            Ability::EndProcess,
            Ability::Power,
            Ability::Input,
            Ability::Dictation,
            Ability::EditLayout,
            Ability::AiAnswer,
            Ability::SmartHome,
            Ability::Containers,
        ] {
            assert_eq!(decide(&g, a), Decision::Ask, "{a:?}");
        }
    }

    #[test]
    fn explicit_grants_win() {
        let mut g = Grants::new();
        g.insert(Ability::Power, Grant::Allow);
        g.insert(Ability::Media, Grant::Deny);
        assert_eq!(decide(&g, Ability::Power), Decision::Allow);
        assert_eq!(decide(&g, Ability::Media), Decision::Deny);
    }

    #[test]
    fn approvals_dedupe_and_expire() {
        let mut a = Approvals::default();
        let (id1, new1) = a.request("d1", "Phone", Ability::Power, "power.sleep", 0);
        let (id2, new2) = a.request("d1", "Phone", Ability::Power, "power.restart", 5);
        assert!(new1 && !new2);
        assert_eq!(id1, id2);
        let (_, new3) = a.request("d2", "Tab", Ability::Power, "power.sleep", 5);
        assert!(new3);
        assert_eq!(a.list(10).len(), 2);
        a.drop_device("d2");
        assert_eq!(a.list(10).len(), 1);
        assert_eq!(a.expire(APPROVAL_TTL_MS).len(), 1);
        assert!(a.take(&id1).is_none());
    }

    #[test]
    fn only_power_needs_hold() {
        for a in Ability::ALL {
            assert_eq!(a.needs_hold_to_confirm(), a == Ability::Power);
        }
    }
}
