// PC settings page (localhost only): pairing, approvals, devices,
// permissions, network.

import { render } from "preact";
import { useEffect, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import { spaced } from "../shared/checkcode.ts";
import { Editor, LookAndFeel } from "./editor.tsx";
import { IntegrationSettings } from "./integrations.tsx";
import { AiSettings } from "./ai.tsx";
import { Automation } from "./automation.tsx";
import { EverydaySettings } from "./everyday.tsx";
import { Welcome } from "./profiles.tsx";
import { PermissionNotice, PermissionSettings, PermissionWatch } from "./permissions.tsx";
import { OpenOnPhone, openOnPhone } from "./phone.tsx";
import { UpdateNotice, UpdateSettings } from "./updates.tsx";
import { Goodbye, gone, InstallNotice, SetupSettings } from "./setup.tsx";
import { signal } from "@preact/signals";
import { applyLook, type LookSettings } from "../shared/look.ts";
import { askToOpen, clockSkew, loggedOut, login, post, refresh, status, watch, type Device, type Status } from "./api.ts";

function ago(ms: number): string {
  const d = Date.now() + clockSkew - ms;
  if (d < 60_000) return t("time.justNow");
  if (d < 3_600_000) return t("time.minutes", { n: Math.floor(d / 60_000) });
  if (d < 86_400_000) return t("time.hours", { n: Math.floor(d / 3_600_000) });
  return t("time.days", { n: Math.floor(d / 86_400_000) });
}

function useNow(every = 1000) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), every);
    return () => clearInterval(id);
  }, [every]);
  return now;
}

function svgSrc(svg: string) {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
}

function Pairing(props: { s: Status }) {
  const { s } = props;
  const now = useNow();
  const [pick, setPick] = useState(0);
  const [copied, setCopied] = useState(false);
  const offer = s.offer;
  if (!offer) {
    return (
      <section class="card" aria-labelledby="pair-h">
        <h2 id="pair-h">{t("admin.pair.title")}</h2>
        {s.urls.length <= 1 ? <p class="warn">{t("admin.pair.noAddress")}</p> : null}
        <button class="btn primary" onClick={() => post("/api/pair/start")}>
          {t("admin.pair.start")}
        </button>
      </section>
    );
  }
  const link = offer.links[Math.min(pick, offer.links.length - 1)];
  const left = Math.max(0, Math.floor((offer.expires_at - (now + clockSkew)) / 1000));
  return (
    <section class="card pairing" aria-labelledby="pair-h">
      <h2 id="pair-h">{t("admin.pair.title")}</h2>
      <div class="pair-grid">
        <div>
          <img class="qr" src={svgSrc(link.svg)} alt={link.url.split("#")[0]} width={240} height={240} />
          <p class="muted">
            {t("admin.pair.expires", { m: Math.floor(left / 60), s: String(left % 60).padStart(2, "0") })}
          </p>
        </div>
        <div class="stack">
          <p>{t("admin.pair.scan")}</p>
          <div class="row">
            <code class="link">{link.url.split("#")[0]}</code>
            <button
              class="btn"
              onClick={async () => {
                await navigator.clipboard.writeText(link.url);
                setCopied(true);
                setTimeout(() => setCopied(false), 1500);
              }}
            >
              {copied ? t("admin.pair.copied") : t("admin.pair.copy")}
            </button>
          </div>
          {offer.links.length > 1 ? (
            <label class="row">
              <span>{t("admin.pair.other")}</span>
              <select value={pick} onChange={(e) => setPick(Number((e.target as HTMLSelectElement).value))}>
                {offer.links.map((l, i) => (
                  <option value={i}>{l.url.split("/pair")[0]}</option>
                ))}
              </select>
            </label>
          ) : null}
          <details class="tips" open>
            <summary>{t("admin.pair.warning.title")}</summary>
            <p>{t("admin.pair.warning.body")}</p>
            <ul>
              <li>{t("admin.pair.warning.chrome")}</li>
              <li>{t("admin.pair.warning.safari")}</li>
              <li>{t("admin.pair.warning.firefox")}</li>
              <li>{t("admin.pair.warning.lna")}</li>
            </ul>
            <p class="muted">
              {t("admin.pair.warning.fp")} <code class="fp">{s.cert_sha256}</code>
            </p>
          </details>
          <button class="btn" onClick={() => post("/api/pair/cancel")}>
            {t("admin.pair.cancel")}
          </button>
        </div>
      </div>
    </section>
  );
}

