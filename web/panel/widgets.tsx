// Panel widgets. Each gets its Widget (public config only) and page id.

import { useEffect, useRef, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import { formatBytes, formatDuration, formatRate, splitValue, type Widget } from "../shared/layout.ts";
import { action, data, showNote } from "./connection.ts";
import { Icon } from "../shared/icons.tsx";
import { dayKey } from "../shared/everyday.ts";
import { beep, cfg, useNow } from "./util.ts";
import { HoldButton } from "./hold.tsx";
import { INPUT_WIDGETS } from "./input.tsx";
import { Obs } from "./obs.tsx";
import { INTEGRATION_WIDGETS } from "./integrations.tsx";
import { AudioDevices, Mic, Mixer, Processes } from "./control.tsx";
import { AiLimits, AiPrompts, AiSessions, AiUsage } from "./ai.tsx";
import { AddonWidget, ValueWidget } from "./addon.tsx";
import { Deskbot } from "./deskbot.tsx";
import { Pet } from "./pet.tsx";
import { EVERYDAY_WIDGETS, FocusWeek, useFocusHistory } from "./everyday.tsx";

type Props = { w: Widget; page: string };

/** Black or white text, whichever reads better on a user-picked colour. */
export function readableOn(hex: string): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return "inherit";
  const v = [0, 2, 4].map((i) => parseInt(m[1].slice(i, i + 2), 16) / 255).map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  const L = 0.2126 * v[0] + 0.7152 * v[1] + 0.0722 * v[2];
  return L > 0.179 ? "#000" : "#fff";
}
function useHistory(value: number | undefined, size = 60): number[] {
  const hist = useRef<number[]>([]);
  const last = useRef<number | undefined>(undefined);
  if (value !== undefined && value !== last.current) {
    hist.current = [...hist.current, value].slice(-size);
    last.current = value;
  }
  return hist.current;
}

// ---------- building blocks ----------

export function Gauge(props: { value: number; max?: number; label: string; text: string; sub?: string }) {
  const max = props.max ?? 100;
  const f = Math.max(0, Math.min(1, props.value / max));
  // 270-degree arc.
  const r = 40;
  const c = 2 * Math.PI * r;
  const arc = c * 0.75;
  return (
    <div class="gauge" role="meter" aria-label={props.label} aria-valuenow={Math.round(props.value)} aria-valuemin={0} aria-valuemax={max}>
      <svg viewBox="0 0 100 100">
        <circle class="track" cx="50" cy="50" r={r} stroke-dasharray={`${arc} ${c}`} transform="rotate(135 50 50)" />
        <circle
          class={`fill ${f > 0.9 ? "hot" : f > 0.7 ? "warm" : ""}`}
          cx="50"
          cy="50"
          r={r}
          stroke-dasharray={`${arc * f} ${c}`}
          transform="rotate(135 50 50)"
        />
      </svg>
      <div class="gauge-text">
        <strong>{props.text}</strong>
        <span>{props.label}</span>
        {props.sub ? <small>{props.sub}</small> : null}
      </div>
    </div>
  );
}

export function Spark(props: { values: number[]; max?: number; label: string }) {
  const v = props.values;
  const max = props.max ?? Math.max(1, ...v);
  const pts = v.map((x, i) => `${(i / Math.max(1, v.length - 1)) * 100},${100 - (x / max) * 100}`).join(" ");
  return (
    <svg class="spark" viewBox="0 0 100 100" preserveAspectRatio="none" role="img" aria-label={props.label}>
      {v.length > 1 ? <polyline points={pts} vector-effect="non-scaling-stroke" /> : null}
    </svg>
  );
}

function Stat(props: { label: string; value: string; sub?: string }) {
  return (
    <div class="stat">
      <span class="stat-label">{props.label}</span>
      <strong class="stat-value">{splitValue(props.value).map((part, i) => (i === 0 ? part : <span class="stat-unit"> {part}</span>))}</strong>
      {props.sub ? <span class="stat-sub">{props.sub}</span> : null}
    </div>
  );
}

