// Layout editor (PC only). Changes save automatically and show on paired
// phones right away, so the phone is the live preview.

import { useEffect, useRef, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import { Icon, ICON_NAMES } from "../shared/icons.tsx";
import { applyLook, DEFAULT_LOOK, LOOKS } from "../shared/look.ts";
import type { Layout, Page, PanelSettings, Widget } from "../shared/layout.ts";
import { DeskbotForm } from "./deskbot-form.tsx";
import { PetForm } from "./pet-form.tsx";
import { INT_DEFAULTS, INT_KINDS, IntWidgetForm } from "./int-widgets.tsx";
import { ProfileBar } from "./profiles.tsx";
import { Preview } from "./preview.tsx";
import { autoCall, type AddonRow, type AutoStatus } from "./automation.tsx";

/** Pocket widgets run on the phone alone; everything else is a Live widget (PC data or control). */
const POCKET = new Set([
  "clock", "analog_clock", "world_clock", "date", "timer", "stopwatch", "pomodoro", "text",
  "word_clock", "night_clock", "countdown", "time_progress", "quick_timer", "counter", "breathing", "sun_moon", "deskbot", "pet",
]);
const KINDS = [
  "shortcut", "clock", "date", "analog_clock", "world_clock", "timer", "stopwatch", "pomodoro",
  "cpu", "ram", "gpu", "disk", "network", "ping", "system", "media", "volume", "mixer", "mic", "audio_devices", "processes", "text",
  "trackpad", "keyboard", "numpad", "dictation", "obs",
  "ai_sessions", "ai_limits", "ai_usage", "ai_prompts", "value", "addon",
  "word_clock", "night_clock", "countdown", "time_progress", "prayer_times", "quick_timer", "counter", "breathing", "quotes",
  "notes", "checklist", "photo_frame", "agenda", "sun_moon", "radio", "weather", "air_quality", "news", "rates", "deskbot", "pet",
  ...INT_KINDS,
];

/** Sensible starting size and config per kind. */
const DEFAULTS: Record<string, { w: number; h: number; config: Record<string, unknown> }> = {
  shortcut: { w: 1, h: 1, config: { label: "Shortcut", icon: "star", action: { type: "keys", keys: "mod+c" } } },
  clock: { w: 2, h: 1, config: {} },
  date: { w: 2, h: 1, config: {} },
  analog_clock: { w: 2, h: 2, config: {} },
  world_clock: { w: 2, h: 2, config: { zones: ["UTC", "America/New_York", "Europe/London", "Asia/Tokyo"] } },
  timer: { w: 2, h: 1, config: { minutes: 5 } },
  stopwatch: { w: 2, h: 1, config: {} },
  pomodoro: { w: 2, h: 2, config: { focus_min: 25, break_min: 5 } },
  cpu: { w: 1, h: 1, config: { style: "gauge" } },
  ram: { w: 1, h: 1, config: { style: "gauge" } },
  gpu: { w: 1, h: 1, config: {} },
  disk: { w: 2, h: 1, config: {} },
  network: { w: 2, h: 1, config: { style: "chart" } },
  ping: { w: 1, h: 1, config: {} },
  system: { w: 2, h: 1, config: {} },
  media: { w: 2, h: 2, config: {} },
  volume: { w: 2, h: 1, config: {} },
  mixer: { w: 4, h: 3, config: {} },
  mic: { w: 2, h: 2, config: { ptt: true } },
  audio_devices: { w: 4, h: 2, config: {} },
  processes: { w: 4, h: 3, config: {} },
  text: { w: 2, h: 1, config: { text: "Text", size: "normal", align: "center" } },
  trackpad: { w: 4, h: 3, config: { speed: 1, natural_scroll: false, buttons: true } },
  keyboard: { w: 4, h: 3, config: {} },
  numpad: { w: 2, h: 3, config: { label: "Numpad" } },
  dictation: { w: 4, h: 2, config: { label: "Dictation" } },
  obs: { w: 4, h: 2, config: { label: "OBS", show_scenes: true } },
  ai_sessions: { w: 4, h: 2, config: {} },
  ai_usage: { w: 1, h: 1, config: { tool: "claude" } },
  ai_limits: { w: 4, h: 1, config: {} },
  ai_prompts: { w: 4, h: 2, config: {} },
  value: { w: 1, h: 1, config: { label: "", source: "", unit: "" } },
  addon: { w: 2, h: 2, config: { addon: "", widget: "" } },
  word_clock: { w: 3, h: 2, config: {} },
  night_clock: { w: 4, h: 3, config: { seconds: false } },
  countdown: { w: 3, h: 2, config: { label: "Countdown", target: "" } },
  time_progress: { w: 3, h: 2, config: { bars: ["day", "week", "month", "year"] } },
  prayer_times: { w: 2, h: 3, config: { lat: 0, lon: 0, method: "mwl", asr: "standard" } },
  quick_timer: { w: 3, h: 1, config: { presets: [1, 5, 10, 15, 30] } },
  counter: { w: 2, h: 2, config: { label: "Counter", step: 1, goal: 0 } },
  breathing: { w: 2, h: 3, config: { pattern: "calm" } },
  quotes: { w: 4, h: 2, config: { interval_s: 60 } },
  notes: { w: 3, h: 3, config: { label: "Notes" } },
  checklist: { w: 3, h: 3, config: { label: "To do" } },
  photo_frame: { w: 4, h: 3, config: { interval_s: 30, fit: "cover" } },
  agenda: { w: 4, h: 3, config: { days: 7, max: 8 } },
  sun_moon: { w: 3, h: 2, config: { lat: 0, lon: 0 } },
  radio: { w: 2, h: 2, config: {} },
  weather: { w: 3, h: 3, config: {} },
  air_quality: { w: 2, h: 2, config: {} },
  news: { w: 4, h: 3, config: { max: 6 } },
  rates: { w: 2, h: 2, config: {} },
  deskbot: { w: 4, h: 3, config: {} },
  pet: { w: 3, h: 3, config: {} },
  ...INT_DEFAULTS,
};

const AI_TOOLS = ["claude", "codex", "cursor", "opencode", "antigravity"] as const;
const LIMIT_TOOLS = ["claude", "codex", "antigravity"] as const;
const AI_LABEL: Record<string, string> = { claude: "Claude Code", codex: "Codex", cursor: "Cursor", opencode: "OpenCode", antigravity: "Antigravity" };

function uid(prefix: string, taken: Set<string>): string {
  for (let i = 1; ; i++) {
    const id = `${prefix}${i}`;
    if (!taken.has(id)) return id;
  }
}

function occupied(page: Page, skip?: string): boolean[][] {
  const g = Array.from({ length: page.rows }, () => Array<boolean>(page.cols).fill(false));
  for (const w of page.widgets) {
    if (w.id === skip) continue;
    for (let y = w.y; y < Math.min(page.rows, w.y + w.h); y++) for (let x = w.x; x < Math.min(page.cols, w.x + w.w); x++) g[y][x] = true;
  }
  return g;
}

function fits(page: Page, x: number, y: number, w: number, h: number, skip?: string): boolean {
  if (x < 0 || y < 0 || x + w > page.cols || y + h > page.rows) return false;
  const g = occupied(page, skip);
  for (let yy = y; yy < y + h; yy++) for (let xx = x; xx < x + w; xx++) if (g[yy][xx]) return false;
  return true;
}

async function readImage(file: File): Promise<string> {
  if (!/^image\/(png|jpeg|webp|gif)$/.test(file.type)) throw new Error(t("editor.image.type"));
  if (file.size > 256 * 1024) throw new Error(t("editor.image.size"));
  return new Promise((res, rej) => {
    const r = new FileReader();
    r.onload = () => res(String(r.result));
    r.onerror = () => rej(r.error);
    r.readAsDataURL(file);
  });
}

// ---------- widget config forms ----------

function Field(props: { label: string; children: preact.ComponentChildren }) {
  return (
    <label class="field">
      <span>{props.label}</span>
      {props.children}
    </label>
  );
}

function ShortcutForm(props: { w: Widget; set: (c: Record<string, unknown>) => void }) {
  const c = props.w.config;
  const a = (c.action as Record<string, unknown>) ?? { type: "keys" };
  const setA = (patch: Record<string, unknown>) => props.set({ ...c, action: { ...a, ...patch } });
  const [err, setErr] = useState("");
  return (
    <>
      <Field label={t("editor.label")}>
        <input value={String(c.label ?? "")} maxLength={40} onInput={(e) => props.set({ ...c, label: (e.target as HTMLInputElement).value })} />
      </Field>
      <Field label={t("editor.icon")}>
        <div class="icon-pick">
          {ICON_NAMES.map((n) => (
            <button class={`icon-btn ${c.icon === n ? "on" : ""}`} title={n} aria-label={n} aria-pressed={c.icon === n} onClick={() => props.set({ ...c, icon: n })}>
              <Icon name={n} size={20} />
            </button>
          ))}
        </div>
      </Field>
      <Field label={t("editor.image")}>
        <div class="row">
          <input
            type="file"
            accept="image/png,image/jpeg,image/webp,image/gif"
            onChange={async (e) => {
              const f = (e.target as HTMLInputElement).files?.[0];
              if (!f) return;
              try {
                setErr("");
                props.set({ ...c, image: await readImage(f) });
              } catch (x) {
                setErr(String((x as Error).message));
              }
            }}
          />
          {c.image ? <button class="btn" onClick={() => props.set({ ...c, image: "" })}>{t("editor.image.remove")}</button> : null}
        </div>
        {err ? <span class="error">{err}</span> : null}
      </Field>
      <Field label={t("editor.color")}>
        <div class="row">
          <input type="color" value={String(c.color || "#151b21")} onInput={(e) => props.set({ ...c, color: (e.target as HTMLInputElement).value })} />
          {c.color ? <button class="btn" onClick={() => props.set({ ...c, color: "" })}>{t("editor.default")}</button> : null}
        </div>
      </Field>
      <label class="toggle">
        <input type="checkbox" checked={!!c.hold} onChange={(e) => props.set({ ...c, hold: (e.target as HTMLInputElement).checked })} />
        <span>{t("editor.hold")}</span>
      </label>
      <Field label={t("editor.action")}>
        <select value={String(a.type)} onChange={(e) => props.set({ ...c, action: { type: (e.target as HTMLSelectElement).value } })}>
          {["keys", "url", "app", "text", "media", "volume", "macro"].map((k) => (
            <option value={k}>{t(`editor.action.${k}`)}</option>
          ))}
        </select>
      </Field>
      {a.type === "keys" ? (
        <Field label={t("editor.keys")}>
          <input value={String(a.keys ?? "")} placeholder="mod+shift+m" onInput={(e) => setA({ keys: (e.target as HTMLInputElement).value })} />
          <small class="muted">{t("editor.keys.help")}</small>
        </Field>
      ) : null}
      {a.type === "url" ? (
        <Field label={t("editor.url")}>
          <input value={String(a.url ?? "")} placeholder="https://" onInput={(e) => setA({ url: (e.target as HTMLInputElement).value })} />
        </Field>
      ) : null}
      {a.type === "app" ? (
        <>
          <Field label={t("editor.app")}>
            <input value={String(a.path ?? "")} placeholder={t("editor.app.placeholder")} onInput={(e) => setA({ path: (e.target as HTMLInputElement).value })} />
          </Field>
          <Field label={t("editor.args")}>
            <input
              value={((a.args as string[]) ?? []).join(" ")}
              onInput={(e) => setA({ args: (e.target as HTMLInputElement).value.split(" ").filter(Boolean) })}
            />
          </Field>
        </>
      ) : null}
      {a.type === "text" ? (
        <Field label={t("editor.text")}>
          <textarea rows={3} value={String(a.text ?? "")} onInput={(e) => setA({ text: (e.target as HTMLTextAreaElement).value })} />
        </Field>
      ) : null}
      {a.type === "media" ? (
        <Field label={t("editor.media")}>
          <select value={String(a.cmd ?? "play_pause")} onChange={(e) => setA({ cmd: (e.target as HTMLSelectElement).value })}>
            <option value="play_pause">{t("w.media.play")} / {t("w.pause")}</option>
            <option value="next">{t("w.media.next")}</option>
            <option value="prev">{t("w.media.prev")}</option>
          </select>
        </Field>
      ) : null}
      {a.type === "volume" ? (
        <Field label={t("editor.volume")}>
          <select value={String(a.cmd ?? "mute")} onChange={(e) => setA({ cmd: (e.target as HTMLSelectElement).value })}>
            <option value="up">{t("w.volume.up")}</option>
            <option value="down">{t("w.volume.down")}</option>
            <option value="mute">{t("w.volume.mute")}</option>
          </select>
        </Field>
      ) : null}
      {a.type === "macro" ? <MacroForm steps={(a.steps as Record<string, unknown>[]) ?? []} set={(steps) => setA({ steps })} /> : null}
    </>
  );
}

function MacroForm(props: { steps: Record<string, unknown>[]; set: (s: Record<string, unknown>[]) => void }) {
  const [text, setText] = useState(() => props.steps.map(stepToLine).join("\n"));
  return (
    <Field label={t("editor.macro")}>
      <textarea
        rows={6}
        value={text}
        placeholder={"keys mod+c\ndelay 200\ntext hello\nurl https://example.com"}
        onInput={(e) => {
          const v = (e.target as HTMLTextAreaElement).value;
          setText(v);
          props.set(v.split("\n").map(lineToStep).filter((s): s is Record<string, unknown> => s !== null));
        }}
      />
      <small class="muted">{t("editor.macro.help")}</small>
    </Field>
  );
}

function stepToLine(s: Record<string, unknown>): string {
  switch (s.type) {
    case "keys": return `keys ${s.keys}`;
    case "delay": return `delay ${s.ms}`;
    case "text": return `text ${s.text}`;
    case "url": return `url ${s.url}`;
    case "media": return `media ${s.cmd}`;
    case "volume": return `volume ${s.cmd}`;
    default: return "";
  }
}

export function lineToStep(line: string): Record<string, unknown> | null {
  const m = line.trim().match(/^(\w+)\s+(.*)$/);
  if (!m) return null;
  const [, kind, rest] = m;
  switch (kind) {
    case "keys": return { type: "keys", keys: rest };
    case "delay": return { type: "delay", ms: Math.min(10000, Number(rest) || 0) };
    case "text": return { type: "text", text: rest };
    case "url": return { type: "url", url: rest };
    case "media": return { type: "media", cmd: rest };
    case "volume": return { type: "volume", cmd: rest };
    default: return null;
  }
}

function WidgetForm(props: { w: Widget; set: (c: Record<string, unknown>) => void }) {
  const { w, set } = props;
  const c = w.config;
  const num = (k: string, label: string, min: number, max: number) => (
    <Field label={label}>
      <input type="number" min={min} max={max} value={Number(c[k] ?? min)} onInput={(e) => set({ ...c, [k]: Math.max(min, Math.min(max, Number((e.target as HTMLInputElement).value))) })} />
    </Field>
  );
  const style = (opts: string[]) => (
    <Field label={t("editor.style")}>
      <select value={String(c.style ?? opts[0])} onChange={(e) => set({ ...c, style: (e.target as HTMLSelectElement).value })}>
        {opts.map((o) => <option value={o}>{t(`editor.style.${o}`)}</option>)}
      </select>
    </Field>
  );
  const sizeField = (
    <Field label={t("editor.aiSize")}>
      <select value={String(c.size ?? "auto")} onChange={(e) => set({ ...c, size: (e.target as HTMLSelectElement).value })}>
        {["auto", "small", "medium", "large"].map((o) => <option value={o}>{t(`editor.aiSize.${o}`)}</option>)}
      </select>
    </Field>
  );
  const check = (k: string, label: string) => (
    <label class="toggle">
      <input type="checkbox" checked={!!c[k]} onChange={(e) => set({ ...c, [k]: (e.target as HTMLInputElement).checked })} />
      <span>{label}</span>
    </label>
  );
  // 12/24-hour: unset follows the phone's own setting, so say that instead of an unticked box.
  const hours = () => (
    <Field label={t("editor.hourFormat")}>
      <select
        value={c.hour12 === true ? "12" : c.hour12 === false ? "24" : "auto"}
        onChange={(e) => {
          const v = (e.target as HTMLSelectElement).value;
          const n = { ...c };
          if (v === "auto") delete n.hour12;
          else n.hour12 = v === "12";
          set(n);
        }}
      >
        <option value="auto">{t("editor.hourAuto")}</option>
        <option value="12">{t("editor.hour12")}</option>
        <option value="24">{t("editor.hour24")}</option>
      </select>
    </Field>
  );
  const txt = (k: string, label: string, max: number) => (
    <Field label={label}>
      <input type="text" maxLength={max} value={String(c[k] ?? "")} onInput={(e) => set({ ...c, [k]: (e.target as HTMLInputElement).value })} />
    </Field>
  );
  switch (w.kind) {
    case "shortcut": return <ShortcutForm w={w} set={set} />;
    case "clock": return <>{check("seconds", t("editor.seconds"))}{hours()}</>;
    case "analog_clock": return check("seconds", t("editor.seconds"));
    case "world_clock":
      return (
        <Field label={t("editor.zones")}>
          <textarea rows={4} value={((c.zones as string[]) ?? []).join("\n")} onInput={(e) => set({ ...c, zones: (e.target as HTMLTextAreaElement).value.split("\n").map((s) => s.trim()).filter(Boolean) })} />
          <small class="muted">{t("editor.zones.help")}</small>
        </Field>
      );
    case "timer": return num("minutes", t("editor.minutes"), 1, 600);
    case "pomodoro": return <>{num("focus_min", t("editor.focus"), 1, 120)}{num("break_min", t("editor.break"), 1, 60)}</>;
    case "cpu": case "ram": return style(["gauge", "chart"]);
    case "network": return style(["chart", "numbers"]);
    case "gpu": return num("index", t("editor.gpuIndex"), 0, 7);
    case "mic":
      return (
        <label class="toggle">
          <input type="checkbox" checked={c.ptt !== false} onChange={(e) => set({ ...c, ptt: (e.target as HTMLInputElement).checked })} />
          <span>{t("editor.ptt")}</span>
        </label>
      );
    case "media": return style(["normal", "large"]);
    case "ai_usage":
      return (
        <>
          <Field label={t("editor.aiTool")}>
            <select value={String(c.tool ?? "claude")} onChange={(e) => set({ ...c, tool: (e.target as HTMLSelectElement).value })}>
              {LIMIT_TOOLS.map((o) => <option value={o}>{AI_LABEL[o]}</option>)}
            </select>
          </Field>
          {sizeField}
        </>
      );
    case "ai_limits": {
      const sel = (c.tools as string[] | undefined) ?? [];
      return (
        <>
          <fieldset class="field">
            <legend>{t("editor.aiTools")}</legend>
            {LIMIT_TOOLS.map((tool) => (
              <label class="toggle">
                <input type="checkbox" checked={sel.includes(tool)} onChange={(e) => set({ ...c, tools: (e.target as HTMLInputElement).checked ? [...sel, tool] : sel.filter((x) => x !== tool) })} />
                <span>{AI_LABEL[tool]}</span>
              </label>
            ))}
          </fieldset>
          {sizeField}
        </>
      );
    }
    case "ai_sessions": {
      const sel = (c.tools as string[] | undefined) ?? [];
      return (
        <>
          <Field label={t("editor.label")}>
            <input type="text" maxLength={40} value={String(c.label ?? "")} onInput={(e) => set({ ...c, label: (e.target as HTMLInputElement).value })} />
          </Field>
          <fieldset class="field">
            <legend>{t("editor.aiTools")}</legend>
            {AI_TOOLS.map((tool) => (
              <label class="toggle">
                <input type="checkbox" checked={sel.includes(tool)} onChange={(e) => set({ ...c, tools: (e.target as HTMLInputElement).checked ? [...sel, tool] : sel.filter((x) => x !== tool) })} />
                <span>{AI_LABEL[tool]}</span>
              </label>
            ))}
          </fieldset>
          {num("max", t("editor.maxRows"), 1, 12)}
        </>
      );
    }
    case "night_clock": return <>{check("seconds", t("editor.seconds"))}{hours()}</>;
    case "countdown":
      return (
        <>
          {txt("label", t("editor.label"), 40)}
          <Field label={t("editor.target")}>
            <input type="datetime-local" value={String(c.target ?? "")} onInput={(e) => set({ ...c, target: (e.target as HTMLInputElement).value })} />
            <small class="muted">{t("editor.target.help")}</small>
          </Field>
        </>
      );
    case "time_progress": {
      const sel = (c.bars as string[] | undefined) ?? ["day", "week", "month", "year"];
      return (
        <fieldset class="field">
          <legend>{t("editor.bars")}</legend>
          {["day", "week", "month", "year"].map((b) => (
            <label class="toggle">
              <input type="checkbox" checked={sel.includes(b)} onChange={(e) => set({ ...c, bars: ["day", "week", "month", "year"].filter((x) => (x === b ? (e.target as HTMLInputElement).checked : sel.includes(x))) })} />
              <span>{t(`ed.progress.${b}`)}</span>
            </label>
          ))}
        </fieldset>
      );
    }
    case "prayer_times":
      return (
        <>
          <Field label={t("editor.lat")}>
            <input type="number" min={-90} max={90} step={0.0001} value={Number(c.lat ?? 0)} onInput={(e) => set({ ...c, lat: Math.max(-90, Math.min(90, Number((e.target as HTMLInputElement).value) || 0)) })} />
          </Field>
          <Field label={t("editor.lon")}>
            <input type="number" min={-180} max={180} step={0.0001} value={Number(c.lon ?? 0)} onInput={(e) => set({ ...c, lon: Math.max(-180, Math.min(180, Number((e.target as HTMLInputElement).value) || 0)) })} />
            <small class="muted">{t("editor.latlon.help")}</small>
          </Field>
          <Field label={t("editor.method")}>
            <select value={String(c.method ?? "mwl")} onChange={(e) => set({ ...c, method: (e.target as HTMLSelectElement).value })}>
              {["mwl", "isna", "egypt", "makkah", "karachi"].map((o) => <option value={o}>{t(`editor.method.${o}`)}</option>)}
            </select>
          </Field>
          <Field label={t("editor.asr")}>
            <select value={String(c.asr ?? "standard")} onChange={(e) => set({ ...c, asr: (e.target as HTMLSelectElement).value })}>
              {["standard", "hanafi"].map((o) => <option value={o}>{t(`editor.asr.${o}`)}</option>)}
            </select>
          </Field>
          {hours()}
        </>
      );
    case "sun_moon":
      return (
        <>
          <Field label={t("editor.lat")}>
            <input type="number" min={-90} max={90} step={0.0001} value={Number(c.lat ?? 0)} onInput={(e) => set({ ...c, lat: Math.max(-90, Math.min(90, Number((e.target as HTMLInputElement).value) || 0)) })} />
          </Field>
          <Field label={t("editor.lon")}>
            <input type="number" min={-180} max={180} step={0.0001} value={Number(c.lon ?? 0)} onInput={(e) => set({ ...c, lon: Math.max(-180, Math.min(180, Number((e.target as HTMLInputElement).value) || 0)) })} />
            <small class="muted">{t("editor.latlon.help")}</small>
          </Field>
          {hours()}
        </>
      );
    case "quick_timer":
      return (
        <Field label={t("editor.presets")}>
          <input type="text" value={((c.presets as number[] | undefined) ?? []).join(", ")} onInput={(e) => set({ ...c, presets: (e.target as HTMLInputElement).value.split(/[ ,]+/).map(Number).filter((n) => n > 0 && n <= 600).slice(0, 6) })} />
          <small class="muted">{t("editor.presets.help")}</small>
        </Field>
      );
    case "counter": return <>{txt("label", t("editor.label"), 40)}{num("step", t("editor.step"), 1, 1000)}{num("goal", t("editor.goal"), 0, 1000000)}</>;
    case "breathing":
      return (
        <Field label={t("editor.pattern")}>
          <select value={String(c.pattern ?? "calm")} onChange={(e) => set({ ...c, pattern: (e.target as HTMLSelectElement).value })}>
            {["calm", "box", "478"].map((o) => <option value={o}>{t(`editor.pattern.${o}`)}</option>)}
          </select>
        </Field>
      );
    case "quotes": return num("interval_s", t("editor.interval"), 10, 3600);
    case "notes": case "checklist": return txt("label", t("editor.label"), 40);
    case "photo_frame":
      return (
        <>
          {num("interval_s", t("editor.interval"), 5, 3600)}
          <Field label={t("editor.fit")}>
            <select value={String(c.fit ?? "cover")} onChange={(e) => set({ ...c, fit: (e.target as HTMLSelectElement).value })}>
              {["cover", "contain"].map((o) => <option value={o}>{t(`editor.fit.${o}`)}</option>)}
            </select>
          </Field>
        </>
      );
    case "agenda": return <>{num("days", t("editor.days"), 1, 30)}{num("max", t("editor.maxRows"), 1, 20)}</>;
    case "news": return num("max", t("editor.maxRows"), 1, 12);
    case "text":
      return (
        <>
          <Field label={t("editor.text")}>
            <textarea rows={3} maxLength={500} value={String(c.text ?? "")} onInput={(e) => set({ ...c, text: (e.target as HTMLTextAreaElement).value })} />
          </Field>
          <Field label={t("editor.size")}>
            <select value={String(c.size ?? "normal")} onChange={(e) => set({ ...c, size: (e.target as HTMLSelectElement).value })}>
              {["small", "normal", "large"].map((o) => <option value={o}>{t(`editor.size.${o}`)}</option>)}
            </select>
          </Field>
        </>
      );
    case "trackpad":
      return (
        <>
          <Field label={t("editor.speed")}>
            <input type="number" min={0.5} max={3} step={0.1} value={Number(c.speed ?? 1)} onInput={(e) => set({ ...c, speed: Math.max(0.5, Math.min(3, Number((e.target as HTMLInputElement).value) || 1)) })} />
          </Field>
          {check("natural_scroll", t("editor.naturalScroll"))}
          <label class="toggle">
            <input type="checkbox" checked={c.buttons !== false} onChange={(e) => set({ ...c, buttons: (e.target as HTMLInputElement).checked })} />
            <span>{t("editor.clickButtons")}</span>
          </label>
        </>
      );
    case "numpad": case "dictation": case "obs": {
      const lab = (
        <Field label={t("editor.label")}>
          <input value={String(c.label ?? "")} maxLength={40} onInput={(e) => set({ ...c, label: (e.target as HTMLInputElement).value })} />
        </Field>
      );
      if (w.kind !== "obs") return lab;
      return (
        <>
          {lab}
          <label class="toggle">
            <input type="checkbox" checked={c.show_scenes !== false} onChange={(e) => set({ ...c, show_scenes: (e.target as HTMLInputElement).checked })} />
            <span>{t("editor.showScenes")}</span>
          </label>
        </>
      );
    }
    case "value":
      return (
        <>
          <Field label={t("editor.label")}>
            <input value={String(c.label ?? "")} maxLength={40} onInput={(e) => set({ ...c, label: (e.target as HTMLInputElement).value })} />
          </Field>
          <Field label={t("editor.valueSource")}>
            <input placeholder="t-home-server.temp" value={String(c.source ?? "")} onInput={(e) => set({ ...c, source: (e.target as HTMLInputElement).value.trim() })} />
            <small class="muted">{t("editor.valueSource.help")}</small>
          </Field>
          <Field label={t("editor.unit")}>
            <input value={String(c.unit ?? "")} maxLength={12} onInput={(e) => set({ ...c, unit: (e.target as HTMLInputElement).value })} />
          </Field>
          {num("decimals", t("editor.decimals"), 0, 6)}
          {style(["number", "gauge"])}
          {c.style === "gauge" ? num("max", t("editor.max"), 1, 1_000_000) : null}
        </>
      );
    case "deskbot": return <DeskbotForm w={w} set={set} />;
    case "pet": return <PetForm w={w} set={set} />;
    case "addon": return <AddonForm w={w} set={set} />;
    default:
      if (INT_KINDS.includes(w.kind)) return <IntWidgetForm w={w} set={set} />;
      return <p class="muted">{t("editor.noOptions")}</p>;
  }
}

function AddonForm(props: { w: Widget; set: (c: Record<string, unknown>) => void }) {
  const c = props.w.config;
  const [rows, setRows] = useState<AddonRow[] | null>(null);
  useEffect(() => {
    void autoCall("/api/automation").then((r) => setRows((r.data as AutoStatus | null)?.addons ?? []));
  }, []);
  if (!rows) return null;
  const opts = rows.filter((a) => a.ok && a.enabled && a.manifest).flatMap((a) => a.manifest!.widgets.map((w) => ({ key: `${a.id}/${w.id}`, label: `${a.manifest!.name} · ${w.name}` })));
  if (!opts.length) return <p class="muted">{t("editor.addon.none")}</p>;
  return (
    <Field label={t("editor.addon")}>
      <select value={`${String(c.addon ?? "")}/${String(c.widget ?? "")}`} onChange={(e) => {
        const [addon, widget] = (e.target as HTMLSelectElement).value.split("/");
        props.set({ ...c, addon, widget });
      }}>
        <option value="/">{t("editor.addon.pick")}</option>
        {opts.map((o) => <option value={o.key}>{o.label}</option>)}
      </select>
    </Field>
  );
}

// ---------- page canvas ----------

/** The side panel when nothing is selected: widgets to drag (or click) onto
 *  the page, and page templates, in two tabs with a search box. */
function Palette(props: { kinds: string[]; templates: { page: Page }[]; notice: string | null; onAdd: (kind: string) => void; onAddPage: (p: Page) => void }) {
  const [tab, setTab] = useState<"widgets" | "pages">("widgets");
  const [q, setQ] = useState("");
  const match = (s: string) => s.toLowerCase().includes(q.trim().toLowerCase());
  return (
    <div class="palette">
      <div class="tabs palette-tabs" role="tablist">
        <button role="tab" aria-selected={tab === "widgets"} class={`tab ${tab === "widgets" ? "on" : ""}`} onClick={() => setTab("widgets")}>{t("editor.palette.widgets")}</button>
        <button role="tab" aria-selected={tab === "pages"} class={`tab ${tab === "pages" ? "on" : ""}`} onClick={() => setTab("pages")}>{t("editor.palette.pages")}</button>
      </div>
      <input class="palette-search" type="search" placeholder={t("editor.palette.search")} aria-label={t("editor.palette.search")} value={q} onInput={(e) => setQ((e.target as HTMLInputElement).value)} />
      {props.notice ? <p class="warn small" role="status">{props.notice}</p> : null}
      {tab === "widgets" ? (
        <div class="palette-list">
          <p class="muted small">{t("editor.palette.hint")}</p>
          {(["live", "pocket"] as const).map((g) => {
            const ks = props.kinds.filter((k) => (g === "pocket") === POCKET.has(k) && match(t(`kind.${k}`)));
            return ks.length ? (
              <>
                <h4 class="kind-group">{t(`editor.group.${g}`)}</h4>
                <div class="chips">
                  {ks.map((k) => (
                    <button
                      class="chip-w"
                      draggable
                      title={t("editor.palette.chip")}
                      onDragStart={(e) => {
                        e.dataTransfer?.setData(KIND_MIME, k);
                        if (e.dataTransfer) e.dataTransfer.effectAllowed = "copy";
                      }}
                      onClick={() => props.onAdd(k)}
                    >
                      {t(`kind.${k}`)}
                    </button>
                  ))}
                </div>
              </>
            ) : null;
          })}
        </div>
      ) : (
        <div class="chips palette-list">
          {props.templates.filter((tp) => match(tp.page.name)).map((tp) => (
            <button class="chip-w" onClick={() => props.onAddPage(tp.page)}>+ {tp.page.name}</button>
          ))}
        </div>
      )}
    </div>
  );
}

const KIND_MIME = "application/x-dockmo-kind";

function Canvas(props: { page: Page; selected: string | null; select: (id: string | null) => void; update: (p: Page) => void; onAdd: (x: number, y: number) => void; onDropKind: (kind: string, x: number, y: number) => void }) {
  const [over, setOver] = useState<string | null>(null);
  const { page } = props;
  const ref = useRef<HTMLDivElement>(null);
  const drag = useRef<{ id: string; mode: "move" | "resize"; sx: number; sy: number; ox: number; oy: number; ow: number; oh: number } | null>(null);
  const [ghost, setGhost] = useState<{ x: number; y: number; w: number; h: number; ok: boolean } | null>(null);

  const cell = () => {
    const r = ref.current!.getBoundingClientRect();
    return { cw: r.width / page.cols, ch: r.height / page.rows };
  };
  const start = (e: PointerEvent, w: Widget, mode: "move" | "resize") => {
    e.stopPropagation();
    (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    props.select(w.id);
    drag.current = { id: w.id, mode, sx: e.clientX, sy: e.clientY, ox: w.x, oy: w.y, ow: w.w, oh: w.h };
  };
  const move = (e: PointerEvent) => {
    const d = drag.current;
    if (!d) return;
    const { cw, ch } = cell();
    const dx = Math.round((e.clientX - d.sx) / cw);
    const dy = Math.round((e.clientY - d.sy) / ch);
    const g =
      d.mode === "move"
        ? { x: d.ox + dx, y: d.oy + dy, w: d.ow, h: d.oh }
        : { x: d.ox, y: d.oy, w: Math.max(1, d.ow + dx), h: Math.max(1, d.oh + dy) };
    setGhost({ ...g, ok: fits(page, g.x, g.y, g.w, g.h, d.id) });
  };
  const end = () => {
    const d = drag.current;
    drag.current = null;
    if (d && ghost?.ok) {
      props.update({ ...page, widgets: page.widgets.map((w) => (w.id === d.id ? { ...w, x: ghost.x, y: ghost.y, w: ghost.w, h: ghost.h } : w)) });
    }
    setGhost(null);
  };
  const free = occupied(page);
  const place = (el: HTMLElement | null, x: number, y: number, w: number, h: number) => {
    if (!el) return;
    el.style.gridColumn = `${x + 1} / span ${w}`;
    el.style.gridRow = `${y + 1} / span ${h}`;
  };
  return (
    <div
      class="canvas"
      ref={(el) => {
        ref.current = el;
        if (el) {
          el.style.setProperty("--cols", String(page.cols));
          el.style.setProperty("--rows", String(page.rows));
        }
      }}
      onPointerMove={move}
      onPointerUp={end}
      onPointerCancel={end}
      onDragOver={(e) => {
        if (!e.dataTransfer?.types.includes(KIND_MIME)) return;
        e.preventDefault();
        e.dataTransfer.dropEffect = "copy";
      }}
      onDrop={(e) => {
        // Dropped on a widget (or a gap): pick the square under the pointer;
        // the editor finds room nearby or adds a row.
        const kind = e.dataTransfer?.getData(KIND_MIME);
        const el = ref.current;
        if (!kind || !el || e.defaultPrevented) return;
        e.preventDefault();
        setOver(null);
        const r = el.getBoundingClientRect();
        const x = Math.min(page.cols - 1, Math.max(0, Math.floor(((e.clientX - r.left) / r.width) * page.cols)));
        const y = Math.min(page.rows - 1, Math.max(0, Math.floor(((e.clientY - r.top) / r.height) * page.rows)));
        props.onDropKind(kind, x, y);
      }}
    >
      {free.flatMap((row, y) =>
        row.map((busy, x) =>
          busy ? null : (
            <button
              class={`slot ${over === `${x},${y}` ? "drop" : ""}`}
              ref={(el) => place(el, x, y, 1, 1)}
              aria-label={t("editor.addHere")}
              onClick={() => props.onAdd(x, y)}
              onDragOver={(e) => {
                if (!e.dataTransfer?.types.includes(KIND_MIME)) return;
                e.preventDefault();
                e.dataTransfer.dropEffect = "copy";
                if (over !== `${x},${y}`) setOver(`${x},${y}`);
              }}
              onDragLeave={() => setOver((v) => (v === `${x},${y}` ? null : v))}
              onDrop={(e) => {
                const kind = e.dataTransfer?.getData(KIND_MIME);
                setOver(null);
                if (!kind) return;
                e.preventDefault();
                props.onDropKind(kind, x, y);
              }}
            >
              +
            </button>
          ),
        ),
      )}
      {page.widgets.map((w) => (
        <div
          key={w.id}
          class={`box ${props.selected === w.id ? "sel" : ""}`}
          ref={(el) => place(el, w.x, w.y, w.w, w.h)}
          onPointerDown={(e) => start(e, w, "move")}
          tabIndex={0}
          role="button"
          aria-label={`${t(`kind.${w.kind}`)} ${String(w.config.label ?? "")}`}
          onKeyDown={(e) => {
            if (e.key === "Enter") props.select(w.id);
          }}
        >
          {w.kind === "shortcut" ? <Icon name={String(w.config.icon ?? "app")} size={20} /> : null}
          <span>{w.kind === "shortcut" ? String(w.config.label ?? "") : t(`kind.${w.kind}`)}</span>
          <span class="handle" onPointerDown={(e) => start(e, w, "resize")} aria-hidden="true" />
        </div>
      ))}
      {ghost ? <div class={`ghost ${ghost.ok ? "" : "bad"}`} ref={(el) => place(el, Math.max(0, ghost.x), Math.max(0, ghost.y), Math.max(1, Math.min(ghost.w, page.cols)), Math.max(1, Math.min(ghost.h, page.rows)))} /> : null}
    </div>
  );
}

// ---------- editor ----------

type SaveState = "" | "saving" | "saved" | { error: string };

export function Editor() {
  const [layout, setLayout] = useState<Layout | null>(null);
  const [pageIdx, setPageIdx] = useState(0);
  const [selected, setSelected] = useState<string | null>(null);
  const [adding, setAdding] = useState<{ x: number; y: number } | null>(null);
  const [templates, setTemplates] = useState<{ name: string; page: Page }[]>([]);
  const [save, setSave] = useState<SaveState>("");
  const timer = useRef<number | undefined>(undefined);

  useEffect(() => {
    void fetch("/api/layout", { credentials: "same-origin" }).then((r) => r.json()).then(setLayout);
    void fetch("/api/templates", { credentials: "same-origin" }).then((r) => r.json()).then(setTemplates);
  }, []);

  const commit = (l: Layout) => {
    setLayout(l);
    setSave("saving");
    clearTimeout(timer.current);
    timer.current = window.setTimeout(async () => {
      const r = await fetch("/api/layout", { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: JSON.stringify(l) });
      if (r.ok) setSave("saved");
      else setSave({ error: ((await r.json().catch(() => ({}))) as { detail?: string }).detail ?? String(r.status) });
    }, 500);
  };

  // When the editor opens and the live preview would end below the window,
  // scroll so the page tabs sit just under the pinned settings tabs.
  const scrolled = useRef(false);
  useEffect(() => {
    if (!layout || scrolled.current) return;
    scrolled.current = true;
    setTimeout(() => {
      const tabs = document.querySelector<HTMLElement>(".editor .page-tabs");
      const pv = document.querySelector<HTMLElement>(".main-col .preview");
      const pin = document.querySelector<HTMLElement>(".main-tabs")?.offsetHeight ?? 0;
      if (!tabs || !pv || scrollY !== 0 || pv.getBoundingClientRect().bottom <= innerHeight) return;
      scrollTo({ top: tabs.getBoundingClientRect().top + scrollY - pin - 8, behavior: "smooth" });
    }, 250);
  }, [layout]);
  if (!layout) return <p class="muted">{t("panel.loading")}</p>;
  const page = layout.pages[Math.min(pageIdx, layout.pages.length - 1)];
  const setPage = (p: Page) => commit({ ...layout, pages: layout.pages.map((x) => (x.id === page.id ? p : x)) });
  const widget = page.widgets.find((w) => w.id === selected) ?? null;
  const pageIds = new Set(layout.pages.map((p) => p.id));

  /** Adds a widget at `at` (or the chosen slot, or the first free spot), shrinking it to fit. */
  const addWidget = (kind: string, at?: { x: number; y: number }) => {
    const d = DEFAULTS[kind];
    if (!d) return;
    let target = page;
    let spot = at ?? adding;
    let note: string | null = null;
    if (spot && !fits(target, spot.x, spot.y, 1, 1)) {
      // Dropped on a widget: use the nearest free square instead.
      const want = spot;
      let best: { x: number; y: number } | null = null;
      for (let y = 0; y < target.rows; y++)
        for (let x = 0; x < target.cols; x++)
          if (fits(target, x, y, 1, 1) && (!best || Math.abs(x - want.x) + Math.abs(y - want.y) < Math.abs(best.x - want.x) + Math.abs(best.y - want.y))) best = { x, y };
      spot = best;
      if (spot) note = t("editor.movedToFree");
    }
    if (!spot) {
      for (let y = 0; y < target.rows && !spot; y++) for (let x = 0; x < target.cols && !spot; x++) if (fits(target, x, y, 1, 1)) spot = { x, y };
    }
    if (!spot) {
      // The page is full: add a row (up to the 12-row limit) to make room.
      if (target.rows >= 12) {
        setNotice(t("editor.pageFull"));
        return;
      }
      target = { ...target, rows: target.rows + 1 };
      spot = { x: 0, y: target.rows - 1 };
      note = t("editor.addedRow");
    }
    let w = Math.min(d.w, target.cols - spot.x);
    let h = Math.min(d.h, target.rows - spot.y);
    while (w > 1 && !fits(target, spot.x, spot.y, w, h)) w--;
    while (h > 1 && !fits(target, spot.x, spot.y, w, h)) h--;
    const id = uid(kind.replace(/_/g, ""), new Set(target.widgets.map((x) => x.id)));
    setPage({ ...target, widgets: [...target.widgets, { id, kind, x: spot.x, y: spot.y, w, h, config: structuredClone(d.config) }] });
    setSelected(id);
    setAdding(null);
    setNotice(note);
  };
  const [notice, setNotice] = useState<string | null>(null);

  const addPage = (tpl?: Page) => {
    const id = uid(tpl?.id ?? "page", pageIds);
    const p: Page = tpl ? { ...structuredClone(tpl), id } : { id, name: t("editor.newPage"), cols: 6, rows: 4, widgets: [] };
    commit({ ...layout, pages: [...layout.pages, p] });
    setPageIdx(layout.pages.length);
  };

  /** Moves page `from` to position `to` (the phones' swipe order follows). */
  const reorder = (from: number, to: number) => {
    if (from === to || from < 0 || to < 0 || from >= layout.pages.length || to >= layout.pages.length) return;
    const pages = [...layout.pages];
    const [p] = pages.splice(from, 1);
    pages.splice(to, 0, p);
    commit({ ...layout, pages });
    setPageIdx(to);
  };
  const [dragFrom, setDragFrom] = useState<number | null>(null);
  const [dragOver, setDragOver] = useState<number | null>(null);

  const movePage = (d: number) => {
    const i = layout.pages.indexOf(page);
    const j = i + d;
    if (j < 0 || j >= layout.pages.length) return;
    const pages = [...layout.pages];
    [pages[i], pages[j]] = [pages[j], pages[i]];
    commit({ ...layout, pages });
    setPageIdx(j);
  };

  return (
    <div class="editor">
      <ProfileBar layout={layout} commit={commit} onApplied={() => (setPageIdx(0), setSelected(null), setAdding(null))} />
      <div class="row spread page-tabs">
        <div class="tabs" role="tablist">
          {layout.pages.map((p, i) => (
            <button
              role="tab"
              aria-selected={i === pageIdx}
              class={`tab ${i === pageIdx ? "on" : ""} ${dragOver === i && dragFrom !== i ? "drop" : ""} ${dragFrom === i ? "dragging" : ""}`}
              title={t("editor.dragPages")}
              draggable
              onDragStart={(e) => {
                setDragFrom(i);
                e.dataTransfer?.setData("text/plain", String(i));
                if (e.dataTransfer) e.dataTransfer.effectAllowed = "move";
              }}
              onDragOver={(e) => {
                e.preventDefault();
                if (dragOver !== i) setDragOver(i);
              }}
              onDragLeave={() => setDragOver((v) => (v === i ? null : v))}
              onDrop={(e) => {
                e.preventDefault();
                const from = dragFrom ?? Number(e.dataTransfer?.getData("text/plain"));
                setDragFrom(null);
                setDragOver(null);
                if (Number.isInteger(from)) reorder(from, i);
              }}
              onDragEnd={() => (setDragFrom(null), setDragOver(null))}
              onKeyDown={(e) => {
                // Keyboard: Alt + Left/Right moves the page.
                if (e.altKey && (e.key === "ArrowLeft" || e.key === "ArrowRight")) {
                  e.preventDefault();
                  reorder(i, i + (e.key === "ArrowLeft" ? -1 : 1));
                }
              }}
              onClick={() => (setPageIdx(i), setSelected(null), setNotice(null))}
            >
              {layout.home === p.id ? <Icon name="home" size={14} /> : null} {p.name}
            </button>
          ))}
          <button class="tab" onClick={() => addPage()} aria-label={t("editor.addPage")}>+</button>
        </div>
        <span class={`save ${typeof save === "object" ? "error" : "muted"}`} aria-live="polite">
          {save === "saving" ? t("editor.saving") : save === "saved" ? t("editor.saved") : typeof save === "object" ? t("editor.saveError", { error: save.error }) : ""}
        </span>
      </div>

      <div class="page-bar row">
        <input aria-label={t("editor.pageName")} value={page.name} maxLength={40} onInput={(e) => setPage({ ...page, name: (e.target as HTMLInputElement).value })} />
        <label class="row small">
          {t("editor.grid")}
          <select value={page.cols} onChange={(e) => {
            const cols = Number((e.target as HTMLSelectElement).value);
            if (page.widgets.every((w) => w.x + w.w <= cols)) setPage({ ...page, cols });
          }}>
            {[2, 3, 4, 5, 6, 7, 8].map((n) => <option value={n}>{n}</option>)}
          </select>
          ×
          <select value={page.rows} onChange={(e) => {
            const rows = Number((e.target as HTMLSelectElement).value);
            if (page.widgets.every((w) => w.y + w.h <= rows)) setPage({ ...page, rows });
          }}>
            {[2, 3, 4, 5, 6, 7, 8].map((n) => <option value={n}>{n}</option>)}
          </select>
        </label>
        <button class="btn" onClick={() => movePage(-1)} aria-label={t("editor.moveLeft")}><Icon name="left" size={16} /></button>
        <button class="btn" onClick={() => movePage(1)} aria-label={t("editor.moveRight")}><Icon name="right" size={16} /></button>
        <button class="btn" disabled={layout.home === page.id} onClick={() => commit({ ...layout, home: page.id })}>{t("editor.setHome")}</button>
        <button
          class="btn danger"
          disabled={layout.pages.length < 2}
          onClick={() => {
            if (!confirm(t("editor.deletePage.confirm", { name: page.name }))) return;
            const pages = layout.pages.filter((p) => p.id !== page.id);
            commit({ ...layout, pages, home: layout.home === page.id ? pages[0].id : layout.home });
            setPageIdx(0);
          }}
        >
          {t("editor.deletePage")}
        </button>
      </div>

      <div class="editor-main">
        <div class="main-col">
        <Canvas
          page={page}
          selected={selected}
          select={setSelected}
          update={setPage}
          onAdd={(x, y) => (setAdding({ x, y }), setSelected(null))}
          onDropKind={(kind, x, y) => addWidget(kind, { x, y })}
        />
        <Preview pageId={page.id} />
        </div>
        <div class="side">
        <aside class="inspector">
          {adding ? (
            <>
              <h3>{t("editor.addWidget")}</h3>
              {([["live", KINDS.filter((k) => !POCKET.has(k))], ["pocket", KINDS.filter((k) => POCKET.has(k))]] as const).map(([g, ks]) => (
                <>
                  <h4 class="kind-group">{t(`editor.group.${g}`)}</h4>
                  <p class="muted small">{t(`editor.group.${g}.hint`)}</p>
                  <div class="kind-grid">
                    {ks.map((k) => (
                      <button class="btn" onClick={() => addWidget(k)}>{t(`kind.${k}`)}</button>
                    ))}
                  </div>
                </>
              ))}
              <button class="btn" onClick={() => setAdding(null)}>{t("admin.pair.cancel")}</button>
            </>
          ) : widget ? (
            <>
              <h3>{t(`kind.${widget.kind}`)}</h3>
              <WidgetForm w={widget} set={(config) => setPage({ ...page, widgets: page.widgets.map((x) => (x.id === widget.id ? { ...x, config } : x)) })} />
              <label class="toggle">
                <input
                  type="checkbox"
                  checked={widget.config.hide_empty === true}
                  onChange={(e) => {
                    const config = { ...widget.config, hide_empty: (e.target as HTMLInputElement).checked };
                    setPage({ ...page, widgets: page.widgets.map((x) => (x.id === widget.id ? { ...x, config } : x)) });
                  }}
                />
                <span>{t("editor.hideEmpty")}</span>
              </label>
              <button
                class="btn danger"
                onClick={() => {
                  setPage({ ...page, widgets: page.widgets.filter((x) => x.id !== widget.id) });
                  setSelected(null);
                }}
              >
                {t("editor.removeWidget")}
              </button>
            </>
          ) : (
            <p class="muted small">{t("editor.hint2")}</p>
          )}
        </aside>
        <Palette kinds={KINDS} templates={templates} notice={notice} onAdd={(k) => addWidget(k)} onAddPage={addPage} />
        </div>
      </div>

    </div>
  );
}

// ---------- look and feel ----------

/** Dark swatches per style: background, card, text, accent. Kept in step with shared/looks.css. */
const SWATCHES: Record<string, string[]> = {
  haze: ["#141518", "#2a2b30", "#f4f2ef", "#ffb070"],
  instrument: ["#0f0f0f", "#191919", "#ecebe6", "#ff5f1f"],
  sunday: ["#1a1714", "#2b2621", "#f2eadf", "#e8906a"],
  classic: ["#0b0f13", "#151b21", "#e8eef2", "#4fd1c5"],
};

/** The accent the current style paints with, for the colour picker. */
function styleAccent(): string {
  const v = getComputedStyle(document.documentElement).getPropertyValue("--accent").trim();
  return /^#[0-9a-f]{6}$/i.test(v) ? v : "#ffb070";
}

function StylePicker(props: { value: string; onPick: (look: string) => void }) {
  return (
    <fieldset class="style-picker">
      <legend>{t("look.style")}</legend>
      <div class="style-grid" role="radiogroup" aria-label={t("look.style")}>
        {LOOKS.map((o) => {
          const [bg, card, fg, accent] = SWATCHES[o];
          const on = props.value === o;
          return (
            <button
              type="button"
              role="radio"
              aria-checked={on}
              class={`style-card ${on ? "on" : ""}`}
              data-style={o}
              onClick={() => props.onPick(o)}
            >
              <span class="style-swatch" aria-hidden="true" ref={(el) => {
                if (!el) return;
                el.style.setProperty("--s-bg", bg);
                el.style.setProperty("--s-card", card);
                el.style.setProperty("--s-fg", fg);
                el.style.setProperty("--s-accent", accent);
              }}>
                <i class="sw-clock">10:42</i>
                <i class="sw-tile" />
                <i class="sw-tile sw-accent" />
                <i class="sw-tile" />
              </span>
              <strong>{t(`look.style.${o}`)}{o === DEFAULT_LOOK ? <span class="muted small"> · {t("look.style.default")}</span> : null}</strong>
              <span class="muted small">{t(`look.style.${o}.about`)}</span>
            </button>
          );
        })}
      </div>
    </fieldset>
  );
}

export function LookAndFeel() {
  const [layout, setLayout] = useState<Layout | null>(null);
  const [state, setState] = useState("");
  useEffect(() => {
    void fetch("/api/layout", { credentials: "same-origin" }).then((r) => r.json()).then(setLayout);
  }, []);
  if (!layout) return null;
  const s = layout.settings;
  const set = async (patch: Partial<PanelSettings>) => {
    const l = { ...layout, settings: { ...s, ...patch } };
    setLayout(l);
    applyLook(l.settings.look, l.settings.theme);
    const r = await fetch("/api/layout", { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: JSON.stringify(l) });
    setState(r.ok ? t("editor.saved") : t("editor.saveError", { error: r.status }));
  };
  const check = (k: keyof PanelSettings, label: string) => (
    <label class="toggle">
      <input type="checkbox" checked={!!s[k]} onChange={(e) => void set({ [k]: (e.target as HTMLInputElement).checked } as Partial<PanelSettings>)} />
      <span>{label}</span>
    </label>
  );
  return (
    <section class="card stack">
      <div class="row spread">
        <h2>{t("look.title")}</h2>
        <span class="muted small" aria-live="polite">{state}</span>
      </div>
      <StylePicker value={s.look || DEFAULT_LOOK} onPick={(look) => void set({ look })} />
      <Field label={t("look.theme")}>
        <select value={s.theme} onChange={(e) => void set({ theme: (e.target as HTMLSelectElement).value as PanelSettings["theme"] })}>
          {["auto", "dark", "black", "light"].map((o) => <option value={o}>{t(`look.theme.${o}`)}</option>)}
        </select>
      </Field>
      <Field label={t("look.accent")}>
        <div class="row">
          <input type="color" value={s.accent || styleAccent()} onChange={(e) => void set({ accent: (e.target as HTMLInputElement).value })} />
          {s.accent ? <button class="btn" onClick={() => void set({ accent: "" })}>{t("look.accent.reset")}</button> : <span class="muted small">{t("look.accent.style")}</span>}
        </div>
      </Field>
      <Field label={t("look.idle")}>
        <select value={s.idle_home_s} onChange={(e) => void set({ idle_home_s: Number((e.target as HTMLSelectElement).value) })}>
          {[0, 30, 60, 120, 300, 600].map((n) => <option value={n}>{n ? t("look.idle.after", { s: n }) : t("look.off")}</option>)}
        </select>
      </Field>
      <Field label={t("look.countdown")}>
        <select value={s.switch_countdown_s ?? 3} onChange={(e) => void set({ switch_countdown_s: Number((e.target as HTMLSelectElement).value) })}>
          {[0, 3, 5, 10].map((n) => <option value={n}>{n ? t("look.countdown.s", { s: n }) : t("look.countdown.none")}</option>)}
        </select>
      </Field>
      {check("night_dim", t("look.night"))}
      {s.night_dim ? (
        <div class="row">
          <Field label={t("look.night.from")}><input type="time" value={s.night_from} onChange={(e) => void set({ night_from: (e.target as HTMLInputElement).value })} /></Field>
          <Field label={t("look.night.to")}><input type="time" value={s.night_to} onChange={(e) => void set({ night_to: (e.target as HTMLInputElement).value })} /></Field>
          <Field label={t("look.night.level")}>
            <input type="range" min={5} max={100} value={Math.round(s.night_level * 100)} onChange={(e) => void set({ night_level: Number((e.target as HTMLInputElement).value) / 100 })} />
          </Field>
        </div>
      ) : null}
      {check("pixel_shift", t("look.pixelShift"))}
      {check("large_text", t("look.largeText"))}
      {check("high_contrast", t("look.highContrast"))}
    </section>
  );
}
