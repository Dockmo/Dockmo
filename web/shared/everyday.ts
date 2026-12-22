// Pure helpers for the everyday widgets: prayer times, word clock, time
// progress, countdowns. No network, no browser APIs, so they are unit tested.

const rad = (d: number) => (d * Math.PI) / 180;
const deg = (r: number) => (r * 180) / Math.PI;
const fix = (x: number, m: number) => ((x % m) + m) % m;

export type PrayerMethod = "mwl" | "isna" | "egypt" | "makkah" | "karachi";
export type Asr = "standard" | "hanafi";

/** Fajr and Isha sun angles (degrees below the horizon). Makkah's Isha is a
 * fixed 90 minutes after sunset. */
const METHODS: Record<PrayerMethod, { fajr: number; isha: number; ishaMin?: number }> = {
  mwl: { fajr: 18, isha: 17 },
  isna: { fajr: 15, isha: 15 },
  egypt: { fajr: 19.5, isha: 17.5 },
  makkah: { fajr: 18.5, isha: 0, ishaMin: 90 },
  karachi: { fajr: 18, isha: 18 },
};
export const PRAYER_METHODS = Object.keys(METHODS) as PrayerMethod[];

export interface PrayerDay {
  fajr: Date | null;
  sunrise: Date | null;
  dhuhr: Date;
  asr: Date | null;
  maghrib: Date | null;
  isha: Date | null;
}

/** Sun declination (degrees) and equation of time (hours) for a day. */
export function sunPosition(julianDay: number): { dec: number; eqt: number } {
  const d = julianDay - 2451545;
  const g = fix(357.529 + 0.98560028 * d, 360);
  const q = fix(280.459 + 0.98564736 * d, 360);
  const l = fix(q + 1.915 * Math.sin(rad(g)) + 0.02 * Math.sin(rad(2 * g)), 360);
  const e = 23.439 - 0.00000036 * d;
  const ra = fix(deg(Math.atan2(Math.cos(rad(e)) * Math.sin(rad(l)), Math.cos(rad(l)))), 360) / 15;
  return { dec: deg(Math.asin(Math.sin(rad(e)) * Math.sin(rad(l)))), eqt: q / 15 - ra };
}

export function julianDay(y: number, m: number, d: number): number {
  if (m <= 2) {
    y -= 1;
    m += 12;
  }
  const a = Math.floor(y / 100);
  const b = 2 - a + Math.floor(a / 4);
  return Math.floor(365.25 * (y + 4716)) + Math.floor(30.6001 * (m + 1)) + d + b - 1524.5;
}

/**
 * Prayer times for a calendar day at a place, computed on the phone from the
 * sun's position. `tz` is the hours east of UTC for that place on that day.
 * Times at very high latitudes may not exist; those come back null.
 */
export function prayerTimes(
  date: { y: number; m: number; d: number },
  lat: number,
  lng: number,
  tz: number,
  method: PrayerMethod = "mwl",
  asr: Asr = "standard",
): PrayerDay {
  const mt = METHODS[method];
  // Sun position at local noon, good to about a minute.
  const { dec, eqt } = sunPosition(julianDay(date.y, date.m, date.d) + 0.5 - tz / 24);
  const noon = 12 + tz - lng / 15 - eqt;
  const angleTime = (altitude: number): number | null => {
    const c = (Math.sin(rad(altitude)) - Math.sin(rad(lat)) * Math.sin(rad(dec))) / (Math.cos(rad(lat)) * Math.cos(rad(dec)));
    return c < -1 || c > 1 ? null : deg(Math.acos(c)) / 15;
  };
  const before = (a: number): number | null => {
    const t = angleTime(-a);
    return t === null ? null : noon - t;
  };
  const after = (a: number): number | null => {
    const t = angleTime(-a);
    return t === null ? null : noon + t;
  };
  const factor = asr === "hanafi" ? 2 : 1;
  const asrAlt = deg(Math.atan(1 / (factor + Math.tan(rad(Math.abs(lat - dec))))));
  const at = (h: number | null): Date | null => {
    if (h === null || !Number.isFinite(h)) return null;
    const ms = Math.round(fix(h, 24) * 3600) * 1000;
    return new Date(new Date(date.y, date.m - 1, date.d).getTime() + ms);
  };
  const asrT = angleTime(asrAlt);
  const sunset = after(0.833);
  return {
    fajr: at(before(mt.fajr)),
    sunrise: at(before(0.833)),
    dhuhr: at(noon)!,
    asr: at(asrT === null ? null : noon + asrT),
    maghrib: at(sunset),
    isha: mt.ishaMin !== undefined ? at(sunset === null ? null : sunset + mt.ishaMin / 60) : at(after(mt.isha)),
  };
}

