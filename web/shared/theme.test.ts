import { test } from "node:test";
import assert from "node:assert/strict";
import { contrast, derive, parseHex, parseTheme, type CustomTheme } from "./theme.ts";

const base: CustomTheme = {
  id: "a", name: "A", base: "haze", bg: "#101820", card: "#1c2630", fg: "#f0f0f0", accent: "#ffb070",
  font: "", radius: 20, glass: true, backdrop: "plain", image: "", dim: 40, effect: "none", amount: 2,
};

test("good colours are kept as picked", () => {
  const d = derive(base);
  assert.deepEqual(d.adjusted, []);
  assert.equal(d.scheme, "dark");
  assert.equal(d.vars["--t-fg"], base.fg);
  assert.equal(d.vars["--t-accent"], base.accent);
});

test("text stays readable whatever is picked", () => {
  const levels = ["00", "55", "80", "bb", "ff"];
  const colours = levels.flatMap((r) => levels.flatMap((g) => ["00", "80", "ff"].map((b) => `#${r}${g}${b}`)));
  for (const bg of colours) {
    for (const card of colours) {
      for (const fg of ["#000000", "#777777", "#ffffff"]) {
        const v = derive({ ...base, bg, card, fg, accent: fg }).vars;
        for (const back of ["--t-bg", "--t-card"]) {
          for (const ink of ["--t-fg", "--t-muted", "--t-accent-ink", "--t-ok", "--t-warn", "--t-danger"]) {
            const r = contrast(parseHex(v[ink]), parseHex(v[back]));
            assert.ok(r >= (ink === "--t-fg" ? 7 : 4.5), `${ink} on ${back}: ${r.toFixed(2)} for bg ${bg} card ${card} fg ${fg}`);
          }
          assert.ok(contrast(parseHex(v["--t-accent"]), parseHex(v[back])) >= 3);
        }
        assert.ok(contrast(parseHex(v["--t-accent-fg"]), parseHex(v["--t-accent"])) >= 4.5);
      }
    }
  }
});

test("theme files are cleaned up", () => {
  assert.equal(parseTheme(null, "x"), null);
  assert.equal(parseTheme({ bg: "red" }, "x"), null);
  const t = parseTheme({ ...base, base: "evil", font: 3, radius: 900, amount: "x", effect: "lasers", backdrop: "picture", image: "data:image/svg+xml;base64,AAAA", extra: 1 }, "x")!;
  assert.deepEqual(t, { ...base, id: "x", radius: 40, backdrop: "plain" });
  assert.equal(parseTheme({ ...base, image: 'data:image/png;base64,AA");x' }, "x")!.image, "");
});
