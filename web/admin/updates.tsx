// Updates on the PC page: the first-run question, the "new version" card and
// the switch. The helper does the work; one click on "Update now" is enough.

import { t } from "../shared/i18n.ts";
import { clockSkew, post, type Status, type UpdateStatus } from "./api.ts";

const act = (body: Record<string, unknown>) => post("/api/update", body);

function Failure(props: { code: string }) {
  const known = ["unreachable", "bad_signature", "bad_download", "wont_run", "not_writable", "changed", "no_build"];
  return (
    <p class="warn" role="alert">
      {t(`admin.update.error.${known.includes(props.code) ? props.code : "other"}`)}
    </p>
  );
}

function Progress(props: { u: UpdateStatus }) {
  const { busy, percent } = props.u;
  if (busy === "restarting") return <p role="status">{t("admin.update.restarting")}</p>;
  return (
    <div role="status">
      <p>{busy === "downloading" ? t("admin.update.downloading", { n: percent }) : t("admin.update.installing")}</p>
      {busy === "downloading" ? <progress max={100} value={percent} aria-label={t("admin.update.title")} /> : null}
    </div>
  );
}

/** Cards at the top of the page. */
export function UpdateNotice(props: { s: Status }) {
  const u = props.s.update;
  if (!u?.configured) return null;
  const a = u.available;
  const working = u.busy && u.busy !== "checking";
  return (
    <>
      {u.result ? (
        <section class={`card ${u.result.ok ? "" : "attention"}`} role="status" data-update="result">
          <h2>{u.result.ok ? t("admin.update.done", { version: u.result.to }) : t("admin.update.undone.title", { version: u.result.to })}</h2>
          <p>{u.result.ok ? t("admin.update.done.body") : t("admin.update.undone.body", { version: u.result.from })}</p>
          <button class="btn" onClick={() => act({ action: "dismiss" })}>{t("admin.update.ok")}</button>
        </section>
      ) : null}
      {u.auto === null ? (
        <section class="card" aria-labelledby="upd-ask" data-update="ask">
          <h2 id="upd-ask">{t("admin.update.ask.title")}</h2>
          <p>{t("admin.update.ask.body")}</p>
          <div class="row">
            <button class="btn primary" onClick={() => act({ auto: true })}>{t("admin.update.ask.yes")}</button>
            <button class="btn" onClick={() => act({ auto: false })}>{t("admin.update.ask.no")}</button>
          </div>
        </section>
      ) : null}
      {a && (working || !a.skipped) ? (
        <section class="card attention" aria-labelledby="upd-new" data-update="available">
          <h2 id="upd-new">{t("admin.update.available", { version: a.version })}</h2>
          {a.notes ? <p class="update-notes">{a.notes}</p> : null}
          <p>
            <a href={a.page} target="_blank" rel="noopener noreferrer">{t("admin.update.page")}</a>
          </p>
          {working ? (
            <Progress u={u} />
          ) : u.blocked ? (
            <p>{t(`admin.update.blocked.${u.blocked}`)}</p>
          ) : (
            <>
              <p class="muted small">
                {t("admin.update.what")} {u.os === "macos" ? t("admin.update.mac") : null}
              </p>
              {u.error ? <Failure code={u.error} /> : null}
              <div class="row">
                <button class="btn primary" onClick={() => act({ action: "install", version: a.version })}>
                  {u.error ? t("admin.update.retry") : t("admin.update.now")}
                </button>
                <button class="btn" onClick={() => act({ action: "skip", version: a.version })}>{t("admin.update.skip")}</button>
              </div>
            </>
          )}
        </section>
      ) : null}
    </>
  );
}

function lastCheck(ms: number): string {
  if (!ms) return t("admin.update.never");
  return t("admin.update.last", { when: new Date(ms - clockSkew).toLocaleString() });
}

/** The section with the switch, always there. */
export function UpdateSettings(props: { s: Status }) {
  const u = props.s.update;
  if (!u?.configured) return null;
  const a = u.available;
  return (
    <section class="card" id="updates" aria-labelledby="upd-h">
      <h2 id="upd-h">{t("admin.update.title")}</h2>
      <label class="toggle">
        <input type="checkbox" checked={u.auto === true} onChange={(e) => act({ auto: (e.target as HTMLInputElement).checked })} />
        <span>{t("admin.update.auto")}</span>
      </label>
      <p class="muted small">{t("admin.update.auto.help")}</p>
      <div class="row">
        <button class="btn" disabled={!!u.busy} onClick={() => act({ action: "check" })}>
          {u.busy === "checking" ? t("admin.update.checking") : t("admin.update.check")}
        </button>
        {a?.skipped ? (
          <button class="btn" onClick={() => act({ action: "skip", version: "" })}>{t("admin.update.unskip", { version: a.version })}</button>
        ) : null}
        <span class="muted small" role="status">
          {!a && !u.error && !u.busy && u.last_check ? `${t("admin.update.current", { version: props.s.version })} ` : ""}
          {lastCheck(u.last_check)}
        </span>
      </div>
      {u.error && !a ? <Failure code={u.error} /> : null}
    </section>
  );
}
