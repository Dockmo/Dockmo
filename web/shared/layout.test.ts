import { test } from "node:test";
import assert from "node:assert/strict";
import { formatBytes, formatDuration, formatTokens, inWindow, layoutTopics, topicsFor } from "./layout.ts";

test("night window wraps midnight", () => {
  const at = (h: number, m = 0) => new Date(2026, 0, 1, h, m);
  assert.equal(inWindow(at(23), "22:00", "07:00"), true);
  assert.equal(inWindow(at(3), "22:00", "07:00"), true);
  assert.equal(inWindow(at(7), "22:00", "07:00"), false);
  assert.equal(inWindow(at(12), "22:00", "07:00"), false);
  assert.equal(inWindow(at(13), "12:30", "14:00"), true);
});

test("formats", () => {
  assert.equal(formatBytes(512), "512 B");
  assert.equal(formatBytes(1536), "1.5 KB");
  assert.equal(formatBytes(3 * 1024 ** 3), "3.0 GB");
  assert.equal(formatDuration(65), "1:05");
  assert.equal(formatDuration(3725), "1:02:05");
});

test("topics per page", () => {
  const page = {
    id: "p", name: "P", cols: 4, rows: 4,
    widgets: [
      { id: "a", kind: "cpu", x: 0, y: 0, w: 1, h: 1, config: {} },
      { id: "b", kind: "clock", x: 1, y: 0, w: 1, h: 1, config: {} },
      { id: "c", kind: "media", x: 2, y: 0, w: 1, h: 1, config: {} },
      { id: "d", kind: "cpu", x: 3, y: 0, w: 1, h: 1, config: {} },
    ],
  };
  assert.deepEqual(topicsFor(page), ["cpu", "media"]);
});

test("AI prompts follow the phone to every page", () => {
  const w = (id: string, kind: string) => ({ id, kind, x: 0, y: 0, w: 1, h: 1, config: {} });
  const p1 = { id: "p1", name: "1", cols: 4, rows: 4, widgets: [w("a", "cpu")] };
  const p2 = { id: "p2", name: "2", cols: 4, rows: 4, widgets: [w("b", "ai_prompts"), w("c", "ai_usage")] };
  const settings = {} as never;
  const l = { version: 1, home: "p1", pages: [p1, p2], settings };
  assert.deepEqual(layoutTopics(l, p1), ["ai_prompts", "cpu"]);
  assert.deepEqual(layoutTopics(l, p2), ["ai_prompts", "ai_usage"]);
  assert.deepEqual(layoutTopics({ ...l, pages: [p1] }, p1), ["cpu"]);
});

test("token counts", () => {
  assert.equal(formatTokens(950), "950");
  assert.equal(formatTokens(12_345), "12k");
  assert.equal(formatTokens(4_100), "4.1k");
  assert.equal(formatTokens(4_100_000), "4.1M");
});

import { formatValue, isEmpty, parseSource, widgetTopics } from "./layout.ts";

const W = (kind: string, config: Record<string, unknown> = {}) => ({ id: "w", kind, x: 0, y: 0, w: 1, h: 1, config });

test("value sources and topics", () => {
  assert.deepEqual(parseSource("weather.temp.max"), { topic: "ext.weather", key: "temp.max" });
  assert.equal(parseSource("Bad.key"), null);
  assert.equal(parseSource("../x.y"), null);
  assert.equal(parseSource("nokey"), null);
  assert.deepEqual(widgetTopics(W("value", { source: "t-home.temp" })), ["ext.t-home"]);
  assert.deepEqual(widgetTopics(W("addon", { addon: "hello" })), ["addons", "ext.hello"]);
  assert.deepEqual(widgetTopics(W("addon", { addon: "../x" })), ["addons"]);
  assert.deepEqual(widgetTopics(W("cpu")), ["cpu"]);
});

test("empty widgets", () => {
  const v = W("value", { source: "a.b" });
  assert.equal(isEmpty(v, {}), true);
  assert.equal(isEmpty(v, { "ext.a": { b: "" } }), true);
  assert.equal(isEmpty(v, { "ext.a": { b: 0 } }), false);
  assert.equal(isEmpty(W("media"), { media: null }), true);
  assert.equal(isEmpty(W("media"), { media: { title: "Song" } }), false);
  assert.equal(isEmpty(W("ai_sessions"), { ai_sessions: { sessions: [] } }), true);
  assert.equal(isEmpty(W("addon"), {}, true), true);
  assert.equal(isEmpty(W("cpu"), {}), false, "built-in stats never hide");
});

test("value formatting", () => {
  assert.equal(formatValue(21.456, 1, "°C"), "21.5 °C");
  assert.equal(formatValue(3.14159), "3.14");
  assert.equal(formatValue(true), "On");
  assert.equal(formatValue("<b>x</b>"), "<b>x</b>");
  assert.equal(formatValue({ a: 1 }), '{"a":1}');
});

import { formatRate, splitValue } from "./layout.ts";

test("splitValue separates number and unit so the unit can wrap", () => {
  assert.deepEqual(splitValue("352.8 KB/s"), ["352.8", "KB/s"]);
  assert.deepEqual(splitValue("12 ms"), ["12", "ms"]);
  assert.deepEqual(splitValue("1,024 MB"), ["1,024", "MB"]);
  assert.deepEqual(splitValue("–"), ["–"]);
  assert.deepEqual(splitValue("No reply"), ["No reply"]);
  for (const bps of [0, 683, 14_000, 352_800, 12_500_000]) {
    assert.equal(splitValue(formatRate(bps)).join(" "), formatRate(bps));
  }
});
