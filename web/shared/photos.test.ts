import { test } from "node:test";
import assert from "node:assert/strict";
import { delaySeconds, playOrder, splitDelay } from "./photos.ts";
import { BASE_FRAME, FRAME_STYLES, findFrame, framePx, newFrameId, PRESETS } from "./frames.ts";

test("play order", () => {
  assert.deepEqual(playOrder(3, false), [0, 1, 2]);
  assert.deepEqual(playOrder(0, true), []);
  const s = playOrder(50, true);
  assert.deepEqual([...s].sort((a, b) => a - b), playOrder(50, false));
  for (let i = 0; i < 50; i++) assert.notEqual(playOrder(3, true, 1)[0], 1);
  assert.deepEqual(playOrder(1, true, 0), [0]);
});

test("delay", () => {
  assert.equal(delaySeconds(undefined), 30);
  assert.equal(delaySeconds("x"), 30);
  assert.equal(delaySeconds(1), 3);
  assert.equal(delaySeconds(1e9), 86_400);
  assert.deepEqual(splitDelay(90), { n: 90, unit: "s" });
  assert.deepEqual(splitDelay(120), { n: 2, unit: "m" });
  assert.deepEqual(splitDelay(7200), { n: 2, unit: "h" });
});

test("frames", () => {
  for (const p of PRESETS) {
    assert.ok(FRAME_STYLES.includes(p.style));
    for (const c of [p.color, p.color2, p.mat_color]) assert.match(c, /^#[0-9a-f]{6}$/);
    assert.ok(p.width <= 25 && p.mat <= 25 && p.bottom <= 25 && p.radius <= 50);
  }
  assert.equal(new Set(PRESETS.map((p) => p.id)).size, PRESETS.length);
  const own = [{ ...BASE_FRAME, id: "my-1", name: "Mine" }];
  assert.equal(findFrame("my-1", own)?.name, "Mine");
  assert.equal(findFrame("oak", own)?.style, "wood");
  assert.equal(findFrame("gone", own), null);
  assert.equal(findFrame("", undefined), null);
  assert.equal(newFrameId(own), "my-2");
  assert.equal(framePx({ ...BASE_FRAME, width: 10 }, 400, 200).width, 20);
});
