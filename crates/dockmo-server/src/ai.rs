//! AI coding sessions on this PC: reads local tool logs (only while a phone
//! shows an AI widget), keeps the live view fed by hooks, and holds hook
//! prompts until a phone answers or the wait runs out.
//!
//! Everything stays on this computer: logs are read in place and never sent
//! anywhere but the paired phones (as short summaries: project folder name,
//! model, times, token counts, and the command or question of a prompt).

use crate::state::{AppState, Shared};
use dockmo_core::ai::hooks::{self, HookEvent, HookNote, PromptDraft, PromptKind, Reply};
use dockmo_core::ai::logs::{opencode_message, ClaudeLog, CodexLog, LimitSample, UsageEvent};
use dockmo_core::ai::quota::{claude_quota, codex_quotas, reported_quotas};
use dockmo_core::ai::{Session, SessionState, Tool};
use dockmo_core::permissions::{decide, Ability, Decision};
use dockmo_core::{crypto, now_ms};
use serde::Serialize;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::oneshot;

/// Log files older than this are skipped (and the quota history ends here).
const KEEP_MS: u64 = 7 * 24 * 3_600_000;
/// Sessions shown on the phone: active in the last 12 hours.
const SHOW_MS: u64 = 12 * 3_600_000;
/// "Working" with no activity for this long is shown as idle.
const STALE_MS: u64 = 10 * 60_000;
/// Most bytes read from one file per scan; the rest comes next scan.
const READ_CAP: u64 = 32 * 1024 * 1024;
const MAX_PROMPTS: usize = 20;
pub const MAX_SESSIONS: usize = 12;

pub const TOPIC_SESSIONS: &str = "ai_sessions";
pub const TOPIC_USAGE: &str = "ai_usage";
pub const TOPIC_PROMPTS: &str = "ai_prompts";

// ---------------- folders ----------------

