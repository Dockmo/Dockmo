//! Opt-in: refresh usage limits by running each tool's own CLI, without
//! sending any prompt (no model use, no tokens).
//!
//! - Codex: `codex app-server` (its official JSON-RPC over stdio), method
//!   `account/rateLimits/read`.
//! - Antigravity: `agy usage --json` (documented from agy v1.5.22).
//!
//! Claude Code has no command that reports limits without a model reply, so
//! it is not run. Reads happen only while a phone shows a usage widget, at
//! most every few minutes. The CLIs contact their own provider with the
//! user's own sign-in; Dockmo never reads or stores those credentials.

use crate::ai::{push_usage, TOPIC_USAGE};
use crate::state::Shared;
use dockmo_core::ai::{limits, Tool};
use dockmo_core::now_ms;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const MAX_OUTPUT: usize = 1024 * 1024;

/// Last read per tool: (time, "ok" or the error), for the settings page.
#[derive(Default)]
pub struct CliStatus(Mutex<HashMap<Tool, (u64, String)>>);

impl CliStatus {
    pub fn json(&self) -> Value {
        let g = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let mut m = serde_json::Map::new();
        for (t, (at, msg)) in g.iter() {
            m.insert(
                serde_json::to_value(t)
                    .ok()
                    .and_then(|v| v.as_str().map(String::from))
                    .unwrap_or_default(),
                json!({ "at": at, "result": msg }),
            );
        }
        Value::Object(m)
    }

    fn set(&self, t: Tool, msg: String) {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(t, (now_ms(), msg));
    }
}

fn exe_names(base: &str) -> Vec<String> {
    if cfg!(windows) {
        vec![format!("{base}.exe"), format!("{base}.cmd"), base.into()]
    } else {
        vec![base.into()]
    }
}

/// Finds a CLI on PATH or in the usual install folders (apps started from a
/// desktop often get a short PATH).
pub fn find_exe(base: &str, env_override: &str) -> Option<PathBuf> {
    if let Some(p) = std::env::var_os(env_override).map(PathBuf::from) {
        return p.is_file().then_some(p);
    }
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .unwrap_or_default();
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    for d in [
        ".local/bin",
        ".npm-global/bin",
        ".bun/bin",
        ".cargo/bin",
        ".volta/bin",
        "AppData/Roaming/npm",
    ] {
        dirs.push(home.join(d));
    }
    for d in ["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"] {
        dirs.push(PathBuf::from(d));
    }
    dirs.iter()
        .flat_map(|d| exe_names(base).into_iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
}

fn private_cwd() -> PathBuf {
    let d = std::env::temp_dir().join("dockmo-cli");
    let _ = std::fs::create_dir_all(&d);
    d
}

fn kill(mut c: Child) {
    let _ = c.kill();
    let _ = c.wait();
}

/// `codex app-server`: initialize, then `account/rateLimits/read`.
pub fn codex_read(exe: &PathBuf, timeout: Duration) -> Result<Value, String> {
    let mut child = Command::new(exe)
        .arg("app-server")
        .current_dir(private_cwd())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not start codex: {e}"))?;
    let mut stdin = child.stdin.take().ok_or("no stdin")?;
    let stdout = child.stdout.take().ok_or("no stdout")?;
    let msgs = [
        json!({"id": 1, "method": "initialize", "params": {
            "clientInfo": {"name": "dockmo", "title": "Dockmo", "version": env!("CARGO_PKG_VERSION")}}}),
        json!({"method": "initialized"}),
        json!({"id": 2, "method": "account/rateLimits/read"}),
    ];
    for m in msgs {
        if writeln!(stdin, "{m}").is_err() {
            kill(child);
            return Err("codex closed its input".into());
        }
    }
    let _ = stdin.flush();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut total = 0usize;
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            total += line.len();
            if total > MAX_OUTPUT {
                break;
            }
            if let Ok(v) = serde_json::from_str::<Value>(&line) {
                if v.get("id") == Some(&json!(2)) {
                    let _ = tx.send(v);
                    break;
                }
            }
        }
    });
    let r = rx.recv_timeout(timeout);
    drop(stdin);
    kill(child);
    let v = r.map_err(|_| "codex did not answer in time".to_string())?;
    if let Some(e) = v.get("error") {
        let msg = e.get("message").and_then(|m| m.as_str()).unwrap_or("error");
        return Err(format!("codex: {}", dockmo_core::ai::clip(msg, 120)));
    }
    v.get("result")
        .cloned()
        .ok_or_else(|| "codex: no result".into())
}

/// `agy usage --json`, with auto-update off and no input.
pub fn agy_read(exe: &PathBuf, timeout: Duration) -> Result<Value, String> {
    let mut child = Command::new(exe)
        .args(["usage", "--json"])
        .current_dir(private_cwd())
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not start agy: {e}"))?;
    let mut stdout = child.stdout.take().ok_or("no stdout")?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = (&mut stdout).take(MAX_OUTPUT as u64).read_to_end(&mut buf);
        buf
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() < timeout => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                kill(child);
                return Err("agy did not finish in time".into());
            }
        }
    }
    let out = reader.join().unwrap_or_default();
    serde_json::from_slice(&out)
        .map_err(|_| "agy: no JSON (update agy to 1.5.22+, sign in by running agy once)".into())
}

