// Everyday widgets (v0.4): clocks, countdowns, prayer times, timers, counters,
// notes, checklists, agenda, photo frame, and the opt-in internet widgets.
// Everything that can run on the phone does; the PC only stores shared notes
// and counters, reads the calendar and photo folders, and (if switched on)
// fetches weather, headlines and rates.

import { useEffect, useRef, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import { formatDuration, type Widget } from "../shared/layout.ts";
import {
  countdownParts, dayKey, focusStreak, groupAgenda, lastDays, aqiBand, moonPhase, nextPrayer, parseLocalDate, prayerTimes,
  PRAYER_ORDER, timeProgress, wordTime, type Asr, type AgendaEvent, type FocusHistory, type PrayerMethod,
} from "../shared/everyday.ts";
import { QUOTES, quoteIndex } from "../shared/quotes.ts";
import { action, data } from "./connection.ts";
import { beep, cfg, useNow } from "./util.ts";

type Props = { w: Widget; page: string };

/** Everything the PC keeps for these widgets, or undefined before it arrives. */
function useStore(): Record<string, unknown> | undefined {
  return data.value["ed_store"] as Record<string, unknown> | undefined;
}

function Note(props: { text: string }) {
  return <div class="empty ed-note">{props.text}</div>;
}

/** Sets a CSS width in percent without an inline style attribute (the panel's
 * content security policy only allows styles set from script). */
function Fill(props: { f: number; class?: string; label?: string; dim?: "width" | "height" }) {
  const f = Math.max(0, Math.min(1, props.f));
  return (
    <span
      class={props.class}
      role={props.label ? "img" : undefined}
      aria-label={props.label}
      ref={(el) => el?.style.setProperty(props.dim ?? "width", `${(f * 100).toFixed(1)}%`)}
    />
  );
}

// ---------- clocks ----------

function WordClock({ w }: Props) {
  const now = useNow(10_000);
  const text = wordTime(now.getHours(), now.getMinutes());
  return (
    <div class="clock word-clock" aria-label={now.toLocaleTimeString()}>
      <div class="word-time">{text}</div>
      <div class="clock-date">{now.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" })}</div>
      {cfg(w, "label", "") ? <small class="muted">{cfg(w, "label", "")}</small> : null}
    </div>
  );
}

function NightClock({ w }: Props) {
  const [seconds, setSeconds] = useState(cfg(w, "seconds", false));
  const now = useNow(seconds ? 1000 : 5000);
  const hour12 = cfg<boolean | undefined>(w, "hour12", undefined);
  const time = now.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", second: seconds ? "2-digit" : undefined, hour12 });
  return (
    <button class="night-clock" onClick={() => setSeconds(!seconds)} aria-label={t("ed.night.tap")}>
      <span class="night-time">{time}</span>
      <span class="night-date">{now.toLocaleDateString(undefined, { weekday: "long", month: "long", day: "numeric" })}</span>
    </button>
  );
}

// ---------- time ----------

function Countdown({ w }: Props) {
  const target = parseLocalDate(cfg(w, "target", ""));
  const now = useNow(1000);
  if (target === null) return <Note text={t("ed.countdown.set")} />;
  const p = countdownParts(target, now.getTime());
  const label = cfg(w, "label", "");
  const parts: [number, string][] = p.days > 0
    ? [[p.days, t("ed.countdown.days")], [p.hours, t("ed.countdown.hours")], [p.minutes, t("ed.countdown.minutes")]]
    : [[p.hours, t("ed.countdown.hours")], [p.minutes, t("ed.countdown.minutes")], [p.seconds, t("ed.countdown.seconds")]];
  return (
    <div class="countdown">
      {label ? <span class="stat-label">{label}{p.past ? ` · ${t("ed.countdown.since")}` : ""}</span> : null}
      <div class="countdown-parts">
        {parts.map(([n, u]) => (
          <span>
            <strong>{n}</strong>
            <small>{u}</small>
          </span>
        ))}
      </div>
    </div>
  );
}

function TimeProgress({ w }: Props) {
  const now = useNow(30_000);
  const p = timeProgress(now);
  const bars = cfg<string[]>(w, "bars", ["day", "week", "month", "year"]).filter((b) => b in p);
  return (
    <ul class="progress-list">
      {bars.map((b) => {
        const f = p[b as keyof typeof p];
        return (
          <li>
            <span>{t(`ed.progress.${b}`)}</span>
            <span class="bar"><Fill f={f} label={`${Math.round(f * 100)}%`} /></span>
            <strong>{Math.round(f * 100)}%</strong>
          </li>
        );
      })}
    </ul>
  );
}

function PrayerTimes({ w }: Props) {
  const now = useNow(1000);
  const lat = Number(cfg(w, "lat", 0));
  const lon = Number(cfg(w, "lon", 0));
  if (!lat && !lon) return <Note text={t("ed.prayer.set")} />;
  const method = cfg<PrayerMethod>(w, "method", "mwl");
  const asr = cfg<Asr>(w, "asr", "standard");
  const hour12 = cfg<boolean | undefined>(w, "hour12", undefined);
  const tz = -now.getTimezoneOffset() / 60;
  const day = prayerTimes({ y: now.getFullYear(), m: now.getMonth() + 1, d: now.getDate() }, lat, lon, tz, method, asr);
  const next = nextPrayer(now, lat, lon, method, asr);
  const fmt = (d: Date | null) => (d ? d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", hour12 }) : "--:--");
  return (
    <div class="prayer">
      <ul>
        {PRAYER_ORDER.map((n) => (
          <li class={next?.name === n && next.at.getDate() === now.getDate() ? "next" : ""}>
            <span>{t(`ed.prayer.${n}`)}</span>
            <strong>{fmt(day[n])}</strong>
          </li>
        ))}
      </ul>
      {next ? (
        <small class="muted">
          {t("ed.prayer.next", { name: t(`ed.prayer.${next.name}`), time: formatDuration((next.at.getTime() - now.getTime()) / 1000) })}
        </small>
      ) : null}
      <small class="muted tiny">{t("ed.prayer.note")}</small>
    </div>
  );
}

// ---------- timers and counters ----------

function QuickTimer({ w }: Props) {
  const presets = cfg<number[]>(w, "presets", [1, 5, 10, 15, 30]).filter((n) => n > 0 && n <= 600).slice(0, 6);
  const [endAt, setEndAt] = useState<number | null>(null);
  useNow(250);
  const left = endAt ? Math.max(0, (endAt - Date.now()) / 1000) : 0;
  useEffect(() => {
    if (endAt && left <= 0) {
      setEndAt(null);
      beep();
    }
  }, [endAt, left <= 0]);
  if (endAt) {
    return (
      <div class="timer">
        <div class="timer-time">{formatDuration(left)}</div>
        <button class="btn sm" onClick={() => setEndAt(null)}>{t("ed.quick.cancel")}</button>
      </div>
    );
  }
  return (
    <div class="quick-timer">
      {presets.map((m) => (
        <button class="btn" onClick={() => setEndAt(Date.now() + m * 60_000)}>{t("ed.quick.minutes", { n: m })}</button>
      ))}
    </div>
  );
}

function Counter({ w, page }: Props) {
  const key = `count.${page}.${w.id}`;
  const store = useStore();
  const n = Number(store?.[key] ?? 0);
  const step = Math.max(1, Number(cfg(w, "step", 1)) || 1);
  const goal = Number(cfg(w, "goal", 0)) || 0;
  const add = (by: number) => void action("store.add", { args: { key, by } });
  return (
    <div class="counter">
      {cfg(w, "label", "") ? <span class="stat-label">{cfg(w, "label", "")}</span> : null}
      <div class="counter-n" aria-live="polite">{n}</div>
      {goal ? <small class="muted">{t("ed.counter.goal", { n: goal })}</small> : null}
      {goal ? <span class="bar"><Fill f={n / goal} /></span> : null}
      <div class="row">
        <button class="btn round" aria-label={t("ed.counter.minus")} onClick={() => add(-step)}>−</button>
        <button class="btn round primary" aria-label={t("ed.counter.plus")} onClick={() => add(step)}>+</button>
        <button class="btn sm" disabled={n === 0} onClick={() => add(-n)}>{t("ed.counter.reset")}</button>
      </div>
    </div>
  );
}

const BREATHING: Record<string, [number, number, number, number]> = {
  // seconds: in, hold, out, hold
  box: [4, 4, 4, 4],
  "478": [4, 7, 8, 0],
  calm: [5, 0, 5, 0],
};

function Breathing({ w }: Props) {
  const [on, setOn] = useState(false);
  const [phase, setPhase] = useState(0);
  const pattern = BREATHING[cfg(w, "pattern", "calm")] ?? BREATHING.calm;
  const ring = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!on) return;
    let i = 0;
    let timer = 0;
    const step = () => {
      while (pattern[i % 4] === 0) i++;
      const p = i % 4;
      setPhase(p);
      const el = ring.current;
      if (el) {
        el.style.setProperty("--dur", `${pattern[p]}s`);
        el.style.setProperty("--scale", p === 0 || p === 1 ? "1" : "0.55");
      }
      timer = window.setTimeout(() => {
        i++;
        step();
      }, pattern[p] * 1000);
    };
    step();
    return () => window.clearTimeout(timer);
  }, [on, pattern.join()]);
  const word = phase === 0 ? t("ed.breathing.in") : phase === 2 ? t("ed.breathing.out") : t("ed.breathing.hold");
  return (
    <div class="breathing">
      <div class="breath-ring" ref={ring} aria-hidden="true" />
      <div class="breath-word" aria-live="polite">{on ? word : ""}</div>
      <button class="btn sm" onClick={() => setOn(!on)}>{on ? t("ed.breathing.stop") : t("ed.breathing.start")}</button>
    </div>
  );
}

