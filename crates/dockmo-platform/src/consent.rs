//! What the operating system has to allow before all of Dockmo works: key
//! presses, controlling music apps, incoming connections from phones.
//!
//! [`check`] only looks and never makes the system ask anything. [`request`]
//! runs after a click: it makes the system ask where it can, and opens the
//! right system page. No app can switch these on by itself.

use serde::Serialize;

#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Granted,
    /// Off: features that need it don't work.
    Missing,
    /// Not decided yet; the system asks when it is first needed.
    Ask,
    /// The system doesn't tell.
    Unknown,
    /// Works in part, and no switch changes that.
    Limited,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Item {
    pub id: &'static str,
    pub state: State,
    /// Picks a more exact explanation on the settings page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<&'static str>,
    /// [`request`] does something for this item.
    pub can_open: bool,
    /// A command the user can run themselves (Linux firewalls).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
}

fn item(id: &'static str, state: State, can_open: bool) -> Item {
    Item {
        id,
        state,
        note: None,
        can_open,
        command: None,
    }
}

pub const INPUT: &str = "input";
pub const MUSIC: &str = "music";
pub const FIREWALL: &str = "firewall";
pub const LOCAL_NETWORK: &str = "local_network";

/// Current state of everything this system has a say in. `port` is the LAN
/// port phones connect to. May take a moment: call it off the async threads.
pub fn check(port: u16) -> Vec<Item> {
    #[cfg(target_os = "macos")]
    return macos::check(port);
    #[cfg(windows)]
    return windows_os::check(port);
    #[cfg(target_os = "linux")]
    return linux::check(port);
    #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
    {
        let _ = port;
        Vec::new()
    }
}

/// Asks for one item. Unknown ids do nothing.
pub fn request(id: &str) {
    #[cfg(target_os = "macos")]
    macos::request(id);
    #[cfg(windows)]
    windows_os::request(id);
    #[cfg(not(any(target_os = "macos", windows)))]
    let _ = id;
}

/// The name Dockmo has in the system's lists: macOS lists the terminal app
/// when Dockmo was started from one.
pub fn listed_as() -> String {
    let term = std::env::var("TERM_PROGRAM").unwrap_or_default();
    if cfg!(target_os = "macos") {
        let exe = std::env::current_exe().unwrap_or_default();
        if term.is_empty() && app_bundle(&exe.to_string_lossy()).is_some() {
            return "Dockmo".into();
        }
        terminal_name(&term)
    } else {
        "dockmo".into()
    }
}

fn terminal_name(term: &str) -> String {
    match term {
        "" => "dockmo".into(),
        "Apple_Terminal" => "Terminal".into(),
        "vscode" => "Visual Studio Code".into(),
        t => t.trim_end_matches(".app").to_string(),
    }
}

/// One Windows Firewall rule, reduced to what matters here.
#[derive(Clone, Debug)]
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
struct Rule {
    app: String,
    ports: String,
    profiles: i32,
    allow: bool,
}

/// Whether phones get through, from the enabled incoming TCP rules. `active`
/// holds the network types in use now, each with "firewall is on". One type
/// that lets phones in is enough: virtual adapters often count as public.
#[cfg_attr(not(any(windows, test)), allow(dead_code))]
fn windows_verdict(rules: &[Rule], exe: &str, port: u16, active: &[(i32, bool)]) -> State {
    let port = port.to_string();
    let applies = |r: &Rule| {
        let app = r.app.eq_ignore_ascii_case(exe);
        let any_app = r.app.is_empty();
        let port_ok =
            matches!(r.ports.as_str(), "" | "*") || r.ports.split(',').any(|p| p.trim() == port);
        // A rule for every app and every port isn't about Dockmo.
        port_ok && (app || (any_app && !matches!(r.ports.as_str(), "" | "*")))
    };
    let open = active.iter().any(|(profile, on)| {
        if !on {
            return true;
        }
        let mut here = rules
            .iter()
            .filter(|r| r.profiles & profile != 0 && applies(r))
            .peekable();
        // Block rules win over allow rules.
        here.peek().is_some() && here.all(|r| r.allow)
    });
    if open {
        State::Granted
    } else {
        State::Missing
    }
}

