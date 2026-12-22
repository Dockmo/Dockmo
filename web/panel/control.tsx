// Audio and process control widgets: mixer, microphone, devices, processes.

import { useEffect, useMemo, useRef, useState } from "preact/hooks";
import type { ComponentChildren } from "preact";
import { createPortal } from "preact/compat";
import { t } from "../shared/i18n.ts";
import { formatBytes, type Widget } from "../shared/layout.ts";
import { action, addExtraTopic, data } from "./connection.ts";
import { Icon } from "../shared/icons.tsx";

type Props = { w: Widget; page: string };

interface MasterVol { level: number; muted: boolean; exact: boolean }
interface MixerApp { id: string; name: string; pid: number | null; level: number; muted: boolean }
interface MixerData { caps: { per_app: boolean; meters: boolean }; master: MasterVol | null; apps: MixerApp[] }
interface MicData { level: number | null; muted: boolean; ptt: boolean }
interface Device { id: string; name: string; default: boolean }
interface DevicesData { outputs: Device[]; inputs: Device[]; can_switch: boolean }
interface LevelsData { out: number | null; in: number | null; apps: Record<string, number> }
interface Proc { pid: number; name: string; cpu: number; mem: number; start: number }

const levels = () => data.value.levels as LevelsData | null | undefined;

function Meter(props: { value: number | null | undefined; label?: string }) {
  if (props.value == null) return null;
  const p = Math.max(0, Math.min(1, props.value)) * 100;
  return (
    <div class="meter" role="meter" aria-label={props.label} aria-valuenow={Math.round(p)} aria-valuemin={0} aria-valuemax={100}>
      <span style={{ width: `${p}%` }} />
    </div>
  );
}

/** Slider that shows the local value while dragging and debounces the action. */
function LevelSlider(props: { level: number; label: string; send: (n: number) => Promise<unknown> }) {
  const [local, setLocal] = useState<number | null>(null);
  const timer = useRef<number | undefined>(undefined);
  useEffect(() => () => clearTimeout(timer.current), []);
  const level = local ?? props.level;
  return (
    <input
      type="range"
      min={0}
      max={100}
      value={level}
      aria-label={props.label}
      onInput={(e) => {
        const n = Number((e.target as HTMLInputElement).value);
        setLocal(n);
        clearTimeout(timer.current);
        timer.current = window.setTimeout(() => void props.send(n).then(() => setLocal(null)), 120);
      }}
    />
  );
}

function MuteBtn(props: { muted: boolean; label: string; on: () => void; icon?: [string, string] }) {
  const [off, on] = props.icon ?? ["volume", "mute"];
  return (
    <button class={`btn round ${props.muted ? "active" : ""}`} onClick={props.on} aria-label={props.label} aria-pressed={props.muted}>
      <Icon name={props.muted ? on : off} size={24} />
    </button>
  );
}

// ---------- mixer ----------

export function Mixer(_: Props) {
  const d = data.value.mixer as MixerData | null | undefined;
  const lv = levels();
  if (!d) return <div class="empty">{t("w.mixer")}</div>;
  const m = d.master;
  return (
    <div class="mixer">
      {m ? (
        <div class="mix-row master">
          <MuteBtn muted={m.muted} label={t("w.volume.mute")} on={() => void action("volume.mute")} />
          <div class="mix-main">
            <span class="mix-name">{t("w.mixer.master")}</span>
            {m.exact ? <LevelSlider level={m.level} label={t("w.volume")} send={(n) => action("volume.set", { args: { level: n } })} /> : null}
            {d.caps.meters ? <Meter value={lv?.out} label={t("w.mixer.master")} /> : null}
          </div>
          <span class="vol-num">{m.exact ? m.level : ""}</span>
        </div>
      ) : null}
      <div class="mix-list">
        {!d.caps.per_app ? (
          <p class="muted">{t("w.mixer.unsupported")}</p>
        ) : d.apps.length === 0 ? (
          <p class="muted">{t("w.mixer.empty")}</p>
        ) : (
          d.apps.map((a) => (
            <div class="mix-row" key={a.id}>
              <MuteBtn muted={a.muted} label={t("w.mixer.mute", { name: a.name })} on={() => void action("mixer.mute", { args: { id: a.id, muted: !a.muted } })} />
              <div class="mix-main">
                <span class="mix-name">{a.name}</span>
                <LevelSlider level={a.level} label={t("w.mixer.volume", { name: a.name })} send={(n) => action("mixer.set", { args: { id: a.id, level: n } })} />
                {d.caps.meters ? <Meter value={lv?.apps?.[a.id]} label={a.name} /> : null}
              </div>
              <span class="vol-num">{a.level}</span>
            </div>
          ))
        )}
      </div>
    </div>
  );
}

