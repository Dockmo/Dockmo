// End-to-end check of the real UI: starts nothing itself. Run the helper
// first, then: node web/e2e/e2e.mjs <settings-link> <lan-port> [browser]
// browser = chromium (default), webkit or firefox. Screenshots go to
// $E2E_OUT (default /tmp/dockmo-e2e).
import { createRequire } from "node:module";
import { mkdirSync } from "node:fs";
const require = createRequire(import.meta.url);
const pw = require("playwright");

const [adminLink, lanPort, which = "chromium"] = process.argv.slice(2);
const out = process.env.E2E_OUT || "/tmp/dockmo-e2e";
mkdirSync(out, { recursive: true });
const engine = pw[which];
const browser = await engine.launch();
const step = (m) => console.log(`[${which}] ${m}`);
const fail = (m) => { console.error(`[${which}] FAIL: ${m}`); process.exitCode = 1; };

const admin = await (await browser.newContext({ viewport: { width: 1100, height: 900 } })).newPage();
admin.on("dialog", (d) => d.accept());
await admin.goto(adminLink);
await admin.getByText("Dockmo settings").first().waitFor();
if (admin.url().includes("#t=")) fail("token left in the address bar");
step("admin logged in");

// Permissions: a first-run step, then a section that stays. First with a fake
// Mac answer (every state, whatever this computer is), then the real one.
{
  const item = (id, state) => ({ id, state, can_open: true });
  const mac = { os: "macos", listed_as: "Terminal", seen: false, lost: [], items: [item("firewall", "granted"), item("music", "ask"), item("input", "missing"), item("local_network", "unknown")] };
  const asked = [];
  await admin.route("**/api/permissions", (r) => {
    const body = r.request().postDataJSON();
    if (body) asked.push(body);
    if (body?.action === "seen") mac.seen = true;
    return r.fulfill({ json: body?.action === "request" ? { ok: true } : mac });
  });
  await admin.reload();
  const first = admin.locator('[data-permissions="first"]');
  await first.waitFor();
  if ((await first.locator("[data-perm]").first().getAttribute("data-perm")) !== "input") fail("the missing permission is not on top");
  if (!(await first.innerText()).includes("Turn on Terminal under")) fail("the Mac list name is not shown");
  if (/admin\.perms/.test(await first.innerText())) fail("a permission text is missing");
  if (asked.length) fail("asked for a permission before a click");
  await admin.screenshot({ path: `${out}/admin-permissions-first.png`, fullPage: true });
  await first.getByRole("button", { name: "Allow everything" }).click();
  await admin.waitForTimeout(200);
  if (JSON.stringify(asked[0]?.ids) !== '["music","input","local_network"]') fail(`asked for ${JSON.stringify(asked)}`);
  mac.items[2].state = "granted"; // switched on in System Settings
  await first.locator('[data-perm="input"][data-state="granted"]').waitFor({ timeout: 8000 });
  mac.items[2].state = "missing";
  await first.getByRole("button", { name: "Continue without the rest" }).click();
  await admin.locator('#permissions [data-perm="input"][data-state="missing"]').waitFor();
  if (await first.count()) fail("the first-run step came back");
  mac.lost = ["input"];
  const lost = admin.locator('[data-permissions="lost"]');
  await lost.waitFor({ timeout: 8000 });
  if ((await lost.locator("[data-perm]").count()) !== 1) fail("the notice shows more than the lost permission");
  await admin.screenshot({ path: `${out}/admin-permissions-lost.png`, fullPage: true });
  await admin.unroute("**/api/permissions");
  await admin.reload();
  await first.getByRole("button", { name: /^Continue/ }).click();
  await admin.locator("#permissions").waitFor();
  await admin.reload();
  await admin.locator("#permissions").waitFor();
  if (await first.count()) fail("the first-run step shows twice");
  step("permissions step and section");
}

await admin.getByRole("button", { name: "Pair a phone" }).click();
await admin.locator("img.qr").waitFor();
await admin.screenshot({ path: `${out}/admin-pairing.png` });
const st = await admin.evaluate(() => fetch("/api/status").then((r) => r.json()));
const link = st.offer.links[0].url.replace(/https:\/\/[^/]+/, `https://127.0.0.1:${lanPort}`);
step("pair link ready");