/// Reads the `socketfilterfw` answers: is the firewall on, is this app let
/// through, and which apps it knows. Some Macs say "permitted" about any path,
/// so that only counts for an app in the list.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn mac_firewall(global: &str, app: &str, list: &str, exe: &str) -> (State, Option<&'static str>) {
    let global = global.to_lowercase();
    if global.contains("state = 0") || global.contains("disabled") {
        return (State::Granted, Some("off"));
    }
    if global.contains("state = 2") || global.contains("block all") {
        return (State::Missing, Some("block_all"));
    }
    let app = app.to_lowercase();
    if app.contains("not part of") {
        (State::Ask, None)
    } else if app.contains("blocked") {
        (State::Missing, None)
    } else if app.contains("permitted") && lists_app(list, exe) {
        (State::Granted, None)
    } else {
        (State::Unknown, None)
    }
}

/// The `.app` folder a program runs from, if any: macOS lists an installed
/// app (Dockmo.app) by that folder, not by the program inside it.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn app_bundle(exe: &str) -> Option<&str> {
    let (dir, _) = exe.rsplit_once("/Contents/MacOS/")?;
    dir.ends_with(".app").then_some(dir)
}

/// Whether `--listapps` has this program: lines like `1 :  /path/to/app`.
#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
fn lists_app(list: &str, exe: &str) -> bool {
    let bundle = app_bundle(exe);
    !exe.is_empty()
        && list
            .lines()
            .filter_map(|l| l.split_once(':'))
            .map(|(_, path)| path.trim())
            .any(|path| path == exe || Some(path) == bundle)
}

/// Is Dockmo allowed to press keys and move the pointer?
#[cfg(target_os = "macos")]
pub(crate) fn input_trusted() -> bool {
    macos::trusted()
}

#[cfg(target_os = "macos")]
mod macos {
    use super::*;
    use crate::run;
    use std::ffi::c_void;
    use std::net::{SocketAddr, TcpStream};
    use std::sync::Mutex;
    use std::time::Duration;

    const PANE: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_";
    const FIREWALL_PANE: &str =
        "x-apple.systempreferences:com.apple.Network-Settings.extension?Firewall";
    const MUSIC_APPS: [(&str, &str); 2] = [
        ("Spotify", "com.spotify.client"),
        ("Music", "com.apple.Music"),
    ];

    // AppleEvents headers use 2-byte packing.
    #[repr(C, packed(2))]
    struct AeDesc {
        kind: u32,
        data: *mut c_void,
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn AXIsProcessTrusted() -> u8;
    }

    #[link(name = "CoreServices", kind = "framework")]
    extern "C" {
        fn AECreateDesc(kind: u32, data: *const c_void, size: isize, out: *mut AeDesc) -> i16;
        fn AEDisposeDesc(desc: *mut AeDesc) -> i16;
        fn AEDeterminePermissionToAutomateTarget(
            target: *const AeDesc,
            class: u32,
            id: u32,
            ask: u8,
        ) -> i32;
    }

    const ANY: u32 = u32::from_be_bytes(*b"****");
    const BUNDLE_ID: u32 = u32::from_be_bytes(*b"bund");
    const DENIED: i32 = -1743;
    const WOULD_ASK: i32 = -1744;

    pub fn trusted() -> bool {
        unsafe { AXIsProcessTrusted() != 0 }
    }

    /// Permission to control one app, without asking. Other values than the
    /// three handled below mean the app isn't running, so macOS won't tell.
    fn automation(bundle: &str) -> i32 {
        unsafe {
            let mut d = AeDesc {
                kind: 0,
                data: std::ptr::null_mut(),
            };
            let size = bundle.len() as isize;
            if AECreateDesc(BUNDLE_ID, bundle.as_ptr().cast(), size, &mut d) != 0 {
                return -1;
            }
            let r = AEDeterminePermissionToAutomateTarget(&d, ANY, ANY, 0);
            AEDisposeDesc(&mut d);
            r
        }
    }

    fn music() -> State {
        let all = MUSIC_APPS.map(|(_, id)| automation(id));
        if all.contains(&DENIED) {
            State::Missing
        } else if all.contains(&0) && !all.contains(&WOULD_ASK) {
            State::Granted
        } else {
            State::Ask
        }
    }

