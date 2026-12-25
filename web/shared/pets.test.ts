import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { CHARACTER_IDS, lookOf, mix, parsePet, randomLook, zoneAt } from "./pets.ts";

test("bad settings fall back to the character's own", () => {
  const b = parsePet({ character: "nobody", color: "red;}", wear: "tank", name: "  ", sleep_min: 999, lines: "hi\n\n there " });
  assert.equal(b.character, CHARACTER_IDS[0]);
  assert.deepEqual(b.look, lookOf(CHARACTER_IDS[0]));
  assert.equal(b.name, "");
  assert.equal(b.sleep_min, 120);
  assert.deepEqual(b.lines, ["hi", "there"]);
});
test("every character is complete, named and has valid colours", () => {
  const words = JSON.parse(readFileSync(new URL("./i18n/en.json", import.meta.url), "utf8"));
  for (const id of CHARACTER_IDS) {
    const l = lookOf(id) as unknown as Record<string, unknown>;
    for (const [k, v] of Object.entries(l)) if (/color/.test(k)) assert.match(String(v), /^#[0-9a-f]{6}$/, `${id} ${k}`);
    assert.ok(words[`pet.char.${id}`], id);
  }
});
test("ears and paws follow a changed body colour", () => {
  const plain = CHARACTER_IDS.find((id) => lookOf(id).ear_color === lookOf(id).color)!;
  assert.equal(parsePet({ character: plain, color: "#112233" }).look.ear_color, "#112233");
});
test("a random look is always valid", () => {
  for (const r of [0, 0.5, 0.9999]) {
    const c = randomLook(() => r);
    const b = parsePet(c);
    const got = { ...b.look, scene: b.scene } as unknown as Record<string, string>;
    for (const k of Object.keys(c)) assert.equal(got[k], c[k]);
  }
});
test("colour mixing and zones", () => {
  assert.equal(mix("#000000", "#ffffff", 0.5), "#808080");
  assert.equal(zoneAt(158, 160), "eye");
  assert.equal(zoneAt(200, 90), "head");
  assert.equal(zoneAt(122, 205), "cheek");
  assert.equal(zoneAt(200, 235), "belly");
});
