// Everyday widget settings: calendar folder, photo albums, and the optional
// internet widgets (all off until switched on here).

import { useEffect, useState } from "preact/hooks";
import { t } from "../shared/i18n.ts";
import { PhotoAlbums, type Album } from "./photos.tsx";

interface Online {
  weather: boolean; air: boolean; radio: boolean; radio_stations: { name: string; url: string }[]; weather_lat: number; weather_lon: number; weather_fahrenheit: boolean;
  photos: boolean; news: boolean; rates: boolean; rates_base: string; rates_symbols: string[];
}
interface Settings { ics_dir: string; photo_albums: Album[]; online: Online }
interface Status { settings: Settings; has_drive_key: boolean; hosts: { weather: string; air: string; news: string; rates: string } }

async function call(body?: Settings): Promise<{ ok: boolean; data?: Status; message?: string }> {
  const r = await fetch("/api/everyday", body
    ? { method: "POST", headers: { "Content-Type": "application/json" }, credentials: "same-origin", body: JSON.stringify(body) }
    : { credentials: "same-origin", cache: "no-store" });
  const j = (await r.json().catch(() => null)) as (Status & { error?: string }) | null;
  return r.ok ? { ok: true, data: j ?? undefined } : { ok: false, message: j?.error ?? String(r.status) };
}

export function EverydaySettings() {
  const [s, setS] = useState<Settings | null>(null);
  const [hosts, setHosts] = useState<Status["hosts"] | null>(null);
  const [msg, setMsg] = useState("");
  const [hasKey, setHasKey] = useState(false);
  const [saved, setSaved] = useState(0);
  const [stations, setStations] = useState("");
  useEffect(() => {
    void call().then((r) => {
      if (r.data) {
        setS(r.data.settings);
        setHosts(r.data.hosts);
        setHasKey(r.data.has_drive_key);
        setStations(r.data.settings.online.radio_stations.map((x) => `${x.name} | ${x.url}`).join("\n"));
      }
    });
  }, []);
  if (!s || !hosts) return <section class="card" />;
  const o = s.online;
  const setO = (patch: Partial<Online>) => setS({ ...s, online: { ...o, ...patch } });
  // Switches take effect at once; text fields on Save.
  const save = async (base: Settings) => {
    const list = stations.split("\n").map((l) => l.trim()).filter(Boolean).map((l) => {
      const [name, ...rest] = l.split("|");
      return { name: (name ?? "").trim(), url: rest.join("|").trim() };
    });
    const albums = base.photo_albums.map((a) => ({ ...a, name: a.name.trim() || t("photos.album"), sources: a.sources.map((x) => x.trim()).filter(Boolean) }));
    const next = { ...base, photo_albums: albums, online: { ...base.online, radio_stations: list } };
    setS(next);
    const r = await call(next);
    if (r.data) {
      setS(r.data.settings);
      setSaved((n) => n + 1);
      setMsg(t("admin.ed.saved"));
    } else setMsg(t("admin.ed.error", { msg: r.message === "not_a_folder" ? t("admin.ed.notFolder") : r.message === "bad_album" ? t("photos.bad") : r.message === "bad_station" ? t("admin.ed.badStation") : (r.message ?? "") }));
  };
  const toggle = (key: "weather" | "air" | "news" | "rates" | "radio", label: string, help: string) => (
    <label class="toggle">
      <input type="checkbox" checked={o[key]} onChange={(e) => void save({ ...s, online: { ...o, [key]: (e.target as HTMLInputElement).checked } })} />
      <span>{label}<small class="muted"> {help}</small></span>
    </label>
  );
  return (
    <>
      <section class="card" aria-labelledby="ed-h">
        <h2 id="ed-h">{t("admin.ed.title")}</h2>
        <p class="muted">{t("admin.ed.intro")}</p>
        <div class="field">
          <label for="ed-ics">{t("admin.ed.ics")}</label>
          <input id="ed-ics" type="text" value={s.ics_dir} onInput={(e) => setS({ ...s, ics_dir: (e.target as HTMLInputElement).value })} />
          <small class="muted">{t("admin.ed.ics.help")}</small>
        </div>
      </section>
      <PhotoAlbums
        albums={s.photo_albums}
        online={o.photos}
        hasDriveKey={hasKey}
        saved={saved}
        set={(photo_albums) => setS({ ...s, photo_albums })}
        setOnline={(photos) => void save({ ...s, online: { ...o, photos } })}
      />
      <section class="card" aria-labelledby="ed-online-h">
        <h2 id="ed-online-h">{t("admin.ed.online.title")}</h2>
        <p class="muted">{t("admin.ed.online.intro")}</p>
        {toggle("weather", t("admin.ed.weather", { host: hosts.weather }), t("admin.ed.weather.help"))}
        <div class="row">
          <div class="field">
            <label for="ed-lat">{t("admin.ed.lat")}</label>
            <input id="ed-lat" type="number" min={-90} max={90} step={0.001} value={o.weather_lat} onInput={(e) => setO({ weather_lat: Number((e.target as HTMLInputElement).value) || 0 })} />
          </div>
          <div class="field">
            <label for="ed-lon">{t("admin.ed.lon")}</label>
            <input id="ed-lon" type="number" min={-180} max={180} step={0.001} value={o.weather_lon} onInput={(e) => setO({ weather_lon: Number((e.target as HTMLInputElement).value) || 0 })} />
          </div>
        </div>
        <label class="toggle">
          <input type="checkbox" checked={o.weather_fahrenheit} onChange={(e) => setO({ weather_fahrenheit: (e.target as HTMLInputElement).checked })} />
          <span>{t("admin.ed.fahrenheit")}</span>
        </label>
        {toggle("air", t("admin.ed.air", { host: hosts.air }), t("admin.ed.air.help"))}
        {toggle("news", t("admin.ed.news", { host: hosts.news }), t("admin.ed.news.help"))}
        {toggle("rates", t("admin.ed.rates", { host: hosts.rates }), t("admin.ed.rates.help"))}
        {toggle("radio", t("admin.ed.radio"), t("admin.ed.radio.help"))}
        <div class="field">
          <label for="ed-stations">{t("admin.ed.stations")}</label>
          <textarea id="ed-stations" rows={4} value={stations} onInput={(e) => setStations((e.target as HTMLTextAreaElement).value)} />
          <small class="muted">{t("admin.ed.stations.help")}</small>
        </div>
        <div class="row">
          <div class="field">
            <label for="ed-base">{t("admin.ed.base")}</label>
            <input id="ed-base" type="text" maxLength={3} value={o.rates_base} onInput={(e) => setO({ rates_base: (e.target as HTMLInputElement).value.toUpperCase() })} />
          </div>
          <div class="field">
            <label for="ed-sym">{t("admin.ed.symbols")}</label>
            <input id="ed-sym" type="text" value={o.rates_symbols.join(", ")} onInput={(e) => setO({ rates_symbols: (e.target as HTMLInputElement).value.split(/[ ,]+/).map((x) => x.toUpperCase()).filter(Boolean).slice(0, 12) })} />
          </div>
        </div>
      </section>
      <div class="row">
        <button class="btn primary" onClick={() => void save(s)}>{t("admin.ed.save")}</button>
        <span role="status" class="muted">{msg}</span>
      </div>
    </>
  );
}
