// Where a pair of eyes should look to follow the PC's mouse, and how cross
// to be about long sitting. No DOM in here, so it can be tested on its own.

/** Mouse position over all of the PC's screens (0..1), and their width / height. */
export interface Mouse {
  x: number;
  y: number;
  a: number;
}

/** The spot on the PC's screen nearest the phone, picked with "Sync". */
export interface Home {
  x: number;
  y: number;
}
/** Until synced: a phone standing below the middle of the screen. */
export const DEFAULT_HOME: Home = { x: 0.5, y: 1.1 };

const num = (v: unknown): v is number => typeof v === "number" && Number.isFinite(v);

export function parseMouse(v: unknown): Mouse | null {
  const m = v as Mouse | null;
  return m && num(m.x) && num(m.y) && num(m.a) && m.a > 0 ? { x: m.x, y: m.y, a: m.a } : null;
}
export function parseHome(v: unknown): Home | null {
  const h = v as Home | null;
  return h && num(h.x) && num(h.y) ? { x: h.x, y: h.y } : null;
}

/** Direction to look, as a point in a circle of radius 1. Straight ahead when
 * the mouse is right beside the phone. */
export function aim(m: Mouse, home: Home): { x: number; y: number } {
  const dx = (m.x - home.x) * m.a;
  const dy = m.y - home.y;
  const d = Math.hypot(dx, dy);
  if (d < 0.02) return { x: 0, y: 0 };
  const reach = Math.min(1, (1.3 * d) / (d + 0.3));
  return { x: (dx / d) * reach, y: (dy / d) * reach };
}

/** Notices the mouse being run round in circles. */
export class CircleSpotter {
  private p: { x: number; y: number; t: number } | null = null;
  private heading: number | null = null;
  private turned = 0;

  /** True once three full circles were made without stopping. */
  push(m: Mouse, t: number): boolean {
    const x = m.x * m.a;
    if (!this.p || t - this.p.t > 600) {
      this.p = { x, y: m.y, t };
      this.heading = null;
      this.turned = 0;
      return false;
    }
    const dx = x - this.p.x;
    const dy = m.y - this.p.y;
    if (Math.hypot(dx, dy) < 0.015) return false;
    this.p = { x, y: m.y, t };
    const h = Math.atan2(dy, dx);
    if (this.heading !== null) {
      const turn = Math.atan2(Math.sin(h - this.heading), Math.cos(h - this.heading));
      // Turning the other way starts the count again.
      this.turned = Math.sign(turn) === Math.sign(this.turned) || Math.abs(turn) < 0.2 ? this.turned + turn : turn;
    }
    this.heading = h;
    if (Math.abs(this.turned) < Math.PI * 6) return false;
    this.turned = 0;
    return true;
  }
}

/** 0 fine, 1 annoyed, 2 angry, 3 furious: from time worked and the limit. */
export function crossness(sit_s: number, limit_min: number): 0 | 1 | 2 | 3 {
  const f = sit_s / (Math.max(1, limit_min) * 60);
  return f < 1 ? 0 : f < 1.15 ? 1 : f < 1.4 ? 2 : 3;
}

export interface BreakConfig {
  follow: boolean;
  breaks: boolean;
  /** Minutes of work before it gets annoyed. */
  break_after: number;
  /** Minutes away that count as a break (used by the PC). */
  break_len: number;
}
export function parseBreaks(c: Record<string, unknown>): BreakConfig {
  const n = (v: unknown, d: number, max: number) => (num(v) ? Math.max(1, Math.min(max, Math.round(v))) : d);
  return { follow: c.follow !== false, breaks: c.breaks !== false, break_after: n(c.break_after, 50, 240), break_len: n(c.break_len, 5, 60) };
}
