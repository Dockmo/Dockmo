// Live preview of the dock in the layout editor: the real panel (Desk View)
// in a frame sized like the chosen screen, scaled down to fit. A paired
// phone's own reported size, pixel ratio and safe areas can be picked.

import { useEffect, useRef, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import { status } from "./api.ts";

interface Target {
  key: string;
  label: string;
  w: number;
  h: number;
  dpr: number;
  insets: [number, number, number, number];
  frame: "phone" | "tablet" | "monitor";
}

const PRESETS: Target[] = [
  { key: "phone-l", label: "preview.phoneLandscape", w: 844, h: 390, dpr: 3, insets: [0, 47, 21, 47], frame: "phone" },
  { key: "phone-p", label: "preview.phonePortrait", w: 390, h: 844, dpr: 3, insets: [47, 0, 34, 0], frame: "phone" },
  { key: "tablet", label: "preview.tablet", w: 1180, h: 820, dpr: 2, insets: [24, 0, 20, 0], frame: "tablet" },
  { key: "monitor", label: "preview.monitor", w: 1920, h: 1080, dpr: 1, insets: [0, 0, 0, 0], frame: "monitor" },
];

export function Preview(props: { pageId: string }) {
  const [key, setKey] = useState("phone-l");
  const [open, setOpen] = useState(true);
  const box = useRef<HTMLDivElement>(null);
  const frame = useRef<HTMLIFrameElement>(null);
  const [boxW, setBoxW] = useState(600);

  const devices: Target[] = (status.value?.devices ?? [])
    .filter((d) => d.screen && d.user_agent !== "dockmo-desk-view")
    .map((d) => {
      const s = d.screen!;
      return {
        key: `dev-${d.id}`,
        label: d.name,
        w: s.w,
        h: s.h,
        dpr: s.dpr || 1,
        insets: s.insets ?? [0, 0, 0, 0],
        frame: Math.min(s.w, s.h) >= 600 ? "tablet" : "phone",
      };
    });
  const all = [...devices, ...PRESETS];
  const target = all.find((x) => x.key === key) ?? PRESETS[0];

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setBoxW(el.clientWidth));
    ro.observe(el);
    return () => ro.disconnect();
  }, [open]);

  // Follow the page being edited.
  const sendPage = () =>
    frame.current?.contentWindow?.postMessage({ t: "dockmo-preview", page: props.pageId, insets: target.insets }, location.origin);
  useEffect(sendPage, [props.pageId, target.key]);

  // Start on the page being edited; later changes go by message, without a reload.
  const [src] = useState(() => `/desk/?preview=1&page=${encodeURIComponent(props.pageId)}`);
  const pad = target.frame === "monitor" ? 14 : 12;
  const outerW = target.w + pad * 2;
  const outerH = target.h + pad * 2;
  const scale = Math.min(1, (boxW - 8) / outerW, Math.max(200, Math.min(440, innerHeight * 0.34)) / outerH);

  return (
    <section class="card preview" aria-labelledby="pv-h">
      <div class="row spread">
        <h3 id="pv-h">{t("preview.title")}</h3>
        <div class="row">
          <label class="inline-select">
            <span class="muted small">{t("preview.screen")}</span>
            <select value={target.key} onChange={(e) => setKey((e.target as HTMLSelectElement).value)}>
              {devices.length ? (
                <optgroup label={t("preview.yourDevices")}>
                  {devices.map((d) => (
                    <option value={d.key}>{d.label} ({d.w}×{d.h})</option>
                  ))}
                </optgroup>
              ) : null}
              <optgroup label={t("preview.sizes")}>
                {PRESETS.map((p) => (
                  <option value={p.key}>{t(p.label)} ({p.w}×{p.h})</option>
                ))}
              </optgroup>
            </select>
          </label>
          <button class="btn" onClick={() => setOpen(!open)} aria-expanded={open}>
            {open ? t("preview.hide") : t("preview.show")}
          </button>
        </div>
      </div>
      {open ? (
        <div class="preview-box" ref={box}>
          <div
            class={`device-frame ${target.frame}`}
            ref={(el) => {
              if (!el) return;
              el.style.setProperty("--fw", `${outerW}px`);
              el.style.setProperty("--fh", `${outerH}px`);
              el.style.setProperty("--pad", `${pad}px`);
              el.style.setProperty("--scale", String(scale));
              el.style.setProperty("--sw", `${target.w}px`);
              el.style.setProperty("--sh", `${target.h}px`);
              el.style.setProperty("--in-t", `${target.insets[0]}px`);
              el.style.setProperty("--in-r", `${target.insets[1]}px`);
              el.style.setProperty("--in-b", `${target.insets[2]}px`);
              el.style.setProperty("--in-l", `${target.insets[3]}px`);
            }}
          >
            <div class="device-screen">
              <iframe ref={frame} title={t("preview.title")} src={src} onLoad={() => setTimeout(sendPage, 600)} />
              {target.insets.some((v) => v > 0) ? <div class="safe-overlay" aria-hidden="true" /> : null}
            </div>
          </div>
          <p class="muted small">{t("preview.note", { dpr: String(target.dpr) })}</p>
        </div>
      ) : null}
    </section>
  );
}
