<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../brand/mark-on-dark.svg">
  <img src="../brand/mark.svg" alt="Dockmo" width="56">
</picture>

# Dockmo privacy

Dockmo has no accounts, no ads, no analytics and no telemetry. It never sends
anything to the Dockmo project or anyone else.

## Outbound internet connections

By default: **none.** Dockmo works fully offline on your local network.

Features that need the internet are off by default, clearly labeled, connect
directly to that service, and are listed in this table before they ship.
Pressing "Check now" or "Check for updates" also contacts GitHub, that once.

| Feature | Host | Purpose | Setting | Default |
|---|---|---|---|---|
| Update check | `github.com` and its download hosts (`*.githubusercontent.com`) | Reads the newest release's signed update list once a day, and downloads the new version after you click Update now. Sends nothing but the request, with the fixed name `dockmo-update-check`: no version, ID or computer details. | Asked on first run; Phones > Updates | Off until you say yes |
| Weather | `api.open-meteo.com` | Current weather and a 5-day forecast. Sends the latitude and longitude you typed in Settings > Everyday, nothing else. | Everyday > Weather | Off |
| Air quality | `air-quality-api.open-meteo.com` | Current air quality index and particles. Sends the same latitude and longitude as the weather. | Everyday > Air quality | Off |
| Internet radio | Only the station addresses you type | Your computer connects to each station you list and passes its audio to the phone, only while a phone is playing it. The phone never contacts the station. Nothing is sent but the request. `http://` stations are not encrypted. | Everyday > Internet radio | Off |
| Photo albums from links | Only the links you add. Google Photos links also load from `*.googleusercontent.com`, iCloud links from `*.icloud.com` and `*.icloud-content.com`, Drive links from `www.googleapis.com`, and web pages from wherever their pictures are | Your computer opens each link in an album and loads its pictures one at a time, only while a phone shows that album (or when you save it in settings). The phone never contacts the site. Pictures are kept in memory for up to 10 minutes, not saved. Your Google Drive API key, if you add one, goes only to Google. | Everyday > Load photos from links | Off |
| Headlines | `hn.algolia.com` | The Hacker News front page (titles and points). Sends nothing but the request. | Everyday > Headlines | Off |
| Exchange rates | `api.frankfurter.dev` | Rates for the currency codes you typed. Sends only those codes. | Everyday > Exchange rates | Off |
| Refresh AI limits with the tools' CLIs | Whatever `codex` and `agy` contact (OpenAI, Google). Dockmo itself connects to nothing | Runs `codex app-server` (rate-limit read) and `agy usage --json` with your own sign-in, no prompt sent, only while a usage widget is on screen, every 5 min by default | Settings > AI coding > Refresh limits through the CLIs | Off |

| Rule webhooks | Only the addresses you type into a rule | Calls the address when that rule runs, with the rule name, the app name or webhook text that triggered it, and the time. | Automation > Rules > Call a webhook | None set |

Rule webhooks are listed one by one under Automation > Outgoing connections.
Nothing is called unless you add a webhook to a rule. Redirects are not
followed.

The weather, headlines and rates rows are fetched by your computer, not by the phone, directly from the
service (no Dockmo server in between), only while a phone shows that widget,
and cached for 10 to 60 minutes. A failed request is retried after 5 minutes.
The service sees your computer's IP address like any website would.

## Everyday widgets

- **Notes, checklists, counters and focus history** are saved in
  `everyday.json` in Dockmo's data folder on your computer (readable only by
  you) so every paired phone sees the same ones. Phones can only write four
  kinds of keys there, with size limits.
- **Agenda** reads the `.ics` files in the folder you choose and sends the
  next 31 days of events (title, time, place) to paired phones. Nothing is
  uploaded. **Photo frame** sends pictures from the albums you set up to
  paired phones, one at a time. Phones see album names and picture numbers,
  never folder paths, file names or links. A web page you add can't make
  Dockmo open addresses on your home network, except on the same server.
- **Sun and moon** times and the moon phase are computed on the phone from the latitude and longitude typed into the widget.
- **Deskbot and Petdesk** can follow your computer's mouse and remind you to
  take breaks. While such a page is open on a phone, the helper sends that
  phone where the mouse is on the screen (never what is under it or what you
  click), how long you have been working, and how long the computer has been
  idle. This goes only to your paired phones, is kept in memory only, and is
  never saved. "Follow this computer's mouse" and "Remind me to take
  breaks" in the widget's settings turn each off, and the helper then stops
  sending it. To feel taps on
  the phone's case, the phone reads its motion sensor while the page is open;
  readings never leave the phone. That can be turned off too.
- **Prayer times, clocks, countdowns, time progress, timers, breathing and
  quotes** are computed on the phone. Prayer times use only the latitude and
  longitude you type into the widget; no location is looked up.

