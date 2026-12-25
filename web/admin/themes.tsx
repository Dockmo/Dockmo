// Style cards in Look and feel, and the editor for themes people make
// themselves. The PC page wears the theme while it is being edited; it is
// saved (and sent to the phones) when a control is let go.

import { useRef, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import type { PanelSettings } from "../shared/layout.ts";
import { customTheme, DEFAULT_LOOK, LOOKS, ownEffect } from "../shared/look.ts";
import { BACKDROPS, BASES, CUSTOM_PREFIX, derive, EFFECTS, FONTS, MAX_THEME_IMAGE, MAX_THEMES, parseTheme, type CustomTheme } from "../shared/theme.ts";

/** Dark swatches per style: background, card, text, accent. Kept in step with shared/looks.css. */
const SWATCHES: Record<string, [string, string, string, string]> = {
  haze: ["#141518", "#2a2b30", "#f4f2ef", "#ffb070"],
  instrument: ["#0f0f0f", "#191919", "#ecebe6", "#ff5f1f"],
  sunday: ["#1a1714", "#2b2621", "#f2eadf", "#e8906a"],
  christmas: ["#0b1914", "#1c382c", "#f7f2e8", "#f0c267"],
  classic: ["#0b0f13", "#151b21", "#e8eef2", "#4fd1c5"],
};

type Save = (patch: Partial<PanelSettings>) => void;

function StyleCard(props: { id: string; shape: string; on: boolean; colours: string[]; name: preact.ComponentChildren; about: string; onPick: () => void }) {
  const [bg, card, fg, accent] = props.colours;
  return (
    <button type="button" role="radio" aria-checked={props.on} class={`style-card ${props.on ? "on" : ""}`} data-style={props.shape} data-look-id={props.id} onClick={props.onPick}>
      <span class="style-swatch" aria-hidden="true" ref={(el) => {
        if (!el) return;
        el.style.setProperty("--s-bg", bg);
        el.style.setProperty("--s-card", card);
        el.style.setProperty("--s-fg", fg);
        el.style.setProperty("--s-accent", accent);
      }}>
        <i class="sw-clock">10:42</i>
        <i class="sw-tile" />
        <i class="sw-tile sw-accent" />
        <i class="sw-tile" />
      </span>
      <strong>{props.name}</strong>
      <span class="muted small">{props.about}</span>
    </button>
  );
}

const newId = () => Array.from(crypto.getRandomValues(new Uint8Array(5)), (b) => b.toString(16).padStart(2, "0")).join("");

/** A new theme starts as a copy of what is on screen now. */
function startTheme(s: PanelSettings): CustomTheme {
  const mine = customTheme(s);
  if (mine) return { ...mine, id: newId(), name: t("theme.copyName", { name: mine.name || t("theme.unnamed") }).slice(0, 40) };
  const look = (LOOKS as readonly string[]).includes(s.look) ? s.look : DEFAULT_LOOK;
  const [bg, card, fg, accent] = SWATCHES[look];
  const base = (BASES as readonly string[]).includes(look) ? look : DEFAULT_LOOK;
  return {
    id: newId(), name: t("theme.newName"), base, bg, card, fg, accent: s.accent || accent, font: "",
    radius: { haze: 26, instrument: 8, sunday: 30, christmas: 24 }[base] ?? 22,
    glass: base !== "instrument", backdrop: "glow", image: "", dim: 40, effect: s.effect || ownEffect(look), amount: s.effect_amount ?? 2,
  };
}

export function StylePicker(props: { s: PanelSettings; save: Save }) {
  const { s, save } = props;
  const themes = s.themes ?? [];
  const [error, setError] = useState("");
  const file = useRef<HTMLInputElement>(null);
  const add = (n: CustomTheme) => {
    setError("");
    save({ themes: [...themes, n], look: CUSTOM_PREFIX + n.id });
  };
  const full = themes.length >= MAX_THEMES;
  return (
    <fieldset class="style-picker">
      <legend>{t("look.style")}</legend>
      <div class="style-grid" role="radiogroup" aria-label={t("look.style")}>
        {LOOKS.map((o) => (
          <StyleCard
            key={o}
            id={o}
            shape={o}
            on={(s.look || DEFAULT_LOOK) === o}
            colours={SWATCHES[o]}
            name={<>{t(`look.style.${o}`)}{o === DEFAULT_LOOK ? <span class="muted small"> · {t("look.style.default")}</span> : null}</>}
            about={t(`look.style.${o}.about`)}
            onPick={() => save({ look: o })}
          />
        ))}
        {themes.map((c) => {
          const v = derive(c).vars;
          return (
            <StyleCard
              key={c.id}
              id={CUSTOM_PREFIX + c.id}
              shape={c.base}
              on={s.look === CUSTOM_PREFIX + c.id}
              colours={[v["--t-bg"], v["--t-card"], v["--t-fg"], v["--t-accent"]]}
              name={c.name || t("theme.unnamed")}
              about={t("theme.yours")}
              onPick={() => save({ look: CUSTOM_PREFIX + c.id })}
            />
          );
        })}
      </div>
      <div class="row theme-new">
        <button type="button" class="btn" disabled={full} onClick={() => add(startTheme(s))}>{t("theme.make")}</button>
        <button type="button" class="btn" disabled={full} onClick={() => file.current?.click()}>{t("theme.open")}</button>
        <input
          ref={file}
          type="file"
          accept=".json,application/json"
          hidden
          onChange={async (e) => {
            const el = e.currentTarget as HTMLInputElement;
            const f = el.files?.[0];
            el.value = "";
            if (!f) return;
            let v: unknown = null;
            try {
              if (f.size <= 1024 * 1024) v = JSON.parse(await f.text());
            } catch {
              /* reported below */
            }
            const n = parseTheme(v, newId());
            if (n) add(n);
            else setError(t("theme.openError"));
          }}
        />
        <span class="muted small" role="status">{error || (full ? t("theme.full", { n: MAX_THEMES }) : t("theme.make.about"))}</span>
      </div>
    </fieldset>
  );
}

/** Shrinks a photo until it fits in a theme. */
async function fitPicture(f: File): Promise<string> {
  const img = await createImageBitmap(f);
  for (const [edge, quality] of [[1920, 0.8], [1600, 0.72], [1280, 0.7], [1024, 0.6], [800, 0.5], [640, 0.4]]) {
    const k = Math.min(1, edge / Math.max(img.width, img.height));
    const c = document.createElement("canvas");
    c.width = Math.max(1, Math.round(img.width * k));
    c.height = Math.max(1, Math.round(img.height * k));
    c.getContext("2d")!.drawImage(img, 0, 0, c.width, c.height);
    const out = c.toDataURL("image/jpeg", quality);
    if (out.length <= (MAX_THEME_IMAGE * 4) / 3) return out;
  }
  throw new Error("too large");
}

export function EffectFields(props: { effect: string; amount: number; onEffect: (e: string) => void; onAmount: (n: number) => void }) {
  return (
    <>
      <label class="field">
        <span>{t("theme.effect")}</span>
        <select value={props.effect} onChange={(e) => props.onEffect((e.target as HTMLSelectElement).value)}>
          {EFFECTS.map((o) => <option value={o}>{t(`theme.effect.${o}`)}</option>)}
        </select>
      </label>
      {props.effect !== "none" ? (
        <label class="field">
          <span>{t("theme.amount")}</span>
          <select value={props.amount} onChange={(e) => props.onAmount(Number((e.target as HTMLSelectElement).value))}>
            {[1, 2, 3].map((n) => <option value={n}>{t(`theme.amount.${n}`)}</option>)}
          </select>
        </label>
      ) : null}
    </>
  );
}

export function ThemeEditor(props: { s: PanelSettings; theme: CustomTheme; save: Save; preview: Save }) {
  const { s, theme: c } = props;
  const [sure, setSure] = useState(false);
  const [error, setError] = useState("");
  const file = useRef<HTMLInputElement>(null);
  const patch = (p: Partial<CustomTheme>) => ({ themes: (s.themes ?? []).map((x) => (x.id === c.id ? { ...x, ...p } : x)) });
  const set = (p: Partial<CustomTheme>) => props.save(patch(p));
  const show = (p: Partial<CustomTheme>) => props.preview(patch(p));
  const { adjusted } = derive(c);

  const colour = (k: "bg" | "card" | "fg" | "accent") => (
    <label class="field">
      <span>{t(`theme.${k}`)}</span>
      <input type="color" value={c[k]} onInput={(e) => show({ [k]: e.currentTarget.value })} onChange={(e) => set({ [k]: e.currentTarget.value })} />
    </label>
  );
  const slider = (k: "radius" | "dim", max: number) => (
    <label class="field">
      <span>{t(`theme.${k}`)}</span>
      <input type="range" min={0} max={max} value={c[k]} onInput={(e) => show({ [k]: Number(e.currentTarget.value) })} onChange={(e) => set({ [k]: Number(e.currentTarget.value) })} />
    </label>
  );
  const choice = (k: "base" | "font" | "backdrop", list: readonly string[], onPick = (v: string) => set({ [k]: v })) => (
    <label class="field">
      <span>{t(`theme.${k}`)}</span>
      <select value={c[k]} onChange={(e) => onPick(e.currentTarget.value)}>
        {list.map((o) => <option value={o}>{k === "base" ? t(`look.style.${o}`) : t(`theme.${k}.${o || "own"}`)}</option>)}
      </select>
    </label>
  );
  const share = () => {
    const { id: _id, ...rest } = c;
    const a = document.createElement("a");
    a.href = URL.createObjectURL(new Blob([JSON.stringify({ dockmo_theme: 1, ...rest }, null, 2)], { type: "application/json" }));
    a.download = `${(c.name || "theme").replace(/[^\p{L}\p{N}]+/gu, "-").toLowerCase()}.dockmo-theme.json`;
    a.click();
    setTimeout(() => URL.revokeObjectURL(a.href), 10_000);
  };

  return (
    <div class="theme-editor stack" role="group" aria-label={t("theme.edit")}>
      <label class="field">
        <span>{t("theme.name")}</span>
        <input type="text" maxLength={40} value={c.name} onChange={(e) => set({ name: e.currentTarget.value.trim() })} />
      </label>
      <div class="theme-fields">{colour("bg")}{colour("card")}{colour("fg")}{colour("accent")}</div>
      {adjusted.length ? (
        <p class="muted small" role="status">{t("theme.adjusted", { what: adjusted.map((k) => t(`theme.${k}`).toLowerCase()).join(", ") })}</p>
      ) : null}
      <div class="theme-fields">
        {choice("base", BASES)}
        {choice("font", FONTS)}
        {slider("radius", 40)}
        {choice("backdrop", BACKDROPS, (v) => (v === "picture" && !c.image ? file.current?.click() : set({ backdrop: v })))}
        {c.backdrop === "picture" ? slider("dim", 90) : null}
        <EffectFields effect={c.effect} amount={c.amount} onEffect={(effect) => set({ effect })} onAmount={(amount) => set({ amount })} />
      </div>
      <label class="toggle">
        <input type="checkbox" checked={c.glass} onChange={(e) => set({ glass: e.currentTarget.checked })} />
        <span>{t("theme.glass")}</span>
      </label>
      <input
        ref={file}
        type="file"
        accept="image/*"
        hidden
        data-theme-picture
        onChange={async (e) => {
          const el = e.currentTarget as HTMLInputElement;
          const f = el.files?.[0];
          el.value = "";
          if (!f) return;
          try {
            const image = await fitPicture(f);
            setError("");
            set({ image, backdrop: "picture" });
          } catch {
            setError(t("theme.pictureError"));
          }
        }}
      />
      {error ? <p class="bad small" role="alert">{error}</p> : null}
      <div class="row">
        <button type="button" class="btn" onClick={() => file.current?.click()}>{t(c.image ? "theme.picture.change" : "theme.picture.add")}</button>
        <button type="button" class="btn" onClick={share}>{t("theme.share")}</button>
        {sure ? (
          <>
            <button type="button" class="btn danger" onClick={() => props.save({ look: c.base, themes: (s.themes ?? []).filter((x) => x.id !== c.id) })}>{t("theme.delete.sure")}</button>
            <button type="button" class="btn" onClick={() => setSure(false)}>{t("theme.delete.keep")}</button>
          </>
        ) : (
          <button type="button" class="btn danger" onClick={() => setSure(true)}>{t("theme.delete")}</button>
        )}
      </div>
    </div>
  );
}
