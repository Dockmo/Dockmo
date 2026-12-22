//! Turns service replies into the small shapes phones get. Only the fields a
//! widget shows are kept, so nothing else from a service reaches a phone.

use serde_json::{json, Map, Value};

fn s<'a>(v: &'a Value, path: &[&str]) -> Option<&'a Value> {
    path.iter().try_fold(v, |v, k| v.get(*k))
}
fn f(v: &Value, path: &[&str]) -> Option<f64> {
    s(v, path).and_then(Value::as_f64)
}
fn st(v: &Value, path: &[&str]) -> Option<String> {
    s(v, path).and_then(Value::as_str).map(clip)
}
fn clip(x: &str) -> String {
    x.chars().take(120).collect()
}
fn round1(x: f64) -> f64 {
    (x * 10.0).round() / 10.0
}

// ---- Home Assistant ----

/// Domains a tap toggles, and domains a tap runs.
pub const HA_TOGGLE: &[&str] = &[
    "light",
    "switch",
    "fan",
    "input_boolean",
    "cover",
    "media_player",
    "climate",
    "lock",
    "automation",
];
pub const HA_PRESS: &[&str] = &["scene", "script", "button", "input_button"];

/// `GET /api/states/<entity>` -> {state, name, unit, domain, on, brightness}.
pub fn ha_state(v: &Value) -> Value {
    let id = st(v, &["entity_id"]).unwrap_or_default();
    let domain = id.split('.').next().unwrap_or("").to_string();
    let state = st(v, &["state"]).unwrap_or_default();
    let on = matches!(
        state.as_str(),
        "on" | "open" | "playing" | "unlocked" | "heat" | "cool" | "heat_cool" | "auto"
    );
    let mut o = json!({
        "state": state,
        "name": st(v, &["attributes", "friendly_name"]).unwrap_or(id.clone()),
        "domain": domain,
        "on": on,
    });
    if let Some(u) = st(v, &["attributes", "unit_of_measurement"]) {
        o["unit"] = json!(u);
    }
    if let Some(b) = f(v, &["attributes", "brightness"]) {
        o["brightness"] = json!((b / 255.0 * 100.0).round());
    }
    o
}

/// Service call for a tap: (domain, service). None = read-only entity.
pub fn ha_tap_service(entity_id: &str) -> Option<(&str, &'static str)> {
    let domain = entity_id.split('.').next()?;
    if HA_TOGGLE.contains(&domain) {
        let svc = match domain {
            "cover" => "toggle",
            "media_player" => "media_play_pause",
            "lock" => return Some((domain, "toggle_lock")),
            _ => "toggle",
        };
        Some((domain, svc))
    } else if HA_PRESS.contains(&domain) {
        Some((
            domain,
            if domain.ends_with("button") {
                "press"
            } else {
                "turn_on"
            },
        ))
    } else {
        None
    }
}

/// Valid entity ID: `domain.object_id`, lowercase letters, digits and `_`.
pub fn valid_entity(id: &str) -> bool {
    let mut p = id.split('.');
    let ok = |x: Option<&str>| {
        x.is_some_and(|x| {
            !x.is_empty()
                && x.len() <= 64
                && x.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        })
    };
    ok(p.next()) && ok(p.next()) && p.next().is_none()
}

// ---- 3D printers ----

/// Common printer shape. `state`: idle, printing, paused, done, error, offline.
pub fn printer(
    state: &str,
    progress: Option<f64>,
    file: Option<String>,
    eta_s: Option<f64>,
    temps: [Option<f64>; 4],
) -> Value {
    json!({
        "state": state,
        "progress": progress.map(|p| p.clamp(0.0, 100.0).round()),
        "file": file,
        "eta_s": eta_s.map(|e| e.max(0.0).round()),
        "nozzle": temps[0].map(round1),
        "nozzle_target": temps[1].map(round1),
        "bed": temps[2].map(round1),
        "bed_target": temps[3].map(round1),
    })
}

