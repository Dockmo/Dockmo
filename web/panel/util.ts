// Small helpers shared by the panel widgets.

import { useEffect, useState } from "preact/hooks";
import type { Widget } from "../shared/layout.ts";

export const cfg = <T,>(w: Widget, k: string, d: T): T => (w.config[k] as T) ?? d;

export function useNow(every: number) {
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = setInterval(() => setNow(new Date()), every);
    return () => clearInterval(id);
  }, [every]);
  return now;
}

export function beep() {
  try {
    const Ctx = window.AudioContext || (window as unknown as { webkitAudioContext: typeof AudioContext }).webkitAudioContext;
    const ctx = new Ctx();
    const o = ctx.createOscillator();
    const g = ctx.createGain();
    o.connect(g);
    g.connect(ctx.destination);
    o.frequency.value = 880;
    g.gain.setValueAtTime(0.2, ctx.currentTime);
    g.gain.exponentialRampToValueAtTime(0.001, ctx.currentTime + 1);
    o.start();
    o.stop(ctx.currentTime + 1);
  } catch {
    /* no audio */
  }
  navigator.vibrate?.([200, 100, 200]);
}

