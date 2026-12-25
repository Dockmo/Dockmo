// Applies a style ("look") and colour scheme to <html>. The CSS lives in
// shared/looks.css. data-theme keeps the stored choice (auto follows the
// device); data-scheme is the resolved dark | black | light the looks use.
// A look can also be "my:<id>", one of the themes people made themselves
// (shared/theme.ts): its base style is applied, plus data-custom and --t-*
// colours on top. Falling effects and picture backdrops go on a layer behind
// the page.

import { startEffect } from "./effects.ts";
import { CUSTOM_PREFIX, derive, EFFECTS, type CustomTheme, type Effect } from "./theme.ts";

export const LOOKS = ["haze", "instrument", "sunday", "christmas", "classic"] as const;
export const DEFAULT_LOOK = "haze";
export type Look = (typeof LOOKS)[number];
export type Theme = "auto" | "dark" | "black" | "light";

/** The part of the panel settings that decides how things look. */
export interface LookSettings {
  look?: string;
  theme?: string;
  themes?: CustomTheme[];
  /** Falling effect for built-in styles; "" = the style's own. */
  effect?: string;
  effect_amount?: number;
}

const KEY = "dockmo.look";
const light = typeof matchMedia === "function" ? matchMedia("(prefers-color-scheme: light)") : null;
let current: LookSettings = {};

export const customTheme = (s: LookSettings | undefined): CustomTheme | undefined =>
  s?.look?.startsWith(CUSTOM_PREFIX) ? s.themes?.find((t) => CUSTOM_PREFIX + t.id === s.look) : undefined;

/** The effect a built-in style shows when nobody chose one. */
export const ownEffect = (look: string | undefined): Effect => (look === "christmas" ? "snow" : "none");

function oneOf<T extends string>(v: string | undefined, list: readonly T[], fallback: T): T {
  return (list as readonly string[]).includes(v ?? "") ? (v as T) : fallback;
}

let setVars: string[] = [];
function resolve() {
  const root = document.documentElement;
  const custom = customTheme(current);
  for (const v of setVars) root.style.removeProperty(v);
  setVars = [];
  if (custom) {
    const d = derive(custom);
    for (const [k, v] of Object.entries(d.vars)) root.style.setProperty(k, v);
    setVars = Object.keys(d.vars);
    root.dataset.look = oneOf(custom.base, LOOKS, DEFAULT_LOOK);
    root.dataset.theme = root.dataset.scheme = d.scheme;
    root.dataset.custom = custom.glass ? "glass" : "solid";
    root.dataset.backdrop = custom.backdrop;
    root.toggleAttribute("data-font", !!custom.font);
    backdrop(custom.backdrop === "picture" ? custom.image : "", custom.dim, oneOf(custom.effect, EFFECTS, "none"), custom.amount, d.scheme);
    return;
  }
  const look = oneOf(current.look, LOOKS, DEFAULT_LOOK);
  const theme = oneOf(current.theme, ["auto", "dark", "black", "light"] as const, "auto");
  const scheme = theme === "auto" ? (light?.matches ? "light" : "dark") : theme;
  root.dataset.look = look;
  root.dataset.theme = theme;
  root.dataset.scheme = scheme;
  delete root.dataset.custom;
  delete root.dataset.backdrop;
  root.removeAttribute("data-font");
  backdrop("", 0, oneOf(current.effect, EFFECTS, ownEffect(look)), current.effect_amount ?? 2, scheme);
}
light?.addEventListener?.("change", resolve);

// ---- the layer behind the page: picture and falling effect ----
let shown = "";
let stop: (() => void) | null = null;
function backdrop(image: string, dim: number, effect: Effect, amount: number, scheme: string) {
  const root = document.documentElement;
  // Plain cards are easier to read and to draw in these modes.
  const calm = root.classList.contains("lite") || root.classList.contains("high-contrast");
  if (calm) {
    image = "";
    effect = "none";
  }
  amount = Math.min(3, Math.max(1, Math.round(amount) || 2));
  root.toggleAttribute("data-fx", effect !== "none");
  let el = document.querySelector<HTMLDivElement>(".backdrop");
  if (!image && effect === "none") {
    stop?.();
    stop = null;
    shown = "";
    el?.remove();
    return;
  }
  if (!el) {
    el = document.createElement("div");
    el.className = "backdrop";
    el.setAttribute("aria-hidden", "true");
    el.append(document.createElement("div"), document.createElement("canvas"));
    document.body.prepend(el);
    shown = "";
  }
  const [photo, canvas] = [...el.children] as [HTMLDivElement, HTMLCanvasElement];
  photo.hidden = !image;
  photo.style.backgroundImage = image ? `url("${image}")` : "";
  photo.style.opacity = String(1 - dim / 100);
  const key = `${effect}|${amount}|${scheme === "light"}`;
  if (key === shown) return;
  shown = key;
  stop?.();
  canvas.hidden = effect === "none";
  stop = startEffect(canvas, effect, amount, scheme === "light");
}

export function applyLook(s: LookSettings | undefined, remember = false) {
  const custom = customTheme(s);
  current = {
    look: s?.look,
    theme: s?.theme,
    effect: s?.effect,
    effect_amount: s?.effect_amount,
    ...(custom ? { themes: [custom] } : {}),
  };
  resolve();
  if (remember) {
    try {
      localStorage.setItem(KEY, JSON.stringify(current));
    } catch {
      /* private mode, or no room */
    }
  }
}

/** Re-applies the last look this device saw, so the pairing and reconnect
 * screens match the dock before the layout arrives. */
export function applyRememberedLook() {
  try {
    applyLook((JSON.parse(localStorage.getItem(KEY) ?? "null") as LookSettings | null) ?? undefined);
  } catch {
    applyLook(undefined);
  }
}