const phoneCtx = await browser.newContext({
  ignoreHTTPSErrors: true,
  viewport: { width: 390, height: 844 },
  userAgent: "Mozilla/5.0 (Linux; Android 14; SM-A546B) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0.0.0 Mobile Safari/537.36",
  hasTouch: which !== "firefox",
});
const phone = await phoneCtx.newPage();
phone.on("dialog", (d) => d.accept());
const errors = [];
const warnings = [];
phone.on("console", (m) => {
  if (m.type() !== "error") return;
  const where = m.location()?.url ? ` @ ${m.location().url}:${m.location().lineNumber}` : "";
  // WebKit reports CSP style refusals for its own built-in control styles
  // Our pages use no inline style attributes; log these, do not fail.
  if (which === "webkit" && /stylesheet/.test(m.text())) warnings.push(m.text() + where);
  // The server closes sockets on purpose (reload, revoke); browsers log the
  // dropped connection as an error. The panel reconnects, so only note it.
  else if (/WebSocket connection to .* failed/.test(m.text())) warnings.push(m.text() + where);
  else errors.push(m.text() + where);
});
phone.on("pageerror", (e) => errors.push(String(e)));
await phone.goto(link);
await phone.getByRole("button", { name: "Pair" }).waitFor();
if (phone.url().includes("#")) fail("pairing secret left in the address bar");
await phone.getByRole("button", { name: "Pair" }).click();
const code = (await phone.locator(".checkcode").textContent()).trim();
await phone.screenshot({ path: `${out}/phone-checkcode.png` });
const pcCode = (await admin.locator(".checkcode").textContent()).trim();
if (code !== pcCode) fail(`check codes differ: phone ${code} pc ${pcCode}`);
else step(`check codes match: ${code}`);
await admin.screenshot({ path: `${out}/admin-confirm.png` });
await admin.getByRole("button", { name: "Confirm" }).click();

await phone.getByRole("button", { name: "Start dock" }).click({ timeout: 15000 });
// The dock: home page with widgets and live data.
await phone.locator(".k-clock").waitFor();
await phone.locator(".k-cpu .gauge").waitFor({ timeout: 10000 });
step("dock shows widgets and live CPU data");
await phone.locator("button.shortcut", { hasText: "Mute" }).first().click();
await phone.locator(".shortcut.ok, .shortcut.err").first().waitFor();
step("shortcut press answered by the PC");
await phone.screenshot({ path: `${out}/phone-home.png` });
// Swipe to the next page.
await phone.locator(".dot-btn").nth(1).click();
await phone.locator(".k-disk .disks").waitFor({ timeout: 10000 });
await phone.waitForTimeout(600);
await phone.screenshot({ path: `${out}/phone-system.png` });
step("page switch works");
// Leaving full screen (as phones do when you switch apps) offers a way back.
if (which === "chromium") {
  const full = () => phone.evaluate(() => !!document.fullscreenElement);
  const back = phone.getByRole("button", { name: "Full screen" });
  if (!(await full())) fail("Start dock did not go full screen");
  if (await back.count()) fail("Full screen button shown while full screen");
  await phone.evaluate(() => document.exitFullscreen());
  await back.waitFor({ timeout: 5000 });
  await phone.screenshot({ path: `${out}/phone-left-fullscreen.png` });
  await back.click();
  await back.waitFor({ state: "detached", timeout: 5000 });
  if (!(await full())) fail("Full screen button did not go full screen");
  step("full screen comes back after leaving it");
}

await phone.getByRole("button", { name: "Dock menu" }).click();
await phone.getByText("Connection test").click();
await phone.getByRole("button", { name: "Safe action" }).click();
await phone.getByText("Done").waitFor();
step("safe action ran");

await phone.getByRole("button", { name: "Needs approval" }).click();
await phone.getByText("Waiting for approval on your computer").waitFor();
await admin.getByRole("button", { name: "Allow once" }).waitFor();
await admin.screenshot({ path: `${out}/admin-approval.png` });
await admin.getByRole("button", { name: "Allow once" }).click();
await phone.getByText("Done").waitFor();
step("approval flow works");

// Hold-to-confirm: a short tap is not enough.
const hold = phone.locator("button.hold");
const box = await hold.boundingBox();
await phone.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
await phone.mouse.down();
await phone.waitForTimeout(1800);
await phone.mouse.up();
await phone.getByText("Waiting for approval on your computer").waitFor();
await admin.getByRole("button", { name: "Deny" }).click();
await phone.getByText("Refused: denied").waitFor();
step("hold-to-confirm and deny work");
await phone.screenshot({ path: `${out}/phone-menu.png` });

const wakeText = await phone.locator(".wake").textContent();
step(`wake state: ${wakeText}`);

