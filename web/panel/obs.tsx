// OBS Studio widget (v0.2): live, record, pause, virtual camera, scenes.
// Status comes from the "obs" data topic; the PC talks to OBS.

import { useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import type { Widget } from "../shared/layout.ts";
import { action, data } from "./connection.ts";
import { HoldButton } from "./hold.tsx";

type Props = { w: Widget; page: string };

interface ObsStatus {
  state: "off" | "connecting" | "connected" | "error";
  error?: string;
  streaming?: boolean;
  recording?: boolean;
  rec_paused?: boolean;
  virtualcam?: boolean;
  scene?: string | null;
  scenes?: string[];
}

export function Obs({ w }: Props) {
  const s = data.value.obs as ObsStatus | undefined;
  const [busy, setBusy] = useState("");
  const [err, setErr] = useState("");
  const run = async (id: string, args?: unknown, heldMs?: number) => {
    setBusy(id);
    setErr("");
    const r = await action(id, { args, heldMs });
    setBusy("");
    if (!r.ok) setErr(String((r.data as { detail?: string } | undefined)?.detail ?? r.error ?? ""));
  };
  const label = (w.config.label as string) || "OBS";
  const showScenes = w.config.show_scenes !== false;

  if (!s || s.state !== "connected") {
    const msg =
      !s || s.state === "connecting" ? t("w.obs.connecting")
      : s.error === "disabled" ? t("w.obs.disabled")
      : s.error === "not_running" ? t("w.obs.notRunning")
      : s.error === "bad_password" || s.error === "password_needed" ? t("w.obs.password")
      : s.state === "off" ? t("w.obs.connecting")
      : t("w.obs.error");
    return (
      <div class="obs-w">
        <strong>{label}</strong>
        <p class="muted small">{msg}</p>
      </div>
    );
  }
  return (
    <div class="obs-w">
      <div class="row spread">
        <strong>{label}</strong>
        <span class="row">
          {s.streaming ? <span class="badge live">{t("w.obs.live")}</span> : null}
          {s.recording ? <span class="badge rec">{s.rec_paused ? t("w.obs.paused") : t("w.obs.rec")}</span> : null}
        </span>
      </div>
      <div class="obs-controls">
        <HoldButton
          class={`btn ${s.streaming ? "on-live" : ""}`}
          label={s.streaming ? t("w.obs.endStream") : t("w.obs.goLive")}
          ms={1500}
          onFire={(ms) => void run("obs.stream_toggle", undefined, ms)}
        >
          <span>{s.streaming ? t("w.obs.endStream") : t("w.obs.goLive")}</span>
        </HoldButton>
        <button class={`btn ${s.recording ? "on-rec" : ""}`} disabled={busy !== ""} onClick={() => void run("obs.record_toggle")}>
          {s.recording ? t("w.obs.stopRec") : t("w.obs.startRec")}
        </button>
        {s.recording ? (
          <button class="btn" disabled={busy !== ""} onClick={() => void run("obs.record_pause")}>
            {s.rec_paused ? t("w.obs.resume") : t("w.obs.pause")}
          </button>
        ) : null}
        <button class={`btn ${s.virtualcam ? "on" : ""}`} aria-pressed={!!s.virtualcam} disabled={busy !== ""} onClick={() => void run("obs.virtualcam_toggle")}>
          {t("w.obs.vcam")}
        </button>
      </div>
      {showScenes && s.scenes?.length ? (
        <div class="scenes" role="group" aria-label={t("w.obs.scenes")}>
          {s.scenes.map((n) => (
            <button class={`chip ${n === s.scene ? "on" : ""}`} aria-pressed={n === s.scene} onClick={() => void run("obs.scene", { name: n })}>
              {n}
            </button>
          ))}
        </div>
      ) : null}
      {err ? <p class="small bad" role="status">{err.replace(/^obs[:_]\s*/, "")}</p> : null}
    </div>
  );
}
