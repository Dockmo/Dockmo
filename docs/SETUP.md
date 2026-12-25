# Setting up Dockmo

## 1. Install and start Dockmo

**With one line** (nothing to unpack, and normally no "unknown app" warning):

- **Windows:** right-click the Start button, choose Terminal, paste this and
  press Enter:
  `irm https://raw.githubusercontent.com/Dockmo/Dockmo/main/install.ps1 | iex`
- **Mac and Linux:** open Terminal, paste this and press Enter:
  `curl -fsSL https://raw.githubusercontent.com/Dockmo/Dockmo/main/install.sh | sh`

The scripts download the newest release from GitHub, compare it with that
release's checksum list, and install it for your user. They need no admin
rights. You can read them first: [install.ps1](../install.ps1),
[install.sh](../install.sh).

**With a download:** unpack the file from the release page and open Dockmo
(`dockmo.exe` on Windows, the Dockmo app on a Mac, `dockmo` on Linux). On the
settings page, click **Install Dockmo**. After that you can delete the
download. You can also skip installing and run it from where it is.

Dockmo isn't signed by Microsoft or Apple, so the first start of a download
needs an extra step. Windows may say "Windows protected your PC": click More
info > Run anyway. macOS says "Dockmo Not Opened": click Done, open System
Settings > Privacy & Security, scroll down and click Open Anyway, then open it
again and confirm. A Windows 11 PC with Smart App Control on may refuse Dockmo
either way.

### Open Dockmo

- **Windows:** Start menu, type Dockmo.
- **Mac:** press Command and Space, type Dockmo.
- **Linux:** find Dockmo in the app menu.

The settings page opens in your browser. If Dockmo is already running, the
same click opens its settings. The tray or menu-bar icon has Open settings too.
On a computer without a desktop, run `dockmo --no-tray`; the terminal prints a
one-time settings link (valid for 10 minutes).

### Where the app goes

- Windows: `%LOCALAPPDATA%\Programs\Dockmo\dockmo.exe`
- Mac: `Applications/Dockmo.app` in your home folder. The program is
  `Contents/MacOS/dockmo` inside it. Dragging the app to the main Applications
  folder yourself works too.
- Linux: `~/.local/bin/dockmo`

The first time, the settings page shows **Let Dockmo do its job**: a list of
what your computer has to allow before everything works. Click **Allow
everything**, then answer the questions or flip the switches your computer
shows. No app can flip them for you. You can skip any of them.
Whatever is off stays listed under Phones > Permissions, with what doesn't work
because of it. The list shows the real state and updates by itself.

| | Windows | macOS | Linux |
|---|---|---|---|
| Phones can connect | Windows Firewall | Firewall, if it's on | Firewall, if you use one; Dockmo shows the command |
| Trackpad, keyboard, shortcuts | nothing to allow | Accessibility (also for YouTube play/pause) | nothing to allow; limited on Wayland |
| Spotify and Music titles | nothing to allow | Automation | nothing to allow |
| Ping, printers, Home Assistant | nothing to allow | Local Network (macOS 15 or newer) | nothing to allow |

Firewall: allow Dockmo on private networks when your OS asks. On macOS, allow
incoming connections for Dockmo.

If you closed the Windows Security question or clicked Cancel, Windows blocks
phones from reaching Dockmo. To fix it: open Windows Security > Firewall &
network protection > Allow an app through firewall > Change settings, find
dockmo, tick Private (not Public), and click OK. If dockmo isn't listed, click
Allow another app and pick dockmo.exe. If phones still can't connect, Windows
may have saved a Block rule: search for "Windows Defender Firewall with
Advanced Security", open Inbound Rules, and delete the rules for dockmo that
show a red Block sign. Dockmo asks again the next time it starts.

On Windows the Dockmo icon may start hidden under the ^ arrow next to the
clock. Drag it onto the taskbar to keep it in view.

Can't see the icon, or it is hidden behind the notch or other icons on a Mac?
Start Dockmo again the same way you started it the first time. The copy that is
already running opens its settings page in your browser. Or bookmark
`http://127.0.0.1:8766` on this computer: if the page says you're signed out,
click **Open settings** there. (If another program already uses port 8766,
Dockmo picks a different one for that run.)

Start at sign-in: in the settings page, Phones tab, tick "Start Dockmo when I
sign in to this computer". Dockmo then starts quietly in the tray or menu bar
each time you sign in. If you move the Dockmo file later, tick it again.

