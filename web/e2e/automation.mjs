// End-to-end check of v0.5 automation: push API, notifications, page-switch
// countdown, value widgets, hide when empty, and the add-on sandbox.
// Run the helper with DOCKMO_HOME=<dir> first, then:
// node web/e2e/automation.mjs <settings-link> <lan-port> <dockmo-home> [browser]
import { createRequire } from "node:module";
import { cpSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
const require = createRequire(import.meta.url);
const pw = require("playwright");

const [adminLink, lanPort, dockmoHome, which = "chromium"] = process.argv.slice(2);
const out = process.env.E2E_OUT || "/tmp/dockmo-e2e";
mkdirSync(out, { recursive: true });
const here = dirname(fileURLToPath(import.meta.url));
cpSync(join(here, "addons"), join(dockmoHome, "addons"), { recursive: true });

const browser = await pw[which].launch();
const step = (m) => console.log(`[${which} auto] ${m}`);
const fail = (m) => { console.error(`[${which} auto] FAIL: ${m}`); process.exitCode = 1; };
const adminBase = new URL(adminLink).origin;

const admin = await (await browser.newContext({ viewport: { width: 1100, height: 1000 } })).newPage();
await admin.goto(adminLink);
await admin.getByText("Dockmo settings").first().waitFor();
const api = (path, body) => admin.evaluate(async ([p, b]) => {
  const r = await fetch(p, b === undefined ? {} : { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(b) });
  return r.json();
}, [path, body]);
const ext = async (token, path, body) => {
  const r = await fetch(`${adminBase}/ext/v1${path}`, {
    method: "POST",
    headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
    body: JSON.stringify(body),
  });
  if (!r.ok) fail(`${path}: ${r.status} ${await r.text()}`);
  return r.json();
};

const probe = await api("/api/automation/addons", { id: "probe", enabled: true });
if (!probe.token) fail(`probe add-on did not turn on: ${JSON.stringify(probe)}`);
const tok = await api("/api/automation/tokens", { name: "E2E", scopes: ["values", "notify", "page"] });
step(`tokens ready (namespace ${tok.ns})`);

const l = await api("/api/layout");
l.pages = [
  { id: "auto", name: "Auto", cols: 4, rows: 6, widgets: [
    { id: "temp", kind: "value", x: 0, y: 0, w: 2, h: 1, config: { label: "Temp", source: `${tok.ns}.temp`, unit: "°C", decimals: 1 } },
    { id: "gone", kind: "value", x: 2, y: 0, w: 2, h: 1, config: { label: "Gone", source: `${tok.ns}.gone`, hide_empty: true } },
    { id: "probe", kind: "addon", x: 0, y: 1, w: 4, h: 3, config: { addon: "probe", widget: "main", hide_empty: true } },
  ] },
  { id: "two", name: "Two", cols: 4, rows: 6, widgets: [{ id: "c", kind: "clock", x: 0, y: 0, w: 4, h: 2, config: {} }] },
];
l.home = "auto";
const saved = await api("/api/layout", l);
if (!saved.ok) fail(`layout: ${JSON.stringify(saved)}`);

await admin.getByRole("button", { name: "Pair a phone" }).click();
await admin.locator("img.qr").waitFor();
const st = await api("/api/status");
const link = st.offer.links[0].url.replace(/https:\/\/[^/]+/, `https://127.0.0.1:${lanPort}`);
const phone = await (await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 390, height: 844 }, hasTouch: which !== "firefox" })).newPage();
const errors = [];
phone.on("pageerror", (e) => errors.push(String(e)));
await phone.goto(link);
await phone.getByRole("button", { name: "Pair" }).click();
await admin.getByRole("button", { name: "Confirm" }).click();
await phone.getByRole("button", { name: "Start dock" }).click({ timeout: 15000 });
await phone.getByRole("button", { name: "Close", exact: true }).click().catch(() => {});
step("phone paired");

// Pushed values.
await ext(tok.token, "/values", { values: { temp: 21.46 } });
await phone.locator(".k-value", { hasText: "21.5 °C" }).waitFor({ timeout: 10000 });
step("pushed value shows");
const goneHidden = await phone.locator(".cell.k-value.empty-hidden").count();
if (goneHidden !== 1) fail(`empty value widget should be hidden (${goneHidden})`);

// Add-on sandbox.
await ext(probe.token, "/values", { values: { message: "hi" } });
const frame = phone.frameLocator(".k-addon iframe");
await frame.locator("#out", { hasText: "fetch=" }).waitFor({ timeout: 10000 });
const probeText = await frame.locator("#out").textContent();
if (/OPEN/.test(probeText)) fail(`sandbox leak: ${probeText}`);
else step(probeText);
await frame.locator("#val", { hasText: "msg=hi cpu=yes" }).waitFor({ timeout: 10000 });
step("add-on gets its own values and declared topics");
await phone.screenshot({ path: `${out}/phone-automation.png` });
await ext(probe.token, "/values", { values: { message: "hide" } });
await phone.locator(".cell.k-addon.empty-hidden").waitFor({ state: "attached", timeout: 5000 });
step("add-on can ask to be hidden");

// Notification.
await ext(tok.token, "/notify", { title: "Build finished", body: "<b>all green</b>", level: "success" });
await phone.locator(".toast.success", { hasText: "<b>all green</b>" }).waitFor({ timeout: 5000 });
await phone.screenshot({ path: `${out}/phone-toast.png` });
step("notification shows as text");

// Countdown: cancel, then let it run, then return.
const current = () => phone.locator(".dot-btn[aria-current=page]").getAttribute("aria-label");
await ext(tok.token, "/page", { page: "two", countdown_s: 5 });
await phone.locator(".switch-countdown", { hasText: "Switching to Two" }).waitFor({ timeout: 5000 });
await phone.screenshot({ path: `${out}/phone-countdown.png` });
await phone.getByRole("button", { name: "Stay here" }).click();
await phone.waitForTimeout(800);
if ((await current()) !== "Auto") fail("cancel should keep the page");
await ext(tok.token, "/page", { page: "two", countdown_s: 1 });
await phone.waitForFunction(() => document.querySelector(".dot-btn[aria-current=page]")?.getAttribute("aria-label") === "Two", null, { timeout: 6000 });
step("countdown switches page");
await ext(tok.token, "/page", { back: true, countdown_s: 0 });
await phone.waitForFunction(() => document.querySelector(".dot-btn[aria-current=page]")?.getAttribute("aria-label") === "Auto", null, { timeout: 6000 });
step("return goes back");

// Settings tab renders.
await admin.getByRole("tab", { name: "Automation" }).click();
await admin.getByText("Sandbox probe").waitFor();
await admin.screenshot({ path: `${out}/admin-automation.png`, fullPage: true });
step("automation settings render");

if (errors.length) fail(`page errors: ${errors.join(" | ")}`);
await browser.close();
