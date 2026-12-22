// Layout editor forms for v0.4 integration widgets. Entity IDs, MQTT
// topics/payloads, Wake-on-LAN targets and OSC addresses are saved in the
// PC's layout only; phones never receive them.

import { t } from "../shared/i18n.ts";
import type { Widget } from "../shared/layout.ts";

export const INT_KINDS = ["ha_entity", "mqtt", "printer", "jellyfin", "sites", "github", "gitea", "containers", "wol", "osc"];

export const INT_DEFAULTS: Record<string, { w: number; h: number; config: Record<string, unknown> }> = {
  ha_entity: { w: 1, h: 1, config: { entity: "", label: "" } },
  mqtt: { w: 1, h: 1, config: { state_topic: "", command_topic: "", payload_on: "ON", payload_off: "OFF" } },
  printer: { w: 2, h: 3, config: { printer: "" } },
  jellyfin: { w: 4, h: 2, config: {} },
  sites: { w: 2, h: 2, config: {} },
  github: { w: 4, h: 2, config: { show: "all" } },
  gitea: { w: 4, h: 2, config: { show: "all" } },
  containers: { w: 4, h: 3, config: {} },
  wol: { w: 1, h: 1, config: { target: "", label: "", icon: "power" } },
  osc: { w: 1, h: 1, config: { address: "/", args: [], label: "" } },
};

/** "1 0.5 hello true" -> [1, 0.5, "hello", true] */
export function parseOscArgs(s: string): unknown[] {
  return s.trim() === "" ? [] : s.trim().split(/\s+/).slice(0, 16).map((x) => {
    if (x === "true" || x === "false") return x === "true";
    if (/^-?\d+$/.test(x)) return Number(x);
    if (/^-?\d*\.\d+$/.test(x)) return Number(x);
    return x;
  });
}

export function IntWidgetForm(props: { w: Widget; set: (c: Record<string, unknown>) => void }) {
  const { w, set } = props;
  const c = w.config;
  const text = (k: string, ph = "", max = 200) => (
    <label class="field">
      <span>{t(`editor.int.${k}`)}</span>
      <input type="text" maxLength={max} placeholder={ph} value={String(c[k] ?? "")} onInput={(e) => set({ ...c, [k]: (e.target as HTMLInputElement).value.trim() })} />
    </label>
  );
  const label = text("label", "", 40);
  const max = (
    <label class="field">
      <span>{t("editor.maxRows")}</span>
      <input type="number" min={1} max={50} value={Number(c.max ?? 8)} onInput={(e) => set({ ...c, max: Math.max(1, Math.min(50, Number((e.target as HTMLInputElement).value) || 8)) })} />
    </label>
  );
  const note = <p class="muted small">{t("editor.int.private")}</p>;
  switch (w.kind) {
    case "ha_entity":
      return <>{label}{text("entity", "light.desk", 129)}{text("unit", "", 12)}{note}</>;
    case "mqtt":
      return <>{label}{text("state_topic", "home/lamp/state")}{text("command_topic", "home/lamp/set")}{text("payload_on", "ON")}{text("payload_off", "OFF")}{text("payload")}{text("unit", "", 12)}{note}<p class="muted small">{t("editor.int.mqttHelp")}</p></>;
    case "printer":
      return <>{label}{text("printer", "ender3", 32)}<p class="muted small">{t("editor.int.printerHelp")}</p></>;
    case "github": case "gitea":
      return (
        <>
          {label}
          <label class="field">
            <span>{t("editor.int.show")}</span>
            <select value={String(c.show ?? "all")} onChange={(e) => set({ ...c, show: (e.target as HTMLSelectElement).value })}>
              {["all", "reviews", "ci", "stars"].map((o) => <option value={o}>{t(`editor.int.show.${o}`)}</option>)}
            </select>
          </label>
        </>
      );
    case "wol":
      return <>{label}{text("target", "", 64)}<p class="muted small">{t("editor.int.wolHelp")}</p></>;
    case "osc":
      return (
        <>
          {label}
          {text("address", "/scene/1")}
          <label class="field">
            <span>{t("editor.int.args")}</span>
            <input type="text" placeholder="1 0.5 go" value={((c.args as unknown[]) ?? []).map(String).join(" ")} onChange={(e) => set({ ...c, args: parseOscArgs((e.target as HTMLInputElement).value) })} />
          </label>
          {note}
        </>
      );
    default:
      return <>{label}{max}</>;
  }
}
