// Settings that Deskbot and Petdesk have in common.

import { t } from "../shared/i18n.ts";
import { PET_MOODS, PET_TALK, PET_TAPS } from "../shared/pets.ts";
import { parseBreaks } from "../shared/gaze.ts";

type Config = Record<string, unknown>;

export function Pick(props: { label: string; value: string; options: [string, string][]; help?: string; set: (v: string) => void }) {
  return (
    <label class="field">
      <span>{props.label}</span>
      <select value={props.value} onChange={(e) => props.set((e.target as HTMLSelectElement).value)}>
        {props.options.map(([v, label]) => <option value={v}>{label}</option>)}
      </select>
      {props.help ? <small class="muted">{props.help}</small> : null}
    </label>
  );
}

function Check(props: { label: string; help?: string; on: boolean; set: (v: boolean) => void }) {
  return (
    <label class="toggle">
      <input type="checkbox" checked={props.on} onChange={(e) => props.set((e.target as HTMLInputElement).checked)} />
      <span>{props.label}{props.help ? <small class="muted"> {props.help}</small> : null}</span>
    </label>
  );
}

function Num(props: { label: string; value: number; min: number; max: number; set: (v: number) => void }) {
  return (
    <label class="field">
      <span>{props.label}</span>
      <input type="number" min={props.min} max={props.max} value={props.value} onChange={(e) => props.set(Math.max(props.min, Math.min(props.max, Math.round(Number((e.target as HTMLInputElement).value)) || props.min)))} />
    </label>
  );
}

export function NameField(props: { raw: Config; placeholder: string; put: (k: string, v: unknown) => void }) {
  return (
    <label class="field">
      <span>{t("pet.name")}</span>
      <input type="text" maxLength={20} placeholder={props.placeholder} value={String(props.raw.name ?? "")} onInput={(e) => props.put("name", (e.target as HTMLInputElement).value)} />
    </label>
  );
}

export function CompanionFields(props: { raw: Config; put: (k: string, v: unknown) => void; children?: preact.ComponentChildren }) {
  const { raw, put } = props;
  const b = parseBreaks(raw);
  const pick = (k: "mood" | "talk" | "taps", all: readonly string[], help?: string) => (
    <Pick label={t(`pet.${k}`)} value={all.includes(String(raw[k])) ? String(raw[k]) : all[0]} options={all.map((o) => [o, t(`pet.${k}.${o}`)])} help={help} set={(v) => put(k, v)} />
  );
  return (
    <>
      <Check label={t("pet.follow")} help={t("pet.follow.help")} on={b.follow} set={(v) => put("follow", v)} />
      <Check label={t("pet.breaks")} help={t("pet.breaks.help")} on={b.breaks} set={(v) => put("breaks", v)} />
      {b.breaks ? (
        <>
          <Num label={t("pet.break_after")} value={b.break_after} min={1} max={240} set={(v) => put("break_after", v)} />
          <Num label={t("pet.break_len")} value={b.break_len} min={1} max={60} set={(v) => put("break_len", v)} />
        </>
      ) : null}
      {props.children}
      {pick("mood", PET_MOODS)}
      {pick("talk", PET_TALK)}
      {raw.talk !== "off" ? (
        <label class="field">
          <span>{t("pet.lines")}</span>
          <textarea rows={3} maxLength={2000} value={String(raw.lines ?? "")} onInput={(e) => put("lines", (e.target as HTMLTextAreaElement).value)} />
          <small class="muted">{t("pet.lines.help")}</small>
        </label>
      ) : null}
      {pick("taps", PET_TAPS, t("pet.taps.help"))}
      <Check label={t("pet.sound")} on={raw.sound === true} set={(v) => put("sound", v)} />
    </>
  );
}
