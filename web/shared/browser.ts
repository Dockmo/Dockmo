// Rough browser detection, only to pick the right help text.

export type BrowserKind = "ios-safari" | "ios-other" | "android-chrome" | "samsung" | "firefox" | "desktop" | "other";

export function detectBrowser(ua: string = navigator.userAgent, touchPoints = navigator.maxTouchPoints || 0): BrowserKind {
  const iPadOS = /Macintosh/.test(ua) && touchPoints > 1;
  const ios = /iPhone|iPad|iPod/.test(ua) || iPadOS;
  if (ios) return /CriOS|FxiOS|EdgiOS/.test(ua) ? "ios-other" : "ios-safari";
  if (/SamsungBrowser/.test(ua)) return "samsung";
  if (/Firefox|FxiOS/.test(ua)) return "firefox";
  if (/Android/.test(ua) && /Chrome/.test(ua)) return "android-chrome";
  if (!/Mobile|Android/.test(ua)) return "desktop";
  return "other";
}

/** A friendly default device name, e.g. "Android phone". */
export function defaultDeviceName(ua: string = navigator.userAgent, touchPoints = navigator.maxTouchPoints || 0): string {
  if (/iPad/.test(ua) || (/Macintosh/.test(ua) && touchPoints > 1)) return "iPad";
  if (/iPhone/.test(ua)) return "iPhone";
  if (/Android/.test(ua)) return /Mobile/.test(ua) ? "Android phone" : "Android tablet";
  return "Browser";
}
