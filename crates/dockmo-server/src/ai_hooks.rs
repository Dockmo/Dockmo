//! Adds or removes Dockmo's hook in each AI tool's own config file, only when
//! the user presses the button on the settings page. Before the first change
//! the original file is copied to `<file>.dockmo-backup`. Files that aren't
//! valid JSON are left alone.

use crate::ai::{antigravity_dir, claude_dir, codex_dir, cursor_dir};
use dockmo_core::ai::Tool;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// Marker that identifies our entries: "<exe>" hook <tool>
fn marker(tool: Tool) -> String {
    format!(" hook {}", tool_arg(tool))
}

fn tool_arg(tool: Tool) -> &'static str {
    match tool {
        Tool::Claude => "claude",
        Tool::Codex => "codex",
        Tool::Cursor => "cursor",
        Tool::Opencode => "opencode",
        Tool::Antigravity => "antigravity",
    }
}

pub fn command_line(exe: &Path, tool: Tool) -> String {
    format!("\"{}\" hook {}", exe.display(), tool_arg(tool))
}

pub fn config_path(tool: Tool) -> Option<PathBuf> {
    match tool {
        Tool::Claude => Some(claude_dir().join("settings.json")),
        Tool::Codex => Some(codex_dir().join("hooks.json")),
        Tool::Cursor => Some(cursor_dir().join("hooks.json")),
        Tool::Opencode | Tool::Antigravity => None,
    }
}

/// Events we register, and whether each one may wait for the phone.
fn events(tool: Tool) -> &'static [(&'static str, bool)] {
    match tool {
        Tool::Claude => &[
            ("PermissionRequest", true),
            ("Stop", true),
            ("Notification", false),
            ("UserPromptSubmit", false),
            ("SessionStart", false),
            ("SessionEnd", false),
        ],
        Tool::Codex => &[
            ("PermissionRequest", true),
            ("Stop", true),
            ("UserPromptSubmit", false),
            ("SessionStart", false),
        ],
        Tool::Cursor => &[
            ("beforeShellExecution", true),
            ("beforeMCPExecution", true),
            ("beforeSubmitPrompt", false),
            ("stop", false),
        ],
        Tool::Opencode | Tool::Antigravity => &[],
    }
}

fn is_ours(entry: &Value, tool: Tool) -> bool {
    let m = marker(tool);
    let cmd_has = |v: &Value| {
        v.get("command")
            .and_then(|c| c.as_str())
            .is_some_and(|c| c.contains(&m) && c.to_ascii_lowercase().contains("dockmo"))
    };
    cmd_has(entry)
        || entry
            .get("hooks")
            .and_then(|h| h.as_array())
            .is_some_and(|hs| hs.iter().any(cmd_has))
}

/// Removes our entries from a parsed config (pure; tested).
pub fn remove_from(doc: &mut Value, tool: Tool) {
    let Some(hooks) = doc.get_mut("hooks").and_then(|h| h.as_object_mut()) else {
        return;
    };
    for (_, list) in hooks.iter_mut() {
        if let Some(a) = list.as_array_mut() {
            a.retain(|e| !is_ours(e, tool));
        }
    }
    hooks.retain(|_, list| list.as_array().is_none_or(|a| !a.is_empty()));
}

/// Adds our entries to a parsed config (pure; tested). Replaces old ones.
pub fn add_to(doc: &mut Value, tool: Tool, command: &str, wait_s: u64) -> Result<(), String> {
    if !doc.is_object() {
        return Err("not a JSON object".into());
    }
    remove_from(doc, tool);
    if tool == Tool::Cursor && doc.get("version").is_none() {
        doc["version"] = json!(1);
    }
    if !doc.get("hooks").is_some_and(|h| h.is_object()) {
        doc["hooks"] = Value::Object(Map::new());
    }
    let hooks = doc["hooks"]
        .as_object_mut()
        .ok_or("hooks is not an object")?;
    for (ev, waits) in events(tool) {
        let timeout = if *waits { wait_s + 15 } else { 10 };
        let entry = match tool {
            Tool::Cursor => json!({ "command": command, "timeout": timeout }),
            _ => json!({
                "matcher": "",
                "hooks": [{ "type": "command", "command": command, "timeout": timeout }]
            }),
        };
        let list = hooks.entry(ev.to_string()).or_insert_with(|| json!([]));
        match list.as_array_mut() {
            Some(a) => a.push(entry),
            None => return Err(format!("hooks.{ev} is not a list")),
        }
    }
    Ok(())
}

pub fn installed(tool: Tool) -> bool {
    let Some(p) = config_path(tool) else {
        return false;
    };
    std::fs::read_to_string(p)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .and_then(|d| d.get("hooks").cloned())
        .and_then(|h| h.as_object().cloned())
        .is_some_and(|h| {
            h.values()
                .filter_map(|l| l.as_array())
                .flatten()
                .any(|e| is_ours(e, tool))
        })
}

