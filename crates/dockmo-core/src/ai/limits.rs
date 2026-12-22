//! Real usage limits from the tools' official status line data.
//!
//! Claude Code and the Antigravity CLI each run a "status line" command and
//! pass it JSON on stdin that includes the account's own limits. Dockmo's
//! `dockmo statusline <tool>` command forwards that JSON to the helper (and
//! then runs the user's previous status line command, if any).
//!
//! - Claude Code: `rate_limits.five_hour` / `seven_day` with
//!   `used_percentage` (0-100) and `resets_at` (Unix seconds). Only for
//!   Pro/Max plans, and only after the first reply in a session.
//! - Antigravity CLI: `quota` maps a bucket id (e.g. "gemini-weekly") to
//!   `remaining_fraction` (0-1), `reset_time` (UTC) and `reset_in_seconds`.

use super::logs::LimitSample;
use super::{clip, parse_time_ms, project_name, SessionState, Tool};
use serde_json::Value;

fn num(v: &Value) -> Option<f64> {
    v.as_f64()
        .or_else(|| v.as_str().and_then(|s| s.parse().ok()))
}

pub fn claude_statusline(v: &Value, at: u64) -> Vec<LimitSample> {
    let mut out = Vec::new();
    let Some(rl) = v.get("rate_limits") else {
        return out;
    };
    for (key, name, window) in [("five_hour", "5h", 300), ("seven_day", "weekly", 10_080)] {
        let Some(w) = rl.get(key) else { continue };
        let (Some(pct), Some(reset)) = (
            w.get("used_percentage").and_then(num),
            w.get("resets_at").and_then(num),
        ) else {
            continue;
        };
        out.push(LimitSample {
            at_ms: at,
            name: name.into(),
            used_pct: pct.clamp(0.0, 100.0),
            window_min: window,
            resets_at_ms: (reset.max(0.0) * 1000.0) as u64,
        });
    }
    out
}

/// Window length guessed from an Antigravity bucket id.
fn bucket_window(id: &str) -> u64 {
    let id = id.to_ascii_lowercase();
    if id.contains("week") {
        10_080
    } else if id.contains("5h") || id.contains("five") || id.contains("session") {
        300
    } else if id.contains("day") {
        1440
    } else {
        0
    }
}

pub fn antigravity_statusline(v: &Value, at: u64) -> Vec<LimitSample> {
    let mut out = Vec::new();
    let Some(q) = v.get("quota").and_then(|q| q.as_object()) else {
        return out;
    };
    for (id, b) in q.iter().take(16) {
        if b.get("disabled").and_then(|d| d.as_bool()) == Some(true) {
            continue;
        }
        // remaining_amount alone has no total, so no percent: skip it.
        let Some(left) = b.get("remaining_fraction").and_then(num) else {
            continue;
        };
        let reset = b
            .get("reset_time")
            .and_then(|r| r.as_str())
            .and_then(parse_time_ms)
            .or_else(|| {
                b.get("reset_in_seconds")
                    .and_then(num)
                    .map(|s| at + (s.max(0.0) * 1000.0) as u64)
            })
            .unwrap_or(0);
        out.push(LimitSample {
            at_ms: at,
            name: clip(id, 40),
            used_pct: ((1.0 - left) * 100.0).clamp(0.0, 100.0),
            window_min: bucket_window(id),
            resets_at_ms: reset,
        });
    }
    out
}

pub fn parse(tool: Tool, v: &Value, at: u64) -> Vec<LimitSample> {
    match tool {
        Tool::Claude => claude_statusline(v, at),
        Tool::Antigravity => antigravity_statusline(v, at),
        _ => Vec::new(),
    }
}

/// Session info in the status line JSON: (session id, project, model, state).
pub fn session(tool: Tool, v: &Value) -> Option<(String, String, String, SessionState)> {
    let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("");
    let id = s("session_id");
    if id.is_empty() {
        return None;
    }
    let model = match v.get("model") {
        Some(Value::String(m)) => m.clone(),
        Some(m) => m
            .get("display_name")
            .or_else(|| m.get("id"))
            .and_then(|x| x.as_str())
            .unwrap_or("")
            .to_string(),
        None => String::new(),
    };
    let cwd = v
        .pointer("/workspace/current_dir")
        .and_then(|x| x.as_str())
        .unwrap_or(s("cwd"));
    let waiting = v.get("tool_confirmation_pending").and_then(|b| b.as_bool()) == Some(true);
    let state = if tool == Tool::Antigravity && waiting {
        SessionState::Waiting
    } else {
        SessionState::Idle
    };
    Some((clip(id, 80), project_name(cwd), clip(&model, 60), state))
}

