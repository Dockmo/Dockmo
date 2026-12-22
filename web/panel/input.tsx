// Trackpad, keyboard, numpad and dictation widgets (v0.2).
//
// The first touch asks the PC (input.check / dictation.check). Once allowed,
// moves and keys are streamed with req 0: no reply unless something fails.

import { useEffect, useRef, useState } from "preact/hooks";
import type { ComponentChildren } from "preact";
import { t } from "../shared/i18n.ts";
import type { Widget } from "../shared/layout.ts";
import { action, conn, fire, fireError } from "./connection.ts";

type Props = { w: Widget; page: string };
const cfg = <T,>(w: Widget, k: string, d: T): T => (w.config[k] as T) ?? d;

type Gate = "idle" | "asking" | "waiting" | "ready" | "denied" | "error";

/** Asks the PC once per connection; ready means events can be streamed. */
function useGate(check: "input.check" | "dictation.check") {
  const [gate, setGate] = useState<Gate>("idle");
  const [note, setNote] = useState<string | null>(null);
  const connected = conn.value.kind === "connected";
  // A new connection needs a new "allow once".
  useEffect(() => {
    if (!connected) setGate("idle");
  }, [connected]);
  const ensure = async (): Promise<boolean> => {
    if (gate === "ready") return true;
    if (gate === "asking" || gate === "waiting") return false;
    setGate("asking");
    const r = await action(check, { onWaiting: () => setGate("waiting") });
    if (r.ok) {
      setNote(((r.data as { note?: string | null }) ?? {}).note ?? null);
      setGate("ready");
      return true;
    }
    setGate(r.error === "denied" || r.error === "not_allowed" ? "denied" : "error");
    return false;
  };
  return { gate, note, ensure, ready: gate === "ready" };
}

function GateBanner(props: { gate: Gate; note: string | null }) {
  const err = fireError.value;
  const recent = err && Date.now() - err.at < 4000 ? err : null;
  let text = "";
  if (props.gate === "waiting" || props.gate === "asking") text = t("w.input.waiting");
  else if (props.gate === "denied") text = t("w.input.denied");
  else if (props.gate === "error") text = t("w.input.error");
  else if (recent) text = recent.detail?.includes("ermission") ? t("w.input.macPermission") : t("w.input.failed");
  else if (props.note === "wayland") text = t("w.input.wayland");
  else if (props.note === "no_display") text = t("w.input.noDisplay");
  return text ? <div class={`input-note ${props.gate === "denied" || recent ? "bad" : ""}`} role="status">{text}</div> : null;
}

// ---------- trackpad ----------

const TAP_MS = 220;
const TAP_SLOP = 10;
const DRAG_GAP_MS = 300;
const SCROLL_STEP_PX = 24;

