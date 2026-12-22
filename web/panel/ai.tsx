// AI coding widgets: live sessions, quota rings and waiting prompts.
// Data comes from the PC (local logs and hooks); nothing here goes online.

import { useEffect, useRef, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import { formatDuration, formatTokens, type Widget } from "../shared/layout.ts";
import { action, data } from "./connection.ts";

type Props = { w: Widget; page: string };

export type Tool = "claude" | "codex" | "cursor" | "opencode" | "antigravity";
type State = "working" | "waiting" | "idle" | "ended";

interface Tokens { input: number; output: number; cache_read: number; cache_write: number }
export interface Session {
  id: string; tool: Tool; project: string; model: string;
  started_ms: number; last_ms: number; tokens: Tokens; context_tokens: number; turns: number; state: State;
}
export interface Quota {
  tool: Tool; window: string; used_pct: number | null; used_tokens: number | null; limit_tokens: number | null;
  started_ms: number; resets_at_ms: number; burn_per_hour: number | null; forecast_pct: number | null;
  runs_out_ms: number | null; source: "reported" | "estimated";
}
interface Question { question: string; header: string; options: string[]; multi: boolean }
export interface Prompt {
  id: string; tool: Tool; kind: "permission" | "question" | "turn_end"; session_id: string; project: string;
  title: string; detail: string; questions: Question[]; created_ms: number; expires_ms: number;
}

const TOOL_LABEL: Record<Tool, string> = { claude: "Claude Code", codex: "Codex", cursor: "Cursor", opencode: "OpenCode", antigravity: "Antigravity" };
const TOOL_MARK: Record<Tool, string> = { claude: "C", codex: "X", cursor: "Cu", opencode: "O", antigravity: "A" };

function useTick(ms: number) {
  const [, set] = useState(0);
  useEffect(() => {
    const id = setInterval(() => set((n) => n + 1), ms);
    return () => clearInterval(id);
  }, [ms]);
}

export function ago(ms: number, now = Date.now()): string {
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 45) return t("ai.now");
  if (s < 3600) return t("ai.minAgo", { n: Math.round(s / 60) });
  return t("ai.hAgo", { n: Math.round(s / 3600) });
}

const timeOf = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });

/** "in 2h 10m" style countdown. */
export function until(ms: number, now = Date.now()): string {
  const m = Math.max(0, Math.round((ms - now) / 60_000));
  if (m < 60) return t("ai.inMin", { m });
  return t("ai.inHours", { h: Math.floor(m / 60), m: m % 60 });
}

function ToolMark({ tool }: { tool: Tool }) {
  return <span class={`ai-mark t-${tool}`} aria-label={TOOL_LABEL[tool]} title={TOOL_LABEL[tool]}>{TOOL_MARK[tool]}</span>;
}

function Empty({ text, sub }: { text: string; sub?: string }) {
  return (
    <div class="ai-empty">
      <strong>{text}</strong>
      {sub ? <span class="muted">{sub}</span> : null}
    </div>
  );
}

// ---------- sessions ----------

