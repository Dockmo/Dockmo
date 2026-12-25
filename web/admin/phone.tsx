// "Open on phone": a QR code of the dock's address, and a direct open on an
// Android phone connected with USB debugging.

import { signal } from "@preact/signals";
import { useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import type { Link } from "./api.ts";

type UsbState = "busy" | "opened" | "no_adb" | "no_phone" | "not_allowed" | "failed";
const links = signal<Link[] | null>(null);
const usb = signal<{ state: UsbState; phones: string[] }>({ state: "busy", phones: [] });

async function openByUsb(url: string) {
  usb.value = { state: "busy", phones: [] };
  try {
    const r = await fetch("/api/phone/open", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify({ url }),
    });
    if (!r.ok) throw new Error(String(r.status));
    usb.value = await r.json();
  } catch {
    usb.value = { state: "failed", phones: [] };
  }
}

/** Shows the card and tries the USB way at the same time. */
export async function openOnPhone(): Promise<void> {
  try {
    const r = await fetch("/api/phone/links", { credentials: "same-origin", cache: "no-store" });
    if (!r.ok) return;
    links.value = ((await r.json()) as { links: Link[] }).links;
  } catch {
    return;
  }
  requestAnimationFrame(() => document.getElementById("open-phone")?.scrollIntoView({ block: "nearest" }));
  await openByUsb(links.value[0].url);
}

export function OpenOnPhone() {
  const [pick, setPick] = useState(0);
  const all = links.value;
  if (!all) return null;
  const link = all[Math.min(pick, all.length - 1)];
  const { state, phones } = usb.value;
  return (
    <section class="card pairing" id="open-phone" aria-labelledby="phone-h">
      <h2 id="phone-h">{t("admin.phone.title")}</h2>
      <div class="pair-grid">
        <img class="qr" src={`data:image/svg+xml;charset=utf-8,${encodeURIComponent(link.svg)}`} alt={link.url} width={240} height={240} />
        <div class="stack">
          <p role="status">
            <strong>{t(`admin.phone.usb.${state}`, { phones: phones.join(", ") })}</strong>
          </p>
          <p>{t("admin.phone.scan")}</p>
          <code class="link">{link.url}</code>
          {all.length > 1 ? (
            <label class="row">
              <span>{t("admin.pair.other")}</span>
              <select value={pick} onChange={(e) => setPick(Number((e.target as HTMLSelectElement).value))}>
                {all.map((l, i) => (
                  <option value={i}>{l.url}</option>
                ))}
              </select>
            </label>
          ) : null}
          <p class="muted small">{t("admin.phone.home")}</p>
          <details class="tips">
            <summary>{t("admin.phone.usb.title")}</summary>
            <p>{t("admin.phone.usb.help")}</p>
          </details>
          <div class="row">
            <button class="btn" disabled={state === "busy"} onClick={() => openByUsb(link.url)}>
              {t("admin.phone.usb.again")}
            </button>
            <button class="btn" onClick={() => (links.value = null)}>
              {t("admin.phone.close")}
            </button>
          </div>
        </div>
      </div>
    </section>
  );
}