    fn firewall() -> Item {
        const TOOL: &str = "/usr/libexec/ApplicationFirewall/socketfilterfw";
        let exe = std::env::current_exe().unwrap_or_default();
        let global = run(TOOL, &["--getglobalstate"]).unwrap_or_default();
        let exe = exe.to_string_lossy();
        let app = run(TOOL, &["--getappblocked", &exe]).unwrap_or_default();
        let list = run(TOOL, &["--listapps"]).unwrap_or_default();
        let (state, note) = mac_firewall(&global, &app, &list, &exe);
        Item {
            note,
            ..item(FIREWALL, state, true)
        }
    }

    /// Set once the user clicked: looking makes macOS ask, and there is no
    /// way to read the answer other than trying.
    static LOCAL_NET: Mutex<Option<State>> = Mutex::new(None);

    /// Local Network permission exists since macOS 15.
    fn has_local_network() -> bool {
        run("sw_vers", &["-productVersion"])
            .and_then(|v| v.split('.').next()?.parse::<u32>().ok())
            .is_some_and(|major| major >= 15)
    }

    /// Knocks on the router's door. macOS answers "no route" if it blocks us.
    fn try_local_network() -> State {
        use std::io::ErrorKind::{ConnectionRefused, HostUnreachable, NetworkUnreachable};
        let Some(gw) = crate::ping::gateway() else {
            return State::Unknown;
        };
        match TcpStream::connect_timeout(&SocketAddr::from((gw, 80)), Duration::from_secs(2)) {
            Ok(_) => State::Granted,
            Err(e) if e.kind() == ConnectionRefused => State::Granted,
            Err(e) if matches!(e.kind(), HostUnreachable | NetworkUnreachable) => State::Missing,
            Err(_) => State::Unknown,
        }
    }

    pub fn check(_port: u16) -> Vec<Item> {
        let input = if trusted() {
            State::Granted
        } else {
            State::Missing
        };
        let mut v = vec![
            item(INPUT, input, true),
            item(MUSIC, music(), true),
            firewall(),
        ];
        if has_local_network() {
            let asked = *LOCAL_NET.lock().unwrap_or_else(|e| e.into_inner());
            let state = match asked {
                // The user may have switched it on since: look again.
                Some(State::Missing) => try_local_network(),
                Some(s) => s,
                None => State::Unknown,
            };
            v.push(item(LOCAL_NETWORK, state, true));
        }
        v
    }

    fn open(url: &str) {
        let _ = run("open", &[url]);
    }

    pub fn request(id: &str) {
        match id {
            INPUT if !trusted() => {
                // Adds Dockmo to the list, so there is a switch to turn on.
                let _ = crate::input::ask_permission();
                open(&format!("{PANE}Accessibility"));
            }
            MUSIC => {
                for (name, bundle) in MUSIC_APPS {
                    if automation(bundle) == WOULD_ASK {
                        // Any question to the app makes macOS ask the user.
                        let ask =
                            format!("tell application \"{name}\" to get player state as string");
                        let _ = run("osascript", &["-e", &ask]);
                    }
                }
                if music() == State::Missing {
                    open(&format!("{PANE}Automation"));
                }
            }
            FIREWALL => open(FIREWALL_PANE),
            LOCAL_NETWORK => {
                let state = try_local_network();
                *LOCAL_NET.lock().unwrap_or_else(|e| e.into_inner()) = Some(state);
                if state != State::Granted {
                    open(&format!("{PANE}LocalNetwork"));
                }
            }
            _ => {}
        }
    }
}

