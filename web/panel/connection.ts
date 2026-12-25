// WebSocket connection with heartbeat and automatic reconnect.
//
// Background tabs throttle timers (M0 finding), so the helper allows 90 s of
// silence and this side only gives up when its own ping goes unanswered for
// 10 s while the page is visible.

import { parseMouse, type Mouse } from "../shared/gaze.ts";
import { signal } from "@preact/signals";
import { backoffDelay } from "../shared/backoff.ts";
import { setWanted } from "./orientation.ts";
import type { ClientMsg, Info, NoteLevel, ServerMsg } from "../shared/protocol.ts";
import type { Layout } from "../shared/layout.ts";

export type ConnState =
  | { kind: "loading" }
  | { kind: "unreachable"; retryAt: number }
  | { kind: "not_paired" }
  | { kind: "connecting" }
  | { kind: "connected" }
  | { kind: "waiting"; retryAt: number }
  | { kind: "asleep"; retryAt: number }
  | { kind: "paused"; retryAt: number }
  | { kind: "revoked" };

/** Desk View on this PC is served under /desk/ on the settings listener. */
export const isDesk = location.pathname.startsWith("/desk/");
const BASE = isDesk ? "/desk" : "";
/** The settings page's live preview of the dock (Desk View in a frame). */
export const isPreview = isDesk && new URLSearchParams(location.search).has("preview");
/** Preview only: the page the settings editor is showing. */
export const previewPage = signal<string | null>(isPreview ? new URLSearchParams(location.search).get("page") : null);
/** Where the PC serves picture `n` of an album ("" = the first album). */
export const photoUrl = (album: string, n: number) => `${BASE}/api/photo/${encodeURIComponent(album || "-")}/${n}`;
const WS_SCHEME = location.protocol === "https:" ? "wss" : "ws";

export const conn = signal<ConnState>({ kind: "loading" });
export const info = signal<Info | null>(null);
export const pingMs = signal<number | null>(null);
export const pcName = signal<string>("");
export const layout = signal<Layout | null>(null);
/** Latest value per data topic. */
export const data = signal<Record<string, unknown>>({});
/** The PC's mouse. Kept out of `data`, because it changes 20 times a second
 * and would redraw every widget. */
export const mouse = signal<Mouse | null>(null);
/** Last failure of a streamed (fire-and-forget) input event. */
/** Latest automatic page switch request from the PC (rules, push API). */
export const gotoReq = signal<{ page: string; back: boolean; countdown_s: number; reason: string; at: number } | null>(null);
export interface Note {
  id: number;
  title: string;
  body: string;
  level: NoteLevel;
}
/** Notifications from the PC, newest last (at most 3 on screen). */
export const notes = signal<Note[]>([]);
let noteId = 0;
export function dismissNote(id: number) {
  notes.value = notes.value.filter((n) => n.id !== id);
}
/** Shows a message on the dock for a few seconds. */
export function showNote(title: string, body: string, level: NoteLevel) {
  if (notes.value.some((o) => o.title === title && o.body === body)) return;
  const n: Note = { id: ++noteId, title, body, level };
  notes.value = [...notes.value, n].slice(-3);
  setTimeout(() => dismissNote(n.id), level === "error" ? 12_000 : 6_000);
}
export const fireError = signal<{ error: string; detail?: string; at: number } | null>(null);
let pageTopics: string[] = [];
let wantTopics: string[] = [];
const extra = new Map<string, number>();

function applyTopics() {
  const merged = [...new Set([...pageTopics, ...extra.keys()])].sort();
  const same = merged.length === wantTopics.length && merged.every((t, i) => t === wantTopics[i]);
  wantTopics = merged;
  if (!same) send({ t: "sub", topics: merged });
}

/** Sets the data topics the visible page needs. */
export function subscribe(topics: string[]) {
  pageTopics = topics;
  applyTopics();
}

/** Temporarily adds a topic (e.g. while a sheet is open). Returns a function that removes it. */
export function addExtraTopic(topic: string): () => void {
  extra.set(topic, (extra.get(topic) ?? 0) + 1);
  applyTopics();
  let done = false;
  return () => {
    if (done) return;
    done = true;
    const n = (extra.get(topic) ?? 1) - 1;
    if (n <= 0) extra.delete(topic);
    else extra.set(topic, n);
    applyTopics();
  };
}

const PING_EVERY_MS = 5_000;
const PONG_DEADLINE_MS = 10_000;

type Pending = { resolve: (m: ServerMsg) => void; onWaiting?: () => void };

