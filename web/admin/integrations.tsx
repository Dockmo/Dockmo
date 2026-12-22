// v0.4 integrations settings (PC only). Each one is off until turned on here.
// Tokens are write-only: the page only learns whether one is saved.

import { useEffect, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";

type Cfg = Record<string, unknown>;
interface Health { state: "ok" | "error" | "idle"; error?: string; at?: number }
interface Section { id: string; config: Cfg; health: Health; has_secret?: boolean }
interface View { sections: Section[]; printers: { id: string; has_secret: boolean; health: Health }[] }

type FieldT = "bool" | "text" | "url" | "number" | "lines" | "select";
interface F { k: string; type: FieldT; opts?: string[]; ph?: string }
interface RowSpec { k: string; fields: F[]; blank: Cfg }

/** Form per section. Keys match the Rust config structs. */
const SPECS: Record<string, { fields: F[]; rows?: RowSpec; secret?: boolean; pin?: boolean }> = {
  home_assistant: { fields: [{ k: "url", type: "url", ph: "http://homeassistant.local:8123" }], secret: true, pin: true },
  mqtt: { fields: [{ k: "host", type: "text", ph: "192.168.1.10" }, { k: "port", type: "number" }, { k: "tls", type: "bool" }, { k: "username", type: "text" }], secret: true, pin: true },
  printers: {
    fields: [],
    rows: {
      k: "printers",
      fields: [
        { k: "id", type: "text", ph: "ender3" }, { k: "name", type: "text" },
        { k: "kind", type: "select", opts: ["octoprint", "moonraker", "bambu"] },
        { k: "enabled", type: "bool" }, { k: "url", type: "text", ph: "http://octopi.local" }, { k: "serial", type: "text" },
      ],
      blank: { id: "", name: "", kind: "octoprint", enabled: true, url: "", serial: "", cert_sha256: "" },
    },
  },
  jellyfin: { fields: [{ k: "url", type: "url", ph: "http://jellyfin.local:8096" }], secret: true, pin: true },
  sites: {
    fields: [{ k: "every_s", type: "number" }],
    rows: { k: "sites", fields: [{ k: "name", type: "text" }, { k: "url", type: "url", ph: "https://example.com" }], blank: { name: "", url: "" } },
  },
  github: { fields: [{ k: "repos", type: "lines", ph: "owner/repo" }], secret: true },
  gitea: { fields: [{ k: "url", type: "url", ph: "https://gitea.local" }, { k: "repos", type: "lines", ph: "owner/repo" }], secret: true, pin: true },
  containers: { fields: [{ k: "socket", type: "text", ph: "/var/run/docker.sock" }] },
  wol: {
    fields: [],
    rows: { k: "targets", fields: [{ k: "name", type: "text" }, { k: "mac", type: "text", ph: "aa:bb:cc:dd:ee:ff" }, { k: "broadcast", type: "text", ph: "192.168.1.255" }], blank: { name: "", mac: "", broadcast: "" } },
  },
  osc: { fields: [{ k: "host", type: "text", ph: "192.168.1.20" }, { k: "port", type: "number" }] },
};

async function call(path: string, body?: unknown): Promise<{ data: (View & Health) | null; error?: string }> {
  const r = await fetch(path, body === undefined
    ? { credentials: "same-origin", cache: "no-store" }
    : { method: "POST", headers: { "Content-Type": "application/json" }, credentials: "same-origin", body: JSON.stringify(body) });
  const j = await r.json().catch(() => null);
  return r.ok ? { data: j } : { data: null, error: j?.error ?? String(r.status) };
}

export function healthText(h: Health | undefined): string {
  if (!h || h.state === "idle") return t("admin.int.idle");
  if (h.state === "ok") return t("admin.int.ok");
  const e = h.error ?? "";
  if (e.startsWith("untrusted_cert")) return t("admin.int.untrusted");
  if (e.startsWith("http_")) return t("int.err.http", { code: e.slice(5) });
  const k = `int.err.${e}`;
  const s = t(k);
  return s === k ? e : s;
}

function Input(props: { f: F; v: unknown; set: (v: unknown) => void; label: string }) {
  const { f, v, set, label } = props;
  if (f.type === "bool") {
    return (
      <label class="toggle">
        <input type="checkbox" checked={!!v} onChange={(e) => set((e.target as HTMLInputElement).checked)} />
        <span>{label}</span>
      </label>
    );
  }
  return (
    <label class="field">
      <span>{label}</span>
      {f.type === "select" ? (
        <select value={String(v ?? "")} onChange={(e) => set((e.target as HTMLSelectElement).value)}>
          {f.opts!.map((o) => <option value={o}>{t(`admin.int.opt.${o}`)}</option>)}
        </select>
      ) : f.type === "lines" ? (
        <textarea rows={3} placeholder={f.ph} value={((v as string[]) ?? []).join("\n")} onInput={(e) => set((e.target as HTMLTextAreaElement).value.split("\n").map((s) => s.trim()).filter(Boolean))} />
      ) : f.type === "number" ? (
        <input type="number" value={Number(v ?? 0)} onInput={(e) => set(Number((e.target as HTMLInputElement).value) || 0)} />
      ) : (
        <input type="text" inputMode={f.type === "url" ? "url" : "text"} spellcheck={false} placeholder={f.ph ?? ""} value={String(v ?? "")} onInput={(e) => set((e.target as HTMLInputElement).value)} />
      )}
    </label>
  );
}

function Secret(props: { has: boolean; save: (v: string) => Promise<void>; label: string }) {
  const [v, setV] = useState("");
  return (
    <div class="row">
      <label class="field">
        <span>{props.label}</span>
        <input type="password" autocomplete="off" value={v} placeholder={props.has ? t("admin.int.secretSaved") : ""} onInput={(e) => setV((e.target as HTMLInputElement).value)} />
      </label>
      <button class="btn" disabled={!v} onClick={async () => { await props.save(v); setV(""); }}>{t("admin.int.saveSecret")}</button>
      {props.has ? <button class="btn" onClick={() => void props.save("")}>{t("admin.int.clearSecret")}</button> : null}
    </div>
  );
}

function PrinterHealth(props: { h?: Health; trust: (fp: string) => void }) {
  const e = props.h?.error ?? "";
  const fp = e.startsWith("untrusted_cert:") ? e.slice("untrusted_cert:".length) : "";
  return (
    <div>
      <p class="muted small">{healthText(props.h)}</p>
      {fp ? (
        <div class="trust">
          <p class="small">{t("admin.int.trustAsk")}</p>
          <code class="fp">{fp.match(/.{1,2}/g)?.join(":")}</code>
          <button class="btn" onClick={() => props.trust(fp)}>{t("admin.int.trust")}</button>
        </div>
      ) : null}
    </div>
  );
}

function SectionCard(props: { s: Section; view: View; apply: (v: View) => void }) {
  const { s, view } = props;
  const spec = SPECS[s.id];
  const wrap = (c: unknown): Cfg => (Array.isArray(c) ? { printers: c } : (c as Cfg));
  const unwrap = (c: Cfg): unknown => (s.id === "printers" ? c.printers ?? [] : c);
  const [cfg, setCfg] = useState<Cfg>(wrap(s.config));
  const [err, setErr] = useState("");
  const [test, setTest] = useState<Health | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => setCfg(wrap(s.config)), [JSON.stringify(s.config)]);
  const dirty = JSON.stringify(cfg) !== JSON.stringify(wrap(s.config));
  const hasEnabled = "enabled" in s.config;

  const save = async (next: Cfg, secret?: { v: string; for?: string }) => {
    setErr("");
    const r = await call("/api/integrations", { id: s.id, config: unwrap(next), ...(secret ? { secret: secret.v, secret_for: secret.for ?? "" } : {}) });
    if (r.data) props.apply(r.data);
    else setErr(t("admin.int.saveError", { msg: r.error ?? "" }));
  };
  const runTest = async () => {
    setBusy(true);
    const r = await call("/api/integrations/test", { id: s.id });
    setBusy(false);
    setTest(r.data ? { state: r.data.state === "error" ? "error" : "ok", error: r.data.error } : { state: "error", error: r.error });
    void call("/api/integrations").then((x) => x.data && props.apply(x.data));
  };
  const h = test ?? s.health;
  const fp = h.error?.startsWith("untrusted_cert:") ? h.error.slice("untrusted_cert:".length) : "";
  const rows = spec.rows ? ((cfg[spec.rows.k] as Cfg[]) ?? []) : [];
  const setRow = (i: number, k: string, v: unknown) => setCfg({ ...cfg, [spec.rows!.k]: rows.map((r, j) => (j === i ? { ...r, [k]: v } : r)) });
  const enabled = hasEnabled ? !!cfg.enabled : rows.some((r) => r.enabled !== false) && rows.length > 0;

  return (
    <section class="card int-card" aria-labelledby={`int-${s.id}`}>
      <div class="row spread">
        <h2 id={`int-${s.id}`}>{t(`admin.int.${s.id}`)}</h2>
        {enabled ? <span class={`badge ${h.state === "error" ? "warn" : ""}`}>{healthText(h)}</span> : null}
      </div>
      <p class="muted small">{t(`admin.int.${s.id}.help`)}</p>
      {hasEnabled ? (
        <label class="toggle">
          <input type="checkbox" checked={!!cfg.enabled} onChange={(e) => void save({ ...cfg, enabled: (e.target as HTMLInputElement).checked })} />
          <span>{t("admin.int.enable")}</span>
        </label>
      ) : null}
      {spec.fields.map((f) => <Input f={f} v={cfg[f.k]} label={t(`admin.int.f.${f.k}`)} set={(v) => setCfg({ ...cfg, [f.k]: v })} />)}
      {spec.rows ? (
        <div class="stack">
          {rows.map((r, i) => (
            <fieldset class="box int-row-edit">
              {spec.rows!.fields
                .filter((f) => !(s.id === "printers" && f.k === "serial" && r.kind !== "bambu"))
                .map((f) => <Input f={f} v={r[f.k]} label={t(`admin.int.f.${f.k}`)} set={(v) => setRow(i, f.k, v)} />)}
              {s.id === "printers" && r.id && !dirty ? (
                <Secret
                  label={t(r.kind === "bambu" ? "admin.int.f.access_code" : "admin.int.f.api_key")}
                  has={!!view.printers.find((p) => p.id === r.id)?.has_secret}
                  save={(v) => save(cfg, { v, for: String(r.id) })}
                />
              ) : null}
              {s.id === "printers" ? <PrinterHealth h={view.printers.find((p) => p.id === r.id)?.health} trust={(fp) => {
                const next = { ...cfg, printers: rows.map((x, j) => (j === i ? { ...x, cert_sha256: fp } : x)) };
                void save(next);
              }} /> : null}
              <button class="btn" onClick={() => setCfg({ ...cfg, [spec.rows!.k]: rows.filter((_, j) => j !== i) })}>{t("admin.int.remove")}</button>
            </fieldset>
          ))}
          <button class="btn" onClick={() => setCfg({ ...cfg, [spec.rows!.k]: [...rows, { ...spec.rows!.blank }] })}>{t(`admin.int.add.${s.id}`)}</button>
        </div>
      ) : null}
      {spec.secret ? <Secret label={t(`admin.int.secret.${s.id}`)} has={!!s.has_secret} save={(v) => save(cfg, { v })} /> : null}
      <div class="row">
        <button class="btn primary" disabled={!dirty} onClick={() => void save(cfg)}>{t("admin.int.save")}</button>
        {s.id !== "wol" && s.id !== "osc" ? <button class="btn" disabled={busy || dirty} onClick={() => void runTest()}>{t("admin.int.test")}</button> : null}
      </div>
      {fp && spec.pin ? (
        <div class="trust">
          <p class="small">{t("admin.int.trustAsk")}</p>
          <code class="fp">{fp.match(/.{1,2}/g)?.join(":")}</code>
          <button class="btn" onClick={() => void save({ ...cfg, cert_sha256: fp }).then(runTest)}>{t("admin.int.trust")}</button>
        </div>
      ) : null}
      {err ? <p class="small bad" role="status">{err}</p> : null}
    </section>
  );
}

export function IntegrationSettings() {
  const [view, setView] = useState<View | null>(null);
  useEffect(() => {
    void call("/api/integrations").then((r) => r.data && setView(r.data));
  }, []);
  if (!view) return <section class="card" />;
  return (
    <>
      <section class="card">
        <h2>{t("admin.int.title")}</h2>
        <p class="muted small">{t("admin.int.intro")}</p>
      </section>
      {view.sections.map((s) => <SectionCard key={s.id} s={s} view={view} apply={setView} />)}
    </>
  );
}