#[cfg(windows)]
mod windows_os {
    use super::*;
    use windows::core::Interface;
    use windows::Win32::NetworkManagement::WindowsFirewall::{
        INetFwPolicy2, INetFwRule, NetFwPolicy2, NET_FW_ACTION_ALLOW, NET_FW_PROFILE_TYPE2,
        NET_FW_RULE_DIR_IN,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_ALL, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::Ole::IEnumVARIANT;
    use windows::Win32::System::Variant::VARIANT;

    const TCP: i32 = 6;
    const ANY_PROTOCOL: i32 = 256;

    /// An enabled incoming TCP rule, or None for all others.
    fn rule(r: &INetFwRule) -> Option<Rule> {
        unsafe {
            let protocol = r.Protocol().ok()?;
            if !r.Enabled().ok()?.as_bool()
                || r.Direction().ok()? != NET_FW_RULE_DIR_IN
                || !matches!(protocol, TCP | ANY_PROTOCOL)
            {
                return None;
            }
            Some(Rule {
                app: r
                    .ApplicationName()
                    .map(|s| s.to_string())
                    .unwrap_or_default(),
                ports: r.LocalPorts().map(|s| s.to_string()).unwrap_or_default(),
                profiles: r.Profiles().ok()?,
                allow: r.Action().ok()? == NET_FW_ACTION_ALLOW,
            })
        }
    }

    fn firewall(port: u16) -> windows::core::Result<State> {
        unsafe {
            // Already initialised on this thread is fine.
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let policy: INetFwPolicy2 = CoCreateInstance(&NetFwPolicy2, None, CLSCTX_ALL)?;
            let current = policy.CurrentProfileTypes()?;
            let mut active = Vec::new();
            for p in [1, 2, 4] {
                if current & p != 0 {
                    let on = policy.get_FirewallEnabled(NET_FW_PROFILE_TYPE2(p))?;
                    active.push((p, on.as_bool()));
                }
            }
            let list: IEnumVARIANT = policy.Rules()?._NewEnum()?.cast()?;
            let mut rules = Vec::new();
            loop {
                let mut one = [VARIANT::default()];
                let mut got = 0;
                if list.Next(&mut one, &mut got).is_err() || got == 0 {
                    break;
                }
                let found =
                    windows::core::IUnknown::try_from(&one[0]).and_then(|u| u.cast::<INetFwRule>());
                rules.extend(found.ok().as_ref().and_then(rule));
            }
            let exe = std::env::current_exe().unwrap_or_default();
            Ok(windows_verdict(
                &rules,
                &exe.to_string_lossy(),
                port,
                &active,
            ))
        }
    }

    pub fn check(port: u16) -> Vec<Item> {
        vec![
            item(FIREWALL, firewall(port).unwrap_or(State::Unknown), true),
            Item {
                note: Some("admin_apps"),
                ..item(INPUT, State::Granted, false)
            },
        ]
    }

    pub fn request(id: &str) {
        if id == FIREWALL {
            // "Allow an app or feature through Windows Defender Firewall".
            let _ = std::process::Command::new("control.exe")
                .args(["/name", "Microsoft.WindowsFirewall"])
                .args(["/page", "pageConfigureApps"])
                .spawn();
        }
    }
}

#[cfg(target_os = "linux")]
mod linux {
    use super::*;
    use crate::run;

    fn firewall(port: u16) -> Item {
        if run("firewall-cmd", &["--state"]).as_deref() == Some("running") {
            let rule = format!("{port}/tcp");
            // Exits with 1 and prints "no" when the port is closed.
            let out = std::process::Command::new("firewall-cmd")
                .args(["--query-port", &rule])
                .output()
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .unwrap_or_default();
            let state = match out.as_str() {
                "yes" => State::Granted,
                "no" => State::Missing,
                _ => State::Unknown,
            };
            return Item {
                command: (state != State::Granted).then(|| {
                    format!(
                        "sudo firewall-cmd --permanent --add-port={rule} && sudo firewall-cmd --reload"
                    )
                }),
                ..item(FIREWALL, state, false)
            };
        }
        let ufw = std::fs::read_to_string("/etc/ufw/ufw.conf").unwrap_or_default();
        if ufw_enabled(&ufw) {
            // Its rules can only be read by root.
            return Item {
                command: Some(format!("sudo ufw allow {port}/tcp")),
                ..item(FIREWALL, State::Unknown, false)
            };
        }
        Item {
            note: Some("off"),
            ..item(FIREWALL, State::Granted, false)
        }
    }