// Layout editor: add a text widget on the PC, see it on the phone live.
await phone.getByRole("button", { name: "Close", exact: true }).click();
await admin.getByRole("tab", { name: "Layout" }).click();
await admin.getByRole("button", { name: "Add a page" }).click();
await admin.getByRole("button", { name: "Add a widget here" }).first().click();
await admin.locator(".kind-grid").getByRole("button", { name: "Text" }).click();
await admin.locator(".inspector textarea").fill("Hello from the editor");
await admin.getByText("Saved, phones updated").waitFor();
await admin.screenshot({ path: `${out}/admin-editor.png` });
await phone.locator(".dot-btn").nth(4).click();
await phone.getByText("Hello from the editor").waitFor({ timeout: 10000 });
step("layout editor changes show on the phone live");

// Live preview: the real dock in a frame, following the page being edited,
// and the paired phone's own screen size is offered.
const pv = admin.frameLocator(".preview iframe");
await pv.locator(".dock-root").waitFor({ timeout: 15000 });
const st2 = await admin.evaluate(() => fetch("/api/status").then((r) => r.json()));
const ph = st2.devices.find((d) => d.name === "Android phone");
if (!ph?.screen?.w) fail("phone did not report its screen size");
await admin.locator(".preview select").selectOption(`dev-${ph.id}`);
const fw = await admin.locator(".preview iframe").evaluate((f) => f.getBoundingClientRect().width / parseFloat(getComputedStyle(f.closest(".device-screen")).getPropertyValue("--scale") || "1"));
if (Math.abs(fw - ph.screen.w) > 2) fail(`preview width ${fw} != phone ${ph.screen.w}`);
await admin.locator(".preview").screenshot({ path: `${out}/admin-preview.png` });
// Safe areas: the landscape phone preset has a 47 px left inset; tiles move in.
await admin.locator(".preview select").selectOption("phone-l");
await admin.waitForTimeout(800);
const padL = await pv.locator(".page").first().evaluate((el) => getComputedStyle(el).paddingLeft);
if (padL !== "47px") fail(`preview ignores the safe area (padding-left ${padL})`);
await admin.locator(".preview select").selectOption(`dev-${ph.id}`);
// Drag a page tab to a new place; the phone gets the new order.
const before = (await admin.evaluate(() => fetch("/api/layout").then((r) => r.json()))).pages.map((p) => p.id);
await admin.locator(".tabs .tab[draggable]").nth(1).dragTo(admin.locator(".tabs .tab[draggable]").nth(0));
await admin.getByText("Saved, phones updated").waitFor();
const after = (await admin.evaluate(() => fetch("/api/layout").then((r) => r.json()))).pages.map((p) => p.id);
if (after[0] !== before[1] || after[1] !== before[0]) fail(`drag did not reorder pages: ${before} -> ${after}`);
await admin.locator(".tabs .tab[draggable]").nth(0).focus();
await admin.keyboard.press("Alt+ArrowRight");
await admin.getByText("Saved, phones updated").waitFor();
const back = (await admin.evaluate(() => fetch("/api/layout").then((r) => r.json()))).pages.map((p) => p.id);
if (back[0] !== before[0]) fail(`Alt+Arrow did not move the page back: ${back}`);
await admin.locator(".tabs .tab[draggable]").last().click();
await admin.screenshot({ path: `${out}/admin-editor-palette.png`, fullPage: true });
// Palette: drag a widget onto an empty square, and click one to add it.
const nW = async () => (await admin.evaluate(() => fetch("/api/layout").then((r) => r.json()))).pages.at(-1).widgets.length;
const n0 = await nW();
await admin.locator(".palette .chip-w", { hasText: /^Clock$/ }).dragTo(admin.locator(".canvas .slot").last());
await admin.getByText("Saved, phones updated").waitFor();
if ((await nW()) !== n0 + 1) fail("dragging a widget onto the page did not add it");
// Dropping on a widget finds the nearest free square; the palette stays visible.
await admin.locator(".palette .chip-w", { hasText: /^Date$/ }).dragTo(admin.locator(".canvas .box").last());
for (let i = 0; i < 30 && (await nW()) !== n0 + 2; i++) await admin.waitForTimeout(100);
if ((await nW()) !== n0 + 2) fail("dropping on a taken square did not place the widget nearby");
if (!(await admin.locator(".palette .chip-w").first().isVisible())) fail("palette hidden after a drop");
await admin.locator(".canvas").click({ position: { x: 2, y: 2 } }).catch(() => {});
step("live preview shows the dock at the phone's size; pages reorder by drag and keyboard");