function Quotes({ w }: Props) {
  const every = Math.max(10, Number(cfg(w, "interval_s", 60)) || 60);
  const now = useNow(5000);
  const [bump, setBump] = useState(0);
  const q = QUOTES[(quoteIndex(now.getTime(), every) + bump) % QUOTES.length];
  return (
    <button class="quote" onClick={() => setBump(bump + 1)}>
      <span>{q}</span>
    </button>
  );
}

// ---------- pomodoro history ----------

const POMO_KEY = "dockmo.pomodoro.history";

/** Focus sessions per day. The PC keeps them so every phone agrees; the
 * phone keeps a copy for when the PC is not reachable. */
export function useFocusHistory(): { history: FocusHistory; add: () => void } {
  const store = useStore();
  const history: FocusHistory = {};
  try {
    Object.assign(history, JSON.parse(localStorage.getItem(POMO_KEY) || "{}"));
  } catch {
    /* damaged copy */
  }
  if (store) {
    for (const [k, v] of Object.entries(store)) if (k.startsWith("focus.")) history[k.slice(6)] = Number(v) || 0;
  }
  const add = () => {
    const key = dayKey(new Date());
    try {
      const h = JSON.parse(localStorage.getItem(POMO_KEY) || "{}") as FocusHistory;
      h[key] = (h[key] ?? 0) + 1;
      localStorage.setItem(POMO_KEY, JSON.stringify(h));
    } catch {
      /* storage full */
    }
    void action("store.add", { args: { key: `focus.${key}`, by: 1 } });
  };
  return { history, add };
}

