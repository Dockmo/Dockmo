// Installing Dockmo, installing over it, removing it, and the one-line
// install scripts, with the real program on this system.
// Usage: node web/e2e/setup.mjs <dockmo built with update-test> [Dockmo.app]
//
// On Linux it runs in a throwaway home folder. On Windows and Macs it changes
// the real user account, so it only runs on build machines there.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { createHash } from "node:crypto";
import { chmodSync, copyFileSync, cpSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { createServer } from "node:http";
import { homedir, tmpdir } from "node:os";
import { basename, join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const [src, app] = process.argv.slice(2).map((p) => resolve(p));
const win = process.platform === "win32";
const mac = process.platform === "darwin";
if ((win || mac) && !process.env.CI) throw new Error("only on build machines: this changes your own account");
const root = mkdtempSync(join(tmpdir(), "dockmo-setup-"));
const home = win || mac ? homedir() : join(root, "home");
mkdirSync(home, { recursive: true });
const linkFile = join(root, "link.txt");
const env = { ...process.env, HOME: home, DOCKMO_TEST_LINK_FILE: linkFile };
for (const k of ["DOCKMO_HOME", "XDG_CONFIG_HOME", "XDG_DATA_HOME"]) delete env[k];
// Programs started with `open` get their environment from here.
if (mac) execFileSync("launchctl", ["setenv", "DOCKMO_TEST_LINK_FILE", linkFile]);
const flags = ["--no-tray", "--port", "18797"];

const check = (ok, what) => {
  if (!ok) throw new Error(`FAILED: ${what}`);
  console.log(`ok: ${what}`);
};
async function until(what, f) {
  for (let i = 0; i < 300; i++) {
    if (f()) return check(true, what);
    await sleep(100);
  }
  check(false, what);
}
async function nextLink() {
  for (let i = 0; i < 300; i++) {
    const link = existsSync(linkFile) ? readFileSync(linkFile, "utf8") : "";
    if (link.includes("#t=")) {
      rmSync(linkFile);
      return new URL(link);
    }
    await sleep(100);
  }
  throw new Error("no settings link");
}
async function session() {
  const link = await nextLink();
  const headers = { "content-type": "application/json", origin: link.origin };
  const r = await fetch(`${link.origin}/api/login`, { method: "POST", headers, body: JSON.stringify({ token: link.hash.slice(3) }) });
  headers.cookie = r.headers.get("set-cookie").split(";")[0];
  return async (path, body) => {
    const r = await fetch(link.origin + path, body ? { method: "POST", headers, body: JSON.stringify(body) } : { headers });
    return r.json();
  };
}

const target = `${{ win32: "windows", darwin: "macos", linux: "linux" }[process.platform]}-${process.arch}`;
const exeName = win ? "dockmo.exe" : "dockmo";
const place = win
  ? join(process.env.LOCALAPPDATA, "Programs", "Dockmo", exeName)
  : mac ? join(home, "Applications/Dockmo.app/Contents/MacOS/dockmo") : join(home, ".local/bin/dockmo");
const data = win ? join(process.env.APPDATA, "dockmo") : join(home, mac ? "Library/Application Support/dockmo" : ".config/dockmo");
const reg = (key, value) => {
  const r = spawnSync("reg", ["query", key, ...(value ? ["/v", value] : [])], { encoding: "utf8" });
  return r.status === 0 ? r.stdout : "";
};
const RUN = "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const autostart = () => {
  if (win) return reg(RUN, "Dockmo");
  const p = join(home, mac ? "Library/LaunchAgents/io.github.dockmo.plist" : ".config/autostart/dockmo.desktop");
  return existsSync(p) ? readFileSync(p, "utf8") : "";
};
const menu = win
  ? [join(process.env.APPDATA, "Microsoft/Windows/Start Menu/Programs/Dockmo.lnk")]
  : mac ? [] : [join(home, ".local/share/applications/io.github.dockmo.desktop"), join(home, ".local/share/icons/hicolor/scalable/apps/io.github.dockmo.svg")];
const listed = () => reg("HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Dockmo");
const present = () => existsSync(place) && menu.every(existsSync) && (!win || listed().includes("--uninstall --ask"));
const absent = () => !existsSync(place) && !menu.some(existsSync) && !autostart() && (!win || !listed());

// The download, as build.yml packs it.
const version = execFileSync(src, ["--version"], { encoding: "utf8" }).trim().split(" ")[1];
const top = `dockmo-${version}-${target}`;
mkdirSync(join(root, top));
const exe = join(root, top, exeName);
copyFileSync(src, exe);
chmodSync(exe, 0o755);
if (app) cpSync(app, join(root, top, "Dockmo.app"), { recursive: true });
const file = `${top}.${win ? "zip" : "tar.gz"}`;
if (win) execFileSync("7z", ["a", file, top], { cwd: root, stdio: "ignore" });
else execFileSync("tar", ["czf", file, top], { cwd: root });
const archive = readFileSync(join(root, file));
let sums = `${createHash("sha256").update(archive).digest("hex")}  ${file}\n`;
const web = createServer((q, r) => {
  const name = basename(q.url);
  r.end(name === file ? archive : name === "SHA256SUMS" ? sums : (r.statusCode = 404, ""));
});
await new Promise((r) => web.listen(0, "127.0.0.1", r));

const run = (cmd, args, extra = {}) =>
  new Promise((done) => {
    const p = spawn(cmd, args, { env: { ...env, ...extra }, stdio: "inherit" });
    const stuck = setTimeout(() => p.kill("SIGKILL"), 60_000);
    p.on("exit", (code) => (clearTimeout(stuck), done(code)));
  });

try {
  if (existsSync(place) || existsSync(data)) throw new Error("Dockmo is already on this computer");
  const first = spawn(exe, flags, { env, stdio: "ignore" });
  let api = await session();
  check((await api("/api/status")).setup.kind === "portable", "an unpacked copy offers to install");
  await api("/api/settings", { autostart: true });
  check(autostart().includes(top), "start at sign-in uses the unpacked copy");

  check((await api("/api/setup", { action: "install" })).ok, "installing from the settings page");
  api = await session();
  check(first.exitCode === 0, "the unpacked copy has quit");
  check((await api("/api/status")).setup.kind === "installed", "the installed copy runs");
  check(present(), "it is among the apps");
  check(!autostart().includes(top) && autostart() !== "", "start at sign-in moved along");

  check((await run(exe, ["--install", ...flags])) === 0, "installing over a running copy");
  api = await session();
  check((await api("/api/status")).setup.kind === "installed", "and it runs again");

  const left = await api("/api/setup", { action: "remove", settings: false });
  check(left.ok && !left.errors.length && !left.program && left.settings, "removing from the settings page");
  await until("program and entries are gone", absent);
  check(existsSync(join(data, "config.toml")) || existsSync(join(data, "hook.json")), "settings are kept");
  await sleep(1500);

  const script = async (extra = {}) => {
    const e = { DOCKMO_VERSION: version, DOCKMO_DOWNLOAD: `http://127.0.0.1:${web.address().port}`, DOCKMO_ALLOW_ROOT: "1", ...extra };
    return win
      ? run("powershell", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", "install.ps1"], { ...e, DOCKMO_ARGS: flags.join(" ") })
      : run("sh", ["install.sh", ...flags], e);
  };
  const good = sums;
  sums = good.replace(/^./, (c) => (c === "0" ? "1" : "0"));
  check((await script()) !== 0 && !existsSync(place), "the install script refuses a damaged download");
  sums = good;
  check((await script()) === 0, "the install script works");
  api = await session();
  check((await api("/api/status")).setup.kind === "installed" && present(), "and Dockmo runs from its place");

  check((await run(place, ["--uninstall", "--delete-settings"])) === 0, "removing with --uninstall");
  await until("program and entries are gone", absent);
  check(!existsSync(data), "settings are deleted when asked");
} finally {
  web.close();
  if (mac) execFileSync("launchctl", ["unsetenv", "DOCKMO_TEST_LINK_FILE"]);
  if (win) spawnSync("taskkill", ["/F", "/IM", "dockmo.exe"]);
  else spawnSync("pkill", ["-f", "no-tray --port 18797"]);
  await sleep(500);
  rmSync(root, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
}