## 2. Pair a phone

Click **Pair a phone**, scan the QR code with the phone's camera, and accept
the security warning once:

- Chrome / Samsung Internet: Advanced > Proceed to … (unsafe)
- Safari: Show Details > visit this website > Visit Website
- Firefox: Advanced… > Accept the Risk and Continue
- Edge: Advanced > Continue to … (unsafe)

Newer Chrome versions may also ask whether the page may find and connect to
devices on your local network. Allow is fine; Dockmo works either way.

The warning appears because Dockmo makes its own certificate; nothing leaves
your network. It may appear again if the computer's address changes.

Check that the 6-digit code on the phone matches the one on the computer, then
click **Confirm** on the computer.

### Open it again later

On the computer, click **Open on phone** at the top of the settings page (or in
the tray or menu-bar menu), then scan the code. A phone that is already paired
opens the dock right away. Or add Dockmo to the phone's Home screen from the
browser menu and open it from there.

Browsers don't let a computer open a page on a phone over Wi-Fi. On Android the
button can open the dock without scanning when the phone is connected with USB
debugging and Google's `adb` tool (Android SDK Platform-Tools) is installed on
the computer. USB debugging gives that computer a lot of control over the
phone, so only allow computers you trust. If `adb` is in an unusual folder, set
`DOCKMO_ADB_PATH` to the file.
### An icon on the phone

Dockmo has no phone app to install: the dock is a page in the browser. For a
one-tap icon, open the dock on the phone and add it to the home screen:

- **Chrome on Android:** ⋮ > Add to Home screen (choose Create shortcut if it asks).
- **Samsung Internet:** ☰ > Add page to > Home screen.
- **Firefox on Android:** ⋮ > Add to Home screen.
- **iPhone and iPad:** Share > Add to Home Screen. Not tested yet: if the icon
  asks you to pair again, use a bookmark instead.

To remove it, hold the icon and delete it.

### "No address phones can reach"

Some routers hand out addresses that aren't private home-network addresses
(for example 11.x.x.x). Dockmo blocks those by default. If this is your own
Wi-Fi, turn on **Trust this network** under Network in settings. Only that
one subnet is allowed, and phones still need a pairing code.

If you connect through your own VPN (for example Tailscale), turn on
**Allow VPN addresses**.

## 3. Keep the dock awake

Tap **Start dock** on the phone. Dockmo then asks the browser to keep the
screen on, and falls back to a silent looping video where that isn't
supported. A web page can't wake a phone that has already gone to sleep, so:

- **Android:** keep the phone charging and turn on Settings > Developer
  options > Stay awake. Pin the screen with Settings > Security > App pinning (the name varies by
  brand), then open the dock in the browser and pin it.
- **iPhone / iPad:** set Settings > Display & Brightness > Auto-Lock to Never
  while docked, or use Guided Access (Settings > Accessibility > Guided
  Access): turn it on, open the dock, triple-click the side or Home button
  and tap Start. (iPhone behaviour is not tested yet.)

### Screen orientation

Phones show the dock in **landscape** by default. To change this for one
phone, open **Phones** in settings and set its **Screen** option to
Portrait or Auto (Auto follows how you hold the phone).

- **Android (Chrome, Samsung Internet):** after you tap Start dock, the
  screen locks to the chosen orientation while the dock is full screen.
  If you switch apps and come back, tap **Full screen** in the corner of the dock.
- **iPhone/iPad and Firefox:** web pages aren't allowed to lock the screen,
  so if you hold the phone the other way, Dockmo turns the dock on screen
  instead. Turn on the phone's own rotation lock to stop it switching back and
  forth.

## 4. Arrange the dock

Open the **Layout** tab in settings. Widgets come in two kinds: **Live
widgets** show or control things on the computer, and **Pocket widgets**
(clocks, timers, text) run on the phone by themselves. Start from a template (Home, System,
Shortcuts, Music, Nightstand) or add pages and widgets yourself: click an empty
slot to add a widget, drag it to move, drag its corner to resize, and edit it
in the panel on the right. Changes save on their own and show on paired phones
right away. Swipe sideways on the phone to change pages.

Shortcuts run on the computer, never on the phone. A shortcut can open a
website or app, press a key combo, type text, control media or volume, or run
a macro (a list of steps with short delays). The phone only sends which
button was pressed. Key combos need extra permission on some systems:

- **macOS:** System Settings > Privacy & Security > Accessibility, turn on
  Dockmo. Play/pause for YouTube and other browser media needs this too.
- **Linux (Wayland):** some desktops block simulated key presses.

The **Look and feel** tab sets the theme, accent color, larger text, high
contrast, night dimming (with times), returning to the first page after a
while, and a slight pixel shift to protect OLED screens.

**Make your own theme** (same tab) starts from a copy of the style you use now.
Pick colors, a font, round or square corners, a backdrop (plain, glow, dots or
your own picture) and a falling effect. If a color would make text hard to read,
Dockmo shifts it a little and says so. **Save as a file** gives you a file to
share; others add it with **Open a theme file**. The file holds the theme's
picture too, so check it before you share it. The falling effects work with the
built-in styles as well, stand still when the phone is set to reduce motion, and
are off with high contrast. They redraw all the time, so pick **None** if the
phone runs on battery.

The **Control** template adds a mixer (per-app volume on Windows and Linux),
microphone mute and hold-to-talk, output and input device switching with an
emergency mute, and a process list. On Linux these need `pactl` (and `parec`
for the level meter); on macOS only master volume, devices and the mic are
available. Ending a process asks on the phone first, then on the computer.

Risky actions (running commands, ending processes, power) ask for your OK on the computer first,
and power buttons must be held for 1.5 seconds.

### AI coding widgets

Usage limit widgets:
- **AI usage limits (all tools)** shows every tool that has limits right now and
  hides the rest, so it fits any mix of subscriptions. You can also pick tools.
- **AI usage (one tool)** shows one tool.
- Sizes (automatic from the widget's size, or chosen): small is one ring with
  the 5-hour window on the top half and the weekly window on the bottom half;
  medium is two rings; large is bars with reset times and a forecast.
- For real Claude Code and Antigravity numbers, press "Show real limits" in
  the AI coding tab. Rings marked "est." are estimates.

1. In the **Layout** tab, add the "AI coding" template page, or add the
   widgets "AI coding sessions", "AI usage ring" and "AI prompts" yourself.
   This shows sessions and usage from the tools' local logs. Nothing leaves
   your network.
2. Optional, to answer prompts from the phone: open the **AI coding** tab and
   press "Let phones answer prompts" for each tool. Then restart that tool's
   session so it loads the hook.
3. The first time a phone answers, approve it on the computer.

If a prompt is not answered in time (default 90 seconds), the tool asks on the
computer as usual. To add the hook by hand for Claude Code, put this in
`~/.claude/settings.json`:

```json
{"hooks":{"PermissionRequest":[{"matcher":"","hooks":[{"type":"command","command":"\"/path/to/dockmo\" hook claude","timeout":105}]}]}}
```

## 5. Desk View (no phone needed)

Desk View shows the same dock on a computer screen.

- **On this computer:** choose **Open Desk View** in the tray menu or at the
  top of the settings page. It opens in a browser window, with no pairing.
  It appears under Phones as "This PC (Desk View)", and you can remove it
  there like any phone.
- **On another computer:** pair that computer's browser like a phone (open the
  pairing link or scan the QR code with it). It shows your layouts and
  updates live.

## Updates

The first time, the settings page asks if Dockmo may look for new versions on
GitHub once a day. If you say yes, a new version shows up on the settings page,
in the tray or menu-bar menu, and once on connected phones. Click Update now
and Dockmo does the rest: it downloads the new version, checks that it is
genuine, installs it and restarts. Settings, layouts and paired phones stay.
If the new version doesn't start, Dockmo goes back to the old one by itself.

You can change your answer or press Check now under Phones > Updates.

- On macOS, allow Dockmo again after an update under System Settings > Privacy
  & Security > Accessibility (for the trackpad, keyboard and play/pause).
  macOS treats the new version as a different app, so if Dockmo is already on
  in that list, turn it off and on.
- If you installed Dockmo with Homebrew, Scoop or winget, update it there.
- If Dockmo is in a folder only an administrator can change, it tells you
  about new versions but can't install them.

## Files

Settings, the TLS key, and paired devices are stored in:

- Windows: `%APPDATA%\dockmo`
- macOS: `~/Library/Application Support/dockmo`
- Linux: `~/.config/dockmo`