export function FocusWeek(props: { history: FocusHistory }) {
  const now = new Date();
  const days = lastDays(props.history, now, 7);
  const max = Math.max(1, ...days.map((d) => d.n));
  const streak = focusStreak(props.history, now);
  return (
    <div class="focus-week" role="img" aria-label={t("ed.pomo.week")}>
      <div class="focus-bars">
        {days.map((d) => (
          <span class="focus-bar" title={`${d.key}: ${d.n}`}>
            <Fill f={d.n / max} class="focus-fill" dim="height" />
          </span>
        ))}
      </div>
      {streak > 1 ? <small class="muted">{t("ed.pomo.streak", { n: streak })}</small> : null}
    </div>
  );
}

// ---------- notes and checklists ----------

function Notes({ w, page }: Props) {
  const key = `notes.${page}.${w.id}`;
  const store = useStore();
  const saved = typeof store?.[key] === "string" ? (store[key] as string) : "";
  const [draft, setDraft] = useState<string | null>(null);
  if (draft !== null) {
    return (
      <div class="notes editing">
        <textarea
          aria-label={t("ed.notes.label")}
          maxLength={8000}
          value={draft}
          onInput={(e) => setDraft((e.target as HTMLTextAreaElement).value)}
        />
        <div class="row">
          <button
            class="btn sm primary"
            onClick={async () => {
              const r = await action("store.set", { args: { key, value: draft.trim() ? draft : null } });
              if (r.ok) setDraft(null);
            }}
          >
            {t("ed.notes.save")}
          </button>
          <button class="btn sm" onClick={() => setDraft(null)}>{t("ed.notes.cancel")}</button>
        </div>
      </div>
    );
  }
  return (
    <div class="notes">
      {cfg(w, "label", "") ? <span class="stat-label">{cfg(w, "label", "")}</span> : null}
      <div class="notes-text">{saved || <span class="muted">{t("ed.notes.empty")}</span>}</div>
      <button class="btn sm" onClick={() => setDraft(saved)}>{t("ed.notes.edit")}</button>
    </div>
  );
}