// v0.2: trackpad and OBS widgets. Input asks the PC on first touch.
for (const kind of ["Trackpad", "OBS"]) {
  await admin.getByRole("button", { name: "Add a widget here" }).first().click();
  await admin.locator(".kind-grid").getByRole("button", { name: kind, exact: true }).click();
  await admin.getByText("Saved, phones updated").waitFor();
}
await phone.locator(".k-trackpad .trackpad").waitFor({ timeout: 10000 });
await phone.getByText("Turn on OBS control in Dockmo settings on your computer.").waitFor({ timeout: 10000 });
// v0.2: processes widget, full list, and end-process gated by confirm + PC approval.
await admin.getByRole("button", { name: "Add a widget here" }).first().click();
await admin.locator(".kind-grid").getByRole("button", { name: "Processes" }).click();
await admin.getByText("Saved, phones updated").waitFor();
await phone.locator(".procs .proc").first().waitFor({ timeout: 10000 });
await phone.getByRole("button", { name: "All processes" }).click();
await phone.locator(".sheet.full .proc").first().waitFor({ timeout: 10000 });
await phone.screenshot({ path: `${out}/phone-processes.png` });
await phone.locator(".sheet.full").getByRole("button", { name: "Close", exact: true }).click();
step("process list and full list work");
await phone.locator(".procs .proc button").first().click();
await phone.locator(".sheet .btn.danger").click();
await phone.getByText("Waiting for approval on your computer").waitFor({ timeout: 10000 });
await admin.getByRole("tab", { name: "Phones" }).click();
await admin.getByRole("button", { name: "Deny" }).click();
await phone.locator(".sheet .error").waitFor({ timeout: 10000 });
await phone.getByRole("button", { name: "Cancel" }).click();
step("end process needs confirmation and PC approval");
await admin.getByRole("tab", { name: "Phones" }).click();
await phone.locator(".k-trackpad .trackpad").click();
await phone.getByText("Approve this on your computer…").waitFor();
await admin.getByText("Trackpad and keyboard").first().waitFor();
await admin.getByRole("button", { name: "Allow once" }).click();
await phone.locator(".k-trackpad .hint", { hasText: "Tap to click" }).waitFor();
await phone.screenshot({ path: `${out}/phone-input-obs.png` });
if (process.env.E2E_INPUT) {
  // Only with a real desktop session (e.g. Xvfb): move, click, scroll.
  const tp = await phone.locator(".k-trackpad .trackpad").boundingBox();
  await phone.mouse.move(tp.x + 20, tp.y + 20);
  await phone.mouse.down();
  await phone.mouse.move(tp.x + 120, tp.y + 160, { steps: 20 });
  await phone.mouse.up();
  await phone.locator(".k-trackpad .trackpad").click();
  await phone.waitForTimeout(800);
  if (await phone.getByText("Your computer couldn't do that.").count()) throw new Error("input failed on the PC");
  step("trackpad moves and clicks reached the desktop");
}
step("trackpad asks the PC first; OBS widget explains setup");

// Reload keeps the pairing (cookie).
await phone.reload();
await phone.getByRole("button", { name: "Start dock" }).waitFor();
step("pairing survives reload");

await admin.locator(".device", { hasText: "Android phone" }).getByRole("button", { name: "Remove" }).click();
await phone.getByText("This device was removed").waitFor({ timeout: 10000 });
await phone.screenshot({ path: `${out}/phone-revoked.png` });
step("revoke is instant");

// Desk View on this PC: same dock, no pairing, rides on the settings login.
const desk = await admin.context().newPage();
const deskErrors = [];
desk.on("console", (m) => m.type() === "error" && !/stylesheet|WebSocket connection/.test(m.text()) && deskErrors.push(m.text()));
const [deskPage] = await Promise.all([admin.context().waitForEvent("page"), admin.getByRole("link", { name: "Open Desk View" }).click()]);
await deskPage.close();
await desk.goto(new URL("/desk/", admin.url()).href);
if (await desk.getByRole("button", { name: "Start dock" }).count()) fail("Desk View showed the phone start screen");
await desk.locator(".k-cpu .gauge").waitFor({ timeout: 10000 });
await desk.screenshot({ path: `${out}/desk-view.png` });
if (deskErrors.length) fail(`desk view console errors: ${deskErrors.join(" | ")}`);
await desk.close();
step("Desk View shows the dock on this PC");

if (warnings.length) step(`note: ignored browser messages: ${warnings.join(" | ")}`);
if (errors.length) fail(`phone console errors: ${errors.join(" | ")}`);
await browser.close();
step(process.exitCode ? "FAILED" : "all passed");
