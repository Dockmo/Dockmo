// Photo albums (Everyday tab), and the photo frame's options and frame
// designer (layout editor).

import { useEffect, useState } from "preact/hooks";
import type { ComponentChildren } from "preact";
import { t } from "../shared/i18n.ts";
import type { Widget } from "../shared/layout.ts";
import { BASE_FRAME, FRAME_STYLES, findFrame, MAX_FRAMES, newFrameId, PRESETS, type Frame, type FrameStyle } from "../shared/frames.ts";
import { FrameView } from "../shared/frame-view.tsx";
import { delaySeconds, splitDelay } from "../shared/photos.ts";

export interface Album { id: string; name: string; sources: string[]; subfolders: boolean }
interface SourceResult { count: number; state: string }

const val = (e: Event) => (e.target as HTMLInputElement).value;
const isLink = (s: string) => /^https?:\/\//i.test(s.trim());

async function post(path: string, body: unknown) {
  const r = await fetch(path, { method: "POST", headers: { "Content-Type": "application/json" }, credentials: "same-origin", body: JSON.stringify(body) });
  return { ok: r.ok, data: (await r.json().catch(() => null)) as Record<string, unknown> | null };
}

// ---------- albums ----------

/** Text box of one album: one folder or link per line. */
function AlbumRow(props: { a: Album; result?: SourceResult[]; checking: boolean; set: (a: Album) => void; remove: () => void }) {
  const { a, set } = props;
  const lines = a.sources.filter((s) => s.trim());
  return (
    <fieldset class="album">
      <legend>{a.name || t("photos.album")}</legend>
      <div class="field">
        <label for={`al-n-${a.id}`}>{t("photos.name")}</label>
        <input id={`al-n-${a.id}`} type="text" maxLength={40} value={a.name} onInput={(e) => set({ ...a, name: val(e) })} />
      </div>
      <div class="field">
        <label for={`al-s-${a.id}`}>{t("photos.sources")}</label>
        <textarea id={`al-s-${a.id}`} rows={Math.min(8, Math.max(2, a.sources.length + 1))} spellcheck={false} placeholder={t("photos.sources.example")} value={a.sources.join("\n")} onInput={(e) => set({ ...a, sources: val(e).split("\n") })} />
      </div>
      {props.checking ? <p class="muted small" role="status">{t("photos.checking")}</p> : null}
      {props.result ? (
        <ul class="album-results" role="status">
          {props.result.map((r, i) => (
            <li class={r.state === "ok" ? "" : "bad"}>
              <span class="album-src">{lines[i]}</span> {r.state === "ok" ? t("photos.found", { n: r.count }) : t(`photos.state.${r.state}`)}
            </li>
          ))}
        </ul>
      ) : null}
      <div class="row spread">
        <label class="toggle">
          <input type="checkbox" checked={a.subfolders} onChange={(e) => set({ ...a, subfolders: (e.target as HTMLInputElement).checked })} />
          <span>{t("photos.subfolders")}</span>
        </label>
        <button class="btn danger" onClick={props.remove}>{t("photos.remove")}</button>
      </div>
    </fieldset>
  );
}

