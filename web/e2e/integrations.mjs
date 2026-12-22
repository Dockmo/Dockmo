// End-to-end check of the v0.4 integration widgets against fake services
// (scripts/fake-integrations.mjs). Run the helper and the fakes first, then:
// node web/e2e/integrations.mjs <settings-link> <lan-port> <fake-http-port> <fake-mqtt-port> <docker-sock> [browser]
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
const require = createRequire(import.meta.url);
const pw = require("playwright");

const [adminLink, lanPort, httpPort, mqttPort, sock, which = "chromium"] = process.argv.slice(2);
const out = process.env.E2E_OUT || "/tmp/dockmo-e2e";
mkdirSync(out, { recursive: true });
const browser = await pw[which].launch();
const step = (m) => console.log(`[${which} int] ${m}`);
const fail = (m) => { console.error(`[${which} int] FAIL: ${m}`); process.exitCode = 1; };
const base = `http://127.0.0.1:${httpPort}`;

const admin = await (await browser.newContext({ viewport: { width: 1100, height: 1000 } })).newPage();
await admin.goto(adminLink);
await admin.getByText("Dockmo settings").first().waitFor();
const api = (path, body) => admin.evaluate(async ([p, b]) => {
  const r = await fetch(p, b === undefined ? {} : { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(b) });
  return { ok: r.ok, ...(await r.json().catch(() => ({}))) };
}, [path, body]);

// Settings through the PC API (the same calls the Integrations tab makes).
const save = async (id, config, secret, secret_for) => {
  const r = await api("/api/integrations", { id, config, ...(secret ? { secret, secret_for: secret_for ?? "" } : {}) });
  if (!r.ok) fail(`save ${id}: ${r.error}`);
};
await save("home_assistant", { enabled: true, url: base, cert_sha256: "" }, "ha-token");
await save("mqtt", { enabled: true, host: "127.0.0.1", port: Number(mqttPort), tls: false, username: "", cert_sha256: "" });
await save("printers", [
  { id: "octo", name: "Prusa", kind: "octoprint", enabled: true, url: base, serial: "", cert_sha256: "" },
  { id: "klip", name: "Voron", kind: "moonraker", enabled: true, url: base, serial: "", cert_sha256: "" },
]);
await save("printers", null, "octo-key", "octo");
await save("jellyfin", { enabled: true, url: base, cert_sha256: "" }, "jf-key");
await save("sites", { enabled: true, every_s: 10, sites: [{ name: "Blog", url: `${base}/site-ok` }, { name: "Shop", url: `${base}/site-down` }] });
await save("gitea", { enabled: true, url: base, repos: ["home/dockmo"], cert_sha256: "" }, "gt-token");
await save("containers", { enabled: true, socket: sock });
await save("wol", { enabled: true, targets: [{ name: "NAS", mac: "aa:bb:cc:dd:ee:ff", broadcast: "127.255.255.255" }] });
await save("osc", { enabled: true, host: "127.0.0.1", port: 9 });
const bad = await api("/api/integrations", { id: "wol", config: { enabled: true, targets: [{ name: "x", mac: "nope", broadcast: "" }] } });
if (bad.ok) fail("bad MAC was accepted");
const view = await api("/api/integrations");
if (JSON.stringify(view).includes("ha-token")) fail("a token leaked into the PC view");
const tst = await api("/api/integrations/test", { id: "home_assistant" });
if (tst.state !== "ok") fail(`HA test: ${JSON.stringify(tst)}`);
step("settings saved, tokens write-only, test works");

// A page with every integration widget.
const W = (id, kind, x, y, w, h, config = {}) => ({ id, kind, x, y, w, h, config });
const page = {
  id: "home2", name: "Home", cols: 4, rows: 10,
  widgets: [
    W("lamp", "ha_entity", 0, 0, 1, 1, { entity: "light.desk" }),
    W("temp", "ha_entity", 1, 0, 1, 1, { entity: "sensor.room_temp" }),
    W("fan", "mqtt", 2, 0, 1, 1, { label: "Fan", state_topic: "home/fan/state", command_topic: "home/fan/set", payload_on: "ON", payload_off: "OFF" }),
    W("power", "mqtt", 3, 0, 1, 1, { label: "Power", state_topic: "home/power", unit: "W" }),
    W("prusa", "printer", 0, 1, 2, 3, { printer: "octo" }),
    W("sites", "sites", 2, 1, 2, 3),
    W("ctr", "containers", 0, 4, 2, 2),
    W("jf", "jellyfin", 2, 4, 2, 2),
    W("gt", "gitea", 0, 6, 2, 2),
    W("voron", "printer", 2, 6, 2, 3, { printer: "klip" }),
    W("wake", "wol", 0, 8, 1, 1, { target: "NAS", label: "Wake NAS" }),
    W("cue", "osc", 1, 8, 1, 1, { address: "/cue/go", args: [1], label: "Cue" }),
  ],
};
const l = await api("/api/layout");
delete l.ok;
l.pages = [page, ...l.pages.filter((p) => p.id !== "home2")];
l.home = "home2";
const sl = await api("/api/layout", l);
if (!sl.ok) fail(`layout: ${JSON.stringify(sl)}`);