// ---------- microphone ----------

function PttButton() {
  const [down, setDown] = useState(false);
  const held = useRef(false);
  const release = () => {
    if (!held.current) return;
    held.current = false;
    setDown(false);
    void action("mic.ptt", { args: { down: false } });
  };
  useEffect(() => release, []);
  return (
    <button
      class={`btn ptt ${down ? "down" : ""}`}
      onPointerDown={(e) => {
        (e.currentTarget as HTMLElement).setPointerCapture?.(e.pointerId);
        if (held.current) return;
        held.current = true;
        setDown(true);
        navigator.vibrate?.(10);
        void action("mic.ptt", { args: { down: true } });
      }}
      onPointerUp={release}
      onPointerCancel={release}
      onPointerLeave={release}
      onLostPointerCapture={release}
      onContextMenu={(e) => e.preventDefault()}
    >
      {t("w.mic.ptt")}
    </button>
  );
}

export function Mic({ w }: Props) {
  const d = data.value.mic as MicData | null | undefined;
  const lv = levels();
  if (!d) return <div class="empty">{t("w.mic.none")}</div>;
  const live = !d.muted || d.ptt;
  return (
    <div class={`mic ${live ? "live" : ""}`}>
      <button
        class={`btn round big mic-toggle ${d.muted ? "" : "live"}`}
        onClick={() => void action("mic.mute", { args: { muted: !d.muted } })}
        aria-label={t("w.mic.mute")}
        aria-pressed={d.muted}
        title={d.muted ? t("w.mic.muted") : t("w.mic.live")}
      >
        <Icon name={d.muted ? "mic-off" : "mic"} size={32} />
      </button>
      <Meter value={lv?.in} label={t("w.mic.level")} />
      {d.level != null ? <LevelSlider level={d.level} label={t("w.mic.level")} send={(n) => action("mic.set", { args: { level: n } })} /> : null}
      {(w.config.ptt as boolean | undefined) !== false ? <PttButton /> : null}
    </div>
  );
}

// ---------- audio devices ----------

function DeviceList(props: { title: string; list: Device[]; input: boolean; canSwitch: boolean }) {
  return (
    <section class="dev-group">
      <h4 class="label">{props.title}</h4>
      {props.list.length === 0 ? <p class="muted">{t("w.audio.none")}</p> : null}
      <ul class="dev-list">
        {props.list.map((d) => (
          <li key={d.id}>
            <button
              class={`dev ${d.default ? "on" : ""}`}
              disabled={!props.canSwitch && !d.default}
              aria-pressed={d.default}
              onClick={() => !d.default && void action("audio.default", { args: { id: d.id, input: props.input } })}
            >
              <span class="dev-name">{d.name}</span>
              {d.default ? <small>{t("w.audio.default")}</small> : null}
            </button>
          </li>
        ))}
      </ul>
    </section>
  );
}

export function AudioDevices(_: Props) {
  const d = data.value.audio_devices as DevicesData | null | undefined;
  if (!d) return <div class="empty">{t("w.audio.none")}</div>;
  return (
    <div class="devices">
      <div class="dev-scroll">
        <DeviceList title={t("w.audio.output")} list={d.outputs} input={false} canSwitch={d.can_switch} />
        <DeviceList title={t("w.audio.input")} list={d.inputs} input={true} canSwitch={d.can_switch} />
        {!d.can_switch ? <p class="muted">{t("w.audio.noswitch")}</p> : null}
      </div>
      <button class="btn danger" onClick={() => void action("audio.panic")}>
        <Icon name="mute" size={20} /> {t("w.audio.panic")}
      </button>
    </div>
  );
}

// ---------- processes ----------

/** Dialog rendered at the dock root: widget cells use size containment,
 *  which would trap a fixed-position sheet inside the cell. */
function Sheet(props: { label: string; full?: boolean; onClose: () => void; children: ComponentChildren }) {
  const host = document.querySelector(".dock-root") ?? document.body;
  return createPortal(
    <div class="sheet-backdrop" onClick={props.onClose}>
      <div class={`sheet ${props.full ? "full" : ""}`} role="dialog" aria-label={props.label} onClick={(e) => e.stopPropagation()}>
        {props.children}
      </div>
    </div>,
    host,
  );
}

