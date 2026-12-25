// End-to-end check of Deskbot. Start the helper with an empty DOCKMO_HOME,
// then:
// node web/e2e/deskbot.mjs <settings-link> <lan-port> [browser]
// With E2E_MOUSE set to a command that moves this computer's mouse
// ("cmd x y"), it also checks that the eyes follow it.
import { createRequire } from "node:module";
import { execSync } from "node:child_process";
import { mkdirSync } from "node:fs";
const require = createRequire(import.meta.url);
const pw = require("playwright");

const [adminLink, lanPort, which = "chromium"] = process.argv.slice(2);
const out = process.env.E2E_OUT || "/tmp/dockmo-e2e";
const moveMouse = process.env.E2E_MOUSE;
mkdirSync(out, { recursive: true });
const browser = await pw[which].launch();
const step = (m) => console.log(`[${which} deskbot] ${m}`);
const fail = (m) => { console.error(`[${which} deskbot] FAIL: ${m}`); process.exitCode = 1; };

const admin = await (await browser.newContext({ viewport: { width: 1280, height: 1000 } })).newPage();
await admin.goto(adminLink);
await admin.getByText("Dockmo settings").first().waitFor();
const api = (path, body) => admin.evaluate(async ([p, b]) => {
  const r = await fetch(p, b === undefined ? {} : { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(b) });
  return { status: r.status, body: await r.json() };
}, [path, body]);

const tpl = (await api("/api/templates")).body.find((x) => x.page.id === "deskbot");
if (!tpl) fail("no Deskbot page template");
const l = (await api("/api/layout")).body;
l.pages = [tpl.page, { id: "two", name: "Two", cols: 4, rows: 4, widgets: [] }];
l.home = "deskbot";
const save = (config) => {
  l.pages[0].widgets[0].config = config;
  return api("/api/layout", l);
};
const base = { name: "Zuzu", talk: "off", pc_moods: false };
if ((await save(base)).status !== 200) fail("layout refused");

await admin.getByRole("button", { name: "Pair a phone" }).click();
await admin.locator("img.qr").waitFor();
const link = (await api("/api/status")).body.offer.links[0].url.replace(/https:\/\/[^/]+/, `https://127.0.0.1:${lanPort}`);
// It is always past midnight for this phone: it must still start awake.
const zone = (new Date().getUTCHours() - 1 + 24) % 24; // hours to go back to 1 am
const timezoneId = zone <= 12 ? `Etc/GMT+${zone}` : `Etc/GMT-${24 - zone}`;
const phone = await (await browser.newContext({ timezoneId, ignoreHTTPSErrors: true, viewport: { width: 854, height: 384 }, hasTouch: which !== "firefox" })).newPage();
phone.setDefaultTimeout(10000);
const errors = [];
const feeds = { pointer: 0, sitting: 0 };
phone.on("pageerror", (e) => errors.push(String(e)));
phone.on("console", (m) => m.type() === "error" && /Content Security|Refused/.test(m.text()) && errors.push(m.text()));
phone.on("websocket", (ws) => ws.on("framereceived", ({ payload }) => {
  for (const k of Object.keys(feeds)) if (String(payload).includes(`"${k}"`)) feeds[k]++;
}));
// Keep the dock's socket at hand, to pretend nobody is at the PC.
await phone.addInitScript(() => {
  const Real = WebSocket;
  window.WebSocket = class extends Real {
    constructor(...args) {
      super(...args);
      window.__ws = this;
    }
  };
});
await phone.goto(link);
await phone.getByRole("button", { name: "Pair" }).click();
await admin.getByRole("button", { name: "Confirm" }).click();
await phone.getByRole("button", { name: "Start dock" }).click({ timeout: 15000 });

const mood = (m, what) => phone.locator(`.face.m-${m}`).waitFor({ timeout: 4000 }).then(() => step(what), async () => fail(`${what}: expected ${m}, got ${await phone.locator(".face").getAttribute("class")}`));
const rest = () => phone.locator(".face.m-calm").waitFor({ timeout: 8000 });
await mood("joy", "it greets you");
const b = await phone.locator(".face").boundingBox();
if (b.x > 1 || b.y > 1 || b.width < 853 || b.height < 383) fail(`the face does not fill the screen: ${JSON.stringify(b)}`);
else step("the face fills the screen");
await rest().then(() => step("it starts awake, even at night"), () => fail("it did not start awake"));
await phone.screenshot({ path: `${out}/deskbot.png` });

