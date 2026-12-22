// Pairing screen, opened from the QR link /pair#c=<code>&f=<fingerprint>.

import { useEffect, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import { b64url, fromB64url, randomBytes } from "../shared/b64.ts";
import { checkCode, spaced } from "../shared/checkcode.ts";
import { defaultDeviceName } from "../shared/browser.ts";

export interface PairParams {
  code: string;
  fp: string;
}

/** Reads and then removes the secrets from the address bar and history. */
export function takePairParams(): PairParams | null {
  if (location.pathname !== "/pair") return null;
  const h = new URLSearchParams(location.hash.slice(1));
  const code = h.get("c");
  const fp = h.get("f");
  history.replaceState(null, "", "/");
  return code && fp ? { code, fp } : null;
}

type Step =
  | { s: "intro" }
  | { s: "sending" }
  | { s: "check"; code: string }
  | { s: "done" }
  | { s: "error"; msg: string };

async function post(path: string, body: unknown): Promise<{ status: number; json: Record<string, string> }> {
  const r = await fetch(path, {
    method: "POST",
    headers: { "Content-Type": "application/json" },
    credentials: "same-origin",
    body: JSON.stringify(body),
  });
  let json: Record<string, string> = {};
  try {
    json = await r.json();
  } catch {
    /* empty */
  }
  return { status: r.status, json };
}

function errorText(code: string): string {
  const key = `pair.err.${code}`;
  const s = t(key);
  return s === key ? t("pair.err.generic", { error: code }) : s;
}

export function Pair(props: { params: PairParams; pc: string; onDone: () => void }) {
  const [name, setName] = useState(defaultDeviceName());
  const [step, setStep] = useState<Step>({ s: "intro" });

  async function go() {
    setStep({ s: "sending" });
    try {
      const nonce = randomBytes(16);
      const r = await post("/api/pair/begin", { code: props.params.code, nonce: b64url(nonce), name });
      if (r.status !== 200) return setStep({ s: "error", msg: errorText(r.json.error ?? String(r.status)) });
      if (r.json.fingerprint !== props.params.fp) return setStep({ s: "error", msg: t("pair.err.fingerprint") });
      const code = await checkCode(
        fromB64url(props.params.code),
        fromB64url(props.params.fp),
        nonce,
        fromB64url(r.json.pc_nonce),
      );
      setStep({ s: "check", code });
      // Long poll until the PC decides.
      for (;;) {
        const p = await post("/api/pair/poll", { pending_token: r.json.pending_token });
        if (p.status === 200 && p.json.state === "paired") {
          setStep({ s: "done" });
          setTimeout(props.onDone, 800);
          return;
        }
        if (p.status === 200 && p.json.state === "denied") return setStep({ s: "error", msg: t("pair.denied") });
        if (p.status !== 200) return setStep({ s: "error", msg: errorText("expired") });
      }
    } catch {
      setStep({ s: "error", msg: t("panel.unreachable.body") });
    }
  }

  useEffect(() => {
    document.title = t("pair.title", { pc: props.pc });
  }, [props.pc]);

  return (
    <main class="screen center">
      <img src="icons/icon-192.png" alt="" width="72" height="72" />
      <h1>{t("pair.title", { pc: props.pc })}</h1>
      {step.s === "intro" || step.s === "sending" ? (
        <form
          class="stack"
          onSubmit={(e) => {
            e.preventDefault();
            void go();
          }}
        >
          <p>{t("pair.intro", { pc: props.pc })}</p>
          <label class="field">
            <span>{t("pair.name")}</span>
            <input
              value={name}
              maxLength={40}
              onInput={(e) => setName((e.target as HTMLInputElement).value)}
              autocomplete="off"
            />
          </label>
          <button class="btn primary big" disabled={step.s === "sending"} type="submit">
            {t("pair.go")}
          </button>
        </form>
      ) : null}
      {step.s === "check" ? (
        <div class="stack">
          <p class="label">{t("pair.check.title")}</p>
          <p class="checkcode" aria-live="polite">
            {spaced(step.code)}
          </p>
          <p>{t("pair.check.body")}</p>
          <p class="muted">{t("pair.waiting")}</p>
        </div>
      ) : null}
      {step.s === "done" ? <p class="big-ok">{t("pair.done")}</p> : null}
      {step.s === "error" ? (
        <div class="stack">
          <p class="error" role="alert">
            {step.msg}
          </p>
        </div>
      ) : null}
    </main>
  );
}