## Local network

- The helper listens on your local network (HTTPS, port 8765 by default) for
  your paired phones, and on 127.0.0.1 for the settings page.
- Paired devices are stored on your computer: name, browser user-agent, last
  address, last seen time and permissions. Device keys are stored only as
  hashes.

## AI coding tools

The AI coding widgets read local log files of Claude Code
(`~/.claude/projects`, or `CLAUDE_CONFIG_DIR`), Codex (`~/.codex/sessions`, or
`CODEX_HOME`) and OpenCode (`~/.local/share/opencode/storage/message`, or
`XDG_DATA_HOME`). They are read in place, only while a phone shows an AI
widget, and only if "Read local AI tool logs" is on (default on). Files older
than 7 days are skipped.

- Phones get summaries only: project folder name (never the full path), model,
  times and token counts. For waiting prompts they also get the command, file,
  URL or question text, clipped to 600 characters.
- Nothing is uploaded and no internet connection is made.

### Usage limits

- **Real numbers** come from the tools themselves, on this computer:
  - Claude Code and the Antigravity CLI pass your plan's limits (percent used,
    reset time) to their official status line command. If you press "Show real
    limits" in the AI coding tab, Dockmo's status line command reads them and
    then runs your own status line, if you had one. Only the percentages,
    window names and reset times are kept, in `ai-limits.json` in the Dockmo
    folder (owner-only), so the rings survive a restart.
  - Codex writes its own limit readings into its session logs.
- **Estimates**: without the status line, the Claude Code ring is estimated
  from local token counts and marked "est.".
- **CLI refresh (opt-in, off by default)**: Dockmo can run Codex's and
  Antigravity's own command line programs to read your limits even when you
  aren't using them. No prompt is sent and no tokens are used, but those
  programs contact their service with your sign-in. Dockmo never reads your
  sign-in. Claude Code can't do this without a model reply, so it isn't run.
- Not available: ChatGPT chat limits and Grok have no official way to read
  limits on your computer, so Dockmo doesn't show them. The Codex ring shows
  your ChatGPT plan's Codex limits.
## Integrations (v0.4)

All integrations are off by default, so the default list of outbound
connections is still **none**. You turn each one on in the PC page, in the
Integrations tab. The helper connects directly to the address you type. There
is no relay and no Dockmo server.

A service is contacted only while a phone shows a widget that needs it (live
MQTT and Bambu connections stay open about 30 seconds after a phone action),
and when you press "Test connection" on the PC page.

| Integration | What it contacts | When | Turned on by |
|---|---|---|---|
| Home Assistant | The address you enter (usually your LAN) | Every 5 s while watched | Integrations, Home Assistant |
| MQTT | The broker you enter | While watched, and 30 s after an action | Integrations, MQTT |
| OctoPrint, Klipper (Moonraker), Bambu Lab | The printer address you enter | Every 5 s while watched | Integrations, 3D printers |
| Jellyfin | The server you enter | Every 5 s while watched | Integrations, Jellyfin |
| Website status | Each URL you list (can be on the internet) | Every N seconds (default 60, min 10) while watched | Integrations, Website status |
| GitHub | api.github.com (internet) | Every 120 s while watched (900 s without a token) | Integrations, GitHub |
| Gitea / Forgejo | The server you enter | Every 60 s while watched | Integrations, Gitea |
| Docker / Podman | The local engine socket on this PC only | Every 3 s while watched | Integrations, Containers |
| Wake-on-LAN | UDP broadcast on your LAN (port 9 and 7) | Only when a phone taps the widget | Integrations, Wake-on-LAN |
| OSC | The one host:port you enter (UDP) | Only when a phone taps the widget | Integrations, OSC |

Only GitHub and website status can reach the internet by design. The others
are normally on your LAN or this PC, but they go wherever you point them.

Tokens, passwords, API keys and access codes are saved in `secrets.toml` in the
Dockmo data folder, not in `config.toml`. They are never sent to phones. See
SECURITY.md for how the file is protected.

Phones only get trimmed fields such as state, name, progress, temperatures and
titles.

## Browser features that may use the cloud

Some browser features quietly use online services, for example speech
recognition, which can send audio to Apple or Google. Dockmo will only use
such features when you turn them on, and will say so where you turn them on.

## OBS Studio

- Dockmo connects to OBS only at `ws://127.0.0.1:<port>` on this computer. It is off by default and is turned on in the PC settings.
- The OBS password is stored in the private config file. It is never sent to phones.

## Browser speech recognition (phone)

- This is an opt-in toggle on the dictation widget. When it is on, the phone's browser may send audio to Apple or Google.
- By default, dictation uses the phone keyboard's own mic button instead.