Set `DOCKMO_HOME` to use another folder. Deleting the folder resets Dockmo
(all phones must pair again).

## Uninstall

**Settings > Phones > Remove Dockmo.** Dockmo quits, stops starting at
sign-in, takes itself out of any AI tools you connected, and removes its app
and menu entry. Your settings stay unless you tick the box to delete them too
(layouts, paired phones, saved passwords and add-ons; this can't be undone).

Other ways to the same thing:

- **Windows:** Settings > Apps > Installed apps > Dockmo > Uninstall.
- **Linux:** right-click Dockmo in the app menu > Uninstall Dockmo.
- **Any terminal:** `dockmo --uninstall`, or `dockmo --uninstall
  --delete-settings`. If `dockmo` isn't found, use the full path from
  [Where the app goes](#where-the-app-goes).

Never installed it, only unpacked it? The same button works, and then tells
you which program file is left for you to delete.

What Dockmo can't remove itself:

- **Phone:** hold the Dockmo icon and delete it, or delete the bookmark. To
  clear the rest, delete the site's data in the browser's settings.
- **Windows:** the entry in Windows Security > Firewall & network protection >
  Allow an app through firewall. It does nothing without Dockmo.
- **Mac:** if you use the Mac's firewall, the entry under System Settings >
  Network > Firewall > Options.
- **Linux:** a port you opened for Dockmo in your firewall.

Already deleted Dockmo by hand? The start-up entry is harmless, but you can
remove it: `~/Library/LaunchAgents/io.github.dockmo.plist` (Mac),
`~/.config/autostart/dockmo.desktop` (Linux), or Dockmo under Task Manager >
Startup apps (Windows). Settings are in the folders under [Files](#files).

## Trackpad, keyboard and dictation

- First use asks for approval on the PC. "Allow once" lasts until the phone disconnects.
- macOS: give Dockmo Accessibility permission in System Settings → Privacy & Security → Accessibility.
- Linux Wayland: input only reaches X11/XWayland apps. Use an X11 session for full control.

## OBS

- In OBS, open Tools → WebSocket Server Settings and turn on the server.
- In the Dockmo PC settings (Phones tab, OBS Studio), turn OBS on and enter the port and password.
- Dockmo only connects to OBS on this computer (127.0.0.1), and only while a phone shows an OBS widget.
- Going live or ending a stream needs a 1.5 s hold.

## Integrations

Everything is off by default. Open the PC page, go to the Integrations tab,
turn on a service, fill in the fields and press "Test connection". Secrets are
saved on the PC and shown only as "saved" afterwards.

If a server uses a self-signed certificate, the test fails and shows the
certificate's SHA-256. Check it, then press "Trust this certificate". Bambu
printers always need this.

Then add widgets in the layout editor. Each widget needs the right ID:

- **Home Assistant**: in HA, open your profile and create a long-lived access
  token. Enter the URL (for example `http://homeassistant.local:8123`) and the
  token. For an `ha_entity` widget, enter the entity ID, such as `light.desk`.
- **MQTT**: enter broker host and port, and user and password if needed. TLS is
  optional. For an `mqtt` widget, enter the topics and payloads.
- **OctoPrint**: create an API key in OctoPrint settings. Enter URL and key.
- **Klipper**: enter the Moonraker URL. An API key is optional.
- **Bambu Lab**: turn on LAN mode on the printer. Enter its IP, serial number
  and access code (port 8883, user bblp), then trust its certificate.
- **Jellyfin**: create an API key in the Jellyfin dashboard. Enter URL and key.
- **Website status**: list the URLs and the check interval (default 60 s,
  minimum 10 s).
- **GitHub**: a token is optional. Without one, only public repos work and it
  updates every 15 minutes. List the repos for the `github` widget.
- **Gitea / Forgejo**: create a token in your account settings. Enter your
  server URL.
- **Docker / Podman**: no setup, Dockmo uses the local socket. On Linux, add
  your user to the `docker` group, or use the rootless Podman socket
  (`systemctl --user enable --now podman.socket`).
- **Wake-on-LAN**: enter the MAC address in the `wol` widget. The default
  broadcast is 255.255.255.255. Set your subnet's broadcast address if needed.
- **OSC**: enter the host and port, then the OSC address and values in the
  `osc` widget.

In the layout editor, widgets show a Short ID. Phones use it, not the entity ID
or topic. MIDI is not included in v0.4.
