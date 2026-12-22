import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { checkCode, spaced } from "./checkcode.ts";
import { b64url, fromB64url } from "./b64.ts";

test("check code matches the Rust implementation (shared vector)", async () => {
  const fill = (n: number, v: number) => new Uint8Array(n).fill(v);
  const got = await checkCode(fill(16, 1), fill(32, 2), fill(16, 3), fill(16, 4));
  const want = readFileSync(new URL("./checkcode.vector", import.meta.url), "utf8").trim();
  assert.equal(got, want);
});

test("spaced", () => {
  assert.equal(spaced("012345"), "012 345");
});

test("base64url roundtrip", () => {
  const b = new Uint8Array([0, 255, 62, 63, 1, 2, 3]);
  const s = b64url(b);
  assert.ok(!/[+/=]/.test(s));
  assert.deepEqual(fromB64url(s), b);
});
