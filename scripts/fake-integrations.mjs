// Fake services for the v0.4 integrations e2e test. Never talks to the internet.
// node scripts/fake-integrations.mjs <http-port> <mqtt-port> <docker-socket-path>
// One HTTP server plays Home Assistant, OctoPrint, Moonraker, Jellyfin, Gitea
// and a website; a Unix socket plays the Docker Engine API; a tiny MQTT broker.
import http from "node:http";
import net from "node:net";
import { rmSync } from "node:fs";

const [httpPort = "18800", mqttPort = "18801", sock = "/tmp/dockmo-fake-docker.sock"] = process.argv.slice(2);
const log = (m) => console.log(`[fake] ${m}`);
const send = (res, code, body) => {
  res.writeHead(code, { "content-type": "application/json" });
  res.end(body === undefined ? "" : JSON.stringify(body));
};

const ha = {
  "light.desk": { entity_id: "light.desk", state: "off", attributes: { friendly_name: "Desk lamp", brightness: 200 } },
  "sensor.room_temp": { entity_id: "sensor.room_temp", state: "21.5", attributes: { friendly_name: "Room", unit_of_measurement: "°C" } },
};
let octo = { printing: true, paused: false };
let jfPaused = false;
const containers = [
  { Id: "a1b2c3d4e5f6000000", Names: ["/postgres"], Image: "postgres:16", State: "running", Status: "Up 3 hours" },
  { Id: "0f9e8d7c6b5a000000", Names: ["/redis"], Image: "redis:7", State: "exited", Status: "Exited (0) 1 hour ago" },
];

function body(req) {
  return new Promise((r) => { let b = ""; req.on("data", (c) => (b += c)); req.on("end", () => r(b)); });
}

http.createServer(async (req, res) => {
  const u = new URL(req.url, "http://x");
  const p = u.pathname;
  const auth = req.headers.authorization ?? "";
  const key = req.headers["x-api-key"] ?? "";
  await body(req);
  log(`${req.method} ${p}`);
  if (p === "/site-ok") return send(res, 200, {});
  if (p === "/site-down") return send(res, 503, {});
  if (p.startsWith("/api/states/")) {
    if (auth !== "Bearer ha-token") return send(res, 401);
    const e = ha[p.slice("/api/states/".length)];
    return e ? send(res, 200, e) : send(res, 404, {});
  }
  if (p.startsWith("/api/services/")) {
    if (auth !== "Bearer ha-token") return send(res, 401);
    ha["light.desk"].state = ha["light.desk"].state === "on" ? "off" : "on";
    return send(res, 200, []);
  }
  if (p === "/api/job") {
    if (key !== "octo-key") return send(res, 403);
    if (req.method === "POST") { octo.paused = !octo.paused; return send(res, 204); }
    return send(res, 200, { state: octo.paused ? "Paused" : "Printing", job: { file: { name: "benchy.gcode", display: "Benchy" } }, progress: { completion: 37.2, printTimeLeft: 1500 } });
  }
  if (p === "/api/printer") {
    return send(res, 200, { state: { flags: { printing: !octo.paused, paused: octo.paused } }, temperature: { tool0: { actual: 214.8, target: 215 }, bed: { actual: 60.1, target: 60 } } });
  }
  if (p === "/printer/objects/query") {
    return send(res, 200, { result: { status: { print_stats: { state: "standby", filename: "" }, virtual_sdcard: { progress: 0 }, extruder: { temperature: 24, target: 0 }, heater_bed: { temperature: 23, target: 0 } } } });
  }
  if (p === "/Sessions") {
    if (!auth.includes('Token="jf-key"')) return send(res, 401);
    return send(res, 200, [{ Id: "s1", UserName: "sam", DeviceName: "Living room TV", NowPlayingItem: { Name: "Pilot", SeriesName: "Example Show", Type: "Episode", RunTimeTicks: 26_000_000_000 }, PlayState: { PositionTicks: 6_000_000_000, IsPaused: jfPaused } }, { Id: "idle" }]);
  }
  if (p.startsWith("/Sessions/")) { jfPaused = !jfPaused; return send(res, 204); }
  if (p === "/api/v1/repos/issues/search") return send(res, 200, [{ number: 12, title: "Add dark mode", user: { login: "sam" }, repository: { full_name: "home/dockmo" } }]);
  if (p === "/api/v1/repos/home/dockmo") return send(res, 200, { stars_count: 42 });
  if (p === "/api/v1/repos/home/dockmo/actions/tasks") return send(res, 200, { workflow_runs: [{ name: "ci", status: "success", head_branch: "main" }] });
  send(res, 404, {});
}).listen(Number(httpPort), "127.0.0.1", () => log(`http on ${httpPort}`));