/// Reads one tool's limits through its CLI.
pub fn read_tool(tool: Tool) -> Result<Vec<dockmo_core::ai::logs::LimitSample>, String> {
    let now = now_ms();
    match tool {
        Tool::Codex => {
            let exe = find_exe("codex", "DOCKMO_CODEX_PATH").ok_or("codex not found")?;
            let r = codex_read(&exe, Duration::from_secs(30))?;
            Ok(limits::codex_rate_limits(&r, now))
        }
        Tool::Antigravity => {
            let exe = find_exe("agy", "ANTIGRAVITY_CLI_PATH").ok_or("agy not found")?;
            let r = agy_read(&exe, Duration::from_secs(90))?;
            Ok(limits::agy_usage(&r, now))
        }
        _ => Err("no CLI read for this tool".into()),
    }
}

pub const CLI_TOOLS: [Tool; 2] = [Tool::Codex, Tool::Antigravity];

/// Every 30 s: if enabled and a phone shows usage, read tools whose last
/// read is older than the interval.
pub async fn refresher(st: Shared) {
    let mut last: HashMap<Tool, u64> = HashMap::new();
    loop {
        tokio::time::sleep(Duration::from_secs(30)).await;
        let (on, every_min) = {
            let g = st.lock();
            (g.config.ai_cli_refresh, g.config.ai_cli_refresh_min.max(2))
        };
        if !on {
            continue;
        }
        let wanted = st
            .lock()
            .conns
            .values()
            .flatten()
            .any(|c| c.topics.contains(TOPIC_USAGE));
        if !wanted {
            continue;
        }
        let now = now_ms();
        for tool in CLI_TOOLS {
            if now.saturating_sub(*last.get(&tool).unwrap_or(&0)) < every_min * 60_000 {
                continue;
            }
            last.insert(tool, now);
            refresh_one(&st, tool).await;
        }
    }
}

/// Runs one CLI read now and publishes the result.
pub async fn refresh_one(st: &Shared, tool: Tool) {
    let r = tokio::task::spawn_blocking(move || read_tool(tool))
        .await
        .unwrap_or_else(|e| Err(e.to_string()));
    match r {
        Ok(samples) => {
            let n = samples.len();
            let changed = st.ai.add_limits(tool, samples, now_ms());
            st.ai.save_limits(&st.data_dir, changed);
            st.ai_cli.set(
                tool,
                if n == 0 {
                    "no limits reported".into()
                } else {
                    "ok".into()
                },
            );
            if changed {
                push_usage(st);
            }
        }
        Err(e) => {
            tracing::debug!("{} CLI read: {e}", tool.label());
            st.ai_cli.set(tool, e);
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    fn script(dir: &std::path::Path, name: &str, body: &str) -> PathBuf {
        let p = dir.join(name);
        std::fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    /// Another test thread can fork while a script's write handle is still
    /// open, which makes exec fail with "Text file busy" for a moment. Retry.
    fn retry<T>(f: impl Fn() -> Result<T, String>) -> Result<T, String> {
        for _ in 0..20 {
            match f() {
                Err(e) if e.contains("Text file busy") => {
                    std::thread::sleep(Duration::from_millis(50))
                }
                r => return r,
            }
        }
        f()
    }

    #[test]
    fn fake_codex_app_server() {
        let d = tempfile::tempdir().unwrap();
        // Answers initialize, then the rate-limit read; ignores the notification.
        let exe = script(
            d.path(),
            "codex",
            r#"read a; echo '{"id":1,"result":{"userAgent":"x"}}'; read b; read c
echo '{"method":"account/updated","params":{}}'
echo '{"id":2,"result":{"rateLimits":{"primary":{"usedPercent":33,"windowDurationMins":300,"resetsAt":1797830000},"secondary":null}}}'
sleep 5"#,
        );
        let r = retry(|| codex_read(&exe, Duration::from_secs(5))).unwrap();
        let s = limits::codex_rate_limits(&r, 0);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].used_pct, 33.0);
        let slow = script(d.path(), "slow", "sleep 5");
        assert!(retry(|| codex_read(&slow, Duration::from_millis(300))).is_err());
    }

    #[test]
    fn fake_agy() {
        let d = tempfile::tempdir().unwrap();
        let exe = script(
            d.path(),
            "agy",
            r#"[ "$1 $2" = "usage --json" ] || exit 1; [ "$AGY_CLI_DISABLE_AUTO_UPDATE" = "true" ] || exit 1
echo '{"groups":[{"name":"gemini-weekly","remaining_fraction":0.4,"reset_in_seconds":100}]}'"#,
        );
        let r = retry(|| agy_read(&exe, Duration::from_secs(5))).unwrap();
        assert_eq!(limits::agy_usage(&r, 0)[0].used_pct, 60.0);
        let bad = script(d.path(), "bad", "echo signed out");
        assert!(retry(|| agy_read(&bad, Duration::from_secs(5))).is_err());
    }
}
