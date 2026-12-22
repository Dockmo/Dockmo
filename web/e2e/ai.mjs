// End-to-end check of the AI coding widgets. Run the helper with HOME pointing
// at fake logs (scripts/fake-ai-logs.mjs) first, then:
// node web/e2e/ai.mjs <settings-link> <lan-port> <dockmo-home> [browser]
import { createRequire } from "node:module";
import { mkdirSync, readFileSync } from "node:fs";
const require = createRequire(import.meta.url);
const pw = require("playwright");

const [adminLink, lanPort, dockmoHome, which = "chromium"] = process.argv.slice(2);
const out = process.env.E2E_OUT || "/tmp/dockmo-e2e";
mkdirSync(out, { recursive: true });
const browser = await pw[which].launch();
const step = (m) => console.log(`[${which} ai] ${m}`);
const fail = (m) => { console.error(`[${which} ai] FAIL: ${m}`); process.exitCode = 1; };

const admin = await (await browser.newContext({ viewport: { width: 1100, height: 900 } })).newPage();
await admin.goto(adminLink);
await admin.getByText("Dockmo settings").first().waitFor();
const api = (path, body) => admin.evaluate(async ([p, b]) => {
  const r = await fetch(p, b === undefined ? {} : { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify(b) });
  return r.json();
}, [path, body]);

// Put the AI coding template first.
const tpl = await api("/api/templates");
const ai = tpl.find((x) => x.name === "ai").page;
const l = await api("/api/layout");
l.pages = [ai, ...l.pages.filter((p) => p.id !== "ai")];
l.home = "ai";
await api("/api/layout", l);
step("AI page added");

// Pair a phone.
await admin.getByRole("button", { name: "Pair a phone" }).click();
await admin.locator("img.qr").waitFor();
const st = await api("/api/status");
const link = st.offer.links[0].url.replace(/https:\/\/[^/]+/, `https://127.0.0.1:${lanPort}`);
const phone = await (await browser.newContext({ ignoreHTTPSErrors: true, viewport: { width: 844, height: 390 }, hasTouch: which !== "firefox" })).newPage();
const errors = [];
phone.on("pageerror", (e) => errors.push(String(e)));
await phone.goto(link);
await phone.getByRole("button", { name: "Pair" }).click();
await admin.getByRole("button", { name: "Confirm" }).click();
await phone.getByRole("button", { name: "Start dock" }).click({ timeout: 15000 });
await phone.getByRole("button", { name: "Close", exact: true }).click().catch(() => {});

await phone.locator(".ai-row", { hasText: "Dockmo" }).waitFor({ timeout: 10000 });
await phone.locator(".ai-row", { hasText: "api" }).waitFor();
step("sessions from Claude Code and Codex logs show");
const info = JSON.parse(readFileSync(`${dockmoHome}/hook.json`, "utf8"));
await phone.locator(".k-ai_limits .ai-split").first().waitFor();
let ring = await phone.locator(".k-ai_limits").textContent();
if (!/48%/.test(ring) || !/38%/.test(ring)) fail(`Codex split ring should show 48% / 38%: ${ring}`);

// Real limits through the official status lines (Claude Code, Antigravity).
const statusline = (tool, payload) => fetch(`http://127.0.0.1:${info.port}/hook/v1`, {
  method: "POST",
  headers: { "Content-Type": "application/json", "x-dockmo-hook": info.token },
  body: JSON.stringify({ tool, kind: "statusline", payload }),
}).then((r) => r.json());
const inS = (h) => Math.round(Date.now() / 1000 + h * 3600);
await statusline("claude", { session_id: "live-1", model: { display_name: "Opus" }, rate_limits: { five_hour: { used_percentage: 23.5, resets_at: inS(2) }, seven_day: { used_percentage: 61, resets_at: inS(50) } } });
await statusline("antigravity", { session_id: "g1", cwd: "/work/web", quota: { "gemini-5h": { remaining_fraction: 0.9, reset_in_seconds: 3000 }, "gemini-weekly": { remaining_fraction: 0.55, reset_in_seconds: 400000 } } });
await phone.locator(".k-ai_limits", { hasText: "61%" }).waitFor({ timeout: 40000 });
ring = await phone.locator(".k-ai_limits").textContent();
if (!/24%/.test(ring) || !/45%/.test(ring)) fail(`real Claude and Antigravity limits missing: ${ring}`);
step(`limits on one screen: ${ring.replace(/\s+/g, " ")}`);
await phone.screenshot({ path: `${out}/phone-ai.png` });

