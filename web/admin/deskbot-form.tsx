// Deskbot settings in the layout editor.

import { t } from "../shared/i18n.ts";
import { FACE_EXTRAS, FACE_EYES, FACE_IDS, FACE_MOUTHS, FACE_PUPILS, FACES, parseFace } from "../shared/deskbot.ts";
import type { Widget } from "../shared/layout.ts";
import { FaceArt, faceVars } from "../panel/deskbot.tsx";
import { CompanionFields, NameField, Pick } from "./companion-fields.tsx";

const PARTS = { eyes: FACE_EYES, pupil: FACE_PUPILS, mouth: FACE_MOUTHS, extra: FACE_EXTRAS } as const;
const OWN = ["skin", "iris", ...Object.keys(PARTS)];

export function DeskbotForm(props: { w: Widget; set: (c: Record<string, unknown>) => void }) {
  const raw = props.w.config;
  const c = parseFace(raw);
  const put = (k: string, v: unknown) => props.set({ ...raw, [k]: v });
  /** Choosing a face drops changes made to the last one. */
  const choose = (face: string) => props.set({ ...Object.fromEntries(Object.entries(raw).filter(([k]) => !OWN.includes(k))), face });
  return (
    <>
      <fieldset class="field">
        <legend>{t("face.face")}</legend>
        <div class="pet-picker faces">
          {FACE_IDS.map((id) => (
            <button
              class={`pet-pick ${c.face === id ? "on" : ""}`}
              aria-pressed={c.face === id}
              ref={(el) => {
                if (el) for (const [k, v] of Object.entries(faceVars(FACES[id]))) el.style.setProperty(k, v);
              }}
              onClick={() => choose(id)}
            >
              <svg class="face-thumb" viewBox="0 0 800 400" aria-hidden="true"><FaceArt l={FACES[id]} mood="calm" id={`pick-${id}`} /></svg>
              <span>{t(`face.id.${id}`)}</span>
            </button>
          ))}
        </div>
      </fieldset>
      <NameField raw={raw} placeholder={t(`face.id.${c.face}`)} put={put} />
      <div class="pet-colors">
        {(["skin", "iris"] as const).map((k) => (
          <label class="pet-color">
            <input type="color" value={c.look[k]} onInput={(e) => put(k, (e.target as HTMLInputElement).value)} />
            <span>{t(`face.${k}`)}</span>
          </label>
        ))}
      </div>
      {(Object.keys(PARTS) as (keyof typeof PARTS)[]).map((k) => (
        <Pick label={t(`face.${k}`)} value={c.look[k]} options={PARTS[k].map((o) => [o, t(`face.${k}.${o}`)])} set={(v) => put(k, v)} />
      ))}
      <CompanionFields raw={raw} put={put}>
        <label class="toggle">
          <input type="checkbox" checked={c.pc_moods} onChange={(e) => put("pc_moods", (e.target as HTMLInputElement).checked)} />
          <span>{t("face.pc_moods")}</span>
        </label>
      </CompanionFields>
    </>
  );
}
