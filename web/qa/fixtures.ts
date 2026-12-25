// Sample data and cell sizes for the theme check. Not shipped.
// Every widget kind in panel/widgets.tsx needs an entry in CELLS: the check
// fails for a kind without one, so new widgets get covered.
import { sampleThemes } from "../preview/fixtures.ts";
import type { Layout, Widget } from "../shared/layout.ts";
import { sampleData } from "../preview/fixtures.ts";

export const NOW = Date.parse("2026-12-21T10:42:00-06:00");
const H = 3600_000;
const sess = (id: string, tool: string, project: string, state: string, ago: number) => ({
  id, tool, project, model: "model-x", started_ms: NOW - 2 * H, last_ms: NOW - ago, turns: 14, context_tokens: 90000, state,
  tokens: { input: 120000, output: 34000, cache_read: 900000, cache_write: 40000 },
});
const quota = (tool: string, window: string, pct: number, len: number, forecast: number | null) => ({
  tool, window, used_pct: pct, used_tokens: null, limit_tokens: null, started_ms: NOW - len / 3, resets_at_ms: NOW + (len * 2) / 3,
  burn_per_hour: 10, forecast_pct: forecast, runs_out_ms: forecast && forecast > 100 ? NOW + H : null, source: "reported",
});
const proc = (pid: number, name: string, cpu: number, mem: number) => ({ pid, name, cpu, mem, start: pid });