interface Item {
  id: string;
  t: string;
  d: boolean;
}

function Checklist({ w, page }: Props) {
  const key = `list.${page}.${w.id}`;
  const store = useStore();
  const raw = store?.[key];
  const items: Item[] = Array.isArray(raw) ? (raw as Item[]).filter((i) => i && typeof i.t === "string") : [];
  const [text, setText] = useState("");
  const save = (next: Item[]) => void action("store.set", { args: { key, value: next.length ? next : null } });
  const add = () => {
    const v = text.trim().slice(0, 200);
    if (!v || items.length >= 100) return;
    setText("");
    save([...items, { id: Math.random().toString(36).slice(2, 8), t: v, d: false }]);
  };
  return (
    <div class="checklist">
      {cfg(w, "label", "") ? <span class="stat-label">{cfg(w, "label", "")}</span> : null}
      <ul>
        {items.length === 0 ? <li class="muted">{t("ed.list.empty")}</li> : null}
        {items.map((i) => (
          <li class={i.d ? "done" : ""}>
            <label>
              <input type="checkbox" checked={i.d} onChange={() => save(items.map((x) => (x.id === i.id ? { ...x, d: !x.d } : x)))} />
              <span>{i.t}</span>
            </label>
          </li>
        ))}
      </ul>
      <div class="row">
        <input
          class="list-input"
          type="text"
          maxLength={200}
          placeholder={t("ed.list.add")}
          aria-label={t("ed.list.add")}
          value={text}
          onInput={(e) => setText((e.target as HTMLInputElement).value)}
          onKeyDown={(e) => e.key === "Enter" && add()}
        />
        <button class="btn sm primary" onClick={add}>{t("ed.list.addButton")}</button>
        {items.some((i) => i.d) ? <button class="btn sm" onClick={() => save(items.filter((i) => !i.d))}>{t("ed.list.clear")}</button> : null}
      </div>
    </div>
  );
}

// ---------- photo frame ----------

function b64ToUrl(b64: string, mime: string): string {
  const bin = atob(b64);
  const bytes = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
  return URL.createObjectURL(new Blob([bytes], { type: mime }));
}