export type PrayerName = "fajr" | "sunrise" | "dhuhr" | "asr" | "maghrib" | "isha";
export const PRAYER_ORDER: PrayerName[] = ["fajr", "sunrise", "dhuhr", "asr", "maghrib", "isha"];

/** The next prayer (sunrise counts) after `now`, looking into tomorrow. */
export function nextPrayer(
  now: Date,
  lat: number,
  lng: number,
  method: PrayerMethod,
  asr: Asr,
): { name: PrayerName; at: Date } | null {
  for (let add = 0; add < 2; add++) {
    const day = new Date(now.getFullYear(), now.getMonth(), now.getDate() + add, 12);
    const tz = -day.getTimezoneOffset() / 60;
    const p = prayerTimes({ y: day.getFullYear(), m: day.getMonth() + 1, d: day.getDate() }, lat, lng, tz, method, asr);
    for (const name of PRAYER_ORDER) {
      const at = p[name];
      if (at && at.getTime() > now.getTime()) return { name, at };
    }
  }
  return null;
}

// ---------- word clock ----------

const ONES = [
  "twelve", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven",
];

/** "quarter past three", "twenty to five", "ten o'clock". Five-minute steps. */
export function wordTime(h: number, m: number): string {
  const hour = (x: number) => ONES[((x % 12) + 12) % 12];
  const r = Math.round(m / 5) * 5;
  if (r === 60 || r === 0) return `${hour(r === 60 ? h + 1 : h)} o'clock`;
  if (r === 30) return `half past ${hour(h)}`;
  if (r === 15) return `quarter past ${hour(h)}`;
  if (r === 45) return `quarter to ${hour(h + 1)}`;
  const words: Record<number, string> = { 5: "five", 10: "ten", 20: "twenty", 25: "twenty-five" };
  return r < 30 ? `${words[r]} past ${hour(h)}` : `${words[60 - r]} to ${hour(h + 1)}`;
}

// ---------- time progress and countdown ----------

export interface Progress {
  day: number;
  week: number;
  month: number;
  year: number;
}

/** How far through the day, week (Monday first), month and year `now` is, 0..1. */
export function timeProgress(now: Date): Progress {
  const y = now.getFullYear();
  const mo = now.getMonth();
  const d0 = new Date(y, mo, now.getDate());
  const day = (now.getTime() - d0.getTime()) / 86_400_000;
  const dow = (now.getDay() + 6) % 7;
  const daysInMonth = new Date(y, mo + 1, 0).getDate();
  const yearStart = new Date(y, 0, 1).getTime();
  const yearEnd = new Date(y + 1, 0, 1).getTime();
  return {
    day,
    week: (dow + day) / 7,
    month: (now.getDate() - 1 + day) / daysInMonth,
    year: (now.getTime() - yearStart) / (yearEnd - yearStart),
  };
}

export interface Parts {
  past: boolean;
  days: number;
  hours: number;
  minutes: number;
  seconds: number;
}

/** Time until (or since) a moment, split into days, hours, minutes, seconds. */
export function countdownParts(target: number, now: number): Parts {
  const diff = target - now;
  const past = diff < 0;
  let s = Math.floor(Math.abs(diff) / 1000);
  const days = Math.floor(s / 86400);
  s -= days * 86400;
  const hours = Math.floor(s / 3600);
  s -= hours * 3600;
  const minutes = Math.floor(s / 60);
  return { past, days, hours, minutes, seconds: s - minutes * 60 };
}

/** Parses "2027-01-31" or "2027-01-31T18:30" as local time; null if invalid. */
export function parseLocalDate(s: string): number | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})(?:[T ](\d{2}):(\d{2}))?$/.exec(s.trim());
  if (!m) return null;
  const [y, mo, d, h, mi] = [Number(m[1]), Number(m[2]), Number(m[3]), Number(m[4] ?? 0), Number(m[5] ?? 0)];
  const t = new Date(y, mo - 1, d, h, mi);
  return t.getFullYear() === y && t.getMonth() === mo - 1 && t.getDate() === d ? t.getTime() : null;
}

// ---------- focus history ----------

export type FocusHistory = Record<string, number>;

