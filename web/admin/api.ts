// Admin API client. Same-origin only; the session cookie is HttpOnly.

import { signal } from "@preact/signals";

export interface Link { url: string; svg: string }
export interface PendingPair { id: string; name: string; user_agent: string; ip: string; check_code: string; created_at: number }
export interface Approval { id: string; device_id: string; device_name: string; ability: string; label: string; action: string; created_at: number }
export interface Device {
  id: string; name: string; user_agent: string; paired_at: number; last_seen: number; last_ip: string; online: boolean;
  grants: Record<string, "allow" | "deny">;
  orientation?: "landscape" | "portrait" | "auto";
  screen?: { w: number; h: number; dpr: number; insets: [number, number, number, number] } | null;
}
export interface AbilityInfo { id: string; label: string; risky: boolean }
export interface UpdateStatus {
  configured: boolean; os: string; auto: boolean | null; last_check: number;
  busy: "checking" | "downloading" | "installing" | "restarting" | null; percent: number; error: string | null;
  result: { ok: boolean; from: string; to: string } | null;
  blocked: "homebrew" | "scoop" | "winget" | "package_manager" | "not_writable" | "no_build" | null;
  available: { version: string; notes: string; page: string; size: number | null; skipped: boolean } | null;
}
export interface Status {
  pc_name: string; version: string; boot: number; port: number; urls: string[]; fingerprint: string; cert_sha256: string;
  paused: boolean; allow_vpn: boolean; autostart?: boolean; bookmark?: string | null; trusted_subnets: string[];
  trustable: { iface: string; ip: string; subnet: string; trusted: boolean }[];
  offer: { expires_at: number; links: Link[] } | null;
  obs: {
    enabled: boolean; port: number; has_password: boolean;
    status: { state: "off" | "connecting" | "connected" | "error"; error?: string; streaming?: boolean; recording?: boolean; rec_paused?: boolean; virtualcam?: boolean; scene?: string; scenes?: string[] };
  };
  pending: PendingPair[]; approvals: Approval[]; devices: Device[]; abilities: AbilityInfo[]; server_time: number;
  update?: UpdateStatus;
  setup?: { kind: "installed" | "portable" | "bare" | "homebrew" | "scoop" | "winget" | "package_manager"; os: string };
}

export const status = signal<Status | null>(null);
export const loggedOut = signal(false);
/** Server clock minus ours, for countdowns. */
export let clockSkew = 0;

function accept(s: Status) {
  clockSkew = s.server_time - Date.now();
  status.value = s;
}

async function handle(r: Response): Promise<Status | null> {
  if (r.status === 401) {
    loggedOut.value = true;
    return null;
  }
  if (!r.ok) return null;
  const s = (await r.json()) as Status;
  // Some calls only answer "ok"; the long poll brings the news then.
  if (!s.server_time) return null;
  accept(s);
  return s;
}

export async function post(path: string, body: unknown = {}): Promise<Status | null> {
  const r = await fetch(path, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    credentials: "same-origin",
    body: JSON.stringify(body),
  });
  return handle(r);
}

export async function refresh(): Promise<void> {
  await handle(await fetch("/api/status", { credentials: "same-origin", cache: "no-store" }));
}

export async function login(token: string): Promise<boolean> {
  const r = await fetch("/api/login", {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    credentials: "same-origin",
    body: JSON.stringify({ token }),
  });
  return r.ok;
}

/** Signed out: asks Dockmo to open this page, signed in, in the default browser. */
export async function askToOpen(): Promise<boolean> {
  try {
    return (await fetch("/api/open", { method: "POST", credentials: "same-origin" })).ok;
  } catch {
    return false;
  }
}

/** Long-poll loop: the server answers when something changes. */
export async function watch(): Promise<void> {
  for (;;) {
    try {
      const r = await fetch("/api/wait", { credentials: "same-origin", cache: "no-store" });
      if (r.status === 401) {
        loggedOut.value = true;
        return;
      }
      if (r.ok) accept((await r.json()) as Status);
      else await new Promise((res) => setTimeout(res, 2000));
    } catch {
      await new Promise((res) => setTimeout(res, 2000));
    }
  }
}