function Empty(props: { text: string }) {
  return <div class="empty">{props.text}</div>;
}

// ---------- time ----------

function Clock({ w }: Props) {
  const seconds = cfg(w, "seconds", false);
  const now = useNow(seconds ? 1000 : 5000);
  const hour12 = cfg<boolean | undefined>(w, "hour12", undefined);
  const time = now.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", second: seconds ? "2-digit" : undefined, hour12 });
  const date = now.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" });
  return (
    <div class="clock" aria-live="off">
      <div class="clock-time">{time}</div>
      <div class="clock-date">{date}</div>
    </div>
  );
}

function DateW({ w }: Props) {
  const now = useNow(60_000);
  const label = cfg(w, "label", "");
  return (
    <div class="clock date-w" aria-live="off">
      {label ? <div class="clock-date">{label}</div> : null}
      <div class="clock-date">{now.toLocaleDateString(undefined, { weekday: "long" })}</div>
      <div class="clock-time">{now.toLocaleDateString(undefined, { day: "numeric", month: "long" })}</div>
      <div class="clock-date">{now.getFullYear()}</div>
    </div>
  );
}

function AnalogClock({ w }: Props) {
  const now = useNow(1000);
  const s = now.getSeconds();
  const m = now.getMinutes() + s / 60;
  const h = (now.getHours() % 12) + m / 60;
  const hand = (deg: number, len: number, cls: string) => (
    <line class={cls} x1="50" y1="50" x2={50 + len * Math.sin((deg * Math.PI) / 180)} y2={50 - len * Math.cos((deg * Math.PI) / 180)} />
  );
  return (
    <svg class="analog" viewBox="0 0 100 100" role="img" aria-label={now.toLocaleTimeString()}>
      <circle class="face" cx="50" cy="50" r="46" />
      {Array.from({ length: 12 }, (_, i) => (
        <line
          class="tick"
          x1={50 + 40 * Math.sin((i * Math.PI) / 6)}
          y1={50 - 40 * Math.cos((i * Math.PI) / 6)}
          x2={50 + 44 * Math.sin((i * Math.PI) / 6)}
          y2={50 - 44 * Math.cos((i * Math.PI) / 6)}
        />
      ))}
      {hand(h * 30, 24, "hand hour")}
      {hand(m * 6, 34, "hand minute")}
      {cfg(w, "seconds", true) ? hand(s * 6, 38, "hand second") : null}
      <circle class="pin" cx="50" cy="50" r="2.5" />
    </svg>
  );
}

function WorldClock({ w }: Props) {
  const now = useNow(10_000);
  const zones = cfg<string[]>(w, "zones", ["UTC", "America/New_York", "Europe/London", "Asia/Tokyo"]);
  return (
    <ul class="world">
      {zones.slice(0, 8).map((z) => {
        let time = "--:--";
        try {
          time = now.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", timeZone: z, hour12: cfg<boolean | undefined>(w, "hour12", undefined) });
        } catch {
          /* unknown zone */
        }
        return (
          <li>
            <span>{z.split("/").pop()!.replace(/_/g, " ")}</span>
            <strong>{time}</strong>
          </li>
        );
      })}
    </ul>
  );
}

function Timer({ w }: Props) {
  const preset = cfg(w, "minutes", 5) * 60;
  const [total, setTotal] = useState(preset);
  const [endAt, setEndAt] = useState<number | null>(null);
  const [left, setLeft] = useState(preset);
  useNow(250);
  const remaining = endAt ? Math.max(0, (endAt - Date.now()) / 1000) : left;
  useEffect(() => {
    if (endAt && remaining <= 0) {
      setEndAt(null);
      setLeft(total);
      beep();
    }
  }, [endAt, remaining <= 0]);
  const adjust = (d: number) => {
    if (endAt) return;
    const n = Math.max(60, total + d);
    setTotal(n);
    setLeft(n);
  };
  return (
    <div class="timer">
      <div class="timer-time">{formatDuration(remaining)}</div>
      <div class="row">
        <button class="btn sm" onClick={() => adjust(-60)} aria-label={t("w.timer.minus")}>−1</button>
        <button
          class="btn sm primary"
          onClick={() => (endAt ? (setLeft(remaining), setEndAt(null)) : setEndAt(Date.now() + remaining * 1000))}
        >
          {endAt ? t("w.pause") : t("w.start")}
        </button>
        <button class="btn sm" onClick={() => adjust(60)} aria-label={t("w.timer.plus")}>+1</button>
        <button class="btn sm" onClick={() => (setEndAt(null), setLeft(total))}>{t("w.reset")}</button>
      </div>
    </div>
  );
}

