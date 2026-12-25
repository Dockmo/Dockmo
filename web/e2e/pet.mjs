// End-to-end check of the pet. Start the helper with an empty
// DOCKMO_HOME, then:
// node web/e2e/pet.mjs <settings-link> <lan-port> [browser]
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
const require = createRequire(import.meta.url);
const pw = require("playwright");

const [adminLink, lanPort, which = "chromium"] = process.argv.slice(2);
const out = process.env.E2E_OUT || "/tmp/dockmo-e2e";
mkdirSync(out, { recursive: true });
const browser = await pw[which].launch();
const step = (m) => console.log(`[${which} pet] ${m}`);
const fail = (m) => { console.error(`[${which} pet] FAIL: ${m}`); process.exitCode = 1; };

const admin = await (await browser.newContext({ viewport: { width: 1280, height: 1000 } })).newPage();
await admin.goto(adminLink);
await admin.getByText("Dockmo settings").first().waitFor();
const api = (path, body) => admin.evaluate(async ([p, b]) => {
  const r = await fetch(p, b === undefined ? {} : { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(b) });
  return { status: r.status, body: await r.json() };
}, [path, body]);

const tpl = (await api("/api/templates")).body.find((x) => x.page.id === "petdesk");
if (!tpl) fail("no pet page template");
const l = (await api("/api/layout")).body;
l.pages = [tpl.page, { id: "two", name: "Two", cols: 4, rows: 4, widgets: [] }];
l.home = "petdesk";
const save = (config) => {
  l.pages[0].widgets[0].config = config;
  return api("/api/layout", l);
};
const base = { breaks: false, name: "Zuzu", talk: "some", sleep_min: 0, lines: "Hello from the PC" };
if ((await save(base)).status !== 200) fail("layout refused");

await admin.getByRole("button", { name: "Pair a phone" }).click();
await admin.locator("img.qr").waitFor();
const link = (await api("/api/status")).body.offer.links[0].url.replace(/https:\/\/[^/]+/, `https://127.0.0.1:${lanPort}`);
const phone = await (await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 854, height: 384 }, hasTouch: which !== "firefox", ...(which === "chromium" ? { permissions: ["accelerometer"] } : {}) })).newPage();
phone.setDefaultTimeout(10000);
const errors = [];
phone.on("pageerror", (e) => errors.push(String(e)));
phone.on("console", (m) => m.type() === "error" && /Content Security|Refused/.test(m.text()) && errors.push(m.text()));
// Behave like an iPhone when asked to: the sensor needs a tap and a yes.
await phone.addInitScript(() => {
  if (!localStorage.getItem("likeIphone")) return;
  navigator.permissions.query = async () => { throw new TypeError("not here"); };
  DeviceMotionEvent.requestPermission = async () => (window.__asked = navigator.userActivation?.isActive ?? true, "granted");
});
await phone.goto(link);
await phone.getByRole("button", { name: "Pair" }).click();
await admin.getByRole("button", { name: "Confirm" }).click();
const start = () => phone.getByRole("button", { name: "Start dock" }).click({ timeout: 15000 });
await start();

const face = async (f, what) => {
  await phone.locator(`.pet.f-${f}`).waitFor({ timeout: 4000 }).then(() => step(what), () => fail(`${what}: expected face ${f}`));
};
const calm = () => phone.locator(".pet.f-happy").waitFor({ timeout: 8000 });
await face("joy", "it greets you");
const cell = await phone.locator(".cell.k-pet").boundingBox();
if ((await phone.locator(".page").first().locator(".pet").count()) !== 1) fail("the page must show one pet");
else if (cell.width < 853 || cell.height < 383) fail(`the pet's page does not fill the screen: ${JSON.stringify(cell)}`);
else step("one pet fills the screen");
await phone.locator(".pet-say.on").waitFor();
await phone.getByRole("button", { name: /^Zuzu/ }).waitFor();
await phone.screenshot({ path: `${out}/pet-hello.png` });