/// Installs (or with `install = false` removes) the hook for a tool.
pub fn set(tool: Tool, install: bool, wait_s: u64) -> Result<(), String> {
    let path = config_path(tool).ok_or("this tool has no hooks")?;
    let dir = path.parent().ok_or("bad path")?;
    if !dir.is_dir() {
        return Err(format!("{} is not installed here", tool.label()));
    }
    edit_json(&path, |doc| {
        if install {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            add_to(doc, tool, &command_line(&exe, tool), wait_s)
        } else {
            remove_from(doc, tool);
            Ok(())
        }
    })?;
    tracing::info!(
        "{} hook {} in {}",
        tool.label(),
        if install { "installed" } else { "removed" },
        path.display()
    );
    Ok(())
}

/// Reads a JSON config, changes it, and writes it back: keeps symlinks and
/// permissions, saves `<file>.dockmo-backup` before the first change, and
/// leaves files that aren't valid JSON alone.
fn edit_json(
    path: &Path,
    change: impl FnOnce(&mut Value) -> Result<(), String>,
) -> Result<(), String> {
    let path = path.to_path_buf();
    // Write through a symlink (dotfile setups) instead of replacing it.
    let path = std::fs::canonicalize(&path).unwrap_or(path);
    let perms = std::fs::metadata(&path).ok().map(|m| m.permissions());
    let existing = std::fs::read_to_string(&path).ok();
    let mut doc: Value = match &existing {
        Some(s) if !s.trim().is_empty() => serde_json::from_str(s)
            .map_err(|_| format!("{} is not valid JSON; left unchanged", path.display()))?,
        _ => json!({}),
    };
    change(&mut doc)?;
    if let Some(orig) = &existing {
        let backup = path.with_extension("json.dockmo-backup");
        if !backup.exists() {
            std::fs::write(&backup, orig).map_err(|e| e.to_string())?;
            if let Some(p) = &perms {
                std::fs::set_permissions(&backup, p.clone()).map_err(|e| e.to_string())?;
            }
        }
    }
    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())? + "\n";
    let tmp = path.with_extension("json.dockmo-tmp");
    std::fs::write(&tmp, text).map_err(|e| e.to_string())?;
    // Keep the original file's permissions (it may be private).
    if let Some(p) = perms {
        std::fs::set_permissions(&tmp, p).map_err(|e| e.to_string())?;
    }
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

// ---------------- status line (real limits) ----------------

/// Where Dockmo keeps the user's own status line config while ours is in
/// place, so removing ours puts theirs back (and `dockmo statusline` can
/// still run theirs).
pub const STATUSLINE_PREV_FILE: &str = "statusline-prev.json";

pub fn statusline_path(tool: Tool) -> Option<PathBuf> {
    match tool {
        Tool::Claude => Some(claude_dir().join("settings.json")),
        Tool::Antigravity => Some(antigravity_dir().join("settings.json")),
        _ => None,
    }
}

pub fn statusline_command(exe: &Path, tool: Tool) -> String {
    format!("\"{}\" statusline {}", exe.display(), tool_arg(tool))
}

fn statusline_is_ours(doc: &Value, tool: Tool) -> bool {
    let m = format!(" statusline {}", tool_arg(tool));
    doc.pointer("/statusLine/command")
        .and_then(|c| c.as_str())
        .is_some_and(|c| c.contains(&m) && c.to_ascii_lowercase().contains("dockmo"))
}

/// Puts our status line in; returns the user's previous one (or null).
pub fn statusline_add(doc: &mut Value, tool: Tool, command: &str) -> Result<Value, String> {
    if !doc.is_object() {
        return Err("not a JSON object".into());
    }
    if statusline_is_ours(doc, tool) {
        return Err("already_installed".into());
    }
    let prev = doc.get("statusLine").cloned().unwrap_or(Value::Null);
    let mut ours = json!({ "type": "command", "command": command });
    if let Some(p) = prev.get("padding") {
        ours["padding"] = p.clone();
    }
    if tool == Tool::Antigravity {
        ours["enabled"] = json!(true);
        // Keep Antigravity's own line unless the user's script replaced it.
        let stack = prev
            .get("stack_with_default")
            .and_then(|b| b.as_bool())
            .unwrap_or(prev.is_null());
        ours["stack_with_default"] = json!(stack);
    }
    doc["statusLine"] = ours;
    Ok(prev)
}

/// Takes our status line out and puts `prev` back.
pub fn statusline_remove(doc: &mut Value, tool: Tool, prev: &Value) {
    if !statusline_is_ours(doc, tool) {
        return;
    }
    if let Some(o) = doc.as_object_mut() {
        if prev.is_null() {
            o.remove("statusLine");
        } else {
            o.insert("statusLine".into(), prev.clone());
        }
    }
}

fn read_prev(data_dir: &Path) -> Value {
    std::fs::read_to_string(data_dir.join(STATUSLINE_PREV_FILE))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .filter(|v: &Value| v.is_object())
        .unwrap_or_else(|| json!({}))
}