/// OctoPrint `GET /api/job` + `GET /api/printer` (printer may be Null on 409).
pub fn octoprint(job: &Value, printer_v: &Value) -> Value {
    let flags = s(printer_v, &["state", "flags"]);
    let flag = |k: &str| flags.and_then(|x| x.get(k)).and_then(Value::as_bool) == Some(true);
    let text = st(job, &["state"]).unwrap_or_default().to_lowercase();
    let state = if printer_v.is_null() || text.contains("offline") || text.contains("closed") {
        "offline"
    } else if flag("error") || text.contains("error") {
        "error"
    } else if flag("paused") || flag("pausing") || text.starts_with("paused") {
        "paused"
    } else if flag("printing") || text.starts_with("printing") {
        "printing"
    } else {
        "idle"
    };
    printer(
        state,
        f(job, &["progress", "completion"]),
        st(job, &["job", "file", "display"]).or_else(|| st(job, &["job", "file", "name"])),
        f(job, &["progress", "printTimeLeft"]),
        [
            f(printer_v, &["temperature", "tool0", "actual"]),
            f(printer_v, &["temperature", "tool0", "target"]),
            f(printer_v, &["temperature", "bed", "actual"]),
            f(printer_v, &["temperature", "bed", "target"]),
        ],
    )
}

/// Moonraker `GET /printer/objects/query?print_stats&virtual_sdcard&extruder&heater_bed`.
pub fn moonraker(v: &Value) -> Value {
    let o = s(v, &["result", "status"]).unwrap_or(&Value::Null);
    let raw = st(o, &["print_stats", "state"]).unwrap_or_default();
    let state = match raw.as_str() {
        "printing" => "printing",
        "paused" => "paused",
        "complete" => "done",
        "error" => "error",
        "" => "offline",
        _ => "idle",
    };
    let progress = f(o, &["virtual_sdcard", "progress"]).map(|p| p * 100.0);
    let elapsed = f(o, &["print_stats", "print_duration"]);
    // Estimate from progress, like most Klipper front ends.
    let eta = match (progress, elapsed) {
        (Some(p), Some(e)) if p > 1.0 && state == "printing" => Some(e / (p / 100.0) - e),
        _ => None,
    };
    printer(
        state,
        progress,
        st(o, &["print_stats", "filename"]).filter(|x| !x.is_empty()),
        eta,
        [
            f(o, &["extruder", "temperature"]),
            f(o, &["extruder", "target"]),
            f(o, &["heater_bed", "temperature"]),
            f(o, &["heater_bed", "target"]),
        ],
    )
}

/// Bambu LAN reports are partial; merge each `print` object into the last.
pub fn merge(into: &mut Value, from: &Value) {
    match (into, from) {
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in b {
                merge(a.entry(k.clone()).or_insert(Value::Null), v);
            }
        }
        (a, b) => *a = b.clone(),
    }
}

/// Bambu `device/<serial>/report` merged `print` object.
pub fn bambu(p: &Value) -> Value {
    let raw = st(p, &["gcode_state"]).unwrap_or_default();
    let state = match raw.as_str() {
        "RUNNING" | "PREPARE" | "SLICING" => "printing",
        "PAUSE" => "paused",
        "FINISH" => "done",
        "FAILED" => "error",
        "" => "offline",
        _ => "idle",
    };
    printer(
        state,
        f(p, &["mc_percent"]),
        st(p, &["subtask_name"]).filter(|x| !x.is_empty()),
        f(p, &["mc_remaining_time"]).map(|m| m * 60.0),
        [
            f(p, &["nozzle_temper"]),
            f(p, &["nozzle_target_temper"]),
            f(p, &["bed_temper"]),
            f(p, &["bed_target_temper"]),
        ],
    )
}

// ---- Jellyfin ----

/// `GET /Sessions` -> sessions that are playing something.
pub fn jellyfin(v: &Value) -> Value {
    let list = v.as_array().map(Vec::as_slice).unwrap_or(&[]);
    let out: Vec<Value> = list
        .iter()
        .filter(|x| x.get("NowPlayingItem").is_some())
        .take(8)
        .map(|x| {
            let item = &x["NowPlayingItem"];
            let ticks = |v: Option<f64>| v.map(|t| (t / 10_000_000.0).round());
            json!({
                "id": st(x, &["Id"]).unwrap_or_default(),
                "user": st(x, &["UserName"]),
                "device": st(x, &["DeviceName"]),
                "title": st(item, &["Name"]),
                "series": st(item, &["SeriesName"]),
                "kind": st(item, &["Type"]),
                "paused": f(x, &["PlayState", "PositionTicks"]).is_some()
                    && s(x, &["PlayState", "IsPaused"]).and_then(Value::as_bool) == Some(true),
                "pos_s": ticks(f(x, &["PlayState", "PositionTicks"])),
                "len_s": ticks(f(item, &["RunTimeTicks"])),
            })
        })
        .collect();
    json!(out)
}

/// Jellyfin session IDs are hex/GUID-like.
pub fn valid_session_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

// ---- GitHub / Gitea ----

