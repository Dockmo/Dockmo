// Renders design preview screenshots for each style and scheme.
//   npm run build && node preview/build.mjs
//   node --experimental-strip-types preview/shoot.mjs [outDir]
// Needs Playwright with Chromium (not a project dependency).
import { createServer } from "node:http";
import { readFileSync, existsSync, mkdirSync } from "node:fs";
import { extname, join } from "node:path";
import { createRequire } from "node:module";
import { sampleLayout } from "./fixtures.ts";
import { permissions, status as mockStatus } from "./mock-status.mjs";

// Playwright may be installed globally (NODE_PATH), which ESM imports ignore.
const { chromium } = createRequire(import.meta.url)("playwright");
const out = process.argv[2] ?? "preview/shots";
mkdirSync(out, { recursive: true });
const dist = "preview/dist";
const types = { ".html": "text/html", ".js": "text/javascript", ".css": "text/css", ".woff2": "font/woff2", ".svg": "image/svg+xml" };
const NOW = Date.parse("2026-12-21T10:42:00-06:00");
let look = "haze";
let theme = "dark";

const json = (res, v) => { res.writeHead(200, { "content-type": "application/json" }); res.end(JSON.stringify(v)); };
function serve(root, api) {
  return createServer((req, res) => {
    const path = req.url.split("?")[0];
    if (api && path === "/api/status") return json(res, mockStatus(NOW, readFileSync(join(dist, "qr.svg"), "utf8")));
    if (api && path === "/api/permissions") return json(res, permissions());
    if (api && path === "/api/layout") return json(res, sampleLayout(look, theme));
    if (api && path === "/api/templates") return json(res, []);
    if (api && path === "/api/wait") return; // long poll: never answers
    const f = join(root, path === "/" ? (api ? "index.html" : "panel.html") : path);
    if (!existsSync(f)) { res.writeHead(404); return res.end(); }
    res.writeHead(200, { "content-type": types[extname(f)] ?? "application/octet-stream" });
    res.end(readFileSync(f));
  });
}
const panelSrv = serve(dist, false).listen(0);
const adminSrv = serve(join(dist, "admin"), true).listen(0);
const pport = panelSrv.address().port;
const aport = adminSrv.address().port;

const browser = await chromium.launch();
const looks = (process.env.LOOKS ?? "haze,instrument,sunday").split(",");
const themes = (process.env.THEMES ?? "dark,black,light").split(",");
for (const l of looks) {
  for (const th of themes) {
    look = l; theme = th;
    // Galaxy A54 in landscape
    const phone = await browser.newPage({ viewport: { width: 854, height: 384 }, deviceScaleFactor: 2, hasTouch: true, timezoneId: "America/Chicago", colorScheme: th === "light" ? "light" : "dark" });
    await phone.clock.setFixedTime(NOW);
    await phone.goto(`http://127.0.0.1:${pport}/?look=${l}&theme=${th}`);
    await phone.evaluate(() => document.fonts.ready);
    await phone.waitForTimeout(300);
    await phone.screenshot({ path: `${out}/${l.replace(":", "-")}-${th}-phone.png` });
    await phone.close();
    if (process.env.PHONE_ONLY) continue;
    const pc = await browser.newPage({ viewport: { width: 1180, height: 860 }, deviceScaleFactor: 2, timezoneId: "America/Chicago", colorScheme: th === "light" ? "light" : "dark" });
    await pc.clock.setFixedTime(NOW);
    await pc.goto(`http://127.0.0.1:${aport}/`);
    await pc.waitForSelector(".pairing");
    await pc.waitForFunction(() => document.documentElement.dataset.look);
    await pc.evaluate(() => document.fonts.ready);
    await pc.waitForTimeout(300);
    await pc.screenshot({ path: `${out}/${l.replace(":", "-")}-${th}-pc-phones.png` });
    await pc.getByRole("tab", { name: "Layout" }).click();
    await pc.waitForSelector(".canvas");
    await pc.locator(".box").first().click();
    await pc.waitForTimeout(300);
    await pc.screenshot({ path: `${out}/${l.replace(":", "-")}-${th}-pc-layout.png` });
    await pc.getByRole("tab", { name: "Look and feel" }).click();
    await pc.waitForSelector(".style-picker");
    await pc.waitForTimeout(300);
    await pc.screenshot({ path: `${out}/${l.replace(":", "-")}-${th}-pc-style.png` });
    await pc.close();
  }
}
await browser.close();
panelSrv.close();
adminSrv.close();
