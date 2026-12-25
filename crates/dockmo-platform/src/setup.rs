//! Putting Dockmo among the computer's normal apps, and taking it out again.
//! Per user only, no admin rights:
//!
//! - Windows: `%LOCALAPPDATA%\Programs\Dockmo`, a Start menu entry, and an
//!   entry in Settings > Apps > Installed apps with an Uninstall button.
//! - macOS: `~/Applications/Dockmo.app`, copied from the download.
//! - Linux: `~/.local/bin/dockmo` with an app menu entry and icon.

use crate::Result;
use std::path::{Path, PathBuf};

pub const APP_ID: &str = "io.github.dockmo";

/// Where the installed program goes.
pub fn installed_exe() -> Result<PathBuf> {
    imp::exe()
}

/// Is `exe` a copy that is already in its place?
pub fn is_installed(exe: &Path) -> bool {
    let same = |p: PathBuf| p.canonicalize().is_ok_and(|p| p == plain(exe));
    installed_exe().is_ok_and(same) || imp::also_installed(&plain(exe))
}

/// Can this copy be installed? On a Mac that takes the app from the download.
pub fn can_install(exe: &Path) -> bool {
    imp::source(&plain(exe)).is_some()
}

/// Copies `exe` to its place and adds the menu entry. Returns the new program.
pub fn install(exe: &Path, version: &str) -> Result<PathBuf> {
    let from = imp::source(&plain(exe)).ok_or("the Dockmo app is not next to this program")?;
    imp::install(&from, version)?;
    installed_exe()
}

/// Starts an installed copy the way a click on its icon would.
pub fn launch(exe: &Path, args: &[String]) -> Result<()> {
    imp::launch(exe, args)
}

/// What could not be removed.
#[derive(Debug, Default)]
pub struct Left {
    /// A program file outside the place `install` uses: the user's to delete.
    pub program: Option<PathBuf>,
    pub errors: Vec<String>,
}

/// Removes the installed program and its entries. `exe` is the running
/// program; a copy that was never installed is left alone and reported.
pub fn uninstall(exe: &Path) -> Left {
    let exe = plain(exe);
    let mut left = Left::default();
    if !is_installed(&exe) {
        left.program = Some(exe.clone());
    }
    if let Err(e) = imp::uninstall(&exe) {
        left.errors.push(e);
    }
    left
}

/// Asks a yes/no question in a window, where the system has a simple one.
pub fn ask(title: &str, text: &str) -> bool {
    imp::ask(title, text)
}

fn plain(p: &Path) -> PathBuf {
    p.canonicalize().unwrap_or_else(|_| p.to_path_buf())
}

#[allow(dead_code)]
fn home() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or_else(|| "HOME is not set".to_string())
}

fn io<T>(what: &Path, r: std::io::Result<T>) -> Result<T> {
    r.map_err(|e| format!("{}: {e}", what.display()))
}

/// Copies the content only. A plain copy would bring the "downloaded from the
/// internet" mark along, and the user has already allowed this program.
fn copy(from: &Path, to: &Path) -> Result<()> {
    let data = io(from, std::fs::read(from))?;
    io(to, std::fs::write(to, data))?;
    #[cfg(unix)]
    io(
        to,
        std::fs::metadata(from).and_then(|m| std::fs::set_permissions(to, m.permissions())),
    )?;
    Ok(())
}

#[allow(dead_code)]
fn write(path: &Path, data: &[u8]) -> Result<()> {
    if let Some(dir) = path.parent() {
        io(dir, std::fs::create_dir_all(dir))?;
    }
    io(path, std::fs::write(path, data))
}

/// Deletes a file; one that isn't there is fine.
#[allow(dead_code)]
fn remove(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", path.display()))
        }
        _ => Ok(()),
    }
}