// Every size on the "AI limits" template.
const lim = tpl.find((x) => x.name === "limits").page;
const l2 = await api("/api/layout");
l2.pages = [lim, ...l2.pages.filter((p) => p.id !== "limits")];
l2.home = "limits";
await api("/api/layout", l2);
await phone.locator(".ai-limits.large .ai-bar").first().waitFor({ timeout: 10000 });
await phone.locator(".ai-limits.medium .ai-rings").first().waitFor();
await phone.locator(".ai-limits.small .ai-split").first().waitFor();
const realTags = await phone.locator(".ai-limits.large .ai-src.real").count();
const estTags = await phone.locator(".ai-limits.large .ai-src.est").count();
if (realTags !== 3 || estTags !== 0) fail(`real/est tags: ${realTags} real, ${estTags} est`);
await phone.screenshot({ path: `${out}/phone-ai-sizes.png` });
step("small, medium and large sizes show; all three tools marked real");
l2.pages = [ai, ...l2.pages.filter((p) => p.id !== "limits" && p.id !== "ai")];
l2.home = "ai";
await api("/api/layout", l2);
await phone.locator(".k-ai_prompts").waitFor({ timeout: 10000 });

// A permission prompt through the hook endpoint.
const hook = fetch(`http://127.0.0.1:${info.port}/hook/v1`, {
  method: "POST",
  headers: { "Content-Type": "application/json", "x-dockmo-hook": info.token },
  body: JSON.stringify({ tool: "claude", payload: { hook_event_name: "PermissionRequest", session_id: "live-1", cwd: "/work/Dockmo", tool_name: "Bash", tool_input: { command: "cargo test --workspace" } } }),
}).then((r) => r.json());
await phone.locator(".ai-prompt", { hasText: "cargo test --workspace" }).waitFor({ timeout: 10000 });
await phone.screenshot({ path: `${out}/phone-ai-prompt.png` });
await phone.getByRole("button", { name: "Allow" }).click();
await phone.getByText("Approve this phone on the PC first").waitFor();
await admin.getByRole("button", { name: "Always allow" }).click();
const res = await hook;
const outJson = res.out ? JSON.parse(res.out) : null;
if (outJson?.hookSpecificOutput?.decision?.behavior !== "allow") fail(`hook got ${JSON.stringify(res)}`);
else step("phone answer reached the hook");

// The banner shows on another page.
await phone.locator(".dot-btn").nth(2).click();
const hook2 = fetch(`http://127.0.0.1:${info.port}/hook/v1`, {
  method: "POST",
  headers: { "Content-Type": "application/json", "x-dockmo-hook": info.token },
  body: JSON.stringify({ tool: "claude", payload: { hook_event_name: "PermissionRequest", session_id: "live-1", cwd: "/work/Dockmo", tool_name: "AskUserQuestion",
    tool_input: { questions: [{ question: "Which database?", header: "DB", options: [{ label: "SQLite" }, { label: "Postgres" }], multiSelect: false }] } } }),
}).then((r) => r.json());
await phone.locator(".ai-banner .ai-prompt", { hasText: "Which database?" }).waitFor({ timeout: 10000 });
await phone.screenshot({ path: `${out}/phone-ai-banner.png` });
await phone.locator(".ai-banner").getByRole("button", { name: "SQLite" }).click();
await phone.locator(".ai-banner").getByRole("button", { name: "Send" }).click();
const res2 = await hook2;
const ans = res2.out ? JSON.parse(res2.out).hookSpecificOutput?.decision?.updatedInput?.answers : null;
if (ans?.["Which database?"] !== "SQLite") fail(`question answer: ${JSON.stringify(res2)}`);
else step("question answered from the banner");

// Opt-in CLI refresh (fake codex/agy on the helper's PATH in CI).
await api("/api/ai/settings", { cli_refresh: true });
const cli = await api("/api/ai/cli_read", {});
if (cli.cli?.codex?.result !== "ok" || cli.cli?.antigravity?.result !== "ok") fail(`CLI read: ${JSON.stringify(cli.cli)}`);
else {
  await phone.locator(".dot-btn").nth(0).click();
  await phone.locator(".k-ai_limits", { hasText: "57%" }).waitFor({ timeout: 10000 }).catch(async (e) => {
    console.log("limits text:", await phone.locator(".k-ai_limits").allTextContents());
    await phone.screenshot({ path: `${out}/cli-fail.png` });
    throw e;
  });
  await phone.locator(".k-ai_limits", { hasText: "80%" }).waitFor({ timeout: 10000 });
  step("CLI refresh: Codex 57% and Antigravity weekly 80% reach the phone");
}

await admin.getByRole("tab", { name: "AI coding" }).click();
await admin.getByText("Tools on this computer").waitFor();
await admin.screenshot({ path: `${out}/admin-ai.png` });
step("settings page AI tab");
if (errors.length) fail(`page errors: ${errors.join(" | ")}`);
await browser.close();
step(process.exitCode ? "FAILED" : "all passed");