/// The line Dockmo prints when the user had no status line of their own.
pub fn default_line(tool: Tool, v: &Value, samples: &[LimitSample]) -> String {
    if tool != Tool::Claude {
        return String::new();
    }
    let mut parts: Vec<String> = Vec::new();
    if let Some(m) = v.pointer("/model/display_name").and_then(|x| x.as_str()) {
        parts.push(clip(m, 40));
    }
    for s in samples {
        parts.push(format!("{} {}%", s.name, s.used_pct.round()));
    }
    parts.join(" · ")
}

// ---------------- CLI reads (opt-in) ----------------

/// `codex app-server` `account/rateLimits/read` result (camelCase):
/// `rateLimits.primary` / `secondary` = {usedPercent, windowDurationMins,
/// resetsAt (Unix s)}. Named "primary"/"secondary" like the log readings.
pub fn codex_rate_limits(result: &Value, at: u64) -> Vec<LimitSample> {
    let mut out = Vec::new();
    let Some(rl) = result.get("rateLimits") else {
        return out;
    };
    for name in ["primary", "secondary"] {
        let Some(w) = rl.get(name).filter(|w| w.is_object()) else {
            continue;
        };
        let Some(pct) = w.get("usedPercent").and_then(num) else {
            continue;
        };
        let reset = w.get("resetsAt").and_then(num).unwrap_or(0.0);
        out.push(LimitSample {
            at_ms: at,
            name: name.into(),
            used_pct: pct.clamp(0.0, 100.0),
            window_min: w
                .get("windowDurationMins")
                .and_then(num)
                .unwrap_or(0.0)
                .max(0.0) as u64,
            resets_at_ms: (reset.max(0.0) * 1000.0) as u64,
        });
    }
    out
}

fn first<'a>(o: &'a serde_json::Map<String, Value>, keys: &[&str]) -> Option<&'a Value> {
    keys.iter().find_map(|k| o.get(*k))
}

