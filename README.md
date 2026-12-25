<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brand/wordmark-on-dark.svg">
  <img src="brand/wordmark.svg" alt="Dockmo" width="320">
</picture>

### Turn the phone in your drawer into a control deck for your computer.

Launch apps, mute your mic, watch your CPU, skip the song, run your stream.<br>
One tap, on a screen you already own. Free, open source and offline.

[Download](https://github.com/Dockmo/Dockmo/releases/latest) · [Install](#install) · [Features](#what-you-can-do-with-it) · [Privacy](#private-by-design) · [FAQ](#faq) · [Docs](#documentation)

<img src="docs/images/dock.png" alt="A phone in landscape showing a Dockmo page with a clock, CPU and memory gauges, now playing, shortcuts and volume" width="800">

</div>

## Why Dockmo

- **No hardware to buy.** Use an old phone, a spare tablet, or the phone you already have.
- **Nothing to install on the phone.** Scan a QR code and the dock opens in the browser.
- **Stays on your network by default.** No account, no cloud, no ads, no telemetry. It works with the internet unplugged.
- **Yours to arrange.** Over 60 widgets, 14 ready-made setups and a drag-and-drop editor.
- **Free, all of it.** No paid tier and no locked features. MIT or Apache-2.0.

> [!NOTE]
> Dockmo is in early development. It has been used on a real Mac with an
> Android phone. It also runs on Windows, but pairing a phone there and using
> an iPhone still need testers. See [what has been tested](#what-has-been-tested).

## What you can do with it

<img src="docs/images/pages.png" alt="Two Dockmo pages: OBS controls with an app mixer, and AI coding sessions with a prompt waiting for an answer">

| | |
|---|---|
| **Shortcuts** | Open apps and websites, press key combos, type text, or chain steps into a macro |
| **System stats** | CPU, memory, GPU, disks, network, ping and running processes |
| **Sound** | Now playing, volume, microphone mute, hold-to-talk, output switching, and a per-app mixer (Windows and Linux) |
| **Input** | Use the phone as a trackpad, keyboard, number pad or dictation pad |
| **Streaming** | OBS scenes, recording, streaming and virtual camera. Going live needs a hold, so a stray tap can't do it |
| **AI coding** | See Claude Code, Codex and OpenCode sessions and usage limits, and answer supported permission prompts from the phone |
| **Smart home and servers** | Home Assistant, MQTT, 3D printers, Jellyfin, Docker and Podman, GitHub, Gitea, Wake-on-LAN |
| **Everyday** | Clocks, timers, Pomodoro, notes, checklists, calendar files, photo slideshows with frames, and optional weather and news |

**Start from a setup made for you.** Pick one for developers, streamers, gamers,
designers, video editors, music producers, students, writers, presenters and
more, or begin with a blank page.

**Make it yours.** Drag widgets into place, resize them, and see the change on
your phone right away.

<img src="docs/images/editor.png" alt="The layout editor in the browser, with a page grid and settings for the selected clock widget">

**Pick a look.** Haze, Instrument, Sunday, Christmas (with falling snow) or
Classic, each in dark, black and light. Or make your own theme: colors, font,
corners, a picture behind your widgets, and snow, leaves, petals, rain or stars.

<img src="docs/images/styles.png" alt="The same page in the Haze, Instrument and Sunday styles">

**No phone nearby?** Desk View shows the same dock in a window on your computer,
or in the browser of another one.

**Build on it.** Any script can send values and notifications to the dock through
a small local API, and add-ons can bring their own widgets. See the
[add-on guide](docs/ADDONS.md).

## Install

**The quick way** is one line, with nothing to unpack:

| Your computer | Open | Paste this and press Enter |
|---|---|---|
| Windows | Terminal (right-click Start) | `irm https://raw.githubusercontent.com/Dockmo/Dockmo/main/install.ps1 \| iex` |
| Mac or Linux | Terminal | `curl -fsSL https://raw.githubusercontent.com/Dockmo/Dockmo/main/install.sh \| sh` |

It installs Dockmo for your user, without admin rights. After that, open it
from the Start menu, Spotlight or your app menu. To remove it, click
**Remove Dockmo** in its settings. You can read the scripts first:
[install.ps1](install.ps1), [install.sh](install.sh).

**Or download it.** **[Download the latest release](https://github.com/Dockmo/Dockmo/releases/latest)**
and pick the file for your computer:

| Your computer | File ending in |
|---|---|
| Windows (most PCs) | `windows-x64.zip` |
| Windows on ARM | `windows-arm64.zip` |
| Mac with Apple silicon (M1 or newer) | `macos-arm64.tar.gz` |
| Mac with an Intel chip | `macos-x64.tar.gz` |
| Linux PC | `linux-x64.tar.gz` |
| Linux on 64-bit ARM | `linux-arm64.tar.gz` |

Unpack it and open Dockmo (`dockmo.exe` on Windows, the Dockmo app on a Mac,
`dockmo` on Linux). Then click **Install Dockmo** in its settings, or keep
running it from that folder.

**Your computer will warn you the first time you open a download**, because it isn't code-signed yet:

- **Windows:** if you see "Windows protected your PC", click **More info**, then **Run anyway**.
- **macOS:** if you see "Dockmo Not Opened", click **Done**. Then open System Settings > Privacy & Security, scroll down and click **Open Anyway**.
- **Linux:** the download needs GTK 3, which most desktops already have. The tray icon also needs `libayatana-appindicator3-1` (the Debian and Ubuntu package name).

If your firewall asks, allow Dockmo on private networks so your phone can reach it.
To check a download, compare it with `SHA256SUMS` on the release page.

<details>
<summary><b>Build from source</b></summary>

You need [Rust](https://rustup.rs) and [Node.js](https://nodejs.org) 22.6 or newer.

On Debian or Ubuntu, install these first:

```sh
sudo apt install build-essential libgtk-3-dev libayatana-appindicator3-dev libxdo-dev
```

Then, on any system:

```sh
git clone https://github.com/Dockmo/Dockmo.git
cd Dockmo/web
npm ci
npm run build
cd ..
cargo run --release -p dockmo
```

For a computer without a desktop, leave out the tray icon:

```sh
cargo run --release -p dockmo --no-default-features -- --no-tray
```

</details>

## Connect your phone

1. Start Dockmo. Its icon appears in the tray or menu bar and the settings page opens in your browser. Can't find the icon later? Start Dockmo again, or bookmark `http://127.0.0.1:8766`.
2. Click **Pair a phone** and scan the QR code. The phone must be on the same network.
3. Your phone's browser warns about the certificate. This is expected, because Dockmo makes its own. Continue past it.
4. Check that both screens show the same 6-digit code and confirm on the computer.
5. Tap **Start dock** and put the phone on its stand.

Stuck? The [setup guide](docs/SETUP.md) covers firewalls, permissions and keeping the screen awake.

## Private by design

A device that can control your computer has to earn that trust.

- **Your network only.** Connections from outside private networks are refused by default, and phone traffic is encrypted.
- **No outbound connections by default.** Weather, GitHub and other online widgets stay off until you turn them on.
- **Every phone is approved by you** and can be removed at any time. **Lock all phones** disconnects them all at once.
- **Phones send button presses, not commands.** What a button does is set on the computer.
- **Risky actions ask first.** Running commands, power, keyboard control and ending processes need your OK on the computer.

Read the [security model](docs/SECURITY.md), including its known limits, and the
[privacy page](docs/PRIVACY.md), which lists every connection Dockmo can make.

## What has been tested

| | Status |
|---|---|
| **macOS** | Used on a real Apple silicon Mac, with an Android phone paired. The Intel build has only run under Rosetta. No per-app mixer. Now playing shows titles from Spotify and Music, not from browsers |
| **Linux** | Automated tests on every change, not yet used day to day on a real desktop. On Wayland, trackpad and keyboard control only reach X11 apps |
| **Windows** | Starts on a real x64 PC, with settings, widgets and the tray icon working. Pairing a phone hasn't been tried yet. The ARM build has never been run |
| **Android 8 or newer** | Used on a real phone in Chrome |
| **iPhone and iPad, iOS 15 or newer** | Tried in the iPhone Simulator only |
| **OBS, smart home and server widgets** | Tested against simulated services or test data, not yet the real ones |

Tried it on something else? [Tell us how it went](https://github.com/Dockmo/Dockmo/issues). It helps a lot.

## FAQ

**Is it really free?** Yes. It's a hobby project with no paid version.

**How do I update?** Dockmo can check for new versions once a day if you allow
it. When there is one, click Update now on the settings page and it does the
rest. Updates are signed, and it goes back to the old version if the new one
doesn't start. Version 0.1.0 can't do this yet, so download the next one by hand.

**How do I uninstall it?** Click **Remove Dockmo** under Phones in its settings.
On Windows you can also use Settings > Apps > Installed apps. The
[setup guide](docs/SETUP.md#uninstall) has the details.

**Does it work without internet?** Yes. The phone and computer only need to be on the same network.

**Why does my phone say the connection isn't private?** Browsers only trust
certificates issued for public websites. Dockmo runs on your own network, so it
makes its own. The connection is still encrypted, and you compare a code on both screens when pairing.

**Can I use more than one phone?** Yes. Each one is paired and given permissions separately.

**Can I use it away from home?** Not over the open internet, on purpose. If you
have your own VPN, you can allow its addresses in settings.

**Does it start with my computer?** Only if you want it to. Tick **Start Dockmo when I sign in to this computer** on the Phones tab in settings.

## Documentation

- [Setup and troubleshooting](docs/SETUP.md)
- [Security model](docs/SECURITY.md)
- [Privacy](docs/PRIVACY.md)
- [Add-ons and push API](docs/ADDONS.md)
- [Contributing](CONTRIBUTING.md)

## Contributing

Bug reports, ideas and code are welcome, and so are test reports from Windows,
Linux and iPhone. Start with [CONTRIBUTING.md](CONTRIBUTING.md). To run the tests:

```sh
cargo test
cd web && npm test
```

If Dockmo earns a place on your desk, a star helps other people find it.

## License

[MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), whichever you prefer.
