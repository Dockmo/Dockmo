import test from "node:test";
import assert from "node:assert/strict";
import { aim, CircleSpotter, crossness, DEFAULT_HOME, parseBreaks, parseHome, parseMouse } from "./gaze.ts";

const m = (x: number, y: number) => ({ x, y, a: 16 / 9 });

test("eyes point at the mouse", () => {
  const up = aim(m(0.5, 0), DEFAULT_HOME);
  assert.ok(up.y < -0.8 && Math.abs(up.x) < 0.01);
  // Phone to the right of the screen: everything is to its left.
  const left = aim(m(0.1, 0.5), { x: 1, y: 0.5 });
  assert.ok(left.x < -0.8 && Math.abs(left.y) < 0.01);
  for (const x of [0, 0.3, 1]) for (const y of [0, 0.7, 1]) assert.ok(Math.hypot(aim(m(x, y), DEFAULT_HOME).x, aim(m(x, y), DEFAULT_HOME).y) <= 1.0001);
});
test("mouse at the synced spot means looking straight at you", () => assert.deepEqual(aim(m(1, 0.4), { x: 1, y: 0.4 }), { x: 0, y: 0 }));
test("circles are noticed, straight lines are not", () => {
  const c = new CircleSpotter();
  let dizzy = 0;
  for (let i = 0; i < 100; i++) if (c.push(m(0.5 + 0.1 * Math.cos(i / 4), 0.5 + 0.15 * Math.sin(i / 4)), i * 50)) dizzy++;
  assert.equal(dizzy, 1);
  const s = new CircleSpotter();
  for (let i = 0; i < 200; i++) assert.equal(s.push(m(Math.abs(((i * 0.03) % 2) - 1), 0.5), i * 50), false);
});
test("it gets crosser the longer you sit", () => {
  assert.deepEqual([10, 49, 50, 58, 75].map((min) => crossness(min * 60, 50)), [0, 0, 1, 2, 3]);
});
test("bad values are ignored", () => {
  assert.equal(parseMouse(null), null);
  assert.equal(parseMouse({ x: "1", y: 0, a: 1 }), null);
  assert.equal(parseHome({ x: 1 }), null);
  assert.deepEqual(parseBreaks({ break_after: 9999, break_len: "x" }), { follow: true, breaks: true, break_after: 240, break_len: 5 });
  assert.equal(parseBreaks({ follow: false }).follow, false);
});
