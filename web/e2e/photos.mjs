// End-to-end check of photo albums, the slideshow and the frame designer.
// Start the helper with an empty DOCKMO_HOME, then:
// node web/e2e/photos.mjs <settings-link> <lan-port> [browser]
// Screenshots go to $E2E_OUT (default /tmp/dockmo-e2e). All pictures are drawn here.
import { createRequire } from "node:module";
import { createServer } from "node:http";
import { mkdirSync, mkdtempSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
const require = createRequire(import.meta.url);
const pw = require("playwright");

const [adminLink, lanPort, which = "chromium"] = process.argv.slice(2);
const out = process.env.E2E_OUT || "/tmp/dockmo-e2e";
mkdirSync(out, { recursive: true });
const browser = await pw[which].launch();
const step = (m) => console.log(`[${which} photos] ${m}`);
const fail = (m) => { console.error(`[${which} photos] FAIL: ${m}`); process.exitCode = 1; };

// Four drawn landscapes as JPEG files.
const artCtx = await browser.newContext();
const art = await artCtx.newPage();
const draw = (sky, sun, hills) => art.evaluate(([sky, sun, hills]) => {
  const c = document.createElement("canvas");
  c.width = 1600; c.height = 1000;
  const g = c.getContext("2d");
  const l = g.createLinearGradient(0, 0, 0, 800);
  l.addColorStop(0, sky[0]); l.addColorStop(1, sky[1]);
  g.fillStyle = l; g.fillRect(0, 0, 1600, 1000);
  g.fillStyle = sun; g.beginPath(); g.arc(1120, 330, 95, 0, 7); g.fill();
  hills.forEach((h, i) => {
    g.fillStyle = h; g.beginPath(); g.moveTo(0, 1000);
    for (let x = 0; x <= 1600; x += 10) g.lineTo(x, 560 + i * 120 + Math.sin(x / (210 - i * 40) + i * 2) * (80 - i * 15) + Math.sin(x / 67 + i) * 12);
    g.lineTo(1600, 1000); g.fill();
  });
  return c.toDataURL("image/jpeg", 0.9).split(",")[1];
}, [sky, sun, hills]);
const pics = [
  await draw(["#f3a66b", "#fbe3c0"], "#fff4d6", ["#b56a5b", "#7e4650", "#472c3f"]),
  await draw(["#5fa8d8", "#d9eef5"], "#fffbe6", ["#7fae86", "#4f8767", "#2b5a4b"]),
  await draw(["#1d2a52", "#7a5f8f"], "#f5ecd2", ["#3d3a66", "#292a4d", "#161a33"]),
  await draw(["#c9d9e4", "#f4f1ea"], "#ffffff", ["#a9bccb", "#7f97ab", "#566f86"]),
].map((b) => Buffer.from(b, "base64"));
await artCtx.close();
const dir = join(mkdtempSync(join(tmpdir(), "dkph-")), "Holiday");
mkdirSync(join(dir, "more"), { recursive: true });
writeFileSync(join(dir, "1.jpg"), pics[0]);
writeFileSync(join(dir, "2.jpg"), pics[1]);
writeFileSync(join(dir, "3-broken.jpg"), "not a picture");
writeFileSync(join(dir, "more", "4.jpg"), pics[2]);

// A small photo site on this computer.
let hits = 0;
const site = createServer((req, res) => {
  hits++;
  if (req.url === "/") return res.setHeader("content-type", "text/html").end('<img src="/a.jpg"><img src="/b.jpg">');
  const p = { "/a.jpg": pics[3], "/b.jpg": pics[1] }[req.url];
  if (!p) return res.writeHead(404).end();
  res.setHeader("content-type", "image/jpeg").end(p);
});
await new Promise((r) => site.listen(0, "127.0.0.1", r));
const siteUrl = `http://127.0.0.1:${site.address().port}/`;

const errors = [];
const watch = (p) => {
  p.on("pageerror", (e) => errors.push(String(e)));
  p.on("console", (m) => m.type() === "error" && /Content Security|Refused/.test(m.text()) && errors.push(m.text()));
};
const admin = await (await browser.newContext({ viewport: { width: 1280, height: 1100 }, deviceScaleFactor: 2, colorScheme: "dark" })).newPage();
admin.on("dialog", (d) => d.accept());
watch(admin);
await admin.goto(adminLink);
await admin.getByRole("button", { name: "Pair a phone" }).waitFor();
const api = (path, body) => admin.evaluate(async ([p, b]) => {
  const r = await fetch(p, b ? { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(b) } : {});
  return { status: r.status, body: await r.json().catch(() => null) };
}, [path, body]);

// ---- albums ----
await admin.getByRole("tab", { name: "Everyday" }).click();
const card = admin.locator("#photos");
await card.getByRole("button", { name: "Add album" }).click();
await card.getByLabel("Name", { exact: true }).fill("Holiday");
await card.getByLabel("Folders and links").fill(`${dir}\n${siteUrl}\n/no/such/folder`);
await card.getByLabel("Include sub-folders").check();
await card.getByText("You added links").waitFor();
await admin.getByRole("button", { name: "Save", exact: true }).last().click();
await card.getByText("4 found").waitFor();
await card.getByText("links are switched off").waitFor();
await card.getByText("not a folder on this computer").waitFor();
if (hits) fail("the link was opened while links are off");
step("folder album found; links stay closed until switched on");
await card.getByLabel("Load photos from links").check();
await card.getByText("2 found").waitFor();
step("links load after the switch");
await card.scrollIntoViewIfNeeded();
await card.screenshot({ path: `${out}/photos-albums.png` });
const bad = await api("/api/everyday", { photo_albums: [{ id: "x", name: "X", sources: ["file:///etc/passwd"] }] });
if (bad.status !== 400) fail(`bad link accepted: ${bad.status}`);

// ---- layout with a tile and a full page ----
const l = (await api("/api/layout")).body;
l.settings.switch_countdown_s = 0;
l.pages = [
  { id: "a", name: "Tile", cols: 6, rows: 4, widgets: [
    { id: "p", kind: "photo_frame", x: 0, y: 0, w: 4, h: 4, config: { interval_s: 3 } },
    { id: "c", kind: "clock", x: 4, y: 0, w: 2, h: 2, config: {} },
    { id: "d", kind: "date", x: 4, y: 2, w: 2, h: 2, config: {} } ] },
  { id: "b", name: "Wall", cols: 6, rows: 4, widgets: [
    { id: "p", kind: "photo_frame", x: 0, y: 0, w: 6, h: 3, config: { interval_s: 600, area: "page", transition: "zoom", order: "shuffle" } },
    { id: "c", kind: "clock", x: 0, y: 3, w: 2, h: 1, config: {} } ] },
];
l.home = "a";
const saved = await api("/api/layout", l);
if (saved.status !== 200) fail(`layout refused: ${JSON.stringify(saved.body)}`);

// ---- frame designer ----
await admin.getByRole("tab", { name: "Layout" }).click();
await admin.locator(".box", { hasText: "Photo frame" }).click();
const form = admin.locator(".inspector");
if ((await form.getByRole("radio").count()) !== 11) fail("frame list");
await form.screenshot({ path: `${out}/photos-form.png` });
await form.getByRole("radio", { name: "Oak" }).click();
await form.getByRole("button", { name: "Design from this one" }).click();
await form.getByLabel("Name", { exact: true }).fill("Cabin");
await form.getByLabel(/^Frame width/).fill("9");
await form.getByLabel(/^Mat width/).fill("6");
await form.getByLabel("Corner decoration").fill("🌲");
await form.screenshot({ path: `${out}/photos-designer.png` });
await form.getByRole("button", { name: "Save frame" }).click();
await form.getByRole("radio", { name: "Cabin" }).waitFor();
await admin.locator(".save", { hasText: /Saved/i }).waitFor();
const l2 = (await api("/api/layout")).body;
if (l2.settings.frames?.[0]?.name !== "Cabin" || l2.pages[0].widgets[0].config.frame !== "my-1") fail(`frame not saved: ${JSON.stringify(l2.settings.frames)}`);
step("frame designed, saved and picked");

// ---- phone ----
await admin.getByRole("tab", { name: "Phones" }).click();
await admin.getByRole("button", { name: "Pair a phone" }).click();
await admin.locator("img.qr").waitFor();
const link = (await api("/api/status")).body.offer.links[0].url.replace(/https:\/\/[^/]+/, `https://127.0.0.1:${lanPort}`);
const phoneCtx = await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 844, height: 390 }, deviceScaleFactor: 2 });
const phone = await phoneCtx.newPage();
watch(phone);
await phone.goto(link);
await phone.getByRole("button", { name: "Pair" }).click();
await admin.getByRole("button", { name: "Confirm" }).click();
await phone.getByRole("button", { name: "Start dock" }).click({ timeout: 15000 });
await phone.getByRole("button", { name: "Close", exact: true }).click({ timeout: 3000 }).catch(() => {});
const tile = phone.locator(".page").first();
const alt = () => tile.locator("img.ph-img").last().getAttribute("alt");
await tile.locator(".fr-wood img.ph-img").waitFor({ timeout: 10000 });
if ((await tile.locator(".fr-corner").first().textContent()) !== "🌲") fail("corner decoration missing");
await phone.waitForTimeout(1300);
await phone.screenshot({ path: `${out}/photos-tile.png` });
const shown = new Set([await alt()]);
for (let i = 0; i < 40 && shown.size < 5; i++) {
  await phone.waitForTimeout(500);
  shown.add(await alt());
}
// 6 listed, one of them broken and skipped.
if (shown.size !== 5) fail(`pictures shown: ${[...shown]}`);
step("slideshow goes through folder and link pictures, skipping the broken one");
if (await phone.locator(".page").nth(1).locator("img.ph-img").count()) fail("a page off screen loads pictures");

