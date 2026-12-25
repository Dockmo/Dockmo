// End-to-end check of the Christmas style and themes people make themselves:
// the PC page, a phone-sized dock (Desk View), saving and theme files. Run the
// helper on a fresh DOCKMO_HOME first, then:
//   node web/e2e/themes.mjs <settings-link>
// Screenshots go to $E2E_OUT (default /tmp/dockmo-e2e).
import { createRequire } from "node:module";
import { mkdirSync, readFileSync } from "node:fs";
const require = createRequire(import.meta.url);
const pw = require("playwright");

const [adminLink] = process.argv.slice(2);
const out = process.env.E2E_OUT || "/tmp/dockmo-e2e";
mkdirSync(out, { recursive: true });
const browser = await pw.chromium.launch();
const step = (m) => console.log(`[themes] ${m}`);
const fail = (m) => { console.error(`[themes] FAIL: ${m}`); process.exitCode = 1; };

const ctx = await browser.newContext({ viewport: { width: 1200, height: 1000 }, colorScheme: "dark", acceptDownloads: true });
const errors = [];
const watch = (p) => {
  p.on("pageerror", (e) => errors.push(String(e)));
  p.on("console", (m) => /Content Security Policy/i.test(m.text()) && errors.push(m.text()));
};
const admin = await ctx.newPage();
watch(admin);
await admin.goto(adminLink);
await admin.locator('.welcome [data-profile="developer"]').click();
await admin.getByRole("button", { name: "Use Developer" }).click();
await admin.getByText("Started from Developer").waitFor();
const origin = new URL(admin.url()).origin;
const settings = () => admin.evaluate(() => fetch("/api/layout").then((r) => r.json()).then((l) => l.settings));
const saved = async (what, ok) => {
  for (let i = 0; i < 40; i++) {
    if (ok(await settings())) return;
    await admin.waitForTimeout(100);
  }
  fail(`${what} was not saved: ${JSON.stringify(await settings()).slice(0, 600)}`);
};
await admin.getByRole("tab", { name: "Look and feel" }).click();

const dock = await ctx.newPage();
watch(dock);
await dock.setViewportSize({ width: 854, height: 384 });
await dock.goto(`${origin}/desk/`);
await dock.getByRole("button", { name: /start/i }).first().click({ timeout: 3000 }).catch(() => {});
await dock.locator(".cell").first().waitFor();
const dockHas = (f, arg, what) => dock.waitForFunction(f, arg, { timeout: 8000 }).catch(() => fail(`dock: ${what}`));
/** Two looks at the canvas: is something drawn, and does it move? */
const moves = () => dock.evaluate(async () => {
  const c = document.querySelector(".backdrop canvas");
  const a = c.toDataURL();
  await new Promise((r) => setTimeout(r, 400));
  const blank = document.createElement("canvas");
  blank.width = c.width; blank.height = c.height;
  return a !== blank.toDataURL() && a !== c.toDataURL();
});

// Christmas
await admin.locator('[data-look-id="christmas"]').click();
await saved("Christmas", (s) => s.look === "christmas" && s.effect === "");
await dock.bringToFront();
await dockHas(() => document.documentElement.dataset.look === "christmas" && document.querySelector(".backdrop canvas")?.width > 0, null, "no Christmas style or snow");
if (!(await moves())) fail("snow does not fall");
await dock.screenshot({ path: `${out}/themes-christmas.png` });
await dock.emulateMedia({ reducedMotion: "reduce" });
await dock.waitForTimeout(200);
if (await moves()) fail("snow moves with reduced motion on");
await dock.emulateMedia({ reducedMotion: "no-preference" });
await admin.bringToFront();
await admin.getByLabel("Falling effect").selectOption("none");
await saved("no effect", (s) => s.effect === "none");
await dockHas(() => !document.querySelector(".backdrop"), null, "snow stayed after turning it off");
await admin.getByLabel("Falling effect").selectOption("snow");
await saved("own effect", (s) => s.effect === "");
step("Christmas: snow falls, stands still with reduced motion, can be turned off");