/** Local "YYYY-MM-DDTHH:MM:SS" for `h` hours from now. */
function localIso(h: number): string {
  const d = new Date(Date.now() + h * H);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}:00`;
}

export const QA_DATA: Record<string, unknown> = {
  ...sampleData,
  cpu: { usage: 87, cores: [90, 80, 85, 92, 70, 88, 91, 83], mhz: 4200, name: "Ryzen 7", temp_c: 78 },
  ram: { used: 29 * 2 ** 30, total: 32 * 2 ** 30, swap_used: 0, swap_total: 8 * 2 ** 30 },
  gpu: [{ name: "RTX 4070", usage: 64, mem_used: 7 * 2 ** 30, mem_total: 12 * 2 ** 30, temp_c: 66, power_w: 142 }],
  disk: [
    { name: "C", mount: "C:", used: 420e9, total: 1000e9, read_bps: 0, write_bps: 0 },
    { name: "D", mount: "D:", used: 940e9, total: 1000e9, read_bps: 0, write_bps: 0 },
  ],
  net: { rx_bps: 4.2e6, tx_bps: 380e3 },
  ping: { target: "1.1.1.1", ms: 14 },
  system: { hostname: "studio-pc", os: "Windows 11", uptime_s: 3 * 86400 + 7200 },
  mixer: { caps: { per_app: true, meters: true }, master: { level: 42, muted: false, exact: true }, apps: [
    { id: "a", name: "Music", pid: 1, level: 70, muted: false }, { id: "b", name: "Browser", pid: 2, level: 35, muted: true } ] },
  levels: { out: 0.6, in: 0.3, apps: { a: 0.7, b: 0.1 } },
  mic: { level: 80, muted: false, ptt: false },
  audio_devices: { can_switch: true, outputs: [{ id: "o1", name: "Speakers", default: true }, { id: "o2", name: "Headphones", default: false }], inputs: [{ id: "i1", name: "USB mic", default: true }] },
  procs_top: { procs: [proc(1, "chrome", 34, 1.2e9), proc(2, "code", 12, 800e6), proc(3, "obs", 8, 500e6)] },
  procs: { total: 3, procs: [proc(1, "chrome", 34, 1.2e9), proc(2, "code", 12, 800e6), proc(3, "obs", 8, 500e6)] },
  obs: { state: "connected", streaming: true, recording: true, rec_paused: false, virtualcam: true, scene: "Main", scenes: ["Main", "Chat", "Be right back"] },
  ai_sessions: { read_logs: true, tools: ["claude", "codex"], sessions: [
    sess("1", "claude", "dockmo", "working", 5_000), sess("2", "codex", "site", "waiting", 60_000), sess("3", "claude", "notes", "idle", 900_000), sess("4", "cursor", "old", "ended", 5 * H) ] },
  ai_usage: { read_logs: true, quotas: [
    quota("claude", "5 hour", 46, 5 * H, 70), quota("claude", "week", 93, 7 * 86400_000, 120),
    quota("codex", "5 hour", 12, 5 * H, 20), quota("codex", "week", 61, 7 * 86400_000, 90) ] },
  ai_prompts: { prompts: [
    { id: "p1", tool: "claude", kind: "permission", session_id: "1", project: "dockmo", title: "run a command", detail: "npm test -- --watch", questions: [], created_ms: NOW, expires_ms: Date.now() + 3600_000 },
    { id: "p2", tool: "codex", kind: "question", session_id: "2", project: "site", title: "", detail: "", created_ms: NOW, expires_ms: Date.now() + 3600_000,
      questions: [{ question: "Which port?", header: "Setup", options: ["3000", "8080"], multi: false }] },
  ] },
  ed_store: {
    "count.g.counter-0": 7,
    "notes.g.notes-0": "Pick up parcel\nCall Sam about Friday\nRenew licence",
    "list.g.checklist-0": [{ id: "a", t: "Water plants", d: true }, { id: "b", t: "Send invoice", d: false }, { id: "c", t: "Book dentist", d: false }],
  },
  ed_agenda: { configured: true, events: [
    { title: "Standup", start: localIso(1), end: null, all_day: false, location: "Room 2" },
    { title: "Design review", start: localIso(26), end: null, all_day: false, location: "" },
    { title: "Holiday", start: localIso(50).slice(0, 10), end: null, all_day: true, location: "" } ] },
  ed_photos: { albums: [] },
  ed_weather: { temp: 14, unit: "C", code: 3, feels: 12, wind: 18, humidity: 71, days: [
    { date: "2026-12-21", code: 3, max: 15, min: 8 }, { date: "2026-12-22", code: 61, max: 12, min: 7 },
    { date: "2026-12-23", code: 0, max: 16, min: 6 }, { date: "2026-12-24", code: 2, max: 14, min: 9 }, { date: "2026-12-25", code: 45, max: 11, min: 5 } ] },
  ed_radio: { stations: [{ name: "Groove Salad" }, { name: "Lofi Beats" }] },
  ed_air: { us_aqi: 72, pm2_5: 18.4, pm10: 31.2, ozone: 54 },
  ed_news: { items: [{ title: "A new open-source database engine ships", points: 482 }, { title: "Show: a tiny home dashboard", points: 211 }, { title: "Why small tools last", points: 96 }] },
  ed_rates: { base: "USD", date: "2026-12-21", rates: [{ code: "EUR", rate: 0.9412 }, { code: "GBP", rate: 0.7893 }, { code: "JPY", rate: 156.21 }] },
  "ext.demo": { temp: 21.456, label: "ok" },
  addons: [],
  ha: { state: "ok", items: { "g/ha_entity-0": { name: "Living room", state: "on", on: true, tap: true } } },
  mqtt: { state: "ok", items: { "g/mqtt-0": { name: "Garage", value: "closed", unit: "" } } },
  printers: { state: "ok", printers: [{ id: "p1", name: "Voron", state: "printing", progress: 42, file: "bracket.gcode", eta_s: 3100, nozzle: 210, nozzle_target: 215, bed: 60, bed_target: 60 }] },
  jellyfin: { state: "ok", sessions: [{ id: "j1", user: "sam", device: "TV", title: "Pilot", series: "Show", paused: false, pos_s: 600, len_s: 2700 }] },
  sites: { state: "ok", sites: [{ name: "example.com", up: true, code: 200, ms: 84 }, { name: "api.example.com", up: false, code: 503 }] },
  github: { state: "ok", reviews: [{ repo: "me/app", number: 12, title: "Fix login", author: "sam" }], runs: [{ repo: "me/app", name: "ci", branch: "main", state: "success" }, { repo: "me/site", name: "ci", branch: "main", state: "running" }], stars: [{ repo: "me/app", stars: 128 }] },
  gitea: { state: "ok", reviews: [], runs: [{ repo: "lab/infra", state: "failure" }], stars: [{ repo: "lab/infra", stars: 9 }] },
  containers: { state: "ok", containers: [{ id: "c1", name: "nginx", image: "nginx", state: "running", status: "Up 3 days" }, { id: "c2", name: "db", image: "postgres", state: "exited", status: "Exited (0) 2h ago" }] },
};

type Cell = { w: number; h: number; config?: Record<string, unknown> };
const c = (w: number, h: number, config: Record<string, unknown> = {}): Cell => ({ w, h, config });
export const CELLS: Record<string, Cell[]> = {
  clock: [c(2, 2, {}), c(2, 1, { seconds: true })],
  analog_clock: [c(2, 2)],
  world_clock: [c(2, 2)],
  date: [c(2, 1)],
  timer: [c(2, 2, { minutes: 5 })],
  stopwatch: [c(2, 1)],
  pomodoro: [c(2, 2)],
  cpu: [c(1, 2, { style: "gauge" }), c(2, 1, { style: "chart" })],
  ram: [c(1, 2, { style: "gauge" }), c(2, 1, { style: "chart" })],
  gpu: [c(1, 2)],
  disk: [c(2, 1)],
  network: [c(2, 1)],
  ping: [c(1, 1)],
  system: [c(2, 1)],
  shortcut: [c(1, 1, { label: "Terminal", icon: "terminal" }), c(1, 1, { label: "Red", icon: "lock", color: "#c0392b" }), c(1, 1, { label: "Gold", icon: "moon", color: "#f1c40f" })],
  media: [c(2, 2), c(3, 3, { style: "large" })],
  volume: [c(2, 1)],
  mixer: [c(2, 2)],
  mic: [c(1, 2)],
  audio_devices: [c(2, 2)],
  processes: [c(2, 2)],
  text: [c(2, 1, { text: "Studio desk · 3 phones", size: "small" }), c(2, 1, { text: "Big text", size: "large" })],
  trackpad: [c(2, 2)],
  keyboard: [c(3, 2)],
  numpad: [c(2, 2)],
  dictation: [c(1, 1)],
  obs: [c(2, 2)],
  ai_sessions: [c(2, 2)],
  ai_usage: [c(1, 1, { tool: "claude" }), c(2, 1, { tool: "claude" }), c(2, 2, { tool: "codex" })],
  ai_limits: [c(3, 1)],
  ai_prompts: [c(3, 2)],
  word_clock: [c(2, 2, { label: "Home" })],
  night_clock: [c(2, 2)],
  countdown: [c(2, 1, { target: "2027-01-01", label: "New year" })],
  time_progress: [c(2, 2)],
  prayer_times: [c(2, 3, { lat: 21.4225, lon: 39.8262, method: "mwl" })],
  quick_timer: [c(2, 1)],
  counter: [c(2, 2, { label: "Water", goal: 8 })],
  breathing: [c(2, 2)],
  deskbot: [c(3, 2), c(2, 2, { face: "kit" }), c(2, 2, { face: "patch" }), c(2, 2, { face: "echo" })],
  pet: [c(3, 2), c(2, 2, { topper: "santa", wear: "scarf", scene: "night" })],
  quotes: [c(2, 1)],
  notes: [c(2, 2, { label: "Notes" })],
  checklist: [c(2, 2, { label: "Today" })],
  photo_frame: [c(2, 2), c(2, 2, { frame: "oak" })],
  agenda: [c(3, 2)],
  sun_moon: [c(2, 2, { lat: 51.5, lon: -0.12 })],
  radio: [c(2, 1)],
  air_quality: [c(2, 1)],
  weather: [c(2, 2)],
  news: [c(3, 2)],
  rates: [c(2, 2)],
  value: [c(1, 1, { source: "demo.temp", label: "Temp", unit: "C", decimals: 1 }), c(1, 2, { source: "demo.temp", label: "Temp", style: "gauge", max: 40 })],
  addon: [c(2, 2, { addon: "demo", widget: "main" })],
  ha_entity: [c(2, 1, { label: "Living room", icon: "lock" })],
  mqtt: [c(2, 1, { label: "Garage" })],
  printer: [c(2, 2)],
  jellyfin: [c(3, 2)],
  sites: [c(2, 2)],
  github: [c(3, 2)],
  gitea: [c(3, 2)],
  containers: [c(3, 2)],
  wol: [c(1, 1, { label: "Wake NAS" })],
  osc: [c(1, 1, { label: "Cue 1", icon: "play" })],
};

/** One page, every widget (and variant) packed left to right. */
export function galleryLayout(kinds: string[], look: string, theme: string, highContrast: boolean): Layout {
  const COLS = 8;
  const widgets: Widget[] = [];
  let x = 0, y = 0, rowH = 0;
  for (const kind of kinds) {
    (CELLS[kind] ?? [c(2, 2)]).forEach((cell, i) => {
      if (x + cell.w > COLS) { x = 0; y += rowH; rowH = 0; }
      widgets.push({ id: `${kind}-${i}`, kind, x, y, w: cell.w, h: cell.h, config: cell.config ?? {} });
      x += cell.w; rowH = Math.max(rowH, cell.h);
    });
  }
  const rows = y + rowH;
  return {
    version: 1, home: "g",
    pages: [{ id: "g", name: "Gallery", cols: COLS, rows, widgets }],
    settings: {
      theme: theme as Layout["settings"]["theme"], look, themes: sampleThemes, idle_home_s: 0, night_dim: false, night_from: "22:00", night_to: "07:00",
      night_level: 0.35, pixel_shift: false, large_text: false, high_contrast: highContrast, accent: "",
    },
  };
}
