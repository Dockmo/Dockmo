<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../brand/mark-on-dark.svg">
  <img src="../brand/mark.svg" alt="Dockmo" width="56">
</picture>

# Dockmo add-on and push API guide

Dockmo can show your own data and widgets on the phone in two ways:

1. **Push API.** Any program on the computer sends values, notifications or
   page switches to the phones over a small local HTTP API.
2. **Add-ons.** A folder of HTML, CSS and JavaScript that adds widgets to the
   panel. Add-on widgets run in a locked sandbox on the phone. Dockmo never
   runs add-on code on the computer.

You can use the push API on its own (a script that sends your room
temperature to a "Pushed value" widget) or together with an add-on (an
add-on widget that draws the data its own PC program pushes).

A complete example lives in [`examples/addons/hello`](../examples/addons/hello).

## Push API

The API listens on the settings port, on 127.0.0.1 only. Other devices can't
reach it, and web pages can't call it (requests with an `Origin` header are
refused).

### Get a token

Settings → **Automation** → **Push API**: give the token a name, pick what it
may do, press **Create token**. Copy the token right away; Dockmo keeps only
a hash. The page shows the API address, e.g. `http://127.0.0.1:35467/ext/v1`,
and the token's **namespace**, e.g. `t-home-server`.

| Permission | Lets the program |
|---|---|
| Push values | set values in its own namespace |
| Notify | show a notification on every connected phone |
| Switch page | ask phones to switch page (with the countdown) |
| Webhooks | fire webhook rules |

Send the token in every request:

```
Authorization: Bearer dkm_...
```

The settings port changes on each start unless you set `admin_port` in
`config.toml`. Read the current address from the settings page.

### Endpoints

All bodies are JSON, up to 64 KB. Errors come back as
`{"error": "...", "detail": "..."}` with a 4xx status.

**`POST /ext/v1/values`** (Push values)

```json
{ "values": { "temp": 21.5, "door.front": "open", "old": null } }
```

Keys use `a-z 0-9 - _ .` (max 64 characters). `null` removes a key. Values
are any JSON up to 4 KB each; 64 keys and 32 KB per namespace. Values live in
memory and are gone when Dockmo restarts, so push them again on start.

Show a value with a **Pushed value** widget in the layout editor: set the
value to `<namespace>.<key>`, e.g. `t-home-server.temp`. Numbers can show as
a gauge. Turn on **Hide when it has nothing to show** to hide the widget
while the value is missing.

**`GET /ext/v1/values`** returns your namespace's current values.

### From other devices on your network

Off by default. Turn on Automation → Push API → **Let other devices on this
network use the push API**, then create a token with **Usable from other
devices**. The same endpoints (values, notify, page, hook) then answer at
`https://<this computer>:8765/ext/v1` for devices with a private address.
Other tokens keep working only on this computer, and add-on events are never
available over the network.

The certificate is self-signed, so pin its public key, shown in settings:

```sh
curl --insecure --pinnedpubkey "sha256//<from settings>" \
  -X POST https://192.168.1.20:8765/ext/v1/values \
  -H "Authorization: Bearer $DOCKMO_TOKEN" -H "Content-Type: application/json" \
  -d '{"values": {"temp": 21.5}}'
```

Each device may send 20 requests a second.

**`POST /ext/v1/notify`** (Notify)

```json
{ "title": "Backup done", "body": "42 GB in 12 min", "level": "success" }
```

`level` is `info`, `success`, `warning` or `error`. Title up to 80
characters, body up to 300. Shown as plain text. At most 10 a minute per
token.

**`POST /ext/v1/page`** (Switch page)

```json
{ "page": "stream", "countdown_s": 5 }
{ "back": true }
```

`page` is a page id from the layout. Phones show "Switching to … in 5" with
**Stay here** and **Go now**. Without `countdown_s` the phone uses the
countdown from Look and feel (default 3 s). `back` returns to the page the
phone was on before the last automatic switch.

**`POST /ext/v1/hook/<name>`** (Webhooks)

```json
{ "text": "build passed" }
```

Runs every enabled rule whose trigger is "this webhook is called" with that
name. `{text}` in the rule's notification is replaced by `text`. The body is
optional.

### Examples

```sh
API=http://127.0.0.1:35467/ext/v1   # from the settings page
TOKEN=dkm_...

curl -X POST $API/values -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" -d '{"values": {"temp": 21.5}}'

curl -X POST $API/notify -H "Authorization: Bearer $TOKEN" \
  -H "Content-Type: application/json" -d '{"title": "Hello"}'
```

PowerShell:

```powershell
$h = @{ Authorization = "Bearer $env:DOCKMO_TOKEN" }
Invoke-RestMethod -Method Post -Uri "$env:DOCKMO_API/notify" -Headers $h `
  -ContentType "application/json" -Body '{"title":"Render done"}'