// A theme of one's own
await admin.getByRole("button", { name: "Make your own theme" }).click();
await saved("new theme", (s) => s.themes.length === 1 && s.look === `my:${s.themes[0].id}`);
await admin.getByLabel("Name", { exact: true }).fill("Harbour");
await admin.getByLabel("Name", { exact: true }).press("Tab");
const colour = async (label, v) => {
  await admin.getByLabel(label, { exact: true }).fill(v);
  await admin.getByLabel(label, { exact: true }).dispatchEvent("change");
};
await colour("Background", "#0a2540");
await colour("Cards", "#123456");
await colour("Accent", "#ffcc00");
await admin.getByLabel("Falling effect").selectOption("rain");
await saved("theme", (s) => s.themes[0].name === "Harbour" && s.themes[0].bg === "#0a2540" && s.themes[0].accent === "#ffcc00" && s.themes[0].effect === "rain");
await dockHas(() => getComputedStyle(document.documentElement).getPropertyValue("--bg").trim() === "#0a2540", null, "theme colours missing");
if (await admin.getByText("Shifted a little").count()) fail("good colours were called hard to read");
await colour("Text", "#123456");
await admin.getByText("Shifted a little").waitFor({ timeout: 3000 }).catch(() => fail("no note about unreadable text"));
await colour("Text", "#ffffff");
step("own theme: saved, on the dock, unreadable text is caught");

// A picture backdrop: drawn here so the check needs no file, larger than the limit
const png = await admin.evaluate(() => {
  const c = document.createElement("canvas");
  c.width = 2400; c.height = 1500;
  const g = c.getContext("2d");
  const d = g.createImageData(c.width, c.height);
  for (let i = 0; i < d.data.length; i += 4) {
    const v = (i / 4) % 2400;
    d.data[i] = v / 10; d.data[i + 1] = 90 + ((i * 7) % 40); d.data[i + 2] = 140 + ((i * 13) % 60); d.data[i + 3] = 255;
  }
  g.putImageData(d, 0, 0);
  return c.toDataURL("image/png").split(",")[1];
});
await admin.locator("[data-theme-picture]").setInputFiles({ name: "sea.png", mimeType: "image/png", buffer: Buffer.from(png, "base64") });
await saved("picture", (s) => s.themes[0].backdrop === "picture" && s.themes[0].image.startsWith("data:image/jpeg;base64,"));
await dock.bringToFront();
await dockHas(() => getComputedStyle(document.querySelector(".backdrop > div")).backgroundImage.startsWith('url("data:image/jpeg'), null, "picture missing");
await dock.screenshot({ path: `${out}/themes-own.png` });
await admin.bringToFront();
await admin.locator(".theme-editor").screenshot({ path: `${out}/themes-editor.png` });
step("picture shrunk to fit and shown");

// Save as a file, open it again, delete
const [file] = await Promise.all([admin.waitForEvent("download"), admin.getByRole("button", { name: "Save as a file" }).click()]);
const text = readFileSync(await file.path(), "utf8");
if (!file.suggestedFilename().startsWith("harbour")) fail(`file is called ${file.suggestedFilename()}`);
const open = admin.locator('.theme-new input[type="file"]');
await open.setInputFiles({ name: "x.json", mimeType: "application/json", buffer: Buffer.from("not a theme") });
await admin.getByText("isn't a Dockmo theme").waitFor({ timeout: 3000 }).catch(() => fail("bad file not reported"));
await open.setInputFiles({ name: "x.json", mimeType: "application/json", buffer: Buffer.from(text) });
await saved("opened file", (s) => s.themes.length === 2 && s.themes[1].name === "Harbour" && s.themes[1].image === s.themes[0].image && s.look === `my:${s.themes[1].id}`);
await admin.getByRole("button", { name: "Delete theme" }).click();
await admin.getByRole("button", { name: "Yes, delete it" }).click();
await saved("deletion", (s) => s.themes.length === 1 && !s.look.startsWith("my:"));
step("theme files work both ways, delete works");

// The helper refuses values that could reach outside.
const bad = await admin.evaluate(async () => {
  const l = await fetch("/api/layout").then((r) => r.json());
  l.settings.themes[0].image = "https://example.com/x.png";
  return (await fetch("/api/layout", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(l) })).status;
});
if (bad < 400) fail(`a linked picture was accepted (${bad})`);

if (errors.length) fail(errors.join("\n"));
await browser.close();
step(process.exitCode ? "failed" : "all good");
