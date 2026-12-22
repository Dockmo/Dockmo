import { test } from "node:test";
import assert from "node:assert/strict";
import { backoffDelay, BACKOFF_MAX_MS } from "./backoff.ts";

test("grows and caps", () => {
  const mid = () => 0.5; // no jitter
  assert.equal(backoffDelay(0, mid), 500);
  assert.equal(backoffDelay(1, mid), 1000);
  assert.equal(backoffDelay(3, mid), 4000);
  assert.equal(backoffDelay(20, mid), BACKOFF_MAX_MS);
});

test("jitter stays within 20 % and under the cap", () => {
  for (let i = 0; i < 200; i++) {
    const d = backoffDelay(2);
    assert.ok(d >= 1600 && d <= 2400, String(d));
    assert.ok(backoffDelay(30) <= BACKOFF_MAX_MS);
  }
});