await tile.getByRole("button", { name: "Photo controls" }).click();
await tile.getByRole("button", { name: "Pause" }).click();
const paused = await alt();
await phone.waitForTimeout(3600);
if ((await alt()) !== paused) fail("pause does not pause");
await tile.getByRole("button", { name: "Next photo" }).click();
await phone.waitForFunction((a) => [...document.querySelectorAll(".page:first-child img.ph-img")].pop()?.alt !== a, paused);
await tile.getByRole("button", { name: "Full screen" }).click();
const over = phone.locator(".ph-overlay");
await over.locator("img.ph-img").waitFor();
const box = await over.boundingBox();
if (box.width !== 844 || box.height !== 390) fail(`full screen size ${JSON.stringify(box)}`);
await phone.waitForTimeout(1300);
await phone.screenshot({ path: `${out}/photos-fullscreen.png` });
await phone.keyboard.press("Escape");
await over.waitFor({ state: "detached" });
step("pause, next and full screen work");

await phone.getByRole("button", { name: "Wall" }).click();
const wall = phone.locator(".fill-page");
await wall.locator("img.ph-img").waitFor({ timeout: 10000 });
await phone.waitForTimeout(1300);
const wb = await wall.boundingBox();
if (Math.round(wb.width) !== 844 || Math.round(wb.height) !== 390) fail(`page size ${JSON.stringify(wb)}`);
if ((await wall.evaluate((e) => getComputedStyle(e).borderRadius)) !== "0px") fail("page photo has rounded corners");
await phone.locator(".page").nth(1).locator(".clock-time").waitFor();
await phone.screenshot({ path: `${out}/photos-page.png` });
await phone.mouse.click(600, 120);
await wall.getByRole("button", { name: "Next photo" }).waitFor();
step("whole-page photo with a clock on top");

