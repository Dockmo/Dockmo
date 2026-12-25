// Slideshow order for the photo frame widget. No DOM here, so it can be tested.

/** What the PC says about an album. */
export interface AlbumInfo {
  id: string;
  name: string;
  count: number;
  /** ok, loading, none, or why it is empty. */
  state: string;
}

/** The numbers 0..count-1, in order or shuffled. `avoid` is not put first, so
 * a new round never starts with the picture just shown. */
export function playOrder(count: number, shuffle: boolean, avoid = -1, rnd: () => number = Math.random): number[] {
  const a = Array.from({ length: count }, (_, i) => i);
  if (!shuffle) return a;
  for (let i = a.length - 1; i > 0; i--) {
    const j = Math.floor(rnd() * (i + 1));
    [a[i], a[j]] = [a[j], a[i]];
  }
  if (a.length > 1 && a[0] === avoid) [a[0], a[a.length - 1]] = [a[a.length - 1], a[0]];
  return a;
}

/** Seconds per picture: 3 seconds to a day. */
export function delaySeconds(v: unknown): number {
  const n = Number(v);
  return Number.isFinite(n) && n > 0 ? Math.min(86_400, Math.max(3, n)) : 30;
}

/** Splits seconds into a round number and unit for the settings form. */
export function splitDelay(s: number): { n: number; unit: "s" | "m" | "h" } {
  if (s >= 3600 && s % 3600 === 0) return { n: s / 3600, unit: "h" };
  if (s >= 60 && s % 60 === 0) return { n: s / 60, unit: "m" };
  return { n: s, unit: "s" };
}
