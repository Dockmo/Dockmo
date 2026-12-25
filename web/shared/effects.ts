// Falling snow, leaves, petals and rain, or twinkling stars, on a canvas
// behind the page. Made to be cheap on old phones: small pre-drawn sprites,
// at most 30 frames a second, 1x resolution, and no drawing while the page is
// hidden. With "reduce motion" on it draws one still picture instead.

import type { Effect } from "./theme.ts";

interface Bit {
  x: number;
  y: number;
  /** 0 far .. 1 near: size, speed and strength follow it. */
  z: number;
  phase: number;
  spin: number;
  sprite: number;
}

interface Kind {
  /** Pieces per 100 000 px² at the normal amount. */
  density: number;
  /** Fall speed in px/s, far and near. */
  speed: [number, number];
  /** Sideways swing in px. */
  sway: number;
  /** Drawn size in px, far and near. */
  size: [number, number];
  alpha: [number, number];
  turns: boolean;
  sprites: (light: boolean) => HTMLCanvasElement[];
}

const S = 64;
function sprite(draw: (c: CanvasRenderingContext2D) => void): HTMLCanvasElement {
  const el = document.createElement("canvas");
  el.width = el.height = S;
  const c = el.getContext("2d");
  if (c) {
    c.translate(S / 2, S / 2);
    draw(c);
  }
  return el;
}

const flake = (light: boolean) =>
  sprite((c) => {
    const rgb = light ? "255,255,255" : "244,249,255";
    if (light) {
      // white on a pale page needs a soft edge to be seen
      const edge = c.createRadialGradient(0, 0, 18, 0, 0, 31);
      edge.addColorStop(0, "rgba(94,126,146,0.32)");
      edge.addColorStop(1, "rgba(94,126,146,0)");
      c.fillStyle = edge;
      c.fillRect(-32, -32, S, S);
    }
    const g = c.createRadialGradient(0, 0, 0, 0, 0, light ? 25 : 30);
    g.addColorStop(0, `rgba(${rgb},1)`);
    g.addColorStop(light ? 0.8 : 0.5, `rgba(${rgb},0.92)`);
    g.addColorStop(1, `rgba(${rgb},0)`);
    c.fillStyle = g;
    c.fillRect(-32, -32, S, S);
  });

const leaf = (colour: string) =>
  sprite((c) => {
    c.fillStyle = colour;
    c.beginPath();
    c.moveTo(0, -28);
    c.bezierCurveTo(22, -14, 20, 14, 0, 26);
    c.bezierCurveTo(-20, 14, -22, -14, 0, -28);
    c.fill();
    c.strokeStyle = "rgba(0,0,0,0.25)";
    c.lineWidth = 2;
    c.beginPath();
    c.moveTo(0, -22);
    c.lineTo(0, 31);
    c.stroke();
  });

const petal = (colour: string) =>
  sprite((c) => {
    c.fillStyle = colour;
    c.beginPath();
    c.moveTo(0, 26);
    c.bezierCurveTo(-30, 4, -18, -28, 0, -18);
    c.bezierCurveTo(18, -28, 30, 4, 0, 26);
    c.fill();
  });

const drop = (light: boolean) =>
  sprite((c) => {
    const rgb = light ? "70,104,128" : "190,214,232";
    const g = c.createLinearGradient(0, -30, 0, 30);
    g.addColorStop(0, `rgba(${rgb},0)`);
    g.addColorStop(1, `rgba(${rgb},1)`);
    c.fillStyle = g;
    c.fillRect(-1.5, -30, 3, 60);
  });

/** Stars on a pale page: small slate dots. */
const dot = () =>
  sprite((c) => {
    c.fillStyle = "rgba(70,104,128,0.8)";
    c.beginPath();
    c.arc(0, 0, 16, 0, Math.PI * 2);
    c.fill();
  });

