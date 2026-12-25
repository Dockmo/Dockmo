// Feels taps on the phone's case, for Deskbot and Petdesk. No DOM in here.

/** Smallest jolt that counts as a knock, in m/s². */
const THRESHOLD = { high: 0.7, normal: 1.3, low: 2.6, off: Infinity } as const;
export type KnockLevel = keyof typeof THRESHOLD;
/** A knock is over this fast; longer movement means the phone is being moved. */
const KNOCK_MS = 140;
const GAP_MS = 200;

/** Finds knocks on the phone's case in accelerometer readings. A knock is a
 * short jolt out of stillness; picking the phone up lasts longer; shaking is
 * long and strong. Touches on the glass also jolt the phone, so the panel
 * reports those with touch() and the jolt around them is ignored. */
export class KnockDetector {
  private g: [number, number, number] | null = null;
  private last = 0;
  private noise = 0;
  private start = 0;
  private lastLoud = -Infinity;
  private state: "idle" | "maybe" | "moving" = "idle";
  private muteUntil = -Infinity;
  private strong = 0;
  private shaken = false;
  private readonly min: number;

  constructor(level: KnockLevel = "normal") {
    this.min = THRESHOLD[level];
  }

  /** The screen was touched (or let go) at time t (ms). */
  touch(t: number) {
    this.muteUntil = t + 350;
    if (this.state === "maybe") this.state = "idle";
  }

  /** One reading including gravity, in m/s², at time t (ms). */
  push(x: number, y: number, z: number, t: number): "knock" | "shake" | null {
    const dt = t - this.last;
    this.last = t;
    if (!this.g || dt > 1000 || dt < 0) {
      // First reading, or a pause (page was hidden): start over.
      this.g = [x, y, z];
      this.state = "idle";
      this.noise = 0;
      this.muteUntil = Math.max(this.muteUntil, t + 300);
      return null;
    }
    const jolt = Math.hypot(x - this.g[0], y - this.g[1], z - this.g[2]);
    const loud = jolt > Math.max(this.min, this.noise * 5);
    const follow = Math.min(1, dt / 250);
    this.g = [this.g[0] + (x - this.g[0]) * follow, this.g[1] + (y - this.g[1]) * follow, this.g[2] + (z - this.g[2]) * follow];
    if (!loud) this.noise += (jolt - this.noise) * Math.min(1, dt / 1000);

    const quietFor = t - this.lastLoud;
    if (loud) this.lastLoud = t;

    if (this.state === "idle") {
      if (loud && t >= this.muteUntil && quietFor > GAP_MS) {
        this.state = "maybe";
        this.start = t;
      }
    } else if (this.state === "maybe") {
      if (t - this.start >= KNOCK_MS) {
        if (loud) {
          this.state = "moving";
          this.strong = 0;
          this.shaken = false;
        } else {
          this.state = "idle";
          return "knock";
        }
      }
    } else {
      if (jolt > 7) this.strong += dt;
      if (this.strong > 350 && !this.shaken) {
        this.shaken = true;
        return "shake";
      }
      if (t - this.lastLoud > 400) this.state = "idle";
    }
    return null;
  }
}

