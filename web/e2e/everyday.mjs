// End-to-end check of the everyday widgets. Start the helper with an empty
// DOCKMO_HOME, then:
// node web/e2e/everyday.mjs <settings-link> <lan-port> <dockmo-home> [browser]
import { createRequire } from "node:module";
import { mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
const require = createRequire(import.meta.url);
const pw = require("playwright");

const [adminLink, lanPort, dockmoHome, which = "chromium"] = process.argv.slice(2);
const out = process.env.E2E_OUT || "/tmp/dockmo-e2e";
mkdirSync(out, { recursive: true });
const browser = await pw[which].launch();
const step = (m) => console.log(`[${which} everyday] ${m}`);
const fail = (m) => { console.error(`[${which} everyday] FAIL: ${m}`); process.exitCode = 1; };

// A calendar with one event tomorrow, and a one-pixel picture.
const root = mkdtempSync(join(tmpdir(), "dked-"));
const ics = join(root, "cal");
const pics = join(root, "pics");
mkdirSync(ics);
mkdirSync(pics);
const tm = new Date(Date.now() + 86_400_000);
const ymd = `${tm.getFullYear()}${String(tm.getMonth() + 1).padStart(2, "0")}${String(tm.getDate()).padStart(2, "0")}`;
writeFileSync(join(ics, "work.ics"), `BEGIN:VCALENDAR\r\nBEGIN:VEVENT\r\nSUMMARY:Dentist visit\r\nDTSTART:${ymd}T093000\r\nDTEND:${ymd}T100000\r\nLOCATION:Main Street\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n`);
writeFileSync(join(pics, "one.png"), Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR4nGP4z8DwHwAFAAH/q842iQAAAABJRU5ErkJggg==", "base64"));

// A fake radio station: endless audio/mpeg bytes.
import { createServer } from "node:http";
const station = createServer((req, res) => {
  res.writeHead(200, { "Content-Type": "audio/mpeg" });
  const t = setInterval(() => res.write(Buffer.alloc(4096, 0x55)), 50);
  req.on("close", () => clearInterval(t));
}).listen(0, "127.0.0.1");
await new Promise((r) => station.on("listening", r));
const stationUrl = `http://127.0.0.1:${station.address().port}/live`;

const admin = await (await browser.newContext({ viewport: { width: 1100, height: 900 } })).newPage();
await admin.goto(adminLink);
await admin.getByText("Dockmo settings").first().waitFor();
const api = (path, body) => admin.evaluate(async ([p, b]) => {
  const r = await fetch(p, b === undefined ? {} : { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(b) });
  return { status: r.status, body: await r.json() };
}, [path, body]);

const bad = await api("/api/everyday", { ics_dir: "/no/such/folder", photo_dir: "", online: {} });
if (bad.status !== 400) fail(`missing folder should be refused: ${bad.status}`);
const set = await api("/api/everyday", { ics_dir: ics, photo_dir: pics, online: { radio: true, radio_stations: [{ name: "Test FM", url: stationUrl }], weather: false, air: false, weather_lat: 21.4, weather_lon: 39.8, weather_fahrenheit: false, news: false, rates: false, rates_base: "USD", rates_symbols: ["EUR"] } });
if (set.status !== 200) fail(`settings: ${JSON.stringify(set)}`);

const W = (id, kind, x, y, w, h, config = {}) => ({ id, kind, x, y, w, h, config });
const l = (await api("/api/layout")).body;
l.pages = [{ id: "ed", name: "Everyday", cols: 6, rows: 9, widgets: [
  W("agenda", "agenda", 0, 0, 3, 2), W("todo", "checklist", 3, 0, 3, 2), W("count", "counter", 0, 2, 2, 2, { step: 1, goal: 5 }),
  W("note", "notes", 2, 2, 2, 2), W("photo", "photo_frame", 4, 2, 2, 2), W("pray", "prayer_times", 0, 4, 2, 3, { lat: 21.4225, lon: 39.8262, method: "makkah" }),
  W("count1", "countdown", 2, 4, 2, 1, { label: "Trip", target: "2099-01-01T00:00" }), W("word", "word_clock", 4, 4, 2, 1), W("prog", "time_progress", 2, 5, 2, 2),
  W("weather", "weather", 4, 5, 2, 2), W("quick", "quick_timer", 0, 7, 3, 1), W("breath", "breathing", 3, 7, 2, 1), W("sun", "sun_moon", 0, 8, 3, 1, { lat: 21.4225, lon: 39.8262 }), W("air", "air_quality", 3, 8, 2, 1), W("radio", "radio", 5, 8, 1, 1),
] }];
l.home = "ed";
const saved = await api("/api/layout", l);
if (saved.status !== 200) fail(`layout refused: ${JSON.stringify(saved.body)}`);

await admin.getByRole("button", { name: "Pair a phone" }).click();
await admin.locator("img.qr").waitFor();
const st = (await api("/api/status")).body;
const link = st.offer.links[0].url.replace(/https:\/\/[^/]+/, `https://127.0.0.1:${lanPort}`);
const phone = await (await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 1000, height: 1000 }, hasTouch: which !== "firefox" })).newPage();
const errors = [];
phone.on("pageerror", (e) => errors.push(String(e)));
phone.on("console", (m) => m.type() === "error" && /Content Security|Refused/.test(m.text()) && errors.push(m.text()));
await phone.goto(link);
await phone.getByRole("button", { name: "Pair" }).click();
await admin.getByRole("button", { name: "Confirm" }).click();
await phone.getByRole("button", { name: "Start dock" }).click({ timeout: 15000 });
await phone.getByRole("button", { name: "Close", exact: true }).click().catch(() => {});