/// The user's previous status line command, for `dockmo statusline`.
pub fn previous_statusline(data_dir: &Path, tool: Tool) -> Option<String> {
    read_prev(data_dir)
        .get(tool_arg(tool))?
        .get("command")?
        .as_str()
        .filter(|c| !c.trim().is_empty())
        .map(String::from)
}

pub fn statusline_installed(tool: Tool) -> bool {
    statusline_path(tool)
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .is_some_and(|d| statusline_is_ours(&d, tool))
}

pub fn set_statusline(tool: Tool, install: bool, data_dir: &Path) -> Result<(), String> {
    let path = statusline_path(tool).ok_or("this tool has no status line")?;
    if !path.parent().is_some_and(|d| d.is_dir()) {
        return Err(format!("{} is not installed here", tool.label()));
    }
    let mut prev_all = read_prev(data_dir);
    let key = tool_arg(tool);
    if install {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let cmd = statusline_command(&exe, tool);
        let mut prev = Value::Null;
        let r = edit_json(&path, |doc| {
            prev = statusline_add(doc, tool, &cmd)?;
            Ok(())
        });
        match r {
            Err(e) if e == "already_installed" => return Ok(()),
            r => r?,
        }
        prev_all[key] = prev;
    } else {
        let prev = prev_all.get(key).cloned().unwrap_or(Value::Null);
        edit_json(&path, |doc| {
            statusline_remove(doc, tool, &prev);
            Ok(())
        })?;
        if let Some(o) = prev_all.as_object_mut() {
            o.remove(key);
        }
    }
    crate::files::write_private(
        &data_dir.join(STATUSLINE_PREV_FILE),
        prev_all.to_string().as_bytes(),
    )
    .map_err(|e| e.to_string())?;
    tracing::info!(
        "{} status line {}",
        tool.label(),
        if install { "added" } else { "removed" }
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_keeps_other_hooks_and_is_idempotent() {
        let mut d = json!({"model":"x","hooks":{"PreToolUse":[{"matcher":"Bash","hooks":[{"type":"command","command":"lint.sh"}]}]}});
        add_to(&mut d, Tool::Claude, "\"/opt/dockmo\" hook claude", 90).unwrap();
        add_to(&mut d, Tool::Claude, "\"/opt/dockmo\" hook claude", 90).unwrap();
        assert_eq!(d["model"], "x");
        assert_eq!(d["hooks"]["PreToolUse"].as_array().unwrap().len(), 1);
        let pr = d["hooks"]["PermissionRequest"].as_array().unwrap();
        assert_eq!(pr.len(), 1);
        assert_eq!(pr[0]["hooks"][0]["timeout"], 105);
        assert_eq!(d["hooks"]["Notification"][0]["hooks"][0]["timeout"], 10);
        remove_from(&mut d, Tool::Claude);
        assert!(d["hooks"].get("PermissionRequest").is_none());
        assert_eq!(d["hooks"]["PreToolUse"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn cursor_shape() {
        let mut d = json!({});
        add_to(
            &mut d,
            Tool::Cursor,
            "\"C:\\\\Dockmo\\\\dockmo.exe\" hook cursor",
            60,
        )
        .unwrap();
        assert_eq!(d["version"], 1);
        assert_eq!(d["hooks"]["beforeShellExecution"][0]["timeout"], 75);
        assert!(d["hooks"]["beforeShellExecution"][0]["command"]
            .as_str()
            .unwrap()
            .ends_with("hook cursor"));
        // Another tool's entries are not ours.
        remove_from(&mut d, Tool::Claude);
        assert!(d["hooks"].get("stop").is_some());
        assert!(add_to(&mut json!([]), Tool::Cursor, "x", 1).is_err());
    }

    #[test]
    fn statusline_swap_and_restore() {
        let mine = json!({"type":"command","command":"~/.claude/line.sh","padding":1});
        let mut d = json!({"model":"x","statusLine": mine});
        let prev =
            statusline_add(&mut d, Tool::Claude, "\"/opt/dockmo\" statusline claude").unwrap();
        assert_eq!(prev, mine);
        assert_eq!(d["statusLine"]["padding"], 1);
        assert!(statusline_is_ours(&d, Tool::Claude));
        assert_eq!(
            statusline_add(&mut d, Tool::Claude, "x").unwrap_err(),
            "already_installed"
        );
        statusline_remove(&mut d, Tool::Claude, &prev);
        assert_eq!(d["statusLine"], mine);
        // Nothing before: Antigravity keeps its own line stacked.
        let mut g = json!({});
        let prev = statusline_add(
            &mut g,
            Tool::Antigravity,
            "\"dockmo\" statusline antigravity",
        )
        .unwrap();
        assert!(prev.is_null());
        assert_eq!(g["statusLine"]["stack_with_default"], true);
        statusline_remove(&mut g, Tool::Antigravity, &prev);
        assert!(g.get("statusLine").is_none());
    }
}
