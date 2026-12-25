// Petdesk: a small character that lives on a page (drawn in pet-art.tsx).
// It blinks, looks at your finger, and reacts to touches on the glass and,
// where the browser shares the motion sensor, to knocks on the phone's case.
// Everything runs on the phone; nothing is sent to the PC.

import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import type { Widget } from "../shared/layout.ts";
import { parseBreaks } from "../shared/gaze.ts";
import { parsePet, zoneAt, type PetConfig } from "../shared/pets.ts";
import { PetArt, eyeSpot, HEART, lookVars, STAR, type Face } from "./pet-art.tsx";
import { any, CHIRPS, chirp, reducedMotion, useFinger, useKnocks, useMouse, useOnScreen, useWork } from "./companion.ts";

type Move = "squash" | "hop" | "wiggle" | "shake" | "spin" | "none";
type Event = "back" | "hello" | "pat" | "pats" | "tickle" | "cheek" | "poke" | "pet" | "hug" | "dance" | "shake" | "wake" | "idle" | "sleep";
type Bit = { id: number; kind: "heart" | "star" | "zzz"; x: number; y: number };

const VIEW = { w: 400, h: 320 };

// ---------- drawing ----------

function Scene({ kind }: { kind: PetConfig["scene"] }) {
  if (kind === "none") return null;
  const dots = kind === "night" ? 26 : kind === "bubbles" ? 12 : 0;
  return (
    <svg class={`pet-scene ${kind}`} viewBox="0 0 800 400" preserveAspectRatio="xMidYMid slice" aria-hidden="true">
      {kind === "night" ? <path class="pet-moon" d="M700 60A46 46 0 1 0 740 128A38 38 0 1 1 700 60Z" /> : null}
      {kind === "sunset" ? <circle class="pet-sun" cx="640" cy="300" r="90" /> : null}
      {kind === "day" || kind === "sunset"
        ? [[90, 80, 1], [600, 60, 1.2], [260, 40, 0.6]].map(([x, y, s]) => (
            <path class="pet-puff" transform={`translate(${x} ${y}) scale(${s})`} d="M0 40H110A24 24 0 0 0 100 -4A32 32 0 0 0 42 -14A27 27 0 0 0 0 40Z" />
          ))
        : null}
      {/* Fixed scatter, so it doesn't jump between renders. */}
      {Array.from({ length: dots }, (_, i) => (
        <circle class={kind === "night" ? `pet-dot d${i % 3}` : `pet-bubble d${i % 3}`} cx={(i * 317 + 40) % 800} cy={(i * 151 + 30) % 370} r={kind === "night" ? 1.6 + (i % 3) : 8 + ((i * 7) % 20)} />
      ))}
      {kind === "day" || kind === "sunset" ? <path class="pet-ground" d="M0 335Q400 285 800 335V400H0Z" /> : null}
    </svg>
  );
}

// ---------- behaviour ----------

const MOVES: Record<Move, { frames: Keyframe[]; ms: number } | null> = {
  none: null,
  squash: { ms: 420, frames: [{ transform: "scale(1,1)" }, { transform: "scale(1.09,0.84)", offset: 0.25 }, { transform: "scale(0.96,1.06)", offset: 0.6 }, { transform: "scale(1,1)" }] },
  hop: { ms: 620, frames: [{ transform: "translateY(0) scale(1.05,0.93)" }, { transform: "translateY(-26px) scale(0.97,1.04)", offset: 0.4 }, { transform: "translateY(0) scale(1.05,0.94)", offset: 0.78 }, { transform: "none" }] },
  wiggle: { ms: 640, frames: [0, -4, 4, -3, 3, 0].map((a) => ({ transform: `rotate(${a}deg)` })) },
  shake: { ms: 1100, frames: [0, -7, 8, -8, 7, -5, 4, 0].map((a) => ({ transform: `translateX(${a}px) rotate(${a}deg)` })) },
  spin: { ms: 900, frames: [{ transform: "translateY(0) scaleX(1)" }, { transform: "translateY(-22px) scaleX(-1)", offset: 0.33 }, { transform: "translateY(-22px) scaleX(1)", offset: 0.66 }, { transform: "none" }] },
};

