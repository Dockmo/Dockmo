// End-to-end check of starter profiles on the PC page. Run the helper on a
// fresh DOCKMO_HOME first, then: node web/e2e/profiles.mjs <settings-link>
// Screenshots (every style) go to $E2E_OUT (default /tmp/dockmo-e2e).
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
const require = createRequire(import.meta.url);
const pw = require("playwright");

const [adminLink] = process.argv.slice(2);
const out = process.env.E2E_OUT || "/tmp/dockmo-e2e";
mkdirSync(out, { recursive: true });
const browser = await pw.chromium.launch();
const step = (m) => console.log(`[profiles] ${m}`);
const fail = (m) => { console.error(`[profiles] FAIL: ${m}`); process.exitCode = 1; };

const ctx = await browser.newContext({ viewport: { width: 1200, height: 1000 }, deviceScaleFactor: 2, colorScheme: "dark" });
const admin = await ctx.newPage();
admin.on("dialog", (d) => d.accept());
const errors = [];
admin.on("pageerror", (e) => errors.push(String(e)));
await admin.goto(adminLink);
await admin.getByText("Pick a starting profile").waitFor();
step("first run shows the profile picker");

const profiles = await admin.evaluate(() => fetch("/api/profiles").then((r) => r.json()));
if (profiles.length < 10) fail(`only ${profiles.length} profiles`);
for (const id of ["developer", "coder", "vibecoder", "designer", "video_editor", "streamer", "custom"]) {
  if (!profiles.some((p) => p.id === id)) fail(`missing profile ${id}`);
}

await admin.locator('.welcome [data-profile="developer"]').click();
await admin.locator('.welcome [data-preview="developer"]').waitFor();
await admin.locator(".welcome").screenshot({ path: `${out}/profiles-welcome-haze.png` });
await admin.getByRole("button", { name: "Use Developer" }).click();
await admin.getByText("Started from Developer").waitFor();
let l = await admin.evaluate(() => fetch("/api/layout").then((r) => r.json()));
if (l.settings.profile !== "developer" || l.pages[0].id !== "dev") fail("developer profile not applied");
if (l.settings.look !== "haze") fail("style changed when applying a profile");
if (await admin.locator(".welcome").count()) fail("welcome card still showing");
step("developer applied, editor open");

// Tweak, then reset to the profile default.
await admin.getByRole("textbox", { name: "Page name" }).fill("My dev");
await admin.getByText("customized").waitFor();
await admin.waitForTimeout(800);
await admin.screenshot({ path: `${out}/profiles-editor-customized.png` });
await admin.getByRole("button", { name: "Reset to profile default" }).click();
await admin.getByText("matches the profile").waitFor();
await admin.waitForTimeout(800);
l = await admin.evaluate(() => fetch("/api/layout").then((r) => r.json()));
if (l.pages[0].name !== "Dev") fail("reset did not restore the page name");
step("tweak and reset work");

// Add another profile's pages to the current ones.
await admin.getByRole("button", { name: "Change profile" }).click();
await admin.locator('.profile-bar [data-profile="streamer"]').click();
await admin.getByLabel("Add its pages to mine").check();
await admin.getByRole("button", { name: "Use Streamer" }).click();
await admin.waitForTimeout(800);
l = await admin.evaluate(() => fetch("/api/layout").then((r) => r.json()));
const ids = l.pages.map((p) => p.id);
if (!ids.includes("stream") || ids[0] !== "dev" || new Set(ids).size !== ids.length) fail(`add mode gave ${ids}`);
step("add mode appends pages with unique ids");

// Custom starts blank.
await admin.getByRole("button", { name: "Change profile" }).click();
await admin.locator('.profile-bar [data-profile="custom"]').click();
await admin.getByLabel("Replace my pages").check();
await admin.getByRole("button", { name: "Use Custom" }).click();
await admin.waitForTimeout(800);
l = await admin.evaluate(() => fetch("/api/layout").then((r) => r.json()));
if (l.pages.length !== 1 || l.pages[0].widgets.length) fail("custom is not one blank page");
step("custom starts blank");

// Picker preview in every style and scheme.
const setSettings = (patch) => admin.evaluate((patch) => fetch("/api/layout").then((r) => r.json()).then((l) => {
  Object.assign(l.settings, patch);
  return fetch("/api/layout", { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(l) });
}), patch);
for (const look of ["haze", "instrument", "sunday", "classic"]) {
  for (const theme of ["dark", "light"]) {
    await setSettings({ profile: "", look, theme });
    await admin.reload();
    await admin.locator('.welcome [data-profile="streamer"]').click();
    await admin.waitForTimeout(400);
    await admin.locator(".welcome").screenshot({ path: `${out}/profiles-${look}-${theme}.png` });
  }
}
await setSettings({ look: "haze", theme: "auto" });
step("previews shot in every style");

if (errors.length) fail(errors.join("\n"));
await browser.close();
