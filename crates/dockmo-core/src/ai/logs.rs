//! Line-by-line parsers for local AI tool logs. The helper tails each file
//! and feeds new lines in; each parser keeps its own running state.
//!
//! - Claude Code: `~/.claude/projects/<folder>/<session>.jsonl`
//! - Codex: `~/.codex/sessions/YYYY/MM/DD/rollout-*.jsonl`
//! - OpenCode: `~/.local/share/opencode/storage/message/<session>/<msg>.json`
//!
//! The formats are not documented contracts, so every field is optional and
//! unknown lines are skipped.

use super::{clip, parse_time_ms, project_name, Session, SessionState, Tokens, Tool};
use serde_json::Value;
use std::collections::HashSet;

/// Tokens used at one moment, for usage windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UsageEvent {
    pub at_ms: u64,
    pub tokens: u64,
}

/// A rate-limit reading written by the tool itself (Codex does this).
#[derive(Clone, Debug, PartialEq)]
pub struct LimitSample {
    pub at_ms: u64,
    /// Window id: "primary"/"secondary" (Codex), "5h"/"weekly" (Claude),
    /// or the tool's own bucket id (Antigravity).
    pub name: String,
    pub used_pct: f64,
    pub window_min: u64,
    pub resets_at_ms: u64,
}

fn s<'a>(v: &'a Value, path: &[&str]) -> Option<&'a str> {
    let mut cur = v;
    for p in path {
        cur = cur.get(p)?;
    }
    cur.as_str()
}

fn n(v: &Value, path: &[&str]) -> u64 {
    let mut cur = v;
    for p in path {
        match cur.get(p) {
            Some(x) => cur = x,
            None => return 0,
        }
    }
    cur.as_u64()
        .or_else(|| cur.as_f64().map(|f| f.max(0.0) as u64))
        .unwrap_or(0)
}

// ---------------- Claude Code ----------------

pub struct ClaudeLog {
    pub session: Session,
    seen: HashSet<String>,
    pub usage: Vec<UsageEvent>,
    /// Reset time from a "usage limit reached|<epoch>" message, if any.
    pub limit_reset_ms: Option<u64>,
}

impl ClaudeLog {
    pub fn new(file_stem: &str) -> Self {
        ClaudeLog {
            session: Session::new(Tool::Claude, file_stem, 0),
            seen: HashSet::new(),
            usage: Vec::new(),
            limit_reset_ms: None,
        }
    }

    pub fn line(&mut self, line: &str) {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let at = s(&v, &["timestamp"]).and_then(parse_time_ms).unwrap_or(0);
        if let Some(id) = s(&v, &["sessionId"]) {
            if self.session.id != id && !id.is_empty() {
                self.session.id = clip(id, 80);
            }
        }
        if let Some(cwd) = s(&v, &["cwd"]) {
            self.session.project = project_name(cwd);
        }
        let ss = &mut self.session;
        match s(&v, &["type"]) {
            Some("user") => {
                ss.touch(at);
                let content = v.pointer("/message/content");
                let is_prompt = match content {
                    Some(Value::String(_)) => true,
                    Some(Value::Array(a)) => a
                        .iter()
                        .any(|p| p.get("type").and_then(|t| t.as_str()) == Some("text")),
                    _ => false,
                };
                let meta = v.get("isMeta").and_then(|b| b.as_bool()) == Some(true);
                if is_prompt && !meta {
                    ss.turns += 1;
                }
                ss.state = SessionState::Working;
            }
            Some("assistant") => {
                ss.touch(at);
                let msg = v.get("message").unwrap_or(&Value::Null);
                if let Some(m) = s(msg, &["model"]) {
                    if !m.starts_with('<') {
                        ss.model = clip(m, 60);
                    }
                }
                let id = s(msg, &["id"]).unwrap_or("");
                let fresh = id.is_empty() || self.seen.insert(id.to_string());
                if fresh {
                    if let Some(u) = msg.get("usage") {
                        let t = Tokens {
                            input: n(u, &["input_tokens"]),
                            output: n(u, &["output_tokens"]),
                            cache_read: n(u, &["cache_read_input_tokens"]),
                            cache_write: n(u, &["cache_creation_input_tokens"]),
                        };
                        ss.tokens.add(&t);
                        ss.context_tokens = t.input + t.cache_read + t.cache_write;
                        if at > 0 && t.billable() > 0 {
                            self.usage.push(UsageEvent {
                                at_ms: at,
                                tokens: t.billable(),
                            });
                        }
                    }
                }
                ss.state = match s(msg, &["stop_reason"]) {
                    Some("end_turn") | Some("stop_sequence") => SessionState::Idle,
                    _ => SessionState::Working,
                };
                // "Claude AI usage limit reached|1735689600"
                if let Some(Value::Array(parts)) = msg.get("content") {
                    for p in parts {
                        if let Some(text) = p.get("text").and_then(|t| t.as_str()) {
                            if let Some(ms) = limit_reset(text) {
                                self.limit_reset_ms = Some(ms);
                            }
                        }
                    }
                }
            }
            Some("summary") | Some("system") | None | Some(_) => {}
        }
    }
}