function PhotoFrame({ w }: Props) {
  const info = data.value["ed_photos"] as { configured: boolean; count: number } | undefined;
  const every = Math.max(5, Number(cfg(w, "interval_s", 30)) || 30);
  const [i, setI] = useState(0);
  const [url, setUrl] = useState("");
  const count = info?.count ?? 0;
  useEffect(() => {
    if (count < 2) return;
    const id = setInterval(() => setI((x) => x + 1), every * 1000);
    return () => clearInterval(id);
  }, [count, every]);
  useEffect(() => {
    if (!count) return;
    let dead = false;
    let made = "";
    void action("photo.get", { args: { i: i % count } }).then((r) => {
      const d = r.data as { mime: string; b64: string } | undefined;
      if (dead || !r.ok || !d) return;
      made = b64ToUrl(d.b64, d.mime);
      setUrl((old) => {
        if (old) URL.revokeObjectURL(old);
        return made;
      });
    });
    return () => {
      dead = true;
    };
  }, [i, count]);
  useEffect(() => () => url && URL.revokeObjectURL(url), []);
  if (!info) return <Note text={t("ed.loading")} />;
  if (!count) return <Note text={t("ed.photo.none")} />;
  return url ? <img class={`photo ${cfg(w, "fit", "cover")}`} src={url} alt={t("ed.photo.alt", { n: (i % count) + 1 })} /> : <Note text={t("ed.loading")} />;
}

// ---------- agenda ----------

