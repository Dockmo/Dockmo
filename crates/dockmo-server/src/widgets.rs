//! Widget data and shortcut actions.
//!
//! Data: phones subscribe to topics ("cpu", "media"...). A sampler reads only
//! the topics someone is watching, at each topic's own rate, and pushes the
//! values. Shortcuts: `deck.press {page, widget}` looks the widget up in the
//! PC's layout and runs its private action config.

use crate::actions::HOLD_MS;
use crate::state::{Outgoing, Shared};
use dockmo_core::permissions::{decide, Ability, Decision, Grants};
use dockmo_core::protocol::ServerMsg;
use dockmo_core::sitting::Sitting;
use dockmo_platform::monitor::Monitor;
use dockmo_platform::presence::Presence;
use dockmo_platform::processes::{Proc, Processes, SortBy};
use dockmo_platform::{audio, input, launch, media, ping};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Where the mouse pointer is (never clicks or keys).
pub const TOPIC_POINTER: &str = "pointer";
/// Time worked since the last break, and time since the last input.
pub const TOPIC_SITTING: &str = "sitting";

/// Topic, the ability it needs, and its update period in seconds.
pub const TOPICS: &[(&str, Ability, u64)] = &[
    ("cpu", Ability::Monitoring, 1),
    ("ram", Ability::Monitoring, 2),
    ("net", Ability::Monitoring, 1),
    ("gpu", Ability::Monitoring, 2),
    ("disk", Ability::Monitoring, 5),
    ("ping", Ability::Monitoring, 5),
    ("system", Ability::Monitoring, 30),
    ("media", Ability::Media, 2),
    ("volume", Ability::Media, 2),
    ("obs", Ability::Obs, 1),
    ("mixer", Ability::Media, 1),
    ("mic", Ability::Media, 1),
    ("audio_devices", Ability::Media, 3),
    // Sent by its own fast loop (`levels_loop`), not the 1 s sampler.
    ("levels", Ability::Media, 0),
    // Sent by `presence_loop`. Only while a Deskbot or Petdesk widget has the
    // matching switch on.
    (TOPIC_POINTER, Ability::Monitoring, 0),
    (TOPIC_SITTING, Ability::Monitoring, 0),
    ("procs_top", Ability::Monitoring, 2),
    ("procs", Ability::Monitoring, 2),
    (crate::ai::TOPIC_SESSIONS, Ability::AiSessions, 3),
    (crate::ai::TOPIC_USAGE, Ability::AiSessions, 30),
    // Prompts are pushed when they change; this only refreshes expiry.
    (crate::ai::TOPIC_PROMPTS, Ability::AiSessions, 15),
    (crate::everyday::TOPIC_STORE, Ability::Everyday, 5),
    (crate::everyday::TOPIC_AGENDA, Ability::Everyday, 30),
    (crate::everyday::TOPIC_PHOTOS, Ability::Everyday, 30),
    // The internet widgets check their own cache; each is off until the
    // owner turns it on in the PC settings.
    (crate::everyday::TOPIC_WEATHER, Ability::Everyday, 60),
    (crate::everyday::TOPIC_AIR, Ability::Everyday, 60),
    (crate::everyday::TOPIC_RADIO, Ability::Everyday, 30),
    (crate::everyday::TOPIC_NEWS, Ability::Everyday, 60),
    (crate::everyday::TOPIC_RATES, Ability::Everyday, 60),
    // Integrations: refreshed by `integrations::run` at their own rates.
    ("ha", Ability::Integrations, 0),
    ("mqtt", Ability::Integrations, 0),
    ("printers", Ability::Integrations, 0),
    ("jellyfin", Ability::Integrations, 0),
    ("sites", Ability::Integrations, 0),
    ("github", Ability::Integrations, 0),
    ("gitea", Ability::Integrations, 0),
    ("containers", Ability::Integrations, 0),
];

