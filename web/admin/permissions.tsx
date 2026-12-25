// System permissions on the PC page: one first-run step that goes through all
// of them, and a section that always shows the ones that are off. The helper
// reads the real state; nothing is asked before a click.

import { useEffect, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { t } from "../shared/i18n.ts";

type State = "granted" | "missing" | "ask" | "unknown" | "limited";
interface Item { id: string; state: State; note?: string; can_open: boolean; command?: string }
interface Permissions { os: string; listed_as: string; seen: boolean; lost: string[]; items: Item[] }

const perms = signal<Permissions | null>(null);

async function load(body?: unknown): Promise<void> {
  try {
    const r = await fetch("/api/permissions", {
      method: body ? "POST" : "GET",
      headers: body ? { "Content-Type": "application/json" } : {},
      credentials: "same-origin",
      cache: "no-store",
      body: body ? JSON.stringify(body) : undefined,
    });
    const p = r.ok ? ((await r.json()) as Partial<Permissions>) : null;
    if (p?.items) perms.value = p as Permissions;
  } catch {
    // Dockmo is restarting; the next look will tell.
  }
}

/** Looks again every few seconds while the page is in view, so a switch
 * flipped in the system settings shows up by itself. Mount it once. */
export function PermissionWatch() {
  useEffect(() => {
    let timer = 0;
    let gone = false;
    const look = async () => {
      clearTimeout(timer);
      if (document.visibilityState === "visible") await load();
      if (!gone) timer = window.setTimeout(look, 4000);
    };
    const onShow = () => document.visibilityState === "visible" && void look();
    void look();
    document.addEventListener("visibilitychange", onShow);
    return () => {
      gone = true;
      clearTimeout(timer);
      document.removeEventListener("visibilitychange", onShow);
    };
  }, []);
  return null;
}

const ask = (ids: string[]) => load({ action: "request", ids });
const isOff = (i: Item) => i.state === "missing" || i.state === "limited";
const RANK: State[] = ["missing", "limited", "ask", "unknown", "granted"];

/** The most exact text there is: os and note, then os, then neither. */
function text(kind: "why" | "how", p: Permissions, i: Item): string {
  const base = `admin.perms.${i.id}.${kind}`;
  for (const k of [`${base}.${p.os}.${i.note}`, `${base}.${p.os}`, base]) {
    const s = t(k, { app: p.listed_as });
    if (s !== k) return s;
  }
  return "";
}

function Row(props: { p: Permissions; i: Item }) {
  const { p, i } = props;
  const [copied, setCopied] = useState(false);
  const on = i.state === "granted";
  const how = on && i.note !== "admin_apps" ? "" : text("how", p, i);
  return (
    <li class="device" data-perm={i.id} data-state={i.state}>
      <div class="row spread">
        <strong>{t(`admin.perms.${i.id}`)}</strong>
        <span class={`badge ${on ? "ok" : isOff(i) ? "warn" : ""}`}>{t(`admin.perms.state.${i.state}`)}</span>
      </div>
      <p class="muted small">{t(isOff(i) ? "admin.perms.off" : "admin.perms.for", { what: text("why", p, i) })}</p>
      {how ? <p class="small">{how}</p> : null}
      {i.command ? (
        <div class="row">
          <code class="link">{i.command}</code>
          <button
            class="btn"
            onClick={async () => {
              await navigator.clipboard.writeText(i.command!);
              setCopied(true);
              setTimeout(() => setCopied(false), 1500);
            }}
          >
            {copied ? t("admin.pair.copied") : t("admin.perms.copy")}
          </button>
        </div>
      ) : null}
      {i.can_open && !on ? (
        <button class="btn" onClick={() => ask([i.id])} aria-label={`${t("admin.perms.allow")}: ${t(`admin.perms.${i.id}`)}`}>
          {t("admin.perms.allow")}
        </button>
      ) : null}
    </li>
  );
}

function Rows(props: { p: Permissions; only?: string[] }) {
  const { p, only } = props;
  const items = p.items.filter((i) => !only || only.includes(i.id)).sort((a, b) => RANK.indexOf(a.state) - RANK.indexOf(b.state));
  return <ul class="devices">{items.map((i) => <Row key={i.id} p={p} i={i} />)}</ul>;
}

/** Cards at the top: the first-run step, or "a permission was turned off". */
export function PermissionNotice() {
  const p = perms.value;
  if (!p) return null;
  const open = p.items.filter((i) => i.state !== "granted");
  const done = () => load({ action: "seen" });
  if (p.seen) {
    if (!p.lost.length) return null;
    return (
      <section class="card attention" aria-labelledby="perm-lost" data-permissions="lost">
        <h2 id="perm-lost">{t("admin.perms.lost.title")}</h2>
        <p>{t("admin.perms.lost.body")}</p>
        <Rows p={p} only={p.lost} />
        <button class="btn" onClick={done}>{t("admin.perms.lost.keep")}</button>
      </section>
    );
  }
  const askable = open.filter((i) => i.can_open).map((i) => i.id);
  return (
    <section class="card attention" aria-labelledby="perm-first" data-permissions="first">
      <h2 id="perm-first">{t("admin.perms.first.title")}</h2>
      <p>{t(askable.length ? "admin.perms.first.body" : open.length ? "admin.perms.first.manual" : "admin.perms.first.allSet")}</p>
      <Rows p={p} />
      <div class="row">
        {askable.length ? (
          <button class="btn primary" onClick={() => ask(askable)}>{t("admin.perms.allowAll")}</button>
        ) : null}
        <button class={`btn ${askable.length ? "" : "primary"}`} onClick={done}>
          {t(open.length ? "admin.perms.first.skip" : "admin.perms.first.done")}
        </button>
      </div>
      {open.length ? <p class="muted small">{t("admin.perms.first.later")}</p> : null}
    </section>
  );
}

/** The section that is always there, with whatever is off on top. */
export function PermissionSettings() {
  const p = perms.value;
  if (!p?.seen) return null; // the first-run step shows the same list
  const off = p.items.filter(isOff).length;
  return (
    <section class="card" id="permissions" aria-labelledby="perm-h">
      <h2 id="perm-h">
        {t("admin.perms.title")} {off ? <span class="badge warn">{t("admin.perms.count", { n: off })}</span> : null}
      </h2>
      <p class="muted small">{t(off ? "admin.perms.help.off" : "admin.perms.help")}</p>
      <Rows p={p} />
    </section>
  );
}
