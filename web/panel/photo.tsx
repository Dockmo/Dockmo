// Photo frame: a slideshow of one album. The PC lists and loads the pictures
// (folders, and links if switched on); the phone asks for them by number.
// Runs in its tile, behind a whole page, or full screen.

import { signal } from "@preact/signals";
import { useEffect, useRef, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import type { Widget } from "../shared/layout.ts";
import { FrameView } from "../shared/frame-view.tsx";
import { findFrame } from "../shared/frames.ts";
import { Icon } from "../shared/icons.tsx";
import { delaySeconds, playOrder, type AlbumInfo } from "../shared/photos.ts";
import { action, data, isPreview, layout, photoUrl } from "./connection.ts";
import { cfg } from "./util.ts";

/** The photo widget shown full screen, if any. */
export const fullPhoto = signal<Widget | null>(null);

/** Where each widget's show is, so full screen goes on from the same picture. */
const places = new Map<string, number>();

const FADE_MS = 1200;
const REASONS = ["none", "off", "folder", "drive_key", "drive_key_bad", "icloud_new", "private", "not_found", "unreachable"];

interface Slide {
  key: number;
  url: string;
  n: number;
}

/** True while the element is on screen: other dock pages stay mounted. */
function useOnScreen(ref: { current: HTMLElement | null }): boolean {
  const [on, setOn] = useState(false);
  useEffect(() => {
    if (!ref.current) return;
    let seen = false;
    const set = () => setOn(seen && !document.hidden);
    const io = new IntersectionObserver((e) => {
      seen = e[e.length - 1].isIntersecting;
      set();
    }, { threshold: 0.2 });
    io.observe(ref.current);
    document.addEventListener("visibilitychange", set);
    return () => {
      io.disconnect();
      document.removeEventListener("visibilitychange", set);
    };
  }, []);
  return on;
}

async function getPicture(album: string, n: number): Promise<string | null> {
  const r = await fetch(photoUrl(album, n), { credentials: "same-origin" });
  if (!r.ok) return null;
  const url = URL.createObjectURL(await r.blob());
  try {
    // Fails for types this browser can't show (HEIC on most phones).
    const img = new Image();
    img.src = url;
    await img.decode();
    return url;
  } catch {
    URL.revokeObjectURL(url);
    return null;
  }
}

export function PhotoFrame(props: { w: Widget; page: string; full?: boolean }) {
  const { w, full } = props;
  const root = useRef<HTMLDivElement>(null);
  const onScreen = useOnScreen(root);
  const active = onScreen && (full || !fullPhoto.value);
  const album = String(cfg(w, "album", ""));
  const every = delaySeconds(cfg(w, "interval_s", 30));
  const shuffle = w.config.order === "shuffle";
  const move = String(cfg(w, "transition", "fade"));
  const fit = w.config.fit === "contain" ? "contain" : "cover";
  const frame = findFrame(cfg(w, "frame", ""), layout.value?.settings.frames);

  const known = (data.value["ed_photos"] as { albums?: AlbumInfo[] } | undefined)?.albums;
  const seen = album ? known?.find((a) => a.id === album) : known?.[0];
  const [opened, setOpened] = useState<AlbumInfo | null>(null);
  const info = opened ?? seen;
  const count = info?.count ?? 0;

  // Ask the PC to load the album, again every minute, and at once when the
  // album list or its settings change on the PC.
  const stamp = known ? `${seen?.id ?? ""}/${seen?.state ?? ""}/${seen?.count ?? 0}` : "";
  useEffect(() => {
    if (!active) return;
    let dead = false;
    const ask = () =>
      void action("photo.open", { args: { album } }).then((r) => {
        if (!dead && r.ok && r.data) setOpened(r.data as AlbumInfo);
      });
    ask();
    const id = setInterval(ask, 60_000);
    return () => {
      dead = true;
      clearInterval(id);
    };
  }, [active, album, stamp]);

  const [slides, setSlides] = useState<Slide[]>([]);
  const [playing, setPlaying] = useState(true);
  const [bad, setBad] = useState(false);
  const order = useRef<number[]>([]);
  const pos = useRef(0);
  const key = useRef(0);
  const busy = useRef(0);
  const live = useRef<Slide[]>([]);
  live.current = slides;

  /** Shows the next (or previous) picture that loads. */
  const step = async (by: number) => {
    if (!count) return;
    const job = ++busy.current;
    for (let tries = 0; tries < Math.min(count, 12); tries++) {
      let p = pos.current + by;
      if (p >= order.current.length) {
        order.current = playOrder(count, shuffle, order.current[order.current.length - 1]);
        p = 0;
      } else if (p < 0) p = order.current.length - 1;
      pos.current = p;
      const n = order.current[p];
      const url = await getPicture(album, n).catch(() => null);
      if (job !== busy.current) {
        if (url) URL.revokeObjectURL(url);
        return;
      }
      if (url) {
        places.set(w.id, n);
        setBad(false);
        setSlides((s) => {
          for (const old of s.slice(0, -1)) URL.revokeObjectURL(old.url);
          return [...s.slice(-1), { key: ++key.current, url, n }];
        });
        return;
      }
      if (by === 0) by = 1;
    }
    setBad(true);
  };

  const clear = () =>
    setSlides((s) => {
      for (const x of s) URL.revokeObjectURL(x.url);
      return [];
    });
  // Another album: start over. (Runs on mount too, when there is nothing to clear.)
  useEffect(() => {
    busy.current++;
    clear();
    setBad(false);
    setOpened(null);
  }, [album]);
  // New order when the pictures or the setting change, from the picture shown.
  useEffect(() => {
    order.current = playOrder(count, shuffle);
    pos.current = Math.max(0, order.current.indexOf(places.get(w.id) ?? -1));
    if (!count) {
      busy.current++;
      clear();
    }
  }, [album, count, shuffle]);
  const empty = !slides.length;
  useEffect(() => {
    if (active && count && empty) void step(0);
  }, [active, album, count, empty]);

  // The next picture, `every` seconds after the last one appeared. A single
  // picture is loaded again too: it may be a camera link.
  const top = slides[slides.length - 1];
  useEffect(() => {
    if (!active || !playing || !count || (!top && !bad)) return;
    const secs = bad || count === 1 ? Math.max(60, every) : every;
    const id = setTimeout(() => void step(count === 1 ? 0 : 1), secs * 1000);
    return () => clearTimeout(id);
  }, [active, playing, count, every, top?.key, bad]);

  // Drop the old picture once the new one covers it.
  useEffect(() => {
    if (slides.length < 2) return;
    const id = setTimeout(() => setSlides((s) => {
      for (const old of s.slice(0, -1)) URL.revokeObjectURL(old.url);
      return s.slice(-1);
    }), FADE_MS + 100);
    return () => clearTimeout(id);
  }, [top?.key]);
  useEffect(() => () => {
    busy.current++;
    for (const s of live.current) URL.revokeObjectURL(s.url);
  }, []);

  // Controls stay for 5 seconds after the last touch; 0 = hidden.
  const [bar, setBar] = useState(0);
  useEffect(() => {
    if (!bar) return;
    const id = setTimeout(() => setBar(0), 5000);
    return () => clearTimeout(id);
  }, [bar]);
  useEffect(() => {
    if (!full) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") fullPhoto.value = null;
      if (e.key === "ArrowRight") void step(1);
      if (e.key === "ArrowLeft") void step(-1);
    };
    addEventListener("keydown", onKey);
    return () => removeEventListener("keydown", onKey);
  });
  const downX = useRef<number | null>(null);

  let body;
  if (count && top) {
    body = slides.map((s) => (
      <img
        key={s.key}
        class={`ph-img ${fit} ph-${move}`}
        src={s.url}
        alt={t("ed.photo.alt", { n: s.n + 1 })}
        ref={(el) => el?.style.setProperty("--ph-time", `${every + 2}s`)}
      />
    ));
  } else {
    const state = bad ? "unreadable" : (info?.state ?? "loading");
    const text = state === "loading" || state === "ok" ? t("ed.loading") : REASONS.includes(state) || state === "unreadable" ? t(`ed.photo.${state}`) : t("ed.photo.empty");
    body = <div class="empty ed-note">{text}</div>;
  }
  const show = (
    <div class={`ph-stage ${frame ? "framed" : ""}`}>
      {body}
    </div>
  );
  return (
    <div class={`ph ${full ? "ph-full" : ""}`} ref={root}>
      {frame ? <FrameView frame={frame}>{show}</FrameView> : show}
      {top && !isPreview ? (
        <>
          <button
            class="ph-tap"
            aria-label={t("ed.photo.controls")}
            aria-expanded={bar > 0}
            onPointerDown={(e) => (downX.current = e.clientX)}
            onClick={(e) => {
              const dx = downX.current === null ? 0 : e.clientX - downX.current;
              downX.current = null;
              if (full && Math.abs(dx) > 50) void step(dx < 0 ? 1 : -1);
              else setBar(bar ? 0 : 1);
            }}
          />
          {bar ? (
            <div class="ph-bar" role="toolbar" onClick={() => setBar(bar + 1)} aria-label={t("ed.photo.controls")}>
              <button onClick={() => void step(-1)} aria-label={t("ed.photo.prev")}><Icon name="left" size={22} /></button>
              <button onClick={() => setPlaying(!playing)} aria-label={t(playing ? "ed.photo.pause" : "ed.photo.play")}><Icon name={playing ? "pause" : "play"} size={22} /></button>
              <button onClick={() => void step(1)} aria-label={t("ed.photo.next")}><Icon name="right" size={22} /></button>
              <button onClick={() => (fullPhoto.value = full ? null : w)} aria-label={t(full ? "ed.photo.exitFull" : "ed.photo.full")}><Icon name={full ? "close" : "expand"} size={22} /></button>
            </div>
          ) : null}
        </>
      ) : null}
    </div>
  );
}