function Trackpad({ w }: Props) {
  const { gate, note, ensure, ready } = useGate("input.check");
  const speed = Math.min(3, Math.max(0.5, Number(cfg(w, "speed", 1)) || 1));
  const natural = cfg(w, "natural_scroll", false);
  const showButtons = cfg(w, "buttons", true);
  const pts = useRef(new Map<number, { x: number; y: number; sx: number; sy: number; t: number }>());
  const acc = useRef({ dx: 0, dy: 0, sx: 0, sy: 0, raf: 0 });
  const gesture = useRef({ maxTouches: 0, moved: false, start: 0, lastTapEnd: 0, dragging: false });
  const [dragging, setDragging] = useState(false);

  const flush = () => {
    const a = acc.current;
    a.raf = 0;
    const dx = Math.trunc(a.dx);
    const dy = Math.trunc(a.dy);
    if (dx || dy) {
      fire("input.move", { dx, dy });
      a.dx -= dx;
      a.dy -= dy;
    }
    const sy = Math.trunc(a.sy / SCROLL_STEP_PX);
    const sx = Math.trunc(a.sx / SCROLL_STEP_PX);
    if (sx || sy) {
      fire("input.scroll", { dx: sx, dy: sy });
      a.sx -= sx * SCROLL_STEP_PX;
      a.sy -= sy * SCROLL_STEP_PX;
    }
  };
  const later = () => {
    if (!acc.current.raf) acc.current.raf = requestAnimationFrame(flush);
  };
  const setDrag = (on: boolean) => {
    gesture.current.dragging = on;
    setDragging(on);
    fire("input.button", { button: "left", down: on });
  };

  const down = (e: PointerEvent) => {
    e.preventDefault();
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    if (!ready) {
      void ensure();
      return;
    }
    const now = Date.now();
    const g = gesture.current;
    if (pts.current.size === 0) {
      g.maxTouches = 0;
      g.moved = false;
      g.start = now;
      // Tap, then touch again quickly: drag.
      if (now - g.lastTapEnd < DRAG_GAP_MS) setDrag(true);
    }
    pts.current.set(e.pointerId, { x: e.clientX, y: e.clientY, sx: e.clientX, sy: e.clientY, t: now });
    g.maxTouches = Math.max(g.maxTouches, pts.current.size);
  };
  const move = (e: PointerEvent) => {
    const p = pts.current.get(e.pointerId);
    if (!p || !ready) return;
    const dx = e.clientX - p.x;
    const dy = e.clientY - p.y;
    p.x = e.clientX;
    p.y = e.clientY;
    if (Math.hypot(p.x - p.sx, p.y - p.sy) > TAP_SLOP) gesture.current.moved = true;
    const a = acc.current;
    if (pts.current.size >= 2) {
      // Two fingers: scroll. Use only the first pointer to avoid doubling.
      if (e.pointerId !== pts.current.keys().next().value) return;
      const sign = natural ? -1 : 1;
      a.sx += -dx * sign;
      a.sy += -dy * sign;
    } else {
      // Gentle acceleration: faster swipes travel further.
      const v = Math.hypot(dx, dy);
      const gain = speed * (1 + Math.min(v, 40) / 25);
      a.dx += dx * gain;
      a.dy += dy * gain;
    }
    later();
  };
  const up = (e: PointerEvent) => {
    if (!pts.current.delete(e.pointerId) || pts.current.size > 0) return;
    const g = gesture.current;
    const now = Date.now();
    const tap = !g.moved && now - g.start < TAP_MS;
    if (g.dragging) {
      setDrag(false);
      g.lastTapEnd = 0;
      return;
    }
    if (tap) {
      navigator.vibrate?.(5);
      if (g.maxTouches >= 2) {
        fire("input.click", { button: "right" });
        g.lastTapEnd = 0;
      } else {
        fire("input.click", { button: "left" });
        g.lastTapEnd = now;
      }
    }
  };

  const hold = (button: "left" | "right") => ({
    onPointerDown: (e: PointerEvent) => {
      e.preventDefault();
      (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
      if (!ready) return void ensure();
      fire("input.button", { button, down: true });
    },
    onPointerUp: () => ready && fire("input.button", { button, down: false }),
    onPointerCancel: () => ready && fire("input.button", { button, down: false }),
  });

  return (
    <div class="trackpad-w">
      <div
        class={`trackpad ${ready ? "" : "locked"} ${dragging ? "dragging" : ""}`}
        onPointerDown={down}
        onPointerMove={move}
        onPointerUp={up}
        onPointerCancel={up}
        onContextMenu={(e) => e.preventDefault()}
        role="application"
        aria-label={t("w.trackpad")}
      >
        {ready ? <span class="hint">{dragging ? t("w.trackpad.dragging") : t("w.trackpad.hint")}</span> : <span class="hint">{t("w.input.tapToStart")}</span>}
      </div>
      <GateBanner gate={gate} note={note} />
      {showButtons ? (
        <div class="tp-buttons">
          <button class="btn" {...hold("left")} aria-label={t("w.trackpad.left")}>{t("w.trackpad.left")}</button>
          <button class="btn" {...hold("right")} aria-label={t("w.trackpad.right")}>{t("w.trackpad.right")}</button>
        </div>
      ) : null}
    </div>
  );
}

// ---------- keyboard ----------

// "cmd" is the Windows key on Windows and Command on a Mac (the PC decides).
const MODS = ["ctrl", "alt", "shift", "cmd"] as const;
type Mod = (typeof MODS)[number];

const SPECIAL: [string, string][] = [
  ["esc", "Esc"], ["tab", "Tab"], ["up", "↑"], ["down", "↓"], ["left", "←"], ["right", "→"],
  ["home", "Home"], ["end", "End"], ["pageup", "PgUp"], ["pagedown", "PgDn"], ["delete", "Del"], ["backspace", "⌫"], ["enter", "⏎"],
];
const FKEYS = Array.from({ length: 12 }, (_, i) => `f${i + 1}`);

function Key(props: { label: ComponentChildren; on?: boolean; onPress: () => void; wide?: boolean; aria?: string }) {
  return (
    <button
      class={`key ${props.on ? "on" : ""} ${props.wide ? "wide" : ""}`}
      aria-pressed={props.on}
      aria-label={props.aria}
      onPointerDown={(e) => {
        e.preventDefault(); // keep the text field focused
        props.onPress();
      }}
    >
      {props.label}
    </button>
  );
}

function Keyboard(_: Props) {
  const { gate, note, ensure, ready } = useGate("input.check");
  const [mods, setMods] = useState<Set<Mod>>(new Set());
  const [fn, setFn] = useState(false);
  const field = useRef<HTMLInputElement>(null);

  const send = async (key: string) => {
    if (!(await ensure())) return;
    const combo = [...mods, key].join("+");
    fire("input.key", { combo });
    navigator.vibrate?.(5);
    if (mods.size) setMods(new Set());
  };
  const toggle = (m: Mod) => {
    const n = new Set(mods);
    n.has(m) ? n.delete(m) : n.add(m);
    setMods(n);
  };
  const onInput = async (e: InputEvent) => {
    const el = e.currentTarget as HTMLInputElement;
    const text = e.data ?? el.value;
    el.value = "";
    if (!(await ensure())) return;
    if (e.inputType === "deleteContentBackward") return void send("backspace");
    if (e.inputType === "insertLineBreak") return void send("enter");
    if (!text) return;
    // With a modifier on, a single typed letter becomes a combo (Ctrl+C).
    if (mods.size && [...text].length === 1) return void send(text.toLowerCase());
    fire("input.text", { text });
  };
  const onKeyDown = (e: KeyboardEvent) => {
    // Android often reports Backspace/Enter only as keydown on an empty field.
    if (e.key === "Backspace") {
      e.preventDefault();
      void send("backspace");
    } else if (e.key === "Enter") {
      e.preventDefault();
      void send("enter");
    }
  };
  const modLabel = (m: Mod) => ({ ctrl: "Ctrl", alt: "Alt/⌥", shift: "Shift", cmd: "Win/⌘" })[m];

  return (
    <div class="keyboard-w">
      <input
        ref={field}
        class="type-field"
        type="text"
        autocomplete="off"
        autocapitalize="off"
        spellcheck={false}
        enterkeyhint="send"
        placeholder={ready ? t("w.keyboard.placeholder") : t("w.input.tapToStart")}
        onFocus={() => void ensure()}
        onInput={(e) => void onInput(e as unknown as InputEvent)}
        onKeyDown={onKeyDown}
        aria-label={t("w.keyboard")}
      />
      <GateBanner gate={gate} note={note} />
      <div class="keys">
        {MODS.map((m) => <Key label={modLabel(m)} on={mods.has(m)} onPress={() => toggle(m)} aria={m} />)}
        <Key label="Fn" on={fn} onPress={() => setFn(!fn)} />
      </div>
      <div class="keys">
        {(fn ? FKEYS.map((k) => [k, k.toUpperCase()] as [string, string]) : SPECIAL).map(([k, l]) => (
          <Key label={l} onPress={() => void send(k)} aria={k} />
        ))}
      </div>
    </div>
  );
}

// ---------- numpad ----------

const PAD: [string, string][] = [
  ["numdiv", "/"], ["nummul", "*"], ["numsub", "−"], ["backspace", "⌫"],
  ["num7", "7"], ["num8", "8"], ["num9", "9"], ["numadd", "+"],
  ["num4", "4"], ["num5", "5"], ["num6", "6"], ["tab", "Tab"],
  ["num1", "1"], ["num2", "2"], ["num3", "3"], ["enter", "⏎"],
  ["num0", "0"], ["numdot", "."], ["esc", "Esc"], ["delete", "Del"],
];

function Numpad({ w }: Props) {
  const { gate, note, ensure } = useGate("input.check");
  const press = async (k: string) => {
    if (!(await ensure())) return;
    fire("input.key", { combo: k });
    navigator.vibrate?.(5);
  };
  const label = cfg(w, "label", "");
  return (
    <div class="numpad-w">
      {label ? <span class="muted small">{label}</span> : null}
      <div class="numpad">
        {PAD.map(([k, l]) => (
          <button class="key" onPointerDown={(e) => { e.preventDefault(); void press(k); }} aria-label={k}>{l}</button>
        ))}
      </div>
      <GateBanner gate={gate} note={note} />
    </div>
  );
}

// ---------- dictation ----------

const SPEECH_KEY = "dockmo.webSpeech";
type SR = {
  lang: string; continuous: boolean; interimResults: boolean;
  onresult: ((e: { resultIndex: number; results: ArrayLike<{ isFinal: boolean; 0: { transcript: string } }> }) => void) | null;
  onend: (() => void) | null; onerror: ((e: { error: string }) => void) | null;
  start(): void; stop(): void;
};
const SpeechRec = (globalThis as unknown as { SpeechRecognition?: new () => SR; webkitSpeechRecognition?: new () => SR })
  .SpeechRecognition ?? (globalThis as unknown as { webkitSpeechRecognition?: new () => SR }).webkitSpeechRecognition;

function Dictation({ w }: Props) {
  const { gate, note, ensure } = useGate("dictation.check");
  const [text, setText] = useState("");
  const [sent, setSent] = useState(false);
  const [speechOn, setSpeechOn] = useState(() => localStorage.getItem(SPEECH_KEY) === "1");
  const [askSpeech, setAskSpeech] = useState(false);
  const [listening, setListening] = useState(false);
  const rec = useRef<SR | null>(null);

  const sendText = async (s: string) => {
    if (!s || !(await ensure())) return false;
    const r = await action("dictation.text", { args: { text: s } });
    return r.ok;
  };
  const send = async () => {
    if (await sendText(text)) {
      setText("");
      setSent(true);
      setTimeout(() => setSent(false), 800);
    }
  };
  const key = async (k: string) => {
    if (await ensure()) void action("dictation.key", { args: { key: k } });
  };
  const startSpeech = async () => {
    if (!SpeechRec || !(await ensure())) return;
    if (listening) return rec.current?.stop();
    const r = new SpeechRec();
    r.lang = navigator.language || "en-US";
    r.continuous = true;
    r.interimResults = false;
    r.onresult = (e) => {
      for (let i = e.resultIndex; i < e.results.length; i++) {
        const res = e.results[i];
        if (res.isFinal) void sendText(res[0].transcript.trim() + " ");
      }
    };
    r.onend = () => setListening(false);
    r.onerror = () => setListening(false);
    rec.current = r;
    r.start();
    setListening(true);
  };
  useEffect(() => () => rec.current?.stop(), []);
  const label = cfg(w, "label", "");

  return (
    <div class="dictation-w">
      <textarea
        class="dict-field"
        value={text}
        placeholder={label || t("w.dictation.placeholder")}
        onFocus={() => void ensure()}
        onInput={(e) => setText((e.target as HTMLTextAreaElement).value)}
        aria-label={t("w.dictation")}
      />
      <GateBanner gate={gate} note={note} />
      <div class="row">
        <button class={`btn primary sm ${sent ? "ok" : ""}`} onClick={() => void send()} disabled={!text}>
          {sent ? t("w.dictation.sent") : t("w.dictation.send")}
        </button>
        <button class="btn sm" onClick={() => void key("backspace")} aria-label={t("w.dictation.backspace")}>⌫</button>
        <button class="btn sm" onClick={() => void key("enter")} aria-label={t("w.dictation.enter")}>⏎</button>
        {SpeechRec ? (
          speechOn ? (
            <button class={`btn sm ${listening ? "active" : ""}`} onClick={() => void startSpeech()} aria-pressed={listening}>
              {listening ? t("w.dictation.stop") : t("w.dictation.listen")}
            </button>
          ) : (
            <button class="btn sm link" onClick={() => setAskSpeech(true)}>{t("w.dictation.enableSpeech")}</button>
          )
        ) : null}
      </div>
      {askSpeech ? (
        <div class="disclose" role="dialog" aria-label={t("w.dictation.speechTitle")}>
          <strong>{t("w.dictation.speechTitle")}</strong>
          <p class="small">{t("w.dictation.speechBody")}</p>
          <div class="row">
            <button class="btn sm primary" onClick={() => { localStorage.setItem(SPEECH_KEY, "1"); setSpeechOn(true); setAskSpeech(false); }}>
              {t("w.dictation.speechYes")}
            </button>
            <button class="btn sm" onClick={() => setAskSpeech(false)}>{t("w.dictation.speechNo")}</button>
          </div>
        </div>
      ) : speechOn && SpeechRec ? (
        <button class="btn link small" onClick={() => { localStorage.removeItem(SPEECH_KEY); setSpeechOn(false); rec.current?.stop(); }}>
          {t("w.dictation.disableSpeech")}
        </button>
      ) : (
        <p class="muted small">{t("w.dictation.tip")}</p>
      )}
    </div>
  );
}

export const INPUT_WIDGETS = { trackpad: Trackpad, keyboard: Keyboard, numpad: Numpad, dictation: Dictation };
