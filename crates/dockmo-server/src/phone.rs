//! "Open on phone": shows the dock's address as a QR code, and opens it
//! directly on an Android phone that this computer may already control through
//! Android debugging (`adb`). A web page can't be opened on a phone from
//! outside any other way without a push service on the internet.
//!
//! Dockmo never installs or downloads adb. It is only started when someone
//! presses the button in the settings.

use crate::admin::qr_svg;
use crate::ai_cli::find_exe;
use crate::desk;
use crate::http::error;
use crate::state::{AppState, Shared};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::json;
use std::io::Read;
use std::net::Ipv4Addr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const ADB_TIMEOUT: Duration = Duration::from_secs(8);

/// Addresses of the dock without any pairing secret. The network the last used
/// phone was on comes first, because its pairing belongs to that address.
fn dock_urls(st: &AppState) -> Vec<String> {
    let port = *st.lan_port.read().unwrap_or_else(|e| e.into_inner());
    let last_ip = last_phone(st).and_then(|(_, ip)| ip.parse::<Ipv4Addr>().ok());
    let net = st.net.read().unwrap_or_else(|e| e.into_inner());
    let mut ips = net.advertised.clone();
    if let Some(last) = last_ip {
        // Stable sort: the usual order stays for everything else.
        ips.sort_by_key(|ip| {
            !net.ifaces
                .iter()
                .any(|i| *ip == i.ip && i.subnet.is_some_and(|s| s.contains(last)))
        });
    }
    ips.iter()
        .map(|ip| format!("https://{ip}:{port}/"))
        .chain(std::iter::once(format!(
            "https://{}.local:{port}/",
            st.pc_name
        )))
        .collect()
}

/// Browser and address of the paired phone that was used last.
fn last_phone(st: &AppState) -> Option<(String, String)> {
    st.lock()
        .devices
        .devices
        .iter()
        .filter(|d| d.user_agent != desk::DEVICE_AGENT)
        .max_by_key(|d| d.last_seen)
        .map(|d| (d.user_agent.clone(), d.last_ip.clone()))
}

pub async fn links(State(st): State<Shared>) -> Response {
    let links: Vec<_> = dock_urls(&st)
        .iter()
        .map(|u| json!({ "url": u, "svg": qr_svg(u) }))
        .collect();
    Json(json!({ "links": links })).into_response()
}

#[derive(Deserialize)]
pub struct OpenReq {
    url: String,
}

pub async fn open(State(st): State<Shared>, Json(b): Json<OpenReq>) -> Response {
    // Only Dockmo's own addresses, so this can't open anything else.
    if !dock_urls(&st).contains(&b.url) {
        return error(StatusCode::BAD_REQUEST, "unknown_address");
    }
    let browser = last_phone(&st).and_then(|(ua, _)| browser_package(&ua));
    let r = tokio::task::spawn_blocking(move || match find_adb() {
        Some(adb) => open_with(&adb, &b.url, browser),
        None => Outcome::NoAdb,
    })
    .await
    .unwrap_or(Outcome::Failed);
    let (state, phones) = match r {
        Outcome::Opened(p) => ("opened", p),
        Outcome::NoAdb => ("no_adb", vec![]),
        Outcome::NoPhone => ("no_phone", vec![]),
        Outcome::NotAllowed => ("not_allowed", vec![]),
        Outcome::Failed => ("failed", vec![]),
    };
    Json(json!({ "state": state, "phones": phones })).into_response()
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Opened(Vec<String>),
    NoAdb,
    NoPhone,
    /// Connected, but the phone hasn't allowed this computer yet.
    NotAllowed,
    Failed,
}

fn find_adb() -> Option<PathBuf> {
    if let Some(p) = find_exe("adb", "DOCKMO_ADB_PATH") {
        return Some(p);
    }
    if std::env::var_os("DOCKMO_ADB_PATH").is_some() {
        return None;
    }
    let name = if cfg!(windows) { "adb.exe" } else { "adb" };
    sdk_dirs(|k| std::env::var_os(k).map(PathBuf::from))
        .into_iter()
        .map(|d| d.join("platform-tools").join(name))
        .find(|p| p.is_file())
}

