//! Installing Dockmo as a normal app and removing it, from the settings page
//! or with `--install` / `--uninstall`. Phones can't start either one.

use crate::state::{AppState, Shared};
use crate::update::install::{blocked, Blocked};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use dockmo_core::ai::Tool;
use dockmo_core::protocol::ServerMsg;
use dockmo_platform::{autostart, setup as os};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::Notify;

/// Tells a freshly installed copy to wait for the old one to be gone, fix
/// entries that name the old place, and open the settings page.
pub const AFTER_INSTALL_ARG: &str = "--after-install";

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Installed,
    /// Runs from wherever it was unpacked; one click installs it.
    Portable,
    /// Same, but this copy can't be installed (a Mac program without its app).
    Bare,
    Homebrew,
    Scoop,
    Winget,
    PackageManager,
}

/// Why the main thread should end this run.
#[derive(Clone, Debug)]
pub enum Leave {
    Quit,
    /// An installed copy is in place: start it and go.
    Switch(PathBuf),
    Remove {
        settings: bool,
    },
}

pub struct Setup {
    exe: PathBuf,
    kind: Kind,
    leave: Mutex<Option<Leave>>,
    pub leave_ready: Notify,
}

impl Setup {
    pub fn load() -> Self {
        // Read once at start: an update changes the running program's path.
        let exe = std::env::current_exe().unwrap_or_default();
        Self {
            kind: kind(&exe),
            exe,
            leave: Mutex::new(None),
            leave_ready: Notify::new(),
        }
    }

    pub fn view(&self) -> Value {
        json!({ "kind": self.kind, "os": std::env::consts::OS })
    }

    fn leave(&self, l: Leave) {
        *self.leave.lock().unwrap_or_else(|e| e.into_inner()) = Some(l);
        // Stored if the main thread isn't waiting right now.
        self.leave_ready.notify_one();
    }

    pub fn take_leave(&self) -> Option<Leave> {
        self.leave.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

fn kind(exe: &Path) -> Kind {
    if os::is_installed(exe) {
        return Kind::Installed;
    }
    match blocked(exe) {
        Some(Blocked::Homebrew) => Kind::Homebrew,
        Some(Blocked::Scoop) => Kind::Scoop,
        Some(Blocked::Winget) => Kind::Winget,
        Some(Blocked::PackageManager) => Kind::PackageManager,
        _ if os::can_install(exe) => Kind::Portable,
        _ => Kind::Bare,
    }
}

#[derive(Deserialize)]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum SetupReq {
    Install,
    Remove {
        /// Also delete layouts, paired phones and everything else.
        settings: bool,
    },
}

pub async fn api(State(st): State<Shared>, Json(b): Json<SetupReq>) -> Response {
    let r = tokio::task::spawn_blocking(move || match b {
        SetupReq::Install => {
            if st.setup.kind != Kind::Portable {
                return Err("not possible for this copy".to_string());
            }
            let exe = os::install(&st.setup.exe, crate::update::version())?;
            st.setup.leave(Leave::Switch(exe));
            Ok(json!({ "ok": true }))
        }
        SetupReq::Remove { settings } => {
            // Entries in other programs first: they need the settings folder,
            // and a failure can still be shown on the page.
            let errors = disconnect(&st.data_dir);
            let left = json!({
                "ok": true,
                "errors": errors,
                "program": (st.setup.kind != Kind::Installed).then(|| st.setup.exe.clone()),
                "settings": (!settings || !is_default_dir(&st.data_dir)).then(|| st.data_dir.clone()),
            });
            st.setup.leave(Leave::Remove { settings });
            Ok(left)
        }
    })
    .await
    .unwrap_or_else(|e| Err(e.to_string()));
    match r {
        Ok(v) => Json(v).into_response(),
        Err(e) => {
            tracing::warn!("setup: {e}");
            let body = json!({ "error": "setup_failed", "message": e });
            (StatusCode::CONFLICT, Json(body)).into_response()
        }
    }
}

/// `dockmo --install` and `--uninstall` ask a running copy to quit.
pub(crate) async fn quit(State(st): State<Shared>) -> Response {
    st.setup.leave(Leave::Quit);
    Json(json!({ "out": "ok" })).into_response()
}

/// Ends this run. Called on the main thread, after the tray icon is gone.
pub fn finish(st: &AppState, l: Leave, args: &[String]) -> ! {
    if matches!(l, Leave::Remove { settings: true }) {
        st.broadcast(&serde_json::to_string(&ServerMsg::Revoked).unwrap_or_default());
    } else {
        crate::announce_sleep(st);
    }
    // Lets phones and the settings page get their last answer.
    std::thread::sleep(Duration::from_millis(700));
    match l {
        Leave::Quit => {}
        Leave::Switch(exe) => {
            if let Err(e) = start_installed(&exe, args) {
                tracing::error!("could not start the installed copy: {e}");
            }
        }
        Leave::Remove { settings } => {
            for e in remove_files(&st.setup.exe, &st.data_dir, settings).errors {
                tracing::error!("uninstall: {e}");
            }
        }
    }
    std::process::exit(0);
}

pub fn start_installed(exe: &Path, args: &[String]) -> Result<(), String> {
    let mut args = args.to_vec();
    args.push(AFTER_INSTALL_ARG.into());
    os::launch(exe, &args)
}

/// First run from the new place: start-up and AI tool entries hold the path.
pub fn after_install(st: &AppState) {
    if autostart::enabled() {
        log("start at sign-in", autostart::set(true));
    }
    let wait = st.lock().config.ai_hook_wait_s;
    for t in Tool::ALL {
        if crate::ai_hooks::installed(t) {
            log(t.label(), crate::ai_hooks::set(t, true, wait));
        }
        if crate::ai_hooks::statusline_installed(t) {
            let r = crate::ai_hooks::set_statusline(t, false, &st.data_dir)
                .and_then(|()| crate::ai_hooks::set_statusline(t, true, &st.data_dir));
            log(t.label(), r);
        }
    }
}

fn log(what: &str, r: Result<(), String>) {
    if let Err(e) = r {
        tracing::warn!("after installing: {what}: {e}");
    }
}

/// Takes Dockmo out of start-up and the AI tools' settings.
pub fn disconnect(data: &Path) -> Vec<String> {
    let mut errors = Vec::new();
    errors.extend(autostart::set(false).err());
    for t in Tool::ALL {
        if crate::ai_hooks::installed(t) {
            errors.extend(crate::ai_hooks::set(t, false, 0).err());
        }
        if crate::ai_hooks::statusline_installed(t) {
            errors.extend(crate::ai_hooks::set_statusline(t, false, data).err());
        }
    }
    errors
}

/// Only Dockmo's own folder is ever deleted, not one set with `DOCKMO_HOME`:
/// that could be any folder.
pub fn is_default_dir(data: &Path) -> bool {
    std::env::var_os("DOCKMO_HOME").is_none() && data == dockmo_core::config::data_dir()
}

/// Deletes the installed program and, if asked, the settings.
pub fn remove_files(exe: &Path, data: &Path, settings: bool) -> os::Left {
    let mut left = os::uninstall(exe);
    if settings && is_default_dir(data) && data.exists() {
        // Twice: a background task may just be saving something.
        let r = std::fs::remove_dir_all(data).or_else(|_| std::fs::remove_dir_all(data));
        if let Err(e) = r {
            left.errors.push(format!("{}: {e}", data.display()));
        }
    }
    left
}
