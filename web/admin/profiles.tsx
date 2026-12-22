// Starter profiles: named page sets (web/templates/profiles.json) that a
// user picks on first run or later in Layout, previews, then tweaks.

import { useEffect, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import { Icon } from "../shared/icons.tsx";
import type { Layout, Page } from "../shared/layout.ts";

export interface Profile { id: string; icon: string; pages: Page[] }

let cache: Promise<Profile[]> | null = null;
export function loadProfiles(): Promise<Profile[]> {
  cache ??= fetch("/api/profiles", { credentials: "same-origin" })
    .then((r) => (r.ok ? r.json() : []))
    .catch(() => []) as Promise<Profile[]>;
  return cache;
}

export function useProfiles(): Profile[] {
  const [list, setList] = useState<Profile[]>([]);
  useEffect(() => void loadProfiles().then(setList), []);
  return list;
}

export type ApplyMode = "replace" | "add";

function freeId(base: string, taken: Set<string>): string {
  if (!taken.has(base)) return base;
  for (let i = 2; ; i++) if (!taken.has(`${base}${i}`)) return `${base}${i}`;
}

/** The layout after applying a profile. Style and other settings are kept. */
export function withProfile(layout: Layout, p: Profile, mode: ApplyMode): Layout {
  const fresh = structuredClone(p.pages);
  if (mode === "replace") {
    return { ...layout, pages: fresh, home: fresh[0]?.id ?? "", settings: { ...layout.settings, profile: p.id } };
  }
  const taken = new Set(layout.pages.map((x) => x.id));
  const added = fresh.slice(0, Math.max(0, 30 - layout.pages.length)).map((pg) => {
    const id = freeId(pg.id, taken);
    taken.add(id);
    return { ...pg, id };
  });
  return {
    ...layout,
    pages: [...layout.pages, ...added],
    settings: { ...layout.settings, profile: layout.settings.profile || p.id },
  };
}

/** True when the layout's pages are exactly the profile's defaults. */
export function matchesProfile(layout: Layout, p: Profile | undefined): boolean {
  return !!p && JSON.stringify(layout.pages) === JSON.stringify(p.pages);
}

export async function saveLayout(l: Layout): Promise<boolean> {
  const r = await fetch("/api/layout", { method: "POST", credentials: "same-origin", headers: { "Content-Type": "application/json" }, body: JSON.stringify(l) });
  return r.ok;
}

const LIVE = new Set(["cpu", "ram", "gpu", "disk", "network", "ping", "system", "media", "volume", "mixer", "mic", "audio_devices", "processes", "obs", "ai_sessions", "ai_usage", "ai_prompts"]);

/** A small schematic of one page, drawn with the current style's colours. */
export function PagePreview(props: { page: Page }) {
  const { page } = props;
  return (
    <figure class="pp">
      <div
        class="pp-grid"
        ref={(el) => {
          if (!el) return;
          el.style.gridTemplateColumns = `repeat(${page.cols}, 1fr)`;
          el.style.gridTemplateRows = `repeat(${page.rows}, 1fr)`;
          el.style.aspectRatio = `${page.cols * 1.25} / ${page.rows}`;
        }}
      >
        {page.widgets.map((w) => (
          <span
            class={`pp-w ${w.kind === "shortcut" ? "key" : LIVE.has(w.kind) ? "live" : "pocket"}`}
            title={w.kind === "shortcut" ? String(w.config.label ?? "") : t(`kind.${w.kind}`)}
            ref={(el) => {
              if (!el) return;
              el.style.gridColumn = `${w.x + 1} / span ${w.w}`;
              el.style.gridRow = `${w.y + 1} / span ${w.h}`;
            }}
          >
            {w.kind === "shortcut" ? (
              <>
                <Icon name={String(w.config.icon ?? "app")} size={14} />
                <i>{String(w.config.label ?? "")}</i>
              </>
            ) : (
              <i>{t(`kind.${w.kind}`)}</i>
            )}
          </span>
        ))}
      </div>
      <figcaption class="muted small">{page.name}</figcaption>
    </figure>
  );
}

function pagesLabel(n: number) {
  return n === 1 ? t("profile.pages.one") : t("profile.pages", { n });
}

/**
 * Profile cards plus a preview of the picked one. `onApply` gets the
 * profile and mode; the caller saves.
 */
export function ProfilePicker(props: {
  current?: string;
  showMode?: boolean;
  onApply: (p: Profile, mode: ApplyMode) => void | Promise<void>;
  extra?: preact.ComponentChildren;
}) {
  const list = useProfiles();
  const [pick, setPick] = useState<string>(props.current || "");
  const [mode, setMode] = useState<ApplyMode>("replace");
  const [busy, setBusy] = useState(false);
  const chosen = list.find((p) => p.id === pick) ?? list.find((p) => p.id === "everyday") ?? list[0];
  if (!chosen) return null;
  const name = t(`profile.${chosen.id}`);
  return (
    <div class="profiles">
      <div class="profile-grid" role="radiogroup" aria-label={t("profile.title")}>
        {list.map((p) => (
          <button
            type="button"
            role="radio"
            aria-checked={p.id === chosen.id}
            class={`profile-card ${p.id === chosen.id ? "on" : ""}`}
            data-profile={p.id}
            onClick={() => setPick(p.id)}
          >
            <span class="profile-icon" aria-hidden="true"><Icon name={p.icon} size={20} /></span>
            <strong>
              {t(`profile.${p.id}`)}
              {props.current === p.id ? <span class="muted small"> · {t("profile.yours")}</span> : null}
            </strong>
            <span class="muted small">{t(`profile.${p.id}.about`)}</span>
            <span class="muted small pc-count">{p.id === "custom" ? "" : pagesLabel(p.pages.length)}</span>
          </button>
        ))}
      </div>
      <section class="profile-preview" aria-label={t("profile.preview")} data-preview={chosen.id}>
        <div class="row spread">
          <h3>
            <Icon name={chosen.icon} size={18} /> {name}
          </h3>
          <span class="muted small">{pagesLabel(chosen.pages.length)}</span>
        </div>
        <p class="small"><strong>{t("profile.howTo")}:</strong> {t(`profile.${chosen.id}.use`)}</p>
        <div class="pp-strip">
          {chosen.pages.map((pg) => <PagePreview page={pg} />)}
        </div>
        <div class="row">
          {props.showMode ? (
            <div class="row small" role="radiogroup">
              {(["replace", "add"] as const).map((m) => (
                <label class="row">
                  <input type="radio" name="profile-mode" checked={mode === m} onChange={() => setMode(m)} />
                  {t(`profile.mode.${m}`)}
                </label>
              ))}
            </div>
          ) : null}
          <button
            class="btn primary"
            disabled={busy}
            onClick={async () => {
              setBusy(true);
              try {
                await props.onApply(chosen, props.showMode ? mode : "replace");
              } finally {
                setBusy(false);
              }
            }}
          >
            {t("profile.use", { name })}
          </button>
          {props.extra}
        </div>
      </section>
    </div>
  );
}

/** First-run card on the PC page, shown until a profile is picked or skipped. */
export function Welcome(props: { onDone: () => void }) {
  const [layout, setLayout] = useState<Layout | null>(null);
  useEffect(() => {
    void fetch("/api/layout", { credentials: "same-origin" }).then((r) => r.json()).then(setLayout).catch(() => {});
  }, []);
  if (!layout || layout.settings.profile) return null;
  const finish = async (l: Layout) => {
    if (await saveLayout(l)) {
      setLayout(l);
      props.onDone();
    }
  };
  return (
    <section class="card welcome stack" aria-labelledby="welcome-h">
      <h2 id="welcome-h">{t("profile.welcome.title")}</h2>
      <p class="muted">{t("profile.welcome.body")}</p>
      <ProfilePicker
        onApply={(p) => finish(withProfile(layout, p, "replace"))}
        extra={
          <button class="btn" onClick={async () => {
            const list = await loadProfiles();
            const id = matchesProfile(layout, list.find((p) => p.id === "everyday")) ? "everyday" : "custom";
            await finish({ ...layout, settings: { ...layout.settings, profile: id } });
          }}>
            {t("profile.welcome.skip")}
          </button>
        }
      />
    </section>
  );
}

/** Profile line at the top of the layout editor: change, or reset to default. */
export function ProfileBar(props: { layout: Layout; commit: (l: Layout) => void; onApplied: () => void }) {
  const list = useProfiles();
  const [open, setOpen] = useState(false);
  const { layout } = props;
  const cur = list.find((p) => p.id === layout.settings.profile);
  const same = matchesProfile(layout, cur);
  const name = cur ? t(`profile.${cur.id}`) : "";
  return (
    <div class="profile-bar stack">
      <div class="row spread">
        <span class="row">
          {cur ? <Icon name={cur.icon} size={16} /> : null}
          <span>{cur ? t("profile.current", { name }) : t("profile.none")}</span>
          {cur ? <span class={`badge ${same ? "" : "warn"}`}>{same ? t("profile.asDefault") : t("profile.customized")}</span> : null}
        </span>
        <span class="row">
          <button class="btn" aria-expanded={open} onClick={() => setOpen(!open)}>{open ? t("profile.close") : t("profile.change")}</button>
          <button
            class="btn"
            disabled={!cur || same}
            onClick={() => {
              if (!cur || !confirm(t("profile.reset.confirm", { name }))) return;
              props.commit(withProfile(layout, cur, "replace"));
              props.onApplied();
            }}
          >
            {t("profile.reset")}
          </button>
        </span>
      </div>
      {open ? (
        <ProfilePicker
          current={layout.settings.profile}
          showMode
          onApply={(p, mode) => {
            if (mode === "replace" && !matchesProfile(layout, cur) && !confirm(t("profile.replace.confirm", { name: t(`profile.${p.id}`) }))) return;
            props.commit(withProfile(layout, p, mode));
            props.onApplied();
            setOpen(false);
          }}
        />
      ) : null}
    </div>
  );
}
