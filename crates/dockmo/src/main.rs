//! Dockmo helper: starts the LAN panel server and the localhost settings
//! page, shows a tray / menu-bar icon, and opens settings in the browser.
//! Starting it again while it runs opens the settings page of the running one.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod hook;
mod setup;
#[cfg(feature = "tray")]
mod tray;

use dockmo_server::setup::AFTER_INSTALL_ARG;
use dockmo_server::state::Shared;
use dockmo_server::update::{self, install};
use std::time::Duration;

struct Args {
    no_tray: bool,
    no_open: bool,
    port: Option<u16>,
    after_install: bool,
}

/// The options this run was started with, for a copy that takes over.
pub fn own_args() -> Vec<String> {
    std::env::args()
        .skip(1)
        .filter(|a| a != AFTER_INSTALL_ARG)
        .collect()
}

const HELP: &str = "\
Dockmo helper: turns a phone or tablet into a touch dock for this computer.

Usage: dockmo [options]
       dockmo hook <claude|codex|cursor>   (run by AI tools; reads stdin)
       dockmo statusline <claude|antigravity>   (status line; reads stdin)
  --port <n>     LAN port for phones (default 8765, or config.toml)
  --no-tray      run without the tray / menu-bar icon
  --no-open      don't open the settings page on start
  --install      add Dockmo to your apps and start it from there
  --uninstall    remove Dockmo; keeps your settings, unless you add
                 --delete-settings
  --version      print the version
  --help         this text

Starting Dockmo while it is already running opens its settings page, which
helps when the tray or menu-bar icon is hidden.

Settings, keys and paired devices live in the per-user config folder
(override with DOCKMO_HOME). Logs: set RUST_LOG=debug for more detail.";

fn parse_args() -> Args {
    let mut a = Args {
        no_tray: false,
        no_open: false,
        port: None,
        after_install: false,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--no-tray" => a.no_tray = true,
            "--no-open" => a.no_open = true,
            AFTER_INSTALL_ARG => a.after_install = true,
            "--port" => {
                a.port = it.next().and_then(|p| p.parse().ok());
                if a.port.is_none() {
                    eprintln!("--port needs a number");
                    std::process::exit(2);
                }
            }
            "--version" | "-V" => {
                println!("dockmo {}", update::version());
                std::process::exit(0);
            }
            "--help" | "-h" => {
                println!("{HELP}");
                std::process::exit(0);
            }
            other => {
                eprintln!("unknown option {other}\n\n{HELP}");
                std::process::exit(2);
            }
        }
    }
    a
}

/// Opens a URL in the default browser.
pub fn open_url(url: &str) {
    let r = if cfg!(target_os = "macos") {
        std::process::Command::new("open").arg(url).spawn()
    } else if cfg!(windows) {
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .spawn()
    } else {
        std::process::Command::new("xdg-open").arg(url).spawn()
    };
    if let Err(e) = r {
        tracing::warn!("could not open the browser ({e}); open this link yourself: {url}");
    }
}

fn print_banner(st: &Shared) {
    let (urls, fp) = {
        let net = st.net.read().unwrap_or_else(|e| e.into_inner());
        let port = *st.lan_port.read().unwrap_or_else(|e| e.into_inner());
        let urls: Vec<String> = net
            .advertised
            .iter()
            .map(|ip| format!("https://{ip}:{port}"))
            .collect();
        (urls, dockmo_server::cert::colon_hex(&net.cert_sha256))
    };
    println!("Dockmo {} on {}", update::version(), st.pc_name);
    if urls.is_empty() {
        println!("No private network address found. If your Wi-Fi uses other addresses, open settings and turn on \"Trust this network\".");
    } else {
        println!("Phones connect at: {}", urls.join("  "));
    }
    println!("Certificate SHA-256: {fp}");
    println!("Settings (this computer only): {}", st.admin_link());
    println!("Pair a phone from the settings page.");
}