function Stopwatch(_: Props) {
  const [start, setStart] = useState<number | null>(null);
  const [acc, setAcc] = useState(0);
  const [laps, setLaps] = useState<number[]>([]);
  useNow(100);
  const el = acc + (start ? Date.now() - start : 0);
  const fmt = (ms: number) => `${formatDuration(ms / 1000)}.${Math.floor((ms % 1000) / 100)}`;
  return (
    <div class="timer">
      <div class="timer-time">{fmt(el)}</div>
      <div class="row">
        <button class="btn sm primary" onClick={() => (start ? (setAcc(el), setStart(null)) : setStart(Date.now()))}>
          {start ? t("w.pause") : t("w.start")}
        </button>
        <button class="btn sm" disabled={!start} onClick={() => setLaps([el, ...laps].slice(0, 5))}>{t("w.lap")}</button>
        <button class="btn sm" onClick={() => (setStart(null), setAcc(0), setLaps([]))}>{t("w.reset")}</button>
      </div>
      {laps.length ? <ol class="laps">{laps.map((l) => <li>{fmt(l)}</li>)}</ol> : null}
    </div>
  );
}

function Pomodoro({ w }: Props) {
  const focus = cfg(w, "focus_min", 25) * 60;
  const brk = cfg(w, "break_min", 5) * 60;
  const longBrk = cfg(w, "long_break_min", 15) * 60;
  const rounds = Math.max(2, cfg(w, "rounds", 4));
  const [phase, setPhase] = useState<"focus" | "break">("focus");
  const [endAt, setEndAt] = useState<number | null>(null);
  const [left, setLeft] = useState(focus);
  const [streak, setStreak] = useState(0);
  const { history, add } = useFocusHistory();
  const done = history[dayKey(new Date())] ?? 0;
  useNow(500);
  const remaining = endAt ? Math.max(0, (endAt - Date.now()) / 1000) : left;
  useEffect(() => {
    if (!endAt || remaining > 0) return;
    beep();
    if (phase === "focus") {
      add();
      const n = streak + 1;
      setStreak(n % rounds);
      setPhase("break");
      setLeft(n % rounds === 0 ? longBrk : brk);
    } else {
      setPhase("focus");
      setLeft(focus);
    }
    setEndAt(null);
  }, [endAt, remaining <= 0]);
  return (
    <div class={`timer pomodoro ${phase}`}>
      <span class="stat-label">{phase === "focus" ? t("w.pomodoro.focus") : t("w.pomodoro.break")}</span>
      <div class="timer-time">{formatDuration(remaining)}</div>
      <div class="row">
        <button class="btn sm primary" onClick={() => (endAt ? (setLeft(remaining), setEndAt(null)) : setEndAt(Date.now() + remaining * 1000))}>
          {endAt ? t("w.pause") : t("w.start")}
        </button>
        <button class="btn sm" onClick={() => (setEndAt(null), setPhase("focus"), setLeft(focus))}>{t("w.reset")}</button>
      </div>
      <small class="muted">{t("w.pomodoro.today", { n: done })}</small>
      <FocusWeek history={history} />
    </div>
  );
}

// ---------- system ----------

