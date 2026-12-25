// Panel layout types (public copy the phone receives). Mirrors
// crates/dockmo-core/src/layout.rs.

import type { CustomTheme } from "./theme.ts";
import type { Frame } from "./frames.ts";

export interface Widget {
  id: string;
  kind: string;
  x: number;
  y: number;
  w: number;
  h: number;
  config: Record<string, unknown>;
}

export interface Page {
  id: string;
  name: string;
  cols: number;
  rows: number;
  widgets: Widget[];
}

export interface PanelSettings {
  theme: "auto" | "dark" | "black" | "light";
  /** Visual style: a built-in one (shared/look.ts) or "my:<theme id>". */
  look: string;
  /** Themes made by the user. Phones only get the one in use. */
  themes?: CustomTheme[];
  /** Falling effect behind built-in styles; "" = the style's own. */
  effect?: string;
  /** 1 light, 2 normal, 3 heavy. */
  effect_amount?: number;
  idle_home_s: number;
  night_dim: boolean;
  night_from: string;
  night_to: string;
  night_level: number;
  pixel_shift: boolean;
  large_text: boolean;
  high_contrast: boolean;
  /** "#rrggbb", or "" for the style's own accent. */
  accent: string;
  /** Starter profile id (web/templates/profiles.json); "" = not picked yet. */
  profile: string;
  switch_countdown_s: number;
  /** Picture frames the user designed (shared/frames.ts). */
  frames?: Frame[];
}

export interface Layout {
  version: number;
  pages: Page[];
  home: string;
  settings: PanelSettings;
}

/** Data topics each widget kind needs. */
export const WIDGET_TOPICS: Record<string, string[]> = {
  cpu: ["cpu"],
  ram: ["ram"],
  gpu: ["gpu"],
  disk: ["disk"],
  network: ["net"],
  ping: ["ping"],
  system: ["system"],
  media: ["media"],
  volume: ["volume"],
  obs: ["obs"],
  mixer: ["mixer", "levels"],
  mic: ["mic", "levels"],
  audio_devices: ["audio_devices"],
  processes: ["procs_top"],
  ai_sessions: ["ai_sessions"],
  ai_usage: ["ai_usage"],
  ai_limits: ["ai_usage"],
  ai_prompts: ["ai_prompts"],
  pomodoro: ["ed_store"],
  counter: ["ed_store"],
  notes: ["ed_store"],
  checklist: ["ed_store"],
  agenda: ["ed_agenda"],
  photo_frame: ["ed_photos"],
  weather: ["ed_weather"],
  radio: ["ed_radio"],
  air_quality: ["ed_air"],
  news: ["ed_news"],
  rates: ["ed_rates"],
  ha_entity: ["ha"],
  mqtt: ["mqtt"],
  printer: ["printers"],
  jellyfin: ["jellyfin"],
  sites: ["sites"],
  github: ["github"],
  gitea: ["gitea"],
  containers: ["containers"],
};

export function topicsFor(page: Page | undefined): string[] {
  if (!page) return [];
  const s = new Set<string>();
  for (const w of page.widgets) for (const t of widgetTopics(w)) s.add(t);
  return [...s].sort();
}

const ID = /^[a-z0-9_-]{1,32}$/;
const KEY = /^[a-z0-9_.-]{1,64}$/;

/** A value widget's source "ns.key" (key may contain dots) -> topic and key. */
export function parseSource(src: unknown): { topic: string; key: string } | null {
  if (typeof src !== "string") return null;
  const i = src.indexOf(".");
  if (i < 1) return null;
  const ns = src.slice(0, i);
  const key = src.slice(i + 1);
  if (!ID.test(ns) || !KEY.test(key)) return null;
  return { topic: `ext.${ns}`, key };
}

/** Topics one widget needs, including pushed values and add-on data. */
export function widgetTopics(w: Widget): string[] {
  if (w.kind === "value") {
    const s = parseSource(w.config.source);
    return s ? [s.topic] : [];
  }
  if (w.kind === "addon") {
    const a = w.config.addon;
    return typeof a === "string" && ID.test(a) ? ["addons", `ext.${a}`] : ["addons"];
  }
  if (w.kind === "deskbot" || w.kind === "pet") {
    const on = (k: string) => w.config[k] !== false;
    return [...(on("follow") ? ["pointer"] : []), ...(on("breaks") ? ["sitting"] : []), ...(w.kind === "deskbot" && on("pc_moods") ? ["cpu", "media"] : [])];
  }
  return WIDGET_TOPICS[w.kind] ?? [];
}

