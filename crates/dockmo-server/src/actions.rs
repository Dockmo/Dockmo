//! Action registry. The phone sends an action ID; the PC looks it up here,
//! checks the device's permission for the action's ability, and runs it.
//! Unknown IDs are refused. What an action does is decided on the PC: for
//! shortcuts the phone only names the widget, and the PC reads the widget's
//! private config from its own layout.

use crate::state::AppState;
use crate::{input, obs};
use dockmo_core::permissions::Ability;
use dockmo_platform::media::{self, MediaCmd};
use serde_json::{json, Value};

pub type Handler = fn(&AppState, &Value) -> Result<Value, String>;

pub struct ActionDef {
    pub id: &'static str,
    pub ability: Ability,
    pub handler: Handler,
}

/// Minimum hold time for hold-to-confirm actions.
pub const HOLD_MS: u64 = 1500;

fn ping(_: &AppState, _: &Value) -> Result<Value, String> {
    Ok(json!({ "pong": true }))
}

fn dry_run(_: &AppState, _: &Value) -> Result<Value, String> {
    Ok(json!({ "dry_run": true }))
}

fn ok() -> Result<Value, String> {
    Ok(json!({}))
}

fn media_play_pause(_: &AppState, _: &Value) -> Result<Value, String> {
    media::command(MediaCmd::PlayPause).and_then(|_| ok())
}
fn media_next(_: &AppState, _: &Value) -> Result<Value, String> {
    media::command(MediaCmd::Next).and_then(|_| ok())
}
fn media_prev(_: &AppState, _: &Value) -> Result<Value, String> {
    media::command(MediaCmd::Prev).and_then(|_| ok())
}
fn volume_set(_: &AppState, a: &Value) -> Result<Value, String> {
    let level = a
        .get("level")
        .and_then(|v| v.as_u64())
        .ok_or("level missing")?;
    media::set_volume(level.min(100) as u8).and_then(|_| ok())
}
fn volume_up(_: &AppState, _: &Value) -> Result<Value, String> {
    media::step_volume(true).and_then(|_| ok())
}
fn volume_down(_: &AppState, _: &Value) -> Result<Value, String> {
    media::step_volume(false).and_then(|_| ok())
}
fn volume_mute(_: &AppState, _: &Value) -> Result<Value, String> {
    media::toggle_mute().and_then(|_| ok())
}

