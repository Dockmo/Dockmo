// Full screen for the dock. Browsers only allow it from a tap, and phones
// drop it when you leave the browser, so the dock offers a way back.

import { signal } from "@preact/signals";
import { lock, readHeld } from "./orientation.ts";

// iPads before iPadOS 16.4 only have the webkit names.
type Doc = Document & { webkitFullscreenElement?: Element | null };
type El = HTMLElement & { webkitRequestFullscreen?: () => void };

const isFull = () => !!(document.fullscreenElement ?? (document as Doc).webkitFullscreenElement);

let was = false;
/** True when the dock was full screen and no longer is. */
export const lostFullscreen = signal(false);

function check() {
  const full = isFull();
  if (full) was = true;
  lostFullscreen.value = was && !full;
}
document.addEventListener("fullscreenchange", check);
document.addEventListener("webkitfullscreenchange", check);
// Changes made while the page was in the background can go unreported.
document.addEventListener("visibilitychange", () => {
  if (document.visibilityState !== "visible") return;
  check();
  readHeld();
});

/** Call from a tap handler. */
export async function goFullscreen(): Promise<void> {
  const el = document.documentElement as El;
  try {
    if (el.requestFullscreen) await el.requestFullscreen({ navigationUI: "hide" });
    else el.webkitRequestFullscreen?.();
    await lock();
  } catch {
    /* iPhone Safari has no full screen for pages */
  }
}