/** True when a widget has nothing to show (for "hide when empty"). Add-on
 * widgets report it themselves (`addonEmpty`). */
export function isEmpty(w: Widget, data: Record<string, unknown>, addonEmpty?: boolean): boolean {
  const d = data as Record<string, any>;
  switch (w.kind) {
    case "value": {
      const s = parseSource(w.config.source);
      const v = s ? d[s.topic]?.[s.key] : undefined;
      return v === undefined || v === null || v === "";
    }
    case "media":
      return !d.media?.title;
    case "ai_sessions":
      return !d.ai_sessions?.sessions?.length;
    case "ai_prompts":
      return !(d.ai_prompts?.prompts ?? []).some((p: { expires_ms: number }) => p.expires_ms > Date.now());
    case "processes":
      return !d.procs_top?.procs?.length;
    case "text":
      return !String(w.config.text ?? "").trim();
    case "addon":
      return addonEmpty === true;
    default:
      return false;
  }
}

/** Display text for a pushed value. */
export function formatValue(v: unknown, decimals?: unknown, unit?: unknown): string {
  let s: string;
  if (typeof v === "number") {
    const dp = typeof decimals === "number" && decimals >= 0 && decimals <= 6 ? decimals : undefined;
    s = dp !== undefined ? v.toFixed(dp) : String(Math.round(v * 100) / 100);
  } else if (typeof v === "boolean") s = v ? "On" : "Off";
  else if (typeof v === "string") s = v;
  else s = JSON.stringify(v);
  if (s.length > 200) s = s.slice(0, 200) + "…";
  return typeof unit === "string" && unit ? `${s} ${unit}` : s;
}

/** Topics needed on every page: AI prompts show as a banner on any page
 * when the layout has a prompts widget somewhere. */
export function layoutTopics(layout: Layout | null | undefined, page: Page | undefined): string[] {
  const s = new Set(topicsFor(page));
  if (layout?.pages.some((p) => p.widgets.some((w) => w.kind === "ai_prompts"))) s.add("ai_prompts");
  return [...s].sort();
}

/** Compact token count: 950, 12.3k, 4.1M. */
export function formatTokens(n: number): string {
  if (n < 1000) return String(Math.round(n));
  if (n < 1_000_000) return `${(n / 1000).toFixed(n < 10_000 ? 1 : 0)}k`;
  return `${(n / 1_000_000).toFixed(n < 10_000_000 ? 1 : 0)}M`;
}

/** "HH:MM" window check that wraps past midnight. */
export function inWindow(now: Date, from: string, to: string): boolean {
  const m = (s: string) => {
    const [h, mm] = s.split(":").map(Number);
    return (h || 0) * 60 + (mm || 0);
  };
  const t = now.getHours() * 60 + now.getMinutes();
  const a = m(from);
  const b = m(to);
  return a <= b ? t >= a && t < b : t >= a || t < b;
}

export function formatBytes(n: number, digits = 1): string {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let i = 0;
  while (n >= 1024 && i < units.length - 1) {
    n /= 1024;
    i++;
  }
  return `${n.toFixed(i === 0 ? 0 : digits)} ${units[i]}`;
}

/** "352.8 KB/s" -> ["352.8", "KB/s"], so the unit can wrap under the number in narrow tiles. */
export function splitValue(v: string): string[] {
  const m = /^(-?[\d.,]+)\s+(\S.*)$/.exec(v);
  return m ? [m[1], m[2]] : [v];
}

export function formatRate(bps: number): string {
  return `${formatBytes(bps)}/s`;
}

export function formatDuration(s: number): string {
  s = Math.max(0, Math.floor(s));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  const sec = s % 60;
  const mm = String(m).padStart(h ? 2 : 1, "0");
  return h ? `${h}:${mm}:${String(sec).padStart(2, "0")}` : `${mm}:${String(sec).padStart(2, "0")}`;
}