fn home() -> PathBuf {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default()
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

pub fn claude_dir() -> PathBuf {
    env_dir("CLAUDE_CONFIG_DIR").unwrap_or_else(|| home().join(".claude"))
}

pub fn codex_dir() -> PathBuf {
    env_dir("CODEX_HOME").unwrap_or_else(|| home().join(".codex"))
}

pub fn cursor_dir() -> PathBuf {
    home().join(".cursor")
}

/// Antigravity CLI settings folder (GEMINI_CLI_HOME replaces ~/.gemini).
pub fn antigravity_dir() -> PathBuf {
    env_dir("GEMINI_CLI_HOME")
        .unwrap_or_else(|| home().join(".gemini"))
        .join("antigravity-cli")
}

pub fn opencode_dir() -> PathBuf {
    env_dir("XDG_DATA_HOME")
        .unwrap_or_else(|| home().join(".local/share"))
        .join("opencode")
}

// ---------------- log scanner ----------------

enum Parser {
    Claude(Box<ClaudeLog>),
    Codex(Box<CodexLog>),
}

struct FileState {
    offset: u64,
    mtime_ms: u64,
    partial: Vec<u8>,
    parser: Parser,
}

#[derive(Default)]
struct OcSession {
    session: Option<Session>,
    seen: HashSet<String>,
    usage: Vec<UsageEvent>,
}

#[derive(Default)]
pub struct Scanner {
    files: HashMap<PathBuf, FileState>,
    opencode: HashMap<String, OcSession>,
    last_walk_ms: u64,
    walk_list: Vec<(PathBuf, u64)>,
}

fn mtime_ms(md: &std::fs::Metadata) -> u64 {
    md.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Files under `dir` (to `depth` levels) whose name passes `want`, modified
/// after `since`.
fn walk(
    dir: &Path,
    depth: u8,
    since: u64,
    want: &dyn Fn(&str) -> bool,
    out: &mut Vec<(PathBuf, u64)>,
) {
    let Ok(rd) = std::fs::read_dir(dir) else {
        return;
    };
    for e in rd.flatten() {
        let Ok(ft) = e.file_type() else { continue };
        if ft.is_symlink() {
            continue;
        }
        let p = e.path();
        if ft.is_dir() {
            if depth > 0 {
                walk(&p, depth - 1, since, want, out);
            }
        } else if ft.is_file() && want(&e.file_name().to_string_lossy()) {
            if let Ok(md) = e.metadata() {
                let m = mtime_ms(&md);
                if m >= since {
                    out.push((p, m));
                }
            }
        }
    }
}

impl Scanner {
    /// Reads whatever is new. Full folder walks at most every 10 s; files
    /// already known are checked every call.
    pub fn scan(&mut self, now: u64) {
        let since = now.saturating_sub(KEEP_MS);
        if now.saturating_sub(self.last_walk_ms) >= 10_000 {
            self.last_walk_ms = now;
            let mut list = Vec::new();
            let jsonl = |n: &str| n.ends_with(".jsonl");
            walk(&claude_dir().join("projects"), 2, since, &jsonl, &mut list);
            let rollout = |n: &str| n.starts_with("rollout-") && n.ends_with(".jsonl");
            walk(&codex_dir().join("sessions"), 4, since, &rollout, &mut list);
            self.walk_list = list;
            self.files.retain(|p, _| p.exists());
            self.scan_opencode(since);
        }
        let claude_root = claude_dir();
        let paths: Vec<PathBuf> = self
            .walk_list
            .iter()
            .map(|(p, _)| p.clone())
            .chain(self.files.keys().cloned())
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        for p in paths {
            let Ok(md) = std::fs::metadata(&p) else {
                continue;
            };
            let m = mtime_ms(&md);
            if m < since {
                self.files.remove(&p);
                continue;
            }
            let len = md.len();
            let stem = p
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default();
            let fs = self.files.entry(p.clone()).or_insert_with(|| FileState {
                offset: 0,
                mtime_ms: 0,
                partial: Vec::new(),
                parser: if p.starts_with(&claude_root) {
                    Parser::Claude(Box::new(ClaudeLog::new(&stem)))
                } else {
                    Parser::Codex(Box::new(CodexLog::new(&stem)))
                },
            });
            if len < fs.offset {
                // Rewritten or truncated: start over.
                fs.offset = 0;
                fs.partial.clear();
                fs.parser = match fs.parser {
                    Parser::Claude(_) => Parser::Claude(Box::new(ClaudeLog::new(&stem))),
                    Parser::Codex(_) => Parser::Codex(Box::new(CodexLog::new(&stem))),
                };
            }
            if len == fs.offset && m == fs.mtime_ms {
                continue;
            }
            fs.mtime_ms = m;
            let Ok(mut f) = std::fs::File::open(&p) else {
                continue;
            };
            if f.seek(SeekFrom::Start(fs.offset)).is_err() {
                continue;
            }
            let want = (len - fs.offset).min(READ_CAP);
            let mut buf = Vec::with_capacity(want as usize);
            if f.take(want).read_to_end(&mut buf).is_err() {
                continue;
            }
            fs.offset += buf.len() as u64;
            let mut data = std::mem::take(&mut fs.partial);
            data.extend_from_slice(&buf);
            let mut start = 0;
            for (i, b) in data.iter().enumerate() {
                if *b == b'\n' {
                    let line = String::from_utf8_lossy(&data[start..i]);
                    match &mut fs.parser {
                        Parser::Claude(c) => c.line(&line),
                        Parser::Codex(c) => c.line(&line),
                    }
                    start = i + 1;
                }
            }
            fs.partial = data[start..].to_vec();
            if fs.partial.len() > 8 * 1024 * 1024 {
                fs.partial.clear(); // a runaway line; skip it
            }
            match &mut fs.parser {
                Parser::Claude(c) => c.usage.retain(|e| e.at_ms >= since),
                Parser::Codex(c) => {
                    c.usage.retain(|e| e.at_ms >= since);
                    c.limits.retain(|e| e.at_ms >= since);
                }
            }
        }
    }

    /// OpenCode keeps one JSON file per message:
    /// storage/message/<session>/<message>.json
    fn scan_opencode(&mut self, since: u64) {
        let root = opencode_dir().join("storage").join("message");
        let Ok(rd) = std::fs::read_dir(&root) else {
            return;
        };
        for e in rd.flatten() {
            let Ok(md) = e.metadata() else { continue };
            if !md.is_dir() || mtime_ms(&md) < since {
                continue;
            }
            let sid = e.file_name().to_string_lossy().into_owned();
            let mut msgs = Vec::new();
            walk(
                &e.path(),
                0,
                since,
                &|n: &str| n.ends_with(".json"),
                &mut msgs,
            );
            msgs.sort_by_key(|(_, m)| *m);
            let oc = self.opencode.entry(sid.clone()).or_default();
            for (p, _) in msgs {
                let key = p.to_string_lossy().into_owned();
                // Assistant messages are rewritten while they stream; read
                // them again until they are complete.
                if oc.seen.contains(&key) {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&p) else {
                    continue;
                };
                if text.len() > 1024 * 1024 {
                    continue;
                }
                let ss = oc
                    .session
                    .get_or_insert_with(|| Session::new(Tool::Opencode, &sid, 0));
                let complete = text.contains("\"completed\"")
                    || text.contains("\"role\":\"user\"")
                    || text.contains("\"role\": \"user\"");
                if !complete {
                    continue;
                }
                if let Some(u) = opencode_message(ss, &text) {
                    oc.usage.push(u);
                }
                oc.seen.insert(key);
            }
        }
        self.opencode
            .retain(|_, oc| oc.session.as_ref().is_some_and(|s| s.last_ms >= since));
    }

    pub fn sessions(&self) -> Vec<Session> {
        let mut out: Vec<Session> = self
            .files
            .values()
            .map(|f| match &f.parser {
                Parser::Claude(c) => c.session.clone(),
                Parser::Codex(c) => c.session.clone(),
            })
            .chain(self.opencode.values().filter_map(|o| o.session.clone()))
            .filter(|s| s.last_ms > 0)
            .collect();
        // Claude Code writes subagent sidechains into the same session id:
        // keep the most recent entry per (tool, id).
        out.sort_by_key(|s| std::cmp::Reverse(s.last_ms));
        let mut seen = HashSet::new();
        out.retain(|s| seen.insert((s.tool, s.id.clone())));
        out
    }

    pub fn claude_usage(&self) -> (Vec<UsageEvent>, Option<u64>) {
        let mut ev = Vec::new();
        let mut reset = None;
        for f in self.files.values() {
            if let Parser::Claude(c) = &f.parser {
                ev.extend_from_slice(&c.usage);
                reset = reset.max(c.limit_reset_ms);
            }
        }
        (ev, reset)
    }

    pub fn codex_limits(&self) -> Vec<LimitSample> {
        self.files
            .values()
            .filter_map(|f| match &f.parser {
                Parser::Codex(c) => Some(c.limits.clone()),
                _ => None,
            })
            .flatten()
            .collect()
    }
}

// ---------------- hooks and prompts ----------------

struct Pending {
    id: String,
    draft: PromptDraft,
    created_ms: u64,
    expires_ms: u64,
    tx: Option<oneshot::Sender<Reply>>,
}

#[derive(Serialize)]
struct PromptView<'a> {
    id: &'a str,
    #[serde(flatten)]
    draft: &'a PromptDraft,
    created_ms: u64,
    expires_ms: u64,
}

pub struct Ai {
    pub scanner: Mutex<Scanner>,
    /// Latest hook note per (tool, session id), with its time.
    notes: Mutex<HashMap<(Tool, String), (HookNote, u64)>>,
    prompts: Mutex<Vec<Pending>>,
    /// Shared secret for `dockmo hook` (written to hook.json, private file).
    pub hook_token: String,
    /// Limit readings the tools reported through their status line, per tool.
    limits: Mutex<HashMap<Tool, Vec<LimitSample>>>,
    last_limits_save: Mutex<u64>,
}

/// Status line readings, kept across restarts (the tools only report while
/// they run).
pub const LIMITS_FILE: &str = "ai-limits.json";
/// Readings kept per tool: enough for an hour of burn rate.
const LIMIT_HISTORY_MS: u64 = 2 * 3_600_000;

impl Default for Ai {
    fn default() -> Self {
        Ai {
            scanner: Mutex::new(Scanner::default()),
            notes: Mutex::new(HashMap::new()),
            prompts: Mutex::new(Vec::new()),
            hook_token: crypto::random_token(32),
            limits: Mutex::new(HashMap::new()),
            last_limits_save: Mutex::new(0),
        }
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Ai {
    pub fn token_ok(&self, given: &str) -> bool {
        crypto::ct_eq(given.as_bytes(), self.hook_token.as_bytes())
    }

    pub fn prompts_json(&self) -> Value {
        let now = now_ms();
        let mut g = lock(&self.prompts);
        g.retain(|p| p.expires_ms > now && p.tx.as_ref().is_some_and(|t| !t.is_closed()));
        let list: Vec<Value> = g
            .iter()
            .map(|p| {
                serde_json::to_value(PromptView {
                    id: &p.id,
                    draft: &p.draft,
                    created_ms: p.created_ms,
                    expires_ms: p.expires_ms,
                })
                .unwrap_or(Value::Null)
            })
            .collect();
        json!({ "prompts": list })
    }

    /// Sends an answer to a waiting hook.
    pub fn answer(&self, id: &str, reply: Reply) -> Result<(), String> {
        let mut g = lock(&self.prompts);
        let i = g.iter().position(|p| p.id == id).ok_or("expired")?;
        let ok = matches!(
            (g[i].draft.kind, &reply),
            (_, Reply::Pass)
                | (PromptKind::Permission, Reply::Allow | Reply::Deny { .. })
                | (
                    PromptKind::Question,
                    Reply::Answers { .. } | Reply::Deny { .. }
                )
                | (PromptKind::TurnEnd, Reply::Text { .. })
        );
        if !ok {
            return Err("wrong_reply".into());
        }
        let p = g.remove(i);
        if let Some(tx) = p.tx {
            let _ = tx.send(reply);
        }
        Ok(())
    }

    fn note(&self, n: HookNote) {
        if n.session_id.is_empty() {
            return;
        }
        let mut g = lock(&self.notes);
        let now = now_ms();
        g.retain(|_, (_, at)| now - *at < SHOW_MS);
        g.insert((n.tool, n.session_id.clone()), (n, now));
    }
}

/// True if a phone that may see prompts is connected and showing them.
fn someone_listening(st: &AppState) -> bool {
    let g = st.lock();
    g.conns.iter().any(|(dev, conns)| {
        let Some(d) = g.devices.get(dev) else {
            return false;
        };
        decide(&d.grants, Ability::AiSessions) == Decision::Allow
            && decide(&d.grants, Ability::AiAnswer) != Decision::Deny
            && conns.iter().any(|c| c.topics.contains(TOPIC_PROMPTS))
    })
}

/// Handles one hook call. Returns what `dockmo hook` should print.
pub async fn handle_hook(st: Shared, tool: Tool, payload: Value) -> Option<String> {
    let (wait_s, turn_end) = {
        let g = st.lock();
        (
            g.config
                .ai_hook_wait_s
                .min(dockmo_core::config::MAX_HOOK_WAIT_S),
            g.config.ai_reply_at_turn_end,
        )
    };
    match hooks::parse(tool, &payload, turn_end) {
        HookEvent::Ignore => None,
        HookEvent::Note(n) => {
            st.ai.note(n);
            push_sessions(&st);
            None
        }
        HookEvent::Prompt(draft) => {
            // Also mark the session as waiting.
            st.ai.note(HookNote {
                tool,
                session_id: draft.session_id.clone(),
                project: draft.project.clone(),
                model: String::new(),
                state: if draft.kind == PromptKind::TurnEnd {
                    SessionState::Idle
                } else {
                    SessionState::Waiting
                },
            });
            push_sessions(&st);
            if wait_s == 0 || !someone_listening(&st) {
                return None;
            }
            let now = now_ms();
            let (tx, rx) = oneshot::channel();
            let id = crypto::random_token(9);
            let kind = draft.kind;
            {
                let mut g = lock(&st.ai.prompts);
                g.retain(|p| p.expires_ms > now);
                if g.len() >= MAX_PROMPTS {
                    return None;
                }
                g.push(Pending {
                    id: id.clone(),
                    draft,
                    created_ms: now,
                    expires_ms: now + wait_s * 1000,
                    tx: Some(tx),
                });
            }
            push_prompts(&st);
            let reply = tokio::time::timeout(Duration::from_secs(wait_s), rx).await;
            lock(&st.ai.prompts).retain(|p| p.id != id);
            push_prompts(&st);
            let reply = match reply {
                Ok(Ok(r)) => r,
                _ => return None,
            };
            tracing::info!("AI prompt answered from Dockmo: {:?} {:?}", tool, kind);
            hooks::render(tool, &payload, kind, &reply)
        }
    }
}

/// Answers a prompt (from a phone action or the PC settings page).
pub fn answer_prompt(st: &AppState, args: &Value) -> Result<Value, String> {
    let id = args
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or("id missing")?;
    let reply: Reply = serde_json::from_value(args.get("reply").cloned().unwrap_or(Value::Null))
        .map_err(|_| "bad reply")?;
    if let Reply::Text { text } = &reply {
        if text.len() > 8000 {
            return Err("too long".into());
        }
    }
    st.ai.answer(id, reply)?;
    Ok(json!({}))
}

// ---------------- topic values ----------------

pub fn sessions_value(st: &AppState) -> Value {
    let now = now_ms();
    let read_logs = st.lock().config.ai_read_logs;
    let mut list: Vec<Session> = if read_logs {
        let mut sc = lock(&st.ai.scanner);
        sc.scan(now);
        sc.sessions()
    } else {
        Vec::new()
    };
    // Hooks: newer state wins; sessions only seen through hooks (Cursor) are added.
    for ((tool, id), (n, at)) in lock(&st.ai.notes).iter() {
        match list.iter_mut().find(|s| s.tool == *tool && &s.id == id) {
            Some(s) => {
                if *at + 2000 >= s.last_ms {
                    s.state = n.state;
                    s.last_ms = s.last_ms.max(*at);
                }
            }
            None => {
                let mut s = Session::new(*tool, id, *at);
                s.project = n.project.clone();
                s.model = n.model.clone();
                s.state = n.state;
                list.push(s);
            }
        }
    }
    for s in &mut list {
        if s.state == SessionState::Working && now.saturating_sub(s.last_ms) > STALE_MS {
            s.state = SessionState::Idle;
        }
    }
    list.retain(|s| now.saturating_sub(s.last_ms) < SHOW_MS && s.state != SessionState::Ended);
    list.sort_by_key(|s| std::cmp::Reverse(s.last_ms));
    list.truncate(MAX_SESSIONS);
    json!({
        "sessions": list,
        "tools": detected_tools(),
        "read_logs": read_logs,
    })
}

// ---------------- status line limits ----------------

#[derive(Serialize, serde::Deserialize)]
struct SavedSample {
    at_ms: u64,
    name: String,
    used_pct: f64,
    window_min: u64,
    resets_at_ms: u64,
}

impl Ai {
    pub fn load_limits(&self, data_dir: &Path) {
        let Ok(text) = std::fs::read_to_string(data_dir.join(LIMITS_FILE)) else {
            return;
        };
        let saved: HashMap<String, Vec<SavedSample>> =
            serde_json::from_str(&text).unwrap_or_default();
        let mut g = lock(&self.limits);
        for (tool, list) in saved {
            let Some(t) = Tool::parse(&tool) else {
                continue;
            };
            g.insert(
                t,
                list.into_iter()
                    .take(500)
                    .map(|s| LimitSample {
                        at_ms: s.at_ms,
                        name: s.name,
                        used_pct: s.used_pct,
                        window_min: s.window_min,
                        resets_at_ms: s.resets_at_ms,
                    })
                    .collect(),
            );
        }
    }

    pub fn save_limits(&self, data_dir: &Path, force: bool) {
        let now = now_ms();
        {
            let mut last = lock(&self.last_limits_save);
            if !force && now.saturating_sub(*last) < 30_000 {
                return;
            }
            *last = now;
        }
        let g = lock(&self.limits);
        let out: HashMap<String, Vec<SavedSample>> = g
            .iter()
            .map(|(t, list)| {
                (
                    serde_json::to_value(t)
                        .ok()
                        .and_then(|v| v.as_str().map(String::from))
                        .unwrap_or_default(),
                    list.iter()
                        .map(|s| SavedSample {
                            at_ms: s.at_ms,
                            name: s.name.clone(),
                            used_pct: s.used_pct,
                            window_min: s.window_min,
                            resets_at_ms: s.resets_at_ms,
                        })
                        .collect(),
                )
            })
            .collect();
        drop(g);
        let text = serde_json::to_string(&out).unwrap_or_default();
        if let Err(e) = crate::files::write_private(&data_dir.join(LIMITS_FILE), text.as_bytes()) {
            tracing::warn!("could not save {LIMITS_FILE}: {e}");
        }
    }

    /// Adds readings; returns true if anything changed.
    pub fn add_limits(&self, tool: Tool, samples: Vec<LimitSample>, now: u64) -> bool {
        if samples.is_empty() {
            return false;
        }
        let mut g = lock(&self.limits);
        let list = g.entry(tool).or_default();
        let changed = samples.iter().any(|s| {
            !list.iter().rev().any(|o| {
                o.name == s.name
                    && o.used_pct == s.used_pct
                    && o.resets_at_ms.abs_diff(s.resets_at_ms) < 60_000
            })
        });
        // Keep one reading per window per minute.
        for s in samples {
            list.retain(|o| {
                !(o.name == s.name
                    && s.at_ms.saturating_sub(o.at_ms) < 60_000
                    && o.at_ms <= s.at_ms
                    && o.used_pct == s.used_pct)
            });
            list.push(s);
        }
        let latest: HashMap<String, u64> = list.iter().fold(HashMap::new(), |mut m, s| {
            let e = m.entry(s.name.clone()).or_insert(0);
            *e = (*e).max(s.at_ms);
            m
        });
        // Drop old readings, but always keep each window's latest one.
        list.retain(|s| {
            now.saturating_sub(s.at_ms) < LIMIT_HISTORY_MS || latest.get(&s.name) == Some(&s.at_ms)
        });
        if list.len() > 500 {
            let cut = list.len() - 500;
            list.drain(..cut);
        }
        changed
    }

    /// Live readings for a tool (not yet reset).
    pub fn samples(&self, tool: Tool, now: u64) -> Vec<LimitSample> {
        lock(&self.limits)
            .get(&tool)
            .map(|l| {
                l.iter()
                    .filter(|s| s.resets_at_ms == 0 || s.resets_at_ms > now)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Real quotas for a tool, if it reported any that haven't reset yet.
    pub fn reported(&self, tool: Tool, now: u64) -> Vec<dockmo_core::ai::quota::Quota> {
        let g = lock(&self.limits);
        let Some(list) = g.get(&tool) else {
            return Vec::new();
        };
        // Windows that reset with no newer reading are gone (the tool drops them too).
        let live: Vec<LimitSample> = list
            .iter()
            .filter(|s| s.resets_at_ms == 0 || s.resets_at_ms > now)
            .cloned()
            .collect();
        reported_quotas(tool, &live, now)
    }
}

/// Handles `dockmo statusline <tool>`: real limits plus a session touch.
pub fn handle_statusline(st: &Shared, tool: Tool, payload: &Value) {
    let now = now_ms();
    let samples = dockmo_core::ai::limits::parse(tool, payload, now);
    if let Some((id, project, model, state)) = dockmo_core::ai::limits::session(tool, payload) {
        if tool == Tool::Antigravity {
            st.ai.note(HookNote {
                tool,
                session_id: id,
                project,
                model,
                state,
            });
        }
    }
    let changed = st.ai.add_limits(tool, samples, now);
    st.ai.save_limits(&st.data_dir, changed);
    if changed {
        push_usage(st);
    }
    if tool == Tool::Antigravity {
        push_sessions(st);
    }
}

/// Recomputes usage for phones showing it (off the async thread).
pub fn push_usage(st: &Shared) {
    {
        let st2 = st.clone();
        // Publish even with nobody watching: it refreshes the cached value a
        // phone gets the moment it shows a usage widget again.
        tokio::task::spawn_blocking(move || {
            let v = usage_value(&st2);
            push(&st2, TOPIC_USAGE, v);
        });
    }
}

pub fn detected_tools() -> Vec<Tool> {
    let mut t = Vec::new();
    if claude_dir().is_dir() {
        t.push(Tool::Claude);
    }
    if codex_dir().is_dir() {
        t.push(Tool::Codex);
    }
    if cursor_dir().is_dir() {
        t.push(Tool::Cursor);
    }
    if opencode_dir().is_dir() {
        t.push(Tool::Opencode);
    }
    if antigravity_dir().is_dir() {
        t.push(Tool::Antigravity);
    }
    t
}

pub fn usage_value(st: &AppState) -> Value {
    let now = now_ms();
    let (read_logs, limit) = {
        let g = st.lock();
        (g.config.ai_read_logs, g.config.ai_claude_limit_tokens)
    };
    // Real numbers first: what Claude Code reported through its status line.
    let mut quotas = st.ai.reported(Tool::Claude, now);
    let claude_real = !quotas.is_empty();
    if read_logs {
        let mut sc = lock(&st.ai.scanner);
        sc.scan(now);
        if !claude_real && claude_dir().is_dir() {
            let (ev, reset) = sc.claude_usage();
            if let Some(q) = claude_quota(&ev, now, limit, reset) {
                quotas.push(q);
            }
        }
        let mut cx = sc.codex_limits();
        cx.extend(st.ai.samples(Tool::Codex, now));
        quotas.extend(codex_quotas(&cx, now));
    } else {
        // Codex readings from its CLI (opt-in) still count without log reading.
        quotas.extend(codex_quotas(&st.ai.samples(Tool::Codex, now), now));
    }
    quotas.extend(st.ai.reported(Tool::Antigravity, now));
    json!({ "quotas": quotas, "read_logs": read_logs })
}

fn push(st: &AppState, topic: &str, value: Value) {
    crate::widgets::publish(st, vec![(topic.to_string(), value)]);
}

pub fn push_prompts(st: &AppState) {
    push(st, TOPIC_PROMPTS, st.ai.prompts_json());
}

fn push_sessions(st: &Shared) {
    // Sessions need a file scan: do it off the async thread.
    let st2 = st.clone();
    tokio::task::spawn_blocking(move || {
        let wanted = st2
            .lock()
            .conns
            .values()
            .flatten()
            .any(|c| c.topics.contains(TOPIC_SESSIONS));
        if wanted {
            let v = sessions_value(&st2);
            push(&st2, TOPIC_SESSIONS, v);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answer_checks_kind() {
        let ai = Ai::default();
        let (tx, mut rx) = oneshot::channel();
        lock(&ai.prompts).push(Pending {
            id: "p1".into(),
            draft: PromptDraft {
                tool: Tool::Claude,
                kind: PromptKind::Permission,
                session_id: "s".into(),
                project: "x".into(),
                title: "Bash".into(),
                detail: "ls".into(),
                questions: vec![],
            },
            created_ms: now_ms(),
            expires_ms: now_ms() + 60_000,
            tx: Some(tx),
        });
        assert_eq!(ai.prompts_json()["prompts"][0]["title"], "Bash");
        assert!(ai.answer("p1", Reply::Text { text: "hi".into() }).is_err());
        assert!(ai.answer("nope", Reply::Allow).is_err());
        ai.answer("p1", Reply::Allow).unwrap();
        assert_eq!(rx.try_recv().unwrap(), Reply::Allow);
        assert!(ai.answer("p1", Reply::Allow).is_err());
        assert!(!ai.token_ok("wrong"));
        assert!(ai.token_ok(&ai.hook_token.clone()));
    }
}
