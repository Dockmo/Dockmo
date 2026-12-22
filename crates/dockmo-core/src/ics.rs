//! A small reader for local `.ics` calendar files (iCalendar, RFC 5545).
//!
//! It covers what an agenda needs: titles, start and end, all-day events,
//! location, and the common repeat rules (daily, weekly with days, monthly,
//! yearly, with interval, count, until and excluded dates). Time zones are
//! not converted: a time with `Z` is UTC, any other time is shown as the
//! wall-clock time written in the file.

use serde::Serialize;

/// A calendar date with no time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Date {
    pub y: i32,
    pub m: u32,
    pub d: u32,
}

/// Days since 1970-01-01 (proleptic Gregorian).
pub fn days_from_civil(y: i32, m: u32, d: u32) -> i64 {
    let y = i64::from(y) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (i64::from(m) + 9) % 12;
    let doy = (153 * mp + 2) / 5 + i64::from(d) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(z: i64) -> Date {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    Date {
        y: (y + i64::from(m <= 2)) as i32,
        m,
        d,
    }
}

fn days_in_month(y: i32, m: u32) -> u32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        _ if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        _ => 28,
    }
}

impl Date {
    pub fn days(self) -> i64 {
        days_from_civil(self.y, self.m, self.d)
    }
    /// 0 = Monday .. 6 = Sunday.
    pub fn weekday(self) -> u32 {
        (self.days() + 3).rem_euclid(7) as u32
    }
}

/// A start or end: a day, or a day with a time (and whether it is UTC).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct When {
    pub date: Date,
    /// Seconds since midnight; `None` for all-day.
    pub secs: Option<u32>,
    pub utc: bool,
}

impl When {
    fn shifted(self, days: i64) -> When {
        When {
            date: civil_from_days(self.date.days() + days),
            ..self
        }
    }

