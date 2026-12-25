import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { FACE_IDS, FACES, parseFace } from "./deskbot.ts";

test("faces are named and have valid colours", () => {
  const words = JSON.parse(readFileSync(new URL("./i18n/en.json", import.meta.url), "utf8"));
  for (const id of FACE_IDS) {
    assert.ok(words[`face.id.${id}`], id);
    assert.deepEqual(parseFace({ face: id }).look, FACES[id]);
    assert.match(FACES[id].skin + FACES[id].iris, /^(#[0-9a-f]{6}){2}$/);
  }
});
test("changes win over the face, bad ones don't", () => {
  const f = parseFace({ face: "kit", skin: "#ABCDEF", eyes: "seven", pupil: "star", lines: "a\n\nb" });
  assert.equal(f.look.skin, "#abcdef");
  assert.equal(f.look.eyes, "round");
  assert.equal(f.look.pupil, "star");
  assert.deepEqual(f.lines, ["a", "b"]);
});