const KINDS: Record<Exclude<Effect, "none">, Kind> = {
  snow: { density: 36, speed: [14, 46], sway: 16, size: [4, 13], alpha: [0.45, 0.95], turns: false, sprites: (l) => [flake(l)] },
  leaves: { density: 5, speed: [22, 52], sway: 34, size: [12, 24], alpha: [0.55, 0.95], turns: true, sprites: () => ["#c8672b", "#d99a3a", "#a5472c", "#8a7a35"].map(leaf) },
  petals: { density: 8, speed: [16, 40], sway: 30, size: [8, 17], alpha: [0.5, 0.9], turns: true, sprites: () => ["#f4b8c6", "#f7d3da", "#e896ac"].map(petal) },
  rain: { density: 16, speed: [380, 720], sway: 0, size: [16, 34], alpha: [0.2, 0.5], turns: false, sprites: (l) => [drop(l)] },
  stars: { density: 14, speed: [0, 0], sway: 0, size: [3, 8], alpha: [0.35, 1], turns: false, sprites: (l) => [l ? dot() : flake(l)] },
};
const lerp = (r: [number, number], t: number) => r[0] + (r[1] - r[0]) * t;
const FRAME_MS = 33;

/** Starts an effect on a canvas that CSS sizes. Returns a stop function. */
export function startEffect(el: HTMLCanvasElement, effect: Effect, amount: number, light: boolean): () => void {
  const c = effect === "none" ? null : el.getContext("2d");
  if (!c || effect === "none") return () => {};
  const k = KINDS[effect];
  const sprites = k.sprites(light);
  const still = matchMedia("(prefers-reduced-motion: reduce)");
  let bits: Bit[] = [];
  let w = 0;
  let h = 0;
  let raf = 0;
  let last = 0;
  let clock = 0;

  const fit = () => {
    const nw = el.clientWidth;
    const nh = el.clientHeight;
    if (nw === w && nh === h) return;
    w = el.width = nw;
    h = el.height = nh;
    const n = Math.min(260, Math.round(((w * h) / 100_000) * k.density * [0.45, 1, 1.9][amount - 1]));
    bits = Array.from({ length: n }, (_, i) => ({
      x: Math.random() * w,
      y: Math.random() * h,
      z: Math.random() ** 1.6, // more far ones than near ones
      phase: Math.random() * Math.PI * 2,
      spin: (Math.random() - 0.5) * 1.6,
      sprite: i % sprites.length,
    }));
  };

  const draw = (dt: number) => {
    fit();
    c.clearRect(0, 0, w, h);
    clock += dt;
    for (const b of bits) {
      const size = lerp(k.size, b.z);
      b.y += lerp(k.speed, b.z) * dt;
      if (b.y > h + size) {
        b.y = -size;
        b.x = Math.random() * w;
      }
      const x = b.x + Math.sin(clock * 0.7 + b.phase) * k.sway * (0.4 + b.z);
      const twinkle = effect === "stars" ? 0.55 + 0.45 * Math.sin(clock * 1.3 + b.phase) : 1;
      c.globalAlpha = lerp(k.alpha, b.z) * twinkle;
      if (k.turns) {
        const a = b.phase + clock * b.spin;
        const flip = 0.35 + 0.65 * Math.abs(Math.cos(clock * 0.9 + b.phase));
        c.setTransform(Math.cos(a) * flip, Math.sin(a) * flip, -Math.sin(a), Math.cos(a), x, b.y);
        c.drawImage(sprites[b.sprite], -size / 2, -size / 2, size, size);
        c.setTransform(1, 0, 0, 1, 0, 0);
      } else {
        c.drawImage(sprites[b.sprite], x - size / 2, b.y - size / 2, size, size);
      }
    }
  };

  const tick = (now: number) => {
    raf = requestAnimationFrame(tick);
    const ms = now - last;
    if (ms < FRAME_MS - 4) return;
    last = now;
    draw(Math.min(ms, 100) / 1000); // no jump after a pause
  };
  const sync = () => {
    cancelAnimationFrame(raf);
    raf = 0;
    if (still.matches) draw(0);
    else if (!document.hidden) raf = requestAnimationFrame(tick);
  };
  const resized = () => still.matches && draw(0);
  document.addEventListener("visibilitychange", sync);
  still.addEventListener?.("change", sync);
  addEventListener("resize", resized);
  sync();
  return () => {
    cancelAnimationFrame(raf);
    document.removeEventListener("visibilitychange", sync);
    still.removeEventListener?.("change", sync);
    removeEventListener("resize", resized);
  };
}