/// `agy usage --json` (Antigravity CLI). The documented report lists quota
/// groups; field names may be snake_case or camelCase, so this looks for any
/// object with a remaining or used share and takes its name and reset.
pub fn agy_usage(v: &Value, at: u64) -> Vec<LimitSample> {
    fn walk(v: &Value, key: &str, at: u64, out: &mut Vec<LimitSample>, depth: u8) {
        if depth > 8 || out.len() >= 16 {
            return;
        }
        match v {
            Value::Object(o) => {
                let remaining_frac =
                    first(o, &["remaining_fraction", "remainingFraction"]).and_then(num);
                let remaining_pct = first(
                    o,
                    &[
                        "remaining_percent",
                        "remainingPercent",
                        "percent_remaining",
                        "percentRemaining",
                    ],
                )
                .and_then(num);
                let used_pct =
                    first(o, &["used_percent", "usedPercent", "used_percentage"]).and_then(num);
                let used = remaining_frac
                    .map(|f| (1.0 - f) * 100.0)
                    .or(remaining_pct.map(|p| 100.0 - p))
                    .or(used_pct);
                let disabled = o.get("disabled").and_then(|d| d.as_bool()) == Some(true);
                if let (Some(used), false) = (used, disabled) {
                    let name = first(
                        o,
                        &[
                            "id",
                            "bucket_id",
                            "bucketId",
                            "name",
                            "label",
                            "limit",
                            "group",
                        ],
                    )
                    .and_then(|n| n.as_str())
                    .unwrap_or(key);
                    let reset = first(
                        o,
                        &[
                            "reset_time",
                            "resetTime",
                            "resets_at",
                            "resetsAt",
                            "reset_at",
                            "resetAt",
                        ],
                    )
                    .and_then(|r| match r {
                        Value::String(s) => parse_time_ms(s),
                        other => num(other).map(|s| (s.max(0.0) * 1000.0) as u64),
                    })
                    .or_else(|| {
                        first(o, &["reset_in_seconds", "resetInSeconds"])
                            .and_then(num)
                            .map(|s| at + (s.max(0.0) * 1000.0) as u64)
                    })
                    .unwrap_or(0);
                    let name = clip(name, 40);
                    out.push(LimitSample {
                        at_ms: at,
                        window_min: bucket_window(&name),
                        name,
                        used_pct: used.clamp(0.0, 100.0),
                        resets_at_ms: reset,
                    });
                    return;
                }
                for (k, child) in o {
                    walk(child, k, at, out, depth + 1);
                }
            }
            Value::Array(a) => {
                for child in a {
                    walk(child, key, at, out, depth + 1);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(v, "limit", at, &mut out, 0);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn claude() {
        let v = json!({"session_id":"s1","model":{"display_name":"Opus"},"workspace":{"current_dir":"/a/Dockmo"},
            "rate_limits":{"five_hour":{"used_percentage":23.5,"resets_at":1738425600},
                           "seven_day":{"used_percentage":41.2,"resets_at":1738857600}}});
        let s = claude_statusline(&v, 5);
        assert_eq!(s.len(), 2);
        assert_eq!(
            (s[0].name.as_str(), s[0].used_pct, s[0].window_min),
            ("5h", 23.5, 300)
        );
        assert_eq!(s[1].resets_at_ms, 1_738_857_600_000);
        assert_eq!(
            default_line(Tool::Claude, &v, &s),
            "Opus · 5h 24% · weekly 41%"
        );
        let (id, project, model, _) = session(Tool::Claude, &v).unwrap();
        assert_eq!(
            (id.as_str(), project.as_str(), model.as_str()),
            ("s1", "Dockmo", "Opus")
        );
        assert!(claude_statusline(&json!({"model":{}}), 5).is_empty());
    }

    #[test]
    fn antigravity() {
        let v = json!({"session_id":"g1","cwd":"/w/app","tool_confirmation_pending":true,
            "quota":{"gemini-weekly":{"remaining_fraction":0.75,"reset_time":"2026-12-25T00:00:00Z","reset_in_seconds":560580},
                     "claude-gpt-5h":{"remaining_fraction":0.5,"reset_in_seconds":600},
                     "credits":{"remaining_amount":120},
                     "off":{"remaining_fraction":1.0,"disabled":true}}});
        let mut s = antigravity_statusline(&v, 1000);
        s.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(s.len(), 2);
        assert_eq!(
            (s[0].name.as_str(), s[0].used_pct, s[0].window_min),
            ("claude-gpt-5h", 50.0, 300)
        );
        assert_eq!(s[0].resets_at_ms, 1000 + 600_000);
        assert_eq!((s[1].used_pct, s[1].window_min), (25.0, 10_080));
        assert_eq!(
            s[1].resets_at_ms,
            parse_time_ms("2026-12-25T00:00:00Z").unwrap()
        );
        assert_eq!(
            session(Tool::Antigravity, &v).unwrap().3,
            SessionState::Waiting
        );
    }

    #[test]
    fn codex_app_server() {
        let r = json!({"rateLimits":{"limitId":"codex","primary":{"usedPercent":42,"windowDurationMins":300,"resetsAt":1797830000},
            "secondary":{"usedPercent":7,"windowDurationMins":10080,"resetsAt":1798000000},"credits":null}});
        let s = codex_rate_limits(&r, 1);
        assert_eq!(s.len(), 2);
        assert_eq!(
            (s[0].name.as_str(), s[0].used_pct, s[0].window_min),
            ("primary", 42.0, 300)
        );
        assert_eq!(s[1].resets_at_ms, 1_798_000_000_000);
        assert!(codex_rate_limits(&json!({"rateLimits":{"primary":null}}), 1).is_empty());
    }

    #[test]
    fn agy_report_shapes() {
        let a = json!({"command":{"name":"usage","data":{"groups":[
            {"name":"gemini-5h","remaining_fraction":0.8,"reset_in_seconds":60},
            {"name":"claude-gpt-weekly","remainingPercent":25,"resetTime":"2026-12-25T00:00:00Z"},
            {"name":"off","remaining_fraction":1,"disabled":true}]}}});
        let s = agy_usage(&a, 1000);
        assert_eq!(s.len(), 2);
        assert!((s[0].used_pct - 20.0).abs() < 1e-9);
        assert_eq!((s[0].window_min, s[0].resets_at_ms), (300, 61_000));
        assert_eq!((s[1].used_pct, s[1].window_min), (75.0, 10_080));
        let b = json!({"groups":{"gemini-weekly":{"remainingFraction":0.5}}});
        assert_eq!(agy_usage(&b, 0)[0].name, "gemini-weekly");
        assert!(agy_usage(&json!({"error":"signed out"}), 0).is_empty());
    }
}