/** "2026-12-21" in local time. */
export function dayKey(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

/** The last `n` days (oldest first) with their focus-session counts. */
export function lastDays(h: FocusHistory, now: Date, n: number): { key: string; n: number }[] {
  return Array.from({ length: n }, (_, i) => {
    const key = dayKey(new Date(now.getFullYear(), now.getMonth(), now.getDate() - (n - 1 - i)));
    return { key, n: h[key] ?? 0 };
  });
}

/** Consecutive days with at least one session, ending today (or yesterday). */
export function focusStreak(h: FocusHistory, now: Date): number {
  let streak = 0;
  for (let i = 0; i < 400; i++) {
    const key = dayKey(new Date(now.getFullYear(), now.getMonth(), now.getDate() - i));
    if ((h[key] ?? 0) > 0) streak++;
    else if (i > 0) break;
  }
  return streak;
}

// ---------- agenda ----------

/** Reads an agenda time from the helper: "2026-12-25" (all day, local),
 * "2026-12-22T09:30" (wall clock, local) or "...Z" (UTC). */
export function parseEventTime(iso: string): { ms: number; allDay: boolean } | null {
  const m = /^(\d{4})-(\d{2})-(\d{2})(?:T(\d{2}):(\d{2})(?::(\d{2}))?(Z)?)?$/.exec(iso);
  if (!m) return null;
  const [y, mo, d] = [Number(m[1]), Number(m[2]) - 1, Number(m[3])];
  if (m[4] === undefined) return { ms: new Date(y, mo, d).getTime(), allDay: true };
  const [h, mi, s] = [Number(m[4]), Number(m[5]), Number(m[6] ?? 0)];
  return { ms: m[7] ? Date.UTC(y, mo, d, h, mi, s) : new Date(y, mo, d, h, mi, s).getTime(), allDay: false };
}

export interface AgendaEvent {
  title: string;
  start: string;
  end: string | null;
  all_day: boolean;
  location: string;
}

export interface AgendaDay {
  /** Midnight of the day, local. */
  day: number;
  events: { title: string; location: string; ms: number; endMs: number | null; allDay: boolean }[];
}

/** Groups events by local day for the next `days` days, dropping events that
 * already ended. Returns at most `max` events in total. */
export function groupAgenda(events: AgendaEvent[], now: Date, days: number, max: number): AgendaDay[] {
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const last = new Date(now.getFullYear(), now.getMonth(), now.getDate() + days).getTime();
  const rows: { title: string; location: string; ms: number; endMs: number | null; allDay: boolean }[] = [];
  for (const e of events) {
    const s = parseEventTime(e.start);
    if (!s) continue;
    const endMs = e.end ? (parseEventTime(e.end)?.ms ?? null) : null;
    // All-day events end at the start of the day after their last day.
    const over = s.allDay ? (endMs ?? s.ms + 86_400_000) <= today : (endMs ?? s.ms) < now.getTime();
    if (over || s.ms >= last) continue;
    rows.push({ title: e.title, location: e.location, ms: s.ms, endMs, allDay: s.allDay });
  }
  rows.sort((a, b) => a.ms - b.ms);
  const out: AgendaDay[] = [];
  for (const r of rows.slice(0, max)) {
    const d = new Date(r.ms);
    const day = Math.max(today, new Date(d.getFullYear(), d.getMonth(), d.getDate()).getTime());
    const g = out.find((x) => x.day === day);
    if (g) g.events.push(r);
    else out.push({ day, events: [r] });
  }
  return out;
}

// ---------- moon ----------

const SYNODIC = 29.530588853;
/** A new moon: 2000-01-06 18:14 UTC. */
const NEW_MOON_MS = Date.UTC(2000, 0, 6, 18, 14);

export type MoonName = "new" | "waxingCrescent" | "firstQuarter" | "waxingGibbous" | "full" | "waningGibbous" | "lastQuarter" | "waningCrescent";

/** Moon age in days (0 = new), the lit fraction (0..1) and the phase name.
 * Mean-cycle maths: right to within about half a day. */
export function moonPhase(now: Date): { age: number; lit: number; name: MoonName } {
  const age = (((now.getTime() - NEW_MOON_MS) / 86_400_000) % SYNODIC + SYNODIC) % SYNODIC;
  const lit = (1 - Math.cos((2 * Math.PI * age) / SYNODIC)) / 2;
  const names: MoonName[] = ["new", "waxingCrescent", "firstQuarter", "waxingGibbous", "full", "waningGibbous", "lastQuarter", "waningCrescent"];
  return { age, lit, name: names[Math.floor(((age / SYNODIC) * 8 + 0.5) % 8)] };
}

/** US air quality index bands: 0 good .. 5 hazardous. */
export function aqiBand(aqi: number): number {
  return aqi <= 50 ? 0 : aqi <= 100 ? 1 : aqi <= 150 ? 2 : aqi <= 200 ? 3 : aqi <= 300 ? 4 : 5;
}
