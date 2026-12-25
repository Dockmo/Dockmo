//! Tray / menu-bar icon: open on phone, pair, settings, pause, lock all phones, quit.

use crate::{open_url, own_args, shutdown};
use dockmo_server::state::Shared;
use dockmo_server::update;
use std::time::{Duration, Instant};
use tao::event::{Event, StartCause};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIconBuilder};

/// False on Linux without a graphical session (then we run headless).
pub fn available() -> bool {
    if cfg!(target_os = "linux") {
        std::env::var_os("DISPLAY").is_some() || std::env::var_os("WAYLAND_DISPLAY").is_some()
    } else {
        true
    }
}

/// Raw RGBA from brand/export.mjs. macOS gets a one-colour template that the
/// menu bar tints for light and dark; elsewhere a colour tile that reads on both.
#[cfg(target_os = "macos")]
const ICON: (&[u8], u32) = (include_bytes!("../assets/tray-mac-44.rgba"), 44);
#[cfg(not(target_os = "macos"))]
const ICON: (&[u8], u32) = (include_bytes!("../assets/tray-32.rgba"), 32);

fn icon() -> Icon {
    Icon::from_rgba(ICON.0.to_vec(), ICON.1, ICON.1).expect("icon")
}

pub fn run(st: Shared, rt: tokio::runtime::Runtime) -> ! {
    let event_loop = EventLoopBuilder::<()>::with_user_event().build();
    #[cfg(target_os = "macos")]
    let mut event_loop = event_loop;
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::{ActivationPolicy, EventLoopExtMacOS};
        event_loop.set_activation_policy(ActivationPolicy::Accessory);
    }

    let pair = MenuItem::new("Pair a phone…", true, None);
    let phone = MenuItem::new("Open on phone…", true, None);
    let settings = MenuItem::new("Open settings", true, None);
    let desk = MenuItem::new("Open Desk View", true, None);
    let paused_now = st.lock().config.paused;
    let pause = CheckMenuItem::new("Pause phones", true, paused_now, None);
    let lock = MenuItem::new("Lock all phones", true, None);
    // Only shown in builds that can check for updates.
    let updates = MenuItem::new("Check for updates…", true, None);
    let mut offered: Option<String> = None;
    let quit = MenuItem::new("Quit Dockmo", true, None);
    let menu = Menu::new();
    let _ = menu.append_items(&[
        &phone,
        &pair,
        &desk,
        &settings,
        &PredefinedMenuItem::separator(),
        &pause,
        &lock,
        &PredefinedMenuItem::separator(),
        &quit,
    ]);
    if st.update.configured() {
        let _ = menu.insert(&updates, 4);
    }

    // The loop can sleep past its timer (seen on Linux), so wake it when
    // something it shows changes or an update wants to restart Dockmo.
    let wake = event_loop.create_proxy();
    let watched = st.clone();
    rt.spawn(async move {
        loop {
            tokio::select! {
                _ = watched.changed.notified() => {}
                _ = watched.update.restart_ready.notified() => {}
                _ = watched.setup.leave_ready.notified() => {}
            }
            if wake.send_event(()).is_err() {
                break;
            }
        }
    });

    let mut tray = None;
    let _rt = rt; // keep the servers alive for the life of the event loop
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(200));
        if let Event::NewEvents(StartCause::Init) = event {
            // Created after the loop starts (required on macOS).
            let builder = TrayIconBuilder::new()
                .with_menu(Box::new(menu.clone()))
                .with_tooltip(format!("Dockmo on {}", st.pc_name));
            #[cfg(target_os = "macos")]
            let builder = builder.with_icon_templated(icon());
            #[cfg(not(target_os = "macos"))]
            let builder = builder.with_icon(icon());
            tray = builder
                .build()
                .map_err(|e| tracing::warn!("tray icon failed: {e}"))
                .ok();
        }
        // macOS doesn't start an app twice: a second click on its icon lands here.
        #[cfg(target_os = "macos")]
        if let Event::Reopen { .. } = event {
            open_url(&st.admin_link());
        }
        while let Ok(ev) = MenuEvent::receiver().try_recv() {
            if ev.id == pair.id() {
                open_url(&format!("{}&go=pair", st.admin_link()));
            } else if ev.id == phone.id() {
                open_url(&format!("{}&go=phone", st.admin_link()));
            } else if ev.id == desk.id() {
                open_url(&format!("{}&go=desk", st.admin_link()));
            } else if ev.id == settings.id() {
                open_url(&st.admin_link());
            } else if ev.id == updates.id() {
                open_url(&format!("{}&go=update", st.admin_link()));
            } else if ev.id == pause.id() {
                dockmo_server::admin::set_paused(&st, pause.is_checked());
            } else if ev.id == lock.id() {
                dockmo_server::admin::lock_all_phones(&st);
                pause.set_checked(true);
            } else if ev.id == quit.id() {
                tray.take();
                shutdown(&st);
            }
        }
        let offer = st.update.offer();
        if offer != offered {
            let (label, tip) = match &offer {
                Some(v) => (
                    format!("Update to {v}…"),
                    format!("Dockmo {v} is available"),
                ),
                None => (
                    "Check for updates…".into(),
                    format!("Dockmo on {}", st.pc_name),
                ),
            };
            updates.set_text(label);
            if let Some(t) = &tray {
                let _ = t.set_tooltip(Some(tip));
            }
            offered = offer;
        }
        if let Some(l) = st.setup.take_leave() {
            tray.take();
            dockmo_server::setup::finish(&st, l, &own_args());
        }
        if st.update.take_restart() {
            update::finish_restart(&st);
        }
        // Keep the check mark in sync with changes from the settings page.
        let p = st.lock().config.paused;
        if pause.is_checked() != p {
            pause.set_checked(p);
        }
    })
}
