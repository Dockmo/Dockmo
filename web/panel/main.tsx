// Phone panel shell: pairing, connection screens, wake lock and the start
// screen. The dock itself (pages and widgets) lives in dock.tsx.

import { goFullscreen } from "./fullscreen.ts";
import { render } from "preact";
import { useEffect, useState } from "preact/hooks";
import { signal } from "@preact/signals";
import { t } from "../shared/i18n.ts";
import { detectBrowser } from "../shared/browser.ts";
import { conn, fetchInfo, isDesk, pcName, retryNow, start } from "./connection.ts";
import { enableWake } from "./wakelock.ts";
import { Dock } from "./dock.tsx";
import { Pair, takePairParams, type PairParams } from "./pair.tsx";
import { applyRememberedLook } from "../shared/look.ts";

applyRememberedLook();

const pairParams = signal<PairParams | null>(takePairParams());
// Desk View on a computer needs no "keep the screen on" step: go straight to the dock.
const started = signal(isDesk);

function Countdown(props: { at: number; text: (s: number) => string }) {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 500);
    return () => clearInterval(id);
  }, []);
  return <>{props.text(Math.max(0, Math.ceil((props.at - now) / 1000)))}</>;
}

function KeepAwakeTips() {
  const b = detectBrowser();
  return (
    <details class="tips">
      <summary>{t("keepawake.title")}</summary>
      {b.startsWith("ios") ? <p>{t("keepawake.ios")}</p> : null}
      {b === "android-chrome" || b === "samsung" || b === "firefox" ? <p>{t("keepawake.android")}</p> : null}
      <p>{t("keepawake.general")}</p>
    </details>
  );
}

/** How to get a one-tap icon. Not shown when opened from one. */
function HomeScreenTip() {
  if (matchMedia("(display-mode: standalone)").matches || (navigator as { standalone?: boolean }).standalone) return null;
  const b = detectBrowser();
  const how = b.startsWith("ios") ? "ios" : ["android-chrome", "samsung", "firefox"].includes(b) ? b : "other";
  return (
    <details class="tips">
      <summary>{t("homescreen.title")}</summary>
      <p>{t(`homescreen.${how}`)}</p>
      <p>{t("homescreen.why")} {t("homescreen.remove")}</p>
    </details>
  );
}

function Message(props: { title: string; body: string; children?: preact.ComponentChildren }) {
  return (
    <main class="screen center" aria-live="polite">
      <h1>{props.title}</h1>
      <p>{props.body}</p>
      {props.children}
    </main>
  );
}

function StartScreen() {
  return (
    <main class="screen center">
      <h1>{t("panel.connected", { pc: pcName.value })}</h1>
      <button
        class="btn primary huge"
        onClick={async () => {
          started.value = true;
          await enableWake();
          await goFullscreen();
        }}
      >
        {t("panel.start")}
      </button>
      <p class="muted">{t("panel.start.hint")}</p>
      <HomeScreenTip />
      <KeepAwakeTips />
    </main>
  );
}

function App() {
  const pc = pcName.value || "your computer";
  if (pairParams.value) {
    return (
      <Pair
        params={pairParams.value}
        pc={pc}
        onDone={() => {
          pairParams.value = null;
          void start();
        }}
      />
    );
  }
  const c = conn.value;
  switch (c.kind) {
    case "loading":
    case "connecting":
      return <Message title={t("panel.loading")} body="" />;
    case "unreachable":
      return (
        <Message title={t("panel.unreachable.title")} body={t("panel.unreachable.body")}>
          <button class="btn" onClick={retryNow}>
            {t("panel.waiting.retry")}
          </button>
        </Message>
      );
    case "not_paired":
      return <Message title={t("panel.notPaired.title")} body={t("panel.notPaired.body")} />;
    case "revoked":
      return <Message title={t("panel.revoked.title")} body={t("panel.revoked.body", { pc })} />;
    case "paused":
      return <Message title={t("panel.paused.title")} body={t("panel.paused.body", { pc })} />;
    case "asleep":
      return (
        <main class="screen center night" aria-live="polite">
          <h1>{t("panel.asleep.title", { pc })}</h1>
          <p>{t("panel.asleep.body")}</p>
        </main>
      );
    case "waiting":
      return (
        <main class="screen center" aria-live="polite">
          <h1>{t("panel.waiting.title", { pc })}</h1>
          <p>
            <Countdown at={c.retryAt} text={(s) => t("panel.waiting.body", { s })} />
          </p>
          <button class="btn" onClick={retryNow}>
            {t("panel.waiting.retry")}
          </button>
        </main>
      );
    case "connected":
      return started.value ? <Dock /> : <StartScreen />;
  }
}

render(<App />, document.getElementById("app")!);
if (pairParams.value) void fetchInfo();
else void start();