/// Folders that usually hold `platform-tools`, which is rarely on PATH: the
/// Android SDK's, and where people unpack Google's separate download. Only
/// places another account on this computer can't write to.
fn sdk_dirs(var: impl Fn(&str) -> Option<PathBuf>) -> Vec<PathBuf> {
    let home = || var("HOME").or_else(|| var("USERPROFILE"));
    let mut dirs: Vec<PathBuf> = [
        var("ANDROID_HOME"),
        var("ANDROID_SDK_ROOT"),
        // Windows
        var("LOCALAPPDATA").map(|d| d.join("Android/Sdk")),
        var("LOCALAPPDATA").map(|d| d.join("Android")),
        var("ProgramFiles(x86)").map(|d| d.join("Android/android-sdk")),
        // macOS
        home().map(|d| d.join("Library/Android/sdk")),
        home().map(|d| d.join("Library/Android")),
        // Linux
        home().map(|d| d.join("Android/Sdk")),
        home().map(|d| d.join("Android")),
        home(),
    ]
    .into_iter()
    .flatten()
    // A relative path would depend on the folder Dockmo was started in.
    .filter(|d| d.is_absolute())
    .collect();
    if cfg!(target_os = "linux") {
        dirs.extend(["/usr/lib/android-sdk", "/opt/android-sdk"].map(PathBuf::from));
    }
    dirs
}

/// The Android app that holds the pairing, from the browser's user agent.
fn browser_package(ua: &str) -> Option<&'static str> {
    if !ua.contains("Android") {
        return None;
    }
    [
        ("SamsungBrowser/", "com.sec.android.app.sbrowser"),
        ("EdgA/", "com.microsoft.emmx"),
        ("OPR/", "com.opera.browser"),
        ("Firefox/", "org.mozilla.firefox"),
        ("Chrome/", "com.android.chrome"),
    ]
    .into_iter()
    .find(|(mark, _)| ua.contains(mark))
    .map(|(_, package)| package)
}

#[derive(Debug, PartialEq)]
struct Attached {
    serial: String,
    name: String,
    ready: bool,
}

/// Reads `adb devices -l`. Emulators are left out.
fn parse_devices(out: &str) -> Vec<Attached> {
    out.lines()
        .filter(|l| !l.starts_with('*') && !l.starts_with("List of devices"))
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            let serial = words.next()?.to_string();
            let state = words.next()?;
            if serial.starts_with("emulator-") {
                return None;
            }
            let name = words
                .find_map(|w| w.strip_prefix("model:"))
                .map_or_else(|| "Android".into(), |m| m.replace('_', " "));
            Some(Attached {
                serial,
                name,
                ready: state == "device",
            })
        })
        .collect()
}

fn open_with(adb: &Path, url: &str, browser: Option<&str>) -> Outcome {
    // The arguments of `adb shell` go through a shell on the phone.
    if !url
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"-.:/".contains(&b))
    {
        return Outcome::Failed;
    }
    // Started on its own first: the server keeps running and could otherwise
    // hold on to the output of the next command.
    if run(adb, &["start-server"], false).is_none() {
        return Outcome::Failed;
    }
    let Some(list) = run(adb, &["devices", "-l"], true) else {
        return Outcome::Failed;
    };
    let attached = parse_devices(&list);
    if attached.is_empty() {
        return Outcome::NoPhone;
    }
    if attached.iter().all(|d| !d.ready) {
        return Outcome::NotAllowed;
    }
    let opened: Vec<String> = attached
        .into_iter()
        .filter(|d| d.ready && open_on(adb, &d.serial, url, browser))
        .map(|d| d.name)
        .collect();
    if opened.is_empty() {
        Outcome::Failed
    } else {
        Outcome::Opened(opened)
    }
}

fn open_on(adb: &Path, serial: &str, url: &str, browser: Option<&str>) -> bool {
    let shell = |args: &[&str]| {
        let all = [&["-s", serial, "shell"], args].concat();
        run(adb, &all, true)
    };
    // Turns the screen on. It doesn't unlock the phone.
    let _ = shell(&["input", "keyevent", "KEYCODE_WAKEUP"]);
    let start = |package: Option<&str>| {
        let mut args = vec!["am", "start", "-a", "android.intent.action.VIEW", "-d", url];
        // Lets the browser reuse the tab from last time.
        args.extend(["--es", "com.android.browser.application_id", "dockmo"]);
        if let Some(p) = package {
            args.extend(["-p", p]);
        }
        // `am` reports a missing app in its output, not its exit code.
        shell(&args).is_some_and(|out| out.contains("Starting") && !out.contains("Error"))
    };
    (browser.is_some() && start(browser)) || start(None)
}

