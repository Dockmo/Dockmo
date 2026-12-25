//! Updates: look for a newer version, tell the user, and after one click do
//! the rest (download, verify, replace, restart, go back if it fails).
//!
//! Nothing is contacted until the user allows the daily check or presses
//! "Check now". Installing always takes a click on the PC settings page;
//! phones can't start it. See docs/SECURITY.md and docs/PRIVACY.md.

mod fetch;
pub mod install;
mod release;

use crate::files::write_private;
use crate::http::error;
use crate::state::{AppState, Shared};
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use dockmo_core::now_ms;
use dockmo_core::protocol::ServerMsg;
use install::{Blocked, Journal, Phase};
use release::Manifest;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Duration;
use tokio::sync::Notify;

const SAVED: &str = "update.json";
const DAY_MS: u64 = 24 * 60 * 60 * 1000;

/// This build's version.
pub fn version() -> &'static str {
    #[cfg(feature = "update-test")]
    if let Some(v) = option_env!("DOCKMO_TEST_VERSION") {
        return v;
    }
    env!("CARGO_PKG_VERSION")
}

/// Kept between runs in `update.json`.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    last_check: u64,
    /// Version the user chose to skip.
    skipped: String,
    /// Version phones were already told about.
    announced: String,
    /// Last update list and its signature, verified again when loaded.
    list: Option<(String, String)>,
}

#[derive(Default)]
struct Inner {
    saved: Saved,
    available: Option<Manifest>,
    /// What is happening now: checking, downloading, installing, restarting.
    busy: Option<&'static str>,
    percent: u8,
    error: Option<String>,
    /// Outcome of the last update, shown until dismissed.
    result: Option<Value>,
}

pub struct Updates {
    data: PathBuf,
    exe: Option<PathBuf>,
    keys: Vec<String>,
    blocked: Option<Blocked>,
    inner: Mutex<Inner>,
    /// Set when the new version is in place and the main thread should restart.
    restart: Mutex<bool>,
    pub restart_ready: Notify,
}

