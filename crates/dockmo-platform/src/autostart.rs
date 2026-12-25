//! Start Dockmo when the user signs in. Per user only, no admin rights:
//! Windows uses the HKCU Run key, macOS a LaunchAgent, Linux an XDG autostart
//! entry. The started copy gets `--no-open` so no browser tab pops up.

use crate::Result;
use std::path::{Path, PathBuf};

/// Whether Dockmo is set to start at sign-in.
pub fn enabled() -> bool {
    imp::enabled()
}

/// Turn start at sign-in on or off for the running executable.
pub fn set(on: bool) -> Result<()> {
    let exe = std::env::current_exe().map_err(|e| format!("can't find Dockmo's own path: {e}"))?;
    if on {
        imp::enable(&exe)
    } else {
        imp::disable()
    }
}

#[allow(dead_code)]
fn home() -> Result<PathBuf> {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "HOME is not set".to_string())
}

#[allow(dead_code)]
fn write_file(path: &Path, body: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::write(path, body).map_err(|e| e.to_string())
}

#[allow(dead_code)]
fn remove(path: &Path) -> Result<()> {
    match std::fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.to_string()),
    }
}

/// XML text escaping for the LaunchAgent plist.
#[allow(dead_code)]
fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// Quote one argument for a .desktop Exec line (XDG Desktop Entry spec).
#[allow(dead_code)]
pub(crate) fn desktop_arg(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' | '`' | '$' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            // A literal % must be doubled in Exec.
            '%' => out.push_str("%%"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

#[allow(dead_code)]
fn plist(exe: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>io.github.dockmo</string>
  <key>ProgramArguments</key>
  <array><string>{}</string><string>--no-open</string></array>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#,
        xml(exe)
    )
}

#[allow(dead_code)]
fn desktop(exe: &str) -> String {
    format!(
        "[Desktop Entry]\nType=Application\nName=Dockmo\nComment=Touch dock for your computer\nExec={} --no-open\nX-GNOME-Autostart-enabled=true\nTerminal=false\n",
        desktop_arg(exe)
    )
}

#[cfg(target_os = "macos")]
mod imp {
    use super::*;
    fn path() -> Result<PathBuf> {
        Ok(home()?.join("Library/LaunchAgents/io.github.dockmo.plist"))
    }
    pub fn enabled() -> bool {
        path().map(|p| p.exists()).unwrap_or(false)
    }
    pub fn enable(exe: &Path) -> Result<()> {
        write_file(&path()?, &plist(&exe.to_string_lossy()))
    }
    pub fn disable() -> Result<()> {
        remove(&path()?)
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod imp {
    use super::*;
    fn path() -> Result<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map_or_else(|| home().map(|h| h.join(".config")), Ok)?;
        Ok(base.join("autostart/dockmo.desktop"))
    }
    pub fn enabled() -> bool {
        path().map(|p| p.exists()).unwrap_or(false)
    }
    pub fn enable(exe: &Path) -> Result<()> {
        write_file(&path()?, &desktop(&exe.to_string_lossy()))
    }
    pub fn disable() -> Result<()> {
        remove(&path()?)
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    /// Don't flash a console window when running reg.exe.
    const NO_WINDOW: u32 = 0x0800_0000;
    fn reg(args: &[&str]) -> bool {
        Command::new("reg")
            .args(args)
            .creation_flags(NO_WINDOW)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    const KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    pub fn enabled() -> bool {
        reg(&["query", KEY, "/v", "Dockmo"])
    }
    pub fn enable(exe: &Path) -> Result<()> {
        let exe = exe.to_string_lossy();
        if exe.contains('"') {
            return Err("unexpected quote in Dockmo's path".into());
        }
        let value = format!("\"{exe}\" --no-open");
        let ok = reg(&[
            "add", KEY, "/v", "Dockmo", "/t", "REG_SZ", "/d", &value, "/f",
        ]);
        if ok {
            Ok(())
        } else {
            Err("couldn't write the Windows start-up entry".into())
        }
    }
    pub fn disable() -> Result<()> {
        if !enabled() {
            return Ok(());
        }
        let ok = reg(&["delete", KEY, "/v", "Dockmo", "/f"]);
        if ok {
            Ok(())
        } else {
            Err("couldn't remove the Windows start-up entry".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plist_escapes_path() {
        let p = plist("/Applications/A&B <x>/dockmo");
        assert!(p.contains("<string>/Applications/A&amp;B &lt;x&gt;/dockmo</string>"));
        assert!(p.contains("<string>--no-open</string>"));
    }

    #[test]
    fn desktop_quotes_exec() {
        let d = desktop("/home/me/My Apps/$x%\"dockmo");
        assert!(d.contains("Exec=\"/home/me/My Apps/\\$x%%\\\"dockmo\" --no-open\n"));
    }
}
