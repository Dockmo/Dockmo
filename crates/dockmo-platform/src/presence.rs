//! Where the mouse pointer is and how long the PC has been idle, for the
//! Deskbot and Petdesk widgets. Reads only: no clicks, no keys, no windows.
//!
//! - Windows: `GetCursorPos`, `GetLastInputInfo`.
//! - macOS: Quartz event location and seconds since the last input event
//!   (neither needs the Accessibility or Input Monitoring permission).
//! - Linux: X11, or Hyprland and GNOME through their own interfaces. Other
//!   Wayland desktops don't tell programs where the pointer is.

/// Pointer position over all screens together, 0..1 from the top left, and
/// the width of that area divided by its height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pointer {
    pub x: f64,
    pub y: f64,
    pub aspect: f64,
}

impl Pointer {
    /// From a point and the bounds (left, top, width, height), same units.
    #[allow(dead_code)]
    fn within(px: f64, py: f64, (l, t, w, h): (f64, f64, f64, f64)) -> Option<Self> {
        (w >= 1.0 && h >= 1.0).then(|| Self {
            x: ((px - l) / w).clamp(0.0, 1.0),
            y: ((py - t) / h).clamp(0.0, 1.0),
            aspect: w / h,
        })
    }
}

/// Keeps whatever connection the system needs between readings.
#[derive(Default)]
pub struct Presence(imp::State);

impl Presence {
    pub fn pointer(&mut self) -> Option<Pointer> {
        imp::pointer(&mut self.0)
    }

    /// Seconds since the last key press, click or mouse move.
    pub fn idle_s(&mut self) -> Option<u64> {
        imp::idle_s(&mut self.0)
    }
}

#[cfg(target_os = "linux")]
mod imp {
    use super::Pointer;
    use crate::run;
    use std::time::{Duration, Instant};
    use x11rb::connection::Connection;
    use x11rb::protocol::screensaver::ConnectionExt as _;
    use x11rb::protocol::xproto::ConnectionExt as _;
    use x11rb::rust_connection::RustConnection;

    #[derive(Default)]
    pub struct State {
        x11: Option<(RustConnection, usize)>,
        x11_retry: Option<Instant>,
        gnome: Option<zbus::blocking::Connection>,
    }

    fn wayland() -> bool {
        std::env::var_os("WAYLAND_DISPLAY").is_some()
    }

    fn x11(s: &mut State) -> Option<&(RustConnection, usize)> {
        // Under Wayland, X only sees the pointer over X windows: not usable.
        if wayland() || std::env::var_os("DISPLAY").is_none() {
            return None;
        }
        if s.x11.is_none() {
            if s.x11_retry
                .is_some_and(|t| t.elapsed() < Duration::from_secs(30))
            {
                return None;
            }
            s.x11_retry = Some(Instant::now());
            s.x11 = x11rb::connect(None).ok();
        }
        s.x11.as_ref()
    }

    pub fn pointer(s: &mut State) -> Option<Pointer> {
        if std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some() {
            return hyprland();
        }
        let (conn, n) = x11(s)?;
        let screen = &conn.setup().roots[*n];
        let root = screen.root;
        // Asked each time, because plugging in a screen changes it.
        let read = || {
            let p = conn.query_pointer(root).ok()?.reply().ok()?;
            let g = conn.get_geometry(root).ok()?.reply().ok()?;
            Some((p, g))
        };
        let Some((p, g)) = read() else {
            s.x11 = None; // the X server went away
            return None;
        };
        Pointer::within(
            p.root_x.into(),
            p.root_y.into(),
            (0.0, 0.0, g.width.into(), g.height.into()),
        )
    }

    fn hyprland() -> Option<Pointer> {
        let at: serde_json::Value =
            serde_json::from_str(&run("hyprctl", &["cursorpos", "-j"])?).ok()?;
        let screens: serde_json::Value =
            serde_json::from_str(&run("hyprctl", &["monitors", "-j"])?).ok()?;
        let n = |v: &serde_json::Value, k: &str| v.get(k)?.as_f64();
        let mut b: Option<(f64, f64, f64, f64)> = None;
        for m in screens.as_array()? {
            let scale = n(m, "scale").filter(|s| *s > 0.0).unwrap_or(1.0);
            let (l, t) = (n(m, "x")?, n(m, "y")?);
            let (r, d) = (l + n(m, "width")? / scale, t + n(m, "height")? / scale);
            b = Some(b.map_or((l, t, r, d), |o| {
                (o.0.min(l), o.1.min(t), o.2.max(r), o.3.max(d))
            }));
        }
        let (l, t, r, d) = b?;
        Pointer::within(n(&at, "x")?, n(&at, "y")?, (l, t, r - l, d - t))
    }

