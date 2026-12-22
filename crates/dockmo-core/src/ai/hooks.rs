//! Hook payloads from AI tools, and the answers we print back.
//!
//! `dockmo hook <tool>` is registered as a hook command in the tool's own
//! config. It reads the event JSON on stdin, hands it to the helper, and
//! prints what the phone answered. Printing nothing always means "do what
//! you would have done anyway" (show the normal prompt on the PC), which is
//! also what happens on any error or timeout.
//!
//! - Claude Code and Codex: `PermissionRequest` -> `{"hookSpecificOutput":
//!   {"hookEventName":"PermissionRequest","decision":{"behavior":"allow"}}}`.
//!   Claude Code's `AskUserQuestion` tool also comes through here; answers go
//!   back in `decision.updatedInput.answers`. `Stop` can carry a reply as
//!   `{"decision":"block","reason":"<text>"}` (opt-in).
//! - Cursor: `beforeShellExecution` / `beforeMCPExecution` ->
//!   `{"permission":"allow"|"deny"}`.

use super::{clip, project_name, Tool};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;

pub const MAX_DETAIL: usize = 600;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptKind {
    /// Allow or deny a tool call.
    Permission,
    /// Multiple-choice questions from the agent.
    Question,
    /// The turn ended; the phone may send a reply.
    TurnEnd,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Question {
    pub question: String,
    pub header: String,
    pub options: Vec<String>,
    pub multi: bool,
}

/// What the phone shows for a waiting hook (everything already clipped).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PromptDraft {
    pub tool: Tool,
    pub kind: PromptKind,
    pub session_id: String,
    pub project: String,
    /// Tool name for permissions ("Bash", "Edit"...), or a short title.
    pub title: String,
    /// The command, file, URL or message.
    pub detail: String,
    pub questions: Vec<Question>,
}

/// A session state change seen through hooks.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HookNote {
    pub tool: Tool,
    pub session_id: String,
    pub project: String,
    pub model: String,
    pub state: super::SessionState,
}

#[derive(Debug, PartialEq)]
pub enum HookEvent {
    /// Wait for a phone answer.
    Prompt(PromptDraft),
    /// Only update the live session view.
    Note(HookNote),
    Ignore,
}

/// The phone's answer.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Reply {
    Allow,
    Deny {
        #[serde(default)]
        message: String,
    },
    /// question text -> chosen label(s), comma-separated for multi-select.
    Answers {
        answers: BTreeMap<String, String>,
    },
    /// Free text sent back at turn end.
    Text {
        text: String,
    },
    /// Leave it to the PC (print nothing).
    Pass,
}

fn str_at<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("")
}

fn event_name(v: &Value) -> &str {
    str_at(v, "hook_event_name")
}

fn session_of(tool: Tool, v: &Value) -> (String, String) {
    let id = match tool {
        Tool::Cursor => str_at(v, "conversation_id"),
        _ => str_at(v, "session_id"),
    };
    let cwd = match v.get("workspace_roots").and_then(|r| r.get(0)) {
        Some(Value::String(root)) if tool == Tool::Cursor => root.as_str(),
        _ => str_at(v, "cwd"),
    };
    (clip(id, 80), project_name(cwd))
}

/// Short, readable summary of a tool call for the phone.
fn describe(tool_name: &str, input: &Value) -> String {
    let pick = |k: &str| input.get(k).and_then(|x| x.as_str());
    let text = match tool_name {
        "Bash" | "shell" | "local_shell" | "exec_command" => pick("command").map(String::from),
        "Edit" | "Write" | "MultiEdit" | "Read" | "NotebookEdit" => pick("file_path")
            .or_else(|| pick("notebook_path"))
            .map(String::from),
        "WebFetch" => pick("url").map(String::from),
        "WebSearch" => pick("query").map(String::from),
        "apply_patch" => pick("patch").or_else(|| pick("input")).map(|p| {
            p.lines()
                .filter(|l| l.starts_with("*** "))
                .collect::<Vec<_>>()
                .join("\n")
        }),
        _ => None,
    };
    let text = text.unwrap_or_else(|| match input {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v => {
            if let Some(cmd) = v.get("command") {
                match cmd {
                    Value::String(s) => s.clone(),
                    Value::Array(a) => a
                        .iter()
                        .filter_map(|x| x.as_str())
                        .collect::<Vec<_>>()
                        .join(" "),
                    o => o.to_string(),
                }
            } else {
                v.to_string()
            }
        }
    });
    clip(&text, MAX_DETAIL)
}