interface CpuData { usage: number; cores: number[]; mhz: number; name: string; temp_c: number | null }
interface RamData { used: number; total: number; swap_used: number; swap_total: number }
interface NetData { rx_bps: number; tx_bps: number }
interface GpuData { name: string; usage: number | null; mem_used: number | null; mem_total: number | null; temp_c: number | null; power_w: number | null }
interface DiskData { name: string; mount: string; used: number; total: number; read_bps: number; write_bps: number }

function Cpu({ w }: Props) {
  const d = data.value.cpu as CpuData | undefined;
  const hist = useHistory(d?.usage);
  if (!d) return <Empty text={t("w.cpu")} />;
  const sub = [d.temp_c ? `${Math.round(d.temp_c)}°C` : "", d.mhz ? `${(d.mhz / 1000).toFixed(1)} GHz` : ""].filter(Boolean).join(" · ");
  if (cfg<string>(w, "style", "gauge") === "chart")
    return (
      <div class="chart-tile">
        <Stat label={t("w.cpu")} value={`${Math.round(d.usage)}%`} sub={sub} />
        <Spark values={hist} max={100} label={t("w.cpu")} />
      </div>
    );
  return <Gauge value={d.usage} label={t("w.cpu")} text={`${Math.round(d.usage)}%`} sub={sub} />;
}

function Ram({ w }: Props) {
  const d = data.value.ram as RamData | undefined;
  const pct = d && d.total ? (d.used / d.total) * 100 : 0;
  const hist = useHistory(d ? pct : undefined);
  if (!d) return <Empty text={t("w.ram")} />;
  const sub = `${formatBytes(d.used)} / ${formatBytes(d.total, 0)}`;
  if (cfg<string>(w, "style", "gauge") === "chart")
    return (
      <div class="chart-tile">
        <Stat label={t("w.ram")} value={`${Math.round(pct)}%`} sub={sub} />
        <Spark values={hist} max={100} label={t("w.ram")} />
      </div>
    );
  return <Gauge value={pct} label={t("w.ram")} text={`${Math.round(pct)}%`} sub={sub} />;
}

function Gpu({ w }: Props) {
  const list = data.value.gpu as GpuData[] | undefined;
  const g = list?.[cfg(w, "index", 0)];
  if (!list) return <Empty text={t("w.gpu")} />;
  if (!g) return <Empty text={t("w.gpu.none")} />;
  const sub = [g.temp_c ? `${g.temp_c}°C` : "", g.mem_used && g.mem_total ? `${formatBytes(g.mem_used, 0)} / ${formatBytes(g.mem_total, 0)}` : "", g.power_w ? `${Math.round(g.power_w)} W` : ""]
    .filter(Boolean)
    .join(" · ");
  return <Gauge value={g.usage ?? 0} label={g.name || t("w.gpu")} text={g.usage == null ? "–" : `${g.usage}%`} sub={sub} />;
}

function Network({ w }: Props) {
  const d = data.value.net as NetData | undefined;
  const rx = useHistory(d?.rx_bps);
  const tx = useHistory(d?.tx_bps);
  if (!d) return <Empty text={t("w.net")} />;
  return (
    <div class="chart-tile">
      <div class="row spread">
        <Stat label={t("w.net.down")} value={formatRate(d.rx_bps)} />
        <Stat label={t("w.net.up")} value={formatRate(d.tx_bps)} />
      </div>
      {cfg<string>(w, "style", "chart") === "chart" ? (
        <div class="dual">
          <Spark values={rx} label={t("w.net.down")} />
          <Spark values={tx} label={t("w.net.up")} />
        </div>
      ) : null}
    </div>
  );
}

function Ping(_: Props) {
  const d = data.value.ping as { target: string; ms: number | null } | undefined;
  if (!d) return <Empty text={t("w.ping")} />;
  return <Stat label={t("w.ping")} value={d.ms == null ? t("w.ping.none") : `${d.ms < 10 ? d.ms.toFixed(1) : Math.round(d.ms)} ms`} sub={d.target} />;
}

