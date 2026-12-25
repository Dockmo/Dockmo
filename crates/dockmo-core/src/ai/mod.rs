//! AI coding sessions: shared types, parsers for the local logs of Claude
//! Code, Codex and OpenCode, hook payloads (Claude Code, Codex, Cursor) and
//! quota math. Pure: no file or network access here, so it is all testable.
//! The helper reads the files and runs the hooks (dockmo-server `ai`).

pub mod hooks;
pub mod limits;
pub mod logs;
pub mod quota;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Tool {
    Claude,
    Codex,
    Cursor,
    Opencode,
    Antigravity,
}

impl Tool {
    pub const ALL: [Tool; 5] = [
        Tool::Claude,
        Tool::Codex,
        Tool::Cursor,
        Tool::Opencode,
        Tool::Antigravity,
    ];

    pub fn parse(s: &str) -> Option<Tool> {
        Some(match s {
            "claude" => Tool::Claude,
            "codex" => Tool::Codex,
            "cursor" => Tool::Cursor,
            "opencode" => Tool::Opencode,
            "antigravity" => Tool::Antigravity,
            _ => return None,
        })
    }

    pub fn label(self) -> &'static str {
        match self {
            Tool::Claude => "Claude Code",
            Tool::Codex => "Codex",
            Tool::Cursor => "Cursor",
            Tool::Opencode => "OpenCode",
            Tool::Antigravity => "Antigravity",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Tokens {
    /// Fresh input (not read from cache).
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
}

impl Tokens {
    pub fn add(&mut self, o: &Tokens) {
        self.input += o.input;
        self.output += o.output;
        self.cache_read += o.cache_read;
        self.cache_write += o.cache_write;
    }

    pub fn total(&self) -> u64 {
        self.input + self.output + self.cache_read + self.cache_write
    }

    /// What counts toward usage estimates. Cache reads are left out: they
    /// dominate the raw total but cost a small fraction of fresh tokens.
    pub fn billable(&self) -> u64 {
        self.input + self.output + self.cache_write
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionState {
    /// The agent is thinking or running tools.
    Working,
    /// The agent waits for the user (a permission prompt or a question).
    Waiting,
    /// The turn ended; the agent waits for the next prompt.
    Idle,
    Ended,
}

/// One AI coding session as the phone sees it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Session {
    pub id: String,
    pub tool: Tool,
    /// Folder name of the project (not the full path).
    pub project: String,
    pub model: String,
    pub started_ms: u64,
    pub last_ms: u64,
    pub tokens: Tokens,
    /// Size of the latest request's context, when known.
    pub context_tokens: u64,
    pub turns: u32,
    pub state: SessionState,
}

impl Session {
    pub fn new(tool: Tool, id: &str, at: u64) -> Self {
        Session {
            id: id.chars().take(80).collect(),
            tool,
            project: String::new(),
            model: String::new(),
            started_ms: at,
            last_ms: at,
            tokens: Tokens::default(),
            context_tokens: 0,
            turns: 0,
            state: SessionState::Idle,
        }
    }

    pub fn touch(&mut self, at: u64) {
        if at > 0 {
            if self.started_ms == 0 || at < self.started_ms {
                self.started_ms = at;
            }
            self.last_ms = self.last_ms.max(at);
        }
    }
}

/// Last path component, so the phone never sees full paths.
pub fn project_name(cwd: &str) -> String {
    cwd.trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .chars()
        .take(60)
        .collect()
}

/// Shortens text for the phone, on a character boundary.
pub fn clip(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// RFC 3339 / ISO 8601 timestamp ("2026-12-21T02:16:58.123Z", or with an
/// offset) to Unix milliseconds. No date crate needed for this one format.
pub fn parse_time_ms(s: &str) -> Option<u64> {
    let b = s.as_bytes();
    if b.len() < 19 || b[4] != b'-' || b[7] != b'-' || (b[10] != b'T' && b[10] != b' ') {
        return None;
    }
    let num = |r: std::ops::Range<usize>| -> Option<i64> { s.get(r)?.parse().ok() };
    let (y, mo, d) = (num(0..4)?, num(5..7)?, num(8..10)?);
    let (h, mi, se) = (num(11..13)?, num(14..16)?, num(17..19)?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 || se > 60 {
        return None;
    }
    let mut i = 19;
    let mut ms = 0i64;
    if b.get(i) == Some(&b'.') {
        i += 1;
        let start = i;
        while i < b.len() && b[i].is_ascii_digit() {
            i += 1;
        }
        let frac = &s[start..i];
        let digits: String = frac.chars().chain("000".chars()).take(3).collect();
        ms = digits.parse().ok()?;
    }
    let offset_min: i64 = match b.get(i) {
        None | Some(b'Z') | Some(b'z') => 0,
        Some(c @ (b'+' | b'-')) => {
            let oh = num(i + 1..i + 3)?;
            let om = num(i + 4..i + 6).or_else(|| num(i + 3..i + 5)).unwrap_or(0);
            let v = oh * 60 + om;
            if *c == b'+' {
                v
            } else {
                -v
            }
        }
        _ => return None,
    };
    // Days from civil (Howard Hinnant).
    let y2 = if mo <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let mp = (mo + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let secs = days * 86_400 + h * 3600 + mi * 60 + se - offset_min * 60;
    let total = secs * 1000 + ms;
    u64::try_from(total).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times() {
        assert_eq!(parse_time_ms("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(
            parse_time_ms("2026-12-21T02:16:58.123Z"),
            Some(1_797_819_418_123)
        );
        assert_eq!(
            parse_time_ms("2026-12-21T04:16:58.123+02:00"),
            Some(1_797_819_418_123)
        );
        assert_eq!(
            parse_time_ms("2026-12-21T02:16:58.123456Z"),
            Some(1_797_819_418_123)
        );
        assert_eq!(parse_time_ms("nope"), None);
        assert_eq!(parse_time_ms("2026-13-01T00:00:00Z"), None);
    }

    #[test]
    fn names_and_clip() {
        assert_eq!(project_name("/Users/a/Projects/Dockmo/"), "Dockmo");
        assert_eq!(project_name(r"C:\code\app"), "app");
        assert_eq!(clip("abcdef", 4), "abc…");
        assert_eq!(clip("abc", 4), "abc");
    }
}
