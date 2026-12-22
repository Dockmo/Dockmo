// v0.4 integration widgets: Home Assistant, MQTT, printers, Jellyfin, sites,
// GitHub/Gitea, containers, Wake-on-LAN, OSC. Data comes from the PC; the
// phone only names the widget (page + id) or an item from the PC's list.

import { useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import { formatDuration, type Widget } from "../shared/layout.ts";
import { Icon } from "../shared/icons.tsx";
import { action, data } from "./connection.ts";
import { HoldButton } from "./hold.tsx";

type Props = { w: Widget; page: string };
type Topic = { state?: string; error?: string; [k: string]: unknown };

const str = (w: Widget, k: string, d = "") => (typeof w.config[k] === "string" ? (w.config[k] as string) : d);
const max = (w: Widget, d: number) => Math.max(1, Math.min(50, Number(w.config.max ?? d) || d));

/** Error text for an integration state; null when it's fine. */
function problem(s: Topic | undefined): string | null {
  if (!s) return t("int.loading");
  if (s.state === "off") return t("int.off");
  if (s.state === "error") return errText(s.error);
  return null;
}

export function errText(e?: string): string {
  if (!e) return t("int.err.unknown");
  if (e.startsWith("untrusted_cert")) return t("int.err.untrusted_cert");
  if (e.startsWith("http_")) return t("int.err.http", { code: e.slice(5) });
  const k = `int.err.${e}`;
  const s = t(k);
  return s === k ? e : s;
}

function useRun() {
  const [busy, setBusy] = useState("");
  const [err, setErr] = useState("");
  const run = async (key: string, id: string, args: unknown, heldMs?: number) => {
    setBusy(key);
    setErr("");
    const r = await action(id, { args, heldMs });
    setBusy("");
    if (!r.ok) setErr(errText(String((r.data as { detail?: string } | undefined)?.detail ?? r.error ?? "")));
  };
  return { busy, err, run };
}

function Shell(props: { title: string; note?: string | null; children?: preact.ComponentChildren; err?: string; cls?: string }) {
  return (
    <div class={`int-w ${props.cls ?? ""}`}>
      <div class="int-head">
        <strong>{props.title}</strong>
      </div>
      {props.note ? <p class="muted small">{props.note}</p> : props.children}
      {props.err ? <p class="small bad" role="status">{props.err}</p> : null}
    </div>
  );
}

// ---- Home Assistant and MQTT: one tile per entity/topic ----

interface Item { state?: string; name?: string; unit?: string; on?: boolean | null; tap?: boolean; value?: string | null; brightness?: number; error?: string }

function EntityTile({ w, page, topic, act }: Props & { topic: "ha" | "mqtt"; act: string }) {
  const s = data.value[topic] as (Topic & { items?: Record<string, Item> }) | undefined;
  const { busy, err, run } = useRun();
  const it = s?.items?.[`${page}/${w.id}`];
  const label = str(w, "label") || it?.name || t(`kind.${w.kind}`);
  const p = problem(s) ?? (it?.error ? errText(it.error) : null);
  const value = topic === "ha" ? it?.state : it?.value;
  const unit = str(w, "unit") || it?.unit || "";
  const canTap = topic === "mqtt" || it?.tap;
  const on = !!it?.on;
  const icon = str(w, "icon");
  const color = str(w, "color");
  const body = (
    <>
      {icon ? <Icon name={icon} /> : null}
      <span class="int-label">{label}</span>
      <span class="int-value">
        {p ? <span class="muted small">{p}</span> : value == null ? "–" : `${value}${unit ? ` ${unit}` : ""}`}
      </span>
      {err ? <span class="small bad" role="status">{err}</span> : null}
    </>
  );
  if (!canTap || p) return <div class="int-tile">{body}</div>;
  return (
    <button
      class={`int-tile tap ${on ? "on" : ""}`}
      aria-pressed={it?.on == null ? undefined : on}
      disabled={busy !== ""}
      ref={(el) => {
        if (el && color) el.style.setProperty("--sc", color);
      }}
      data-color={color ? "1" : undefined}
      onClick={() => void run("tap", act, { page, widget: w.id })}
    >
      {body}
    </button>
  );
}

export const HaEntity = (p: Props) => <EntityTile {...p} topic="ha" act="ha.tap" />;
export const Mqtt = (p: Props) => <EntityTile {...p} topic="mqtt" act="mqtt.tap" />;

// ---- 3D printers ----

interface PrinterS { id: string; name: string; state: string; progress?: number | null; file?: string | null; eta_s?: number | null; nozzle?: number | null; nozzle_target?: number | null; bed?: number | null; bed_target?: number | null; error?: string }

const temp = (a?: number | null, b?: number | null) => (a == null ? "–" : b ? `${Math.round(a)}/${Math.round(b)}°` : `${Math.round(a)}°`);

export function Printer({ w }: Props) {
  const s = data.value.printers as (Topic & { printers?: PrinterS[] }) | undefined;
  const { busy, err, run } = useRun();
  const list = s?.printers ?? [];
  const id = str(w, "printer");
  const p = list.find((x) => x.id === id) ?? (id ? undefined : list[0]);
  const title = str(w, "label") || p?.name || t("kind.printer");
  if (!p) return <Shell title={title} note={s ? t("int.printer.none") : t("int.loading")} />;
  if (p.state === "error" || p.state === "offline" || p.state === "connecting") {
    return <Shell title={title} note={p.state === "error" ? errText(p.error) : t(`int.printer.${p.state}`)} />;
  }
  const active = p.state === "printing" || p.state === "paused";
  const pct = p.progress ?? 0;
  return (
    <Shell title={title} err={err} cls="printer-w">
      <div class="row spread">
        <span class={`int-state s-${p.state}`}>{t(`int.printer.${p.state}`)}</span>
        {active && p.eta_s != null ? <span class="muted small">{t("int.printer.left", { t: formatDuration(p.eta_s) })}</span> : null}
      </div>
      {p.file ? <span class="int-sub">{p.file}</span> : null}
      {active ? (
        <div class="progress">
          <div class="bar" role="progressbar" aria-valuenow={pct} aria-valuemin={0} aria-valuemax={100}>
            <span ref={(el) => { if (el) el.style.width = `${pct}%`; }} />
          </div>
          <span>{Math.round(pct)}%</span>
        </div>
      ) : null}
      <div class="int-temps small">
        <span>{t("int.printer.nozzle")} {temp(p.nozzle, p.nozzle_target)}</span>
        <span>{t("int.printer.bed")} {temp(p.bed, p.bed_target)}</span>
      </div>
      {active ? (
        <div class="row">
          <button class="btn sm" disabled={busy !== ""} onClick={() => void run("pr", p.state === "paused" ? "printer.resume" : "printer.pause", { printer: p.id })}>
            {p.state === "paused" ? t("int.printer.resume") : t("int.printer.pause")}
          </button>
          <HoldButton class="btn sm danger-outline" label={t("int.printer.cancel")} ms={1500} onFire={(ms) => void run("cancel", "printer.cancel", { printer: p.id }, ms)}>
            <span>{t("int.printer.cancelShort")}</span>
          </HoldButton>
        </div>
      ) : null}
    </Shell>
  );
}

// ---- Jellyfin ----

interface JfSession { id: string; user?: string; device?: string; title?: string; series?: string; paused?: boolean; pos_s?: number; len_s?: number }

export function Jellyfin({ w }: Props) {
  const s = data.value.jellyfin as (Topic & { sessions?: JfSession[] }) | undefined;
  const { busy, err, run } = useRun();
  const title = str(w, "label") || "Jellyfin";
  const p = problem(s);
  const list = (s?.sessions ?? []).slice(0, max(w, 4));
  return (
    <Shell title={title} note={p ?? (list.length ? null : t("int.jf.nothing"))} err={err}>
      <ul class="int-list">
        {list.map((x) => (
          <li class="int-row">
            <button class="btn round" aria-label={x.paused ? t("int.play") : t("int.pause")} disabled={busy !== ""} onClick={() => void run(x.id, "jellyfin.playpause", { session: x.id })}>
              <Icon name={x.paused ? "play" : "pause"} />
            </button>
            <span class="int-main">
              <span class="int-name">{x.series ? `${x.series} · ${x.title}` : x.title}</span>
              <span class="muted small">
                {[x.user, x.device].filter(Boolean).join(" · ")}
                {x.len_s ? ` · ${formatDuration(x.pos_s ?? 0)} / ${formatDuration(x.len_s)}` : ""}
              </span>
            </span>
          </li>
        ))}
      </ul>
    </Shell>
  );
}

// ---- Website status ----

interface SiteS { name: string; up: boolean; code?: number; ms?: number; error?: string }

export function Sites({ w }: Props) {
  const s = data.value.sites as (Topic & { sites?: SiteS[] }) | undefined;
  const title = str(w, "label") || t("kind.sites");
  const list = (s?.sites ?? []).slice(0, max(w, 8));
  const p = problem(s);
  return (
    <Shell title={title} note={p ?? (list.length ? null : t("int.sites.none"))}>
      <ul class="int-list">
        {list.map((x) => (
          <li class="int-row">
            <span class={`dot ${x.up ? "ok" : "down"}`} aria-hidden="true" />
            <span class="int-name">{x.name}</span>
            <span class="int-num">{x.up ? `${x.ms ?? "–"} ms` : x.code ? String(x.code) : errText(x.error)}</span>
            <span class="sr-only">{x.up ? t("int.sites.up") : t("int.sites.down")}</span>
          </li>
        ))}
      </ul>
    </Shell>
  );
}

// ---- GitHub / Gitea ----

interface Forge { reviews?: { repo?: string; number?: number; title?: string; author?: string }[] | null; runs?: { repo: string; name?: string; branch?: string; state: string }[]; stars?: { repo: string; stars: number }[] }

function ForgeW({ w, topic, name }: Props & { topic: "github" | "gitea"; name: string }) {
  const s = data.value[topic] as (Topic & Forge) | undefined;
  const title = str(w, "label") || name;
  const p = problem(s);
  const show = str(w, "show", "all");
  if (p || !s) return <Shell title={title} note={p} />;
  const reviews = s.reviews;
  return (
    <Shell title={title} cls="forge-w">
      {(show === "all" || show === "reviews") && reviews ? (
        <div>
          <span class="int-sub">{t("int.forge.reviews", { n: reviews.length })}</span>
          <ul class="int-list">
            {reviews.slice(0, 5).map((r) => (
              <li class="int-row"><span class="int-main"><span class="int-name">{r.title}</span><span class="muted small">{r.repo}#{r.number}</span></span></li>
            ))}
          </ul>
        </div>
      ) : null}
      {(show === "all" || show === "ci") && s.runs?.length ? (
        <ul class="int-list">
          {s.runs.map((r) => (
            <li class="int-row">
              <span class={`dot ci-${r.state}`} aria-hidden="true" />
              <span class="int-name">{r.repo}</span>
              <span class="muted small">{t(`int.ci.${r.state}`)}</span>
            </li>
          ))}
        </ul>
      ) : null}
      {(show === "all" || show === "stars") && s.stars?.length ? (
        <div class="int-stars small">
          {s.stars.map((r) => <span>★ {r.stars} <span class="muted">{r.repo.split("/")[1]}</span></span>)}
        </div>
      ) : null}
    </Shell>
  );
}

export const Github = (p: Props) => <ForgeW {...p} topic="github" name="GitHub" />;
export const Gitea = (p: Props) => <ForgeW {...p} topic="gitea" name="Gitea" />;

// ---- Containers ----

interface Ctr { id: string; name: string; image?: string; state: string; status?: string }

export function Containers({ w }: Props) {
  const s = data.value.containers as (Topic & { containers?: Ctr[] }) | undefined;
  const { busy, err, run } = useRun();
  const title = str(w, "label") || t("kind.containers");
  const p = problem(s);
  const list = (s?.containers ?? []).slice(0, max(w, 12));
  return (
    <Shell title={title} note={p ?? (list.length ? null : t("int.ctr.none"))} err={err}>
      <ul class="int-list">
        {list.map((c) => {
          const up = c.state === "running";
          return (
            <li class="int-row">
              <span class={`dot ${up ? "ok" : ""}`} aria-hidden="true" />
              <span class="int-main">
                <span class="int-name">{c.name}</span>
                <span class="muted small">{c.status}</span>
              </span>
              {up ? (
                <button class="btn sm ctr-restart" disabled={busy !== ""} aria-label={t("int.ctr.restartN", { n: c.name })} onClick={() => void run(c.id, "container.restart", { id: c.id })}>
                  <Icon name="refresh" />
                </button>
              ) : null}
              <button class={`btn sm ${up ? "" : "primary"}`} disabled={busy !== ""} onClick={() => void run(c.id, up ? "container.stop" : "container.start", { id: c.id })}>
                {up ? t("int.ctr.stop") : t("int.ctr.start")}
              </button>
            </li>
          );
        })}
      </ul>
    </Shell>
  );
}

// ---- Wake-on-LAN and OSC buttons ----

function PressTile({ w, page, act, fallback }: Props & { act: string; fallback: string }) {
  const { busy, err, run } = useRun();
  const [done, setDone] = useState(false);
  const icon = str(w, "icon", act === "wol.wake" ? "power" : "");
  const color = str(w, "color");
  const label = str(w, "label") || fallback;
  return (
    <button
      class={`int-tile tap ${done ? "on" : ""}`}
      disabled={busy !== ""}
      data-color={color ? "1" : undefined}
      ref={(el) => {
        if (el && color) el.style.setProperty("--sc", color);
      }}
      onClick={async () => {
        setDone(false);
        await run("p", act, { page, widget: w.id });
        setDone(true);
        setTimeout(() => setDone(false), 1500);
      }}
    >
      {icon ? <Icon name={icon} /> : null}
      <span class="int-label">{label}</span>
      {err ? <span class="small bad" role="status">{err}</span> : done ? <span class="small">{t("int.sent")}</span> : null}
    </button>
  );
}

export const Wol = (p: Props) => <PressTile {...p} act="wol.wake" fallback={t("kind.wol")} />;
export const Osc = (p: Props) => <PressTile {...p} act="osc.send" fallback="OSC" />;

export const INTEGRATION_WIDGETS: Record<string, (p: Props) => preact.JSX.Element> = {
  ha_entity: HaEntity,
  mqtt: Mqtt,
  printer: Printer,
  jellyfin: Jellyfin,
  sites: Sites,
  github: Github,
  gitea: Gitea,
  containers: Containers,
  wol: Wol,
  osc: Osc,
};
