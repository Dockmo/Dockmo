// Installing Dockmo as a normal app, and removing it, from the PC page.

import { signal } from "@preact/signals";
import { useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import type { Status } from "./api.ts";

interface Gone { program?: string | null; settings?: string | null; errors?: string[]; os: string }
/** Set once Dockmo is removed: this page is all that is left of it. */
export const gone = signal<Gone | null>(null);
const installing = signal<"" | "busy" | "done">("");
const failed = signal("");

const LATER = "dockmo-install-later";
const later = signal(localStorage.getItem(LATER) === "1");

async function call(body: unknown): Promise<Gone | null> {
  failed.value = "";
  try {
    const r = await fetch("/api/setup", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      credentials: "same-origin",
      body: JSON.stringify(body),
    });
    const j = await r.json();
    if (r.ok) return j;
    failed.value = j.message ?? j.error;
  } catch (e) {
    failed.value = String(e);
  }
  return null;
}

const os = (s: Status) => (["windows", "macos"].includes(s.setup!.os) ? s.setup!.os : "linux");

function Install(props: { children?: preact.ComponentChildren }) {
  if (installing.value === "done") return <p role="status">{t("admin.setup.installing")}</p>;
  return (
    <>
      <p class="muted small">{t("admin.setup.keeps")}</p>
      <div class="row">
        <button
          class="btn primary"
          disabled={installing.value === "busy"}
          onClick={async () => {
            installing.value = "busy";
            installing.value = (await call({ action: "install" })) ? "done" : "";
          }}
        >
          {t("admin.setup.install")}
        </button>
        {props.children}
      </div>
      {failed.value ? <p class="warn" role="alert">{t("admin.setup.failed", { why: failed.value })}</p> : null}
    </>
  );
}

/** The offer at the top of the page, until it is taken or put off. */
export function InstallNotice(props: { s: Status }) {
  if (props.s.setup?.kind !== "portable" || later.value) return null;
  return (
    <section class="card" aria-labelledby="inst-h" data-setup="offer">
      <h2 id="inst-h">{t("admin.setup.offer.title")}</h2>
      <p>{t(`admin.setup.offer.${os(props.s)}`)}</p>
      <Install>
        <button
          class="btn"
          onClick={() => {
            localStorage.setItem(LATER, "1");
            later.value = true;
          }}
        >
          {t("admin.setup.later")}
        </button>
      </Install>
    </section>
  );
}

function Remove(props: { s: Status }) {
  const [open, setOpen] = useState(false);
  const [settings, setSettings] = useState(false);
  const [busy, setBusy] = useState(false);
  if (!open) {
    return (
      <p>
        <button class="btn danger" onClick={() => setOpen(true)}>{t("admin.setup.remove")}</button>
      </p>
    );
  }
  return (
    <div role="group" aria-labelledby="rm-h">
      <h3 id="rm-h">{t("admin.setup.remove.title")}</h3>
      <p>{t("admin.setup.remove.body")}</p>
      <label class="toggle">
        <input type="checkbox" checked={settings} onChange={(e) => setSettings((e.target as HTMLInputElement).checked)} />
        <span>{t("admin.setup.remove.settings")}</span>
      </label>
      <div class="row">
        <button
          class="btn danger"
          disabled={busy}
          onClick={async () => {
            setBusy(true);
            const left = await call({ action: "remove", settings });
            if (left) gone.value = { ...left, os: os(props.s) };
            setBusy(false);
          }}
        >
          {t("admin.setup.remove.yes")}
        </button>
        <button class="btn" onClick={() => setOpen(false)}>{t("admin.setup.cancel")}</button>
      </div>
      {failed.value ? <p class="warn" role="alert">{t("admin.setup.failed", { why: failed.value })}</p> : null}
    </div>
  );
}

/** The section that is always there. */
export function SetupSettings(props: { s: Status }) {
  const { s } = props;
  const kind = s.setup?.kind;
  if (!kind) return null;
  const own = kind === "installed" || kind === "portable" || kind === "bare";
  return (
    <section class="card" aria-labelledby="setup-h" data-setup={kind}>
      <h2 id="setup-h">{t("admin.setup.title")}</h2>
      {kind === "installed" ? <p>{t(`admin.setup.installed.${os(s)}`)}</p> : null}
      {kind === "bare" ? <p>{t("admin.setup.bare")}</p> : null}
      {kind === "portable" && later.value ? (
        <>
          <p>{t(`admin.setup.offer.${os(s)}`)}</p>
          <Install />
        </>
      ) : null}
      {own ? <Remove s={s} /> : <p>{t(`admin.setup.managed.${kind}`)}</p>}
    </section>
  );
}

export function Goodbye() {
  const g = gone.value!;
  return (
    <main class="wrap" data-setup="gone">
      <h1>{t("admin.setup.gone.title")}</h1>
      <p>{t("admin.setup.gone.body")}</p>
      {g.program ? <p>{t("admin.setup.gone.program")} <code>{g.program}</code></p> : null}
      {g.settings ? <p>{t("admin.setup.gone.settings")} <code>{g.settings}</code></p> : null}
      {g.errors?.length ? <p class="warn">{t("admin.setup.gone.errors")} {g.errors.join("; ")}</p> : null}
      <p class="muted">{t("admin.setup.gone.phone")}</p>
      {g.os === "windows" ? <p class="muted">{t("admin.setup.gone.windows")}</p> : null}
    </main>
  );
}
