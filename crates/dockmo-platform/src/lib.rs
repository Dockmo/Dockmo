//! Dockmo OS layer. Everything that touches the operating system lives here,
//! behind small, plain functions, so the rest of Dockmo stays portable.

pub mod active;
pub mod audio;
pub mod autostart;
pub mod consent;
pub mod gpu;
pub mod input;
pub mod launch;
#[cfg(target_os = "macos")]
mod mac_audio;
pub mod media;
pub mod monitor;
pub mod ping;
pub mod presence;
pub mod processes;
pub mod setup;
#[cfg(windows)]
mod win;
#[cfg(windows)]
mod win_audio;

pub type Result<T> = std::result::Result<T, String>;

/// Runs a program and returns trimmed stdout if it succeeded.
#[allow(dead_code)]
pub(crate) fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new(cmd).args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}