function PendingPairs(props: { s: Status }) {
  if (!props.s.pending.length) return null;
  return (
    <section class="card attention" aria-live="assertive">
      {props.s.pending.map((p) => (
        <div class="request">
          <h2>{t("admin.pair.request", { name: p.name })}</h2>
          <p class="muted">
            {p.ip} · {p.user_agent.slice(0, 80)}
          </p>
          <p>{t("admin.pair.compare")}</p>
          <p class="checkcode">{spaced(p.check_code)}</p>
          <div class="row">
            <button class="btn primary" onClick={() => post("/api/pair/decide", { id: p.id, confirm: true })}>
              {t("admin.pair.confirm")}
            </button>
            <button class="btn" onClick={() => post("/api/pair/decide", { id: p.id, confirm: false })}>
              {t("admin.pair.deny")}
            </button>
          </div>
        </div>
      ))}
    </section>
  );
}

function Approvals(props: { s: Status }) {
  if (!props.s.approvals.length) return null;
  return (
    <section class="card attention" aria-live="assertive">
      <h2>{t("admin.approvals.title")}</h2>
      {props.s.approvals.map((a) => (
        <div class="request">
          <p>
            <strong>{t("admin.approvals.ask", { device: a.device_name, what: a.label })}</strong>{" "}
            <code class="muted">{a.action}</code>
          </p>
          <div class="row">
            <button class="btn primary" onClick={() => post("/api/approvals/answer", { id: a.id, answer: "allow_once" })}>
              {t("admin.approvals.once")}
            </button>
            <button class="btn" onClick={() => post("/api/approvals/answer", { id: a.id, answer: "always_allow" })}>
              {t("admin.approvals.always")}
            </button>
            <button class="btn danger" onClick={() => post("/api/approvals/answer", { id: a.id, answer: "deny" })}>
              {t("admin.approvals.deny")}
            </button>
          </div>
        </div>
      ))}
    </section>
  );
}