// Pair a phone.
await admin.getByRole("button", { name: "Pair a phone" }).click();
await admin.locator("img.qr").waitFor();
const st = await api("/api/status");
const link = st.offer.links[0].url.replace(/https:\/\/[^/]+/, `https://127.0.0.1:${lanPort}`);
const phone = await (await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 430, height: 932 }, hasTouch: which !== "firefox" })).newPage();
const errors = [];
phone.on("pageerror", (e) => errors.push(String(e)));
const frames = [];
phone.on("websocket", (ws) => ws.on("framereceived", (f) => frames.push(String(f.payload))));
await phone.goto(link);
await phone.getByRole("button", { name: "Pair" }).click();
await admin.getByRole("button", { name: "Confirm" }).click();
await phone.getByRole("button", { name: "Start dock" }).click({ timeout: 15000 });
await phone.getByRole("button", { name: "Close", exact: true }).click().catch(() => {});

const see = async (sel, text, what) => {
  try { await phone.locator(sel, { hasText: text }).first().waitFor({ timeout: 12000 }); step(what); }
  catch { fail(`${what}: no ${sel} with ${text}`); }
};
await see(".k-ha_entity", "21.5 °C", "Home Assistant sensor shows");
await see(".k-ha_entity", "Desk lamp", "Home Assistant light shows");
await see(".k-mqtt", "312 W", "MQTT value shows");
await see(".k-printer", "Benchy", "OctoPrint job shows");
await see(".k-printer", "Ready", "Moonraker idle printer shows");
await see(".k-sites", "Blog", "site status shows");
await see(".k-containers", "postgres", "containers show");
await see(".k-jellyfin", "Example Show", "Jellyfin session shows");
await see(".k-gitea", "Add dark mode", "Gitea review request shows");
await phone.screenshot({ path: `${out}/phone-int-haze.png`, fullPage: true });

// Phones never get entity IDs, topics or MACs.
const leak = frames.find((f) => /light\.desk|home\/fan|aa:bb:cc|\/cue\/go|ha-token|octo-key/.test(f));
if (leak) fail(`phone received private config: ${leak.slice(0, 200)}`);
else step("no entity IDs, topics, MACs, OSC addresses or tokens reached the phone");

// Control needs the PC's approval the first time.
await phone.locator(".k-ha_entity button", { hasText: "Desk lamp" }).click();
await admin.getByRole("button", { name: "Always allow" }).click({ timeout: 10000 });
await phone.locator(".k-ha_entity button.on", { hasText: "Desk lamp" }).waitFor({ timeout: 12000 }).then(() => step("HA toggle turned the lamp on"), () => fail("lamp did not turn on"));
await phone.locator(".k-mqtt button", { hasText: "Fan" }).click();
await phone.locator(".k-mqtt button.on", { hasText: "Fan" }).waitFor({ timeout: 12000 }).then(() => step("MQTT toggle published and state came back"), () => fail("fan did not turn on"));
await phone.locator(".k-printer button", { hasText: "Pause" }).click();
await see(".k-printer", "Paused", "printer paused");
await phone.locator(".k-wol button").click();
await see(".k-wol", "Sent", "Wake-on-LAN packet sent");
await phone.locator(".k-osc button").click();
await see(".k-osc", "Sent", "OSC message sent");
await phone.locator(".k-containers .int-row", { hasText: "redis" }).getByRole("button", { name: "Start" }).click();
await admin.getByRole("button", { name: "Always allow" }).click({ timeout: 10000 });
await phone.locator(".k-containers .int-row", { hasText: "redis" }).getByRole("button", { name: "Stop" }).waitFor({ timeout: 12000 }).then(() => step("container started"), () => fail("redis did not start"));

// Every look styles the widgets.
for (const look of ["classic", "instrument", "sunday"]) {
  const cur = await api("/api/layout");
  delete cur.ok;
  cur.settings.look = look;
  await api("/api/layout", cur);
  await phone.waitForFunction((lk) => document.documentElement.dataset.look === lk, look, { timeout: 8000 }).catch(() => fail(`look ${look} not applied`));
  await phone.waitForTimeout(400);
  await phone.screenshot({ path: `${out}/phone-int-${look}.png`, fullPage: true });
}
step("screenshots in all looks");

// The Integrations tab renders.
await admin.getByRole("tab", { name: "Integrations" }).click();
await admin.getByRole("heading", { name: "Home Assistant" }).waitFor();
const hasOcto = await admin.evaluate(() => [...document.querySelectorAll(".int-row-edit input")].some((i) => i.value === "octo"));
if (!hasOcto) fail("printer rows missing on the PC page");
await admin.screenshot({ path: `${out}/admin-integrations.png`, fullPage: true });
step("PC Integrations tab renders");

if (errors.length) fail(`page errors: ${errors.join("; ")}`);
await browser.close();
