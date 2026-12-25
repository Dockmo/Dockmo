// Theme check: renders every widget, the phone dock and the PC portal in every
// look x scheme (plus high contrast and the no-blur fallback), checks WCAG
// contrast on what is on screen, and scans the CSS/TSX for hardcoded colours.
//   cd web && npm run build && npm run qa:theme
// Env: QA_OUT (default qa/out), QA_DIST (default qa/dist; set both to run several at once), LOOKS, SCHEMES to narrow a run, QA_SHOTS=0 to skip pictures.
// Needs Playwright with Chromium (not a project dependency). Exit 1 on any problem.
import { createServer } from "node:http";
import { readFileSync, existsSync, mkdirSync, writeFileSync, cpSync, rmSync, readdirSync, statSync } from "node:fs";
import { extname, join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { createRequire } from "node:module";
import * as esbuild from "esbuild";
import { sampleLayout } from "../preview/fixtures.ts";
import { permissions, status as mockStatus } from "../preview/mock-status.mjs";
import { QA_DATA, CELLS, NOW } from "./fixtures.ts";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
process.chdir(root);
const { chromium } = createRequire(import.meta.url)("playwright");
const out = process.env.QA_OUT ?? "qa/out";
const SHOTS = process.env.QA_SHOTS !== "0";
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

const LOOKS = (process.env.LOOKS ?? "haze,instrument,sunday,christmas,classic,my:forest,my:blossom,my:clash").split(",");
// name, stored theme, high contrast, no blur
const ALL_SCHEMES = [
  ["dark", "dark", false, false],
  ["amoled", "black", false, false],
  ["light", "light", false, false],
  ["hc-dark", "dark", true, false],
  ["hc-light", "light", true, false],
  ["noblur-dark", "dark", false, true],
  ["noblur-light", "light", false, true],
];
const want = process.env.SCHEMES?.split(",");
const SCHEMES = ALL_SCHEMES.filter((s) => !want || want.includes(s[0]));

// ---- build the gallery bundle next to the built panel ----
const dist = process.env.QA_DIST ?? "qa/dist";
rmSync(dist, { recursive: true, force: true });
mkdirSync(dist, { recursive: true });
await esbuild.build({
  entryPoints: { gallery: "qa/gallery.tsx", "panel-style": "panel/style.css", looks: "shared/looks.css", dock: "preview/panel.tsx" },
  bundle: true, outdir: dist, jsx: "automatic", jsxImportSource: "preact", loader: { ".woff2": "file" }, assetNames: "fonts/[name]-[hash]", logLevel: "warning",
});
const page = (js) => `<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><link rel="stylesheet" href="panel-style.css"><link rel="stylesheet" href="looks.css"></head><body><div id="app"></div><script type="module" src="${js}.js"></script></body></html>`;
writeFileSync(`${dist}/gallery.html`, page("gallery"));
writeFileSync(`${dist}/dock.html`, page("dock"));
if (!existsSync("dist/admin")) throw new Error("run `npm run build` first");
cpSync("dist/admin", `${dist}/admin`, { recursive: true });
cpSync("preview/qr.svg", `${dist}/qr.svg`);

let cur = { look: "haze", theme: "dark" };
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2", ".svg": "image/svg+xml" };
const json = (res, v) => { res.writeHead(200, { "content-type": "application/json" }); res.end(JSON.stringify(v)); };
const serve = (rootDir, api) => createServer((req, res) => {
  const p = req.url.split("?")[0];
  if (api && p === "/api/status") return json(res, mockStatus(NOW, readFileSync(`${dist}/qr.svg`, "utf8")));
  if (api && p === "/api/permissions") return json(res, permissions());
  if (api && p === "/api/layout") return json(res, sampleLayout(cur.look, cur.theme));
  if (api && p === "/api/templates") return json(res, []);
  if (api && p === "/api/ai") return json(res, { settings: { read_logs: true, hook_wait_s: 60, reply_at_turn_end: true, claude_limit_tokens: 1000000 }, tools: [
    { id: "claude", label: "Claude Code", detected: true, hooks: true, hook_installed: true, config_path: "~/.claude/settings.json", statusline: true, statusline_installed: false, statusline_path: null },
    { id: "codex", label: "Codex", detected: false, hooks: true, hook_installed: false, config_path: null, statusline: false, statusline_installed: false, statusline_path: null } ] });
  if (api && p === "/api/wait") return;
  const f = join(rootDir, p === "/" ? "index.html" : p);
  if (!existsSync(f) || !statSync(f).isFile()) { res.writeHead(404); return res.end(); }
  res.writeHead(200, { "content-type": types[extname(f)] ?? "application/octet-stream" });
  res.end(readFileSync(f));
}).listen(0);
const panelSrv = serve(dist, false);
const adminSrv = serve(`${dist}/admin`, true);
const pu = `http://127.0.0.1:${panelSrv.address().port}`;
const au = `http://127.0.0.1:${adminSrv.address().port}`;
const checkJs = readFileSync("qa/contrast.js", "utf8");

const browser = await chromium.launch();
const problems = [];
const shots = [];
const record = (ctx, r) => { for (const p of r.problems) problems.push({ ...ctx, ...p }); };

async function open(url, opts, ctx) {
  const pg = await browser.newPage({ deviceScaleFactor: 1, timezoneId: "America/Chicago", ...opts });
  pg.on("console", (m) => m.type() === "error" && process.env.QA_DEBUG && console.log("console:", m.text()));
  pg.on("pageerror", (e) => problems.push({ ...ctx, kind: "error", el: "page", ratio: 0, min: 0, extra: String(e) }));
  await pg.clock.setFixedTime(NOW);
  await pg.goto(url);
  await pg.addStyleTag({ content: "*,*::before,*::after{transition:none!important;animation:none!important}" });
  return pg;
}
async function settle(pg) {
  await pg.evaluate(() => document.fonts.ready);
  await pg.waitForTimeout(250);
}
async function shot(pg, ctx, surface, full) {
  if (!SHOTS) return;
  const f = `${out}/${ctx.look.replace(":", "-")}-${ctx.scheme}-${surface}.png`;
  await pg.screenshot({ path: f, fullPage: !!full });
  shots.push({ look: ctx.look, scheme: ctx.scheme, surface, file: f });
}

for (const look of LOOKS) {
  for (const [scheme, theme, hc, lite] of SCHEMES) {
    // a custom theme has one set of colours: only contrast and blur vary
    if (look.startsWith("my:") && /amoled|light/.test(scheme)) continue;
    const base = { look, scheme };
    cur = { look, theme };
    const cs = theme === "light" ? "light" : "dark";
    const q = `look=${look}&theme=${theme}${hc ? "&hc=1" : ""}${lite ? "&lite=1" : ""}`;

    // 1. every widget, one page
    {
      const ctx = { ...base, surface: "widgets" };
      const pg = await open(`${pu}/gallery.html?${q}`, { viewport: { width: 1520, height: 1200 }, colorScheme: cs }, ctx);
      await pg.waitForSelector(".cell");
      await settle(pg);
      const kinds = await pg.evaluate(() => window.__kinds);
      const have = await pg.evaluate(() => [...new Set([...document.querySelectorAll(".cell")].map((c) => [...c.classList].find((x) => x.startsWith("k-"))?.slice(2)))]);
      for (const k of kinds) {
        if (!CELLS[k]) problems.push({ ...ctx, kind: "coverage", el: k, ratio: 0, min: 0, extra: "widget kind has no entry in qa/fixtures.ts CELLS" });
        else if (!have.includes(k)) problems.push({ ...ctx, kind: "coverage", el: k, ratio: 0, min: 0, extra: "widget did not render" });
      }
      record(ctx, await pg.evaluate(checkJs));
      await shot(pg, ctx, "widgets");
      // overlays: process sheet and menu
      await pg.locator(".cell.k-processes button", { hasText: /all/i }).first().click().catch(() => {});
      await pg.waitForTimeout(200);
      if (await pg.locator(".sheet").count()) {
        record({ ...ctx, surface: "sheet" }, await pg.evaluate(checkJs));
        await shot(pg, ctx, "sheet");
        await pg.mouse.click(5, 5);
      }
      await pg.locator(".menu-btn").click();
      await pg.waitForTimeout(200);
      record({ ...ctx, surface: "menu" }, await pg.evaluate(checkJs));
      await pg.close();
    }
    // 2. phone dock, landscape and portrait
    for (const [name, vp] of [["phone", { width: 854, height: 384 }], ["phone-portrait", { width: 390, height: 780 }]]) {
      const ctx = { ...base, surface: name };
      const pg = await open(`${pu}/dock.html?${q}`, { viewport: vp, colorScheme: cs, hasTouch: true }, ctx);
      await pg.waitForSelector(".cell");
      if (hc) await pg.evaluate(() => document.documentElement.classList.add("high-contrast"));
      if (lite) await pg.evaluate(() => document.documentElement.classList.add("lite"));
      await settle(pg);
      record(ctx, await pg.evaluate(checkJs));
      await shot(pg, ctx, name);
      await pg.close();
    }
    // 3. PC portal tabs
    for (const tab of ["Phones", "Layout", "Look and feel", "AI coding"]) {
      const surface = `portal-${tab.split(" ")[0].toLowerCase()}`;
      const ctx = { ...base, surface };
      const pg = await open(`${au}/`, { viewport: { width: 1180, height: 860 }, colorScheme: cs, ...(hc ? { contrast: "more" } : {}) }, ctx);
      if (lite) await pg.addStyleTag({ content: ":root{--fill:var(--card)!important;--bf:none!important;--aurora:none!important}" });
      await pg.waitForSelector(".pairing");
      await pg.waitForFunction(() => document.documentElement.dataset.look);
      if (tab !== "Phones") await pg.getByRole("tab", { name: tab }).click().catch(() => {});
      if (tab === "Layout") { await pg.waitForSelector(".canvas"); await pg.locator(".box").first().click(); }
      await settle(pg);
      record(ctx, await pg.evaluate(checkJs));
      await shot(pg, ctx, surface);
      await pg.close();
    }
    console.log(`checked ${look} / ${scheme}`);
  }
}
await browser.close();
panelSrv.close();
adminSrv.close();

// ---- hardcoded colours that ignore the theme ----
const COLOR = /#[0-9a-fA-F]{3,8}\b|\brgba?\([^)]*\)|\bhsla?\([^)]*\)/g;
const NAMED = /:\s*(?:white|black|red|green|blue|yellow|orange|purple|gray|grey)(?![-\w])/g;
function* walk(d) {
  for (const n of readdirSync(d)) {
    if (["node_modules", "dist", "out", "qa", "preview", "e2e", "fonts", "public"].includes(n)) continue;
    const p = join(d, n);
    if (statSync(p).isDirectory()) yield* walk(p);
    else if (/\.(css|tsx?)$/.test(n) && !/\.test\./.test(n)) yield p;
  }
}
const hard = [];
for (const f of [...walk("panel"), ...walk("admin"), ...walk("shared")]) {
  readFileSync(f, "utf8").split("\n").forEach((line, i) => {
    const t = line.trim();
    if (t.startsWith("//") || t.startsWith("/*") || t.startsWith("*")) return;
    // theme definitions (custom properties) and the color-mix/var() users are fine
    const code = t.replace(/--[\w-]+\s*:[^;}]*[;}]?/g, "");
    const hits = [...(code.match(COLOR) ?? []), ...(f.endsWith(".css") ? (code.match(NAMED) ?? []) : [])];
    for (const h of hits) hard.push({ file: f, line: i + 1, color: h, text: t.slice(0, 110) });
  });
}
const baselineFile = "qa/hardcoded-baseline.json";
const baseline = existsSync(baselineFile) ? JSON.parse(readFileSync(baselineFile, "utf8")) : [];
const sig = (h) => `${h.file}|${h.color}|${h.text}`;
const known = new Set(baseline);
const fresh = hard.filter((h) => !known.has(sig(h)));
if (process.env.QA_UPDATE_BASELINE) writeFileSync(baselineFile, JSON.stringify([...new Set(hard.map(sig))].sort(), null, 1) + "\n");