function Agenda({ w }: Props) {
  const d = data.value["ed_agenda"] as { configured: boolean; events: AgendaEvent[]; error?: string } | undefined;
  const now = useNow(60_000);
  if (!d) return <Note text={t("ed.loading")} />;
  if (!d.configured || d.error) return <Note text={t("ed.agenda.setup")} />;
  const days = groupAgenda(d.events, now, Math.max(1, Number(cfg(w, "days", 7)) || 7), Math.max(1, Number(cfg(w, "max", 8)) || 8));
  if (!days.length) return <Note text={t("ed.agenda.none")} />;
  const today = new Date(now.getFullYear(), now.getMonth(), now.getDate()).getTime();
  const dayName = (ms: number) =>
    ms === today ? t("ed.agenda.today") : ms === today + 86_400_000 ? t("ed.agenda.tomorrow") : new Date(ms).toLocaleDateString(undefined, { weekday: "long", month: "short", day: "numeric" });
  return (
    <div class="agenda">
      {days.map((g) => (
        <section>
          <h3>{dayName(g.day)}</h3>
          <ul>
            {g.events.map((e) => (
              <li>
                <span class="agenda-time">
                  {e.allDay ? t("ed.agenda.allDay") : new Date(e.ms).toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit" })}
                </span>
                <span class="agenda-title">{e.title}{e.location ? <small class="muted"> · {e.location}</small> : null}</span>
              </li>
            ))}
          </ul>
        </section>
      ))}
    </div>
  );
}

// ---------- sun and moon (computed on the phone) ----------

function MoonDisc(props: { age: number; lit: number }) {
  // Terminator: a half-disc plus an ellipse whose width follows the phase.
  const waxing = props.age < 29.530588853 / 2;
  const k = 1 - 2 * props.lit; // 1 new .. -1 full
  const rx = Math.abs(k) * 22;
  const path = `M 25 3 A 22 22 0 0 ${waxing ? 1 : 0} 25 47 A ${rx.toFixed(2)} 22 0 0 ${(waxing ? k > 0 : k < 0) ? 0 : 1} 25 3 Z`;
  return (
    <svg class="moon" viewBox="0 0 50 50" aria-hidden="true">
      <circle cx="25" cy="25" r="22" class="moon-dark" />
      <path d={path} class="moon-lit" />
    </svg>
  );
}

function SunMoon({ w }: Props) {
  const now = useNow(60_000);
  const lat = Number(cfg(w, "lat", 0));
  const lon = Number(cfg(w, "lon", 0));
  const hour12 = cfg<boolean | undefined>(w, "hour12", undefined);
  const m = moonPhase(now);
  const fmt = (d: Date | null) => (d ? d.toLocaleTimeString(undefined, { hour: "2-digit", minute: "2-digit", hour12 }) : "--:--");
  const located = !!(lat || lon);
  const p = located
    ? prayerTimes({ y: now.getFullYear(), m: now.getMonth() + 1, d: now.getDate() }, lat, lon, -now.getTimezoneOffset() / 60)
    : null;
  const len = p?.sunrise && p.maghrib ? (p.maghrib.getTime() - p.sunrise.getTime()) / 1000 : null;
  return (
    <div class="sunmoon">
      <div class="sun-times">
        {located ? (
          <ul>
            <li><span>{t("ed.sun.rise")}</span><strong>{fmt(p!.sunrise)}</strong></li>
            <li><span>{t("ed.sun.set")}</span><strong>{fmt(p!.maghrib)}</strong></li>
            {len ? <li><span>{t("ed.sun.length")}</span><strong>{formatDuration(len).replace(/:\d\d$/, "")}</strong></li> : null}
          </ul>
        ) : (
          <Note text={t("ed.prayer.set")} />
        )}
      </div>
      <div class="moon-box">
        <MoonDisc age={m.age} lit={m.lit} />
        <span>{t(`ed.moon.${m.name}`)}</span>
        <small class="muted">{t("ed.moon.lit", { n: Math.round(m.lit * 100) })}</small>
      </div>
    </div>
  );
}

// ---------- internet widgets (off until switched on at the PC) ----------

function Online(props: { topic: string; children: (v: Record<string, any>) => preact.JSX.Element }) {
  const v = data.value[props.topic] as Record<string, any> | undefined;
  if (!v) return <Note text={t("ed.loading")} />;
  if (v.off) return <Note text={t("ed.off")} />;
  if (v.error && !v.temp && !v.items && !v.rates) return <Note text={t("ed.unreachable")} />;
  return props.children(v);
}

function Air(_: Props) {
  return (
    <Online topic="ed_air">
      {(v) => {
        const band = aqiBand(v.us_aqi);
        return (
          <div class="weather air">
            <div class="weather-now">
              <strong>{Math.round(v.us_aqi)}</strong>
              <span class={`aqi aqi-${band}`}>{t(`ed.air.band${band}`)}</span>
            </div>
            <small class="muted">
              {v.pm2_5 != null ? `PM2.5 ${v.pm2_5.toFixed(1)}` : ""}
              {v.pm10 != null ? ` · PM10 ${v.pm10.toFixed(1)}` : ""}
              {v.ozone != null ? ` · O₃ ${Math.round(v.ozone)}` : ""}
            </small>
            <small class="muted tiny">{t("ed.air.unit")}</small>
          </div>
        );
      }}
    </Online>
  );
}

function Radio({ w, page }: Props) {
  const key = `dockmo.radio.${page}.${w.id}`;
  const [sel, setSel] = useState(() => Number(localStorage.getItem(key) ?? 0) || 0);
  const [playing, setPlaying] = useState(false);
  const [failed, setFailed] = useState(false);
  const audio = useRef<HTMLAudioElement>(null);
  const stop = () => {
    const a = audio.current;
    if (a) {
      a.pause();
      // Dropping the source closes the stream on the PC.
      a.removeAttribute("src");
      a.load();
    }
    setPlaying(false);
  };
  useEffect(() => stop, []);
  return (
    <Online topic="ed_radio">
      {(v) => {
        const list = (v.stations as { name: string }[]) ?? [];
        if (!list.length) return <Note text={t("ed.radio.none")} />;
        const i = Math.min(sel, list.length - 1);
        const play = () => {
          const a = audio.current;
          if (!a) return;
          setFailed(false);
          a.src = `/radio/${i}`;
          a.play().then(() => setPlaying(true), () => (setFailed(true), stop()));
        };
        return (
          <div class="radio">
            <select
              aria-label={t("ed.radio.station")}
              value={i}
              onChange={(e) => {
                const n = Number((e.target as HTMLSelectElement).value);
                setSel(n);
                localStorage.setItem(key, String(n));
                if (playing) stop();
              }}
            >
              {list.map((s, n) => <option value={n}>{s.name}</option>)}
            </select>
            <button class="btn sm primary" onClick={playing ? stop : play}>{playing ? t("ed.radio.stop") : t("ed.radio.play")}</button>
            {failed ? <small class="bad" role="alert">{t("ed.radio.failed")}</small> : null}
            <audio ref={audio} preload="none" onError={() => audio.current?.getAttribute("src") && (setFailed(true), stop())} />
          </div>
        );
      }}
    </Online>
  );
}

function Weather(_: Props) {
  return (
    <Online topic="ed_weather">
      {(v) => {
        const u = `°${v.unit}`;
        const name = (c: number) => t(`ed.wmo.${c}`) === `ed.wmo.${c}` ? t("ed.wmo.unknown") : t(`ed.wmo.${c}`);
        return (
          <div class="weather">
            <div class="weather-now">
              <strong>{Math.round(v.temp)}{u}</strong>
              <span>{name(v.code)}</span>
            </div>
            <small class="muted">
              {v.feels != null ? t("ed.weather.feels", { t: `${Math.round(v.feels)}${u}` }) : ""}
              {v.wind != null ? ` · ${t("ed.weather.wind", { n: Math.round(v.wind) })}` : ""}
              {v.humidity != null ? ` · ${t("ed.weather.humidity", { n: Math.round(v.humidity) })}` : ""}
            </small>
            <ul class="weather-days">
              {(v.days as { date: string; code: number; max: number; min: number }[]).slice(1, 5).map((d) => (
                <li>
                  <span>{new Date(`${d.date}T12:00`).toLocaleDateString(undefined, { weekday: "short" })}</span>
                  <span class="muted">{name(d.code)}</span>
                  <strong>{Math.round(d.max)}° / {Math.round(d.min)}°</strong>
                </li>
              ))}
            </ul>
          </div>
        );
      }}
    </Online>
  );
}

function News({ w }: Props) {
  const max = Math.max(1, Math.min(12, Number(cfg(w, "max", 6)) || 6));
  return (
    <Online topic="ed_news">
      {(v) => (
        <ul class="news">
          {(v.items as { title: string; points: number }[]).slice(0, max).map((i) => (
            <li>
              <span>{i.title}</span>
              <small class="muted">{t("ed.news.points", { n: i.points })}</small>
            </li>
          ))}
        </ul>
      )}
    </Online>
  );
}

function Rates(_: Props) {
  return (
    <Online topic="ed_rates">
      {(v) => (
        <div class="rates">
          <span class="stat-label">{t("ed.rates.base", { base: v.base })}</span>
          <ul>
            {(v.rates as { code: string; rate: number }[]).map((r) => (
              <li>
                <span>{r.code}</span>
                <strong>{r.rate.toLocaleString(undefined, { maximumFractionDigits: r.rate < 10 ? 4 : 2 })}</strong>
              </li>
            ))}
          </ul>
          <small class="muted tiny">{v.date}</small>
        </div>
      )}
    </Online>
  );
}

export const EVERYDAY_WIDGETS: Record<string, (p: Props) => preact.JSX.Element> = {
  word_clock: WordClock,
  night_clock: NightClock,
  countdown: Countdown,
  time_progress: TimeProgress,
  prayer_times: PrayerTimes,
  quick_timer: QuickTimer,
  counter: Counter,
  breathing: Breathing,
  quotes: Quotes,
  notes: Notes,
  checklist: Checklist,
  photo_frame: PhotoFrame,
  agenda: Agenda,
  sun_moon: SunMoon,
  radio: Radio,
  air_quality: Air,
  weather: Weather,
  news: News,
  rates: Rates,
};
