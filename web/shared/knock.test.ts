import test from "node:test";
import assert from "node:assert/strict";
import { KnockDetector } from "./knock.ts";

/** Feeds 60 readings a second; `extra` adds a jolt (m/s²) at time t. */
function run(d: KnockDetector, ms: number, extra: (t: number) => number, touches: number[] = []) {
  const out: string[] = [];
  const left = [...touches];
  for (let t = 0; t <= ms; t += 1000 / 60) {
    while (left.length && left[0] <= t) d.touch(left.shift()!);
    const hum = Math.sin(t * 1.7) * 0.05;
    // Leaning on a stand: gravity is split over y and z.
    const r = d.push(hum, 7 + extra(t), 6.8 + hum, t);
    if (r) out.push(r);
  }
  return out;
}
/** A tap on the case: a jolt that rings out in a few hundredths of a second. */
const tap = (at: number, size: number) => (t: number) => (t >= at && t < at + 60 ? size * Math.exp(-(t - at) / 18) * Math.cos((t - at) / 5) : 0);

test("a still phone is quiet", () => assert.deepEqual(run(new KnockDetector(), 5000, () => 0), []));
test("one tap on the case is one knock", () => assert.deepEqual(run(new KnockDetector(), 3000, tap(1500, 4)), ["knock"]));
test("two taps are two knocks", () => {
  const a = tap(1500, 4), b = tap(1900, 4);
  assert.deepEqual(run(new KnockDetector(), 3000, (t) => a(t) + b(t)), ["knock", "knock"]);
});
test("touching the screen is not a knock", () => {
  assert.deepEqual(run(new KnockDetector(), 3000, tap(1500, 4), [1500]), []);
  // The touch event may reach the page a little after the jolt.
  assert.deepEqual(run(new KnockDetector(), 3000, tap(1500, 4), [1560]), []);
});
test("picking the phone up is not a knock", () => {
  assert.deepEqual(run(new KnockDetector(), 4000, (t) => (t > 1500 && t < 2500 ? 3 * Math.sin((t - 1500) / 60) + 2 : 0)), []);
});
test("shaking is a shake, once", () => {
  assert.deepEqual(run(new KnockDetector(), 5000, (t) => (t > 1500 && t < 3500 ? 16 * Math.sin((t - 1500) / 45) : 0)), ["shake"]);
});
test("sensitivity", () => {
  assert.deepEqual(run(new KnockDetector("low"), 3000, tap(1500, 2)), []);
  assert.deepEqual(run(new KnockDetector("high"), 3000, tap(1500, 2)), ["knock"]);
  assert.deepEqual(run(new KnockDetector("off"), 3000, tap(1500, 9)), []);
});