    pub fn check(port: u16) -> Vec<Item> {
        let note = crate::input::session_note();
        let state = match note {
            None => State::Granted,
            Some("wayland") => State::Limited,
            Some(_) => State::Missing,
        };
        vec![
            firewall(port),
            Item {
                note,
                ..item(INPUT, state, false)
            },
        ]
    }
}

#[cfg_attr(not(any(target_os = "linux", test)), allow(dead_code))]
fn ufw_enabled(conf: &str) -> bool {
    conf.lines()
        .any(|l| l.trim().eq_ignore_ascii_case("enabled=yes"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXE: &str = r"C:\Apps\dockmo.exe";
    const PRIVATE: i32 = 2;
    const PUBLIC: i32 = 4;

    fn rule(app: &str, ports: &str, profiles: i32, allow: bool) -> Rule {
        Rule {
            app: app.into(),
            ports: ports.into(),
            profiles,
            allow,
        }
    }

    #[test]
    fn windows_rules() {
        let on_private = [(PRIVATE, true)];
        let v = |rules: &[Rule], active: &[(i32, bool)]| windows_verdict(rules, EXE, 8765, active);
        assert_eq!(v(&[], &on_private), State::Missing);
        assert_eq!(v(&[], &[(PRIVATE, false)]), State::Granted, "firewall off");
        let allow = rule(r"c:\apps\DOCKMO.exe", "*", PRIVATE, true);
        assert_eq!(v(std::slice::from_ref(&allow), &on_private), State::Granted);
        // Allowed at home, but this network is public.
        assert_eq!(
            v(std::slice::from_ref(&allow), &[(PUBLIC, true)]),
            State::Missing
        );
        // A cancelled question leaves a block rule, which wins.
        let block = rule(EXE, "*", PRIVATE | PUBLIC, false);
        assert_eq!(v(&[allow.clone(), block], &on_private), State::Missing);
        // Private allowed, public blocked, both in use (a virtual adapter).
        let block_public = rule(EXE, "*", PUBLIC, false);
        assert_eq!(
            v(&[allow, block_public], &[(PRIVATE, true), (PUBLIC, true)]),
            State::Granted
        );
        // Rules by port, and rules about something else.
        assert_eq!(
            v(&[rule("", "80, 8765", PRIVATE, true)], &on_private),
            State::Granted
        );
        for other in [
            rule("", "80", PRIVATE, true),
            rule("", "*", PRIVATE, true),
            rule(r"C:\Apps\other.exe", "*", PRIVATE, true),
        ] {
            assert_eq!(v(&[other], &on_private), State::Missing);
        }
    }

    #[test]
    fn mac_firewall_answers() {
        let on = "Firewall is enabled. (State = 1)";
        let exe = "/Users/me/dockmo/dockmo";
        let list = "Total number of apps = 1 \n\n1 : /Users/me/dockmo/dockmo \n\t(Allow incoming connections)\n";
        let f = |g, a| mac_firewall(g, a, list, exe).0;
        assert_eq!(f("Firewall is disabled. (State = 0)", ""), State::Granted);
        assert_eq!(
            f(
                "Firewall is blocking all non-essential incoming connections. (State = 2)",
                ""
            ),
            State::Missing
        );
        assert_eq!(
            f(on, "Incoming connection to the application is permitted"),
            State::Granted
        );
        assert_eq!(
            f(on, "Incoming connection to the application is blocked"),
            State::Missing
        );
        assert_eq!(
            f(on, "The application is not part of the firewall"),
            State::Ask
        );
        assert_eq!(f("", ""), State::Unknown);
        // "Permitted" about an app the firewall doesn't list means nothing.
        let permitted = "Incoming connection to the application is permitted";
        for (l, e) in [("", exe), (list, "/Users/me/dockmo"), (list, "")] {
            assert_eq!(mac_firewall(on, permitted, l, e).0, State::Unknown);
        }
    }

    #[test]
    fn names_and_ufw() {
        assert_eq!(terminal_name(""), "dockmo");
        let app = "/Applications/Dockmo.app/Contents/MacOS/dockmo";
        assert_eq!(app_bundle(app), Some("/Applications/Dockmo.app"));
        assert_eq!(app_bundle("/Users/me/dockmo/dockmo"), None);
        let listed = "1 : /Applications/Dockmo.app \n\t(Allow incoming connections)\n";
        assert!(lists_app(listed, app));
        assert!(!lists_app(listed, "/Users/me/dockmo/dockmo"));
        assert_eq!(terminal_name("Apple_Terminal"), "Terminal");
        assert_eq!(terminal_name("iTerm.app"), "iTerm");
        assert!(ufw_enabled("# x\nENABLED=yes\nLOGLEVEL=low\n"));
        assert!(!ufw_enabled("ENABLED=no\n"));
    }

    /// Runs the real checks of the system the tests run on.
    #[test]
    fn check_here() {
        let items = check(8765);
        let ids: Vec<_> = items.iter().map(|i| i.id).collect();
        assert!(ids.contains(&INPUT) && ids.contains(&FIREWALL), "{ids:?}");
        println!("{items:?} as {}", listed_as());
    }
}
