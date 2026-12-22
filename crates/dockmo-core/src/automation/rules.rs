//! Rules: "when <trigger>, do <actions>". Configured on the PC only; the
//! phone can't create or change them.

use serde::{Deserialize, Serialize};

pub const MAX_RULES: usize = 100;
pub const MAX_ACTIONS: usize = 5;
pub const MAX_COUNTDOWN_S: u8 = 30;
pub const DEFAULT_COUNTDOWN_S: u8 = 3;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Trigger {
    /// An app came to the front on the PC (process name, e.g. "obs64.exe",
    /// "OBS", "Code"; case-insensitive, ".exe" and ".app" ignored).
    AppFocus { app: String },
    /// That app is no longer in front.
    AppBlur { app: String },
    /// `POST /ext/v1/hook/<name>` with a token that has the webhook scope.
    Webhook { name: String },
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RuleAction {
    /// Phones switch to this page after a visible countdown they can cancel.
    SwitchPage {
        page: String,
        #[serde(default = "default_countdown")]
        countdown_s: u8,
    },
    /// Phones go back to the page they were on before the last auto switch.
    ReturnPage {
        #[serde(default = "default_countdown")]
        countdown_s: u8,
    },
    /// In-page notification on every connected phone. `{app}` and `{text}`
    /// are replaced by the app name or the webhook's "text" field.
    Notify {
        title: String,
        #[serde(default)]
        body: String,
        #[serde(default)]
        level: Level,
    },
    /// Outgoing webhook (opt-in per rule): the PC calls this
    /// URL. POST sends `{"rule", "app", "text", "at"}` as JSON; GET sends
    /// nothing. Redirects are not followed. Listed in the privacy list.
    Webhook {
        url: String,
        #[serde(default)]
        method: HookMethod,
    },
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "UPPERCASE")]
pub enum HookMethod {
    #[default]
    Post,
    Get,
}

pub const MAX_URL: usize = 500;

/// Host (and port) of an http(s) URL, or None if it isn't one we accept:
/// http or https, a host, no user:password part, no spaces.
pub fn url_host(url: &str) -> Option<&str> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))?;
    if url.len() > MAX_URL || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let host = rest.split(['/', '?', '#']).next()?;
    if host.is_empty() || host.contains('@') {
        return None;
    }
    Some(host)
}

