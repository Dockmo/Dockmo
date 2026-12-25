// What Deskbot and Petdesk share: knowing when they are on screen, feeling
// taps on the phone's case, following the PC's mouse, minding how long the
// person has been working, and small sounds.

import { effect, signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import { KnockDetector, type KnockLevel } from "../shared/knock.ts";
import { aim, crossness, DEFAULT_HOME, parseHome, type BreakConfig, type Home, type Mouse } from "../shared/gaze.ts";
import { data, isDesk, isPreview, mouse } from "./connection.ts";
import { rotated } from "./orientation.ts";

export const reducedMotion = () => matchMedia("(prefers-reduced-motion: reduce)").matches;
export const any = <T,>(a: T[]): T => a[Math.floor(Math.random() * a.length)];

/** Pages next to the current one stay mounted; this is true only on screen. */
export function useOnScreen(root: { current: HTMLElement | null }): boolean {
  const [visible, setVisible] = useState(false);
  useEffect(() => {
    let seen = false;
    const set = () => setVisible(seen && document.visibilityState === "visible");
    const io = new IntersectionObserver((es) => {
      seen = es[es.length - 1].isIntersecting;
      set();
    }, { threshold: 0.4 });
    if (root.current) io.observe(root.current);
    document.addEventListener("visibilitychange", set);
    return () => {
      io.disconnect();
      document.removeEventListener("visibilitychange", set);
    };
  }, []);
  return visible;
}

// ---------- taps on the case ----------

type MotionCtor = typeof DeviceMotionEvent & { requestPermission?: () => Promise<"granted" | "denied"> };
const Motion = (): MotionCtor | undefined => (typeof DeviceMotionEvent === "undefined" ? undefined : (DeviceMotionEvent as MotionCtor));
/** iPhones and iPads share the sensor only after a tap and a yes, once per page load. */
const motionAnswer = signal<"ask" | "granted" | "denied">("ask");

/** Calls back on knocks and shakes. Returns a function that asks for the
 * sensor (call it from a tap), or null when there is nothing to ask. */
export function useKnocks(visible: boolean, level: KnockLevel, on: (what: "knock" | "shake") => void): (() => Promise<boolean>) | null {
  const cb = useRef(on);
  cb.current = on;
  const answer = motionAnswer.value;
  const needsAsk = !isDesk && level !== "off" && typeof Motion()?.requestPermission === "function";
  // Newer Chrome has the same question but usually already allows it.
  useEffect(() => {
    if (!needsAsk || motionAnswer.value !== "ask") return;
    navigator.permissions
      ?.query({ name: "accelerometer" as PermissionName })
      .then((p) => (p.state === "granted" ? Motion()!.requestPermission!() : null))
      .then((r) => r === "granted" && (motionAnswer.value = "granted"))
      .catch(() => undefined);
  }, [needsAsk]);
  useEffect(() => {
    if (!visible || isDesk || level === "off" || !Motion() || (needsAsk && answer !== "granted")) return;
    const d = new KnockDetector(level);
    let fingers = 0;
    const onMotion = (e: DeviceMotionEvent) => {
      const a = e.accelerationIncludingGravity;
      if (!a || a.x === null || a.y === null || a.z === null) return;
      if (fingers > 0) d.touch(e.timeStamp);
      const r = d.push(a.x, a.y, a.z, e.timeStamp);
      if (r) cb.current(r);
    };
    const down = (e: PointerEvent) => {
      fingers++;
      d.touch(e.timeStamp);
    };
    const up = (e: PointerEvent) => {
      fingers = Math.max(0, fingers - 1);
      d.touch(e.timeStamp);
    };
    window.addEventListener("devicemotion", onMotion);
    window.addEventListener("pointerdown", down, true);
    window.addEventListener("pointerup", up, true);
    window.addEventListener("pointercancel", up, true);
    return () => {
      window.removeEventListener("devicemotion", onMotion);
      window.removeEventListener("pointerdown", down, true);
      window.removeEventListener("pointerup", up, true);
      window.removeEventListener("pointercancel", up, true);
    };
  }, [visible, level, needsAsk, answer]);
  if (!needsAsk || answer !== "ask") return null;
  return async () => {
    try {
      motionAnswer.value = (await Motion()!.requestPermission!()) === "granted" ? "granted" : "denied";
    } catch {
      motionAnswer.value = "denied";
    }
    return motionAnswer.value === "granted";
  };
}

// ---------- the PC's mouse ----------

const HOME_KEY = "dockmo.mouse-home";
const readHome = (): Home | null => {
  try {
    return parseHome(JSON.parse(localStorage.getItem(HOME_KEY) ?? "null"));
  } catch {
    return null;
  }
};
/** Where this phone stands beside the PC's screen; null until synced. */
export const home = signal<Home | null>(readHome());

/** Remembers the mouse's present position as the spot nearest this phone. */
export function syncHome(): boolean {
  const m = mouse.value;
  if (!m) return false;
  home.value = { x: m.x, y: m.y };
  try {
    localStorage.setItem(HOME_KEY, JSON.stringify(home.value));
  } catch {
    /* private mode: kept until reload */
  }
  return true;
}

/** Follows the mouse without re-rendering: `look` gets a direction (radius 1)
 * and the raw position each time the mouse moves. */
export function useMouse(on: boolean, look: (x: number, y: number, m: Mouse) => void) {
  const cb = useRef(look);
  cb.current = look;
  useEffect(() => {
    if (!on) return;
    let first = true;
    return effect(() => {
      const m = mouse.value;
      // The first value is where the mouse already was, not a movement.
      if (m && !first) {
        const g = aim(m, home.peek() ?? DEFAULT_HOME);
        cb.current(g.x, g.y, m);
      }
      first = false;
    });
  }, [on]);
}

/** Follows a finger anywhere on the phone's screen, seen from `el`. */
export function useFinger(on: boolean, el: { current: Element | null }, look: (x: number, y: number) => void) {
  const cb = useRef(look);
  cb.current = look;
  useEffect(() => {
    if (!on) return;
    const follow = (e: PointerEvent) => {
      const r = el.current?.getBoundingClientRect();
      if (!r) return;
      let dx = (e.clientX - r.left - r.width / 2) / 160;
      let dy = (e.clientY - r.top - r.height / 2) / 160;
      // The dock may be drawn turned by 90 degrees.
      if (rotated.value) [dx, dy] = [dy, -dx];
      const len = Math.max(1, Math.hypot(dx, dy));
      cb.current(dx / len, dy / len);
    };
    window.addEventListener("pointerdown", follow);
    window.addEventListener("pointermove", follow);
    return () => {
      window.removeEventListener("pointerdown", follow);
      window.removeEventListener("pointermove", follow);
    };
  }, [on]);
}

// ---------- breaks ----------

/** "Ten more minutes": until when it holds its tongue. Shared by every page. */
const snoozed = signal(0);
export const SNOOZE_MIN = 10;
export const snooze = () => (snoozed.value = Date.now() + SNOOZE_MIN * 60_000);
const AWAY_S = 180;

export interface Work {
  /** 0 fine .. 3 furious. */
  cross: 0 | 1 | 2 | 3;
  /** Whole minutes since the last break. */
  minutes: number;
  /** Nobody has touched the PC for a while. */
  away: boolean;
}

/** How long the person has worked, from the PC. `onBack` fires when they
 * return to the PC; `rested` says whether an overdue break was taken. */
export function useWork(c: BreakConfig, onBack: (rested: boolean) => void): Work {
  const s = data.value.sitting as { sit_s?: number; idle_s?: number } | null | undefined;
  const known = c.breaks && typeof s?.sit_s === "number" && typeof s.idle_s === "number";
  const sit = known ? s!.sit_s! : 0;
  const away = known && s!.idle_s! >= AWAY_S;
  const raw = crossness(sit, c.break_after);
  const was = useRef({ away: false, due: false });
  useEffect(() => {
    if (raw) was.current.due = true;
    if (was.current.away && !away) {
      const rested = was.current.due && !raw;
      if (!raw) was.current.due = false;
      onBack(rested);
    }
    was.current.away = away;
  }, [away, raw]);
  // Someone who already left the PC is taking the break: don't scold.
  const cross = away || isPreview || Date.now() < snoozed.value ? 0 : raw;
  return { cross, minutes: Math.floor(sit / 60), away };
}

// ---------- sounds ----------

let audio: AudioContext | null = null;
/** Two or three short whistles; higher is happier. */
export function chirp(notes: number[]) {
  try {
    audio ??= new AudioContext();
    if (audio.state === "suspended") void audio.resume();
    notes.forEach((f, i) => {
      const at = audio!.currentTime + i * 0.09;
      const o = audio!.createOscillator();
      const g = audio!.createGain();
      o.type = "sine";
      o.frequency.setValueAtTime(f, at);
      o.frequency.exponentialRampToValueAtTime(f * 1.25, at + 0.08);
      g.gain.setValueAtTime(0.0001, at);
      g.gain.exponentialRampToValueAtTime(0.08, at + 0.015);
      g.gain.exponentialRampToValueAtTime(0.0001, at + 0.085);
      o.connect(g).connect(audio!.destination);
      o.start(at);
      o.stop(at + 0.1);
    });
  } catch {
    /* no audio */
  }
}
export const CHIRPS: Record<string, number[]> = {
  hello: [660, 880, 1100], pat: [880, 1050], pats: [880, 1100, 1320], tickle: [990, 880, 990], cheek: [740, 830], poke: [420, 330],
  hug: [620, 780, 930], dance: [780, 980, 1170], shake: [600, 450, 340], wake: [520, 1040], back: [660, 880, 1100], cross: [300, 240], synced: [880, 1320],
};
