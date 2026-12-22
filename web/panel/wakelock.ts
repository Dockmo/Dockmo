// Keeps the screen on while the dock is open.
//
// 1. Screen Wake Lock API, requested from a user tap, and requested again
//    each time the page becomes visible (the browser drops it when hidden).
// 2. Fallback when it's missing or refused (iOS before 16.4): a muted,
//    looping, inline video file. M0 showed a canvas-stream video does NOT
//    keep Android awake, so this must be a real file (/keepawake.mp4, our
//    own 4 KB black clip). Not yet verified on an iPhone.

import { signal } from "@preact/signals";

export type WakeState = "off" | "wakelock" | "video" | "failed";
export const wake = signal<WakeState>("off");

type Sentinel = { released: boolean; release(): Promise<void>; addEventListener(t: "release", f: () => void): void };
type WakeLockApi = { request(type: "screen"): Promise<Sentinel> };

let wanted = false;
let sentinel: Sentinel | null = null;
let video: HTMLVideoElement | null = null;

function api(): WakeLockApi | null {
  const n = navigator as Navigator & { wakeLock?: WakeLockApi };
  return n.wakeLock ?? null;
}

async function tryWakeLock(): Promise<boolean> {
  const wl = api();
  if (!wl) return false;
  try {
    sentinel = await wl.request("screen");
    sentinel.addEventListener("release", () => {
      sentinel = null;
      if (wake.value === "wakelock") wake.value = "off";
    });
    stopVideo();
    wake.value = "wakelock";
    return true;
  } catch {
    return false;
  }
}

function ensureVideo(): HTMLVideoElement {
  if (video) return video;
  const v = document.createElement("video");
  v.src = "keepawake.mp4";
  v.muted = true;
  v.loop = true;
  v.playsInline = true;
  v.setAttribute("playsinline", "");
  v.setAttribute("muted", "");
  v.setAttribute("aria-hidden", "true");
  v.className = "keepawake-video";
  document.body.appendChild(v);
  video = v;
  return v;
}

async function tryVideo(): Promise<boolean> {
  try {
    await ensureVideo().play();
    wake.value = "video";
    return true;
  } catch {
    return false;
  }
}

function stopVideo() {
  if (video) {
    video.pause();
    video.remove();
    video = null;
  }
}

/** Call from a tap handler. */
export async function enableWake(): Promise<WakeState> {
  wanted = true;
  if (await tryWakeLock()) return wake.value;
  if (await tryVideo()) return wake.value;
  wake.value = "failed";
  return wake.value;
}

export async function disableWake(): Promise<void> {
  wanted = false;
  await sentinel?.release().catch(() => undefined);
  sentinel = null;
  stopVideo();
  wake.value = "off";
}

document.addEventListener("visibilitychange", () => {
  if (!wanted || document.visibilityState !== "visible") return;
  if (wake.value === "video" && video) {
    void video.play().catch(() => (wake.value = "failed"));
    return;
  }
  if (!sentinel) {
    void tryWakeLock().then((ok) => {
      if (!ok) void tryVideo().then((v) => (v ? undefined : (wake.value = "failed")));
    });
  }
});
