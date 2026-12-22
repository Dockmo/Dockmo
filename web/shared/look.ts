// Applies a style ("look") and colour scheme to <html>. The CSS lives in
// shared/looks.css. data-theme keeps the stored choice (auto follows the
// device); data-scheme is the resolved dark | black | light the looks use.

export const LOOKS = ["haze", "instrument", "sunday", "classic"] as const;
export const DEFAULT_LOOK = "haze";
export type Look = (typeof LOOKS)[number];
export type Theme = "auto" | "dark" | "black" | "light";

const KEY = "dockmo.look";
const light = typeof matchMedia === "function" ? matchMedia("(prefers-color-scheme: light)") : null;
let current: { look: Look; theme: Theme } = { look: DEFAULT_LOOK, theme: "auto" };

function resolve() {
  const root = document.documentElement;
  const { look, theme } = current;
  root.dataset.look = look;
  root.dataset.theme = theme;
  root.dataset.scheme = theme === "auto" ? (light?.matches ? "light" : "dark") : theme;
}
light?.addEventListener?.("change", resolve);

export function applyLook(look: string | undefined, theme: string | undefined, remember = false) {
  current = {
    look: (LOOKS as readonly string[]).includes(look ?? "") ? (look as Look) : DEFAULT_LOOK,
    theme: (["auto", "dark", "black", "light"] as const).includes(theme as Theme) ? (theme as Theme) : "auto",
  };
  resolve();
  if (remember) {
    try {
      localStorage.setItem(KEY, JSON.stringify(current));
    } catch {
      /* private mode */
    }
  }
}

/** Re-applies the last look this device saw, so the pairing and reconnect
 * screens match the dock before the layout arrives. */
export function applyRememberedLook() {
  try {
    const v = JSON.parse(localStorage.getItem(KEY) ?? "null") as { look?: string; theme?: string } | null;
    applyLook(v?.look, v?.theme);
  } catch {
    applyLook(DEFAULT_LOOK, "auto");
  }
}