/// Rows in the top-processes widget and the full list.
const TOP_PROCS: usize = 8;
const ALL_PROCS: usize = 400;

fn is_ai(topic: &str) -> bool {
    topic.starts_with("ai_")
}

fn is_everyday(topic: &str) -> bool {
    topic.starts_with("ed_")
}

/// Keeps only known topics the device may see.
pub fn allowed_topics(grants: &Grants, wanted: &[String]) -> HashSet<String> {
    wanted
        .iter()
        .filter_map(|t| topic_ability(t).map(|ab| (t, ab)))
        .filter(|(_, ab)| decide(grants, *ab) == Decision::Allow)
        .map(|(n, _)| n.to_string())
        .collect()
}

/// The ability a topic needs: built-in topics from TOPICS; pushed values
/// (`ext.<ns>`) and the add-on list are display data.
fn topic_ability(t: &str) -> Option<Ability> {
    if let Some((_, ab, _)) = TOPICS.iter().find(|(n, _, _)| *n == t) {
        return Some(*ab);
    }
    if t == crate::automation::TOPIC_ADDONS || dockmo_core::automation::values::ns_of(t).is_some() {
        return Some(Ability::ViewWidgets);
    }
    None
}

/// Sampler state that lives across ticks.
struct Samplers {
    mon: Monitor,
    procs: Processes,
    gateway: Option<std::net::Ipv4Addr>,
    /// This tick's process list, shared by "procs" and "procs_top".
    proc_list: Option<(Vec<Proc>, usize)>,
}

fn sample(s: &mut Samplers, topic: &str, ptt: bool) -> Option<Value> {
    let mon = &mut s.mon;
    let gateway = &mut s.gateway;
    Some(match topic {
        "cpu" => json!(mon.cpu()),
        "ram" => json!(mon.ram()),
        "net" => json!(mon.net()),
        "gpu" => json!(mon.gpus()),
        "disk" => json!(mon.disks()),
        "system" => json!(mon.system()),
        "ping" => {
            if gateway.is_none() {
                *gateway = ping::gateway();
            }
            let g = (*gateway)?;
            let ms = ping::ping(g);
            if ms.is_none() {
                *gateway = None; // re-detect next time (Wi-Fi change)
            }
            json!({ "target": g.to_string(), "ms": ms })
        }
        "media" => json!(media::now_playing()),
        "volume" => json!(media::volume()),
        "mixer" => json!(audio::mixer()),
        "audio_devices" => json!(audio::devices()),
        "mic" => {
            let m = audio::mic()?;
            json!({ "level": m.level, "muted": m.muted, "ptt": ptt })
        }
        "procs" | "procs_top" => {
            let (list, total) = s
                .proc_list
                .get_or_insert_with(|| s.procs.list(SortBy::Cpu, ALL_PROCS));
            if topic == "procs" {
                json!({ "procs": list, "total": total })
            } else {
                json!({ "procs": &list[..list.len().min(TOP_PROCS)] })
            }
        }
        _ => return None,
    })
}