    pub fn idle_s(s: &mut State) -> Option<u64> {
        if let Some((conn, n)) = x11(s) {
            let root = conn.setup().roots[*n].root;
            let info = conn.screensaver_query_info(root).ok()?.reply().ok()?;
            return Some(u64::from(info.ms_since_user_input) / 1000);
        }
        if !wayland() {
            return None;
        }
        // GNOME on Wayland.
        if s.gnome.is_none() {
            s.gnome = zbus::blocking::Connection::session().ok();
        }
        let ms: u64 = s
            .gnome
            .as_ref()?
            .call_method(
                Some("org.gnome.Mutter.IdleMonitor"),
                "/org/gnome/Mutter/IdleMonitor/Core",
                Some("org.gnome.Mutter.IdleMonitor"),
                "GetIdletime",
                &(),
            )
            .ok()?
            .body()
            .deserialize()
            .ok()?;
        Some(ms / 1000)
    }
}

#[cfg(target_os = "macos")]
mod imp {
    use super::Pointer;
    use std::ffi::c_void;

    pub type State = ();

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Point {
        x: f64,
        y: f64,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Rect {
        origin: Point,
        w: f64,
        h: f64,
    }

    #[link(name = "ApplicationServices", kind = "framework")]
    extern "C" {
        fn CGEventCreate(source: *const c_void) -> *const c_void;
        fn CGEventGetLocation(event: *const c_void) -> Point;
        fn CGGetActiveDisplayList(max: u32, ids: *mut u32, count: *mut u32) -> i32;
        fn CGDisplayBounds(id: u32) -> Rect;
        fn CGEventSourceSecondsSinceLastEventType(state: i32, kind: u32) -> f64;
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFRelease(p: *const c_void);
    }

    /// kCGEventSourceStateCombinedSessionState and kCGAnyInputEventType.
    const SESSION: i32 = 0;
    const ANY_INPUT: u32 = u32::MAX;

    pub fn pointer(_: &mut State) -> Option<Pointer> {
        // SAFETY: plain Quartz calls with owned buffers; the event is released.
        unsafe {
            let e = CGEventCreate(std::ptr::null());
            if e.is_null() {
                return None;
            }
            let p = CGEventGetLocation(e);
            CFRelease(e);
            let mut ids = [0u32; 16];
            let mut n = 0u32;
            if CGGetActiveDisplayList(ids.len() as u32, ids.as_mut_ptr(), &mut n) != 0 || n == 0 {
                return None;
            }
            let (mut l, mut t, mut r, mut d) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
            for id in &ids[..(n as usize).min(ids.len())] {
                let b = CGDisplayBounds(*id);
                l = l.min(b.origin.x);
                t = t.min(b.origin.y);
                r = r.max(b.origin.x + b.w);
                d = d.max(b.origin.y + b.h);
            }
            Pointer::within(p.x, p.y, (l, t, r - l, d - t))
        }
    }

    pub fn idle_s(_: &mut State) -> Option<u64> {
        // SAFETY: takes and returns plain numbers.
        let s = unsafe { CGEventSourceSecondsSinceLastEventType(SESSION, ANY_INPUT) };
        (s.is_finite() && s >= 0.0).then_some(s as u64)
    }
}

#[cfg(windows)]
mod imp {
    use super::Pointer;
    use windows::Win32::Foundation::POINT;
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use windows::Win32::UI::WindowsAndMessaging::{
        GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
        SM_YVIRTUALSCREEN,
    };

    pub type State = ();

    pub fn pointer(_: &mut State) -> Option<Pointer> {
        let mut p = POINT::default();
        // SAFETY: plain Win32 calls with an owned struct. Fails while the PC
        // is locked, which reads as "no pointer".
        let area = unsafe {
            GetCursorPos(&mut p).ok()?;
            (
                f64::from(GetSystemMetrics(SM_XVIRTUALSCREEN)),
                f64::from(GetSystemMetrics(SM_YVIRTUALSCREEN)),
                f64::from(GetSystemMetrics(SM_CXVIRTUALSCREEN)),
                f64::from(GetSystemMetrics(SM_CYVIRTUALSCREEN)),
            )
        };
        Pointer::within(p.x.into(), p.y.into(), area)
    }

    pub fn idle_s(_: &mut State) -> Option<u64> {
        let mut i = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: cbSize is set as the call requires.
        let now = unsafe {
            if !GetLastInputInfo(&mut i).as_bool() {
                return None;
            }
            GetTickCount()
        };
        // The tick counter wraps after 49 days.
        Some(u64::from(now.wrapping_sub(i.dwTime)) / 1000)
    }
}

#[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
mod imp {
    pub type State = ();
    pub fn pointer(_: &mut State) -> Option<super::Pointer> {
        None
    }
    pub fn idle_s(_: &mut State) -> Option<u64> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_is_relative_to_all_screens() {
        // A second screen to the left gives negative coordinates.
        let p = Pointer::within(0.0, 540.0, (-1920.0, 0.0, 3840.0, 1080.0)).unwrap();
        assert_eq!((p.x, p.y), (0.5, 0.5));
        assert!(p.aspect > 3.5);
        let p = Pointer::within(9999.0, -5.0, (0.0, 0.0, 100.0, 100.0)).unwrap();
        assert_eq!((p.x, p.y), (1.0, 0.0));
        assert!(Pointer::within(0.0, 0.0, (0.0, 0.0, 0.0, 0.0)).is_none());
    }
}