#[derive(Debug, Deserialize)]
pub struct UpdateReq {
    /// Allow or stop the daily check.
    auto: Option<bool>,
    action: Option<Action>,
    /// For install and skip: the version the user saw.
    #[serde(default)]
    version: String,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Action {
    Check,
    Install,
    Skip,
    Dismiss,
}

impl Updates {
    pub fn load(data: &Path) -> Self {
        // Read once at start: after a swap the running program's path changes.
        let exe = std::env::current_exe()
            .and_then(|p| p.canonicalize())
            .map(plain_path)
            .ok();
        let keys = release::trusted_keys();
        let saved: Saved = std::fs::read_to_string(data.join(SAVED))
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        let available = saved
            .list
            .as_ref()
            .and_then(|(b, s)| release::verify_manifest(b, s, &keys).ok())
            .filter(|m| m.newer_than(version()));
        let blocked = match &exe {
            Some(p) if !keys.is_empty() => install::blocked(p),
            _ => Some(Blocked::NoBuild),
        };
        Self {
            data: data.to_path_buf(),
            exe,
            keys,
            blocked,
            inner: Mutex::new(Inner {
                saved,
                available,
                ..Default::default()
            }),
            restart: Mutex::new(false),
            restart_ready: Notify::new(),
        }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn save(&self, g: &Inner) {
        let s = serde_json::to_string(&g.saved).unwrap_or_default();
        if let Err(e) = write_private(&self.data.join(SAVED), s.as_bytes()) {
            tracing::warn!("could not save {SAVED}: {e}");
        }
    }

    /// Off (and hidden) in builds that trust no key.
    pub fn configured(&self) -> bool {
        !self.keys.is_empty()
    }

    /// For the settings page. `auto`: null = not asked yet.
    pub fn view(&self, auto: Option<bool>) -> Value {
        let g = self.lock();
        let mine = release::target();
        json!({
            "configured": self.configured(),
            "os": std::env::consts::OS,
            "auto": auto,
            "last_check": g.saved.last_check,
            "busy": g.busy,
            "percent": g.percent,
            "error": g.error,
            "result": g.result,
            "blocked": self.blocked,
            "available": g.available.as_ref().map(|m| json!({
                "version": m.version,
                "notes": m.notes,
                "page": fetch::page(&m.version),
                "size": mine.and_then(|t| m.assets.get(t)).map(|a| a.size),
                "skipped": m.version == g.saved.skipped,
            })),
        })
    }

    /// The version to offer in the tray, unless the user skipped it.
    pub fn offer(&self) -> Option<String> {
        let g = self.lock();
        g.available
            .as_ref()
            .filter(|m| m.version != g.saved.skipped)
            .map(|m| m.version.clone())
    }

    /// True once, when it is time for `finish_restart`.
    pub fn take_restart(&self) -> bool {
        std::mem::take(&mut *self.restart.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// Claims the updater for one job; `None` if it is busy already.
    fn begin(&self, what: &'static str) -> Option<()> {
        let mut g = self.lock();
        if g.busy.is_some() {
            return None;
        }
        g.busy = Some(what);
        g.percent = 0;
        g.error = None;
        Some(())
    }

    fn end(&self, error: Option<String>) {
        let mut g = self.lock();
        g.busy = None;
        g.error = error;
    }

    /// Fetches and verifies the newest list. Blocking.
    fn check(&self) -> Result<(), String> {
        let got = fetch::manifest();
        let mut g = self.lock();
        // Failed tries count too, so an offline PC doesn't keep asking.
        g.saved.last_check = now_ms();
        let r = match got {
            Ok(Some((body, sig))) => release::verify_manifest(&body, &sig, &self.keys).map(|m| {
                let newer = m.newer_than(version());
                g.saved.list = newer.then_some((body, sig));
                g.available = newer.then_some(m);
            }),
            // The newest release has no update list: nothing to offer.
            Ok(None) => {
                g.saved.list = None;
                g.available = None;
                Ok(())
            }
            Err(e) => Err(e),
        };
        self.save(&g);
        r
    }

    /// Everything up to the restart. Blocking.
    fn install(&self, wanted: &str, st: &AppState) -> Result<(), String> {
        let exe = self.exe.as_deref().ok_or("not_writable")?;
        if self.blocked.is_some() {
            return Err("blocked".into());
        }
        self.check()?;
        let m = self.lock().available.clone().ok_or("no_update")?;
        if m.version != wanted {
            // Something newer came out: show that first.
            return Err("changed".into());
        }
        let a = release::target()
            .and_then(|t| m.assets.get(t))
            .ok_or("no_build")?;
        self.step(st, "downloading");
        let mut shown = 0;
        let data = fetch::asset(&m.version, a, |p| {
            if p >= shown + 5 {
                shown = p;
                self.lock().percent = p;
                st.notify();
            }
        })?;
        release::verify_asset(&data, a)?;
        self.step(st, "installing");
        let files = install::unpack(&a.file, &data, exe.ends_with("Contents/MacOS/dockmo"))?;
        let new = install::stage(exe, &files.exe)?;
        if let Err(e) = install::self_test(&new, &m.version) {
            let _ = std::fs::remove_file(&new);
            return Err(e);
        }
        let journal = Journal {
            from: version().into(),
            to: m.version.clone(),
            phase: Phase::Starting,
        };
        // Hold the state lock so no setting changes between copy and swap.
        let g = st.lock();
        install::swap(exe, &new, &self.data, &journal)?;
        drop(g);
        install::refresh_licenses(exe, files.licenses.as_deref());
        Ok(())
    }

    fn step(&self, st: &AppState, what: &'static str) {
        let mut g = self.lock();
        g.busy = Some(what);
        g.percent = 0;
        drop(g);
        st.notify();
    }
}

/// `canonicalize` gives `\\?\C:\...` on Windows; the plain form is what other
/// programs and the start-up entry expect.
fn plain_path(p: PathBuf) -> PathBuf {
    match p.to_str().and_then(|s| s.strip_prefix(r"\\?\")) {
        Some(s) if !s.starts_with("UNC\\") => PathBuf::from(s),
        _ => p,
    }
}

/// Called when both listeners are up: this version works. Tells the watcher,
/// remembers the outcome for the settings page and cleans up.
pub fn started(st: &Shared) {
    let up = &st.update;
    let Some(mut j) = install::read_journal(&up.data) else {
        return;
    };
    let failed = j.phase == Phase::RolledBack;
    if failed {
        install::clear_journal(&up.data);
        tracing::warn!("the update to {} did not start; back on {}", j.to, j.from);
    } else if j.to == version() {
        if j.phase == Phase::Starting {
            tracing::info!("updated from {} to {}", j.from, j.to);
        }
        j.phase = Phase::Ok;
        if let Err(e) = install::write_journal(&up.data, &j) {
            tracing::error!("could not confirm the update: {e}");
        }
        if let Some(exe) = up.exe.clone() {
            let data = up.data.clone();
            std::thread::spawn(move || install::cleanup(&exe, &data));
        }
    } else {
        // Some other version was put here by hand meanwhile.
        install::clear_journal(&up.data);
        return;
    }
    up.lock().result = Some(json!({ "ok": !failed, "from": j.from, "to": j.to }));
}

/// Runs on the main thread after `take_restart`. Returns only if the new
/// version could not be started; this version then simply carries on.
pub fn finish_restart(st: &Shared) {
    crate::announce_sleep(st);
    std::thread::sleep(Duration::from_millis(500));
    let up = &st.update;
    let e = match &up.exe {
        Some(exe) => install::restart(exe, &up.data),
        None => "restart_failed".into(),
    };
    up.end(Some(e));
    st.notify();
}

/// Checks once a day while the user allows it.
pub async fn daily(st: Shared) {
    if !st.update.configured() {
        return;
    }
    tokio::time::sleep(Duration::from_secs(20)).await;
    loop {
        let allowed = st.lock().config.update_check == Some(true);
        let last = st.update.lock().saved.last_check;
        // A clock set back must not stop the checks for good.
        let due = now_ms().checked_sub(last).is_none_or(|d| d >= DAY_MS);
        if allowed && due {
            run_check(&st).await;
        }
        tokio::time::sleep(Duration::from_secs(10 * 60)).await;
    }
}

async fn run_check(st: &Shared) {
    if st.update.begin("checking").is_none() {
        return;
    }
    st.notify();
    let s = st.clone();
    let r = tokio::task::spawn_blocking(move || s.update.check()).await;
    let e = r.unwrap_or_else(|_| Err("unreachable".into())).err();
    if let Some(e) = &e {
        tracing::info!("update check: {e}");
    }
    st.update.end(e);
    announce(st);
    st.notify();
}

/// Tells connected phones once per version, because the settings page is
/// rarely open. They can only show it, not start it.
fn announce(st: &Shared) {
    let Some(v) = st.update.offer() else { return };
    {
        let mut g = st.update.lock();
        if g.saved.announced == v {
            return;
        }
        g.saved.announced = v.clone();
        st.update.save(&g);
    }
    tracing::info!("Dockmo {v} is available; open the settings page to update");
    st.broadcast(
        &serde_json::to_string(&ServerMsg::Notify {
            title: &format!("Dockmo {v} is ready"),
            body: "Open Dockmo's settings on your computer to update.",
            level: Default::default(),
        })
        .unwrap_or_default(),
    );
}

pub async fn api(State(st): State<Shared>, Json(b): Json<UpdateReq>) -> Response {
    if !st.update.configured() {
        return error(StatusCode::NOT_FOUND, "updates_off");
    }
    if let Some(on) = b.auto {
        let mut g = st.lock();
        g.config.update_check = Some(on);
        st.save_config(&g);
    }
    match b.action {
        // Allowing the daily check looks right away.
        None if b.auto == Some(true) => {
            tokio::spawn(async move { run_check(&st).await });
            return Json(json!({ "ok": true })).into_response();
        }
        None => {}
        Some(Action::Check) => {
            tokio::spawn(async move { run_check(&st).await });
            return Json(json!({ "ok": true })).into_response();
        }
        Some(Action::Skip) => {
            let mut g = st.update.lock();
            g.saved.skipped = b.version;
            st.update.save(&g);
        }
        Some(Action::Dismiss) => {
            let mut g = st.update.lock();
            g.result = None;
            g.error = None;
        }
        Some(Action::Install) => {
            if st.update.begin("downloading").is_none() {
                return error(StatusCode::CONFLICT, "busy");
            }
            tokio::task::spawn_blocking(move || {
                match st.update.install(&b.version, &st) {
                    Ok(()) => {
                        st.update.step(&st, "restarting");
                        // Let the settings page hear about it first.
                        std::thread::sleep(Duration::from_millis(700));
                        *st.update.restart.lock().unwrap_or_else(|e| e.into_inner()) = true;
                        st.update.restart_ready.notify_one();
                    }
                    Err(e) => {
                        tracing::warn!("update failed: {e}");
                        st.update.end(Some(e));
                        st.notify();
                    }
                }
            });
            return Json(json!({ "ok": true })).into_response();
        }
    }
    st.notify();
    Json(json!({ "ok": true })).into_response()
}