fn ci_state(status: &str, conclusion: &str) -> &'static str {
    match (status, conclusion) {
        (_, "success") => "success",
        (_, "failure" | "timed_out" | "startup_failure") => "failure",
        (_, "cancelled" | "skipped" | "neutral") => "cancelled",
        ("success", _) => "success",
        ("failure" | "error", _) => "failure",
        ("queued" | "waiting" | "pending" | "requested" | "blocked", _) => "queued",
        ("in_progress" | "running", _) => "running",
        ("completed", _) => "success",
        _ => "unknown",
    }
}

/// GitHub search issues / Gitea issues search -> review requests.
pub fn reviews(v: &Value) -> Vec<Value> {
    let list = v
        .get("items")
        .and_then(Value::as_array)
        .or_else(|| v.as_array())
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    list.iter()
        .take(20)
        .map(|x| {
            let repo = st(x, &["repository", "full_name"]).or_else(|| {
                // GitHub search: repository_url ends with owner/name.
                st(x, &["repository_url"]).map(|u| {
                    let p: Vec<&str> = u.rsplitn(3, '/').collect();
                    if p.len() >= 2 {
                        format!("{}/{}", p[1], p[0])
                    } else {
                        u
                    }
                })
            });
            json!({
                "repo": repo,
                "number": x.get("number").and_then(Value::as_u64),
                "title": st(x, &["title"]),
                "author": st(x, &["user", "login"]),
            })
        })
        .collect()
}

/// GitHub `actions/runs` / Gitea `actions/tasks` -> latest run.
pub fn latest_run(repo: &str, v: &Value) -> Option<Value> {
    let r = v.get("workflow_runs")?.as_array()?.first()?;
    let status = st(r, &["status"]).unwrap_or_default();
    let conclusion = st(r, &["conclusion"]).unwrap_or_default();
    Some(json!({
        "repo": repo,
        "name": st(r, &["name"]).or_else(|| st(r, &["display_title"])),
        "branch": st(r, &["head_branch"]),
        "state": ci_state(&status, &conclusion),
    }))
}

/// Repo info -> stars.
pub fn stars(repo: &str, v: &Value) -> Option<Value> {
    let n = v
        .get("stargazers_count")
        .or_else(|| v.get("stars_count"))?
        .as_u64()?;
    Some(json!({ "repo": repo, "stars": n }))
}

// ---- Containers (Docker Engine API, also served by Podman) ----

/// `GET /containers/json?all=1`.
pub fn containers(v: &Value) -> Value {
    let list = v.as_array().map(Vec::as_slice).unwrap_or(&[]);
    let mut out: Vec<Value> = list
        .iter()
        .take(200)
        .map(|c| {
            let name = c
                .get("Names")
                .and_then(Value::as_array)
                .and_then(|n| n.first())
                .and_then(Value::as_str)
                .map(|n| clip(n.trim_start_matches('/')))
                .unwrap_or_default();
            let id: String = st(c, &["Id"])
                .unwrap_or_default()
                .chars()
                .take(12)
                .collect();
            json!({
                "id": id,
                "name": name,
                "image": st(c, &["Image"]),
                "state": st(c, &["State"]).unwrap_or_default(),
                "status": st(c, &["Status"]),
            })
        })
        .collect();
    out.sort_by(|a, b| {
        let running = |x: &Value| x["state"] != "running";
        (running(a), a["name"].as_str()).cmp(&(running(b), b["name"].as_str()))
    });
    json!(out)
}

/// Container IDs from the list: 12 hex digits.
pub fn valid_container_id(id: &str) -> bool {
    id.len() == 12 && id.chars().all(|c| c.is_ascii_hexdigit())
}