rmSync(sock, { force: true });
http.createServer(async (req, res) => {
  await body(req);
  log(`docker ${req.method} ${req.url}`);
  if (req.url.startsWith("/containers/json")) return send(res, 200, containers);
  const m = req.url.match(/^\/containers\/([0-9a-f]{12})\/(start|stop|restart)$/);
  const c = m && containers.find((x) => x.Id.startsWith(m[1]));
  if (!c) return send(res, 404, { message: "no such container" });
  c.State = m[2] === "stop" ? "exited" : "running";
  c.Status = c.State === "running" ? "Up 1 second" : "Exited (0) just now";
  send(res, 204);
}).listen(sock, () => log(`docker on ${sock}`));

// Minimal MQTT 3.1.1 broker: CONNECT, SUBSCRIBE (retained values), PUBLISH (store + fan out).
const retained = new Map([["home/fan/state", "OFF"], ["home/power", "312"]]);
const subs = new Set();
const str = (t) => { const b = Buffer.from(t); return Buffer.concat([Buffer.from([b.length >> 8, b.length & 255]), b]); };
const frame = (k, b) => { const l = []; let n = b.length; do { let x = n % 128; n = Math.floor(n / 128); if (n) x |= 128; l.push(x); } while (n); return Buffer.concat([Buffer.from([k, ...l]), b]); };
const pub = (t, v) => frame(0x30, Buffer.concat([str(t), Buffer.from(v)]));
net.createServer((s) => {
  let buf = Buffer.alloc(0);
  s.on("data", (d) => {
    buf = Buffer.concat([buf, d]);
    for (;;) {
      if (buf.length < 2) return;
      let len = 0, mul = 1, i = 1;
      for (; i < 5; i++) { len += (buf[i] & 127) * mul; mul *= 128; if (!(buf[i] & 128)) break; }
      if (buf.length < i + 1 + len) return;
      const k = buf[0], b = buf.subarray(i + 1, i + 1 + len);
      buf = buf.subarray(i + 1 + len);
      const type = k >> 4;
      if (type === 1) s.write(Buffer.from([0x20, 2, 0, 0]));
      else if (type === 8) {
        s.write(frame(0x90, Buffer.from([b[0], b[1], 0])));
        subs.add(s);
        for (const [t, v] of retained) s.write(pub(t, v));
      } else if (type === 3) {
        const tl = (b[0] << 8) | b[1];
        const t = b.subarray(2, 2 + tl).toString();
        const v = b.subarray(2 + tl).toString();
        log(`mqtt publish ${t}=${v}`);
        // Act like a device: a command on .../set updates .../state.
        const st = t.replace(/\/set$/, "/state");
        retained.set(st, v);
        for (const c of subs) c.write(pub(st, v));
      } else if (type === 12) s.write(Buffer.from([0xd0, 0]));
    }
  });
  s.on("close", () => subs.delete(s));
  s.on("error", () => {});
}).listen(Number(mqttPort), "127.0.0.1", () => log(`mqtt on ${mqttPort}`));
