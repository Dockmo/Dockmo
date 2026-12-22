import test from "node:test";
import assert from "node:assert/strict";
import {
  countdownParts, dayKey, focusStreak, lastDays, parseLocalDate, prayerTimes, timeProgress, wordTime,
} from "./everyday.ts";

const hm = (d: Date | null) => (d ? d.getHours() * 60 + d.getMinutes() : -1);

test("word clock", () => {
  assert.equal(wordTime(3, 0), "three o'clock");
  assert.equal(wordTime(3, 15), "quarter past three");
  assert.equal(wordTime(3, 30), "half past three");
  assert.equal(wordTime(3, 40), "twenty to four");
  assert.equal(wordTime(11, 58), "twelve o'clock");
  assert.equal(wordTime(0, 5), "five past twelve");
  assert.equal(wordTime(23, 45), "quarter to twelve");
});

test("prayer times for Makkah at the March equinox are plausible", () => {
  // Makkah 21.4225N 39.8262E, UTC+3. Published tables give about:
  // Fajr 05:00, sunrise 06:15, Dhuhr 12:20, Asr 15:40, Maghrib 18:25, Isha 19:55.
  const p = prayerTimes({ y: 2026, m: 3, d: 20 }, 21.4225, 39.8262, 3, "makkah");
  const near = (got: Date | null, h: number, m: number) => assert.ok(Math.abs(hm(got) - (h * 60 + m)) <= 12, `${hm(got)} vs ${h}:${m}`);
  near(p.fajr, 5, 0);
  near(p.sunrise, 6, 15);
  near(p.dhuhr, 12, 20);
  near(p.asr, 15, 40);
  near(p.maghrib, 18, 25);
  near(p.isha, 19, 55);
});

test("hanafi asr is later", () => {
  const a = prayerTimes({ y: 2026, m: 6, d: 1 }, 40, 30, 3, "mwl", "standard").asr!;
  const b = prayerTimes({ y: 2026, m: 6, d: 1 }, 40, 30, 3, "mwl", "hanafi").asr!;
  assert.ok(b.getTime() > a.getTime());
});

test("polar summer has no fajr", () => {
  assert.equal(prayerTimes({ y: 2026, m: 6, d: 21 }, 69.6, 18.9, 2, "mwl").fajr, null);
});

test("time progress", () => {
  const p = timeProgress(new Date(2026, 0, 1, 12, 0)); // a Thursday
  assert.ok(Math.abs(p.day - 0.5) < 1e-9);
  assert.ok(Math.abs(p.week - (3.5 / 7)) < 1e-9);
  assert.ok(Math.abs(p.month - 0.5 / 31) < 1e-9);
  assert.ok(p.year > 0 && p.year < 0.01);
});

test("countdown", () => {
  const a = Date.UTC(2026, 0, 2, 3, 4, 5);
  const b = Date.UTC(2026, 0, 1, 0, 0, 0);
  assert.deepEqual(countdownParts(a, b), { past: false, days: 1, hours: 3, minutes: 4, seconds: 5 });
  assert.equal(countdownParts(b, a).past, true);
});

test("parse local date", () => {
  assert.equal(new Date(parseLocalDate("2027-01-31T18:30")!).getHours(), 18);
  assert.equal(parseLocalDate("2027-02-31"), null);
  assert.equal(parseLocalDate("nope"), null);
});

test("focus history", () => {
  const now = new Date(2026, 11, 21);
  const h = { [dayKey(now)]: 2, [dayKey(new Date(2026, 11, 20))]: 1, [dayKey(new Date(2026, 11, 18))]: 4 };
  assert.equal(focusStreak(h, now), 2);
  assert.deepEqual(lastDays(h, now, 3).map((d) => d.n), [0, 1, 2]);
  assert.equal(focusStreak({}, now), 0);
});

import { groupAgenda, parseEventTime } from "./everyday.ts";

test("event times", () => {
  assert.equal(parseEventTime("2026-12-25")!.allDay, true);
  assert.equal(new Date(parseEventTime("2026-12-25")!.ms).getDate(), 25);
  assert.equal(new Date(parseEventTime("2026-12-22T09:30")!.ms).getHours(), 9);
  assert.equal(parseEventTime("2026-12-22T09:00:00Z")!.ms, Date.UTC(2026, 11, 22, 9));
  assert.equal(parseEventTime("soon"), null);
});

test("agenda grouping hides finished and far events", () => {
  const now = new Date(2026, 11, 21, 12, 0);
  const ev = (title: string, start: string, end: string | null = null, all_day = false) => ({ title, start, end, all_day, location: "" });
  const g = groupAgenda(
    [
      ev("done", "2026-12-21T09:00", "2026-12-21T10:00"),
      ev("later", "2026-12-21T15:00"),
      ev("holiday", "2026-12-25", "2026-12-26", true),
      ev("yesterday all-day", "2026-12-20", "2026-12-21", true),
      ev("far", "2027-02-01T10:00"),
    ],
    now,
    7,
    10,
  );
  assert.deepEqual(g.flatMap((d) => d.events.map((e) => e.title)), ["later", "holiday"]);
  assert.equal(g.length, 2);
  assert.equal(groupAgenda([ev("a", "2026-12-22T10:00"), ev("b", "2026-12-22T11:00")], now, 7, 1)[0].events.length, 1);
});

import { aqiBand, moonPhase } from "./everyday.ts";

test("moon phase", () => {
  // Known: new moon 2024-01-11 11:57 UTC, full moon 2024-01-25 17:54 UTC.
  assert.equal(moonPhase(new Date(Date.UTC(2024, 0, 11, 12))).name, "new");
  assert.equal(moonPhase(new Date(Date.UTC(2024, 0, 25, 18))).name, "full");
  assert.ok(moonPhase(new Date(Date.UTC(2024, 0, 25, 18))).lit > 0.97);
  assert.equal(moonPhase(new Date(Date.UTC(2024, 0, 18, 12))).name, "firstQuarter");
  assert.equal(aqiBand(30), 0);
  assert.equal(aqiBand(151), 3);
  assert.equal(aqiBand(500), 5);
});