/// Empty object helper for callers.
pub fn obj() -> Value {
    Value::Object(Map::new())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ha_state_and_services() {
        let v = json!({"entity_id": "light.desk", "state": "on",
            "attributes": {"friendly_name": "Desk", "brightness": 128, "secret": "x"}});
        let o = ha_state(&v);
        assert_eq!(o["name"], "Desk");
        assert_eq!(o["on"], true);
        assert_eq!(o["brightness"], 50.0);
        assert!(o.get("secret").is_none());
        assert_eq!(ha_tap_service("light.desk"), Some(("light", "toggle")));
        assert_eq!(ha_tap_service("scene.movie"), Some(("scene", "turn_on")));
        assert_eq!(ha_tap_service("button.bell"), Some(("button", "press")));
        assert_eq!(ha_tap_service("sensor.temp"), None);
        assert!(valid_entity("sensor.living_room_2"));
        assert!(!valid_entity("sensor/../x"));
        assert!(!valid_entity("Sensor.x"));
    }

    #[test]
    fn octoprint_states() {
        let job = json!({"state": "Printing", "job": {"file": {"name": "a.gcode", "display": "Benchy"}},
            "progress": {"completion": 42.4, "printTimeLeft": 600}});
        let pr = json!({"state": {"flags": {"printing": true}},
            "temperature": {"tool0": {"actual": 210.04, "target": 210.0}, "bed": {"actual": 60.0, "target": 60.0}}});
        let o = octoprint(&job, &pr);
        assert_eq!(o["state"], "printing");
        assert_eq!(o["progress"], 42.0);
        assert_eq!(o["file"], "Benchy");
        assert_eq!(o["nozzle"], 210.0);
        assert_eq!(
            octoprint(&json!({"state": "Offline"}), &Value::Null)["state"],
            "offline"
        );
    }

    #[test]
    fn moonraker_eta() {
        let v = json!({"result": {"status": {
            "print_stats": {"state": "printing", "filename": "x.gcode", "print_duration": 100.0},
            "virtual_sdcard": {"progress": 0.25},
            "extruder": {"temperature": 200.0, "target": 205.0},
            "heater_bed": {"temperature": 55.0, "target": 60.0}}}});
        let o = moonraker(&v);
        assert_eq!(o["state"], "printing");
        assert_eq!(o["progress"], 25.0);
        assert_eq!(o["eta_s"], 300.0);
        assert_eq!(moonraker(&json!({}))["state"], "offline");
    }

    #[test]
    fn bambu_merge() {
        let mut m = json!({});
        merge(
            &mut m,
            &json!({"gcode_state": "RUNNING", "mc_percent": 10, "nozzle_temper": 220.0}),
        );
        merge(&mut m, &json!({"mc_percent": 11, "mc_remaining_time": 5}));
        let o = bambu(&m);
        assert_eq!(o["state"], "printing");
        assert_eq!(o["progress"], 11.0);
        assert_eq!(o["eta_s"], 300.0);
        assert_eq!(o["nozzle"], 220.0);
    }

    #[test]
    fn jellyfin_playing_only() {
        let v = json!([
            {"Id": "abc", "UserName": "sam", "DeviceName": "TV",
             "NowPlayingItem": {"Name": "Ep 1", "SeriesName": "Show", "Type": "Episode", "RunTimeTicks": 6_000_000_000_i64},
             "PlayState": {"PositionTicks": 100_000_000, "IsPaused": true}},
            {"Id": "idle"}
        ]);
        let o = jellyfin(&v);
        assert_eq!(o.as_array().unwrap().len(), 1);
        assert_eq!(o[0]["paused"], true);
        assert_eq!(o[0]["pos_s"], 10.0);
        assert_eq!(o[0]["len_s"], 600.0);
    }

    #[test]
    fn forge_shapes() {
        let gh = json!({"items": [{"number": 7, "title": "Fix", "user": {"login": "x"},
            "repository_url": "https://api.github.com/repos/dockmo/dockmo"}]});
        let r = reviews(&gh);
        assert_eq!(r[0]["repo"], "dockmo/dockmo");
        assert_eq!(r[0]["number"], 7);
        let runs = json!({"workflow_runs": [{"name": "CI", "status": "completed", "conclusion": "failure", "head_branch": "main"}]});
        assert_eq!(latest_run("a/b", &runs).unwrap()["state"], "failure");
        let gitea = json!({"workflow_runs": [{"name": "ci", "status": "running"}]});
        assert_eq!(latest_run("a/b", &gitea).unwrap()["state"], "running");
        assert_eq!(
            stars("a/b", &json!({"stars_count": 3})).unwrap()["stars"],
            3
        );
    }

    #[test]
    fn containers_sorted_and_trimmed() {
        let v = json!([
            {"Id": "bbbbbbbbbbbbbbbbbbbb", "Names": ["/web"], "Image": "nginx", "State": "exited", "Status": "Exited (0)", "Env": ["SECRET=1"]},
            {"Id": "aaaaaaaaaaaaaaaaaaaa", "Names": ["/db"], "Image": "postgres", "State": "running", "Status": "Up 2 hours"}
        ]);
        let o = containers(&v);
        assert_eq!(o[0]["name"], "db");
        assert_eq!(o[0]["id"], "aaaaaaaaaaaa");
        assert!(o[1].get("Env").is_none());
        assert!(valid_container_id("aaaaaaaaaaaa"));
        assert!(!valid_container_id("aaaa/../x"));
    }
}
