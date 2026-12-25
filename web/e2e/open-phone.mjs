// "Open on phone" with a stand-in for adb.
// Usage: node web/e2e/open-phone.mjs <dockmo binary> [screenshot folder]
import { spawn } from "node:child_process";
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { chromium } from "playwright";

const exe = resolve(process.argv[2]);
const shots = process.argv[3];
const root = mkdtempSync(join(tmpdir(), "dockmo-phone-"));
const adb = join(root, "adb");
const log = join(root, "adb.log");
writeFileSync(
  adb,
  `#!/bin/sh
echo "$*" >> "${log}"
case "$*" in
  devices*) echo "List of devices attached"; [ -f "${root}/plugged" ] && echo "A1 device usb:1 model:Demo_Phone";;
  *"am start"*) echo "Starting: Intent";;
esac
exit 0
`,
);
chmodSync(adb, 0o755);
const check = (ok, what) => {
  if (!ok) throw new Error(what);
  console.log(`ok: ${what}`);
};

const app = spawn(exe, ["--no-tray", "--no-open", "--port", "18797"], {
  env: { ...process.env, DOCKMO_HOME: join(root, "home"), DOCKMO_ADB_PATH: adb },
});
const link = await new Promise((done, fail) => {
  let out = "";
  const read = (d) => {
    out += d;
    const m = out.match(/http:\/\/127\.0\.0\.1:\d+\/login#t=[\w-]+/);
    if (m) done(m[0]);
  };
  app.stdout.on("data", read);
  app.stderr.on("data", read);
  app.on("exit", () => fail(new Error(`Dockmo stopped: ${out}`)));
});
const browser = await chromium.launch();
try {
  const page = await browser.newPage({ viewport: { width: 1200, height: 900 }, deviceScaleFactor: 2 });
  await page.goto(link);
  await page.getByRole("button", { name: "Pair a phone" }).click();
  const button = page.getByRole("button", { name: "Open on phone" });
  check((await button.count()) === 0, "no button before a phone is paired");
  const pairUrl = await page.evaluate(async () => (await (await fetch("/api/status")).json()).offer.links[0].url);

  const ctx = await browser.newContext({
    ignoreHTTPSErrors: true,
    userAgent: "Mozilla/5.0 (Linux; Android 14; K) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36",
  });
  const phone = await ctx.newPage();
  // Reached over loopback, because a test machine may have no home network.
  const here = (u) => u.replace(/\/\/[^:]+:/, "//127.0.0.1:");
  await phone.goto(here(pairUrl));
  await phone.locator("input").fill("Demo phone");
  await phone.locator("button[type=submit]").click();
  await page.getByRole("button", { name: "Confirm" }).click();
  await phone.close();

  // The first-run cards would push the QR code down in the pictures.
  await page.getByRole("button", { name: "Keep the default for now" }).click();
  await button.click();
  const status = page.locator("#open-phone [role=status]");
  await status.getByText("No phone with USB debugging").waitFor();
  check(true, "without a phone on USB it says to scan");
  const url = await page.locator("#open-phone code.link").textContent();
  check(!url.includes("#"), "the code has no pairing secret");
  if (shots) await page.screenshot({ path: join(shots, "open-on-phone-qr.png") });

  writeFileSync(join(root, "plugged"), "");
  await page.getByRole("button", { name: "Try USB again" }).click();
  await status.getByText("Opened on Demo Phone").waitFor();
  const calls = readFileSync(log, "utf8");
  check(calls.includes(`-d ${url} `) && calls.includes("-p com.android.chrome"), "over USB it opens the same address in the paired browser");
  if (shots) await page.screenshot({ path: join(shots, "open-on-phone-usb.png") });

  const again = await ctx.newPage();
  await again.goto(here(url));
  await again.getByText("Start dock").first().waitFor();
  check(true, "the paired phone gets the dock without pairing again");
} finally {
  await browser.close();
  app.removeAllListeners("exit");
  app.kill("SIGKILL");
  if (existsSync(root)) rmSync(root, { recursive: true, force: true, maxRetries: 20, retryDelay: 200 });
}