let ws: WebSocket | null = null;
let attempt = 0;
let retryTimer: number | undefined;
let pingTimer: number | undefined;
let lastPingSent = 0;
let lastPong = 0;
let pingN = 0;
let sleepingAnnounced = false;
let nextReq = 1;
const pending = new Map<number, Pending>();

export async function fetchInfo(): Promise<Info | null> {
  try {
    const r = await fetch(`${BASE}/api/info`, { cache: "no-store", credentials: "same-origin" });
    if (!r.ok) return null;
    const i = (await r.json()) as Info;
    info.value = i;
    pcName.value = i.pc_name;
    return i;
  } catch {
    return null;
  }
}

function schedule(kind: "unreachable" | "waiting" | "asleep" | "paused") {
  clearTimeout(retryTimer);
  const delay = kind === "paused" ? 10_000 : backoffDelay(attempt++);
  const retryAt = Date.now() + delay;
  conn.value = { kind, retryAt };
  retryTimer = window.setTimeout(start, delay);
}

/** Checks pairing state, then opens the socket. Safe to call any time. */
export async function start(): Promise<void> {
  clearTimeout(retryTimer);
  if (ws && (ws.readyState === WebSocket.OPEN || ws.readyState === WebSocket.CONNECTING)) return;
  const i = await fetchInfo();
  if (!i) {
    const prev = conn.value.kind;
    schedule(prev === "loading" || prev === "unreachable" ? "unreachable" : sleepingAnnounced ? "asleep" : "waiting");
    return;
  }
  if (!i.paired) {
    conn.value = conn.value.kind === "revoked" ? conn.value : { kind: "not_paired" };
    return;
  }
  if (i.paused) {
    schedule("paused");
    return;
  }
  open();
}

function open() {
  conn.value = { kind: "connecting" };
  const sock = new WebSocket(`${WS_SCHEME}://${location.host}${BASE}/ws`);
  ws = sock;
  sock.onopen = () => {
    attempt = 0;
    lastPong = Date.now();
    sleepingAnnounced = false;
    conn.value = { kind: "connected" };
    clearInterval(pingTimer);
    pingTimer = window.setInterval(heartbeat, PING_EVERY_MS);
    heartbeat();
    reportScreen();
  };
  sock.onmessage = (ev) => {
    let m: ServerMsg;
    try {
      m = JSON.parse(String(ev.data)) as ServerMsg;
    } catch {
      return;
    }
    onMessage(m);
  };
  sock.onclose = () => {
    if (ws !== sock) return;
    ws = null;
    clearInterval(pingTimer);
    for (const [, p] of pending) p.resolve({ t: "result", req: 0, ok: false, error: "disconnected" });
    pending.clear();
    pingMs.value = null;
    if (conn.value.kind === "revoked") return;
    // Find out why: not paired any more, paused, or just gone.
    void start();
  };
}

function onMessage(m: ServerMsg) {
  switch (m.t) {
    case "hello":
      pcName.value = m.pc_name;
      setWanted(m.orientation);
      break;
    case "device":
      setWanted(m.orientation);
      if (wantTopics.length) send({ t: "sub", topics: wantTopics });
      break;
    case "layout":
      layout.value = m.layout;
      break;
    case "data":
      if (m.topic === "pointer") {
        mouse.value = parseMouse(m.value);
        break;
      }
      data.value = { ...data.value, [m.topic]: m.value };
      break;
    case "pong":
      lastPong = Date.now();
      if (lastPingSent) pingMs.value = Date.now() - lastPingSent;
      break;
    case "result": {
      if (m.req === 0 && !m.ok) {
        const detail = (m.data as { detail?: string } | undefined)?.detail;
        fireError.value = { error: m.error ?? "error", detail, at: Date.now() };
        break;
      }
      const p = pending.get(m.req);
      if (p) {
        pending.delete(m.req);
        p.resolve(m);
      }
      break;
    }
    case "approval":
      pending.get(m.req)?.onWaiting?.();
      break;
    case "goto":
      gotoReq.value = { page: m.page, back: m.back, countdown_s: m.countdown_s, reason: m.reason, at: Date.now() };
      break;
    case "notify": {
      const n: Note = { id: ++noteId, title: m.title, body: m.body, level: m.level };
      notes.value = [...notes.value, n].slice(-3);
      if (m.level === "warning" || m.level === "error") navigator.vibrate?.(80);
      setTimeout(() => dismissNote(n.id), m.level === "error" ? 12_000 : 6_000);
      break;
    }
    case "sleeping":
      sleepingAnnounced = true;
      break;
    case "paused":
      break;
    case "revoked":
      conn.value = { kind: "revoked" };
      break;
  }
}

