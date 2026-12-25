// v0.5 widgets: pushed values and add-on widgets.
//
// Add-on widgets run in <iframe sandbox="allow-scripts">: an opaque origin,
// so they can't read the panel's cookies, storage or socket. The server adds
// a CSP that limits them to their own files with no network access. They
// talk to the panel only by postMessage, and the panel forwards only:
//   in:  the add-on's own pushed values (ext.<id>) and the built-in topics
//        its manifest declares;
//   out: events its manifest declares (sent as addon.event, which needs
//        approval on the PC), and an "empty" flag for hide-when-empty.

import { signal } from "@preact/signals";
import { useEffect, useRef } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import { formatValue, parseSource, type Widget } from "../shared/layout.ts";
import { customTheme } from "../shared/look.ts";
import { derive } from "../shared/theme.ts";
import { action, addExtraTopic, data, isDesk, layout } from "./connection.ts";
import { Gauge } from "./widgets.tsx";

type Props = { w: Widget; page: string };

export interface AddonWidgetInfo {
  id: string;
  name: string;
  entry: string;
  w: number;
  h: number;
}
export interface AddonInfo {
  id: string;
  name: string;
  version: string;
  widgets: AddonWidgetInfo[];
  topics: string[];
  events: string[];
}

/** Add-on widgets that said they have nothing to show, by "page/widget". */
export const addonEmpty = signal<Record<string, boolean>>({});

const MAX_EVENT_BYTES = 2048;
const MAX_MSGS_PER_S = 20;

export function ValueWidget({ w }: Props) {
  const src = parseSource(w.config.source);
  const label = String(w.config.label ?? "");
  const values = src ? (data.value[src.topic] as Record<string, unknown> | undefined) : undefined;
  const v = src ? values?.[src.key] : undefined;
  if (!src) return <div class="empty">{t("value.no_source")}</div>;
  if (v === undefined || v === null) {
    return (
      <div class="stat">
        <span class="stat-label">{label || src.key}</span>
        <strong class="stat-value muted">–</strong>
      </div>
    );
  }
  const text = formatValue(v, w.config.decimals, w.config.unit);
  const max = typeof w.config.max === "number" && w.config.max > 0 ? w.config.max : 100;
  if (w.config.style === "gauge" && typeof v === "number") {
    return <Gauge value={v} max={max} label={label || src.key} text={text} />;
  }
  return (
    <div class="stat">
      <span class="stat-label">{label || src.key}</span>
      <strong class="stat-value">{text}</strong>
    </div>
  );
}

function themeInfo() {
  const s = layout.value?.settings;
  const mine = customTheme(s);
  // A theme someone made: add-ons see its accent and the style it is based on.
  if (mine) {
    const d = derive(mine);
    return { dark: d.scheme === "dark", accent: d.vars["--t-accent"], look: mine.base };
  }
  const dark =
    s?.theme === "dark" || s?.theme === "black" || (s?.theme !== "light" && matchMedia("(prefers-color-scheme: dark)").matches);
  return { dark, accent: s?.accent ?? "", look: s?.look ?? "" };
}

export function AddonWidget({ w, page }: Props) {
  const frame = useRef<HTMLIFrameElement>(null);
  const addons = data.value.addons as AddonInfo[] | undefined;
  const addonId = String(w.config.addon ?? "");
  const a = addons?.find((x) => x.id === addonId);
  const aw = a?.widgets.find((x) => x.id === w.config.widget);
  const key = `${page}/${w.id}`;

  // Built-in topics the manifest declares.
  useEffect(() => {
    if (!a) return;
    const offs = a.topics.map((tp) => addExtraTopic(tp));
    return () => offs.forEach((f) => f());
  }, [a?.id, a?.topics.join(",")]);

  const post = (msg: Record<string, unknown>) => {
    frame.current?.contentWindow?.postMessage({ dockmo: 1, ...msg }, "*");
  };
  const snapshot = () => {
    if (!a) return {};
    const topics: Record<string, unknown> = {};
    for (const tp of a.topics) topics[tp] = data.value[tp];
    return { values: data.value[`ext.${a.id}`] ?? {}, topics };
  };

  // Messages from this frame only.
  useEffect(() => {
    if (!a || !aw) return;
    let count = 0;
    let windowStart = Date.now();
    const onMsg = (ev: MessageEvent) => {
      if (!frame.current || ev.source !== frame.current.contentWindow) return;
      const m = ev.data as { dockmo?: number; type?: string; event?: string; data?: unknown; empty?: boolean };
      if (!m || typeof m !== "object" || m.dockmo !== 1) return;
      const now = Date.now();
      if (now - windowStart > 1000) {
        windowStart = now;
        count = 0;
      }
      if (++count > MAX_MSGS_PER_S) return;
      switch (m.type) {
        case "ready":
          post({ type: "init", addon: a.id, widget: aw.id, theme: themeInfo(), ...snapshot() });
          break;
        case "event": {
          if (typeof m.event !== "string" || !a.events.includes(m.event)) return;
          let size = 0;
          try {
            size = JSON.stringify(m.data ?? null).length;
          } catch {
            return;
          }
          if (size > MAX_EVENT_BYTES) return;
          void action("addon.event", {
            args: { addon: a.id, widget: aw.id, event: m.event, data: m.data ?? null },
            onWaiting: () => post({ type: "waiting", event: m.event }),
          }).then((r) =>
            post({ type: "result", event: m.event, ok: r.ok, error: r.error ?? null }),
          );
          break;
        }
        case "empty":
          addonEmpty.value = { ...addonEmpty.value, [key]: m.empty === true };
          break;
      }
    };
    window.addEventListener("message", onMsg);
    return () => {
      window.removeEventListener("message", onMsg);
      const { [key]: _, ...rest } = addonEmpty.value;
      addonEmpty.value = rest;
    };
  }, [a?.id, aw?.id, key]);

  // Push data changes into the frame.
  const snap = JSON.stringify(snapshot());
  useEffect(() => {
    if (a && aw) post({ type: "data", ...snapshot() });
  }, [snap]);

  if (!addons) return <div class="empty">{t("panel.loading")}</div>;
  if (!a || !aw) return <div class="empty">{t("addon.missing")}</div>;
  const src = `${isDesk ? "/desk" : ""}/addons/${encodeURIComponent(a.id)}/${aw.entry.split("/").map(encodeURIComponent).join("/")}`;
  return (
    <iframe
      ref={frame}
      class="addon-frame"
      src={src}
      title={aw.name}
      sandbox="allow-scripts"
      allow=""
      referrerpolicy="no-referrer"
      loading="lazy"
      onLoad={() => post({ type: "init", addon: a.id, widget: aw.id, theme: themeInfo(), ...snapshot() })}
    />
  );
}