/// Every outgoing webhook URL in the rules, with its rule name.
pub fn webhook_urls(rules: &[Rule]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for r in rules {
        for a in &r.then {
            if let RuleAction::Webhook { url, .. } = a {
                out.push((url.clone(), r.name.clone()));
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    #[default]
    Info,
    Success,
    Warning,
    Error,
}

fn default_countdown() -> u8 {
    DEFAULT_COUNTDOWN_S
}

fn yes() -> bool {
    true
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Rule {
    pub id: String,
    pub name: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    pub when: Trigger,
    pub then: Vec<RuleAction>,
}

/// Something that happened on the PC.
#[derive(Debug, Clone, Copy)]
pub enum Event<'a> {
    AppChanged {
        from: Option<&'a str>,
        to: Option<&'a str>,
    },
    Webhook {
        name: &'a str,
        text: &'a str,
    },
}

/// Normalised app name: lowercase, without ".exe"/".app" and folders.
pub fn app_key(s: &str) -> String {
    let base = s.rsplit(['/', '\\']).next().unwrap_or(s).trim();
    let l = base.to_ascii_lowercase();
    l.strip_suffix(".exe")
        .or_else(|| l.strip_suffix(".app"))
        .unwrap_or(&l)
        .to_string()
}

fn same_app(pattern: &str, app: Option<&str>) -> bool {
    app.is_some_and(|a| !pattern.trim().is_empty() && app_key(pattern) == app_key(a))
}

fn fill(s: &str, app: &str, text: &str) -> String {
    let out = s.replace("{app}", app).replace("{text}", text);
    out.chars().take(500).collect()
}

/// One action to run, with what triggered it (for webhook payloads).
#[derive(Debug, Clone, PartialEq)]
pub struct Fired {
    pub rule: String,
    pub app: String,
    pub text: String,
    pub action: RuleAction,
}

/// Actions to run for an event, in rule order, with placeholders filled in.
pub fn fire(rules: &[Rule], ev: Event<'_>) -> Vec<Fired> {
    let mut out = Vec::new();
    for r in rules.iter().filter(|r| r.enabled) {
        let (hit, app, text) = match (&r.when, ev) {
            (Trigger::AppFocus { app }, Event::AppChanged { from, to }) => {
                // Only on a real change into the app.
                (
                    same_app(app, to) && !same_app(app, from),
                    to.unwrap_or(""),
                    "",
                )
            }
            (Trigger::AppBlur { app }, Event::AppChanged { from, to }) => (
                same_app(app, from) && !same_app(app, to),
                from.unwrap_or(""),
                "",
            ),
            (Trigger::Webhook { name }, Event::Webhook { name: n, text }) => (name == n, "", text),
            _ => (false, "", ""),
        };
        if !hit {
            continue;
        }
        for a in &r.then {
            let action = match a {
                RuleAction::Notify { title, body, level } => RuleAction::Notify {
                    title: fill(title, app, text),
                    body: fill(body, app, text),
                    level: *level,
                },
                other => other.clone(),
            };
            out.push(Fired {
                rule: r.name.clone(),
                app: app.to_string(),
                text: text.to_string(),
                action,
            });
        }
    }
    out
}

/// True when any enabled rule needs the active-app watcher.
pub fn needs_app_watch(rules: &[Rule]) -> bool {
    rules
        .iter()
        .any(|r| r.enabled && matches!(r.when, Trigger::AppFocus { .. } | Trigger::AppBlur { .. }))
}

fn short(s: &str, max: usize, what: &str) -> Result<(), String> {
    if s.chars().count() > max {
        return Err(format!("{what} is too long (max {max})"));
    }
    Ok(())
}

pub fn validate(rules: &[Rule]) -> Result<(), String> {
    if rules.len() > MAX_RULES {
        return Err(format!("at most {MAX_RULES} rules"));
    }
    let mut ids = std::collections::HashSet::new();
    for r in rules {
        if !super::valid_id(&r.id) || !ids.insert(r.id.as_str()) {
            return Err(format!("bad or duplicate rule id {:?}", r.id));
        }
        short(&r.name, 60, "rule name")?;
        match &r.when {
            Trigger::AppFocus { app } | Trigger::AppBlur { app } => {
                if app.trim().is_empty() {
                    return Err(format!("rule {}: app name is empty", r.id));
                }
                short(app, 100, "app name")?;
            }
            Trigger::Webhook { name } => {
                if !super::valid_id(name) {
                    return Err(format!(
                        "rule {}: webhook name must be lowercase letters, digits, - or _",
                        r.id
                    ));
                }
            }
        }
        if r.then.is_empty() || r.then.len() > MAX_ACTIONS {
            return Err(format!("rule {}: 1 to {MAX_ACTIONS} actions", r.id));
        }
        for a in &r.then {
            match a {
                RuleAction::SwitchPage { page, countdown_s } => {
                    short(page, 32, "page id")?;
                    if *countdown_s > MAX_COUNTDOWN_S {
                        return Err(format!("countdown at most {MAX_COUNTDOWN_S} s"));
                    }
                }
                RuleAction::ReturnPage { countdown_s } => {
                    if *countdown_s > MAX_COUNTDOWN_S {
                        return Err(format!("countdown at most {MAX_COUNTDOWN_S} s"));
                    }
                }
                RuleAction::Notify { title, body, .. } => {
                    if title.trim().is_empty() {
                        return Err(format!("rule {}: notification needs a title", r.id));
                    }
                    short(title, 80, "title")?;
                    short(body, 300, "message")?;
                }
                RuleAction::Webhook { url, .. } => {
                    if url_host(url).is_none() {
                        return Err(format!(
                            "rule {}: webhook must be an http:// or https:// address without a password",
                            r.id
                        ));
                    }
                }
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn rules() -> Vec<Rule> {
        serde_json::from_value(json!([
            {"id": "obs", "name": "OBS page", "when": {"type": "app_focus", "app": "OBS64.exe"},
             "then": [{"type": "switch_page", "page": "stream"}]},
            {"id": "obs-off", "name": "Back", "when": {"type": "app_blur", "app": "obs64"},
             "then": [{"type": "return_page", "countdown_s": 0}]},
            {"id": "build", "name": "Build done", "when": {"type": "webhook", "name": "build"},
             "then": [{"type": "notify", "title": "Build", "body": "{text}", "level": "success"}]},
            {"id": "off", "name": "Off", "enabled": false,
             "when": {"type": "webhook", "name": "build"},
             "then": [{"type": "notify", "title": "never"}]}
        ]))
        .unwrap()
    }

    #[test]
    fn valid_and_defaults() {
        let r = rules();
        validate(&r).unwrap();
        assert_eq!(
            r[0].then[0],
            RuleAction::SwitchPage {
                page: "stream".into(),
                countdown_s: 3
            }
        );
        assert!(needs_app_watch(&r));
        assert!(!needs_app_watch(&r[2..]));
    }

    #[test]
    fn app_focus_and_blur() {
        let r = rules();
        let a = fire(
            &r,
            Event::AppChanged {
                from: Some("Code"),
                to: Some("C:\\Program Files\\obs-studio\\obs64.exe"),
            },
        );
        assert_eq!(a.len(), 1);
        assert!(matches!(a[0].action, RuleAction::SwitchPage { .. }));
        // Same app again: no repeat.
        assert!(fire(
            &r,
            Event::AppChanged {
                from: Some("obs64.exe"),
                to: Some("OBS64")
            }
        )
        .is_empty());
        let a = fire(
            &r,
            Event::AppChanged {
                from: Some("obs64.exe"),
                to: None,
            },
        );
        assert_eq!(a[0].action, RuleAction::ReturnPage { countdown_s: 0 });
        assert_eq!(a[0].app, "obs64.exe");
    }

    #[test]
    fn webhook_fills_text_and_skips_disabled() {
        let a = fire(
            &rules(),
            Event::Webhook {
                name: "build",
                text: "ok in 3 s",
            },
        );
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].text, "ok in 3 s");
        match &a[0].action {
            RuleAction::Notify { body, level, .. } => {
                assert_eq!(body, "ok in 3 s");
                assert_eq!(*level, Level::Success);
            }
            _ => panic!(),
        }
    }

    #[test]
    fn rejects_bad_rules() {
        let mut r = rules();
        r[1].id = "obs".into();
        assert!(validate(&r).is_err());
        let mut r = rules();
        r[0].then.clear();
        assert!(validate(&r).is_err());
        let mut r = rules();
        r[2].when = Trigger::Webhook {
            name: "../x".into(),
        };
        assert!(validate(&r).is_err());
        let mut r = rules();
        r[0].then[0] = RuleAction::SwitchPage {
            page: "x".into(),
            countdown_s: 99,
        };
        assert!(validate(&r).is_err());
        let mut r = rules();
        r[0].when = Trigger::AppFocus { app: " ".into() };
        assert!(validate(&r).is_err());
    }

    #[test]
    fn webhooks() {
        assert_eq!(
            url_host("https://ha.local:8123/api/webhook/x"),
            Some("ha.local:8123")
        );
        assert_eq!(url_host("http://192.168.1.5?x=1"), Some("192.168.1.5"));
        for bad in [
            "ftp://x",
            "https://",
            "https://user:pw@h/x",
            "https://a b",
            "javascript:alert(1)",
            "file:///etc/passwd",
        ] {
            assert!(url_host(bad).is_none(), "{bad}");
        }
        let mut r = rules();
        r[2].then.push(RuleAction::Webhook {
            url: "https://maker.ifttt.com/trigger/x".into(),
            method: HookMethod::Post,
        });
        validate(&r).unwrap();
        assert_eq!(
            webhook_urls(&r),
            vec![(
                "https://maker.ifttt.com/trigger/x".to_string(),
                "Build done".to_string()
            )]
        );
        r[2].then.push(RuleAction::Webhook {
            url: "ftp://x".into(),
            method: HookMethod::Get,
        });
        assert!(validate(&r).is_err());
        let parsed: RuleAction =
            serde_json::from_value(json!({"type": "webhook", "url": "http://h/"})).unwrap();
        assert_eq!(
            parsed,
            RuleAction::Webhook {
                url: "http://h/".into(),
                method: HookMethod::Post
            }
        );
    }

    #[test]
    fn app_keys() {
        assert_eq!(app_key("/Applications/Safari.app"), "safari");
        assert_eq!(app_key("Code.EXE"), "code");
    }
}