/// Runs every step, then reports the first problem.
#[allow(dead_code)]
fn all(steps: impl IntoIterator<Item = Result<()>>) -> Result<()> {
    let done: Vec<_> = steps.into_iter().collect();
    done.into_iter().collect()
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    use std::process::Command;

    fn bundle() -> Result<PathBuf> {
        Ok(home()?.join("Applications/Dockmo.app"))
    }
    pub fn exe() -> Result<PathBuf> {
        Ok(bundle()?.join("Contents/MacOS/dockmo"))
    }
    fn is_ours(app: &Path) -> bool {
        std::fs::read_to_string(app.join("Contents/Info.plist"))
            .is_ok_and(|s| s.contains(&format!("<string>{APP_ID}</string>")))
    }
    /// The app a program is part of: `X.app/Contents/MacOS/dockmo`.
    fn app_of(exe: &Path) -> Option<PathBuf> {
        let app = exe.parent()?.parent()?.parent()?;
        (exe.ends_with("Contents/MacOS/dockmo") && is_ours(app)).then(|| app.to_path_buf())
    }
    /// Dragged to the Applications folder by hand.
    pub fn also_installed(exe: &Path) -> bool {
        app_of(exe).is_some_and(|a| a.parent() == Some(Path::new("/Applications")))
    }
    pub fn source(exe: &Path) -> Option<PathBuf> {
        let beside = || Some(exe.parent()?.join("Dockmo.app")).filter(|a| is_ours(a));
        app_of(exe).or_else(beside)
    }
    fn copy_dir(from: &Path, to: &Path) -> Result<()> {
        io(to, std::fs::create_dir_all(to))?;
        for e in io(from, std::fs::read_dir(from))? {
            let e = io(from, e)?;
            let to = to.join(e.file_name());
            if io(from, e.file_type())?.is_dir() {
                copy_dir(&e.path(), &to)?;
            } else {
                copy(&e.path(), &to)?;
            }
        }
        Ok(())
    }
    pub fn install(from: &Path, _version: &str) -> Result<()> {
        let app = bundle()?;
        if app == from {
            return Ok(());
        }
        if app.exists() && !is_ours(&app) {
            return Err(format!("{} is some other app", app.display()));
        }
        let new = app.with_file_name(".Dockmo.app.new");
        let _ = std::fs::remove_dir_all(&new);
        copy_dir(from, &new)?;
        if app.exists() {
            io(&app, std::fs::remove_dir_all(&app))?;
        }
        io(&app, std::fs::rename(&new, &app))
    }
    pub fn launch(exe: &Path, args: &[String]) -> Result<()> {
        // Through the system, so macOS sees Dockmo itself and not whatever
        // started it (a terminal, say) when it asks for permissions. That
        // drops the environment, so not when it carries a setting.
        if let (Some(app), None) = (app_of(exe), std::env::var_os("DOCKMO_HOME")) {
            let ok = Command::new("open")
                .arg("-n")
                .arg(&app)
                .arg("--args")
                .args(args)
                .status()
                .is_ok_and(|s| s.success());
            if ok {
                return Ok(());
            }
        }
        super::spawn(exe, args)
    }
    pub fn uninstall(exe: &Path) -> Result<()> {
        let mut apps = vec![bundle()?];
        if also_installed(exe) {
            apps.extend(app_of(exe));
        }
        apps.retain(|a| is_ours(a));
        if !apps.is_empty() {
            // Takes Dockmo off the Accessibility list and the like. Needs the
            // app to still be there.
            let _ = Command::new("tccutil")
                .args(["reset", "All", APP_ID])
                .output();
        }
        all(apps
            .iter()
            .map(|a| io(a, std::fs::remove_dir_all(a)))
            .collect::<Vec<_>>())
    }
    pub fn ask(_: &str, _: &str) -> bool {
        false
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::*;

    const ICON: &[u8] = include_bytes!("../../../brand/icon-pc.svg");

    fn data() -> Result<PathBuf> {
        std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map_or_else(|| home().map(|h| h.join(".local/share")), Ok)
    }
    fn entry() -> Result<PathBuf> {
        Ok(data()?.join(format!("applications/{APP_ID}.desktop")))
    }
    fn icon() -> Result<PathBuf> {
        Ok(data()?.join(format!("icons/hicolor/scalable/apps/{APP_ID}.svg")))
    }
    pub fn exe() -> Result<PathBuf> {
        Ok(home()?.join(".local/bin/dockmo"))
    }
    pub fn also_installed(_: &Path) -> bool {
        false
    }
    pub fn source(exe: &Path) -> Option<PathBuf> {
        Some(exe.to_path_buf())
    }
    pub fn install(from: &Path, _version: &str) -> Result<()> {
        let to = exe()?;
        if let Some(dir) = to.parent() {
            io(dir, std::fs::create_dir_all(dir))?;
        }
        if plain(&to) != plain(from) {
            let new = to.with_file_name("dockmo.new");
            copy(from, &new)?;
            io(&to, std::fs::rename(&new, &to))?;
        }
        write(&icon()?, ICON)?;
        write(&entry()?, menu_entry(&to).as_bytes())
    }
    fn menu_entry(exe: &Path) -> String {
        let exe = crate::autostart::desktop_arg(&exe.to_string_lossy());
        format!(
            "[Desktop Entry]\nType=Application\nName=Dockmo\nComment=Touch dock for your computer\nExec={exe}\nIcon={APP_ID}\nTerminal=false\nCategories=Utility;\nActions=uninstall;\n\n[Desktop Action uninstall]\nName=Uninstall Dockmo\nExec={exe} --uninstall\n"
        )
    }
    pub fn launch(exe: &Path, args: &[String]) -> Result<()> {
        super::spawn(exe, args)
    }
    pub fn uninstall(_: &Path) -> Result<()> {
        let exe = exe()?;
        all([
            remove(&entry()?),
            remove(&icon()?),
            remove(&exe.with_file_name("dockmo.old")),
            remove(&exe),
        ])
    }
    pub fn ask(_: &str, _: &str) -> bool {
        false
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        #[test]
        fn menu_entry_quotes_the_path() {
            let e = menu_entry(Path::new("/home/a b/.local/bin/dockmo"));
            assert!(e.contains("Exec=\"/home/a b/.local/bin/dockmo\"\n"));
            assert!(e.ends_with("Exec=\"/home/a b/.local/bin/dockmo\" --uninstall\n"));
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    use windows::core::{Interface, HSTRING};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, IPersistFile, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::Win32::UI::WindowsAndMessaging::{
        MessageBoxW, IDYES, MB_DEFBUTTON2, MB_ICONQUESTION, MB_SETFOREGROUND, MB_YESNO,
    };

    const ICON: &[u8] = include_bytes!("../../../brand/dockmo.ico");
    const NO_WINDOW: u32 = 0x0800_0000;
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\Dockmo";

    fn known(var: &str) -> Result<PathBuf> {
        std::env::var_os(var)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .ok_or_else(|| format!("{var} is not set"))
    }
    fn dir() -> Result<PathBuf> {
        Ok(known("LOCALAPPDATA")?.join(r"Programs\Dockmo"))
    }
    fn shortcut() -> Result<PathBuf> {
        Ok(known("APPDATA")?.join(r"Microsoft\Windows\Start Menu\Programs\Dockmo.lnk"))
    }
    pub fn exe() -> Result<PathBuf> {
        Ok(dir()?.join("dockmo.exe"))
    }
    pub fn also_installed(_: &Path) -> bool {
        false
    }
    pub fn source(exe: &Path) -> Option<PathBuf> {
        Some(exe.to_path_buf())
    }
    fn reg(args: &[&str]) -> bool {
        Command::new("reg")
            .args(args)
            .creation_flags(NO_WINDOW)
            .output()
            .is_ok_and(|o| o.status.success())
    }
    pub fn install(from: &Path, version: &str) -> Result<()> {
        let (dir, to) = (dir()?, exe()?);
        io(&dir, std::fs::create_dir_all(&dir))?;
        if plain(&to) != plain(from) {
            let new = to.with_file_name("dockmo.new.exe");
            copy(from, &new)?;
            // A program that is just closing can hold its file for a moment.
            let mut r = std::fs::rename(&new, &to);
            for _ in 0..25 {
                if r.is_ok() {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(200));
                r = std::fs::rename(&new, &to);
            }
            io(&to, r)?;
        }
        let icon = dir.join("dockmo.ico");
        write(&icon, ICON)?;
        link(&to, &icon)?;
        let quoted = format!("\"{}\"", to.display());
        let size = std::fs::metadata(&to).map_or(0, |m| m.len() / 1024);
        let text = [
            ("DisplayName", "Dockmo".to_string()),
            ("DisplayVersion", version.to_string()),
            ("Publisher", "Dockmo".to_string()),
            ("DisplayIcon", icon.display().to_string()),
            ("InstallLocation", dir.display().to_string()),
            ("UninstallString", format!("{quoted} --uninstall --ask")),
            ("QuietUninstallString", format!("{quoted} --uninstall")),
        ];
        let number = [
            ("NoModify", 1),
            ("NoRepair", 1),
            ("EstimatedSize", size as u32),
        ];
        let ok = text
            .iter()
            .all(|(k, v)| reg(&["add", KEY, "/v", k, "/t", "REG_SZ", "/d", v, "/f"]))
            && number.iter().all(|(k, v)| {
                let v = v.to_string();
                reg(&["add", KEY, "/v", k, "/t", "REG_DWORD", "/d", &v, "/f"])
            });
        if ok {
            Ok(())
        } else {
            Err("couldn't add Dockmo to the list of installed apps".into())
        }
    }
    fn link(to: &Path, icon: &Path) -> Result<()> {
        let path = shortcut()?;
        if let Some(d) = path.parent() {
            io(d, std::fs::create_dir_all(d))?;
        }
        // SAFETY: plain COM calls on this thread; every string outlives its call.
        let make = || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            l.SetPath(&HSTRING::from(to))?;
            l.SetIconLocation(&HSTRING::from(icon), 0)?;
            l.SetDescription(&HSTRING::from("Touch dock for your computer"))?;
            l.cast::<IPersistFile>()?
                .Save(&HSTRING::from(path.as_path()), true)
        };
        make().map_err(|e: windows::core::Error| format!("couldn't make the Start menu entry: {e}"))
    }
    pub fn launch(exe: &Path, args: &[String]) -> Result<()> {
        super::spawn(exe, args)
    }
    pub fn uninstall(running: &Path) -> Result<()> {
        let (dir, exe) = (dir()?, exe()?);
        let mut steps = vec![remove(&shortcut()?)];
        if reg(&["query", KEY]) && !reg(&["delete", KEY, "/f"]) {
            steps.push(Err("couldn't leave the list of installed apps".into()));
        }
        for f in ["dockmo.ico", "dockmo.old.exe", "dockmo.new.exe"] {
            steps.push(remove(&dir.join(f)));
        }
        if exe.canonicalize().is_ok_and(|p| p == running) {
            // A running program can't delete itself: a hidden command line
            // does it once this process is gone. The path goes in through the
            // environment, so nothing in it is read as a command.
            let r = Command::new("cmd")
                .raw_arg(r#"/V:OFF /D /C "for /L %i in (1,1,30) do @(ping -n 2 127.0.0.1 >nul & del /f /q "%DOCKMO_DIR%\dockmo.exe" 2>nul & if not exist "%DOCKMO_DIR%\dockmo.exe" (rmdir "%DOCKMO_DIR%" 2>nul & exit))""#)
                .env("DOCKMO_DIR", &dir)
                .current_dir(std::env::temp_dir())
                .creation_flags(NO_WINDOW)
                .spawn();
            steps.push(io(&exe, r.map(|_| ())));
        } else {
            steps.push(remove(&exe));
            // Fails if the user keeps something in there, which is right.
            let _ = std::fs::remove_dir(&dir);
        }
        all(steps)
    }
    pub fn ask(title: &str, text: &str) -> bool {
        let style = MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2 | MB_SETFOREGROUND;
        // SAFETY: both strings live until the window is closed.
        unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), style) == IDYES }
    }
}

fn spawn(exe: &Path, args: &[String]) -> Result<()> {
    use std::process::{Command, Stdio};
    let mut cmd = Command::new(exe);
    cmd.args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        // Its own group: closing the terminal must not end it.
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    io(exe, cmd.spawn().map(|_| ()))
}
