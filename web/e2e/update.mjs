// End-to-end check of one-click updates with real programs on this system:
// a refused download, a refused signature, a new version that won't start
// (must go back by itself) and a good update.
//
// Build (feature update-test, see crates/dockmo-server/Cargo.toml), then:
//   node web/e2e/update.mjs <old program> <new 9.9.9 program> <sign_update program>
// Set E2E_SHOTS=<folder> to also click through the page and take pictures.
import { execFileSync, spawn } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, copyFileSync, existsSync, mkdirSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";

const [oldExe, newExe, signer] = process.argv.slice(2).map((p) => resolve(p));
const win = process.platform === "win32";
const EXE = win ? "dockmo.exe" : "dockmo";
const NEW = "9.9.9";
const target = `${{ win32: "windows", darwin: "macos", linux: "linux" }[process.platform]}-${process.arch}`;
const shots = process.env.E2E_SHOTS;
const step = (m) => console.log(`[update] ${m}`);
const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const root = mkdtempSync(join(tmpdir(), "dockmo-update-"));
let child;
const check = (ok, m) => {
  if (!ok) throw new Error(m);
};
async function until(what, f, ms = 60_000) {
  const end = Date.now() + ms;
  for (;;) {
    const v = await Promise.resolve().then(f).catch(() => null);
    if (v) return v;
    if (Date.now() > end) throw new Error(`timed out: ${what}`);
    await sleep(200);
  }
}

// A release: the archive as build.yml makes it, and the signed list.
const top = `dockmo-${NEW}-${target}`;
mkdirSync(join(root, top));
copyFileSync(newExe, join(root, top, EXE));
chmodSync(join(root, top, EXE), 0o755);
const file = `${top}.${win ? "zip" : "tar.gz"}`;
if (win) execFileSync("7z", ["a", file, top], { cwd: root, stdio: "ignore" });
else execFileSync("tar", ["czf", file, top], { cwd: root });
const archive = readFileSync(join(root, file));
const list = join(root, "dockmo-update.json");
writeFileSync(list, JSON.stringify({
  schema: 1, version: NEW, notes: "A test release.\nFaster start and a few fixes.",
  assets: { [target]: { file, size: archive.length, sha256: createHash("sha256").update(archive).digest("hex") } },
}));
const key = execFileSync(signer, [list]).toString().trim();
const files = { [file]: archive, "dockmo-update.json": readFileSync(list), "dockmo-update.json.minisig": readFileSync(`${list}.minisig`) };
let tamper = "";
let hits = 0;
const web = createServer((q, r) => {
  hits++;
  const name = q.url.split("/").pop();
  let body = files[name];
  if (!body) return r.writeHead(404).end();
  if (name === tamper) {
    body = Buffer.from(body);
    body[body.length >> 1] ^= 1;
  }

  r.writeHead(200, { "content-length": body.length });
  r.end(body);
});
await new Promise((r) => web.listen(0, "127.0.0.1", r));

const app = join(root, "app folder");
const home = join(root, "home");
const linkFile = join(root, "link.txt");
const exe = join(app, EXE);
let cookie = "";
let origin = "";

async function login() {
  const link = await until("settings link", () => existsSync(linkFile) && readFileSync(linkFile, "utf8").includes("#t=") && readFileSync(linkFile, "utf8"));
  rmSync(linkFile);
  const u = new URL(link);
  origin = u.origin;
  const r = await fetch(`${origin}/api/login`, {
    method: "POST", headers: { "content-type": "application/json", origin }, body: JSON.stringify({ token: new URLSearchParams(u.hash.slice(1)).get("t") }),
  });
  check(r.ok, "login failed");
  cookie = r.headers.get("set-cookie").split(";")[0];
}
const get = async (p) => (await fetch(origin + p, { headers: { cookie } })).json();
const post = (p, b) => fetch(origin + p, { method: "POST", headers: { "content-type": "application/json", origin, cookie }, body: JSON.stringify(b) });
const update = async () => (await get("/api/status")).update;