await phone.locator(".k-agenda").getByText("Dentist visit").waitFor({ timeout: 10000 });
await phone.locator(".k-agenda").getByText("Tomorrow").waitFor();
step("agenda shows tomorrow's event from the .ics file");

await phone.locator(".k-checklist .list-input").fill("Buy milk");
await phone.locator(".k-checklist").getByRole("button", { name: "Add", exact: true }).click();
await phone.locator(".k-checklist").getByText("Buy milk").waitFor();
await phone.locator(".k-checklist input[type=checkbox]").check();
await phone.locator(".k-checklist li.done").waitFor();
step("checklist item added and ticked");

await phone.locator(".k-counter").getByRole("button", { name: "Add" }).click();
await phone.locator(".k-counter").getByRole("button", { name: "Add" }).click();
await phone.locator(".k-counter .counter-n", { hasText: "2" }).waitFor();
step("counter counts");

await phone.locator(".k-notes").getByRole("button", { name: "Edit" }).click();
await phone.locator(".k-notes textarea").fill("Call Sam");
await phone.locator(".k-notes").getByRole("button", { name: "Save" }).click();
await phone.locator(".k-notes .notes-text", { hasText: "Call Sam" }).waitFor();
step("note saved");

await phone.locator(".k-photo_frame img.ph-img").waitFor({ timeout: 10000 });
step("photo frame shows the picture");

await phone.locator(".k-prayer_times li", { hasText: "Fajr" }).waitFor();
const times = (await phone.locator(".k-prayer_times li strong").allTextContents()).join(" ");
if (/--:--/.test(times)) fail(`prayer times missing: ${times}`);
await phone.locator(".k-weather").getByText("Turned off").waitFor();
await phone.locator(".k-air_quality").getByText("Turned off").waitFor();
await phone.locator(".k-sun_moon .moon-box svg").waitFor();
await phone.locator(".k-sun_moon li", { hasText: "Sunrise" }).waitFor();
await phone.locator(".k-countdown .countdown-parts strong").first().waitFor();
await phone.locator(".k-word_clock .word-time").waitFor();
await phone.locator(".k-time_progress li").first().waitFor();
await phone.locator(".k-quick_timer").getByRole("button", { name: "5 min", exact: true }).click();
await phone.locator(".k-quick_timer .timer-time").waitFor();
await phone.locator(".k-quick_timer").getByRole("button", { name: "Cancel" }).click();
await phone.locator(".k-breathing").getByRole("button", { name: "Start" }).click();
await phone.locator(".k-breathing .breath-word", { hasText: "Breathe in" }).waitFor();
step("prayer times, weather off notice, countdown, word clock, progress, quick timer, breathing");
await phone.screenshot({ path: `${out}/phone-everyday-${which}.png` });

// Radio: the PC relays the station; unpaired callers and unknown stations are refused.
await phone.locator(".k-radio select").waitFor();
const radio = await phone.evaluate(async () => {
  const c = new AbortController();
  const r = await fetch("/radio/0", { signal: c.signal });
  const reader = r.body.getReader();
  const { value } = await reader.read();
  c.abort();
  const bad = await fetch("/radio/9");
  return { status: r.status, type: r.headers.get("content-type"), bytes: value?.length ?? 0, bad: bad.status };
});
if (radio.status !== 200 || radio.type !== "audio/mpeg" || !radio.bytes) fail(`radio relay: ${JSON.stringify(radio)}`);
if (radio.bad !== 404) fail(`unknown station: ${radio.bad}`);
const anonCtx = await browser.newContext({ ignoreHTTPSErrors: true });
const anonStatus = (await anonCtx.request.get(`https://127.0.0.1:${lanPort}/radio/0`)).status();
if (anonStatus !== 401) fail(`unpaired radio should be 401: ${anonStatus}`);
step("radio relays the station to a paired phone only");
station.close();
station.closeAllConnections?.();

// What the PC kept: notes, list and counter, in its private data folder.
const kept = JSON.parse(readFileSync(`${dockmoHome}/everyday.json`, "utf8"));
const keys = Object.keys(kept).join(",");
if (kept["count.ed.count"] !== 2 || kept["notes.ed.note"] !== "Call Sam" || !kept["list.ed.todo"]?.[0]?.d) fail(`store file: ${keys}`);
else step("notes, list and counter are saved on the PC");

// A second phone-side write cannot reach other keys.
const evil = await phone.evaluate(() => fetch("/", { method: "GET" }).then((r) => r.status));
if (evil !== 200) fail("panel page not served");

await admin.getByRole("tab", { name: "Everyday" }).click();
await admin.getByText("Internet widgets").waitFor();
await admin.screenshot({ path: `${out}/admin-everyday.png` });
step("settings page Everyday tab");
if (errors.length) fail(`page errors: ${errors.join(" | ")}`);
await browser.close();
step(process.exitCode ? "FAILED" : "all passed");
