// Automation settings (v0.5): push API tokens, rules and add-ons.

import { useEffect, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import type { Layout } from "../shared/layout.ts";

type Scope = "values" | "notify" | "page" | "webhook" | "events";
interface TokenInfo { id: string; name: string; ns: string; scopes: Scope[]; addon: string | null; lan: boolean; created_ms: number; last_used_ms: number }
type Trigger = { type: "app_focus" | "app_blur"; app: string } | { type: "webhook"; name: string };
type RuleAction =
  | { type: "switch_page"; page: string; countdown_s: number }
  | { type: "return_page"; countdown_s: number }
  | { type: "notify"; title: string; body: string; level: "info" | "success" | "warning" | "error" }
  | { type: "webhook"; url: string; method: "POST" | "GET" };
interface Rule { id: string; name: string; enabled: boolean; when: Trigger; then: RuleAction[] }
interface Manifest { id: string; name: string; version: string; author: string; description: string; homepage: string; widgets: { id: string; name: string; entry: string; w: number; h: number }[]; topics: string[]; events: string[] }
export interface AddonRow { id: string; ok: boolean; enabled: boolean; manifest?: Manifest; error?: string }
export interface AutoStatus {
  tokens: TokenInfo[]; rules: Rule[]; addons: AddonRow[]; addons_dir: string; api_base: string; active_app: string | null; readable_topics: string[];
  outbound: { url: string; host: string | null; rule: string; last: string | null }[];
  allow_lan_push: boolean; lan_urls: string[]; lan_pin: string;
}

export async function autoCall(path: string, body?: unknown): Promise<{ ok: boolean; data: any; message?: string }> {
  const r = await fetch(path, body === undefined
    ? { credentials: "same-origin", cache: "no-store" }
    : { method: "POST", headers: { "Content-Type": "application/json" }, credentials: "same-origin", body: JSON.stringify(body) });
  const j = (await r.json().catch(() => null)) as any;
  return r.ok ? { ok: true, data: j } : { ok: false, data: null, message: j?.detail ?? j?.error ?? String(r.status) };
}

const SCOPES: Scope[] = ["values", "notify", "page", "webhook"];

function Secret(props: { token: string; base: string; onClose: () => void }) {
  return (
    <div class="secret-box" role="status">
      <p><strong>{t("auto.secret.title")}</strong> {t("auto.secret.once")}</p>
      <div class="row">
        <code class="secret">{props.token}</code>
        <button class="btn sm" onClick={() => void navigator.clipboard?.writeText(props.token)}>{t("auto.copy")}</button>
      </div>
      <p class="muted small">{t("auto.secret.example")}</p>
      <pre class="code">{`curl -X POST ${props.base}/values \\\n  -H "Authorization: Bearer $DOCKMO_TOKEN" \\\n  -H "Content-Type: application/json" \\\n  -d '{"values": {"temp": 21.5}}'`}</pre>
      <button class="btn" onClick={props.onClose}>{t("auto.done")}</button>
    </div>
  );
}

function Tokens(props: { s: AutoStatus; reload: (s?: AutoStatus) => void }) {
  const [name, setName] = useState("");
  const [scopes, setScopes] = useState<Scope[]>(["values", "notify"]);
  const [secret, setSecret] = useState("");
  const [err, setErr] = useState("");
  const [lan, setLan] = useState(false);
  const create = async () => {
    setErr("");
    const r = await autoCall("/api/automation/tokens", { name, scopes, lan: lan && props.s.allow_lan_push });
    if (!r.ok) return setErr(r.message ?? "");
    setSecret(r.data.token);
    setName("");
    props.reload();
  };
  const own = props.s.tokens.filter((x) => !x.addon);
  return (
    <section class="card">
      <h2>{t("auto.api.title")}</h2>
      <p class="muted">{t("auto.api.help", { base: props.s.api_base })}</p>
      {own.length ? (
        <table class="perms">
          <thead><tr><th>{t("auto.token.name")}</th><th>{t("auto.token.values")}</th><th>{t("auto.token.scopes")}</th><th>{t("auto.token.used")}</th><th /></tr></thead>
          <tbody>
            {own.map((x) => (
              <tr>
                <td>{x.name}{x.lan ? <span class="badge">{t("auto.token.lan")}</span> : null}</td>
                <td><code>{x.ns}.&lt;key&gt;</code></td>
                <td>{x.scopes.map((sc) => t(`auto.scope.${sc}`)).join(", ")}</td>
                <td class="muted">{x.last_used_ms ? new Date(x.last_used_ms).toLocaleString() : t("auto.never")}</td>
                <td><button class="btn sm danger" onClick={async () => props.reload((await autoCall("/api/automation/tokens/revoke", { id: x.id })).data)}>{t("auto.revoke")}</button></td>
              </tr>
            ))}
          </tbody>
        </table>
      ) : null}
      {secret ? <Secret token={secret} base={props.s.api_base} onClose={() => setSecret("")} /> : (
        <div class="row">
          <input placeholder={t("auto.token.namePh")} maxLength={40} value={name} onInput={(e) => setName((e.target as HTMLInputElement).value)} />
          {SCOPES.map((sc) => (
            <label class="toggle">
              <input type="checkbox" checked={scopes.includes(sc)} onChange={(e) => setScopes((e.target as HTMLInputElement).checked ? [...scopes, sc] : scopes.filter((x) => x !== sc))} />
              <span>{t(`auto.scope.${sc}`)}</span>
            </label>
          ))}
          {props.s.allow_lan_push ? (
            <label class="toggle">
              <input type="checkbox" checked={lan} onChange={(e) => setLan((e.target as HTMLInputElement).checked)} />
              <span>{t("auto.token.lanOk")}</span>
            </label>
          ) : null}
          <button class="btn primary" disabled={!name.trim() || !scopes.length} onClick={() => void create()}>{t("auto.token.create")}</button>
        </div>
      )}
      {err ? <p class="error">{err}</p> : null}
      <h3>{t("auto.lan.title")}</h3>
      <label class="toggle">
        <input
          type="checkbox"
          checked={props.s.allow_lan_push}
          onChange={async (e) => props.reload((await autoCall("/api/automation/settings", { allow_lan_push: (e.target as HTMLInputElement).checked })).data)}
        />
        <span>{t("auto.lan.toggle")}</span>
      </label>
      <p class="muted small">{t("auto.lan.help")}</p>
      {props.s.allow_lan_push ? (
        <>
          <p class="small">{t("auto.lan.urls")} {props.s.lan_urls.map((u) => <code>{u} </code>)}</p>
          <pre class="code">{`curl --insecure --pinnedpubkey "${props.s.lan_pin}" \\\n  -X POST ${props.s.lan_urls[0] ?? "https://<this-pc>:8765/ext/v1"}/values \\\n  -H "Authorization: Bearer $DOCKMO_TOKEN" -H "Content-Type: application/json" \\\n  -d '{"values": {"temp": 21.5}}'`}</pre>
        </>
      ) : null}
    </section>
  );
}

function newRule(taken: Set<string>): Rule {
  let i = 1;
  while (taken.has(`rule${i}`)) i++;
  return { id: `rule${i}`, name: t("auto.rule.new"), enabled: true, when: { type: "app_focus", app: "" }, then: [{ type: "notify", title: "{app}", body: "", level: "info" }] };
}

function ActionEditor(props: { a: RuleAction; pages: { id: string; name: string }[]; set: (a: RuleAction | null) => void }) {
  const { a, set } = props;
  const typeSel = (
    <select value={a.type} onChange={(e) => {
      const ty = (e.target as HTMLSelectElement).value;
      if (ty === "switch_page") set({ type: "switch_page", page: props.pages[0]?.id ?? "", countdown_s: 3 });
      else if (ty === "return_page") set({ type: "return_page", countdown_s: 3 });
      else if (ty === "webhook") set({ type: "webhook", url: "https://", method: "POST" });
      else set({ type: "notify", title: "", body: "", level: "info" });
    }}>
      {["switch_page", "return_page", "notify", "webhook"].map((x) => <option value={x}>{t(`auto.act.${x}`)}</option>)}
    </select>
  );
  const countdown = "countdown_s" in a ? (
    <label class="inline">{t("auto.countdown")}
      <input type="number" min={0} max={30} value={a.countdown_s} onInput={(e) => set({ ...a, countdown_s: Math.max(0, Math.min(30, Number((e.target as HTMLInputElement).value))) } as RuleAction)} />
    </label>
  ) : null;
  return (
    <div class="row rule-action">
      {typeSel}
      {a.type === "switch_page" ? (
        <select value={a.page} onChange={(e) => set({ ...a, page: (e.target as HTMLSelectElement).value })}>
          {props.pages.map((p) => <option value={p.id}>{p.name}</option>)}
        </select>
      ) : null}
      {countdown}
      {a.type === "notify" ? (
        <>
          <input placeholder={t("auto.notify.title")} maxLength={80} value={a.title} onInput={(e) => set({ ...a, title: (e.target as HTMLInputElement).value })} />
          <input placeholder={t("auto.notify.body")} maxLength={300} value={a.body} onInput={(e) => set({ ...a, body: (e.target as HTMLInputElement).value })} />
          <select value={a.level} onChange={(e) => set({ ...a, level: (e.target as HTMLSelectElement).value as "info" })}>
            {["info", "success", "warning", "error"].map((x) => <option value={x}>{t(`auto.level.${x}`)}</option>)}
          </select>
        </>
      ) : null}
      {a.type === "webhook" ? (
        <>
          <select value={a.method} onChange={(e) => set({ ...a, method: (e.target as HTMLSelectElement).value as "POST" })}>
            <option value="POST">POST</option>
            <option value="GET">GET</option>
          </select>
          <input class="rule-name" type="url" placeholder="https://homeassistant.local:8123/api/webhook/…" maxLength={500} value={a.url} onInput={(e) => set({ ...a, url: (e.target as HTMLInputElement).value.trim() })} />
          <small class="muted">{t("auto.webhook.note")}</small>
        </>
      ) : null}
      <button class="btn sm" aria-label={t("auto.remove")} onClick={() => set(null)}>✕</button>
    </div>
  );
}

function Rules(props: { s: AutoStatus; reload: (s?: AutoStatus) => void }) {
  const [rules, setRules] = useState<Rule[]>(props.s.rules);
  const [pages, setPages] = useState<{ id: string; name: string }[]>([]);
  const [msg, setMsg] = useState("");
  const [dirty, setDirty] = useState(false);
  useEffect(() => {
    void autoCall("/api/layout").then((r) => r.data && setPages((r.data as Layout).pages.map((p) => ({ id: p.id, name: p.name }))));
  }, []);
  const edit = (i: number, r: Rule | null) => {
    setRules(r ? rules.map((x, j) => (j === i ? r : x)) : rules.filter((_, j) => j !== i));
    setDirty(true);
  };
  const save = async () => {
    const r = await autoCall("/api/automation/rules", { rules });
    setMsg(r.ok ? t("auto.saved") : t("auto.error", { msg: r.message ?? "" }));
    if (r.ok) {
      setDirty(false);
      props.reload(r.data);
    }
  };
  return (
    <section class="card">
      <h2>{t("auto.rules.title")}</h2>
      <p class="muted">{t("auto.rules.help")}</p>
      {props.s.active_app ? <p class="small">{t("auto.activeApp", { app: props.s.active_app })}</p> : null}
      {rules.map((r, i) => (
        <div class="rule">
          <div class="row">
            <label class="toggle"><input type="checkbox" checked={r.enabled} onChange={(e) => edit(i, { ...r, enabled: (e.target as HTMLInputElement).checked })} /><span /></label>
            <input class="rule-name" maxLength={60} value={r.name} onInput={(e) => edit(i, { ...r, name: (e.target as HTMLInputElement).value })} />
            <button class="btn sm" disabled={dirty} title={dirty ? t("auto.saveFirst") : ""} onClick={() => void autoCall("/api/automation/rules/run", { id: r.id })}>{t("auto.try")}</button>
            <button class="btn sm danger" onClick={() => edit(i, null)}>{t("auto.remove")}</button>
          </div>
          <div class="row">
            <span>{t("auto.when")}</span>
            <select value={r.when.type} onChange={(e) => {
              const ty = (e.target as HTMLSelectElement).value as Trigger["type"];
              edit(i, { ...r, when: ty === "webhook" ? { type: "webhook", name: "" } : { type: ty, app: "app" in r.when ? r.when.app : "" } });
            }}>
              {["app_focus", "app_blur", "webhook"].map((x) => <option value={x}>{t(`auto.trig.${x}`)}</option>)}
            </select>
            {r.when.type === "webhook" ? (
              <input placeholder="build-done" pattern="[a-z0-9_-]{1,32}" value={r.when.name} onInput={(e) => edit(i, { ...r, when: { type: "webhook", name: (e.target as HTMLInputElement).value.toLowerCase() } })} />
            ) : (
              <input placeholder={t("auto.appPh")} maxLength={100} value={r.when.app} onInput={(e) => edit(i, { ...r, when: { ...(r.when as { type: "app_focus"; app: string }), app: (e.target as HTMLInputElement).value } })} />
            )}
          </div>
          {r.when.type === "webhook" ? <p class="muted small"><code>POST {props.s.api_base}/hook/{r.when.name || "…"}</code></p> : null}
          <div class="actions">
            <span>{t("auto.then")}</span>
            {r.then.map((a, k) => (
              <ActionEditor a={a} pages={pages} set={(na) => edit(i, { ...r, then: na ? r.then.map((x, j) => (j === k ? na : x)) : r.then.filter((_, j) => j !== k) })} />
            ))}
            {r.then.length < 5 ? <button class="btn sm" onClick={() => edit(i, { ...r, then: [...r.then, { type: "notify", title: "", body: "", level: "info" }] })}>{t("auto.addAction")}</button> : null}
          </div>
        </div>
      ))}
      {props.s.outbound.length ? (
        <div class="outbound">
          <h3>{t("auto.outbound.title")}</h3>
          <p class="muted small">{t("auto.outbound.help")}</p>
          <ul>
            {props.s.outbound.map((o) => (
              <li><code>{o.url}</code> <span class="muted">· {o.rule}{o.last ? ` · ${o.last.replace(/ \((\d+)\)$/, (_, ms) => ` (${new Date(Number(ms)).toLocaleTimeString()})`)}` : ""}</span></li>
            ))}
          </ul>
        </div>
      ) : null}
      <div class="row">
        <button class="btn" onClick={() => { setRules([...rules, newRule(new Set(rules.map((x) => x.id)))]); setDirty(true); }}>{t("auto.addRule")}</button>
        <button class="btn primary" disabled={!dirty} onClick={() => void save()}>{t("auto.save")}</button>
        <span class="muted" aria-live="polite">{msg}</span>
      </div>
    </section>
  );
}

function Addons(props: { s: AutoStatus; reload: (s?: AutoStatus) => void }) {
  const [secret, setSecret] = useState("");
  const toggle = async (id: string, enabled: boolean) => {
    const r = await autoCall("/api/automation/addons", { id, enabled });
    if (r.data?.token) setSecret(r.data.token);
    props.reload(r.data?.status);
  };
  return (
    <section class="card">
      <h2>{t("auto.addons.title")}</h2>
      <p class="muted">{t("auto.addons.help")}</p>
      <p class="small"><code>{props.s.addons_dir}</code> <button class="btn sm" onClick={() => props.reload()}>{t("auto.rescan")}</button></p>
      {secret ? <Secret token={secret} base={props.s.api_base} onClose={() => setSecret("")} /> : null}
      {props.s.addons.length === 0 ? <p class="muted">{t("auto.addons.none")}</p> : null}
      {props.s.addons.map((a) => (
        <div class="addon-row">
          {a.ok && a.manifest ? (
            <>
              <div class="row spread">
                <strong>{a.manifest.name} <span class="muted">{a.manifest.version}{a.manifest.author ? ` · ${a.manifest.author}` : ""}</span></strong>
                <label class="toggle">
                  <input type="checkbox" checked={a.enabled} onChange={(e) => void toggle(a.id, (e.target as HTMLInputElement).checked)} />
                  <span>{a.enabled ? t("auto.on") : t("auto.off")}</span>
                </label>
              </div>
              {a.manifest.description ? <p>{a.manifest.description}</p> : null}
              <p class="muted small">
                {t("auto.addons.access", {
                  widgets: a.manifest.widgets.map((w) => w.name).join(", "),
                  topics: a.manifest.topics.length ? a.manifest.topics.join(", ") : t("auto.none"),
                  events: a.manifest.events.length ? a.manifest.events.join(", ") : t("auto.none"),
                })}
              </p>
            </>
          ) : (
            <p><strong>{a.id}</strong> <span class="error">{t("auto.addons.broken", { msg: a.error ?? "" })}</span></p>
          )}
        </div>
      ))}
    </section>
  );
}

export function Automation() {
  const [s, setS] = useState<AutoStatus | null>(null);
  const reload = (next?: AutoStatus) => {
    if (next) setS(next);
    else void autoCall("/api/automation").then((r) => r.data && setS(r.data));
  };
  useEffect(() => reload(), []);
  if (!s) return <section class="card" />;
  return (
    <>
      <Rules s={s} reload={reload} />
      <Tokens s={s} reload={reload} />
      <Addons s={s} reload={reload} />
    </>
  );
}
