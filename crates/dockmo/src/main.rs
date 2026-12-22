//! Dockmo helper: starts the LAN panel server and the localhost settings
//! page, shows a tray / menu-bar icon, and opens settings in the browser.

#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod hook;
#[cfg(feature = "tray")]
mod tray;

use dockmo_server::state::Shared;
use std::time::Duration;

struct Args {
    no_tray: bool,
    no_open: bool,
    port: Option<u16>,
}

const HELP: &str = "\
Dockmo helper: turns a phone or tablet into a touch dock for this computer.

Usage: dockmo [options]
       dockmo hook <claude|codex|cursor>   (run by AI tools; reads stdin)
       dockmo statusline <claude|antigravity>   (status line; reads stdin)
  --port <n>     LAN port for phones (default 8765, or config.toml)
  --no-tray      run without the tray / menu-bar icon
  --no-open      don't open the settings page on start
  --version      print the version
  --help         this text

Settings, keys and paired devices live in the per-user config folder
(override with DOCKMO_HOME). Logs: set RUST_LOG=debug for more detail.";

fn parse_args() -> Args {
    let mut a = Args {
        no_tray: false,
        no_open: false,
        port: None,
    };
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--no-tray" => a.no_tray = true,
            "--no-open" => a.no_open = true,
            "--port" => {
                a.port = it.next().and_then(|p| p.parse().ok());
                if a.port.is_none() {
                    eprintln!("--port needs a number");
                    std::process::exit(2);
                }
            }
            "--version" | "-V" => {
                println!("dockmo {}", env!("CARGO_PKG_VERSION"));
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
    println!("Dockmo {} on {}", env!("CARGO_PKG_VERSION"), st.pc_name);
    if urls.is_empty() {
        println!("No private network address found. If your Wi-Fi uses other addresses, open settings and turn on \"Trust this network\".");
    } else {
        println!("Phones connect at: {}", urls.join("  "));
    }
    println!("Certificate SHA-256: {fp}");
    println!("Settings (this computer only): {}", st.admin_link());
    println!("Pair a phone from the settings page.");
}

fn main() {
    {
        let mut a = std::env::args().skip(1);
        match a.next().as_deref() {
            Some("hook") => hook::run(&a.next().unwrap_or_default()),
            Some("statusline") => hook::statusline(&a.next().unwrap_or_default()),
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
    let running = match rt.block_on(dockmo_server::start(dockmo_server::Options {
        port: args.port,
        ..Default::default()
    })) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("Dockmo could not start: {e}");
            std::process::exit(1);
        }
    };
    let st = running.state.clone();
    print_banner(&st);
    if !args.no_open && st.lock().config.open_admin_on_start {
        open_url(&st.admin_link());
    }

    #[cfg(feature = "tray")]
    if !args.no_tray && tray::available() {
        // The tray needs the main thread; the servers keep running on `rt`.
        tray::run(st, rt);
    }

    rt.block_on(async {
        let _ = tokio::signal::ctrl_c().await;
    });
    shutdown(&st);
}

/// Tells phones the PC is going away, then gives the sockets a moment.
pub fn shutdown(st: &Shared) {
    tracing::info!("quitting");
    dockmo_server::announce_sleep(st);
    std::thread::sleep(Duration::from_millis(300));
    std::process::exit(0);
}
