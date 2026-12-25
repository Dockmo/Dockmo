//! `dockmo --install` and `dockmo --uninstall`, used by the install scripts,
//! the Windows list of installed apps and the Linux app menu.

use crate::hook;
use dockmo_platform::setup as os;
use dockmo_server::{setup, update};

const STILL_RUNNING: &str =
    "Dockmo is running and didn't quit. Quit it from its tray or menu-bar icon, then try again.";

fn fail(why: &str) -> ! {
    eprintln!("{why}");
    std::process::exit(1);
}

fn own_exe() -> std::path::PathBuf {
    std::env::current_exe().unwrap_or_else(|e| fail(&format!("can't find Dockmo's own path: {e}")))
}

/// Options after `--install` go to the installed copy.
pub fn install(args: Vec<String>) -> ! {
    if hook::quit_running().is_err() {
        fail(STILL_RUNNING);
    }
    let exe = os::install(&own_exe(), update::version())
        .unwrap_or_else(|e| fail(&format!("Dockmo could not be installed: {e}")));
    println!("Installed: {}", exe.display());
    if let Err(e) = setup::start_installed(&exe, &args) {
        fail(&format!("Dockmo is installed but didn't start: {e}"));
    }
    println!("Dockmo is starting. Its settings page opens in your browser.");
    std::process::exit(0);
}

pub fn uninstall(args: Vec<String>) -> ! {
    let has = |a: &str| args.iter().any(|x| x == a);
    let settings = has("--delete-settings")
        || has("--ask")
            && os::ask(
                "Uninstall Dockmo",
                "Also delete your Dockmo settings?\n\nThat is your layouts, paired phones, saved passwords and add-ons. It can't be undone.\n\nChoose No to keep them for next time.",
            );
    if hook::quit_running().is_err() {
        fail(STILL_RUNNING);
    }
    let data = dockmo_core::config::data_dir();
    let mut errors = setup::disconnect(&data);
    let left = setup::remove_files(&own_exe(), &data, settings);
    errors.extend(left.errors);
    for e in &errors {
        eprintln!("Could not remove: {e}");
    }
    println!("Dockmo is removed from this computer.");
    if let Some(p) = left.program {
        println!("You can delete this program yourself: {}", p.display());
    }
    if data.exists() {
        println!("Your settings are still in: {}", data.display());
    }
    std::process::exit(if errors.is_empty() { 0 } else { 1 });
}