pub async fn sampler(st: Shared) {
    let samplers = Arc::new(Mutex::new(Samplers {
        mon: Monitor::new(),
        procs: Processes::new(),
        gateway: None,
        proc_list: None,
    }));
    let mut tick: u64 = 0;
    loop {
        tokio::time::sleep(Duration::from_secs(1)).await;
        tick += 1;
        let wanted: HashSet<String> = {
            let g = st.lock();
            g.conns
                .values()
                .flatten()
                .flat_map(|c| c.topics.iter().cloned())
                .collect()
        };
        let due: Vec<String> = {
            let g = st.lock();
            TOPICS
                .iter()
                // Each topic at its own rate, and right away if nobody has a value yet.
                .filter(|(n, _, every)| {
                    *every > 0
                        && wanted.contains(*n)
                        && (tick.is_multiple_of(*every) || !g.last_data.contains_key(*n))
                })
                .map(|(n, _, _)| n.to_string())
                .collect()
        };
        {
            let mut g = st.lock();
            g.last_data.retain(|k, _| wanted.contains(k));
        }
        if due.is_empty() {
            continue;
        }
        // OBS status is kept up to date by its own task; just read it.
        let mut due = due;
        let mut extra = Vec::new();
        if let Some(i) = due.iter().position(|t| t == "obs") {
            due.remove(i);
            extra.push(("obs".to_string(), st.obs.status()));
        }
        let s2 = samplers.clone();
        let ptt = st.lock().ptt.is_some();
        let st2 = st.clone();
        let values = tokio::task::spawn_blocking(move || {
            let mut s = s2.lock().unwrap_or_else(|e| e.into_inner());
            s.proc_list = None;
            due.into_iter()
                .filter_map(|t| {
                    let v = if is_ai(&t) {
                        sample_ai(&st2, &t)
                    } else if is_everyday(&t) {
                        sample_everyday(&st2, &t)
                    } else {
                        sample(&mut s, &t, ptt)
                    };
                    v.map(|v| (t, v))
                })
                .collect::<Vec<_>>()
        })
        .await
        .unwrap_or_default();
        let mut values = values;
        values.extend(extra);
        publish(&st, values);
    }
}

/// Level meters at 10 updates a second while someone watches them. The
/// meter (on Linux a `parec` reader) only exists while it is watched.
pub async fn levels_loop(st: Shared) {
    let meter: Arc<Mutex<Option<audio::Meter>>> = Arc::new(Mutex::new(None));
    loop {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let watched = {
            let g = st.lock();
            g.conns
                .values()
                .flatten()
                .any(|c| c.topics.contains("levels"))
        };
        if !watched {
            let m = meter.clone();
            let had = m.lock().unwrap_or_else(|e| e.into_inner()).take();
            if had.is_some() {
                // Stopping parec waits for it to exit: do it off the async threads.
                tokio::task::spawn_blocking(move || {
                    let _meter = had;
                });
                st.lock().last_data.remove("levels");
            }
            continue;
        }
        let m = meter.clone();
        let value = tokio::task::spawn_blocking(move || {
            let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
            json!(g.get_or_insert_with(audio::Meter::new).read())
        })
        .await;
        if let Ok(v) = value {
            publish(&st, vec![("levels".to_string(), v)]);
        }
    }
}

/// Mouse position (about 20 times a second, while a phone shows it) and
/// working time for Deskbot and Petdesk. Nothing is stored; working time is
/// counted in memory, and only while a widget asks for break reminders.
pub async fn presence_loop(st: Shared) {
    let presence = Arc::new(Mutex::new(Presence::default()));
    let mut sitting = Sitting::default();
    let mut next_sitting = std::time::Instant::now();
    loop {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let (follow, breaks, break_s) = {
            let mut g = st.lock();
            let watched = |t: &str| g.conns.values().flatten().any(|c| c.topics.contains(t));
            let follow = watched(TOPIC_POINTER) && g.layout.companion_wants("follow");
            let breaks = g.layout.companion_wants("breaks");
            if !follow {
                g.last_data.remove(TOPIC_POINTER);
            }
            if !breaks {
                g.last_data.remove(TOPIC_SITTING);
            }
            (follow, breaks, g.layout.break_len_s())
        };
        if !breaks {
            sitting = Sitting::default();
        }
        let ask_idle = breaks && std::time::Instant::now() >= next_sitting;
        if !follow && !ask_idle {
            continue;
        }
        let p = presence.clone();
        let Ok((pointer, idle)) = tokio::task::spawn_blocking(move || {
            let mut p = p.lock().unwrap_or_else(|e| e.into_inner());
            (
                follow.then(|| p.pointer()),
                if ask_idle { p.idle_s() } else { None },
            )
        })
        .await
        else {
            continue;
        };
        let mut out = Vec::new();
        if let Some(p) = pointer {
            // Three decimals are plenty for a pair of eyes.
            let r = |v: f64| (v * 1000.0).round() / 1000.0;
            let v = p.map(|p| json!({ "x": r(p.x), "y": r(p.y), "a": r(p.aspect) }));
            out.push((TOPIC_POINTER.to_string(), json!(v)));
        }
        if ask_idle {
            next_sitting = std::time::Instant::now() + Duration::from_secs(2);
            // Null when this system doesn't say how long it has been idle.
            let v = idle.map(|i| {
                let s = sitting.update(dockmo_core::now_ms(), i, break_s);
                json!({ "sit_s": s, "idle_s": i })
            });
            out.push((TOPIC_SITTING.to_string(), json!(v)));
        }
        publish(&st, out);
    }
}