// Touches, by place on the figure (drawing units, 400 x 320).
const hit = phone.locator(".pet-hit");
const at = async (x, y) => {
  const b = await phone.locator(".pet-stage").boundingBox();
  return [b.x + (x / 400) * b.width, b.y + (y / 320) * b.height];
};
const tap = async (x, y) => phone.mouse.click(...(await at(x, y)));
await calm();
await tap(200, 110);
await face("joy", "a tap on the head makes it laugh");
await calm();
const eye = await phone.locator(".pet-gaze").first().boundingBox();
await phone.mouse.click(eye.x + eye.width / 2, eye.y + eye.height / 2);
await face("oops", "a poke in the eye makes it wince");
await calm();
const [px, py] = await at(140, 225);
await phone.mouse.move(px, py);
await phone.mouse.down();
await phone.mouse.move(px + 70, py, { steps: 5 });
await phone.mouse.move(px, py, { steps: 5 });
await face("love", "stroking it makes hearts");
await phone.mouse.up();
if ((await phone.locator(".pet-bit.heart").count()) === 0) fail("no hearts");
await calm();
await hit.focus();
await phone.keyboard.press("Enter");
await face("joy", "the keyboard can pat it");

// Knocks and shaking, with made-up sensor readings at about 60 a second.
const sensor = (kind) => phone.evaluate((kind) => new Promise((done) => {
  const t0 = performance.now();
  const id = setInterval(() => {
    const t = performance.now() - t0;
    let j = 0;
    if (kind === "knock" && t > 700 && t < 740) j = 5;
    if (kind === "shake" && t > 700 && t < 2500) j = 18 * Math.sin(t / 45);
    const e = new Event("devicemotion");
    Object.defineProperty(e, "accelerationIncludingGravity", { value: { x: 0, y: 7 + j, z: 6.8 } });
    window.dispatchEvent(e);
    if (t > (kind === "shake" ? 2600 : 1100)) {
      clearInterval(id);
      done();
    }
  }, 16);
}), kind);
await calm();
await sensor("still");
if (!(await phone.locator(".pet.f-happy").count())) fail("it reacted to a still phone");
await sensor("knock");
await face("joy", "a knock on the case is a pat");
await calm();
await sensor("shake");
await face("dizzy", "shaking makes it dizzy");

// Off means off.
await save({ ...base, taps: "off" });
await phone.waitForTimeout(500);
await calm();
await sensor("knock");
if (!(await phone.locator(".pet.f-happy").count())) fail("it felt a knock while switched off");
else step("tap sensing can be switched off");

// On an iPhone it must ask first.
await save(base);
await phone.evaluate(() => localStorage.setItem("likeIphone", "1"));
await phone.reload();
await start();
await phone.locator(".pet.f-joy").waitFor(); // the greeting
await calm();
await sensor("knock");
if (!(await phone.locator(".pet.f-happy").count())) fail("it used the sensor before asking");
await phone.getByRole("button", { name: "Let me feel taps" }).click();
if (!(await phone.evaluate(() => window.__asked))) fail("asked outside a tap");
await phone.getByRole("button", { name: "Let me feel taps" }).waitFor({ state: "detached" });
await calm();
await sensor("knock");
await face("joy", "on an iPhone it asks, then feels knocks");

// Settings page: change the character and its outfit.
await admin.reload();
await admin.getByRole("tab", { name: "Layout" }).click();
await admin.locator(".canvas .box").first().click();
const picks = admin.locator(".pet-pick");
const n = await picks.count();
await picks.nth(n - 1).click();
await admin.getByLabel("Wearing").selectOption("glasses");
await phone.locator(".pet .pet-frame").waitFor({ timeout: 5000 }).then(() => step(`picker shows ${n} characters and the phone follows`), () => fail("the phone did not follow the settings"));
await admin.screenshot({ path: `${out}/pet-admin.png` });
await phone.screenshot({ path: `${out}/pet-custom.png` });

if (errors.length) fail(`page errors: ${errors.join(" | ")}`);
await browser.close();
step(process.exitCode ? "FAILED" : "all passed");
