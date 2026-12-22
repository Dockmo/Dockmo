<picture>
  <source media="(prefers-color-scheme: dark)" srcset="brand/wordmark-on-dark.svg">
  <img src="brand/wordmark.svg" alt="Dockmo" width="300">
</picture>

# Dockmo

Turn any phone or tablet into a touch dock and control panel for your computer.

A small helper app runs on your computer (Windows, macOS, Linux) and serves the
dock page over HTTPS on your local network. The phone only needs its browser.
No accounts, no cloud, no ads, no telemetry, and no internet connection needed.

> **Status: early development (pre-release).** Pairing, security, the layout
> editor, Live and Pocket widgets, media, audio, input, OBS and AI coding
> widgets are in. Not yet tested on real Windows/macOS machines or iPhones.

- **Live widgets** show or control things on your computer: stats, media,
  volume, shortcuts, trackpad, OBS, AI coding sessions.
- **Pocket widgets** run on the phone by themselves: clocks, timers, notes.
- **Desk View** shows the same dock on a computer screen, either in a window on
  this computer or on another computer's browser, with no phone needed.

## How it works

1. Start Dockmo on your computer. A tray / menu-bar icon appears and the
   settings page opens in your browser (this computer only).
2. Click **Pair a phone** and scan the QR code with your phone.
3. The phone warns once that the connection isn't private (Dockmo makes its
   own certificate). Continue, then check that both screens show the same
   6-digit code and confirm on the computer.
4. Tap **Start dock**. The page keeps the screen on while it's open.

Each phone gets its own key, which you can remove at any time. Phones only send
action names; what each action does is set on the computer. Risky actions
(commands, power, keyboard...) ask for your approval on the computer first.

## Build from source

Needs Rust (version pinned in `rust-toolchain.toml`) and Node.js 22+.
On Linux also: `libgtk-3-dev libayatana-appindicator3-dev libxdo-dev`.

```sh
cd web && npm ci && npm run build && cd ..
cargo run -p dockmo            # with tray icon
cargo run -p dockmo --no-default-features -- --no-tray   # headless
```

Tests: `cargo test` and `cd web && npm test`.

## Docs

- [Setup and troubleshooting](docs/SETUP.md)
- [Security model](docs/SECURITY.md)
- [Privacy](docs/PRIVACY.md)
- [Contributing](CONTRIBUTING.md)

## License

Dual-licensed under [MIT](LICENSE-MIT) or [Apache-2.0](LICENSE-APACHE), at your option.