fn sample_everyday(st: &crate::state::AppState, topic: &str) -> Option<Value> {
    use crate::everyday as ed;
    let (dirs, online) = {
        let g = st.lock();
        (g.config.everyday.clone(), g.config.everyday.online.clone())
    };
    Some(match topic {
        ed::TOPIC_STORE => st.ed.snapshot(),
        ed::TOPIC_AGENDA => ed::agenda_value(&dirs.ics_dir),
        ed::TOPIC_PHOTOS => ed::photos_value(&dirs.photo_dir),
        ed::TOPIC_WEATHER => st.ed.online.value(ed::TOPIC_WEATHER, &online),
        ed::TOPIC_AIR => st.ed.online.value(ed::TOPIC_AIR, &online),
        ed::TOPIC_RADIO => crate::radio::stations_value(&online),
        ed::TOPIC_NEWS => st.ed.online.value(ed::TOPIC_NEWS, &online),
        ed::TOPIC_RATES => st.ed.online.value(ed::TOPIC_RATES, &online),
        _ => return None,
    })
}

fn sample_ai(st: &crate::state::AppState, topic: &str) -> Option<Value> {
    Some(match topic {
        crate::ai::TOPIC_SESSIONS => crate::ai::sessions_value(st),
        crate::ai::TOPIC_USAGE => crate::ai::usage_value(st),
        crate::ai::TOPIC_PROMPTS => st.ai.prompts_json(),
        _ => return None,
    })
}

pub(crate) fn publish(st: &crate::state::AppState, values: Vec<(String, Value)>) {
    let mut g = st.lock();
    let mut msgs: HashMap<String, String> = HashMap::new();
    for (topic, value) in values {
        // Media and volume rarely change: only send when they do.
        if (matches!(
            topic.as_str(),
            "media"
                | "volume"
                | "system"
                | "mixer"
                | "mic"
                | "audio_devices"
                | "levels"
                | "obs"
                | "pointer"
                | "sitting"
        ) || is_ai(&topic)
            || is_everyday(&topic)
            || crate::integrations::is_topic(&topic))
            && g.last_data.get(&topic) == Some(&value)
        {
            continue;
        }
        let m = serde_json::to_string(&ServerMsg::Data {
            topic: &topic,
            value: &value,
        })
        .unwrap_or_default();
        msgs.insert(topic.clone(), m);
        g.last_data.insert(topic, value);
    }
    for conns in g.conns.values() {
        for c in conns {
            for (t, m) in &msgs {
                if c.topics.contains(t) {
                    let _ = c.tx.try_send(Outgoing::Text(m.clone()));
                }
            }
        }
    }
}

/// Cached values for newly subscribed topics, as ready-to-send messages.
pub fn cached(st: &crate::state::Inner, topics: &HashSet<String>) -> Vec<String> {
    topics
        .iter()
        .filter_map(|t| {
            st.last_data.get(t).map(|v| {
                serde_json::to_string(&ServerMsg::Data { topic: t, value: v }).unwrap_or_default()
            })
        })
        .collect()
}

