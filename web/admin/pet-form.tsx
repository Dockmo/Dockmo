// Petdesk settings in the layout editor. The live preview beside it shows
// every change.

import { t } from "../shared/i18n.ts";
import {
  PET_BASES, PET_EYES, PET_PAINT, PET_SCENES, PET_TOPPERS, PET_WEAR, CHARACTER_IDS, lookOf, parsePet, randomLook,
} from "../shared/pets.ts";
import type { Widget } from "../shared/layout.ts";
import { CompanionFields, NameField, Pick } from "./companion-fields.tsx";
import { PetArt, lookVars } from "../panel/pet-art.tsx";

const OUTFIT = { eyes: PET_EYES, topper: PET_TOPPERS, wear: PET_WEAR, base: PET_BASES } as const;

export function PetForm(props: { w: Widget; set: (c: Record<string, unknown>) => void }) {
  const raw = props.w.config;
  const c = parsePet(raw);
  const put = (k: string, v: unknown) => props.set({ ...raw, [k]: v });
  /** Drops the user's changes, so the character's own look shows again. */
  const plain = () => Object.fromEntries(Object.entries(raw).filter(([k]) => !(k in OUTFIT) && !(PET_PAINT as readonly string[]).includes(k)));
  const outfit = (k: keyof typeof OUTFIT) => (
    <label class="field">
      <span>{t(`pet.${k}`)}</span>
      <select value={String(raw[k] ?? "")} onChange={(e) => put(k, (e.target as HTMLSelectElement).value)}>
        <option value="">{t("pet.own")}</option>
        {OUTFIT[k].map((o) => <option value={o}>{t(`pet.${k}.${o}`)}</option>)}
      </select>
    </label>
  );
  return (
    <>
      <fieldset class="field">
        <legend>{t("pet.character")}</legend>
        <div class="pet-picker">
          {CHARACTER_IDS.map((id) => (
            <button
              class={`pet-pick ${c.character === id ? "on" : ""}`}
              aria-pressed={c.character === id}
              title={t(`pet.char.${id}`)}
              ref={(el) => {
                if (el) for (const [k, v] of Object.entries(lookVars(lookOf(id)))) el.style.setProperty(k, v);
              }}
              onClick={() => props.set({ ...plain(), character: id })}
            >
              <svg viewBox="30 0 340 320" aria-hidden="true"><PetArt l={lookOf(id)} face="happy" id={`pick-${id}`} /></svg>
              <span>{t(`pet.char.${id}`)}</span>
            </button>
          ))}
        </div>
      </fieldset>
      <NameField raw={raw} placeholder={t(`pet.char.${c.character}`)} put={put} />
      <div class="row">
        <button class="btn" onClick={() => props.set({ ...raw, ...randomLook() })}>{t("pet.random")}</button>
        <button class="btn" onClick={() => props.set(plain())}>{t("pet.reset")}</button>
      </div>
      <fieldset class="field">
        <legend>{t("pet.colors")}</legend>
        <div class="pet-colors">
          {PET_PAINT.map((k) => (
            <label class="pet-color">
              <input type="color" value={c.look[k]} onInput={(e) => put(k, (e.target as HTMLInputElement).value)} />
              <span>{t(`pet.${k}`)}</span>
            </label>
          ))}
        </div>
      </fieldset>
      {(Object.keys(OUTFIT) as (keyof typeof OUTFIT)[]).map(outfit)}
      <Pick label={t("pet.scene")} value={c.scene} options={PET_SCENES.map((o) => [o, t(`pet.scene.${o}`)])} set={(v) => put("scene", v)} />
      <CompanionFields raw={raw} put={put}>
        <label class="field">
          <span>{t("pet.sleep")}</span>
          <input type="number" min={0} max={120} value={c.sleep_min} onInput={(e) => put("sleep_min", Math.max(0, Math.min(120, Number((e.target as HTMLInputElement).value) || 0)))} />
        </label>
      </CompanionFields>
    </>
  );
}