function heartbeat() {
  if (!ws || ws.readyState !== WebSocket.OPEN) return;
  const now = Date.now();
  if (document.visibilityState === "visible" && lastPingSent > lastPong && now - lastPingSent > PONG_DEADLINE_MS) {
    // Our ping went unanswered: the connection is dead even if the socket
    // hasn't noticed yet (Wi-Fi change, PC asleep).
    ws.close();
    return;
  }
  lastPingSent = now;
  send({ t: "ping", n: ++pingN });
}

function send(m: ClientMsg): boolean {
  if (!ws || ws.readyState !== WebSocket.OPEN) return false;
  ws.send(JSON.stringify(m));
  return true;
}

/** Sends an action ID; resolves with the result. `onWaiting` fires if the
 * PC has to approve it first. */
export function action(
  id: string,
  opts: { args?: unknown; heldMs?: number; onWaiting?: () => void } = {},
): Promise<Extract<ServerMsg, { t: "result" }>> {
  const req = nextReq++;
  return new Promise((resolve) => {
    pending.set(req, { resolve: resolve as (m: ServerMsg) => void, onWaiting: opts.onWaiting });
    if (!send({ t: "action", req, action: id, args: opts.args, held_ms: opts.heldMs })) {
      pending.delete(req);
      resolve({ t: "result", req, ok: false, error: "disconnected" });
    }
  });
}

/** Sends a streamed event (trackpad move, key) with no reply unless it fails. */
export function fire(id: string, args?: unknown): boolean {
  return send({ t: "action", req: 0, action: id, args });
}

export function retryNow() {
  attempt = 0;
  void start();
}

export async function unpair(): Promise<void> {
  try {
    await fetch("/api/unpair", { method: "POST", credentials: "same-origin" });
  } finally {
    ws?.close();
    conn.value = { kind: "not_paired" };
  }
}

// Coming back to the page: reconnect at once instead of waiting for backoff.
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState !== "visible") return;
  const k = conn.value.kind;
  if (k === "waiting" || k === "asleep" || k === "unreachable") retryNow();
  else heartbeat();
});
window.addEventListener("online", () => retryNow());

/** Safe-area insets (top, right, bottom, left) in CSS px, read from a probe. */
function insets(): [number, number, number, number] {
  const el = document.createElement("div");
  el.className = "safe-probe";
  document.body.appendChild(el);
  const cs = getComputedStyle(el);
  const v = [cs.paddingTop, cs.paddingRight, cs.paddingBottom, cs.paddingLeft].map((x) => Math.round(parseFloat(x) || 0));
  el.remove();
  return [v[0], v[1], v[2], v[3]];
}

/** Tells the PC the dock's size here, so its editor can preview this screen exactly. */
function reportScreen() {
  if (isPreview) return;
  const turned = document.documentElement.classList.contains("rotated") && document.documentElement.classList.contains("docked");
  const w = turned ? innerHeight : innerWidth;
  const h = turned ? innerWidth : innerHeight;
  send({ t: "screen", w: Math.round(w), h: Math.round(h), dpr: devicePixelRatio || 1, insets: insets() });
}
let screenTimer = 0;
const screenSoon = () => {
  clearTimeout(screenTimer);
  screenTimer = window.setTimeout(reportScreen, 800);
};
addEventListener("resize", screenSoon);
new MutationObserver(screenSoon).observe(document.documentElement, { attributes: true, attributeFilter: ["class"] });

// Preview: the settings page tells the frame which page to show.
if (isPreview) {
  document.documentElement.classList.add("preview");
  addEventListener("message", (e) => {
    if (e.origin !== location.origin || e.source !== parent) return;
    const d = e.data as { t?: string; page?: string; insets?: number[] };
    if (d?.t !== "dockmo-preview") return;
    if (typeof d.page === "string") previewPage.value = d.page;
    // Act out the previewed device's safe areas (env() is 0 in a frame).
    if (Array.isArray(d.insets) && d.insets.length === 4) {
      ["top", "right", "bottom", "left"].forEach((side, i) => {
        const v = Math.max(0, Math.min(400, Number(d.insets![i]) || 0));
        document.documentElement.style.setProperty(`--safe-${side}`, `${v}px`);
      });
    }
  });
}
