//! Usage quotas from local data only: reset times, burn rate and a forecast.
//!
//! - Codex writes its own rate-limit readings (percent used, window, reset)
//!   into its session logs; we show those as they are.
//! - Claude Code does not, so we estimate: usage comes in 5-hour blocks that
//!   start at the hour of the first message. Percent needs a limit: the one
//!   set in settings, or else the busiest finished block seen locally.

use super::logs::{LimitSample, UsageEvent};
use super::Tool;
use serde::Serialize;

pub const HOUR_MS: u64 = 3_600_000;
pub const CLAUDE_BLOCK_MS: u64 = 5 * HOUR_MS;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum QuotaSource {
    /// Read from the tool's own logs.
    Reported,
    /// Estimated by Dockmo from token counts.
    Estimated,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Quota {
    pub tool: Tool,
    /// "5h", "weekly" ...
    pub window: String,
    /// 0-100, or None when no limit is known yet.
    pub used_pct: Option<f64>,
    pub used_tokens: Option<u64>,
    pub limit_tokens: Option<u64>,
    pub started_ms: u64,
    pub resets_at_ms: u64,
    /// Percent per hour (or tokens per hour when no limit is known).
    pub burn_per_hour: Option<f64>,
    /// Expected percent at reset time at the current pace.
    pub forecast_pct: Option<f64>,
    /// When the limit runs out at the current pace, if before the reset.
    pub runs_out_ms: Option<u64>,
    pub source: QuotaSource,
}

fn window_label(min: u64) -> String {
    match min {
        0 => "limit".into(),
        m if m % 10_080 == 0 => "weekly".into(),
        m if m % 1440 == 0 => format!("{}d", m / 1440),
        m if m % 60 == 0 => format!("{}h", m / 60),
        m => format!("{m}m"),
    }
}

/// Linear pace: given `used` at `now` (percent) and a rate per hour, when the
/// limit (100) is hit and where usage ends at reset.
fn forecast(used: f64, rate_h: f64, now: u64, reset: u64) -> (Option<f64>, Option<u64>) {
    if rate_h <= 0.0 || reset <= now {
        return (Some(used), None);
    }
    let hours_left = (reset - now) as f64 / HOUR_MS as f64;
    let at_reset = used + rate_h * hours_left;
    let out = if used >= 100.0 {
        Some(now)
    } else if at_reset > 100.0 {
        Some(now + ((100.0 - used) / rate_h * HOUR_MS as f64) as u64)
    } else {
        None
    };
    (Some(at_reset), out)
}

/// Quotas from Codex readings.
pub fn codex_quotas(samples: &[LimitSample], now: u64) -> Vec<Quota> {
    reported_quotas(Tool::Codex, samples, now)
}

/// Quotas from readings the tool itself reported: the latest per window,
/// with a burn rate from readings in the same window over the last hour.
/// Shortest window first.
pub fn reported_quotas(tool: Tool, samples: &[LimitSample], now: u64) -> Vec<Quota> {
    let mut out = Vec::new();
    let mut names: Vec<&str> = samples.iter().map(|s| s.name.as_str()).collect();
    names.sort();
    names.dedup();
    for name in names {
        let mut mine: Vec<&LimitSample> = samples.iter().filter(|s| s.name == name).collect();
        mine.sort_by_key(|s| s.at_ms);
        let Some(last) = mine.last().copied() else {
            continue;
        };
        let window_ms = last.window_min * 60_000;
        let expired = last.resets_at_ms > 0 && last.resets_at_ms <= now;
        let used = if expired { 0.0 } else { last.used_pct };
        let reset = if expired && window_ms > 0 {
            // Roll forward to the window that holds `now`.
            let k = (now - last.resets_at_ms) / window_ms + 1;
            last.resets_at_ms + k * window_ms
        } else {
            last.resets_at_ms
        };
        // Same window = same reset time (within a minute).
        let first = mine
            .iter()
            .filter(|s| {
                s.resets_at_ms.abs_diff(last.resets_at_ms) < 60_000
                    && last.at_ms - s.at_ms <= HOUR_MS
            })
            .min_by_key(|s| s.at_ms)
            .copied()
            .unwrap_or(last);
        let dt = last.at_ms.saturating_sub(first.at_ms);
        let rate = if !expired && dt >= 5 * 60_000 {
            Some((last.used_pct - first.used_pct).max(0.0) / (dt as f64 / HOUR_MS as f64))
        } else {
            None
        };
        let (fc, runs_out) = match rate {
            Some(r) => forecast(used, r, now, reset),
            None => (None, None),
        };
        out.push(Quota {
            tool,
            window: if last.window_min > 0 || name == "primary" || name == "secondary" {
                window_label(last.window_min)
            } else {
                name.to_string()
            },
            used_pct: Some(used),
            used_tokens: None,
            limit_tokens: None,
            started_ms: reset.saturating_sub(window_ms),
            resets_at_ms: reset,
            burn_per_hour: rate,
            forecast_pct: fc,
            runs_out_ms: runs_out,
            source: QuotaSource::Reported,
        });
    }
    out.sort_by_key(|q| {
        let w = q.resets_at_ms.saturating_sub(q.started_ms);
        (if w == 0 { u64::MAX } else { w }, q.window.clone())
    });
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Block {
    pub start_ms: u64,
    pub end_ms: u64,
    pub tokens: u64,
    pub last_ms: u64,
}

/// Groups usage into 5-hour blocks. A block starts at the hour of its first
/// message; the next message after the block's end starts a new one.
pub fn blocks(events: &[UsageEvent]) -> Vec<Block> {
    let mut ev: Vec<UsageEvent> = events.to_vec();
    ev.sort_by_key(|e| e.at_ms);
    let mut out: Vec<Block> = Vec::new();
    for e in ev {
        match out.last_mut() {
            Some(b) if e.at_ms < b.end_ms => {
                b.tokens += e.tokens;
                b.last_ms = e.at_ms;
            }
            _ => {
                let start = e.at_ms - e.at_ms % HOUR_MS;
                out.push(Block {
                    start_ms: start,
                    end_ms: start + CLAUDE_BLOCK_MS,
                    tokens: e.tokens,
                    last_ms: e.at_ms,
                });
            }
        }
    }
    out
}

/// Estimated Claude Code quota for the block that holds `now`.
/// `limit_setting` = 0 means "use the busiest finished block".
/// `limit_hit_reset` is a reset time Claude Code itself printed.
pub fn claude_quota(
    events: &[UsageEvent],
    now: u64,
    limit_setting: u64,
    limit_hit_reset: Option<u64>,
) -> Option<Quota> {
    let bs = blocks(events);
    let current = bs.last().filter(|b| now < b.end_ms).copied();
    let busiest = bs
        .iter()
        .filter(|b| b.end_ms <= now)
        .map(|b| b.tokens)
        .max()
        .unwrap_or(0);
    let limit = if limit_setting > 0 {
        Some(limit_setting)
    } else {
        (busiest > 0).then_some(busiest)
    };
    let hit = limit_hit_reset.filter(|r| *r > now);
    let b = match (current, hit) {
        (Some(b), _) => b,
        (None, Some(r)) => Block {
            start_ms: r.saturating_sub(CLAUDE_BLOCK_MS),
            end_ms: r,
            tokens: 0,
            last_ms: now,
        },
        (None, None) => {
            // Nothing in this window yet: an empty ring that resets when the
            // next message starts a block.
            return Some(Quota {
                tool: Tool::Claude,
                window: "5h".into(),
                used_pct: limit.map(|_| 0.0),
                used_tokens: Some(0),
                limit_tokens: limit,
                started_ms: 0,
                resets_at_ms: 0,
                burn_per_hour: None,
                forecast_pct: None,
                runs_out_ms: None,
                source: QuotaSource::Estimated,
            });
        }
    };
    let reset = hit.unwrap_or(b.end_ms);
    let mut used_pct = limit.map(|l| (b.tokens as f64 / l as f64 * 100.0).min(100.0));
    if hit.is_some() {
        used_pct = Some(100.0);
    }
    // Pace over the active part of the block (at least 15 minutes, so the
    // first message doesn't look like a huge burn rate).
    let active = now.saturating_sub(b.start_ms).max(15 * 60_000);
    let tokens_h = b.tokens as f64 / (active as f64 / HOUR_MS as f64);
    let (burn, fc, out) = match (limit, used_pct) {
        (Some(l), Some(p)) => {
            let rate = tokens_h / l as f64 * 100.0;
            let (fc, out) = forecast(p, rate, now, reset);
            (Some(rate), fc, out)
        }
        _ => (Some(tokens_h), None, None),
    };
    Some(Quota {
        tool: Tool::Claude,
        window: "5h".into(),
        used_pct,
        used_tokens: Some(b.tokens),
        limit_tokens: limit,
        started_ms: b.start_ms,
        resets_at_ms: reset,
        burn_per_hour: burn,
        forecast_pct: fc,
        runs_out_ms: out,
        source: QuotaSource::Estimated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(at_ms: u64, tokens: u64) -> UsageEvent {
        UsageEvent { at_ms, tokens }
    }

    #[test]
    fn blocks_start_on_the_hour() {
        let h = HOUR_MS;
        let b = blocks(&[ev(10 * h + 30 * 60_000, 5), ev(12 * h, 5), ev(16 * h, 1)]);
        assert_eq!(b.len(), 2);
        assert_eq!(b[0].start_ms, 10 * h);
        assert_eq!(b[0].end_ms, 15 * h);
        assert_eq!(b[0].tokens, 10);
        assert_eq!(b[1].start_ms, 16 * h);
    }

    #[test]
    fn claude_estimate_with_history() {
        let h = HOUR_MS;
        // Yesterday's block used 1000; now 250 used in 1 hour.
        let events = [ev(h, 1000), ev(100 * h, 250)];
        let now = 101 * h;
        let q = claude_quota(&events, now, 0, None).unwrap();
        assert_eq!(q.limit_tokens, Some(1000));
        assert_eq!(q.used_pct, Some(25.0));
        assert_eq!(q.resets_at_ms, 105 * h);
        // 25%/h for 4 more hours = 125% -> runs out after 3 hours.
        assert_eq!(q.burn_per_hour, Some(25.0));
        assert_eq!(q.forecast_pct, Some(125.0));
        assert_eq!(q.runs_out_ms, Some(104 * h));
        // Explicit limit wins.
        let q = claude_quota(&events, now, 500, None).unwrap();
        assert_eq!(q.used_pct, Some(50.0));
    }

    #[test]
    fn claude_without_history_or_activity() {
        let h = HOUR_MS;
        let q = claude_quota(&[ev(100 * h, 250)], 101 * h, 0, None).unwrap();
        assert_eq!(q.used_pct, None);
        assert_eq!(q.burn_per_hour, Some(250.0));
        let q = claude_quota(&[], 101 * h, 0, None).unwrap();
        assert_eq!(q.resets_at_ms, 0);
        let q = claude_quota(&[], 101 * h, 0, Some(103 * h)).unwrap();
        assert_eq!(q.used_pct, Some(100.0));
        assert_eq!(q.resets_at_ms, 103 * h);
    }

    #[test]
    fn codex_readings() {
        let m = 60_000;
        let s = |at, pct, reset| LimitSample {
            at_ms: at,
            name: "primary".into(),
            used_pct: pct,
            window_min: 300,
            resets_at_ms: reset,
        };
        let samples = vec![s(0, 10.0, 300 * m), s(30 * m, 20.0, 300 * m)];
        let q = &codex_quotas(&samples, 30 * m)[0];
        assert_eq!(q.window, "5h");
        assert_eq!(q.used_pct, Some(20.0));
        assert_eq!(q.burn_per_hour, Some(20.0));
        // 4.5 h left at 20%/h -> 110% -> runs out in 4 h.
        assert_eq!(q.forecast_pct, Some(110.0));
        assert_eq!(q.runs_out_ms, Some(30 * m + 240 * m));
        // After the reset the old reading no longer counts.
        let q = &codex_quotas(&samples, 301 * m)[0];
        assert_eq!(q.used_pct, Some(0.0));
        assert_eq!(q.resets_at_ms, 600 * m);
        assert_eq!(window_label(10_080), "weekly");
    }
}