```

## Rules

Settings → **Automation** → **Rules**. A rule is "when this happens, do
these things":

- **When**: an app comes to the front, an app leaves the front, or a webhook
  is called. App names are program names such as `obs64.exe`, `OBS` or
  `Code`; case and `.exe`/`.app` don't matter. The settings page shows the
  app in front right now while an app rule is on, so you can copy its name.
- **Then** (up to 5): switch to a page, go back to the previous page, show
  a notification (`{app}` and `{text}` are filled in), or call a webhook.

**Call a webhook** makes this computer call an http(s) address you type,
for example a Home Assistant or IFTTT webhook. POST sends

```json
{ "rule": "OBS page", "app": "obs64.exe", "text": "", "at": 1766300000000 }
```

and GET sends nothing. Redirects aren't followed, calls time out after 10 s,
and each address is called at most 30 times a minute. Every address is
listed under **Outgoing connections**.

**Try it** runs a rule's actions right away. App rules work on Windows,
macOS, Linux with X11, and Hyprland. Other Wayland desktops don't tell apps
which window is in front.

## Writing an add-on

### Folder

```
hello/
  dockmo-addon.json   manifest (required)
  widget.html         a widget
  widget.js
  style.css
  dockmo.js           helper, copied from examples/addons/hello
```

Install: copy the folder into the add-ons folder shown on the settings page
(Automation → Add-ons; `<Dockmo data folder>/addons/`), press **Look
again**, then turn it on. The folder name must equal the add-on `id`. Then
add an **Add-on widget** in the layout editor and pick your widget.

### Manifest

```json
{
  "id": "hello",
  "name": "Hello",
  "version": "1.0.0",
  "author": "You",
  "description": "What it does, shown in settings.",
  "homepage": "",
  "widgets": [
    { "id": "main", "name": "Hello", "entry": "widget.html", "w": 2, "h": 2 }
  ],
  "topics": ["cpu"],
  "events": ["press"]
}
```

| Field | Rules |
|---|---|
| `id` | 1-32 of `a-z 0-9 - _`; also the folder name and value namespace |
| `name`, `version` | shown in settings (40 and 20 characters) |
| `widgets` | 1-16; `entry` is an `.html` file inside the folder; `w`/`h` the suggested size |
| `topics` | built-in data the widgets may read: `cpu`, `ram`, `net`, `gpu`, `disk`, `ping`, `system`, `media`, `volume` |
| `events` | names of button events the widgets may send (max 32) |

Allowed file types: html, js, css, json, png, jpg, gif, webp, svg, woff2,
mp3, ogg; 2 MB each. Hidden files and anything outside the folder are
never served.

### What a widget can and can't do

The widget page runs in a sandboxed iframe with this policy:

- Scripts, styles, images, fonts and sounds only from your own add-on folder.
  Inline `<script>` is blocked; inline styles are allowed.
- No network at all: no `fetch`, XHR, WebSocket, outside images or fonts.
- No cookies, `localStorage` or access to the panel page.
- No camera, microphone, location, clipboard or full screen.

To show outside data, fetch it in a PC program and push it with the API.

### Talking to the panel

Load the helper, then your script:

```html
<script src="dockmo.js"></script>
<script src="widget.js"></script>
```

```js
// New data: your namespace's values, the topics you listed, and the theme.
Dockmo.onUpdate((values, topics, theme) => {
  document.getElementById("msg").textContent = values.message ?? "";
  if (topics.cpu) cpuText.textContent = Math.round(topics.cpu.usage) + "%";
  // theme = { dark: true, accent: "#4fd1c5", look: "haze" }
});

// A button press for your PC program.
Dockmo.send("press", { anything: "small JSON, up to 2 KB" });
Dockmo.onResult((event, ok, error) => { /* error "waiting" = approve on the PC */ });

// Ask to be hidden when the user turned on "Hide when it has nothing to show".
Dockmo.setEmpty(true);
```

Use `textContent`, not `innerHTML`, for anything that came from outside.

Under the hood these are `postMessage` calls with `{dockmo: 1, type, ...}`:
the panel sends `init` and `data`; the widget sends `ready`, `event` and
`empty`. The panel drops messages from anything but your frame, events not in
your manifest, and more than 20 messages a second.

### Your add-on's PC program (optional)

Turning an add-on on shows its token once (values, plus events if the
manifest lists any). The add-on's namespace is its id, so its widgets see the
values it pushes. Read button events with a long poll:

**`GET /ext/v1/events?after=<n>`** waits up to 25 s and returns

```json
{ "events": [{ "seq": 7, "event": "press", "widget": "main", "data": {}, "device": "Pixel", "at": 1766300000000 }], "next": 7 }
```

Pass `next` as `after` in the next call. Up to 100 events are kept per
add-on. The first event from each phone asks the user on the PC ("Send
add-on button presses to this PC"). See `hello-pc.mjs` in the example.

Dockmo never starts this program. Users run it themselves, so tell them how
in your add-on's README. Turning the add-on off revokes its token.

## Sharing add-ons

Add-ons are plain folders, so share them as a zip or a Git repository. Ask
people to read the manifest's `topics` and `events` before turning one on;
the settings page lists both.