fn limit_reset(text: &str) -> Option<u64> {
    if !text.to_ascii_lowercase().contains("limit reached") {
        return None;
    }
    let (_, tail) = text.rsplit_once('|')?;
    let secs: u64 = tail.trim().parse().ok()?;
    (secs > 1_500_000_000).then_some(secs * 1000)
}

// ---------------- Codex ----------------

pub struct CodexLog {
    pub session: Session,
    pub usage: Vec<UsageEvent>,
    pub limits: Vec<LimitSample>,
}

impl CodexLog {
    pub fn new(file_stem: &str) -> Self {
        CodexLog {
            session: Session::new(Tool::Codex, file_stem, 0),
            usage: Vec::new(),
            limits: Vec::new(),
        }
    }

    pub fn line(&mut self, line: &str) {
        let Ok(v) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let at = s(&v, &["timestamp"]).and_then(parse_time_ms).unwrap_or(0);
        let p = v.get("payload").unwrap_or(&Value::Null);
        let ss = &mut self.session;
        ss.touch(at);
        match s(&v, &["type"]) {
            Some("session_meta") => {
                if let Some(id) = s(p, &["id"]) {
                    ss.id = clip(id, 80);
                }
                if let Some(cwd) = s(p, &["cwd"]) {
                    ss.project = project_name(cwd);
                }
            }
            Some("turn_context") => {
                if let Some(m) = s(p, &["model"]) {
                    ss.model = clip(m, 60);
                }
                if let Some(cwd) = s(p, &["cwd"]) {
                    ss.project = project_name(cwd);
                }
            }
            Some("event_msg") => match s(p, &["type"]) {
                Some("user_message") => {
                    ss.turns += 1;
                    ss.state = SessionState::Working;
                }
                Some("task_started") => ss.state = SessionState::Working,
                Some("task_complete") | Some("turn_aborted") => ss.state = SessionState::Idle,
                Some("token_count") => {
                    if let Some(info) = p.get("info").filter(|i| !i.is_null()) {
                        let tot = info.get("total_token_usage").unwrap_or(&Value::Null);
                        let cached = n(tot, &["cached_input_tokens"]);
                        ss.tokens = Tokens {
                            input: n(tot, &["input_tokens"]).saturating_sub(cached),
                            output: n(tot, &["output_tokens"]),
                            cache_read: cached,
                            cache_write: 0,
                        };
                        let last = info.get("last_token_usage").unwrap_or(&Value::Null);
                        ss.context_tokens = n(last, &["input_tokens"]);
                        let billable = n(last, &["input_tokens"])
                            .saturating_sub(n(last, &["cached_input_tokens"]))
                            + n(last, &["output_tokens"]);
                        if at > 0 && billable > 0 {
                            self.usage.push(UsageEvent {
                                at_ms: at,
                                tokens: billable,
                            });
                        }
                    }
                    if let Some(rl) = p.get("rate_limits") {
                        for name in ["primary", "secondary"] {
                            if let Some(w) = rl.get(name).filter(|w| !w.is_null()) {
                                let pct = w.get("used_percent").and_then(|x| x.as_f64());
                                let Some(pct) = pct else { continue };
                                let resets = if n(w, &["resets_at"]) > 0 {
                                    n(w, &["resets_at"]) * 1000
                                } else {
                                    at + n(w, &["resets_in_seconds"]) * 1000
                                };
                                self.limits.push(LimitSample {
                                    at_ms: at,
                                    name: name.to_string(),
                                    used_pct: pct.clamp(0.0, 100.0),
                                    window_min: n(w, &["window_minutes"]),
                                    resets_at_ms: resets,
                                });
                            }
                        }
                        // Keep only recent readings per file.
                        if self.limits.len() > 400 {
                            self.limits.drain(..200);
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}

// ---------------- OpenCode ----------------

/// Folds one OpenCode message file into its session.
pub fn opencode_message(session: &mut Session, msg: &str) -> Option<UsageEvent> {
    let v: Value = serde_json::from_str(msg).ok()?;
    let created = n(&v, &["time", "created"]);
    session.touch(created);
    match s(&v, &["role"]) {
        Some("user") => {
            session.turns += 1;
            session.state = SessionState::Working;
            None
        }
        Some("assistant") => {
            if let Some(m) = s(&v, &["modelID"]) {
                session.model = clip(m, 60);
            }
            if let Some(p) = s(&v, &["path", "cwd"]) {
                session.project = project_name(p);
            }
            let done = n(&v, &["time", "completed"]);
            session.touch(done);
            session.state = if done > 0 {
                SessionState::Idle
            } else {
                SessionState::Working
            };
            let t = Tokens {
                input: n(&v, &["tokens", "input"]),
                output: n(&v, &["tokens", "output"]) + n(&v, &["tokens", "reasoning"]),
                cache_read: n(&v, &["tokens", "cache", "read"]),
                cache_write: n(&v, &["tokens", "cache", "write"]),
            };
            session.tokens.add(&t);
            if t.total() > 0 {
                session.context_tokens = t.input + t.cache_read + t.cache_write;
            }
            (t.billable() > 0 && created > 0).then_some(UsageEvent {
                at_ms: done.max(created),
                tokens: t.billable(),
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_lines() {
        let mut c = ClaudeLog::new("abc");
        c.line(r#"{"type":"user","timestamp":"2026-12-21T01:00:00Z","sessionId":"s1","cwd":"/x/Dockmo","message":{"role":"user","content":"fix the bug"}}"#);
        let a = r#"{"type":"assistant","timestamp":"2026-12-21T01:00:05Z","message":{"id":"m1","model":"claude-opus-5-5","stop_reason":"tool_use","usage":{"input_tokens":10,"output_tokens":20,"cache_read_input_tokens":1000,"cache_creation_input_tokens":5}}}"#;
        c.line(a);
        c.line(a); // streaming duplicate, counted once
        c.line(r#"{"type":"user","timestamp":"2026-12-21T01:00:06Z","message":{"content":[{"type":"tool_result","content":"ok"}]}}"#);
        c.line(r#"{"type":"assistant","timestamp":"2026-12-21T01:00:09Z","message":{"id":"m2","model":"claude-opus-5-5","stop_reason":"end_turn","usage":{"input_tokens":1,"output_tokens":2},"content":[{"type":"text","text":"done"}]}}"#);
        c.line("not json");
        let ss = &c.session;
        assert_eq!(ss.id, "s1");
        assert_eq!(ss.project, "Dockmo");
        assert_eq!(ss.model, "claude-opus-5-5");
        assert_eq!(ss.turns, 1);
        assert_eq!(ss.tokens.output, 22);
        assert_eq!(ss.tokens.cache_read, 1000);
        assert_eq!(ss.state, SessionState::Idle);
        assert_eq!(ss.last_ms - ss.started_ms, 9000);
        assert_eq!(c.usage.len(), 2);
        assert_eq!(c.usage[0].tokens, 35);
    }

    #[test]
    fn claude_limit_message() {
        assert_eq!(
            limit_reset("Claude AI usage limit reached|1797830000"),
            Some(1_797_830_000_000)
        );
        assert_eq!(limit_reset("hello|1797830000"), None);
    }

    #[test]
    fn codex_lines() {
        let mut c = CodexLog::new("rollout-x");
        c.line(r#"{"timestamp":"2026-12-21T01:00:00Z","type":"session_meta","payload":{"id":"cx1","cwd":"/w/app"}}"#);
        c.line(r#"{"timestamp":"2026-12-21T01:00:01Z","type":"turn_context","payload":{"model":"gpt-5.5-codex"}}"#);
        c.line(r#"{"timestamp":"2026-12-21T01:00:01Z","type":"event_msg","payload":{"type":"user_message","message":"hi"}}"#);
        c.line(r#"{"timestamp":"2026-12-21T01:00:10Z","type":"event_msg","payload":{"type":"token_count","info":{"total_token_usage":{"input_tokens":500,"cached_input_tokens":300,"output_tokens":40},"last_token_usage":{"input_tokens":500,"cached_input_tokens":300,"output_tokens":40}},"rate_limits":{"primary":{"used_percent":12.5,"window_minutes":300,"resets_in_seconds":600},"secondary":{"used_percent":40.0,"window_minutes":10080,"resets_at":1797900000}}}}"#);
        c.line(r#"{"timestamp":"2026-12-21T01:00:12Z","type":"event_msg","payload":{"type":"task_complete"}}"#);
        assert_eq!(c.session.id, "cx1");
        assert_eq!(c.session.project, "app");
        assert_eq!(c.session.model, "gpt-5.5-codex");
        assert_eq!(c.session.tokens.input, 200);
        assert_eq!(c.session.tokens.cache_read, 300);
        assert_eq!(c.session.state, SessionState::Idle);
        assert_eq!(c.usage[0].tokens, 240);
        assert_eq!(c.limits.len(), 2);
        let at = parse_time_ms("2026-12-21T01:00:10Z").unwrap();
        assert_eq!(c.limits[0].resets_at_ms, at + 600_000);
        assert_eq!(c.limits[1].resets_at_ms, 1_797_900_000_000);
    }

    #[test]
    fn opencode_messages() {
        let mut ss = Session::new(Tool::Opencode, "ses_1", 0);
        opencode_message(&mut ss, r#"{"role":"user","time":{"created":1000}}"#);
        let u = opencode_message(
            &mut ss,
            r#"{"role":"assistant","modelID":"qwen3-coder","path":{"cwd":"/p/site"},"time":{"created":2000,"completed":5000},"tokens":{"input":10,"output":5,"reasoning":1,"cache":{"read":7,"write":0}}}"#,
        );
        assert_eq!(
            u,
            Some(UsageEvent {
                at_ms: 5000,
                tokens: 16
            })
        );
        assert_eq!(ss.project, "site");
        assert_eq!(ss.state, SessionState::Idle);
        assert_eq!(ss.turns, 1);
        assert_eq!(ss.last_ms, 5000);
    }
}