// ---- who may load pictures ----
const codes = await phone.evaluate(async () => Promise.all(["/api/photo/-/0", "/api/photo/album-1/99", "/api/photo/nope/0", "/api/photo/album-1/2"].map(async (u) => (await fetch(u)).status)));
if (codes.join() !== "200,404,404,415") fail(`statuses ${codes}`);
const anon = await (await browser.newContext({ ignoreHTTPSErrors: true })).request.get(`https://127.0.0.1:${lanPort}/api/photo/-/0`);
if (anon.status() !== 401) fail(`unpaired: ${anon.status()}`);
const sent = await phone.evaluate(() => fetch("/api/info").then((r) => r.text()));
if (sent.includes("Holiday")) fail("folder name leaked");
const signedOut = await (await browser.newContext()).request.get(new URL("/desk/api/photo/-/0", adminLink).href);
if (signedOut.status() !== 401) fail(`desk without login: ${signedOut.status()}`);
const desk = await admin.evaluate(async () => (await fetch("/desk/api/photo/-/0")).status);
if (desk !== 200) fail(`desk view: ${desk}`);
step("only paired phones and the signed-in settings page get pictures");

if (errors.length) fail(errors.join("\n"));
site.close();
await browser.close();
console.log(process.exitCode ? "photos: FAILED" : "photos: ok");
