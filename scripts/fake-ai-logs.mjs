// Writes small fake Claude Code and Codex logs under <home> for testing the
// AI widgets: node scripts/fake-ai-logs.mjs /tmp/aihome
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const home = process.argv[2];
if (!home) throw new Error("usage: fake-ai-logs.mjs <home>");
const now = Date.now();
const iso = (msAgo) => new Date(now - msAgo).toISOString();
const min = 60_000;
const hour = 60 * min;

// Claude Code: a busy block yesterday (sets the estimated limit) and a live session now.
const cdir = join(home, ".claude", "projects", "-work-Dockmo");
mkdirSync(cdir, { recursive: true });
const asst = (id, ago, inTok, outTok, stop = "tool_use") =>
  JSON.stringify({ type: "assistant", timestamp: iso(ago), sessionId: "live-1", cwd: "/work/Dockmo",
    message: { id, model: "claude-opus-5-5", stop_reason: stop,
      usage: { input_tokens: inTok, output_tokens: outTok, cache_read_input_tokens: 90_000, cache_creation_input_tokens: 2_000 } } });
const user = (ago, text) => JSON.stringify({ type: "user", timestamp: iso(ago), sessionId: "live-1", cwd: "/work/Dockmo", message: { role: "user", content: text } });
writeFileSync(join(cdir, "old.jsonl"), [
  JSON.stringify({ type: "user", timestamp: iso(26 * hour), sessionId: "old-1", cwd: "/work/site", message: { content: "hi" } }),
  JSON.stringify({ type: "assistant", timestamp: iso(26 * hour - min), sessionId: "old-1", cwd: "/work/site",
    message: { id: "o1", model: "claude-sonnet-5-5", stop_reason: "end_turn", usage: { input_tokens: 400_000, output_tokens: 200_000 } } }),
].join("\n") + "\n");
writeFileSync(join(cdir, "live-1.jsonl"), [
  user(50 * min, "Add the AI widgets"),
  asst("m1", 49 * min, 20_000, 30_000),
  asst("m2", 30 * min, 30_000, 40_000),
  user(5 * min, "Now the tests"),
  asst("m3", 20_000, 10_000, 20_000),
].join("\n") + "\n");

// Codex: a finished session with rate-limit readings.
const d = new Date(now);
const xdir = join(home, ".codex", "sessions", String(d.getUTCFullYear()), String(d.getUTCMonth() + 1).padStart(2, "0"), String(d.getUTCDate()).padStart(2, "0"));
mkdirSync(xdir, { recursive: true });
const tc = (ago, pct, weekly, total) => JSON.stringify({ timestamp: iso(ago), type: "event_msg", payload: { type: "token_count",
  info: { total_token_usage: { input_tokens: total, cached_input_tokens: total / 2, output_tokens: total / 10 }, last_token_usage: { input_tokens: 5000, cached_input_tokens: 2000, output_tokens: 800 } },
  rate_limits: { primary: { used_percent: pct, window_minutes: 300, resets_at: Math.round((now + 2 * hour) / 1000) },
                 secondary: { used_percent: weekly, window_minutes: 10080, resets_at: Math.round((now + 3 * 24 * hour) / 1000) } } } });
writeFileSync(join(xdir, "rollout-2026-test.jsonl"), [
  JSON.stringify({ timestamp: iso(70 * min), type: "session_meta", payload: { id: "cx-1", cwd: "/work/api" } }),
  JSON.stringify({ timestamp: iso(70 * min), type: "turn_context", payload: { model: "gpt-5.5-codex", cwd: "/work/api" } }),
  JSON.stringify({ timestamp: iso(70 * min), type: "event_msg", payload: { type: "user_message", message: "refactor" } }),
  tc(60 * min, 22, 35, 40_000),
  tc(10 * min, 48, 38, 120_000),
  JSON.stringify({ timestamp: iso(9 * min), type: "event_msg", payload: { type: "task_complete" } }),
].join("\n") + "\n");
// Fake `codex` and `agy` CLIs (Unix shells) for the opt-in CLI refresh.
const bin = join(home, "bin");
mkdirSync(bin, { recursive: true });
const reset = Math.round((now + 3 * hour) / 1000);
writeFileSync(join(bin, "codex"), `#!/bin/sh
[ "$1" = "app-server" ] || exit 1
read a; echo '{"id":1,"result":{}}'; read b; read c
echo '{"id":2,"result":{"rateLimits":{"primary":{"usedPercent":57,"windowDurationMins":300,"resetsAt":${reset}},"secondary":{"usedPercent":41,"windowDurationMins":10080,"resetsAt":${reset + 200000}}}}}'
`, { mode: 0o755 });
writeFileSync(join(bin, "agy"), `#!/bin/sh
[ "$1 $2" = "usage --json" ] || exit 1
echo '{"command":{"name":"usage","data":{"groups":[{"name":"gemini-5h","remaining_fraction":0.7,"reset_in_seconds":4000},{"name":"gemini-weekly","remaining_fraction":0.2,"reset_in_seconds":300000}]}}}'
`, { mode: 0o755 });
console.log(`fake AI logs written under ${home}`);
