//! Which app is in front on the PC, for rules ("switch to the OBS page when
//! OBS is in front"). Returns the program's name only, never window titles.
//!
//! - Windows: foreground window's process image name.
//! - macOS: `lsappinfo` (no Accessibility permission needed).
//! - Linux: X11 via `xprop`, Hyprland via `hyprctl`. Other Wayland desktops
//!   don't expose this, so rules on app focus don't fire there.

/// Name of the app in front, e.g. "obs64.exe", "Safari", "code".
pub fn active_app() -> Option<String> {
    imp::active_app().filter(|s| !s.is_empty())
}

#[cfg(target_os = "linux")]
mod imp {
    use crate::run;

    pub fn active_app() -> Option<String> {
        x11().or_else(hyprland)
    }

    fn x11() -> Option<String> {
        std::env::var_os("DISPLAY")?;
        let root = run("xprop", &["-root", "_NET_ACTIVE_WINDOW"])?;
        let id = root.rsplit(' ').next()?.trim();
        if !id.starts_with("0x") || id == "0x0" {
            return None;
        }
        let pid_line = run("xprop", &["-id", id, "_NET_WM_PID"])?;
        let pid: u32 = pid_line.rsplit(' ').next()?.trim().parse().ok()?;
        comm(pid)
    }

    fn hyprland() -> Option<String> {
        std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")?;
        let j: serde_json::Value =
            serde_json::from_str(&run("hyprctl", &["activewindow", "-j"])?).ok()?;
        let pid = j.get("pid")?.as_u64()? as u32;
        comm(pid)
    }

    fn comm(pid: u32) -> Option<String> {
        let s = std::fs::read_to_string(format!("/proc/{pid}/comm")).ok()?;
        Some(s.trim().to_string())
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use crate::run;

    pub fn active_app() -> Option<String> {
        let asn = run("lsappinfo", &["front"])?;
        let out = run("lsappinfo", &["info", "-only", "name", asn.trim()])?;
        // "LSDisplayName"="Safari"
        let v = out.split_once('=')?.1.trim().trim_matches('"');
        Some(v.to_string())
    }
}

#[cfg(windows)]
mod imp {
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    pub fn active_app() -> Option<String> {
        // SAFETY: plain Win32 calls with owned buffers; the handle is closed.
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return None;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return None;
            }
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let r = QueryFullProcessImageNameW(
                h,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            );
            let _ = CloseHandle(h);
            r.ok()?;
            let path = String::from_utf16_lossy(&buf[..len as usize]);
            path.rsplit('\\').next().map(str::to_string)
        }
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod imp {
    pub fn active_app() -> Option<String> {
        None
    }
}