function ConfirmEnd(props: { proc: Proc; onClose: () => void }) {
  const p = props.proc;
  const [state, setState] = useState<"" | "busy" | "wait">("");
  const [err, setErr] = useState("");
  const end = async () => {
    setErr("");
    setState("busy");
    const r = await action("process.end", { args: { pid: p.pid, name: p.name, start: p.start, confirmed: true }, onWaiting: () => setState("wait") });
    if (r.ok) return props.onClose();
    setState("");
    const detail = String((r as { data?: { detail?: string } }).data?.detail ?? r.error ?? "?");
    setErr(/protected/i.test(detail) ? t("w.proc.protected", { name: p.name }) : t("w.proc.failed", { name: p.name, error: detail }));
  };
  return (
    <Sheet label={t("w.proc.confirm", { name: p.name })} onClose={props.onClose}>
      <h3>{t("w.proc.confirm", { name: p.name })}</h3>
      <p class="muted">{t("w.proc.confirm.body")}</p>
      {state === "wait" ? <p>{t("panel.approval.waiting")}</p> : null}
      {err ? <p class="error" role="alert">{err}</p> : null}
      <div class="row">
        <button class="btn" onClick={props.onClose}>{t("w.cancel")}</button>
        <button class="btn danger" disabled={state !== ""} onClick={() => void end()}>
          {state ? t("w.proc.ending") : t("w.proc.end", { name: p.name })}
        </button>
      </div>
    </Sheet>
  );
}

function ProcRow(props: { p: Proc; onEnd: (p: Proc) => void }) {
  const p = props.p;
  return (
    <li class="proc">
      <span class="proc-name">{p.name}</span>
      <span class="proc-num">{p.cpu.toFixed(1)}%</span>
      <span class="proc-num">{formatBytes(p.mem, 0)}</span>
      <button class="btn round sm" onClick={() => props.onEnd(p)} aria-label={t("w.proc.end", { name: p.name })}>
        <Icon name="close" size={20} />
      </button>
    </li>
  );
}

type Sort = "cpu" | "mem" | "name";

function AllProcesses(props: { onClose: () => void; onEnd: (p: Proc) => void }) {
  useEffect(() => addExtraTopic("procs"), []);
  const d = data.value.procs as { procs: Proc[]; total: number } | null | undefined;
  const [q, setQ] = useState("");
  const [sort, setSort] = useState<Sort>("cpu");
  const rows = useMemo(() => {
    const f = q.trim().toLowerCase();
    const list = (d?.procs ?? []).filter((p) => !f || p.name.toLowerCase().includes(f));
    return list.sort((a, b) => (sort === "name" ? a.name.localeCompare(b.name) : sort === "mem" ? b.mem - a.mem : b.cpu - a.cpu));
  }, [d, q, sort]);
  return (
    <Sheet label={t("w.proc.all")} full onClose={props.onClose}>
      <div class="row spread">
        <h3>{t("w.proc.all")}</h3>
        <button class="btn round sm" onClick={props.onClose} aria-label={t("panel.close")}><Icon name="close" size={20} /></button>
      </div>
      <div class="row proc-tools">
        <input type="search" class="proc-search" value={q} placeholder={t("w.proc.search")} aria-label={t("w.proc.search")} onInput={(e) => setQ((e.target as HTMLInputElement).value)} />
        <div class="row" role="group" aria-label={t("w.proc.sort")}>
          {(["cpu", "mem", "name"] as Sort[]).map((s) => (
            <button class={`btn sm ${sort === s ? "primary" : ""}`} aria-pressed={sort === s} onClick={() => setSort(s)}>{t(`w.proc.${s}`)}</button>
          ))}
        </div>
      </div>
      {rows.length === 0 ? <p class="muted">{t("w.proc.empty")}</p> : null}
      <ul class="proc-list">{rows.map((p) => <ProcRow key={`${p.pid}-${p.start}`} p={p} onEnd={props.onEnd} />)}</ul>
    </Sheet>
  );
}

export function Processes(_: Props) {
  const d = data.value.procs_top as { procs: Proc[] } | null | undefined;
  const [target, setTarget] = useState<Proc | null>(null);
  const [all, setAll] = useState(false);
  return (
    <div class="procs">
      <ul class="proc-list">
        {d?.procs?.length ? d.procs.map((p) => <ProcRow key={`${p.pid}-${p.start}`} p={p} onEnd={setTarget} />) : <li class="empty">{t("w.proc.empty")}</li>}
      </ul>
      <button class="btn sm" onClick={() => setAll(true)}>
        <Icon name="list" size={20} /> {t("w.proc.all")}
      </button>
      {all ? <AllProcesses onClose={() => setAll(false)} onEnd={setTarget} /> : null}
      {target ? <ConfirmEnd proc={target} onClose={() => setTarget(null)} /> : null}
    </div>
  );
}