static BUILTIN: &[ActionDef] = &[
    ActionDef {
        id: "system.ping",
        ability: Ability::ViewWidgets,
        handler: ping,
    },
    ActionDef {
        id: "test.safe",
        ability: Ability::Shortcuts,
        handler: dry_run,
    },
    ActionDef {
        id: "test.risky",
        ability: Ability::RunCommands,
        handler: dry_run,
    },
    ActionDef {
        id: "test.power",
        ability: Ability::Power,
        handler: dry_run,
    },
    ActionDef {
        id: "deck.press",
        ability: Ability::Shortcuts,
        handler: crate::widgets::deck_press,
    },
    ActionDef {
        id: "media.play_pause",
        ability: Ability::Media,
        handler: media_play_pause,
    },
    ActionDef {
        id: "media.next",
        ability: Ability::Media,
        handler: media_next,
    },
    ActionDef {
        id: "media.prev",
        ability: Ability::Media,
        handler: media_prev,
    },
    ActionDef {
        id: "volume.set",
        ability: Ability::Media,
        handler: volume_set,
    },
    ActionDef {
        id: "volume.up",
        ability: Ability::Media,
        handler: volume_up,
    },
    ActionDef {
        id: "volume.down",
        ability: Ability::Media,
        handler: volume_down,
    },
    ActionDef {
        id: "store.set",
        ability: Ability::Everyday,
        handler: crate::everyday::store_set,
    },
    ActionDef {
        id: "store.add",
        ability: Ability::Everyday,
        handler: crate::everyday::store_add,
    },
    ActionDef {
        id: "photo.get",
        ability: Ability::Everyday,
        handler: crate::everyday::photo_get,
    },
    ActionDef {
        id: "ai.answer",
        ability: Ability::AiAnswer,
        handler: crate::ai::answer_prompt,
    },
    ActionDef {
        id: "volume.mute",
        ability: Ability::Media,
        handler: volume_mute,
    },
    ActionDef {
        id: "input.check",
        ability: Ability::Input,
        handler: input::check,
    },
    ActionDef {
        id: "input.move",
        ability: Ability::Input,
        handler: input::mouse_move,
    },
    ActionDef {
        id: "input.scroll",
        ability: Ability::Input,
        handler: input::mouse_scroll,
    },
    ActionDef {
        id: "input.button",
        ability: Ability::Input,
        handler: input::mouse_button,
    },
    ActionDef {
        id: "input.click",
        ability: Ability::Input,
        handler: input::mouse_click,
    },
    ActionDef {
        id: "input.key",
        ability: Ability::Input,
        handler: input::key,
    },
    ActionDef {
        id: "input.text",
        ability: Ability::Input,
        handler: input::text,
    },
    ActionDef {
        id: "dictation.check",
        ability: Ability::Dictation,
        handler: input::check,
    },
    ActionDef {
        id: "dictation.text",
        ability: Ability::Dictation,
        handler: input::dictation_text,
    },
    ActionDef {
        id: "dictation.key",
        ability: Ability::Dictation,
        handler: input::dictation_key,
    },
    ActionDef {
        id: "obs.stream_toggle",
        ability: Ability::Obs,
        handler: obs::stream_toggle,
    },
    ActionDef {
        id: "obs.record_toggle",
        ability: Ability::Obs,
        handler: obs::record_toggle,
    },
    ActionDef {
        id: "obs.record_pause",
        ability: Ability::Obs,
        handler: obs::record_pause,
    },
    ActionDef {
        id: "obs.virtualcam_toggle",
        ability: Ability::Obs,
        handler: obs::virtualcam_toggle,
    },
    ActionDef {
        id: "obs.scene",
        ability: Ability::Obs,
        handler: obs::scene,
    },
    ActionDef {
        id: "mixer.set",
        ability: Ability::Media,
        handler: crate::control::mixer_set,
    },
    ActionDef {
        id: "mixer.mute",
        ability: Ability::Media,
        handler: crate::control::mixer_mute,
    },
    ActionDef {
        id: "mic.mute",
        ability: Ability::Media,
        handler: crate::control::mic_mute,
    },
    ActionDef {
        id: "mic.set",
        ability: Ability::Media,
        handler: crate::control::mic_set,
    },
    ActionDef {
        id: "mic.ptt",
        ability: Ability::Media,
        handler: crate::control::mic_ptt,
    },
    ActionDef {
        id: "audio.default",
        ability: Ability::Media,
        handler: crate::control::audio_default,
    },
    ActionDef {
        id: "audio.panic",
        ability: Ability::Media,
        handler: crate::control::audio_panic,
    },
    ActionDef {
        id: "process.end",
        ability: Ability::EndProcess,
        handler: crate::control::process_end,
    },
    ActionDef {
        id: "addon.event",
        ability: Ability::AddonEvents,
        handler: crate::automation::addon_event,
    },
];

/// Input actions are queued in order by the handler itself (see `input`), so
/// they run right away instead of on the blocking pool.
pub fn is_inline(def: &ActionDef) -> bool {
    def.ability.is_continuous()
}

pub struct Registry {
    defs: Vec<&'static ActionDef>,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            defs: BUILTIN
                .iter()
                .chain(crate::integrations::actions())
                .collect(),
        }
    }
}

impl Registry {
    pub fn get(&self, id: &str) -> Option<&'static ActionDef> {
        self.defs.iter().copied().find(|d| d.id == id)
    }

    pub fn register(&mut self, def: &'static ActionDef) {
        self.defs.retain(|d| d.id != def.id);
        self.defs.push(def);
    }
}
