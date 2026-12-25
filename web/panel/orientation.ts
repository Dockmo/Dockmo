// Dock orientation, chosen per device on the PC: landscape (default),
// portrait or auto. Android Chrome can lock the screen while in full screen.
// Where locking isn't allowed (iPhone Safari, Firefox, not full screen) and
// the phone is held the other way, the dock is turned with CSS instead.

import { computed, signal } from "@preact/signals";

export type Orientation = "landscape" | "portrait" | "auto";

export const wanted = signal<Orientation>("landscape");
const portrait = matchMedia("(orientation: portrait)");
const heldPortrait = signal(portrait.matches);
/** Reads how the phone is held again (a turn can be missed in the background). */
export function readHeld() {
  heldPortrait.value = portrait.matches;
}
portrait.addEventListener?.("change", readHeld);
window.addEventListener("resize", readHeld);

/** True when the dock is drawn turned 90° to match the wanted orientation. */
export const rotated = computed(
  () => (wanted.value === "landscape" && heldPortrait.value) || (wanted.value === "portrait" && !heldPortrait.value),
);

/** Portrait as the dock sees it (after any CSS turn). */
export const dockPortrait = computed(() => (wanted.value === "auto" ? heldPortrait.value : wanted.value === "portrait"));

rotated.subscribe((r) => document.documentElement.classList.toggle("rotated", r));

export function setWanted(o: Orientation | undefined) {
  // The editor preview frame already has the device's shape.
  if (new URLSearchParams(location.search).has("preview")) o = "auto";
  wanted.value = o === "portrait" || o === "auto" ? o : "landscape";
  void lock();
}

/** Ask the browser to lock the screen (works in full screen on Android). */
export async function lock(): Promise<void> {
  const so = screen.orientation as ScreenOrientation & { lock?: (o: string) => Promise<void>; unlock?: () => void };
  try {
    if (wanted.value === "auto") so.unlock?.();
    else if (document.fullscreenElement && so.lock) await so.lock(wanted.value);
  } catch {
    /* not allowed here: the CSS turn covers it */
  }
}
