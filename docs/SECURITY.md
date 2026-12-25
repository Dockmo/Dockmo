<picture>
  <source media="(prefers-color-scheme: dark)" srcset="../brand/mark-on-dark.svg">
  <img src="../brand/mark.svg" alt="Dockmo" width="56">
</picture>

# Dockmo security model

Dockmo lets a phone control your computer, so security is part of the core
design, not an add-on. This page explains what Dockmo protects against, how,
and what it can't do.

## Reporting a problem

Please report security issues privately through GitHub's "Report a
vulnerability" button on the repository (Security tab), not in a public issue.

## What runs where

- **LAN listener** (HTTPS, default port 8765): the phone panel, pairing API and
  the phone WebSocket.
- **Settings listener** (HTTP on 127.0.0.1 and ::1 only, random port): the PC
  settings page. It is never reachable from another device.

## Defences

| Threat | Defence |
|---|---|
| Devices outside your network | Connections are accepted only from loopback, private (RFC 1918), link-local and IPv6 local addresses. Everything else is dropped before TLS. VPN/CGNAT (100.64.0.0/10) and "Trust this network" (one specific non-private subnet) are separate, off-by-default switches on the PC. |
| Someone on your Wi-Fi pairing a phone | Pairing needs a one-time code (128-bit, 5 minutes, single use) that only appears on the PC screen, plus a 6-digit check code the user confirms on the PC. 5 tries per minute per address; 20 wrong codes cancel pairing until a new code is made. |
| Stolen or lost phone | Each phone has its own 256-bit key; the PC stores only its SHA-256. Removing a device in settings disconnects it at once. "Lock all phones" in the tray disconnects every phone. |
| A phone running something dangerous | Phones send action IDs only, never commands or scripts. Unknown IDs are refused. Risky abilities (commands, ending processes, power, keyboard/trackpad, dictation, layout editing) ask on the PC: allow once, always, or deny. Power actions also need a 1.5 s hold on the phone every time. |
| DNS rebinding | The Host header must be one of this computer's own names or addresses. |
| Cross-site requests (CSRF) | POST and WebSocket requests need a matching Origin header; cookies are SameSite=Strict. |
| Script injection (XSS) | Strict Content-Security-Policy: no inline scripts, no eval, `frame-ancestors 'none'`. All text is rendered as text. |
| Settings page from another site or device | Loopback only; opened from the tray with a one-time link (secret after `#`, single use, 10 minutes) that becomes an HttpOnly, SameSite=Strict session cookie. |
| Secrets leaking through links | Pairing and login secrets are after `#`, so browsers never send them to a server or in a Referer, and the pages remove them from the address bar right away. |
| Secrets on disk | The TLS key, config and device list are in the per-user config folder, owner-only (0600/0700) on macOS and Linux, and inside `%APPDATA%` (per-user) on Windows. |

## AI coding hooks

- **Hook endpoint.** `dockmo hook <tool>` sends the tool's event to the running
  helper at `/hook/v1` on 127.0.0.1 (the settings port). Each run has a random
  secret, read from the private file `hook.json` in the Dockmo data folder.
  Requests with an Origin header (browsers) or a wrong secret are refused.
  Starting Dockmo a second time uses the same secret at `/hook/v1/open` to ask
  the running copy to open its settings page. The reply never contains the
  login link.

## The settings address

The settings page is at `http://127.0.0.1:8766` (loopback only), so it can be
bookmarked. The address alone gives no access. Signed out, the page has one
button, which asks Dockmo to open your default browser with a one-time login
link. Whoever presses it gets nothing back, so a program that presses it only
makes a tab open on your own screen. Other sites are refused by the Origin check
and can't frame the page. On macOS and Linux, other accounts on the same
computer are refused too, because they could read the link from the process list.
- **Answering is a risky ability.** "Answer AI coding prompts" (`ai_answer`)
  asks on the PC the first time a phone answers: allow once, always allow, or
  deny. It can be set per device under Phones. An answer can let an AI agent
  run commands on your PC, so grant it only to phones you trust.
- **Fail safe.** If the helper is not running, no allowed phone is showing AI
  prompts, or nobody answers in time, the hook prints nothing and the tool
  shows its normal prompt on the PC.
- **Changes to tool config** are opt-in per tool, backed up to
  `<file>.dockmo-backup` first, and can be removed with the same button.
- "See AI coding sessions and usage" (`ai_sessions`) is a view ability and also
  covers seeing waiting prompts.

## Open on phone

The button shows the dock's address as a QR code. The code holds no pairing
secret, so a phone that isn't paired only gets the "not paired" page. If `adb`
is installed, pressing the button also runs it to open that address on Android
phones that have allowed this computer to debug them. Dockmo never downloads
adb, runs it only on that press, and only passes it one of its own addresses.
adb's own background server keeps running afterwards, as it does whenever adb
is used. Paired phones and other sites can't press the button.

## Integrations

Integrations (v0.4) are off by default. See PRIVACY.md for who they contact.

- **Secrets file.** Tokens, passwords, API keys and access codes live in
  `secrets.toml` in the Dockmo data folder, owner-only (mode 0600 on Unix, a
  per-user ACL under `%APPDATA%` on Windows). They are not in `config.toml`,
  are never sent to phones, and are write-only on the PC page (it only shows
  "saved").
- **Certificates.** TLS uses the bundled Mozilla roots. A self-signed server
  fails with the certificate's SHA-256. The PC page shows it and a "Trust this
  certificate" button pins exactly that certificate (`cert_sha256` in config).
  Bambu printers always need this.