/// Runs a shortcut widget's action. The phone sends only page + widget IDs.
pub fn deck_press(st: &crate::state::AppState, args: &Value) -> Result<Value, String> {
    let page = args
        .get("page")
        .and_then(|v| v.as_str())
        .ok_or("page missing")?;
    let widget = args
        .get("widget")
        .and_then(|v| v.as_str())
        .ok_or("widget missing")?;
    let held = args.get("_held_ms").and_then(|v| v.as_u64()).unwrap_or(0);
    let action = {
        let g = st.lock();
        let w = g.layout.widget(page, widget).ok_or("no such widget")?;
        if w.kind != "shortcut" {
            return Err("not a shortcut".into());
        }
        if w.config.get("hold").and_then(|v| v.as_bool()) == Some(true) && held < HOLD_MS {
            return Err("hold_to_confirm".into());
        }
        w.config
            .get("action")
            .cloned()
            .ok_or("shortcut has no action")?
    };
    run_shortcut(&action, 0)?;
    Ok(json!({}))
}

/// Shortcut action config (stored on the PC only):
/// {"type":"url","url":...} | {"type":"app","path":...,"args":[...]} |
/// {"type":"keys","keys":"ctrl+c"} | {"type":"text","text":...} |
/// {"type":"media","cmd":"play_pause|next|prev"} |
/// {"type":"volume","cmd":"up|down|mute"} |
/// {"type":"macro","steps":[<action>|{"type":"delay","ms":N}, ...]}
pub fn run_shortcut(a: &Value, depth: u8) -> Result<(), String> {
    let s = |k: &str| a.get(k).and_then(|v| v.as_str()).unwrap_or("");
    match s("type") {
        "url" => launch::open_url(s("url")),
        "app" => {
            let args: Vec<String> = a
                .get("args")
                .and_then(|v| v.as_array())
                .map(|v| {
                    v.iter()
                        .filter_map(|x| x.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            launch::launch(s("path"), &args)
        }
        "keys" => input::press_combo(s("keys")),
        "text" => input::type_text(s("text")),
        "media" => media::command(match s("cmd") {
            "next" => media::MediaCmd::Next,
            "prev" => media::MediaCmd::Prev,
            _ => media::MediaCmd::PlayPause,
        }),
        "volume" => match s("cmd") {
            "up" => media::step_volume(true),
            "down" => media::step_volume(false),
            _ => media::toggle_mute(),
        },
        "delay" => {
            let ms = a
                .get("ms")
                .and_then(|v| v.as_u64())
                .unwrap_or(100)
                .min(10_000);
            std::thread::sleep(Duration::from_millis(ms));
            Ok(())
        }
        "macro" if depth == 0 => {
            let steps = a
                .get("steps")
                .and_then(|v| v.as_array())
                .ok_or("macro has no steps")?;
            if steps.len() > 50 {
                return Err("macro too long".into());
            }
            for step in steps {
                run_shortcut(step, 1)?;
            }
            Ok(())
        }
        other => Err(format!("unknown shortcut type {other:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dockmo_core::permissions::Grant;

    #[test]
    fn topics_filtered_by_permission() {
        let mut g = Grants::new();
        let want = vec!["cpu".to_string(), "media".into(), "evil".into()];
        let t = allowed_topics(&g, &want);
        assert!(t.contains("cpu") && t.contains("media") && !t.contains("evil"));
        g.insert(Ability::Media, Grant::Deny);
        let t = allowed_topics(&g, &want);
        assert!(t.contains("cpu") && !t.contains("media"));
    }

    #[test]
    fn shortcut_validation() {
        assert!(run_shortcut(&json!({"type": "nope"}), 0).is_err());
        assert!(run_shortcut(&json!({"type": "url", "url": "file:///etc/passwd"}), 0).is_err());
        assert!(run_shortcut(
            &json!({"type": "macro", "steps": [{"type": "macro", "steps": []}]}),
            0
        )
        .is_err());
        assert!(run_shortcut(
            &json!({"type": "macro", "steps": [{"type": "delay", "ms": 1}]}),
            0
        )
        .is_ok());
    }
}
