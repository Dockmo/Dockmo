// The dock: pages of widgets on a grid, swiped sideways (CSS scroll snap),
// page dots, return home when idle, night dim, OLED pixel shift, themes.

import { useEffect, useRef, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import { inWindow, isEmpty, layoutTopics, type Layout, type Page, type Widget } from "../shared/layout.ts";
import { dockPortrait } from "./orientation.ts";
import { action, data, dismissNote, gotoReq, isDesk, isPreview, previewPage, layout, notes, pcName, pingMs, subscribe, unpair } from "./connection.ts";
import { addonEmpty } from "./addon.tsx";
import { HoldButton } from "./hold.tsx";
import { goFullscreen, lostFullscreen } from "./fullscreen.ts";
import { wake } from "./wakelock.ts";
import { Icon } from "../shared/icons.tsx";
import { WIDGETS } from "./widgets.tsx";
import { PromptBanner } from "./ai.tsx";
import { applyLook, customTheme } from "../shared/look.ts";
import { fullPhoto, PhotoFrame } from "./photo.tsx";

/** The old default accent; styles other than classic bring their own. */
const CLASSIC_ACCENT = "#4fd1c5";

function applySettings(l: Layout) {
  const s = l.settings;
  const root = document.documentElement;
  root.classList.toggle("large-text", s.large_text);
  root.classList.toggle("high-contrast", s.high_contrast);
  applyLook(s, true); // after the classes: high contrast has no backdrop
  const ownLook = !!s.look && s.look !== "classic";
  // A theme someone made has its own accent.
  const custom = !customTheme(s) && /^#[0-9a-f]{6}$/i.test(s.accent) && !(ownLook && s.accent.toLowerCase() === CLASSIC_ACCENT);
  if (custom) root.style.setProperty("--accent", s.accent);
  else root.style.removeProperty("--accent");
}

/** On a portrait screen, a landscape page (more columns than rows) is shown
 * turned: columns become rows. Same for the reverse. */
function fitPage(page: Page, portrait: boolean): Page {
  const landscapePage = page.cols > page.rows;
  const portraitPage = page.rows > page.cols;
  if (!(portrait && landscapePage) && !(!portrait && portraitPage)) return page;
  return {
    ...page,
    cols: page.rows,
    rows: page.cols,
    widgets: page.widgets.map((w) => ({ ...w, x: w.y, y: w.x, w: w.h, h: w.w })),
  };
}

/** A photo frame set to fill its page, behind the other widgets. */
const fills = (w: Widget) => w.kind === "photo_frame" && w.config.area === "page";
const pageFills = (p: Page | undefined) => !!p?.widgets.some(fills);
/** A page that is only a Deskbot or one pet fills the screen: no margins. */
const isBleed = (p: Page | undefined): boolean => {
  const w = p?.widgets[0];
  return !!p && !!w && p.widgets.length === 1 && (w.kind === "deskbot" || w.kind === "pet") && w.w === p.cols && w.h === p.rows;
};

function PageView(props: { page: Page }) {
  const page = fitPage(props.page, dockPortrait.value);
  return (
    <section class={`page ${pageFills(page) ? "has-fill" : ""}${isBleed(page) ? " bleed" : ""}`} aria-label={page.name}>
      <div
        class="grid-page"
        ref={(el) => {
          if (!el) return;
          el.style.setProperty("--cols", String(page.cols));
          el.style.setProperty("--rows", String(page.rows));
        }}
      >
        {page.widgets.map((w) => {
          const W = WIDGETS[w.kind];
          // Hide-when-empty keeps the widget mounted (an add-on must be able
          // to say it has something again) but invisible.
          const hide = w.config.hide_empty === true && isEmpty(w, data.value, addonEmpty.value[`${props.page.id}/${w.id}`]);
          return (
            <div
              key={w.id}
              class={`cell k-${w.kind}${hide ? " empty-hidden" : ""}${fills(w) ? " fill-page" : ""}`}
              aria-hidden={hide ? "true" : undefined}
              ref={(el) => {
                if (!el) return;
                el.style.gridColumn = `${w.x + 1} / span ${w.w}`;
                el.style.gridRow = `${w.y + 1} / span ${w.h}`;
              }}
            >
              {W ? <W w={w} page={props.page.id} /> : null}
            </div>
          );
        })}
      </div>
    </section>
  );
}

/** Visible countdown before an automatic page switch; can be cancelled. */
function Countdown(props: { page: string; reason: string; secs: number; onGo: () => void; onCancel: () => void }) {
  const [left, setLeft] = useState(props.secs);
  useEffect(() => {
    const end = Date.now() + props.secs * 1000;
    const id = setInterval(() => {
      const l = Math.ceil((end - Date.now()) / 1000);
      if (l <= 0) {
        clearInterval(id);
        props.onGo();
      } else setLeft(l);
    }, 200);
    return () => clearInterval(id);
  }, []);
  return (
    <div class="switch-countdown" role="alertdialog" aria-live="assertive" aria-label={t("countdown.title")}>
      <p class="switch-countdown-text">{t("countdown.text", { page: props.page, s: left })}</p>
      {props.reason ? <p class="muted">{props.reason}</p> : null}
      <div class="row">
        <button class="btn" onClick={props.onCancel}>{t("countdown.cancel")}</button>
        <button class="btn primary" onClick={props.onGo}>{t("countdown.now")}</button>
      </div>
    </div>
  );
}

/** Notifications from the PC. Shown as text; tap to dismiss. */
function Toasts() {
  const list = notes.value;
  if (!list.length) return null;
  return (
    <div class="toasts" role="status" aria-live="polite">
      {list.map((n) => (
        <button key={n.id} class={`toast ${n.level}`} onClick={() => dismissNote(n.id)}>
          <strong>{n.title}</strong>
          {n.body ? <span>{n.body}</span> : null}
        </button>
      ))}
    </div>
  );
}

function ConnectionTest() {
  const [result, setResult] = useState("");
  const run = async (id: string, heldMs?: number) => {
    setResult("");
    const r = await action(id, { heldMs, onWaiting: () => setResult(t("panel.approval.waiting")) });
    setResult(r.ok ? t("panel.result.ok") : t("panel.result.error", { error: r.error ?? "?" }));
  };
  return (
    <details class="tips">
      <summary>{t("panel.test.title")}</summary>
      <div class="row">
        <button class="btn" onClick={() => run("test.safe")}>{t("panel.test.safe")}</button>
        <button class="btn" onClick={() => run("test.risky")}>{t("panel.test.risky")}</button>
        <HoldButton label={t("panel.test.power")} ms={1500} onFire={(ms) => run("test.power", ms)} />
      </div>
      <p class="result" aria-live="polite">{result}</p>
    </details>
  );
}

function Menu(props: { onClose: () => void }) {
  const wakeText = { off: "wake.off", wakelock: "wake.wakelock", video: "wake.video", failed: "wake.failed" }[wake.value];
  return (
    <div class="sheet-backdrop" onClick={props.onClose}>
      <div class="sheet" role="dialog" aria-label={t("panel.menu")} onClick={(e) => e.stopPropagation()}>
        <p>
          <span class="dot ok" aria-hidden="true" /> {t("panel.connected", { pc: pcName.value })}
          {pingMs.value !== null ? <span class="muted"> · {t("panel.ping", { ms: pingMs.value })}</span> : null}
        </p>
        <p class={`wake ${wake.value}`}>{t(wakeText)}</p>
        <details class="tips">
          <summary>{t("keepawake.title")}</summary>
          <p>{t("keepawake.android")}</p>
          <p>{t("keepawake.ios")}</p>
          <p>{t("keepawake.general")}</p>
        </details>
        <ConnectionTest />
        <div class="row">
          <button class="btn" onClick={() => location.reload()}>{t("panel.reload")}</button>
          {isDesk ? null : <button class="btn" onClick={() => confirm(t("panel.unpair.confirm")) && void unpair()}>{t("panel.unpair")}</button>}
          <button class="btn primary" onClick={props.onClose}>{t("panel.close")}</button>
        </div>
      </div>
    </div>
  );
}

export function Dock() {
  const [menu, setMenu] = useState(false);
  // Only the dock turns with the orientation setting; start and pairing
  // screens stay readable the way the phone is held.
  useEffect(() => {
    document.documentElement.classList.add("docked");
    return () => document.documentElement.classList.remove("docked");
  }, []);
  const l = layout.value;
  const scroller = useRef<HTMLDivElement>(null);
  const [index, setIndex] = useState(0);
  const [dim, setDim] = useState(false);
  const shiftRef = useRef<HTMLDivElement>(null);
  const homeIndex = l ? Math.max(0, l.pages.findIndex((p) => p.id === l.home)) : 0;
  const indexRef = useRef(0);
  indexRef.current = index;
  const [pending, setPending] = useState<{ index: number; secs: number; reason: string; remember: boolean; id: number } | null>(null);
  /** Page before the last automatic switch, for "return". */
  const beforeAuto = useRef<number | null>(null);

  useEffect(() => {
    if (l) applySettings(l);
  }, [l]);

  // Jump to a page at once, without the slide.
  const jump = (i: number) => {
    if (!scroller.current) return;
    scroller.current.scrollLeft = i * scroller.current.clientWidth;
    setIndex(i);
  };

  // Start on the home page (in the editor's preview: the page being edited).
  useEffect(() => {
    if (!l) return;
    const want = isPreview ? l.pages.findIndex((p) => p.id === previewPage.value) : -1;
    jump(want >= 0 ? want : homeIndex);
  }, [l?.pages.length]);

  // Subscribe to the data the visible page needs.
  useEffect(() => {
    subscribe(layoutTopics(l, l?.pages[index]));
  }, [l, index]);

  // Return home after inactivity.
  useEffect(() => {
    const secs = isPreview ? 0 : (l?.settings.idle_home_s ?? 0);
    if (!secs) return;
    let timer = 0;
    const reset = () => {
      clearTimeout(timer);
      timer = window.setTimeout(() => autoGo(homeIndex, l?.settings.switch_countdown_s ?? 3, t("countdown.idle"), false), secs * 1000);
    };
    reset();
    window.addEventListener("pointerdown", reset);
    return () => {
      clearTimeout(timer);
      window.removeEventListener("pointerdown", reset);
    };
  }, [l?.settings.idle_home_s, homeIndex]);

  // Night dim.
  useEffect(() => {
    const s = l?.settings;
    if (!s?.night_dim) return setDim(false);
    const check = () => setDim(inWindow(new Date(), s.night_from, s.night_to));
    check();
    const id = setInterval(check, 30_000);
    return () => clearInterval(id);
  }, [l?.settings]);

  // OLED pixel shift: move everything a few pixels every 3 minutes.
  useEffect(() => {
    if (!l?.settings.pixel_shift) return;
    const id = setInterval(() => {
      const dx = Math.round(Math.random() * 6 - 3);
      const dy = Math.round(Math.random() * 6 - 3);
      shiftRef.current?.style.setProperty("transform", `translate(${dx}px, ${dy}px)`);
    }, 180_000);
    return () => clearInterval(id);
  }, [l?.settings.pixel_shift]);

  // Preview frame: show the page being edited (also once the layout arrives).
  useEffect(() => {
    const id = previewPage.value;
    if (!id || !l) return;
    const i = l.pages.findIndex((p) => p.id === id);
    if (i >= 0) jump(i);
  }, [previewPage.value, l]);

  // Page switches asked by the PC (rules, push API).
  useEffect(() => {
    const g = gotoReq.value;
    if (!g || !l) return;
    if (g.back) {
      const b = beforeAuto.current;
      if (b === null) return;
      beforeAuto.current = null;
      autoGo(b, g.countdown_s, g.reason, false);
    } else {
      const i = l.pages.findIndex((p) => p.id === g.page);
      if (i >= 0) autoGo(i, g.countdown_s, g.reason, true);
    }
  }, [gotoReq.value]);

  const doAuto = (i: number, remember: boolean) => {
    setPending(null);
    if (i === indexRef.current) return;
    if (remember) beforeAuto.current = indexRef.current;
    goTo(i);
  };
  const autoGo = (i: number, secs: number, reason: string, remember: boolean) => {
    if (i === indexRef.current) return setPending(null);
    if (secs <= 0) return doAuto(i, remember);
    setPending({ index: i, secs, reason, remember, id: Date.now() });
  };

  const goTo = (i: number) => {
    const el = scroller.current;
    if (!el) return;
    el.scrollTo({ left: i * el.clientWidth, behavior: matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth" });
  };

  if (!l) return <main class="screen center"><p>{t("panel.loading")}</p></main>;

  return (
    <div class={`dock-root ${l.pages.some(pageFills) ? "any-fill" : ""} ${l.pages.length > 1 ? "many" : ""} ${pageFills(l.pages[index]) ? "on-fill" : ""}${isBleed(l.pages[index]) ? " bleed" : ""}`} ref={shiftRef}>
      <div
        class="pages"
        ref={scroller}
        onScroll={(e) => {
          const el = e.currentTarget as HTMLDivElement;
          const i = Math.round(el.scrollLeft / Math.max(1, el.clientWidth));
          if (i !== index) setIndex(i);
        }}
      >
        {l.pages.map((p) => (
          <PageView page={p} key={p.id} />
        ))}
      </div>
      {l.pages.length > 1 ? (
        <nav class="dots" aria-label={t("panel.pages")}>
          {l.pages.map((p, i) => (
            <button class={`dot-btn ${i === index ? "on" : ""}`} aria-label={p.name} aria-current={i === index ? "page" : undefined} onClick={() => goTo(i)}>
              <span />
            </button>
          ))}
        </nav>
      ) : null}
      {lostFullscreen.value ? (
        <button class="full-btn" onClick={() => void goFullscreen()}>
          {t("panel.fullscreen")}
        </button>
      ) : null}
      <button class="menu-btn" aria-label={t("panel.menu")} onClick={() => setMenu(true)}>
        <Icon name="app" size={18} />
      </button>
      {fullPhoto.value ? (
        <div class="ph-overlay" role="dialog" aria-label={t("kind.photo_frame")}>
          <PhotoFrame w={fullPhoto.value} page="" full />
        </div>
      ) : null}
      <PromptBanner hidden={!!l.pages[index]?.widgets.some((w) => w.kind === "ai_prompts")} />
      {menu ? <Menu onClose={() => setMenu(false)} /> : null}
      <Toasts />
      {pending ? (
        <Countdown
          key={pending.id}
          page={l.pages[pending.index]?.name ?? ""}
          reason={pending.reason}
          secs={pending.secs}
          onGo={() => doAuto(pending.index, pending.remember)}
          onCancel={() => setPending(null)}
        />
      ) : null}
      {dim ? (
        <div
          class="night-dim"
          aria-hidden="true"
          ref={(el) => el?.style.setProperty("opacity", String(1 - (l.settings.night_level ?? 0.35)))}
        />
      ) : null}
    </div>
  );
}