export function AiSessions({ w }: Props) {
  useTick(15_000);
  const d = data.value.ai_sessions as { sessions: Session[]; tools: Tool[]; read_logs: boolean } | undefined;
  const label = String(w.config.label ?? "");
  const tools = (w.config.tools as Tool[] | undefined) ?? [];
  const max = Number(w.config.max ?? 0) || 12;
  if (!d) return <Empty text={t("ai.sessions")} sub={t("ai.loading")} />;
  const list = d.sessions.filter((s) => !tools.length || tools.includes(s.tool)).slice(0, max);
  if (!list.length) {
    return <Empty text={t("ai.none")} sub={d.read_logs ? (d.tools.length ? t("ai.noneSub") : t("ai.noTools")) : t("ai.logsOff")} />;
  }
  return (
    <div class="ai-sessions">
      {label ? <div class="ai-head">{label}</div> : null}
      <ul aria-label={label || t("ai.sessions")}>
        {list.map((s) => (
          <li class={`ai-row s-${s.state}`} key={`${s.tool}:${s.id}`}>
            <ToolMark tool={s.tool} />
            <div class="ai-main">
              <div class="ai-line">
                <strong class="ai-project">{s.project || TOOL_LABEL[s.tool]}</strong>
                <span class={`ai-state s-${s.state}`}>
                  <i aria-hidden="true" />
                  {t(`ai.state.${s.state}`)}
                </span>
              </div>
              <div class="ai-meta muted">
                {[
                  s.model,
                  s.turns ? t("ai.turns", { n: s.turns }) : "",
                  s.tokens.input + s.tokens.output + s.tokens.cache_read + s.tokens.cache_write
                    ? t("ai.tokens", { n: formatTokens(s.tokens.input + s.tokens.output + s.tokens.cache_write), cache: formatTokens(s.tokens.cache_read) })
                    : "",
                  s.started_ms && s.last_ms > s.started_ms ? formatDuration((s.last_ms - s.started_ms) / 1000) : "",
                  ago(s.last_ms),
                ]
                  .filter(Boolean)
                  .join(" · ")}
              </div>
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}

// ---------- usage limits ----------

export type Size = "small" | "medium" | "large";

/** Size from the setting, or from the widget's cell: 1x1 small, up to 2
 * cells wide medium, wider large. */
export function sizeOf(w: Widget): Size {
  const s = String(w.config.size ?? "auto");
  if (s === "small" || s === "medium" || s === "large") return s;
  if (w.w <= 1 && w.h <= 1) return "small";
  if (w.w <= 2) return "medium";
  return "large";
}

/** The short window (5 h or similar) and the long one (weekly) of a tool. */
export function pickWindows(qs: Quota[]): { short?: Quota; long?: Quota } {
  const len = (q: Quota) => (q.resets_at_ms > q.started_ms ? q.resets_at_ms - q.started_ms : 0);
  const weekly = qs.filter((q) => /week/i.test(q.window) || len(q) >= 6 * 86_400_000);
  const short = qs.filter((q) => !weekly.includes(q));
  // Most used first: that's the one that will stop you.
  const worst = (l: Quota[]) => [...l].sort((a, b) => (b.used_pct ?? -1) - (a.used_pct ?? -1))[0];
  return { short: worst(short), long: worst(weekly) };
}

const pctText = (q?: Quota) => (q?.used_pct == null ? (q?.used_tokens != null ? formatTokens(q.used_tokens) : "–") : `${Math.round(q.used_pct)}%`);
const heat = (v: number) => (v >= 90 ? "hot" : v >= 70 ? "warm" : "");
const windowName = (q: Quota) => (q.window === "5h" ? t("ai.win.5h") : q.window === "weekly" ? t("ai.win.weekly") : q.window);

function Ring(props: { q?: Quota; label: string; long?: boolean }) {
  const r = 42;
  const c = 2 * Math.PI * r;
  const q = props.q;
  const f = q?.used_pct == null ? 0 : Math.max(0, Math.min(1, q.used_pct / 100));
  const fc = q?.forecast_pct == null ? 0 : Math.max(0, Math.min(1, q.forecast_pct / 100));
  return (
    <div class={`ai-ring ${props.long ? "long" : ""}`} role="meter" aria-label={props.label} aria-valuenow={q?.used_pct == null ? undefined : Math.round(q.used_pct)} aria-valuemin={0} aria-valuemax={100}>
      <svg viewBox="0 0 100 100">
        <circle class="track" cx="50" cy="50" r={r} />
        {fc > f ? <circle class="forecast" cx="50" cy="50" r={r} stroke-dasharray={`${c * fc} ${c}`} transform="rotate(-90 50 50)" /> : null}
        <circle class={`fill ${heat(f * 100)}`} cx="50" cy="50" r={r} stroke-dasharray={`${c * f} ${c}`} transform="rotate(-90 50 50)" />
      </svg>
      <div class="ai-ring-text">
        <strong>{pctText(q)}</strong>
        <small>{q ? windowName(q) : props.label}</small>
      </div>
    </div>
  );
}

/** Small: one ring, top half = short window, bottom half = weekly. */
function SplitRing({ short, long, label }: { short?: Quota; long?: Quota; label: string }) {
  const pct = (q?: Quota) => Math.max(0, Math.min(100, q?.used_pct ?? 0));
  return (
    <div class="ai-split" role="group" aria-label={label}>
      <svg viewBox="0 0 100 100" aria-hidden="true">
        <path class="track" d="M 8 50 A 42 42 0 0 1 92 50" pathLength={100} />
        <path class="track" d="M 8 50 A 42 42 0 0 0 92 50" pathLength={100} />
        {short ? <path class={`fill short ${heat(pct(short))}`} d="M 8 50 A 42 42 0 0 1 92 50" pathLength={100} stroke-dasharray={`${pct(short)} 100`} /> : null}
        {long ? <path class={`fill long ${heat(pct(long))}`} d="M 8 50 A 42 42 0 0 0 92 50" pathLength={100} stroke-dasharray={`${pct(long)} 100`} /> : null}
      </svg>
      <div class="ai-split-text">
        <span class="short" aria-label={short ? `${windowName(short)} ${pctText(short)}` : undefined}>{short ? pctText(short) : "–"}</span>
        <i aria-hidden="true" />
        <span class="long" aria-label={long ? `${windowName(long)} ${pctText(long)}` : undefined}>{long ? pctText(long) : "–"}</span>
      </div>
    </div>
  );
}

function Bar({ q }: { q: Quota }) {
  const p = Math.max(0, Math.min(100, q.used_pct ?? 0));
  const f = Math.max(p, Math.min(100, q.forecast_pct ?? 0));
  const lines = quotaLines(q);
  return (
    <div class={`ai-bar-row ${/week/i.test(q.window) ? "long" : ""}`}>
      <div class="ai-bar-head">
        <span>{windowName(q)}</span>
        <strong>{pctText(q)}</strong>
      </div>
      <div class="ai-bar" role="meter" aria-label={windowName(q)} aria-valuenow={q.used_pct == null ? undefined : Math.round(p)} aria-valuemin={0} aria-valuemax={100}>
        {f > p ? <span class="forecast" ref={(el) => el?.style.setProperty("width", `${f}%`)} /> : null}
        <span class={`fill ${heat(p)}`} ref={(el) => el?.style.setProperty("width", `${p}%`)} />
      </div>
      {lines.length ? <small class="muted">{lines.join(" · ")}</small> : null}
    </div>
  );
}

export function quotaLines(q: Quota, now = Date.now()): string[] {
  const lines: string[] = [];
  if (q.resets_at_ms > now) lines.push(t("ai.resets", { time: timeOf(q.resets_at_ms), in: until(q.resets_at_ms, now) }));
  else if (q.tool === "claude" && q.source === "estimated") lines.push(t("ai.noBlock"));
  if (q.runs_out_ms && q.runs_out_ms < q.resets_at_ms) lines.push(t("ai.runsOut", { time: timeOf(q.runs_out_ms) }));
  else if (q.forecast_pct != null && q.used_pct != null && q.resets_at_ms > now) lines.push(t("ai.forecast", { pct: Math.round(Math.min(100, q.forecast_pct)) }));
  if (q.used_pct == null && q.used_tokens != null && q.resets_at_ms > now) lines.push(t("ai.noLimit"));
  return lines;
}

function SourceTag({ qs }: { qs: Quota[] }) {
  const est = qs.some((q) => q.source === "estimated");
  return <span class={`ai-src ${est ? "est" : "real"}`} title={est ? t("ai.src.estHelp") : t("ai.src.realHelp")}>{est ? t("ai.est") : t("ai.real")}</span>;
}

const toolTitle = (tool: Tool, qs: Quota[]) =>
  tool === "codex" && qs.some((q) => q.source === "reported") ? t("ai.codexPlan") : TOOL_LABEL[tool];

/** One tool's limits at a given size. */
export function ToolLimits({ tool, qs, size }: { tool: Tool; qs: Quota[]; size: Size }) {
  const { short, long } = pickWindows(qs);
  const title = toolTitle(tool, qs);
  if (size === "small") {
    return (
      <div class="ai-limits small">
        {short && long ? <SplitRing short={short} long={long} label={title} /> : <Ring q={short ?? long} long={!short} label={title} />}
        <span class="ai-limits-name"><ToolMark tool={tool} /><span class="nm">{TOOL_LABEL[tool]}</span></span>
      </div>
    );
  }
  if (size === "medium") {
    return (
      <div class="ai-limits medium">
        <div class="ai-limits-head"><ToolMark tool={tool} /><strong>{title}</strong><SourceTag qs={qs} /></div>
        <div class="ai-rings">
          {short ? <Ring q={short} label={`${title} ${windowName(short)}`} /> : null}
          {long ? <Ring q={long} long label={`${title} ${windowName(long)}`} /> : null}
        </div>
        {short && short.resets_at_ms > Date.now() ? <small class="muted">{quotaLines(short)[0]}</small> : null}
      </div>
    );
  }
  const shown = [short, long, ...qs.filter((q) => q !== short && q !== long)].filter((q): q is Quota => !!q);
  return (
    <div class="ai-limits large">
      <div class="ai-limits-head"><ToolMark tool={tool} /><strong>{title}</strong><SourceTag qs={qs} /></div>
      {shown.map((q) => <Bar q={q} />)}
    </div>
  );
}

type UsageData = { quotas: Quota[]; read_logs: boolean };

/** Tools that have limits right now, in a stable order. Tools with nothing
 * to show (Cursor, OpenCode, a plan without limits) are left out. */
export function toolsWithLimits(d: UsageData | undefined): Tool[] {
  const order: Tool[] = ["claude", "codex", "antigravity", "cursor", "opencode"];
  const has = new Set((d?.quotas ?? []).map((q) => q.tool));
  return order.filter((x) => has.has(x));
}

export function AiUsage({ w }: Props) {
  useTick(30_000);
  const d = data.value.ai_usage as UsageData | undefined;
  const tool = String(w.config.tool ?? "claude") as Tool;
  if (!d) return <Empty text={TOOL_LABEL[tool] ?? t("ai.usage")} sub={t("ai.loading")} />;
  const qs = d.quotas.filter((q) => q.tool === tool);
  if (!qs.length) return <Empty text={TOOL_LABEL[tool]} sub={d.read_logs ? t("ai.noUsage") : t("ai.logsOff")} />;
  return <ToolLimits tool={tool} qs={qs} size={sizeOf(w)} />;
}

/** Every tool's limits on one widget. */
export function AiLimits({ w }: Props) {
  useTick(30_000);
  const d = data.value.ai_usage as UsageData | undefined;
  const only = (w.config.tools as Tool[] | undefined) ?? [];
  const tools = toolsWithLimits(d).filter((x) => !only.length || only.includes(x));
  if (!d) return <Empty text={t("ai.limits")} sub={t("ai.loading")} />;
  if (!tools.length) return <Empty text={t("ai.limits")} sub={d.read_logs ? t("ai.noUsage") : t("ai.logsOff")} />;
  // Each tool gets an equal share of the cell; pick the size from that share.
  const per = { ...w, w: w.w >= w.h ? Math.max(1, Math.floor(w.w / tools.length)) : w.w, h: w.w >= w.h ? w.h : Math.max(1, Math.floor(w.h / tools.length)) };
  const size = sizeOf({ ...per, config: w.config });
  return (
    <div class={`ai-limits-all ${w.w >= w.h ? "across" : "down"} n${tools.length}`}>
      {tools.map((tool) => (
        <ToolLimits tool={tool} qs={d.quotas.filter((q) => q.tool === tool)} size={size} />
      ))}
    </div>
  );
}

// ---------- prompts ----------

export function prompts(): Prompt[] {
  return ((data.value.ai_prompts as { prompts: Prompt[] } | undefined)?.prompts ?? []).filter((p) => p.expires_ms > Date.now());
}

type Status = "" | "sending" | "approve_on_pc" | "error";

export function PromptCard({ p, compact }: { p: Prompt; compact?: boolean }) {
  useTick(1000);
  const [status, setStatus] = useState<Status>("");
  const [err, setErr] = useState("");
  const [picked, setPicked] = useState<Record<string, string[]>>({});
  const [other, setOther] = useState<Record<string, string>>({});
  const [text, setText] = useState("");
  const send = async (reply: Record<string, unknown>) => {
    setStatus("sending");
    navigator.vibrate?.(10);
    const r = await action("ai.answer", { args: { id: p.id, reply }, onWaiting: () => setStatus("approve_on_pc") });
    if (!r.ok) {
      setStatus("error");
      setErr(t(`ai.err.${r.error ?? "x"}`) === `ai.err.${r.error ?? "x"}` ? t("ai.err.generic") : t(`ai.err.${r.error}`));
    }
  };
  const left = Math.max(0, Math.round((p.expires_ms - Date.now()) / 1000));
  const busy = status === "sending" || status === "approve_on_pc";
  const head = (
    <div class="ai-prompt-head">
      <span class="ai-tag"><b>{TOOL_LABEL[p.tool]}</b>{p.project ? ` · ${p.project}` : ""}</span>
      <span class="muted ai-countdown" aria-label={t("ai.secondsLeft", { s: left })}>{formatDuration(left)}</span>
    </div>
  );
  let body;
  if (p.kind === "permission") {
    body = (
      <>
        <div class="ai-prompt-title">{t("ai.wantsTo", { tool: p.title })}</div>
        {p.detail ? <pre class="ai-detail">{p.detail}</pre> : null}
        <div class="ai-actions">
          <button class="btn danger-soft" disabled={busy} onClick={() => void send({ type: "deny" })}>{t("ai.deny")}</button>
          <button class="btn primary" disabled={busy} onClick={() => void send({ type: "allow" })}>{t("ai.allow")}</button>
        </div>
      </>
    );
  } else if (p.kind === "question") {
    const answers = () => {
      const out: Record<string, string> = {};
      for (const q of p.questions) {
        const v = [...(picked[q.question] ?? [])];
        if (other[q.question]?.trim()) v.push(other[q.question].trim());
        if (v.length) out[q.question] = v.join(", ");
      }
      return out;
    };
    const ready = p.questions.every((q) => (picked[q.question]?.length ?? 0) > 0 || other[q.question]?.trim());
    body = (
      <>
        {p.questions.map((q) => (
          <fieldset class="ai-question">
            <legend>{q.header ? <b>{q.header}: </b> : null}{q.question}</legend>
            <div class="ai-options">
              {q.options.map((o) => {
                const on = picked[q.question]?.includes(o) ?? false;
                return (
                  <button
                    class={`btn sm ${on ? "on" : ""}`}
                    aria-pressed={on}
                    onClick={() => {
                      const cur = picked[q.question] ?? [];
                      const next = q.multi ? (on ? cur.filter((x) => x !== o) : [...cur, o]) : on ? [] : [o];
                      setPicked({ ...picked, [q.question]: next });
                    }}
                  >
                    {o}
                  </button>
                );
              })}
            </div>
            <input class="ai-other" type="text" maxLength={300} placeholder={t("ai.other.placeholder")} value={other[q.question] ?? ""} onInput={(e) => setOther({ ...other, [q.question]: (e.target as HTMLInputElement).value })} />
          </fieldset>
        ))}
        <div class="ai-actions">
          <button class="btn danger-soft" disabled={busy} onClick={() => void send({ type: "deny" })}>{t("ai.skip")}</button>
          <button class="btn primary" disabled={busy || !ready} onClick={() => void send({ type: "answers", answers: answers() })}>{t("ai.send")}</button>
        </div>
      </>
    );
  } else {
    body = (
      <>
        <div class="ai-prompt-title">{t("ai.turnDone")}</div>
        {p.detail && !compact ? <pre class="ai-detail prose">{p.detail}</pre> : null}
        <textarea class="ai-reply" rows={2} maxLength={4000} placeholder={t("ai.reply.placeholder")} value={text} onInput={(e) => setText((e.target as HTMLTextAreaElement).value)} />
        <div class="ai-actions">
          <button class="btn" disabled={busy} onClick={() => void send({ type: "pass" })}>{t("ai.dismiss")}</button>
          <button class="btn primary" disabled={busy || !text.trim()} onClick={() => void send({ type: "text", text })}>{t("ai.send")}</button>
        </div>
      </>
    );
  }
  return (
    <article class={`ai-prompt k-${p.kind}`} aria-live="polite">
      {head}
      {body}
      {status === "approve_on_pc" ? <p class="ai-note">{t("ai.approveOnPc")}</p> : null}
      {status === "error" ? <p class="ai-note bad">{err}</p> : null}
    </article>
  );
}

/** Buzz once for each new prompt. */
function useBuzz(list: Prompt[]) {
  const seen = useRef(new Set<string>());
  useEffect(() => {
    let fresh = false;
    for (const p of list) if (!seen.current.has(p.id)) (seen.current.add(p.id), (fresh = true));
    if (fresh) navigator.vibrate?.([30, 60, 30]);
  }, [list.map((p) => p.id).join()]);
}

export function AiPrompts({ w }: Props) {
  useTick(1000);
  const list = prompts();
  useBuzz(list);
  const label = String(w.config.label ?? "");
  if (!list.length) return <Empty text={label || t("ai.prompts")} sub={t("ai.noPrompts")} />;
  return (
    <div class="ai-prompts">
      {list.map((p) => <PromptCard p={p} key={p.id} />)}
    </div>
  );
}

/** Floating prompt on pages that have no prompts widget. */
export function PromptBanner({ hidden }: { hidden: boolean }) {
  useTick(1000);
  const list = prompts();
  useBuzz(hidden ? [] : list);
  if (hidden || !list.length) return null;
  return (
    <div class="ai-banner" role="region" aria-label={t("ai.prompts")}>
      <PromptCard p={list[0]} key={list[0].id} compact />
      {list.length > 1 ? <span class="muted ai-more">{t("ai.more", { n: list.length - 1 })}</span> : null}
    </div>
  );
}
