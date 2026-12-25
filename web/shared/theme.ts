// Themes people make themselves (Look and feel > Make your own). A custom
// theme borrows shapes and details from a built-in style ("base") and brings
// its own colours, font, corners, backdrop and falling effect. The checks on
// what may be stored live in crates/dockmo-core/src/layout.rs.

export const BASES = ["haze", "instrument", "sunday", "christmas"] as const;
export const FONTS = ["", "inter", "plex", "mono", "dm", "serif"] as const;
export const BACKDROPS = ["plain", "glow", "dots", "picture"] as const;
export const EFFECTS = ["none", "snow", "leaves", "petals", "rain", "stars"] as const;
export type Effect = (typeof EFFECTS)[number];

export interface CustomTheme {
  id: string;
  name: string;
  /** Built-in style whose shapes and details it uses. */
  base: string;
  /** Colours, all "#rrggbb". */
  bg: string;
  card: string;
  fg: string;
  accent: string;
  /** "" = the base style's own. */
  font: string;
  /** Corner radius in px. */
  radius: number;
  /** See-through cards. */
  glass: boolean;
  backdrop: string;
  /** data:image/(png|jpeg|webp);base64,... for the picture backdrop. */
  image: string;
  /** 0..90: how much of the background colour covers the picture. */
  dim: number;
  effect: string;
  /** 1 light, 2 normal, 3 heavy. */
  amount: number;
}

export const MAX_THEMES = 12;
export const MAX_THEME_IMAGE = 256 * 1024;
/** settings.look for a custom theme is this plus the theme's id. */
export const CUSTOM_PREFIX = "my:";