/// If Dockmo already runs for this user, opens its settings page (unless
/// `--no-open`, as at sign-in) and ends this second start.
fn hand_over_if_running(args: &Args) {
    if args.no_open {
        return;
    }
    if hook::open_running() {
        println!("Dockmo is already running. Opening its settings page in your browser.");
        std::process::exit(0);
    }
}

/// Tests can't see the browser tab, so they get the settings link in a file.
#[cfg(feature = "update-test")]
fn test_link(st: &Shared) -> bool {
    std::env::var_os("DOCKMO_TEST_LINK_FILE")
        .is_some_and(|p| std::fs::write(p, st.admin_link()).is_ok())
}

fn main() {
    {
        let mut a = std::env::args().skip(1);
        match a.next().as_deref() {
            Some("hook") => hook::run(&a.next().unwrap_or_default()),
            Some("statusline") => hook::statusline(&a.next().unwrap_or_default()),
            Some(install::WATCH_ARG) => install::watch(std::env::args_os().skip(2).collect()),
            Some("--install") => setup::install(a.collect()),
            Some("--uninstall") => setup::uninstall(a.collect()),
            _ => {}
        }
    }
    let args = parse_args();
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,hyper=warn,tungstenite=warn".into()),
        )
        .init();

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .expect("tokio runtime");
    #[cfg(feature = "update-test")]
    if std::env::var("DOCKMO_TEST_FAIL_START").as_deref() == Ok(update::version()) {
        std::process::exit(1);
    }
    // Right after an update or install the old copy may still hold the port.
    let after_update = args.after_install || std::env::var_os(install::AFTER_UPDATE_ENV).is_some();
    std::env::remove_var(install::AFTER_UPDATE_ENV);
    if !after_update {
        hand_over_if_running(&args);
    }
    let mut tries = if after_update { 20 } else { 0 };
    let running = loop {
        match rt.block_on(dockmo_server::start(dockmo_server::Options {
            port: args.port,
            ..Default::default()
        })) {
            Ok(r) => break r,
            Err(_) if tries > 0 => {
                tries -= 1;
                std::thread::sleep(Duration::from_millis(500));
            }
            Err(e) => {
                // Two starts at the same moment: the other one won.
                hand_over_if_running(&args);
                eprintln!("Dockmo could not start: {e}");
                std::process::exit(1);
            }
        }
    };
    let st = running.state.clone();
    print_banner(&st);
    if args.after_install {
        dockmo_server::setup::after_install(&st);
    }
    #[cfg(feature = "update-test")]
    let after_update = !test_link(&st) && after_update;
    if after_update {
        // The settings page that started this can't follow to the new
        // run (new port, new login), so open a fresh one with the outcome.
        open_url(&st.admin_link());
    } else if !args.no_open && st.lock().config.open_admin_on_start {
        open_url(&st.admin_link());
    }

    // Dockmo was started again: show the settings page of this run.
    let asked = st.clone();
    rt.spawn(async move {
        loop {
            asked.open_settings.notified().await;
            #[cfg(feature = "update-test")]
            if test_link(&asked) {
                continue;
            }
            open_url(&asked.admin_link());
        }
    });

    #[cfg(feature = "tray")]
    if !args.no_tray && tray::available() {
        // The tray needs the main thread; the servers keep running on `rt`.
        tray::run(st, rt);
    }

    loop {
        let quit = rt.block_on(async {
            tokio::select! {
                _ = tokio::signal::ctrl_c() => true,
                _ = st.update.restart_ready.notified() => false,
                _ = st.setup.leave_ready.notified() => false,
            }
        });
        if quit {
            break;
        }
        if let Some(l) = st.setup.take_leave() {
            dockmo_server::setup::finish(&st, l, &own_args());
        }
        if st.update.take_restart() {
            update::finish_restart(&st);
        }
    }
    shutdown(&st);
}

/// Tells phones the PC is going away, then gives the sockets a moment.
pub fn shutdown(st: &Shared) {
    tracing::info!("quitting");
    dockmo_server::announce_sleep(st);
    std::thread::sleep(Duration::from_millis(300));
    std::process::exit(0);
}
