// Picture frames for the photo frame widget: the ready-made ones, and the
// shape of the ones people design. Mirrors Frame in
// crates/dockmo-core/src/layout.rs. Sizes are percent of the shorter side.

export const FRAME_STYLES = ["solid", "gradient", "wood", "metal", "double", "stripes", "dots", "film"] as const;
export type FrameStyle = (typeof FRAME_STYLES)[number];

export interface Frame {
  id: string;
  name: string;
  style: FrameStyle;
  color: string;
  color2: string;
  width: number;
  /** Extra room below the picture, like an instant photo. */
  bottom: number;
  mat: number;
  mat_color: string;
  radius: number;
  shadow: boolean;
  /** A short text or emoji on each corner. */
  corner: string;
  /** The user's own frame picture (data URL), laid over the photo. */
  image: string;
}

export const MAX_FRAMES = 24;

export const BASE_FRAME: Frame = {
  id: "", name: "", style: "solid", color: "#1c1c1e", color2: "#48484a", width: 5, bottom: 0,
  mat: 0, mat_color: "#f7f4ee", radius: 0, shadow: true, corner: "", image: "",
};

const f = (id: string, p: Partial<Frame>): Frame => ({ ...BASE_FRAME, id, ...p });

/** Ready-made frames. Names come from i18n: frame.<id>. */
export const PRESETS: Frame[] = [
  f("gallery", { width: 3, mat: 9 }),
  f("thin", { width: 1, color: "#ffffff", radius: 6 }),
  f("oak", { style: "wood", color: "#b07a45", color2: "#8a5a2e", width: 7, mat: 5 }),
  f("walnut", { style: "wood", color: "#5b3a26", color2: "#3f2718", width: 8 }),
  f("gold", { style: "metal", color: "#c9a24b", color2: "#8a6420", width: 7, mat: 4 }),
  f("silver", { style: "metal", color: "#c4c8cc", color2: "#7d848b", width: 4 }),
  f("instant", { color: "#faf8f3", width: 5, bottom: 13 }),
  f("film", { style: "film", color: "#141414", color2: "#e9e4d8", width: 9, shadow: false }),
  f("candy", { style: "stripes", color: "#c8102e", color2: "#ffffff", width: 5, radius: 8 }),
  f("confetti", { style: "dots", color: "#fde7c8", color2: "#e8755a", width: 7, radius: 10 }),
];

/** The frame a widget uses, or null for none. */
export function findFrame(id: unknown, own: Frame[] | undefined): Frame | null {
  if (typeof id !== "string" || !id) return null;
  return own?.find((x) => x.id === id) ?? PRESETS.find((x) => x.id === id) ?? null;
}

/** Frame measures in px for a box of w x h. */
export function framePx(fr: Frame, w: number, h: number) {
  const u = Math.min(w, h) / 100;
  const px = (n: number) => Math.round(n * u * 10) / 10;
  return { width: px(fr.width), bottom: px(fr.bottom), mat: px(fr.mat), radius: px(fr.radius), stripe: Math.max(4, px(Math.max(2, fr.width))) };
}

/** An id for a new frame that no other frame has. */
export function newFrameId(own: Frame[]): string {
  for (let i = 1; ; i++) if (!own.some((x) => x.id === `my-${i}`)) return `my-${i}`;
}