/// Runs adb with a time limit. Returns what it printed if it succeeded.
fn run(adb: &Path, args: &[&str], read: bool) -> Option<String> {
    let pipe = || if read { Stdio::piped() } else { Stdio::null() };
    let mut cmd = Command::new(adb);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(pipe())
        .stderr(pipe());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let mut child = cmd
        .spawn()
        .map_err(|e| tracing::warn!("adb didn't start: {e}"))
        .ok()?;
    let end = Instant::now() + ADB_TIMEOUT;
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                return None;
            }
        }
    };
    let mut out = String::new();
    if let Some(mut o) = child.stdout.take() {
        let _ = o.read_to_string(&mut out);
    }
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut out);
    }
    status.success().then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_device_list() {
        let out = "* daemon started successfully\nList of devices attached\n\
            ABC123 device usb:1-1 product:x model:Pixel_9 device:x transport_id:1\n\
            emulator-5554 device model:sdk\n\
            DEF456 unauthorized usb:1-2 transport_id:2\n\n";
        let d = parse_devices(out);
        assert_eq!(d.len(), 2);
        assert_eq!((d[0].name.as_str(), d[0].ready), ("Pixel 9", true));
        assert_eq!((d[1].serial.as_str(), d[1].ready), ("DEF456", false));
        assert!(parse_devices("List of devices attached\n\n").is_empty());
    }

    #[test]
    fn knows_the_usual_sdk_folders() {
        let root = std::env::temp_dir();
        let dirs = sdk_dirs(|k| match k {
            "HOME" => Some(root.join("home")),
            "LOCALAPPDATA" => Some(root.join("local")),
            "ANDROID_HOME" => Some("relative".into()),
            _ => None,
        });
        for d in [
            "home/Library/Android/sdk",
            "home/Library/Android",
            "home/Android/Sdk",
            "local/Android/Sdk",
        ] {
            assert!(dirs.contains(&root.join(d)), "{d}");
        }
        assert!(dirs.iter().all(|d| d.is_absolute()));
    }

    #[test]
    fn picks_the_paired_browser() {
        let ua = |b: &str| format!("Mozilla/5.0 (Linux; Android 14; K) {b} Mobile Safari/537.36");
        assert_eq!(
            browser_package(&ua("Chrome/122.0.0.0")),
            Some("com.android.chrome")
        );
        assert_eq!(
            browser_package(&ua("SamsungBrowser/25.0 Chrome/121.0.0.0")),
            Some("com.sec.android.app.sbrowser")
        );
        assert_eq!(browser_package("Mozilla/5.0 (iPhone) Safari/604.1"), None);
    }

    /// A stand-in for adb that logs its arguments.
    #[cfg(unix)]
    fn fake(dir: &Path, devices: &str, am: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let p = dir.join("adb");
        let log = dir.join("log");
        std::fs::write(
            &p,
            format!(
                "#!/bin/sh\necho \"$*\" >> '{}'\ncase \"$*\" in\n\
                 devices*) echo 'List of devices attached'; {devices};;\n\
                 *'am start'*) {am};;\nesac\n",
                log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
        p
    }

    #[cfg(unix)]
    #[test]
    fn opens_on_attached_phones() {
        let url = "https://192.168.1.5:8765/";
        let dir = tempfile::tempdir().unwrap();
        let phone = "echo 'A1 device model:Pixel_9'";
        let missing = "case \"$*\" in *'-p '*) echo 'Starting'; echo 'Error: no app';; *) echo 'Starting: Intent';; esac";

        // The paired browser is gone, so the default one is used.
        let adb = fake(dir.path(), phone, missing);
        let r = open_with(&adb, url, Some("com.android.chrome"));
        assert_eq!(r, Outcome::Opened(vec!["Pixel 9".into()]));
        let log = std::fs::read_to_string(dir.path().join("log")).unwrap();
        assert!(log.contains("-s A1 shell input keyevent KEYCODE_WAKEUP"));
        assert_eq!(log.matches(url).count(), 2);

        let adb = fake(dir.path(), phone, "echo 'Error: nope'");
        assert_eq!(open_with(&adb, url, None), Outcome::Failed);
        let adb = fake(dir.path(), "true", "true");
        assert_eq!(open_with(&adb, url, None), Outcome::NoPhone);
        let adb = fake(dir.path(), "echo 'A1 unauthorized'", "true");
        assert_eq!(open_with(&adb, url, None), Outcome::NotAllowed);
        // Nothing that a shell could read as a command gets through.
        assert_eq!(open_with(&adb, "https://a/;reboot", None), Outcome::Failed);
    }
}
