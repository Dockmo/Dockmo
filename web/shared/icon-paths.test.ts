import { test } from "node:test";
import assert from "node:assert/strict";
import { ICON_PATHS } from "./icon-paths.ts";

const NUM = /-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?/gi;

/** Arc args: rx ry rot large-arc sweep x y, where the two flags may be written as "01" with no gap. */
function arcNumbers(s: string): number[] {
  const out: number[] = [];
  let rest = s.trim();
  while (rest.length) {
    const k = out.length % 7;
    rest = rest.replace(/^[\s,]+/, "");
    if (!rest.length) break;
    if (k === 3 || k === 4) { out.push(Number(rest[0])); rest = rest.slice(1); continue; }
    const m = /^-?(?:\d+\.?\d*|\.\d+)(?:e-?\d+)?/i.exec(rest);
    if (!m) break;
    out.push(Number(m[0]));
    rest = rest.slice(m[0].length);
  }
  return out;
}

/** Endpoints of every path segment (arcs and curves by their end point; good enough for bounds). */
function points(d: string): Array<[number, number]> {
  const out: Array<[number, number]> = [];
  const re = /([MmLlHhVvCcSsQqTtAaZz])([^MmLlHhVvCcSsQqTtAaZz]*)/g;
  let x = 0, y = 0, sx = 0, sy = 0;
  const arity: Record<string, number> = { m: 2, l: 2, h: 1, v: 1, c: 6, s: 4, q: 4, t: 2, a: 7, z: 0 };
  for (const [, cmd, rest] of d.matchAll(re)) {
    const lc = cmd.toLowerCase();
    const rel = cmd === lc;
    const nums = lc === "a" ? arcNumbers(rest) : (rest.match(NUM) ?? []).map(Number);
    if (lc === "z") { x = sx; y = sy; continue; }
    const n = arity[lc];
    for (let i = 0; i + n <= nums.length; i += n) {
      const a = nums.slice(i, i + n);
      if (lc === "h") x = rel ? x + a[0] : a[0];
      else if (lc === "v") y = rel ? y + a[0] : a[0];
      else { const ex = a[n - 2], ey = a[n - 1]; x = rel ? x + ex : ex; y = rel ? y + ey : ey; }
      if (lc === "m" && i === 0) { sx = x; sy = y; }
      out.push([x, y]);
    }
  }
  return out;
}

test("every icon stays inside its 24x24 box (room for a 2 px stroke)", () => {
  for (const [name, d] of Object.entries(ICON_PATHS)) {
    for (const [x, y] of points(d)) {
      assert.ok(x >= 1 && x <= 23 && y >= 1 && y <= 23, `${name}: point ${x},${y} is outside 1..23`);
    }
  }
});

test("volume +/- signs sit clear of the speaker and are centred together", () => {
  // Speaker body ends at x=13. The sign must start past it with a gap.
  const sign = (d: string) => points(d.slice(d.indexOf("z") + 1));
  for (const name of ["vol-up", "vol-down"]) {
    const xs = sign(ICON_PATHS[name]).map(([x]) => x);
    assert.ok(Math.min(...xs) >= 14.5, `${name}: sign starts at x=${Math.min(...xs)}, touching the speaker`);
  }
  const up = sign(ICON_PATHS["vol-up"]);
  const vertX = up.filter(([, y]) => y === 9 || y === 15).map(([x]) => x);
  const horiz = up.filter(([, y]) => y === 12).map(([x]) => x);
  assert.equal(vertX[0], (Math.min(...horiz) + Math.max(...horiz)) / 2, "plus: vertical bar is not centred on the horizontal one");
});