async function start(env = {}) {
  // Windows frees the files of an ended program a moment later.
  rmSync(app, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  rmSync(home, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
  rmSync(linkFile, { force: true });
  mkdirSync(app);
  copyFileSync(oldExe, exe);
  chmodSync(exe, 0o755);
  child = spawn(exe, [...(process.env.E2E_TRAY ? [] : ["--no-tray"]), "--no-open", "--port", "18799"], {
    env: { ...process.env, DOCKMO_HOME: home, DOCKMO_TEST_LINK_FILE: linkFile, DOCKMO_TEST_UPDATE_KEY: key, DOCKMO_TEST_UPDATE_URL: `http://127.0.0.1:${web.address().port}`, ...env },
    stdio: process.env.E2E_LOG ? "inherit" : "ignore",
  });
  await login();
}
/** Ends whichever Dockmo runs now, also one the watcher started. */
function stop() {
  if (win) {
    try {
      execFileSync("powershell", ["-NoProfile", "-Command", `Get-Process dockmo* | Where-Object { $_.Path -like '*${basename(root)}*' } | Stop-Process -Force`], { stdio: "ignore" });
    } catch {}
  } else {
    try {
      execFileSync("pkill", ["-9", "-f", app], { stdio: "ignore" });
    } catch {}
  }
}

try {
  await start();
  const before = await get("/api/status");
  check(before.update.auto === null && !before.update.available, "must ask first");
  await sleep(1500);
  check(hits === 0, "no connection before the user agrees");
  step("asks first, no connection until then");

  await post("/api/settings", { allow_vpn: true });
  await post("/api/update", { auto: true });
  await until("update found", async () => (await update()).available?.version === NEW);
  check(/update_check = true/.test(readFileSync(join(home, "config.toml"), "utf8")), "choice not saved");
  step("found the new version after a yes");

  for (const [what, error] of [[file, "bad_download"], ["dockmo-update.json", "bad_signature"], ["dockmo-update.json.minisig", "bad_signature"]]) {
    tamper = what;
    await post("/api/update", { action: "install", version: NEW });
    const u = await until("refusal", async () => { const x = await update(); return !x.busy && x.error && x; });
    check(u.error === error, `changed ${what}: expected ${error}, got ${u.error}`);
    check(readFileSync(exe).equals(readFileSync(oldExe)), "program was touched");
    check(readdirSync(app).join() === EXE, `leftovers: ${readdirSync(app)}`);
    step(`changed ${what}: refused (${error})`);
  }
  tamper = "";
  stop();

  await start({ DOCKMO_TEST_FAIL_START: NEW });
  await post("/api/settings", { allow_vpn: true });
  const cert = readFileSync(join(home, "config.toml"), "utf8");
  await post("/api/update", { action: "install", version: NEW }); // finds it by itself
  await login();
  let s = await get("/api/status");
  check(s.version === before.version && s.update.result?.ok === false, `should be back: ${JSON.stringify(s.update)}`);
  check(s.allow_vpn, "settings lost");
  check(readFileSync(join(home, "config.toml"), "utf8") === cert, "settings changed");
  check(readFileSync(exe).equals(readFileSync(oldExe)), "old program not restored");
  check(!existsSync(join(home, "update-backup")), "settings copy left behind");
  step("a version that won't start: went back by itself");
  stop();
  await sleep(500);

  await start();
  await post("/api/settings", { allow_vpn: true });
  const layout = JSON.stringify(await get("/api/layout"));
  const fp = (await get("/api/status")).fingerprint;
  if (shots) await clickThrough();
  else await post("/api/update", { action: "install", version: NEW });
  await login();
  s = await get("/api/status");
  check(s.version === NEW && s.update.result?.ok === true, `not updated: ${s.version} ${JSON.stringify(s.update)}`);
  check(s.port === 18799, "start options lost");
  check(s.allow_vpn && s.fingerprint === fp && JSON.stringify(await get("/api/layout")) === layout, "settings, key or layout changed");
  if (!win) check(child.exitCode === null && child.signalCode === null, "should stay the same process");
  await until("cleanup", () => readdirSync(app).join() === EXE && !existsSync(join(home, "update-backup")));
  if (!win) check((statSync(join(home, "config.toml")).mode & 0o77) === 0, "config readable by others");
  step("updated, settings kept, old files removed");
  if (shots) await picture("3-done");
  console.log("[update] all good");
} catch (e) {
  console.error(`[update] FAILED: ${e.message}`);
  process.exitCode = 1;
} finally {
  stop();
  await browser?.close();
  web.close();
  web.closeAllConnections();
  await sleep(500);
  try {
    rmSync(root, { recursive: true, force: true });
  } catch {}
}

var browser;
async function open() {
  browser ??= await createRequire(import.meta.url)("playwright").chromium.launch();
  const c = await browser.newContext({ viewport: { width: 1100, height: 800 }, deviceScaleFactor: 2 });
  const [name, value] = cookie.split("=");
  await c.addCookies([{ name, value, url: origin }]);
  const p = await c.newPage();
  await p.goto(origin);
  return p;
}
async function picture(name, page) {
  const p = page ?? (await open());
  await p.waitForTimeout(700);
  await p.screenshot({ path: join(shots, `update-${name}.png`) });
}
async function clickThrough() {
  mkdirSync(shots, { recursive: true });
  const p = await open();
  await p.getByRole("button", { name: "Yes, check once a day" }).waitFor();
  await picture("1-ask", p);
  await p.getByRole("button", { name: "Yes, check once a day" }).click();
  await p.getByRole("button", { name: "Update now" }).waitFor();
  await picture("2-available", p);
  await p.locator("#updates").scrollIntoViewIfNeeded();
  await picture("2-settings", p);
  await p.getByRole("button", { name: "Update now" }).click();
  await p.getByText("Dockmo is restarting").waitFor();
}