// ---- report ----
const grouped = new Map();
for (const p of problems) {
  const k = `${p.kind}|${p.el}|${p.extra.replace(/"[^"]*"/, "").replace(/#[0-9a-f]{6}/g, "#")}`;
  const g = grouped.get(k) ?? { ...p, where: new Set() };
  g.where.add(`${p.look}/${p.scheme}/${p.surface}`);
  grouped.set(k, g);
}
const lines = [`# Theme check`, ``, `${problems.length} contrast/render problems (${grouped.size} distinct), ${hard.length} hardcoded colours (${fresh.length} new).`, ``];
for (const g of [...grouped.values()].sort((a, b) => b.where.size - a.where.size)) {
  lines.push(`- **${g.kind}** \`${g.el}\` ${g.ratio ? `${g.ratio}:1 (need ${g.min})` : ""} ${g.extra} — ${g.where.size} combos, e.g. ${[...g.where].slice(0, 3).join(", ")}`);
}
lines.push(``, `## Hardcoded colours not in the baseline`, ``);
for (const h of fresh) lines.push(`- ${h.file}:${h.line} \`${h.color}\` ${h.text}`);
writeFileSync(`${out}/report.md`, lines.join("\n") + "\n");
writeFileSync(`${out}/problems.json`, JSON.stringify({ problems, hardcoded: hard }, null, 1));
writeFileSync(`${out}/shots.json`, JSON.stringify(shots));
console.log(lines.slice(0, 2).join("\n"));
console.log(`report: ${out}/report.md`);
if (problems.length || fresh.length) process.exit(1);