/** Face, movement and how long, for each thing that can happen. */
const REACT: Record<Event, [Face, Move, number]> = {
  hello: ["joy", "hop", 2200],
  back: ["love", "hop", 3000],
  pat: ["joy", "squash", 1600],
  pats: ["love", "hop", 2600],
  tickle: ["joy", "wiggle", 1500],
  cheek: ["shy", "wiggle", 1800],
  poke: ["oops", "squash", 1300],
  pet: ["love", "none", 1400],
  hug: ["love", "squash", 2600],
  dance: ["joy", "spin", 1800],
  shake: ["dizzy", "shake", 3200],
  wake: ["surprised", "hop", 1200],
  idle: ["wink", "none", 1500],
  sleep: ["asleep", "none", 0],
};

const lines = (key: string) => t(key).split("|");
export function Pet({ w, page }: { w: Widget; page: string }) {
  const raw = JSON.stringify(w.config);
  const c = useMemo(() => parsePet(w.config), [raw]);
  const vars = useMemo(() => lookVars(c.look), [c]);
  const name = c.name || t(`pet.char.${c.character}`);
  const [face, setFace] = useState<Face>("happy");
  const [say, setSay] = useState("");
  const [bits, setBits] = useState<Bit[]>([]);
  const root = useRef<HTMLDivElement>(null);
  const visible = useOnScreen(root);
  const body = useRef<SVGGElement>(null);
  const live = useRef({ face: "happy" as Face, until: 0, touched: Date.now(), pats: [] as number[], bit: 0, looked: 0, greeted: false });
  const timers = useRef({ face: 0, say: 0 });
  const cfg = useRef(c);
  cfg.current = c;

  const brk = parseBreaks(w.config);
  const work = useWork(brk, (rested) => visible && act.current.react(rested ? "back" : "wake"));
  const rest: Face = work.cross ? "grumpy" : c.mood === "grumpy" ? "grumpy" : c.mood === "sleepy" ? "sleepy" : "happy";
  const restRef = useRef(rest);
  restRef.current = rest;

  const show = (f: Face) => {
    live.current.face = f;
    setFace(f);
  };
  useEffect(() => {
    if (Date.now() >= live.current.until) show(rest);
  }, [rest]);

  const speak = (text: string, ms = 2600) => {
    if (cfg.current.talk === "off" || !text) return;
    clearTimeout(timers.current.say);
    setSay(text);
    timers.current.say = window.setTimeout(() => setSay(""), ms + text.length * 35);
  };
  const toss = (kind: Bit["kind"], n: number) => {
    if (reducedMotion()) return;
    const add = Array.from({ length: n }, () => ({ id: ++live.current.bit, kind, x: 110 + Math.random() * 180, y: 80 + Math.random() * 40 }));
    setBits((b) => [...b, ...add].slice(-10));
    window.setTimeout(() => setBits((b) => b.filter((x) => !add.includes(x))), 1700);
  };

  const react = (e: Event) => {
    const now = Date.now();
    const me = live.current;
    const s = cfg.current;
    if (e !== "idle" && e !== "sleep") {
      me.touched = now;
      if (me.face === "asleep" && e !== "shake" && e !== "back") e = "wake";
    }
    let [f, move, ms] = REACT[e];
    if (e === "pat" && s.mood === "shy") f = "shy";
    if (e === "pat" && s.mood === "grumpy") f = "grumpy";
    if (e === "idle" && s.mood !== "playful") f = s.mood === "shy" ? "shy" : restRef.current;
    me.until = now + ms;
    show(f);
    clearTimeout(timers.current.face);
    if (ms) timers.current.face = window.setTimeout(() => show(restRef.current), ms);
    const m = MOVES[move];
    if (m && !reducedMotion()) body.current?.animate?.(m.frames, { duration: m.ms, easing: "ease-out" });
    if (f === "love") toss("heart", e === "pet" ? 1 : 4);
    if (e === "dance" || e === "shake") toss("star", 4);
    if (e === "sleep") setSay("");
    else if (e === "hello") {
      const h = new Date().getHours();
      speak(t(h < 5 || h >= 22 ? "pet.say.night" : h < 12 ? "pet.say.morning" : h < 18 ? "pet.say.day" : "pet.say.evening", { name }));
    } else if (e === "idle") speak(any([...s.lines, ...(s.lines.length ? [] : lines("pet.say.idle"))]), 3600);
    else if (e !== "pet") speak(any(lines(e === "pat" && s.mood === "grumpy" ? "pet.say.pat.grumpy" : `pet.say.${e}`)), 1400);
    if (s.sound && CHIRPS[e]) chirp(CHIRPS[e]);
  };
  const pat = () => {
    const now = Date.now();
    const p = live.current.pats.filter((x) => now - x < 4000);
    p.push(now);
    live.current.pats = p.length >= 5 ? [] : p;
    react(p.length >= 5 ? "pats" : "pat");
  };
  const act = useRef({ react, pat });
  act.current = { react, pat };

  useEffect(() => () => (clearTimeout(timers.current.face), clearTimeout(timers.current.say)), []);

  // Blinking, glancing around, chatting and napping.
  useEffect(() => {
    if (!visible) return;
    const me = live.current;
    me.touched = Date.now();
    if (!me.greeted) {
      me.greeted = true;
      act.current.react("hello");
    }
    let blink = 0;
    let nextTalk = Date.now() + 25_000;
    const again = () => {
      blink = window.setTimeout(() => {
        const el = root.current;
        el?.classList.add("blink");
        window.setTimeout(() => el?.classList.remove("blink"), 130);
        again();
      }, 2200 + Math.random() * 3800);
    };
    again();
    const life = window.setInterval(() => {
      const now = Date.now();
      const s = cfg.current;
      const idle = now - me.touched;
      if (me.face === "asleep") return toss("zzz", 1);
      const nap = s.sleep_min * 60_000 * (s.mood === "sleepy" ? 0.4 : 1);
      if (nap && idle > nap) return act.current.react("sleep");
      if (now < me.until) return;
      if (s.talk !== "off" && now > nextTalk) {
        nextTalk = now + (s.talk === "lots" ? 30_000 : 120_000) * (0.7 + Math.random() * 0.6);
        return act.current.react("idle");
      }
      if (idle > 3000 && now - me.looked > 5000) look((Math.random() - 0.5) * 2, (Math.random() - 0.5) * 1.2);
    }, 2500);
    return () => {
      clearTimeout(blink);
      clearInterval(life);
    };
  }, [visible]);

  /** Points the eyes; x and y from -1 to 1. */
  const look = (x: number, y: number) => {
    const el = root.current;
    el?.style.setProperty("--gx", `${(x * 9).toFixed(1)}px`);
    el?.style.setProperty("--gy", `${(y * 7).toFixed(1)}px`);
  };

  // A finger on the glass wins over the mouse on the PC.
  const fingerAt = useRef(0);
  useFinger(visible, body, (x, y) => {
    fingerAt.current = Date.now();
    look(x, y);
  });
  useMouse(visible && brk.follow, (x, y) => {
    live.current.looked = Date.now();
    if (live.current.face !== "asleep" && Date.now() - fingerAt.current > 1500) look(x, y);
  });

  const askMotion = useKnocks(visible, c.taps, (what) => (what === "knock" ? act.current.pat() : act.current.react("shake")));

  // Cross about sitting too long: says so when it starts, and now and then.
  useEffect(() => {
    if (!visible || !work.cross) return;
    const nag = () => {
      speak(t(any(["pet.say.break.1", "pet.say.break.2", "pet.say.break.3"]), { min: work.minutes }), 5000);
      if (cfg.current.sound) chirp(CHIRPS.cross);
    };
    nag();
    const id = window.setInterval(nag, 90_000);
    return () => clearInterval(id);
  }, [visible, work.cross]);

  // Touches on the pet itself.
  const g = useRef({ x: 0, y: 0, path: 0, lx: 0, ly: 0, hold: 0, held: false, petAt: 0, lastTap: 0 });
  const onDown = (e: PointerEvent) => {
    const s = g.current;
    (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
    Object.assign(s, { x: e.offsetX, y: e.offsetY, lx: e.offsetX, ly: e.offsetY, path: 0, held: false });
    clearTimeout(s.hold);
    s.hold = window.setTimeout(() => {
      s.held = true;
      act.current.react("hug");
    }, 650);
  };
  const onMove = (e: PointerEvent) => {
    const s = g.current;
    if (!(e.buttons & 1)) return;
    s.path += Math.hypot(e.offsetX - s.lx, e.offsetY - s.ly);
    s.lx = e.offsetX;
    s.ly = e.offsetY;
    if (s.path > 14) clearTimeout(s.hold);
    if (s.path > 60 && Date.now() - s.petAt > 350) {
      s.petAt = Date.now();
      act.current.react("pet");
    }
  };
  const onUp = (e: PointerEvent) => {
    const s = g.current;
    clearTimeout(s.hold);
    if (s.held || s.path > 14) return;
    const el = e.currentTarget as HTMLElement;
    const now = Date.now();
    if (now - s.lastTap < 320) {
      s.lastTap = 0;
      return act.current.react("dance");
    }
    s.lastTap = now;
    const z = zoneAt((s.x / el.clientWidth) * VIEW.w, (s.y / el.clientHeight) * VIEW.h, eyeSpot(c.look));
    if (z === "head") act.current.pat();
    else act.current.react(z === "eye" ? "poke" : z === "cheek" ? "cheek" : "tickle");
  };

  return (
    <div
      class={`pet f-${face}${visible ? "" : " away"}`}
      ref={(el) => {
        root.current = el;
        if (!el) return;
        for (const [k, v] of Object.entries(vars)) el.style.setProperty(k, v);
      }}
    >
      <Scene kind={c.scene} />
      <div class="pet-stage">
        <svg viewBox={`0 0 ${VIEW.w} ${VIEW.h}`} aria-hidden="true">
          <PetArt l={c.look} face={face} id={`pet-${page}-${w.id}`} body={body} />
          {bits.map((b) => (
            <g key={b.id} transform={b.kind === "zzz" ? "translate(290 90)" : `translate(${b.x} ${b.y})`}>
              {b.kind === "zzz" ? <path class="pet-bit z" d="M0 0H16L0 18H16" /> : <path class={`pet-bit ${b.kind}`} d={b.kind === "heart" ? HEART : STAR} />}
            </g>
          ))}
        </svg>
        <button
          class="pet-hit"
          aria-label={t("pet.aria", { name })}
          onPointerDown={onDown}
          onPointerMove={onMove}
          onPointerUp={onUp}
          onPointerCancel={() => clearTimeout(g.current.hold)}
          onContextMenu={(e) => e.preventDefault()}
          onClick={(e) => e.detail === 0 && act.current.pat()}
        />
      </div>
      <div class={`pet-say${say ? " on" : ""}`} role="status" aria-live="polite">{say}</div>
      {askMotion ? <button class="btn sm pet-ask" onClick={() => void askMotion().then((ok) => speak(t(ok ? "pet.taps.ready" : "pet.taps.denied"), 4000))}>{t("pet.taps.ask")}</button> : null}
    </div>
  );
}
