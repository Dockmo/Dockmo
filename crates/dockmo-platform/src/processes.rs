//! Process list and ending a process.
//!
//! Listing uses sysinfo on every OS. Ending a process is refused for Dockmo
//! itself, PID 0/1 and a short list of system processes whose loss would
//! crash or log out the session. A process is named by PID, name and start
//! time together, so a PID that was reused by another program is never hit.

use crate::Result;
use serde::Serialize;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct Proc {
    pub pid: u32,
    pub name: String,
    /// Share of the whole machine, 0..100.
    pub cpu: f32,
    /// Resident memory in bytes.
    pub mem: u64,
    /// Start time in seconds since the epoch; part of the identity.
    pub start: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortBy {
    Cpu,
    Mem,
}

/// Lower-case names that are never ended. Ending them crashes the system,
/// logs the user out, or kills the desktop with no way back from the phone.
const PROTECTED: &[&str] = &[
    // Windows
    "system",
    "system idle process",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "lsaiso.exe",
    "svchost.exe",
    "dwm.exe",
    "fontdrvhost.exe",
    "memory compression",
    // macOS
    "kernel_task",
    "launchd",
    "windowserver",
    "loginwindow",
    "logind",
    "opendirectoryd",
    // Linux
    "init",
    "systemd",
    "systemd-logind",
    "systemd-journald",
    "dbus-daemon",
    "dbus-broker",
    "xorg",
    "xwayland",
    "gnome-shell",
    "kwin_wayland",
    "kwin_x11",
    "plasmashell",
    "pipewire",
    "wireplumber",
    "sddm",
    "gdm",
    "gdm3",
    "lightdm",
    "kthreadd",
];

pub fn is_protected(pid: u32, name: &str) -> bool {
    pid <= 1
        || (cfg!(windows) && pid == 4)
        || pid == std::process::id()
        || PROTECTED.contains(&name.to_ascii_lowercase().as_str())
        || name.to_ascii_lowercase().starts_with("dockmo")
}

pub struct Processes {
    sys: Option<System>,
    cores: f32,
}

impl Default for Processes {
    fn default() -> Self {
        Self::new()
    }
}

impl Processes {
    pub fn new() -> Self {
        let cores = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1) as f32;
        Self {
            sys: System::new().ok(),
            cores,
        }
    }

    fn refresh(&mut self) {
        let Some(sys) = self.sys.as_mut() else { return };
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .without_tasks(),
        );
    }

    /// All processes, sorted, at most `limit`. CPU needs two calls some time
    /// apart; the first call reports 0 for every process.
    pub fn list(&mut self, sort: SortBy, limit: usize) -> (Vec<Proc>, usize) {
        self.refresh();
        let Some(sys) = self.sys.as_ref() else {
            return (Vec::new(), 0);
        };
        let mut v: Vec<Proc> = sys
            .processes()
            .values()
            // Linux threads show up as processes; skip them.
            .filter(|p| p.thread_kind().is_none())
            .map(|p| Proc {
                pid: p.pid().as_u32(),
                name: p.name().to_string_lossy().into_owned(),
                cpu: ((p.cpu_usage() / self.cores) * 10.0).round() / 10.0,
                mem: p.memory(),
                start: p.start_time(),
            })
            .collect();
        let total = v.len();
        sort_procs(&mut v, sort);
        v.truncate(limit);
        (v, total)
    }

    /// Ends a process: asks it to close first (SIGTERM on Unix), then forces
    /// it after a short wait if it is still running.
    pub fn end(&mut self, pid: u32, name: &str, start: u64) -> Result<()> {
        if is_protected(pid, name) {
            return Err("protected".into());
        }
        let p = Pid::from_u32(pid);
        let sys = self.sys.as_mut().ok_or("not_found")?;
        sys.refresh_processes_specifics(
            ProcessesToUpdate::Some(&[p]),
            true,
            ProcessRefreshKind::nothing(),
        );
        let proc_ = sys.process(p).ok_or("not_found")?;
        if proc_.name().to_string_lossy() != name || proc_.start_time() != start {
            return Err("not_found".into());
        }
        if is_protected(pid, &proc_.name().to_string_lossy()) {
            return Err("protected".into());
        }
        // Graceful first where the OS has it.
        if proc_.kill_with(sysinfo::Signal::Term) == Some(true) {
            for _ in 0..15 {
                std::thread::sleep(std::time::Duration::from_millis(100));
                sys.refresh_processes_specifics(
                    ProcessesToUpdate::Some(&[p]),
                    true,
                    ProcessRefreshKind::nothing(),
                );
                match sys.process(p) {
                    None => return Ok(()),
                    Some(q) if q.start_time() != start => return Ok(()),
                    _ => {}
                }
            }
        }
        match sys.process(p) {
            None => Ok(()),
            Some(q) if q.kill() => Ok(()),
            Some(_) => Err("denied".into()),
        }
    }
}

pub fn sort_procs(v: &mut [Proc], sort: SortBy) {
    match sort {
        SortBy::Cpu => v.sort_by(|a, b| {
            b.cpu
                .partial_cmp(&a.cpu)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(b.mem.cmp(&a.mem))
        }),
        SortBy::Mem => v.sort_by_key(|p| std::cmp::Reverse(p.mem)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protected_names() {
        assert!(is_protected(0, "x"));
        assert!(is_protected(1, "anything"));
        assert!(is_protected(std::process::id(), "test"));
        assert!(is_protected(5000, "CSRSS.EXE"));
        assert!(is_protected(5000, "WindowServer"));
        assert!(is_protected(5000, "dockmo"));
        assert!(!is_protected(5000, "firefox"));
    }

    #[test]
    fn lists_self_and_refuses_self() {
        let mut p = Processes::new();
        let (v, total) = p.list(SortBy::Mem, 10_000);
        assert!(total > 0);
        let me = v.iter().find(|x| x.pid == std::process::id()).unwrap();
        assert_eq!(
            p.end(me.pid, &me.name, me.start),
            Err("protected".to_string())
        );
    }

    #[test]
    fn ends_a_child_and_checks_identity() {
        #[cfg(unix)]
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        #[cfg(windows)]
        let mut child = std::process::Command::new("ping")
            .args(["-n", "30", "127.0.0.1"])
            .spawn()
            .unwrap();
        let pid = child.id();
        let mut p = Processes::new();
        let (v, _) = p.list(SortBy::Mem, 100_000);
        let c = v.iter().find(|x| x.pid == pid).unwrap().clone();
        // Wrong start time: refused as if it were gone.
        assert_eq!(
            p.end(pid, &c.name, c.start + 1),
            Err("not_found".to_string())
        );
        p.end(pid, &c.name, c.start).unwrap();
        let _ = child.wait();
    }

    #[test]
    fn sorting() {
        let mk = |pid, cpu, mem| Proc {
            pid,
            name: String::new(),
            cpu,
            mem,
            start: 0,
        };
        let mut v = vec![mk(1, 1.0, 5), mk(2, 9.0, 1), mk(3, 9.0, 7)];
        sort_procs(&mut v, SortBy::Cpu);
        assert_eq!(v.iter().map(|p| p.pid).collect::<Vec<_>>(), [3, 2, 1]);
        sort_procs(&mut v, SortBy::Mem);
        assert_eq!(v.iter().map(|p| p.pid).collect::<Vec<_>>(), [3, 1, 2]);
    }
}