const eyes = () => phone.locator(".face").evaluate((e) => [Number(e.style.getPropertyValue("--lx")), Number(e.style.getPropertyValue("--ly"))]);
await phone.mouse.click(427, 330);
await mood("joy", "a tap makes it laugh");
await rest();
await phone.mouse.click(273, 157);
await mood("oops", "a poke in the eye makes it wince");
await rest();
await phone.mouse.move(820, 190);
const [fx] = await eyes();
fx > 0.6 ? step("the eyes follow a finger") : fail(`the eyes did not follow a finger: ${fx}`);

// The keyboard opens the same menu as a long press.
await phone.locator(".face-hit").focus();
await phone.keyboard.press("Enter");
await phone.getByRole("dialog").getByRole("button", { name: "Close" }).click();
await phone.mouse.move(427, 330);
await phone.mouse.down();
await phone.getByRole("dialog").waitFor().then(() => step("holding it opens its menu"), () => fail("no menu on a long press"));
await phone.mouse.up();
await phone.getByRole("dialog").getByRole("button", { name: "Close" }).click();

// Asleep while nobody is at the PC, but a touch wakes it for a while.
await phone.evaluate(() => {
  const say = () => window.__ws.dispatchEvent(new MessageEvent("message", { data: JSON.stringify({ t: "data", topic: "sitting", value: { sit_s: 0, idle_s: 9999 } }) }));
  say();
  window.__idle = setInterval(say, 200);
});
await mood("asleep", "it sleeps while the PC is idle");
await phone.mouse.click(427, 330);
await mood("surprised", "a tap wakes it");
await rest().then(() => phone.waitForTimeout(1500));
if (await phone.locator(".face.m-asleep").count()) fail("it fell asleep again right away");
else step("and it stays awake");
await phone.mouse.click(427, 330);
await mood("joy", "awake, a tap makes it laugh again");
await phone.evaluate(() => {
  clearInterval(window.__idle);
  window.__ws.dispatchEvent(new MessageEvent("message", { data: JSON.stringify({ t: "data", topic: "sitting", value: { sit_s: 5, idle_s: 0 } }) }));
});
await mood("surprised", "it wakes when the PC is used again");
await rest();

if (moveMouse) {
  const move = async (x, y) => {
    execSync(`${moveMouse} ${x} ${y}`);
    await phone.waitForTimeout(300);
  };
  await phone.waitForTimeout(1700);
  await move(600, 300);
  await phone.getByRole("button", { name: "Sync with my mouse" }).click();
  await move(640, 700); // the phone stands below the middle of the screen
  await phone.locator(".face-card .primary").click();
  await phone.waitForTimeout(1800);
  await move(60, 400);
  const left = await eyes();
  await phone.screenshot({ path: `${out}/deskbot-left.png` });
  await move(1220, 400);
  const right = await eyes();
  left[0] < -0.3 && right[0] > 0.3 ? step("the eyes follow the PC's mouse") : fail(`the eyes did not follow the mouse: ${left} then ${right}`);
  if (!feeds.sitting) fail("no working time from the PC");
  // Off means the PC stops sending.
  await save({ ...base, follow: false, breaks: false });
  await phone.waitForTimeout(600);
  const before = feeds.pointer;
  await move(200, 200);
  await move(900, 500);
  feeds.pointer === before ? step("with following off, the PC sends no mouse position") : fail("mouse position still sent while off");
}

// Settings page: another face, and the phone follows.
await admin.reload();
await admin.getByRole("tab", { name: "Layout" }).click();
await admin.locator(".canvas .box").first().click();
const n = await admin.locator(".pet-pick").count();
await admin.locator(".pet-pick").nth(7).click(); // the professor, with glasses
await phone.locator(".face .face-frame").first().waitFor({ timeout: 5000 }).then(() => step(`picker shows ${n} faces and the phone follows`), () => fail("the phone did not follow the settings"));
await admin.screenshot({ path: `${out}/deskbot-admin.png` });

if (errors.length) fail(`page errors: ${errors.join(" | ")}`);
await browser.close();
step(process.exitCode ? "FAILED" : "all passed");