function Disk(_: Props) {
  const list = data.value.disk as DiskData[] | undefined;
  if (!list) return <Empty text={t("w.disk")} />;
  return (
    <ul class="disks">
      {list.slice(0, 6).map((d) => {
        const pct = d.total ? (d.used / d.total) * 100 : 0;
        return (
          <li>
            <div class="row spread">
              <span>{d.mount}</span>
              <span class="muted">{formatBytes(d.total - d.used, 0)} {t("w.disk.free")}</span>
            </div>
            <div class="bar" role="meter" aria-valuenow={Math.round(pct)} aria-valuemin={0} aria-valuemax={100} aria-label={d.mount}>
              <span style={{ width: `${pct}%` }} class={pct > 90 ? "hot" : ""} />
            </div>
          </li>
        );
      })}
    </ul>
  );
}

function System(_: Props) {
  const d = data.value.system as { hostname: string; os: string; uptime_s: number } | undefined;
  if (!d) return <Empty text={t("w.system")} />;
  const days = Math.floor(d.uptime_s / 86400);
  const up = days ? t("w.system.uptimeDays", { d: days, h: Math.floor((d.uptime_s % 86400) / 3600) }) : formatDuration(d.uptime_s);
  return <Stat label={d.hostname} value={t("w.system.uptime", { up })} sub={d.os} />;
}

// ---------- media ----------

interface NowPlaying { title: string; artist: string; album: string; app: string; playing: boolean; position_s: number | null; duration_s: number | null }

/** What the user can do about a failed press, if we know. */
function fixHint(r: { data?: unknown }): string | undefined {
  const detail = String((r.data as { detail?: string } | undefined)?.detail ?? "");
  if (detail === "nothing is playing") return t("w.media.startFirst");
  if (detail.includes("permission to simulate input")) return t("w.input.macPermission");
}

function Media({ w }: Props) {
  const np = data.value.media as NowPlaying | null | undefined;
  const got = useRef(Date.now());
  const prev = useRef<unknown>(undefined);
  if (np !== prev.current) {
    prev.current = np;
    got.current = Date.now();
  }
  useNow(1000);
  const pos = np?.position_s != null ? np.position_s + (np.playing ? (Date.now() - got.current) / 1000 : 0) : null;
  const [err, setErr] = useState("");
  // The cause may be fixed on the computer meanwhile, so don't leave it up.
  useEffect(() => {
    if (!err) return;
    const id = setTimeout(() => setErr(""), 12_000);
    return () => clearTimeout(id);
  }, [err]);
  const run = async (id: string) => {
    const r = await action(id);
    setErr(r.ok ? "" : (fixHint(r) ?? t("w.input.failed")));
  };
  const btn = (id: string, icon: string, label: string) => (
    <button class="btn round" onClick={() => void run(id)} aria-label={label}>
      <Icon name={icon} size={28} />
    </button>
  );
  return (
    <div class={`media ${cfg<string>(w, "style", "") === "large" ? "large" : ""}`}>
      <div class="media-info">
        <strong class="media-title">{np?.title || t("w.media.nothing")}</strong>
        <span class="muted">{[np?.artist, np?.album].filter(Boolean).join(" · ")}</span>
      </div>
      {np?.duration_s && pos != null ? (
        <div class="progress">
          <span>{formatDuration(pos)}</span>
          <div class="bar"><span style={{ width: `${Math.min(100, (pos / np.duration_s) * 100)}%` }} /></div>
          <span>{formatDuration(np.duration_s)}</span>
        </div>
      ) : null}
      <div class="row center-row">
        {btn("media.prev", "prev", t("w.media.prev"))}
        {btn("media.play_pause", np?.playing ? "pause" : "play", np?.playing ? t("w.pause") : t("w.media.play"))}
        {btn("media.next", "next", t("w.media.next"))}
      </div>
      {err ? <div class="input-note bad" role="status">{err}</div> : null}
    </div>
  );
}

