// Realistic sample data for design previews. Not shipped.
import type { Layout } from "../shared/layout.ts";
import type { CustomTheme } from "../shared/theme.ts";

const sc = (id: string, x: number, y: number, label: string, icon: string) => ({ id, kind: "shortcut", x, y, w: 1, h: 1, config: { label, icon } });

const base = { font: "", glass: true, image: "", dim: 40, amount: 2 };
/** Made-up custom themes: two good ones and one with clashing colours on purpose. */
export const sampleThemes: CustomTheme[] = [
  { ...base, id: "forest", name: "Night train", base: "haze", bg: "#10141f", card: "#1d2436", fg: "#eef0f6", accent: "#f2a65a", radius: 18, backdrop: "glow", effect: "stars" },
  { ...base, id: "blossom", name: "Blossom", base: "sunday", bg: "#f6e7ea", card: "#fff8f7", fg: "#3a2229", accent: "#b8405e", radius: 32, backdrop: "glow", effect: "petals" },
  { ...base, id: "clash", name: "Clash", base: "instrument", bg: "#7a7a7a", card: "#ffff00", fg: "#808080", accent: "#7a7a00", radius: 0, backdrop: "dots", effect: "none", font: "mono" },
];

export function sampleLayout(look: string, theme: string): Layout {
  return {
    version: 1,
    home: "desk",
    pages: [
      {
        id: "desk",
        name: "Desk",
        cols: 6,
        rows: 4,
        widgets: [
          { id: "clock", kind: "clock", x: 0, y: 0, w: 2, h: 2, config: { seconds: false } },
          { id: "cpu", kind: "cpu", x: 2, y: 0, w: 1, h: 2, config: { style: "gauge" } },
          { id: "ram", kind: "ram", x: 3, y: 0, w: 1, h: 2, config: { style: "gauge" } },
          { id: "media", kind: "media", x: 4, y: 0, w: 2, h: 3, config: { style: "large" } },
          sc("s1", 0, 2, "Terminal", "terminal"),
          sc("s2", 1, 2, "Browser", "globe"),
          sc("s3", 2, 2, "Mail", "mail"),
          sc("s4", 3, 2, "Mute mic", "mic"),
          sc("s5", 0, 3, "Focus", "moon"),
          sc("s6", 1, 3, "Lock PC", "lock"),
          { id: "vol", kind: "volume", x: 2, y: 3, w: 2, h: 1, config: {} },
          { id: "clock2", kind: "text", x: 4, y: 3, w: 2, h: 1, config: { text: "Studio desk · 3 phones paired", size: "small" } },
        ],
      },
      { id: "music", name: "Music", cols: 6, rows: 4, widgets: [] },
      { id: "system", name: "System", cols: 6, rows: 4, widgets: [] },
    ],
    settings: {
      theme: theme as Layout["settings"]["theme"],
      look,
      themes: sampleThemes,
      idle_home_s: 0,
      night_dim: false,
      night_from: "22:00",
      night_to: "07:00",
      night_level: 0.35,
      pixel_shift: false,
      large_text: false,
      high_contrast: false,
      accent: "",
      profile: "custom",
      switch_countdown_s: 3,
    },
  };
}

export const sampleData = {
  cpu: { usage: 23.4, cores: [20, 31, 18, 25, 22, 27, 19, 24], mhz: 4200, name: "Ryzen 7 7700", temp_c: 52 },
  ram: { used: 19.6 * 2 ** 30, total: 32 * 2 ** 30, swap_used: 0, swap_total: 8 * 2 ** 30 },
  media: { title: "Slow Tide", artist: "Ana Vela", album: "Harbor Lights", app: "Music", playing: true, position_s: 94, duration_s: 247 },
  volume: { level: 42, muted: false, exact: true },
};