- **Abilities.** `integrations` (see status) is granted on pairing.
  `smart_home` (control Home Assistant, MQTT, printers, Jellyfin, Wake-on-LAN,
  OSC) and `containers` (start, stop, restart) ask on the PC the first time.
- **What phones see.** Only trimmed fields: state, name, progress,
  temperatures, titles. Phones address widgets by page and widget ID. Entity
  IDs, MQTT topics and payloads, MAC addresses and OSC addresses stay in the
  PC's layout file and are never sent to phones.
- **Container actions** only accept container IDs from the latest list the
  helper made.
- **Cancelling a print** needs a hold-to-confirm every time.

## Automation and add-ons (v0.5)

- **Push API** (`/ext/v1/` on the settings port, 127.0.0.1 and ::1 only).
  Needs a token made on the settings page; only its SHA-256 is stored and it
  is shown once. Each token has scopes (values, notify, page, webhook) and its
  own value namespace. Requests with an Origin header are refused, so a web
  page in your browser can't use it even though it runs on this computer.
  Rate limited per token. Other devices can't reach it.
- **Rules** are set on the PC only. They can switch the phone's page or show
  a notification; they can't run commands. The active-app check reads only
  the program name, only while an app rule is on.
- **Add-ons never run on the PC.** They are static files shown on the phone
  in an iframe with `sandbox="allow-scripts"` (no access to the panel's
  cookies, storage, socket or page) and a CSP that allows only the add-on's
  own files and no network (`connect-src 'none'`, no outside images, fonts or
  scripts). The panel forwards only the add-on's own values and the display
  topics its manifest lists, and accepts only the events it lists. Button
  events reach the add-on's own PC program (one you start yourself) and need
  the "Send add-on button presses to this PC" permission, asked on first use.
- **Add-on files are readable by devices allowed on the LAN listener**
  without pairing (the sandbox can't send the pairing cookie). Don't put
  secrets in an add-on folder. Files must be inside the folder (symlinks out
  are refused), of a known type, and under 2 MB.
- Notification text is always shown as text, never HTML.
- **Outgoing webhooks** only go to URLs typed into rules on the PC, never
  to anything a phone or the push API supplies. No redirects, 10 s timeout,
  30 calls a minute per URL, no passwords in URLs.
- **Push from other devices** is off by default. When turned on, the same
  endpoints answer on the LAN listener (so the private-address filter, Host
  check and TLS apply), but only for tokens marked "Usable from other
  devices", 20 requests a second per device, never for add-on events, and
  never from browsers. Tokens travel inside TLS; pin the public key shown in
  settings (`curl --pinnedpubkey`) so a device can't be fooled by another
  certificate.

## Updates

An update replaces a program on your computer, so it has to prove itself.

- **Signed.** Each release has an update list with the version and the size and
  SHA-256 of every download, signed with a minisign (Ed25519) key. Dockmo only
  accepts lists signed by a key built into the version you already run. The
  private keys are not on GitHub, so someone who breaks into the GitHub
  account can't make Dockmo install anything.
- **Only newer versions.** The version is part of what is signed. An old
  release can't be passed off as new, and Dockmo never installs a lower one.
- **Your click.** Checking is off until you allow it. Installing always needs
  a click on the settings page, which only this computer can open. Phones and
  the push API can't start an update.
- **Checked in memory.** The download is checked before it is unpacked or
  written. Only the program and the license texts are taken from it.
- **Tried first.** The new program must report the right version before it
  replaces the old one. If it then doesn't start fully within 90 seconds,
  Dockmo puts back the old program and your settings and starts them.
- **No admin rights.** Dockmo only replaces its own file, as you. In a folder
  you can't write to, or when a package manager installed it, it only tells
  you about the new version.
- **Spare key.** Dockmo can trust more than one key, so a lost or stolen key
  can be replaced in a normal update signed with the other one.

What this can't do: a person who can block GitHub on your network can keep you
from hearing about an update. If a computer loses power in the instant the
files are swapped, or a new version breaks only after it has started, you may
need to rename `dockmo.old` back to `dockmo` or download a release by hand.

## Honest limitations

- **First connection on a hostile network.** A browser page can't see which
  certificate the user accepted. The check code proves the phone and PC are in
  the same pairing session, and the phone compares the PC's key fingerprint
  with the one in the QR code, but an attacker who actively intercepts the very
  first connection on your own Wi-Fi could still trick the phone into
  accepting a different certificate. The window is only the pairing moment on
  your network. If your browser shows certificate details, compare the
  SHA-256 shown on the settings page.
- **Self-signed certificate.** Each phone warns once. The certificate is
  re-issued with the same key when the computer's address changes, which may
  show the warning again.
- **Hold-to-confirm is a phone-side safeguard** against accidental taps; the
  real protection for risky actions is the per-device permission on the PC.
- **Anyone who can use your computer** can open the settings page. Dockmo does
  not protect against people or programs already on the PC.

- **Secrets are in a file, not the OS keychain.** The keychain was planned,
  but v0.4 uses the owner-only file to avoid native dependencies (Secret
  Service and dbus). Anyone or any program running as your user can read it.
- **The address you type is trusted.** The helper connects wherever you point
  an integration, including non-LAN hosts.
- **Website status and GitHub reach the internet.** Only when turned on and
  watched.
- **smart_home is broad.** A phone with `smart_home` granted can trigger any
  widget the layout exposes, for example any Home Assistant entity you added.


## Testing

`cargo test` runs unit tests for pairing, keys, permissions, rate limits and
the network policy, and integration tests that start a real helper and try
forbidden paths (wrong Host, missing Origin, revoked key, reused or wrong
codes, brute force, lock all). `web/e2e/e2e.mjs` drives the real UI in a browser.