export function PhotoAlbums(props: {
  albums: Album[];
  online: boolean;
  hasDriveKey: boolean;
  /** Goes up after each successful save: albums are then checked. */
  saved: number;
  set: (a: Album[]) => void;
  setOnline: (on: boolean) => void;
}) {
  const { albums, set } = props;
  const [results, setResults] = useState<Record<string, SourceResult[]>>({});
  const [checking, setChecking] = useState(false);
  const [hasKey, setHasKey] = useState(props.hasDriveKey);
  const [key, setKey] = useState("");
  const [keyMsg, setKeyMsg] = useState("");

  const check = async () => {
    setChecking(true);
    setResults({});
    for (const a of albums) {
      if (!a.sources.length) continue;
      const r = await post("/api/photos/check", { id: a.id });
      const list = r.data?.sources as SourceResult[] | undefined;
      if (list) setResults((old) => ({ ...old, [a.id]: list }));
    }
    setChecking(false);
  };
  useEffect(() => {
    if (props.saved) void check();
  }, [props.saved]);

  const add = () => {
    let n = 1;
    while (albums.some((a) => a.id === `album-${n}`)) n++;
    set([...albums, { id: `album-${n}`, name: t("photos.albumN", { n: albums.length + 1 }), sources: [], subfolders: false }]);
  };
  const saveKey = async (k: string) => {
    const r = await post("/api/photos/drive_key", { key: k });
    if (r.ok) {
      setHasKey(!!r.data?.has_drive_key);
      setKey("");
      void check();
    }
    setKeyMsg(t(r.ok ? "admin.ed.saved" : "photos.drive.bad"));
  };
  const anyLink = albums.some((a) => a.sources.some(isLink));
  const anyDrive = hasKey || albums.some((a) => a.sources.some((s) => /^https:\/\/drive\.google\.com\//i.test(s.trim())));

  return (
    <section class="card stack" aria-labelledby="ph-h" id="photos">
      <h2 id="ph-h">{t("photos.title")}</h2>
      <p class="muted">{t("photos.intro")}</p>
      {albums.map((a) => (
        <AlbumRow
          key={a.id}
          a={a}
          result={results[a.id]}
          checking={checking && !results[a.id]}
          set={(x) => {
            setResults(({ [a.id]: _, ...rest }) => rest);
            set(albums.map((y) => (y.id === a.id ? x : y)));
          }}
          remove={() => set(albums.filter((y) => y.id !== a.id))}
        />
      ))}
      <div class="row">
        <button class="btn" disabled={albums.length >= 24} onClick={add}>{t("photos.add")}</button>
      </div>
      <label class="toggle">
        <input type="checkbox" checked={props.online} onChange={(e) => props.setOnline((e.target as HTMLInputElement).checked)} />
        <span>{t("photos.online")}<small class="muted"> {t("photos.online.help")}</small></span>
      </label>
      {anyLink && !props.online ? <p class="warn small">{t("photos.online.needed")}</p> : null}
      <details class="tips">
        <summary>{t("photos.how")}</summary>
        <ul>
          {["folder", "google", "icloud", "drive", "web"].map((k) => <li><strong>{t(`photos.how.${k}`)}</strong> {t(`photos.how.${k}.text`)}</li>)}
        </ul>
      </details>
      {anyDrive ? (
        <div class="field">
          <label for="ph-key">{t("photos.drive.key")}</label>
          <div class="row">
            <input id="ph-key" type="password" autocomplete="off" value={key} placeholder={hasKey ? t("photos.drive.stored") : ""} onInput={(e) => setKey(val(e))} />
            <button class="btn" disabled={!key.trim()} onClick={() => void saveKey(key)}>{t("admin.ed.save")}</button>
            {hasKey ? <button class="btn" onClick={() => void saveKey("")}>{t("photos.drive.remove")}</button> : null}
            <span role="status" class="muted">{keyMsg}</span>
          </div>
          <small class="muted">{t("photos.drive.help")}</small>
        </div>
      ) : null}
    </section>
  );
}

// ---------- photo frame options ----------

function Field(props: { label: string; children: ComponentChildren }) {
  return (
    <label class="field">
      <span>{props.label}</span>
      {props.children}
    </label>
  );
}

/** A small stand-in picture for the frame previews. */
function Scene() {
  return <div class="fr-scene" aria-hidden="true"><i /><i /><i /></div>;
}

const frameName = (f: Frame) => (PRESETS.some((p) => p.id === f.id) ? t(`frame.${f.id}`) : f.name || t("frame.mine"));

function FrameDesigner(props: { frame: Frame; save: (f: Frame) => void; cancel: () => void }) {
  const [f, setF] = useState(props.frame);
  const [err, setErr] = useState("");
  const up = (p: Partial<Frame>) => setF({ ...f, ...p });
  const slider = (k: "width" | "bottom" | "mat" | "radius", max: number) => (
    <Field label={`${t(`frame.${k}`)}: ${f[k]}%`}>
      <input type="range" min={0} max={max} value={f[k]} onInput={(e) => up({ [k]: Number(val(e)) })} />
    </Field>
  );
  const color = (k: "color" | "color2" | "mat_color") => (
    <Field label={t(`frame.${k}`)}>
      <input type="color" value={f[k]} onInput={(e) => up({ [k]: val(e) })} />
    </Field>
  );
  return (
    <div class="stack frame-designer" role="group" aria-label={t("frame.design")}>
      <h4>{t("frame.design")}</h4>
      <div class="frame-big"><FrameView frame={f}><Scene /></FrameView></div>
      <Field label={t("frame.name")}>
        <input type="text" maxLength={40} value={f.name} onInput={(e) => up({ name: val(e) })} />
      </Field>
      <Field label={t("frame.style")}>
        <select value={f.style} onChange={(e) => up({ style: val(e) as FrameStyle })}>
          {FRAME_STYLES.map((s) => <option value={s}>{t(`frame.style.${s}`)}</option>)}
        </select>
      </Field>
      <div class="row">
        {color("color")}
        {f.style === "solid" ? null : color("color2")}
        {f.mat ? color("mat_color") : null}
      </div>
      {slider("width", 25)}
      {slider("bottom", 25)}
      {slider("mat", 25)}
      {slider("radius", 50)}
      <Field label={t("frame.corner")}>
        <input type="text" value={f.corner} onInput={(e) => up({ corner: [...val(e)].slice(0, 8).join("") })} />
        <small class="muted">{t("frame.corner.help")}</small>
      </Field>
      <label class="toggle">
        <input type="checkbox" checked={f.shadow} onChange={(e) => up({ shadow: (e.target as HTMLInputElement).checked })} />
        <span>{t("frame.shadow")}</span>
      </label>
      <Field label={t("frame.image")}>
        <input
          type="file"
          accept="image/png,image/webp,image/gif"
          onChange={(e) => {
            const file = (e.target as HTMLInputElement).files?.[0];
            if (!file) return;
            if (!/^image\/(png|webp|gif)$/.test(file.type) || file.size > 256 * 1024) return setErr(t("frame.image.bad"));
            const r = new FileReader();
            r.onload = () => (setErr(""), up({ image: String(r.result) }));
            r.readAsDataURL(file);
          }}
        />
        <small class="muted">{t("frame.image.help")}</small>
      </Field>
      {f.image ? <button class="btn" onClick={() => up({ image: "" })}>{t("frame.image.remove")}</button> : null}
      {err ? <p class="error">{err}</p> : null}
      <div class="row">
        <button class="btn primary" onClick={() => props.save({ ...f, name: f.name.trim() || t("frame.mine") })}>{t("frame.save")}</button>
        <button class="btn" onClick={props.cancel}>{t("admin.pair.cancel")}</button>
      </div>
    </div>
  );
}

export function PhotoFrameForm(props: {
  w: Widget;
  frames: Frame[];
  set: (c: Record<string, unknown>) => void;
  /** Saves the frame list and this widget's options in one go. */
  setFrames: (frames: Frame[], c: Record<string, unknown>) => void;
}) {
  const { w, frames, set } = props;
  const c = w.config;
  const [albums, setAlbums] = useState<Album[] | null>(null);
  const [edit, setEdit] = useState<Frame | null>(null);
  useEffect(() => {
    void fetch("/api/everyday", { credentials: "same-origin" }).then((r) => r.json()).then((j) => setAlbums(j.settings.photo_albums));
  }, []);
  useEffect(() => setEdit(null), [w.id]);

  const delay = splitDelay(delaySeconds(c.interval_s));
  const [unit, setUnit] = useState(delay.unit);
  const size = { s: 1, m: 60, h: 3600 };
  const secs = delaySeconds(c.interval_s);
  const pick = (k: string, label: string, opts: string[], def: string) => (
    <Field label={label}>
      <select value={String(c[k] ?? def)} onChange={(e) => set({ ...c, [k]: val(e) })}>
        {opts.map((o) => <option value={o}>{t(`photo.${k}.${o}`)}</option>)}
      </select>
    </Field>
  );
  const chosen = findFrame(c.frame, frames);
  const own = !!chosen && frames.some((f) => f.id === chosen.id);

  if (edit) {
    return (
      <FrameDesigner
        key={edit.id}
        frame={edit}
        cancel={() => setEdit(null)}
        save={(f) => {
          props.setFrames(frames.some((x) => x.id === f.id) ? frames.map((x) => (x.id === f.id ? f : x)) : [...frames, f], { ...c, frame: f.id });
          setEdit(null);
        }}
      />
    );
  }
  return (
    <>
      <Field label={t("photo.album")}>
        <select value={String(c.album ?? "")} onChange={(e) => set({ ...c, album: val(e) })}>
          <option value="">{albums?.length ? t("photo.album.first", { name: albums[0].name }) : t("photo.album.none")}</option>
          {albums?.map((a) => <option value={a.id}>{a.name}</option>)}
        </select>
        <small class="muted">{t("photo.album.help")}</small>
      </Field>
      <fieldset class="field">
        <legend>{t("photo.delay")}</legend>
        <div class="row">
          <input type="number" aria-label={t("photo.delay")} min={unit === "s" ? 3 : 1} max={unit === "h" ? 24 : 600} value={Math.round((secs / size[unit]) * 100) / 100} onChange={(e) => set({ ...c, interval_s: delaySeconds((Number(val(e)) || 0) * size[unit]) })} />
          <select aria-label={t("photo.unit")} value={unit} onChange={(e) => {
            const u = val(e) as "s" | "m" | "h";
            const n = Math.max(u === "s" ? 3 : 1, Math.round(secs / size[unit]));
            setUnit(u);
            set({ ...c, interval_s: delaySeconds(n * size[u]) });
          }}>
            {(["s", "m", "h"] as const).map((u) => <option value={u}>{t(`photo.unit.${u}`)}</option>)}
          </select>
        </div>
      </fieldset>
      {pick("order", t("photo.order"), ["name", "shuffle"], "name")}
      {pick("transition", t("photo.transition"), ["fade", "slide", "zoom", "none"], "fade")}
      {pick("area", t("photo.area"), ["tile", "page"], "tile")}
      {pick("fit", t("editor.fit"), ["cover", "contain"], "cover")}
      <fieldset class="field">
        <legend>{t("photo.frame")}</legend>
        <div class="frame-grid" role="radiogroup" aria-label={t("photo.frame")}>
          <button type="button" role="radio" aria-checked={!chosen} class={`frame-pick ${chosen ? "" : "on"}`} onClick={() => set({ ...c, frame: "" })}>
            <span class="frame-small"><Scene /></span>
            <span>{t("frame.none")}</span>
          </button>
          {[...frames, ...PRESETS].map((f) => (
            <button type="button" role="radio" key={f.id} aria-checked={chosen?.id === f.id} class={`frame-pick ${chosen?.id === f.id ? "on" : ""}`} onClick={() => set({ ...c, frame: f.id })}>
              <span class="frame-small"><FrameView frame={f}><Scene /></FrameView></span>
              <span>{frameName(f)}</span>
            </button>
          ))}
        </div>
      </fieldset>
      <div class="row">
        <button class="btn" disabled={frames.length >= MAX_FRAMES} onClick={() => setEdit({ ...(chosen ?? BASE_FRAME), id: newFrameId(frames), name: "" })}>{t(chosen ? "frame.newFrom" : "frame.new")}</button>
        {own ? <button class="btn" onClick={() => setEdit(chosen)}>{t("frame.edit")}</button> : null}
        {own ? (
          <button class="btn danger" onClick={() => {
            if (confirm(t("frame.delete.confirm", { name: chosen.name }))) props.setFrames(frames.filter((x) => x.id !== chosen.id), { ...c, frame: "" });
          }}>{t("frame.delete")}</button>
        ) : null}
      </div>
    </>
  );
}