function Volume(_: Props) {
  const v = data.value.volume as { level: number; muted: boolean; exact: boolean } | null | undefined;
  const [local, setLocal] = useState<number | null>(null);
  const timer = useRef<number | undefined>(undefined);
  const level = local ?? v?.level ?? 0;
  const set = (n: number) => {
    setLocal(n);
    clearTimeout(timer.current);
    timer.current = window.setTimeout(() => {
      void action("volume.set", { args: { level: n } }).then(() => setLocal(null));
    }, 120);
  };
  return (
    <div class="volume">
      <button class={`btn round ${v?.muted ? "active" : ""}`} onClick={() => void action("volume.mute")} aria-label={t("w.volume.mute")} aria-pressed={!!v?.muted}>
        <Icon name={v?.muted ? "mute" : "volume"} size={26} />
      </button>
      {v?.exact ? (
        <input
          type="range"
          min={0}
          max={100}
          value={level}
          aria-label={t("w.volume")}
          onInput={(e) => set(Number((e.target as HTMLInputElement).value))}
        />
      ) : (
        <div class="row">
          <button class="btn round" onClick={() => void action("volume.down")} aria-label={t("w.volume.down")}><Icon name="vol-down" /></button>
          <button class="btn round" onClick={() => void action("volume.up")} aria-label={t("w.volume.up")}><Icon name="vol-up" /></button>
        </div>
      )}
      {v?.exact ? <span class="vol-num">{level}</span> : null}
    </div>
  );
}

// ---------- shortcuts and text ----------

function Shortcut({ w, page }: Props) {
  const [state, setState] = useState<"" | "ok" | "err" | "wait">("");
  const label = cfg(w, "label", "");
  const icon = cfg(w, "icon", "app");
  const image = cfg(w, "image", "");
  const color = cfg(w, "color", "");
  const press = async (heldMs?: number) => {
    navigator.vibrate?.(10);
    const r = await action("deck.press", { args: { page, widget: w.id }, heldMs, onWaiting: () => setState("wait") });
    setState(r.ok ? "ok" : "err");
    setTimeout(() => setState(""), 700);
    const hint = r.ok ? undefined : fixHint(r);
    if (hint) showNote(cfg(w, "label", "") || t("w.input.failed"), hint, "error");
  };
  const body = (
    <>
      {image ? <img src={image} alt="" class="sc-img" /> : <Icon name={icon} size={34} />}
      {label ? <span class="sc-label">{label}</span> : null}
    </>
  );
  const cls = `shortcut ${state}`;
  if (cfg(w, "hold", false)) return <HoldButton class={cls} label={label} ms={1500} onFire={(ms) => void press(ms)}>{body}</HoldButton>;
  return (
    <button class={cls} data-color={color ? "1" : undefined} ref={(el) => {
        if (el && color) {
          el.style.setProperty("--sc", color);
          el.style.setProperty("--sc-fg", readableOn(color));
        }
      }} onClick={() => void press()} aria-label={label || icon}>
      {body}
    </button>
  );
}

function Text({ w }: Props) {
  return <div class={`text-w ${cfg(w, "size", "normal")} ${cfg(w, "align", "center")}`}>{cfg(w, "text", "")}</div>;
}

export const WIDGETS: Record<string, (p: Props) => preact.JSX.Element> = {
  clock: Clock,
  analog_clock: AnalogClock,
  world_clock: WorldClock,
  date: DateW,
  timer: Timer,
  stopwatch: Stopwatch,
  pomodoro: Pomodoro,
  cpu: Cpu,
  ram: Ram,
  gpu: Gpu,
  disk: Disk,
  network: Network,
  ping: Ping,
  system: System,
  shortcut: Shortcut,
  media: Media,
  volume: Volume,
  mixer: Mixer,
  mic: Mic,
  audio_devices: AudioDevices,
  processes: Processes,
  text: Text,
  ...INPUT_WIDGETS,
  ...EVERYDAY_WIDGETS,
  deskbot: Deskbot,
  pet: Pet,
  obs: Obs,
  ai_sessions: AiSessions,
  ai_usage: AiUsage,
  ai_prompts: AiPrompts,
  value: ValueWidget,
  addon: AddonWidget,
  ai_limits: AiLimits,
  ...INTEGRATION_WIDGETS,
};