export type Rgb = [number, number, number];
export const parseHex = (h: string): Rgb => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16)) as Rgb;
export const toHex = (c: Rgb): string => "#" + c.map((v) => Math.round(v).toString(16).padStart(2, "0")).join("");
export const mix = (a: Rgb, b: Rgb, t: number): Rgb => a.map((v, i) => v + (b[i] - v) * t) as Rgb;
const rgba = (c: Rgb, a: number) => `rgba(${c.map(Math.round).join(",")},${a})`;
const lum = (c: Rgb) => {
  const [r, g, b] = c.map((v) => ((v /= 255) <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
/** WCAG contrast ratio, 1..21. */
export const contrast = (a: Rgb, b: Rgb): number => {
  const [x, y] = [lum(a), lum(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
};

const WHITE: Rgb = [255, 255, 255];
const BLACK: Rgb = [0, 0, 0];
const AA = 4.5;
const AAA = 7;
/** Rounding to #rrggbb may cost a hair, so aim slightly above. */
const SLACK = 0.15;

/** Moves a colour towards white or black until it reads on every background. */
function readable(c: Rgb, on: Rgb[], min: number, dark: boolean): Rgb {
  for (let t = 0; t < 1; t += 0.04) {
    const m = mix(c, dark ? WHITE : BLACK, t);
    if (on.every((b) => contrast(m, b) >= min + SLACK)) return m;
  }
  return dark ? WHITE : BLACK;
}

export interface Derived {
  scheme: "dark" | "light";
  /** Custom properties, read by the data-custom block in looks.css. */
  vars: Record<string, string>;
  /** Colours that had to move to stay readable. */
  adjusted: ("bg" | "fg" | "card" | "accent")[];
}

const FAMILY: Record<string, [text: string, num: string, weight: string]> = {
  inter: ['"Inter", system-ui, sans-serif', '"Inter", system-ui, sans-serif', "300"],
  plex: ['"IBM Plex Sans", system-ui, sans-serif', '"IBM Plex Sans", system-ui, sans-serif', "400"],
  mono: ['"IBM Plex Mono", ui-monospace, monospace', '"IBM Plex Mono", ui-monospace, monospace', "400"],
  dm: ['"DM Sans", system-ui, sans-serif', '"DM Sans", system-ui, sans-serif', "300"],
  serif: ['"DM Sans", system-ui, sans-serif', '"Fraunces", Georgia, serif', "300"],
};

/** Turns the few colours someone picked into the full set the CSS needs, and
 * keeps main text at 7:1 and the rest at 4.5:1 whatever they picked. */
export function derive(t: CustomTheme): Derived {
  const bgIn = parseHex(t.bg);
  const accentIn = parseHex(t.accent);
  // Whichever of white and black reads better on the background decides.
  const dark = contrast(WHITE, bgIn) >= contrast(BLACK, bgIn);
  // Nothing reads really well on a middle tone, so those move out a bit.
  const bg = readable(bgIn, [dark ? WHITE : BLACK], AAA, !dark);
  const fg = readable(parseHex(t.fg), [bg], AAA, dark);
  const cardIn = parseHex(t.card);
  let card = cardIn;
  const okCard = (c: Rgb) => contrast(fg, c) >= AAA + SLACK && lum(fg) > lum(c) === dark;
  for (let i = 1; i <= 20 && !okCard(card); i++) card = mix(cardIn, bg, i / 20);

  const on = [bg, card];
  let muted = fg;
  for (let k = 0.4; k > 0; k -= 0.04) {
    const m = mix(fg, card, k);
    if (on.every((b) => contrast(m, b) >= AA + SLACK)) {
      muted = m;
      break;
    }
  }
  const accent = readable(accentIn, on, 3, dark);
  const ink = readable(accent, on, AA, dark);
  const status = (d: string, l: string) => toHex(readable(parseHex(dark ? d : l), on, AA, dark));
  const danger = parseHex(status("#ff7a6b", "#b32e24"));
  const best = (c: Rgb) => (contrast(WHITE, c) >= contrast(BLACK, c) ? "#ffffff" : "#000000");

  const glow = `radial-gradient(50% 60% at 100% 0%, ${rgba(accent, dark ? 0.18 : 0.22)}, transparent 70%), radial-gradient(45% 55% at 0% 100%, ${rgba(accent, 0.1)}, transparent 70%)`;
  const dots = `radial-gradient(circle at 1px 1px, ${rgba(fg, 0.1)} 1px, transparent 1.2px) 0 0 / 18px 18px`;
  const vars: Record<string, string> = {
    "--t-bg": toHex(bg),
    "--t-fg": toHex(fg),
    "--t-card": toHex(card),
    "--t-muted": toHex(muted),
    "--t-line": toHex(mix(card, fg, 0.16)),
    "--t-track": rgba(fg, 0.11),
    "--t-accent": toHex(accent),
    "--t-accent-ink": toHex(ink),
    "--t-accent-ink-fg": best(ink),
    "--t-accent-fg": best(accent),
    "--t-ok": status("#8fd6a8", "#2f7d4f"),
    "--t-warn": status("#f2c66d", "#855800"),
    "--t-danger": toHex(danger),
    "--t-on-danger": best(danger),
    "--t-long": status("#b8a6ff", "#5b3fc4"),
    "--t-glass": rgba(card, t.backdrop === "picture" ? 0.74 : 0.62),
    "--t-glass-hi": rgba(WHITE, dark ? 0.1 : 0.7),
    "--t-glass-line": rgba(fg, 0.12),
    "--t-aurora": t.backdrop === "glow" ? glow : t.backdrop === "dots" ? dots : "none",
    "--t-radius": `${t.radius}px`,
    "--t-btn-r": `${Math.round(t.radius * 0.6)}px`,
  };
  const f = FAMILY[t.font];
  if (f) [vars["--t-font"], vars["--t-font-num"], vars["--t-num-weight"]] = f;

  const adjusted: Derived["adjusted"] = [];
  if (toHex(bg) !== t.bg.toLowerCase()) adjusted.push("bg");
  if (toHex(fg) !== t.fg.toLowerCase()) adjusted.push("fg");
  if (toHex(card) !== t.card.toLowerCase()) adjusted.push("card");
  if (toHex(accent) !== t.accent.toLowerCase()) adjusted.push("accent");
  return { scheme: dark ? "dark" : "light", vars, adjusted };
}

const HEX = /^#[0-9a-f]{6}$/i;
const IMAGE = /^data:image\/(png|jpeg|webp);base64,[A-Za-z0-9+/]+=*$/;

/** Reads a theme file someone shared. Unknown or odd values fall back to safe
 * ones; returns null when the colours are missing. */
export function parseTheme(v: unknown, id: string): CustomTheme | null {
  if (!v || typeof v !== "object") return null;
  const o = v as Record<string, unknown>;
  if (![o.bg, o.card, o.fg, o.accent].every((c) => typeof c === "string" && HEX.test(c))) return null;
  const one = (x: unknown, list: readonly string[]) => (list.includes(x as string) ? (x as string) : list[0]);
  const num = (x: unknown, lo: number, hi: number, d: number) =>
    typeof x === "number" && Number.isFinite(x) ? Math.round(Math.min(hi, Math.max(lo, x))) : d;
  const image = typeof o.image === "string" && o.image.length <= (MAX_THEME_IMAGE * 4) / 3 + 64 && IMAGE.test(o.image) ? o.image : "";
  const backdrop = one(o.backdrop, BACKDROPS);
  return {
    id,
    name: String(typeof o.name === "string" ? o.name : "").slice(0, 40),
    base: one(o.base, BASES),
    bg: o.bg as string,
    card: o.card as string,
    fg: o.fg as string,
    accent: o.accent as string,
    font: one(o.font, FONTS),
    radius: num(o.radius, 0, 40, 22),
    glass: o.glass !== false,
    backdrop: backdrop === "picture" && !image ? "plain" : backdrop,
    image,
    dim: num(o.dim, 0, 90, 40),
    effect: one(o.effect, EFFECTS),
    amount: num(o.amount, 1, 3, 2),
  };
}