fn questions_of(input: &Value) -> Vec<Question> {
    input
        .get("questions")
        .and_then(|q| q.as_array())
        .map(|qs| {
            qs.iter()
                .take(4)
                .map(|q| Question {
                    question: clip(str_at(q, "question"), 300),
                    header: clip(str_at(q, "header"), 40),
                    options: q
                        .get("options")
                        .and_then(|o| o.as_array())
                        .map(|os| {
                            os.iter()
                                .take(6)
                                .map(|o| {
                                    clip(
                                        o.get("label")
                                            .and_then(|l| l.as_str())
                                            .unwrap_or(o.as_str().unwrap_or("")),
                                        80,
                                    )
                                })
                                .collect()
                        })
                        .unwrap_or_default(),
                    multi: q.get("multiSelect").and_then(|m| m.as_bool()) == Some(true),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Reads a hook payload. `wait_turn_end` turns `Stop` into a reply prompt.
pub fn parse(tool: Tool, v: &Value, wait_turn_end: bool) -> HookEvent {
    use super::SessionState as S;
    let (session_id, project) = session_of(tool, v);
    let ev = event_name(v);
    let note = |state| {
        HookEvent::Note(HookNote {
            tool,
            session_id: session_id.clone(),
            project: project.clone(),
            model: clip(str_at(v, "model"), 60),
            state,
        })
    };
    let prompt = |kind, title: String, detail: String, questions| {
        HookEvent::Prompt(PromptDraft {
            tool,
            kind,
            session_id: session_id.clone(),
            project: project.clone(),
            title: clip(&title, 60),
            detail,
            questions,
        })
    };
    match (tool, ev) {
        (Tool::Claude | Tool::Codex, "PermissionRequest") => {
            let name = str_at(v, "tool_name");
            let input = v.get("tool_input").unwrap_or(&Value::Null);
            if name == "AskUserQuestion" {
                let qs = questions_of(input);
                if !qs.is_empty() {
                    return prompt(PromptKind::Question, name.into(), String::new(), qs);
                }
            }
            prompt(
                PromptKind::Permission,
                name.into(),
                describe(name, input),
                vec![],
            )
        }
        (Tool::Claude | Tool::Codex, "Stop") if wait_turn_end => {
            // Don't ask again while a reply is already being worked on.
            if v.get("stop_hook_active").and_then(|b| b.as_bool()) == Some(true) {
                return note(S::Idle);
            }
            prompt(
                PromptKind::TurnEnd,
                "Turn finished".into(),
                clip(str_at(v, "last_assistant_message"), MAX_DETAIL),
                vec![],
            )
        }
        (Tool::Claude | Tool::Codex, "Stop") => note(S::Idle),
        (Tool::Claude | Tool::Codex, "UserPromptSubmit" | "SessionStart" | "PreToolUse")
        | (Tool::Claude | Tool::Codex, "PostToolUse") => note(S::Working),
        (Tool::Claude, "Notification") => match str_at(v, "notification_type") {
            "idle_prompt" => note(S::Idle),
            _ => note(S::Waiting),
        },
        (Tool::Claude | Tool::Codex, "SessionEnd") => note(S::Ended),
        (Tool::Cursor, "beforeShellExecution") => prompt(
            PromptKind::Permission,
            "Shell".into(),
            clip(str_at(v, "command"), MAX_DETAIL),
            vec![],
        ),
        (Tool::Cursor, "beforeMCPExecution") => {
            let name = str_at(v, "tool_name");
            let input = v.get("tool_input").unwrap_or(&Value::Null);
            prompt(
                PromptKind::Permission,
                format!("MCP {name}"),
                describe(name, input),
                vec![],
            )
        }
        (Tool::Cursor, "beforeSubmitPrompt" | "afterFileEdit" | "afterShellExecution") => {
            note(S::Working)
        }
        (Tool::Cursor, "stop") => note(S::Idle),
        _ => HookEvent::Ignore,
    }
}

/// What the hook prints for an answer. None = print nothing (normal flow).
pub fn render(tool: Tool, v: &Value, kind: PromptKind, reply: &Reply) -> Option<String> {
    let input = v.get("tool_input").cloned().unwrap_or(Value::Null);
    let out = match (tool, kind, reply) {
        (_, _, Reply::Pass) => return None,
        (Tool::Cursor, _, Reply::Allow) => json!({ "permission": "allow" }),
        (Tool::Cursor, _, Reply::Deny { message }) => json!({
            "permission": "deny",
            "user_message": "Denied from Dockmo",
            "agent_message": if message.is_empty() { "The user denied this from their phone." } else { message.as_str() },
        }),
        (Tool::Claude | Tool::Codex, PromptKind::Permission, Reply::Allow) => json!({
            "hookSpecificOutput": {
                "hookEventName": "PermissionRequest",
                "decision": { "behavior": "allow" }
            }
        }),
        (
            Tool::Claude | Tool::Codex,
            PromptKind::Permission | PromptKind::Question,
            Reply::Deny { message },
        ) => json!({
            "hookSpecificOutput": {
                "hookEventName": "PermissionRequest",
                "decision": {
                    "behavior": "deny",
                    "message": if message.is_empty() { "The user denied this from their phone (Dockmo)." } else { message.as_str() },
                }
            }
        }),
        (Tool::Claude, PromptKind::Question, Reply::Answers { answers }) => {
            let mut updated = if input.is_object() { input } else { json!({}) };
            updated["answers"] = json!(answers);
            json!({
                "hookSpecificOutput": {
                    "hookEventName": "PermissionRequest",
                    "decision": { "behavior": "allow", "updatedInput": updated }
                }
            })
        }
        (Tool::Claude | Tool::Codex, PromptKind::TurnEnd, Reply::Text { text }) => {
            let text = text.trim();
            if text.is_empty() {
                return None;
            }
            json!({ "decision": "block", "reason": clip(text, 4000) })
        }
        _ => return None,
    };
    Some(out.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(e: HookEvent) -> PromptDraft {
        match e {
            HookEvent::Prompt(p) => p,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn claude_permission() {
        let v = json!({"hook_event_name":"PermissionRequest","session_id":"s1","cwd":"/a/Dockmo",
            "tool_name":"Bash","tool_input":{"command":"npm test","description":"run"}});
        let d = p(parse(Tool::Claude, &v, false));
        assert_eq!(d.kind, PromptKind::Permission);
        assert_eq!(d.title, "Bash");
        assert_eq!(d.detail, "npm test");
        assert_eq!(d.project, "Dockmo");
        let out: Value =
            serde_json::from_str(&render(Tool::Claude, &v, d.kind, &Reply::Allow).unwrap())
                .unwrap();
        assert_eq!(out["hookSpecificOutput"]["decision"]["behavior"], "allow");
        assert_eq!(
            out["hookSpecificOutput"]["hookEventName"],
            "PermissionRequest"
        );
        let out: Value = serde_json::from_str(
            &render(
                Tool::Claude,
                &v,
                d.kind,
                &Reply::Deny {
                    message: String::new(),
                },
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(out["hookSpecificOutput"]["decision"]["behavior"], "deny");
        assert!(render(Tool::Claude, &v, d.kind, &Reply::Pass).is_none());
    }

    #[test]
    fn claude_question() {
        let v = json!({"hook_event_name":"PermissionRequest","session_id":"s1","cwd":"/a/x",
            "tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Which DB?","header":"DB",
            "options":[{"label":"SQLite","description":"local"},{"label":"Postgres"}],"multiSelect":false}]}});
        let d = p(parse(Tool::Claude, &v, false));
        assert_eq!(d.kind, PromptKind::Question);
        assert_eq!(d.questions[0].options, vec!["SQLite", "Postgres"]);
        let mut a = BTreeMap::new();
        a.insert("Which DB?".to_string(), "SQLite".to_string());
        let out: Value = serde_json::from_str(
            &render(Tool::Claude, &v, d.kind, &Reply::Answers { answers: a }).unwrap(),
        )
        .unwrap();
        let dec = &out["hookSpecificOutput"]["decision"];
        assert_eq!(dec["behavior"], "allow");
        assert_eq!(dec["updatedInput"]["answers"]["Which DB?"], "SQLite");
        assert_eq!(dec["updatedInput"]["questions"][0]["header"], "DB");
    }

    #[test]
    fn stop_reply_is_opt_in() {
        let v =
            json!({"hook_event_name":"Stop","session_id":"s1","last_assistant_message":"Done."});
        assert!(matches!(parse(Tool::Claude, &v, false), HookEvent::Note(_)));
        let d = p(parse(Tool::Claude, &v, true));
        assert_eq!(d.kind, PromptKind::TurnEnd);
        let out: Value = serde_json::from_str(
            &render(
                Tool::Claude,
                &v,
                d.kind,
                &Reply::Text {
                    text: "now add tests".into(),
                },
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(out, json!({"decision":"block","reason":"now add tests"}));
        let again = json!({"hook_event_name":"Stop","stop_hook_active":true});
        assert!(matches!(
            parse(Tool::Claude, &again, true),
            HookEvent::Note(_)
        ));
    }

    #[test]
    fn cursor_shell() {
        let v = json!({"hook_event_name":"beforeShellExecution","conversation_id":"c1",
            "command":"rm -rf build","cwd":"/w","workspace_roots":["/w/site"]});
        let d = p(parse(Tool::Cursor, &v, false));
        assert_eq!(d.session_id, "c1");
        assert_eq!(d.project, "site");
        assert_eq!(d.detail, "rm -rf build");
        let out: Value = serde_json::from_str(
            &render(
                Tool::Cursor,
                &v,
                d.kind,
                &Reply::Deny {
                    message: String::new(),
                },
            )
            .unwrap(),
        )
        .unwrap();
        assert_eq!(out["permission"], "deny");
    }

    #[test]
    fn notes_and_unknowns() {
        let v = json!({"hook_event_name":"Notification","notification_type":"permission_prompt","session_id":"s"});
        match parse(Tool::Claude, &v, false) {
            HookEvent::Note(n) => assert_eq!(n.state, crate::ai::SessionState::Waiting),
            o => panic!("{o:?}"),
        }
        assert_eq!(
            parse(Tool::Claude, &json!({"hook_event_name":"Weird"}), false),
            HookEvent::Ignore
        );
        let long = "x".repeat(2000);
        let v = json!({"hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":long}});
        assert_eq!(
            p(parse(Tool::Codex, &v, false)).detail.chars().count(),
            MAX_DETAIL
        );
    }
}