    /// "2026-12-21" (all day), "2026-12-21T09:00" (wall clock) or
    /// "2026-12-21T09:00:00Z" (UTC). JavaScript's `Date` reads all three.
    pub fn iso(self) -> String {
        let d = format!("{:04}-{:02}-{:02}", self.date.y, self.date.m, self.date.d);
        match self.secs {
            None => d,
            Some(s) if self.utc => format!("{d}T{:02}:{:02}:{:02}Z", s / 3600, s / 60 % 60, s % 60),
            Some(s) => format!("{d}T{:02}:{:02}", s / 3600, s / 60 % 60),
        }
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct Event {
    pub title: String,
    pub start: String,
    pub end: Option<String>,
    pub all_day: bool,
    pub location: String,
}

#[derive(Clone, Debug, Default)]
struct Rule {
    freq: String,
    interval: i64,
    count: Option<u32>,
    until: Option<When>,
    by_day: Vec<u32>,
}

#[derive(Clone, Debug)]
struct Raw {
    title: String,
    location: String,
    start: When,
    end: Option<When>,
    rule: Option<Rule>,
    exdates: Vec<Date>,
}

/// Joins folded lines (continuations start with a space or tab).
fn unfold(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        if (line.starts_with(' ') || line.starts_with('\t')) && !out.is_empty() {
            out.last_mut().unwrap().push_str(&line[1..]);
        } else {
            out.push(line.trim_end_matches('\r').to_string());
        }
    }
    out
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut it = s.chars();
    while let Some(c) = it.next() {
        if c == '\\' {
            match it.next() {
                Some('n' | 'N') => out.push(' '),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_when(value: &str, params: &str) -> Option<When> {
    let v = value.trim();
    let digits = |r: std::ops::Range<usize>| v.get(r)?.parse::<u32>().ok();
    let date = Date {
        y: digits(0..4)? as i32,
        m: digits(4..6)?,
        d: digits(6..8)?,
    };
    if date.m == 0 || date.m > 12 || date.d == 0 || date.d > days_in_month(date.y, date.m) {
        return None;
    }
    let all_day = params.to_ascii_uppercase().contains("VALUE=DATE") && !v.contains('T');
    if all_day || !v.contains('T') {
        return Some(When {
            date,
            secs: None,
            utc: false,
        });
    }
    let secs = digits(9..11)? * 3600 + digits(11..13)? * 60 + digits(13..15).unwrap_or(0);
    Some(When {
        date,
        secs: Some(secs),
        utc: v.ends_with('Z'),
    })
}

fn weekday_code(s: &str) -> Option<u32> {
    let code = s.trim_start_matches(|c: char| c.is_ascii_digit() || c == '+' || c == '-');
    ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
        .iter()
        .position(|d| *d == code)
        .map(|i| i as u32)
}

fn parse_rule(v: &str) -> Rule {
    let mut r = Rule {
        interval: 1,
        ..Default::default()
    };
    for part in v.split(';') {
        let Some((k, val)) = part.split_once('=') else {
            continue;
        };
        match k.to_ascii_uppercase().as_str() {
            "FREQ" => r.freq = val.to_ascii_uppercase(),
            "INTERVAL" => r.interval = val.parse().unwrap_or(1).clamp(1, 1000),
            "COUNT" => r.count = val.parse().ok(),
            "UNTIL" => r.until = parse_when(val, ""),
            "BYDAY" => r.by_day = val.split(',').filter_map(weekday_code).collect(),
            _ => {}
        }
    }
    r
}

fn parse_raw(lines: &[String]) -> Option<Raw> {
    let (mut title, mut location) = (String::new(), String::new());
    let (mut start, mut end, mut rule) = (None, None, None);
    let mut exdates = Vec::new();
    for line in lines {
        let Some((head, value)) = line.split_once(':') else {
            continue;
        };
        let (name, params) = head.split_once(';').unwrap_or((head, ""));
        match name.to_ascii_uppercase().as_str() {
            "SUMMARY" => title = unescape(value),
            "LOCATION" => location = unescape(value),
            "DTSTART" => start = parse_when(value, params),
            "DTEND" => end = parse_when(value, params),
            "RRULE" => rule = Some(parse_rule(value)),
            "EXDATE" => exdates.extend(
                value
                    .split(',')
                    .filter_map(|v| parse_when(v, params).map(|w| w.date)),
            ),
            _ => {}
        }
    }
    Some(Raw {
        title,
        location,
        start: start?,
        end,
        rule,
        exdates,
    })
}

/// Start dates of a repeating event that fall in `[from, to]` (day numbers).
fn occurrences(raw: &Raw, from: i64, to: i64) -> Vec<i64> {
    let first = raw.start.date;
    let Some(rule) = &raw.rule else {
        let d = first.days();
        return if d >= from && d <= to {
            vec![d]
        } else {
            vec![]
        };
    };
    // UNTIL is inclusive: a last day whose start time is after UNTIL's time
    // of day does not count.
    let until = rule
        .until
        .map_or(i64::MAX, |u| match (u.secs, raw.start.secs) {
            (Some(us), Some(ss)) if us < ss => u.date.days() - 1,
            _ => u.date.days(),
        });
    let limit = to.min(until);
    let mut out = Vec::new();
    let mut n: u32 = 0; // occurrences so far (for COUNT)
    let mut push = |d: i64, out: &mut Vec<i64>| -> bool {
        if d < first.days() || d > limit {
            return d <= limit;
        }
        n += 1;
        if rule.count.is_some_and(|c| n > c) {
            return false;
        }
        if d >= from {
            out.push(d);
        }
        true
    };
    match rule.freq.as_str() {
        "DAILY" => {
            let mut d = first.days();
            let mut guard = 0;
            while d <= limit && guard < 20_000 {
                if !push(d, &mut out) {
                    break;
                }
                d += rule.interval;
                guard += 1;
            }
        }
        "WEEKLY" => {
            let days: Vec<u32> = if rule.by_day.is_empty() {
                vec![first.weekday()]
            } else {
                let mut v = rule.by_day.clone();
                v.sort_unstable();
                v
            };
            // Monday of the week that holds the first occurrence.
            let mut week = first.days() - i64::from(first.weekday());
            let mut guard = 0;
            'weeks: while week <= limit && guard < 5_000 {
                for wd in &days {
                    let d = week + i64::from(*wd);
                    if d >= first.days() && !push(d, &mut out) {
                        break 'weeks;
                    }
                }
                week += 7 * rule.interval;
                guard += 1;
            }
        }
        "MONTHLY" | "YEARLY" => {
            let step = if rule.freq == "MONTHLY" {
                rule.interval
            } else {
                rule.interval * 12
            };
            let mut k: i64 = 0;
            while k < 3_000 {
                let total = i64::from(first.y) * 12 + i64::from(first.m) - 1 + k * step;
                let (y, m) = (
                    (total.div_euclid(12)) as i32,
                    (total.rem_euclid(12)) as u32 + 1,
                );
                k += 1;
                // A 31st that does not exist in this month is skipped.
                if first.d > days_in_month(y, m) {
                    continue;
                }
                let d = Date { y, m, d: first.d }.days();
                if d > limit {
                    break;
                }
                if !push(d, &mut out) {
                    break;
                }
            }
        }
        _ => {}
    }
    out
}

/// Events starting between `from_day` and `to_day` (days since 1970-01-01),
/// sorted by start. At most `max` are returned.
pub fn upcoming(text: &str, from_day: i64, to_day: i64, max: usize) -> Vec<Event> {
    let mut events = Vec::new();
    let lines = unfold(text);
    let mut cur: Option<Vec<String>> = None;
    for line in lines {
        let up = line.to_ascii_uppercase();
        if up == "BEGIN:VEVENT" {
            cur = Some(Vec::new());
        } else if up == "END:VEVENT" {
            if let Some(block) = cur.take() {
                if let Some(raw) = parse_raw(&block) {
                    events.extend(expand(&raw, from_day, to_day));
                }
            }
        } else if let Some(b) = cur.as_mut() {
            if b.len() < 200 {
                b.push(line);
            }
        }
        if events.len() > 5_000 {
            break;
        }
    }
    events.sort_by(|a: &(String, Event), b| a.0.cmp(&b.0));
    events.into_iter().take(max).map(|(_, e)| e).collect()
}

fn expand(raw: &Raw, from: i64, to: i64) -> Vec<(String, Event)> {
    let span = raw
        .end
        .map(|e| e.date.days() - raw.start.date.days())
        .unwrap_or(0);
    // Include events that began earlier but are still running at `from`.
    let all_day = raw.start.secs.is_none();
    let back = if all_day { span.max(1) - 1 } else { span };
    let mut out = Vec::new();
    for d in occurrences(raw, from - back, to) {
        let date = civil_from_days(d);
        if raw.exdates.contains(&date) {
            continue;
        }
        let start = raw.start.shifted(d - raw.start.date.days());
        let end = raw.end.map(|e| e.shifted(d - raw.start.date.days()));
        // An all-day event's DTEND is the day after its last day.
        if all_day && end.is_some_and(|e| e.date.days() <= from) {
            continue;
        }
        if all_day && d < from && span <= 1 {
            continue;
        }
        let key = format!(
            "{}{:06}",
            start.date.days() + 1_000_000,
            start.secs.unwrap_or(0)
        );
        out.push((
            key,
            Event {
                title: if raw.title.is_empty() {
                    "(no title)".into()
                } else {
                    raw.title.clone()
                },
                start: start.iso(),
                end: end.map(When::iso),
                all_day,
                location: raw.location.clone(),
            },
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u32, d: u32) -> i64 {
        days_from_civil(y, m, d)
    }

    #[test]
    fn civil_round_trip_and_weekday() {
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        assert_eq!(
            civil_from_days(day(2026, 12, 21)),
            Date {
                y: 2026,
                m: 12,
                d: 21
            }
        );
        assert_eq!(
            Date {
                y: 2026,
                m: 12,
                d: 21
            }
            .weekday(),
            0
        ); // a Monday
        assert_eq!(
            Date {
                y: 2024,
                m: 2,
                d: 29
            }
            .weekday(),
            3
        ); // Thursday
    }

    #[test]
    fn plain_and_all_day_events() {
        let ics = "BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:Dentist\\, Dr. Lee\r\nDTSTART:20261222T093000\r\nDTEND:20261222T101500\r\nLOCATION:Main St\r\nEND:VEVENT\r\n\
BEGIN:VEVENT\r\nSUMMARY:Holiday\r\nDTSTART;VALUE=DATE:20261225\r\nDTEND;VALUE=DATE:20261226\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n";
        let ev = upcoming(ics, day(2026, 12, 21), day(2026, 12, 31), 10);
        assert_eq!(ev.len(), 2);
        assert_eq!(ev[0].title, "Dentist, Dr. Lee");
        assert_eq!(ev[0].start, "2026-12-22T09:30");
        assert_eq!(ev[0].location, "Main St");
        assert!(ev[1].all_day);
        assert_eq!(ev[1].start, "2026-12-25");
    }

    #[test]
    fn folded_lines_and_utc() {
        let ics =
            "BEGIN:VEVENT\nSUMMARY:A very long\n  title\nDTSTART:20261222T090000Z\nEND:VEVENT\n";
        let ev = upcoming(ics, day(2026, 12, 21), day(2026, 12, 31), 10);
        assert_eq!(ev[0].title, "A very long title");
        assert_eq!(ev[0].start, "2026-12-22T09:00:00Z");
    }

    #[test]
    fn weekly_rule_with_days_count_and_exdate() {
        let ics = "BEGIN:VEVENT\nSUMMARY:Gym\nDTSTART:20261221T180000\nRRULE:FREQ=WEEKLY;BYDAY=MO,WE;COUNT=4\nEXDATE:20261223T180000\nEND:VEVENT\n";
        let ev = upcoming(ics, day(2026, 12, 21), day(2027, 2, 1), 20);
        let starts: Vec<_> = ev.iter().map(|e| e.start.as_str()).collect();
        // Occurrences: Dec 21, 23 (excluded), 28, 30.
        assert_eq!(
            starts,
            ["2026-12-21T18:00", "2026-12-28T18:00", "2026-12-30T18:00"]
        );
    }

    #[test]
    fn daily_until_and_monthly_skip() {
        let ics = "BEGIN:VEVENT\nSUMMARY:Pill\nDTSTART:20261220T080000\nRRULE:FREQ=DAILY;UNTIL=20261223T000000Z\nEND:VEVENT\n\
BEGIN:VEVENT\nSUMMARY:Rent\nDTSTART:20261031T090000\nRRULE:FREQ=MONTHLY\nEND:VEVENT\n";
        let ev = upcoming(ics, day(2026, 12, 21), day(2027, 3, 1), 50);
        let pills = ev.iter().filter(|e| e.title == "Pill").count();
        assert_eq!(pills, 2); // Dec 21 and 22 (23 is after UNTIL's midnight)
        let rent: Vec<_> = ev
            .iter()
            .filter(|e| e.title == "Rent")
            .map(|e| e.start.as_str())
            .collect();
        // 31st only exists in some months; Nov and Feb and Apr are skipped.
        assert_eq!(rent, ["2026-12-31T09:00", "2027-01-31T09:00"]);
    }

    #[test]
    fn yearly_birthday_and_limits() {
        let ics = "BEGIN:VEVENT\nSUMMARY:Birthday\nDTSTART;VALUE=DATE:19900105\nRRULE:FREQ=YEARLY\nEND:VEVENT\n";
        let ev = upcoming(ics, day(2026, 12, 21), day(2027, 1, 31), 10);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].start, "2027-01-05");
        assert!(upcoming(ics, day(2026, 12, 21), day(2027, 1, 31), 0).is_empty());
    }

    #[test]
    fn garbage_is_ignored() {
        assert!(upcoming("not a calendar\nDTSTART:zzz", 0, 100, 5).is_empty());
        assert!(upcoming("BEGIN:VEVENT\nDTSTART:20261301\nEND:VEVENT", 0, 100_000, 5).is_empty());
    }
}
