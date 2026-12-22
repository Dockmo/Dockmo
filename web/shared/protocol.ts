// WebSocket messages. Keep in sync with crates/dockmo-core/src/protocol.rs.

import type { Layout } from "./layout.ts";

export const PROTOCOL_VERSION = 1;

export type ClientMsg =
  | { t: "ping"; n: number }
  | { t: "sub"; topics: string[] }
  | { t: "action"; req: number; action: string; args?: unknown; held_ms?: number }
  | { t: "screen"; w: number; h: number; dpr: number; insets: [number, number, number, number] };

export type NoteLevel = "info" | "success" | "warning" | "error";

export type ServerMsg =
  | { t: "hello"; v: number; boot: number; device_id: string; device_name: string; pc_name: string; orientation?: "landscape" | "portrait" | "auto" }
  | { t: "device"; orientation: "landscape" | "portrait" | "auto" }
  | { t: "pong"; n: number; server: number }
  | { t: "result"; req: number; ok: boolean; error?: string; data?: unknown }
  | { t: "layout"; layout: Layout }
  | { t: "data"; topic: string; value: unknown }
  | { t: "approval"; req: number; state: "waiting" }
  | { t: "goto"; page: string; back: boolean; countdown_s: number; reason: string }
  | { t: "notify"; title: string; body: string; level: NoteLevel }
  | { t: "sleeping" }
  | { t: "paused" }
  | { t: "revoked" };

export interface Info {
  app: string;
  version: string;
  protocol: number;
  pc_name: string;
  boot: number;
  fingerprint: string;
  cert_sha256: string;
  paired: boolean;
  device_name: string | null;
  paused: boolean;
  server_time: number;
  /** Desk View on this PC (no pairing). */
  desk?: boolean;
}