function DeviceRow(props: { d: Device; s: Status }) {
  const { d, s } = props;
  useNow(30_000);
  return (
    <li class="device">
      <div class="row spread">
        <div>
          <strong>{d.name}</strong>{" "}
          {d.online ? (
            <span class="badge ok">{t("admin.devices.online")}</span>
          ) : (
            <span class="muted">{t("admin.devices.lastSeen", { when: ago(d.last_seen) })}</span>
          )}
          <div class="muted small">
            {d.last_ip} · {d.user_agent.slice(0, 70)}
          </div>
        </div>
        <div class="row">
          <label class="inline-select">
            <span class="muted small">{t("admin.devices.orientation")}</span>
            <select
              value={d.orientation ?? "landscape"}
              onChange={(e) => post("/api/devices/orientation", { id: d.id, orientation: (e.target as HTMLSelectElement).value })}
            >
              <option value="landscape">{t("admin.devices.orientation.landscape")}</option>
              <option value="portrait">{t("admin.devices.orientation.portrait")}</option>
              <option value="auto">{t("admin.devices.orientation.auto")}</option>
            </select>
          </label>
          <button
            class="btn"
            onClick={() => {
              const name = prompt(t("admin.devices.rename"), d.name);
              if (name) void post("/api/devices/rename", { id: d.id, name });
            }}
          >
            {t("admin.devices.rename")}
          </button>
          <button
            class="btn danger"
            onClick={() => {
              if (confirm(t("admin.devices.revoke.confirm", { name: d.name }))) void post("/api/devices/revoke", { id: d.id });
            }}
          >
            {t("admin.devices.revoke")}
          </button>
        </div>
      </div>
      <details>
        <summary>{t("admin.devices.perms")}</summary>
        <table class="perms">
          <tbody>
            {s.abilities.map((a) => (
              <tr>
                <td>{a.label}</td>
                <td>
                  <select
                    value={d.grants[a.id] ?? "default"}
                    aria-label={a.label}
                    onChange={(e) => {
                      const v = (e.target as HTMLSelectElement).value;
                      void post("/api/devices/grant", { id: d.id, ability: a.id, grant: v === "default" ? null : v });
                    }}
                  >
                    <option value="default">{a.risky ? t("admin.perm.default.risky") : t("admin.perm.default.safe")}</option>
                    <option value="allow">{t("admin.perm.allow")}</option>
                    <option value="deny">{t("admin.perm.deny")}</option>
                  </select>
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </details>
    </li>
  );
}

function Devices(props: { s: Status }) {
  return (
    <section class="card" aria-labelledby="dev-h">
      <h2 id="dev-h">{t("admin.devices.title")}</h2>
      {props.s.devices.length ? (
        <ul class="devices">
          {props.s.devices.map((d) => (
            <DeviceRow d={d} s={props.s} key={d.id} />
          ))}
        </ul>
      ) : (
        <p class="muted">{t("admin.devices.none")}</p>
      )}
    </section>
  );
}

function Network(props: { s: Status }) {
  const { s } = props;
  return (
    <section class="card" aria-labelledby="net-h">
      <h2 id="net-h">{t("admin.net.title")}</h2>
      <p>{t("admin.net.urls")}</p>
      <ul>
        {s.urls.map((u) => (
          <li>
            <code>{u}</code>
          </li>
        ))}
      </ul>
      {s.trustable.map((n) => (
        <div class="trust">
          <h3>{t("admin.net.trust.title")}</h3>
          <p>{t("admin.net.trust.body", { ip: n.ip, iface: n.iface })}</p>
          <label class="toggle">
            <input
              type="checkbox"
              checked={n.trusted}
              onChange={(e) => post("/api/settings", { trust: { subnet: n.subnet, trusted: (e.target as HTMLInputElement).checked } })}
            />
            <span>{t("admin.net.trust.toggle", { subnet: n.subnet })}</span>
          </label>
          <p class="warn small">{t("admin.net.trust.warn")}</p>
        </div>
      ))}
      <label class="toggle">
        <input
          type="checkbox"
          checked={s.allow_vpn}
          onChange={(e) => post("/api/settings", { allow_vpn: (e.target as HTMLInputElement).checked })}
        />
        <span>{t("admin.net.vpn")}</span>
      </label>
      <p class="muted small">{t("admin.net.vpn.help")}</p>
      <label class="toggle">
        <input
          type="checkbox"
          checked={!!s.autostart}
          onChange={(e) => post("/api/settings", { autostart: (e.target as HTMLInputElement).checked })}
        />
        <span>{t("admin.autostart")}</span>
      </label>
      <p class="muted small">{t("admin.autostart.help")}</p>
      {s.bookmark ? (
        <p class="muted small">
          {t("admin.bookmark")} <a href={s.bookmark}>{s.bookmark}</a>
        </p>
      ) : null}
      <p class="muted small">
        {t("admin.net.fp")}: <code class="fp">{s.cert_sha256}</code>
      </p>
    </section>
  );
}

function Obs(props: { s: Status }) {
  const { enabled, port, has_password, status: st } = props.s.obs;
  const [pw, setPw] = useState("");
  const line =
    st.state === "connected" ? t("admin.obs.state.connected")
    : st.state === "connecting" ? t("admin.obs.state.connecting")
    : st.state === "error" ? t(`admin.obs.error.${st.error ?? "unknown"}`)
    : t("admin.obs.state.off");
  const save = async (password: string) => {
    await post("/api/settings", { obs: { password } });
    setPw("");
  };
  return (
    <section class="card" aria-labelledby="obs-h">
      <h2 id="obs-h">{t("admin.obs.title")}</h2>
      <label class="toggle">
        <input type="checkbox" checked={enabled} onChange={(e) => post("/api/settings", { obs: { enabled: (e.target as HTMLInputElement).checked } })} />
        <span>{t("admin.obs.enable")}</span>
      </label>
      <label class="field">
        <span>{t("admin.obs.port")}</span>
        <input
          type="number"
          min={1024}
          max={65535}
          value={port}
          onChange={(e) => {
            const n = Number((e.target as HTMLInputElement).value);
            if (n >= 1024 && n <= 65535) post("/api/settings", { obs: { port: n } });
          }}
        />
      </label>
      <label class="field">
        <span>{t("admin.obs.password")}</span>
        <input type="password" autocomplete="off" value={pw} onInput={(e) => setPw((e.target as HTMLInputElement).value)} />
      </label>
      <div class="row">
        <button class="btn" disabled={!pw} onClick={() => save(pw)}>{t("admin.obs.save")}</button>
        {has_password ? <button class="btn" onClick={() => save("")}>{t("admin.obs.clear")}</button> : null}
      </div>
      {has_password ? <p class="muted small">{t("admin.obs.saved")}</p> : null}
      <p role="status">{line}</p>
      <p class="muted small">{t("admin.obs.help")}</p>
    </section>
  );
}

const tab = signal<"phones" | "layout" | "look" | "ai" | "everyday" | "integrations" | "automation">("phones");

const asked = signal<"" | "ok" | "failed">("");

function SignedOut() {
  return (
    <main class="wrap">
      <h1>{t("admin.login.title")}</h1>
      <p>{t("admin.login.body")}</p>
      <p>
        <button class="btn primary" onClick={async () => (asked.value = (await askToOpen()) ? "ok" : "failed")}>
          {t("admin.login.open")}
        </button>
      </p>
      <p role="status">{asked.value ? t(`admin.login.${asked.value}`) : ""}</p>
      <p class="muted small">{t("admin.login.other")}</p>
    </main>
  );
}

function showOnPhone() {
  tab.value = "phones";
  void openOnPhone();
}

function App() {
  const s = status.value;
  if (gone.value) return <Goodbye />;
  if (loggedOut.value) {
    return <SignedOut />;
  }
  if (!s) return <main class="wrap" />;
  return (
    <main class="wrap">
      <header class="top row spread">
        <h1 class="brand">
          <img src="/icons/favicon.svg" alt="" width="32" height="32" />
          {t("admin.title")} <span class="muted">· {s.pc_name}</span>
        </h1>
        <div class="row">
          {s.paused ? <span class="badge warn">{t("admin.paused")}</span> : null}
          {s.devices.some((d) => d.user_agent !== "dockmo-desk-view") ? (
            <button class="btn primary" title={t("admin.phone.hint")} onClick={showOnPhone}>
              {t("admin.phone.open")}
            </button>
          ) : null}
          <a class="btn" href="/desk/" target="_blank" rel="noopener" title={t("admin.deskView.hint")}>
            {t("admin.deskView")}
          </a>
          <button class="btn" onClick={() => post("/api/settings", { paused: !s.paused })}>
            {s.paused ? t("admin.resume") : t("admin.pause")}
          </button>
          <button class="btn danger" onClick={() => post("/api/lock_all")}>
            {t("admin.lockAll")}
          </button>
        </div>
      </header>
      <PendingPairs s={s} />
      <Approvals s={s} />
      <PermissionWatch />
      <PermissionNotice />
      <UpdateNotice s={s} />
      <InstallNotice s={s} />
      <Welcome onDone={() => (tab.value = "layout")} />
      <nav class="tabs main-tabs" role="tablist">
        {(["phones", "layout", "look", "everyday", "ai", "integrations", "automation"] as const).map((k) => (
          <button role="tab" aria-selected={tab.value === k} class={`tab ${tab.value === k ? "on" : ""}`} onClick={() => ((tab.value = k), scrollTo({ top: 0 }))}>
            {t(`admin.tab.${k}`)}
          </button>
        ))}
      </nav>
      {tab.value === "phones" ? (
        <>
          <OpenOnPhone />
          <Pairing s={s} />
          <PermissionSettings />
          <Devices s={s} />
          <Network s={s} />
          <Obs s={s} />
          <UpdateSettings s={s} />
          <SetupSettings s={s} />
        </>
      ) : null}
      {tab.value === "layout" ? <Editor /> : null}
      {tab.value === "look" ? <LookAndFeel /> : null}
      {tab.value === "everyday" ? <EverydaySettings /> : null}
      {tab.value === "ai" ? <AiSettings /> : null}
      {tab.value === "integrations" ? <IntegrationSettings /> : null}
      {tab.value === "automation" ? <Automation /> : null}
      <footer class="muted small">{t("admin.about", { version: s.version })}</footer>
    </main>
  );
}

async function boot() {
  applyLook(undefined); // default style until the layout arrives
  render(<App />, document.getElementById("app")!);
  let goPair = false;
  let goPhone = false;
  let goDesk = false;
  let goUpdate = false;
  if (location.pathname === "/login") {
    const h = new URLSearchParams(location.hash.slice(1));
    const token = h.get("t");
    goPair = h.get("go") === "pair";
    goDesk = h.get("go") === "desk";
    goUpdate = h.get("go") === "update";
    // Remove the token from the address bar and history right away.
    history.replaceState(null, "", "/");
    // Only a real login link may start this, not a link on another site.
    const ok = !!token && (await login(token));
    goPhone = ok && h.get("go") === "phone";
  }
  await refresh();
  if (loggedOut.value) {
    // Sign-in belongs to 127.0.0.1, so a typed "localhost" has to go there.
    if (location.hostname === "localhost") location.replace(`http://127.0.0.1:${location.port}/`);
    return;
  }
  if (goDesk) {
    location.replace("/desk/");
    return;
  }
  // The PC page wears the same style as the phones.
  void fetch("/api/layout", { credentials: "same-origin" })
    .then((r) => r.json())
    .then((l: { settings?: LookSettings }) => applyLook(l.settings))
    .catch(() => {});
  if (goPair && !status.value?.offer) await post("/api/pair/start");
  if (goPhone) {
    // No phone yet: pairing is the way to open it.
    if (status.value?.devices.some((d) => d.user_agent !== "dockmo-desk-view")) showOnPhone();
    else if (!status.value?.offer) await post("/api/pair/start");
  }
  if (goUpdate) {
    void post("/api/update", { action: "check" });
    requestAnimationFrame(() => document.getElementById("updates")?.scrollIntoView());
  }
  void watch();
}
void boot();
