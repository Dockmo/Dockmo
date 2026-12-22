// AI coding settings: log reading, phone answers (hooks), limits.

import { useEffect, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";

interface ToolInfo {
  id: string; label: string; detected: boolean; hooks: boolean; hook_installed: boolean; config_path: string | null;
  statusline: boolean; statusline_installed: boolean; statusline_path: string | null;
}
interface AiStatus {
  settings: { read_logs: boolean; hook_wait_s: number; reply_at_turn_end: boolean; claude_limit_tokens: number; cli_refresh: boolean; cli_refresh_min: number };
  cli: Record<string, { at: number; result: string }>;
  tools: ToolInfo[];
}

async function call(path: string, body?: unknown): Promise<{ ok: boolean; data: AiStatus | null; message?: string }> {
  const r = await fetch(path, body === undefined
    ? { credentials: "same-origin", cache: "no-store" }
    : { method: "POST", headers: { "Content-Type": "application/json" }, credentials: "same-origin", body: JSON.stringify(body) });
  const j = (await r.json().catch(() => null)) as (AiStatus & { message?: string; error?: string }) | null;
  return r.ok ? { ok: true, data: j } : { ok: false, data: null, message: j?.message ?? j?.error ?? String(r.status) };
}

export function AiSettings() {
  const [s, setS] = useState<AiStatus | null>(null);
  const [err, setErr] = useState("");
  const [busy, setBusy] = useState("");
  useEffect(() => {
    void call("/api/ai").then((r) => r.data && setS(r.data));
  }, []);
  if (!s) return <section class="card" />;
  const save = async (patch: Record<string, unknown>) => {
    const r = await call("/api/ai/settings", patch);
    if (r.data) setS(r.data);
  };
  const hook = async (tool: string, install: boolean, what = "hooks") => {
    setBusy(tool);
    setErr("");
    const r = await call(`/api/ai/${what}`, { tool, install });
    setBusy("");
    if (r.data) setS(r.data);
    else setErr(t("admin.ai.error", { msg: r.message ?? "" }));
  };
  const st = s.settings;
  return (
    <>
      <section class="card" aria-labelledby="ai-h">
        <h2 id="ai-h">{t("admin.ai.title")}</h2>
        <p class="muted">{t("admin.ai.intro")}</p>
        <label class="toggle">
          <input type="checkbox" checked={st.read_logs} onChange={(e) => void save({ read_logs: (e.target as HTMLInputElement).checked })} />
          <span>{t("admin.ai.readLogs")}</span>
        </label>
        <div class="field">
          <label for="ai-limit">{t("admin.ai.limit")}</label>
          <input id="ai-limit" type="number" min={0} step={100000} value={st.claude_limit_tokens} onChange={(e) => void save({ claude_limit_tokens: Math.max(0, Number((e.target as HTMLInputElement).value) || 0) })} />
        </div>
      </section>
      <section class="card" aria-labelledby="ai-cli-h">
        <h2 id="ai-cli-h">{t("admin.ai.cli.title")}</h2>
        <p class="muted small">{t("admin.ai.cli.help")}</p>
        <label class="toggle">
          <input type="checkbox" checked={st.cli_refresh} onChange={(e) => void save({ cli_refresh: (e.target as HTMLInputElement).checked })} />
          <span>{t("admin.ai.cli.on")}</span>
        </label>
        <div class="field">
          <label for="ai-cli-min">{t("admin.ai.cli.every")}</label>
          <input id="ai-cli-min" type="number" min={2} max={240} value={st.cli_refresh_min} onChange={(e) => void save({ cli_refresh_min: Math.max(2, Math.min(240, Number((e.target as HTMLInputElement).value) || 5)) })} />
        </div>
        <ul class="ai-tools small">
          {(["codex", "antigravity"] as const).map((id) => {
            const r = s.cli?.[id];
            return (
              <li>
                <strong>{t(`admin.ai.cli.${id}`)}</strong>{" "}
                <span class="muted">{r ? t("admin.ai.cli.last", { time: new Date(r.at).toLocaleTimeString(), result: r.result }) : t("admin.ai.cli.never")}</span>
              </li>
            );
          })}
          <li><strong>{t("admin.ai.cli.claude")}</strong> <span class="muted">{t("admin.ai.cli.claudeWhy")}</span></li>
        </ul>
        <button class="btn" disabled={!st.cli_refresh || busy === "cli"} onClick={async () => {
          setBusy("cli");
          const r = await call("/api/ai/cli_read", {});
          setBusy("");
          if (r.data) setS(r.data);
        }}>{t("admin.ai.cli.now")}</button>
      </section>
      <section class="card" aria-labelledby="ai-tools-h">
        <h2 id="ai-tools-h">{t("admin.ai.tools")}</h2>
        <p class="muted small">{t("admin.ai.permNote")}</p>
        <ul class="ai-tools">
          {s.tools.map((tool) => (
            <li class="row spread">
              <div>
                <strong>{tool.label}</strong>{" "}
                <span class={`badge ${tool.detected ? "ok" : ""}`}>{tool.detected ? t("admin.ai.found") : t("admin.ai.notFound")}</span>{" "}
                {tool.hook_installed ? <span class="badge ok">{t("admin.ai.hookOn")}</span> : null}{" "}
                {tool.statusline_installed ? <span class="badge ok">{t("admin.ai.statuslineOn")}</span> : null}
                {tool.statusline && tool.statusline_path ? <div class="muted small">{t("admin.ai.statuslineHelp", { path: tool.statusline_path })}</div> : null}
                {tool.hooks && tool.config_path ? <div class="muted small">{t("admin.ai.hookHelp", { path: tool.config_path })}</div> : <div class="muted small">{t("admin.ai.noHooks")}</div>}
              </div>
              <div class="row">
                {tool.statusline ? (
                  <button class="btn" disabled={!tool.detected || busy === tool.id} onClick={() => void hook(tool.id, !tool.statusline_installed, "statusline")}>
                    {tool.statusline_installed ? t("admin.ai.statuslineRemove") : t("admin.ai.statusline")}
                  </button>
                ) : null}
                {tool.hooks ? (
                  <button class="btn" disabled={!tool.detected || busy === tool.id} onClick={() => void hook(tool.id, !tool.hook_installed)}>
                    {tool.hook_installed ? t("admin.ai.hookRemove") : t("admin.ai.hookInstall")}
                  </button>
                ) : null}
              </div>
            </li>
          ))}
        </ul>
        {err ? <p class="bad" role="alert">{err}</p> : null}
        <div class="field">
          <label for="ai-wait">{t("admin.ai.wait")}</label>
          <input id="ai-wait" type="number" min={0} max={600} value={st.hook_wait_s} onChange={(e) => void save({ hook_wait_s: Math.max(0, Math.min(600, Number((e.target as HTMLInputElement).value) || 0)) })} />
          <small class="muted">{t("admin.ai.waitHelp")}</small>
        </div>
        <label class="toggle">
          <input type="checkbox" checked={st.reply_at_turn_end} onChange={(e) => void save({ reply_at_turn_end: (e.target as HTMLInputElement).checked })} />
          <span>{t("admin.ai.turnEnd")}</span>
        </label>
        <small class="muted">{t("admin.ai.turnEndHelp")}</small>
      </section>
    </>
  );
}
