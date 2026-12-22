// Settings without the tray icon: starting Dockmo again, and the button on the
// signed-out page. Usage: node web/e2e/reopen.mjs <dockmo built with update-test>
// E2E_TRAY=1 runs it with the tray icon.
import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { setTimeout as sleep } from "node:timers/promises";

const exe = resolve(process.argv[2]);
const root = mkdtempSync(join(tmpdir(), "dockmo-reopen-"));
const linkFile = join(root, "link.txt");
const opts = { env: { ...process.env, DOCKMO_HOME: join(root, "home"), DOCKMO_TEST_LINK_FILE: linkFile }, encoding: "utf8", timeout: 20_000 };
const args = [...(process.env.E2E_TRAY ? [] : ["--no-tray"]), "--port", "18798"];
const check = (ok, what) => {
  if (!ok) throw new Error(what);
  console.log(`ok: ${what}`);
};
/** The next settings link Dockmo "opens" (test builds write it to a file). */
async function nextLink() {
  for (let i = 0; i < 100; i++) {
    const link = existsSync(linkFile) ? readFileSync(linkFile, "utf8") : "";
    if (link.includes("#t=")) {
      rmSync(linkFile);
      return new URL(link);
    }
    await sleep(100);
  }
  throw new Error("no settings link");
}
async function works(link) {
  const r = await fetch(`${link.origin}/api/login`, {
    method: "POST",
    headers: { "content-type": "application/json", origin: link.origin },
    body: JSON.stringify({ token: link.hash.slice(3) }),
  });
  return r.status === 200;
}

const first = spawn(exe, [...args, "--no-open"], { ...opts, timeout: undefined, stdio: "ignore" });
try {
  const { origin } = await nextLink();

  const again = spawnSync(exe, args, opts);
  check(again.status === 0, "a second start ends without an error");
  const link = await nextLink();
  check(link.origin === origin && (await works(link)), "and the running copy opens its settings");
  check(first.exitCode === null, "the first copy keeps running");

  const quiet = spawnSync(exe, [...args, "--no-open"], opts);
  await sleep(500);
  check(quiet.status !== 0 && !existsSync(linkFile), "--no-open opens nothing");

  const press = (from) => fetch(`${origin}/api/open`, { method: "POST", headers: from ? { origin: from } : {} });
  check((await press("https://example.com")).status === 403, "other sites can't press the button");
  const r = await press(origin);
  check(r.status === 200 && !(await r.text()).includes("#t="), "the button answers without the link");
  check(await works(await nextLink()), "and the settings open");
} finally {
  first.kill("SIGKILL");
  await sleep(500);
  rmSync(root, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
}
