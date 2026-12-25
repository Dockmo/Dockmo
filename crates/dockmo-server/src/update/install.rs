//! Replacing the program file, and going back when the new one won't start.
//!
//! 1. The new program is written next to the old one and asked for its version.
//! 2. Settings are copied aside, the old program is renamed to `dockmo.old`
//!    and the new one takes its name.
//! 3. A second process, run from `dockmo.old` (known to work), waits for the
//!    new version to report that it is up. If it doesn't, that process puts
//!    the old program and settings back and starts them.
//!
//! The journal file, the `update-watch` arguments and `AFTER_UPDATE_ENV` are
//! shared between two versions of Dockmo: only extend them, never change them.

use crate::files::{ensure_private_dir, write_private};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

pub const WATCH_ARG: &str = "update-watch";
/// Set for the program started by an update, so it opens the settings page.
pub const AFTER_UPDATE_ENV: &str = "DOCKMO_AFTER_UPDATE";
const JOURNAL: &str = "update-journal.json";
const DATA_BACKUP: &str = "update-backup";
/// How long a new version gets to report that it is up.
const START_LIMIT: Duration = Duration::from_secs(90);

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
    Starting,
    Ok,
    RolledBack,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Journal {
    pub from: String,
    pub to: String,
    pub phase: Phase,
}

pub fn read_journal(data: &Path) -> Option<Journal> {
    serde_json::from_str(&std::fs::read_to_string(data.join(JOURNAL)).ok()?).ok()
}

pub fn write_journal(data: &Path, j: &Journal) -> std::io::Result<()> {
    write_private(
        &data.join(JOURNAL),
        serde_json::to_string(j).unwrap_or_default().as_bytes(),
    )
}

pub fn clear_journal(data: &Path) {
    let _ = std::fs::remove_file(data.join(JOURNAL));
}

const EXT: &str = if cfg!(windows) { ".exe" } else { "" };

fn sibling(exe: &Path, tag: &str) -> PathBuf {
    let stem = exe.file_stem().unwrap_or_default().to_string_lossy();
    exe.with_file_name(format!("{stem}.{tag}{EXT}"))
}

/// Where the previous program is kept until the new one has proven itself.
pub fn backup_path(exe: &Path) -> PathBuf {
    sibling(exe, "old")
}

/// Why this copy can't replace itself; `None` when it can.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Blocked {
    Homebrew,
    Scoop,
    Winget,
    PackageManager,
    NotWritable,
    NoBuild,
}

pub fn blocked(exe: &Path) -> Option<Blocked> {
    if super::release::target().is_none() {
        return Some(Blocked::NoBuild);
    }
    let p = exe.to_string_lossy().replace('\\', "/").to_lowercase();
    if p.contains("/cellar/") || p.contains("/caskroom/") {
        return Some(Blocked::Homebrew);
    }
    if p.contains("/scoop/apps/") {
        return Some(Blocked::Scoop);
    }
    if p.contains("/winget/packages/") {
        return Some(Blocked::Winget);
    }
    if ["/usr/bin/", "/usr/lib/", "/nix/", "/snap/", "/app/bin/"]
        .iter()
        .any(|d| p.starts_with(d))
    {
        return Some(Blocked::PackageManager);
    }
    // Try it: permission bits don't tell the whole story on any system.
    let probe = sibling(exe, &format!("probe-{}", std::process::id()));
    let ok = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
        .is_ok();
    let _ = std::fs::remove_file(&probe);
    (!ok).then_some(Blocked::NotWritable)
}

/// The program (and the license texts that go with it) from a release archive.
pub struct Unpacked {
    pub exe: Vec<u8>,
    pub licenses: Option<Vec<u8>>,
}

const LICENSES: &str = "THIRD-PARTY-LICENSES.txt";

/// Reads two files from the archive by exact name. `app`: take the program of
/// the Mac app, whose signature fits the app it goes into. Nothing is unpacked to
/// disk, so paths inside the archive don't matter.
pub fn unpack(file: &str, data: &[u8], app: bool) -> Result<Unpacked, String> {
    let limit = super::release::MAX_DOWNLOAD * 2;
    let exe_name = if app {
        "Dockmo.app/Contents/MacOS/dockmo".to_string()
    } else {
        format!("dockmo{EXT}")
    };
    let mut exe = None;
    let mut licenses = None;
    let mut take = |name: &str, r: &mut dyn Read| -> std::io::Result<()> {
        let Some((_top, leaf)) = name.split_once('/') else {
            return Ok(());
        };
        let slot = if leaf == exe_name {
            &mut exe
        } else if leaf == LICENSES {
            &mut licenses
        } else {
            return Ok(());
        };
        let mut v = Vec::new();
        r.take(limit).read_to_end(&mut v)?;
        *slot = Some(v);
        Ok(())
    };
    let bad = |_| "bad_download".to_string();
    if file.ends_with(".zip") {
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(data)).map_err(|_| "bad_download")?;
        for i in 0..z.len() {
            let mut f = z.by_index(i).map_err(|_| "bad_download")?;
            if f.is_file() {
                let name = f.name().map_err(|_| "bad_download")?.replace('\\', "/");
                take(&name, &mut f).map_err(bad)?;
            }
        }
    } else {
        let mut t = tar::Archive::new(flate2::read::GzDecoder::new(data).take(limit * 2));
        for f in t.entries().map_err(bad)? {
            let mut f = f.map_err(bad)?;
            if f.header().entry_type().is_file() {
                let name = f.path().map_err(bad)?.to_string_lossy().into_owned();
                take(name.trim_start_matches("./"), &mut f).map_err(bad)?;
            }
        }
    }
    let exe = exe.filter(|e: &Vec<u8>| !e.is_empty());
    Ok(Unpacked {
        exe: exe.ok_or("bad_download")?,
        licenses,
    })
}

/// Writes the new program next to the running one under a temporary name.
pub fn stage(exe: &Path, data: &[u8]) -> Result<PathBuf, String> {
    let path = sibling(exe, "new");
    let _ = std::fs::remove_file(&path);
    let write = || -> std::io::Result<()> {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o755);
        }
        let mut f = opts.open(&path)?;
        f.write_all(data)?;
        f.sync_all()
    };
    write().map_err(|e| {
        tracing::warn!("update: can't write {}: {e}", path.display());
        let _ = std::fs::remove_file(&path);
        "not_writable".to_string()
    })?;
    Ok(path)
}

fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Runs the new program with `--version`: catches a wrong or damaged build,
/// missing system libraries, or a system that refuses to run it.
pub fn self_test(new: &Path, version: &str) -> Result<(), String> {
    let mut tries = 0;
    let mut child = loop {
        let r = quiet(Command::new(new).arg("--version"))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        match r {
            Ok(c) => break c,
            // Another thread starting a program can hold the file for a moment.
            Err(e) if e.kind() == std::io::ErrorKind::ExecutableFileBusy && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => {
                tracing::warn!("update: the new version can't run here: {e}");
                return Err("wont_run".into());
            }
        }
    };
    let end = Instant::now() + Duration::from_secs(30);
    let ok = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s.success(),
            Ok(None) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break false;
            }
        }
    };
    let mut out = String::new();
    if let Some(s) = child.stdout.take() {
        let _ = s.take(1000).read_to_string(&mut out);
    }
    if ok && out.trim() == format!("dockmo {version}") {
        Ok(())
    } else {
        tracing::warn!("update: the new version failed its test run");
        Err("wont_run".into())
    }
}

/// Files of the data folder that belong to the updater itself.
fn is_ours(name: &str) -> bool {
    name.starts_with("update")
}

fn copy_files(from: &Path, to: &Path) -> std::io::Result<()> {
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let name = e.file_name();
        if e.file_type()?.is_file() && !is_ours(&name.to_string_lossy()) {
            write_private(&to.join(&name), &std::fs::read(e.path())?)?;
        }
    }
    Ok(())
}

/// Copies settings, layout, phones and keys aside in case the new version
/// changes them and then doesn't work.
fn save_data(data: &Path) -> std::io::Result<()> {
    let dir = data.join(DATA_BACKUP);
    if dir.exists() {
        std::fs::remove_dir_all(&dir)?;
    }
    ensure_private_dir(&dir)?;
    copy_files(data, &dir)
}

/// A virus scanner may hold a new file for a moment on Windows.
fn rename_retry(from: &Path, to: &Path) -> std::io::Result<()> {
    for _ in 0..15 {
        match std::fs::rename(from, to) {
            Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
                std::thread::sleep(Duration::from_millis(200));
            }
            r => return r,
        }
    }
    std::fs::rename(from, to)
}

/// Puts the new program in place. On any error the old one is back.
pub fn swap(exe: &Path, new: &Path, data: &Path, j: &Journal) -> Result<(), String> {
    let old = backup_path(exe);
    let run = || -> std::io::Result<()> {
        save_data(data)?;
        if old.exists() {
            std::fs::remove_file(&old)?;
        }
        write_journal(data, j)?;
        std::fs::rename(exe, &old)?;
        // A running program can be renamed but not overwritten on Windows, so
        // this takes two steps everywhere.
        rename_retry(new, exe).inspect_err(|_| {
            let _ = std::fs::rename(&old, exe);
        })
    };
    run().map_err(|e| {
        tracing::warn!("update: could not replace the program: {e}");
        let _ = std::fs::remove_file(new);
        cleanup_data(data);
        "swap_failed".into()
    })
}

fn cleanup_data(data: &Path) {
    clear_journal(data);
    let _ = std::fs::remove_dir_all(data.join(DATA_BACKUP));
}

/// Puts the old program file back. Works while either one is running.
fn restore_exe(exe: &Path) -> std::io::Result<()> {
    let old = backup_path(exe);
    if !old.exists() {
        return Err(std::io::ErrorKind::NotFound.into());
    }
    let failed = sibling(exe, "failed");
    let _ = std::fs::remove_file(&failed);
    if exe.exists() {
        std::fs::rename(exe, &failed)?;
    }
    std::fs::rename(&old, exe).inspect_err(|_| {
        let _ = std::fs::rename(&failed, exe);
    })?;
    let _ = std::fs::remove_file(&failed);
    Ok(())
}

/// Undo a swap from the still-running old version (the restart didn't happen).
pub fn undo(exe: &Path, data: &Path) {
    if let Err(e) = restore_exe(exe) {
        tracing::error!("update: could not put the old program back: {e}");
    }
    cleanup_data(data);
}

/// After a good start: remove the old program and the settings copy. The
/// watcher still runs from the old file for a moment, so this retries.
pub fn cleanup(exe: &Path, data: &Path) {
    let old = backup_path(exe);
    for _ in 0..30 {
        std::thread::sleep(Duration::from_secs(3));
        let _ = std::fs::remove_file(sibling(exe, "failed"));
        if !old.exists() || std::fs::remove_file(&old).is_ok() {
            cleanup_data(data);
            return;
        }
    }
    // Still locked: the journal stays, so the next start tries again.
}

/// Best effort: keep the license texts next to the program current.
pub fn refresh_licenses(exe: &Path, text: Option<&[u8]>) {
    let path = exe.with_file_name(LICENSES);
    if let (Some(t), true) = (text, path.is_file()) {
        let _ = std::fs::write(path, t);
    }
}

fn detach(cmd: &mut Command) -> &mut Command {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    quiet(cmd)
}

/// Arguments for the restarted program: the same ones, without a browser tab
/// from the normal start (the update opens its own).
fn restart_args() -> Vec<OsString> {
    let mut a: Vec<OsString> = std::env::args_os().skip(1).collect();
    if !a.iter().any(|x| x == "--no-open") {
        a.push("--no-open".into());
    }
    a
}

fn spawn_watcher(exe: &Path, data: &Path, args: &[OsString]) -> std::io::Result<Child> {
    let mut cmd = Command::new(backup_path(exe));
    cmd.arg(WATCH_ARG)
        .arg(exe)
        .arg(data)
        .arg(std::process::id().to_string())
        .args(args)
        // The pipe closes when this process ends or becomes the new version.
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    detach(&mut cmd).spawn()
}

/// Hands over to the new version. Returns only if that failed; the old
/// program is back in place then and this process carries on.
pub fn restart(exe: &Path, data: &Path) -> String {
    let args = restart_args();
    let mut watcher = match spawn_watcher(exe, data, &args) {
        Ok(c) => c,
        Err(e) => {
            tracing::error!("update: could not start the watcher: {e}");
            undo(exe, data);
            return "restart_failed".into();
        }
    };
    #[cfg(unix)]
    {
        // Become the new version: same process, so a terminal, systemd or
        // launchd that started Dockmo keeps hold of it.
        use std::os::unix::process::CommandExt;
        let e = Command::new(exe)
            .args(&args)
            .env(AFTER_UPDATE_ENV, "1")
            .exec();
        tracing::error!("update: could not start the new version: {e}");
        let _ = watcher.kill();
        let _ = watcher.wait();
        undo(exe, data);
        "restart_failed".into()
    }
    #[cfg(not(unix))]
    {
        // The watcher starts the new version once this process is gone.
        let _ = &mut watcher;
        std::process::exit(0);
    }
}

fn start(exe: &Path, args: &[OsString]) -> std::io::Result<Child> {
    detach(
        Command::new(exe)
            .args(args)
            .env(AFTER_UPDATE_ENV, "1")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null()),
    )
    .spawn()
}

/// The new version, as seen by the watcher.
enum Target {
    #[cfg(unix)]
    Pid(i32),
    #[cfg(not(unix))]
    Child(Option<Child>),
}

impl Target {
    fn alive(&mut self) -> bool {
        match self {
            // SAFETY: kill with signal 0 only checks that the process exists.
            #[cfg(unix)]
            Target::Pid(p) => unsafe { libc::kill(*p, 0) == 0 },
            #[cfg(not(unix))]
            Target::Child(c) => c.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))),
        }
    }

    fn stop(&mut self) {
        match self {
            #[cfg(unix)]
            Target::Pid(p) => {
                let p = *p;
                for sig in [libc::SIGTERM, libc::SIGKILL] {
                    // SAFETY: plain signal to the one process we watch.
                    unsafe { libc::kill(p, sig) };
                    for _ in 0..30 {
                        if !self.alive() {
                            return;
                        }
                        std::thread::sleep(Duration::from_millis(100));
                    }
                }
            }
            #[cfg(not(unix))]
            Target::Child(c) => {
                if let Some(c) = c {
                    let _ = c.kill();
                    let _ = c.wait();
                }
            }
        }
    }
}

/// `dockmo update-watch <exe> <data> <pid> [args...]`, run from `dockmo.old`.
/// Not for people to run by hand.
pub fn watch(args: Vec<OsString>) -> ! {
    let mut it = args.into_iter();
    let (Some(exe), Some(data), Some(pid)) = (it.next(), it.next(), it.next()) else {
        std::process::exit(2);
    };
    let (exe, data) = (PathBuf::from(exe), PathBuf::from(data));
    let args: Vec<OsString> = it.collect();
    let Some(pid) = pid.to_str().and_then(|p| p.parse::<i32>().ok()) else {
        std::process::exit(2);
    };
    if pid <= 1 || read_journal(&data).is_none() {
        std::process::exit(2);
    }
    // Wait until the old version is gone.
    let _ = std::io::stdin().read_to_end(&mut Vec::new());

    #[cfg(unix)]
    let mut target = Target::Pid(pid);
    #[cfg(not(unix))]
    let mut target = Target::Child(start(&exe, &args).ok());

    let end = Instant::now() + START_LIMIT;
    loop {
        match read_journal(&data) {
            Some(j) if j.phase == Phase::Starting => {}
            // Up and running, or already cleaned up.
            _ => std::process::exit(0),
        }
        if !target.alive() || Instant::now() > end {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }

    // It didn't come up. The program file goes first, so that anything that
    // restarts Dockmo from now on gets the old version.
    let restored = restore_exe(&exe);
    target.stop();
    let _ = std::fs::remove_file(sibling(&exe, "failed"));
    if restored.is_ok() {
        let saved = data.join(DATA_BACKUP);
        let _ = copy_files(&saved, &data);
        let _ = std::fs::remove_dir_all(&saved);
        if let Some(mut j) = read_journal(&data) {
            j.phase = Phase::RolledBack;
            let _ = write_journal(&data, &j);
        }
    }
    let ok = start(&exe, &args).is_ok();
    std::process::exit(if ok && restored.is_ok() { 0 } else { 1 });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn journal() -> Journal {
        Journal {
            from: "0.1.0".into(),
            to: "0.2.0".into(),
            phase: Phase::Starting,
        }
    }

    fn setup() -> (tempfile::TempDir, PathBuf, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let data = d.path().join("data");
        std::fs::create_dir(&data).unwrap();
        std::fs::write(data.join("devices.json"), "phones").unwrap();
        let exe = d.path().join(format!("dockmo{EXT}"));
        std::fs::write(&exe, "old").unwrap();
        (d, exe, data)
    }

    #[test]
    fn swap_then_undo_restores_everything() {
        let (_d, exe, data) = setup();
        let new = stage(&exe, b"new").unwrap();
        swap(&exe, &new, &data, &journal()).unwrap();
        assert_eq!(std::fs::read(&exe).unwrap(), b"new");
        assert_eq!(std::fs::read(backup_path(&exe)).unwrap(), b"old");
        assert_eq!(read_journal(&data), Some(journal()));
        let saved = data.join(DATA_BACKUP);
        assert_eq!(
            std::fs::read(saved.join("devices.json")).unwrap(),
            b"phones"
        );
        assert!(!saved.join(JOURNAL).exists());
        undo(&exe, &data);
        assert_eq!(std::fs::read(&exe).unwrap(), b"old");
        assert!(!backup_path(&exe).exists() && !saved.exists());
        assert!(read_journal(&data).is_none());
    }

    #[test]
    fn failed_swap_keeps_the_old_program() {
        let (_d, exe, data) = setup();
        let missing = sibling(&exe, "new");
        assert!(swap(&exe, &missing, &data, &journal()).is_err());
        assert_eq!(std::fs::read(&exe).unwrap(), b"old");
        assert!(read_journal(&data).is_none());
    }

    #[test]
    fn package_manager_copies_are_left_alone() {
        for (p, b) in [
            (
                "/opt/homebrew/Cellar/dockmo/0.1.0/bin/dockmo",
                Blocked::Homebrew,
            ),
            (
                r"C:\Users\a\scoop\apps\dockmo\current\dockmo.exe",
                Blocked::Scoop,
            ),
            (
                r"C:\Users\a\AppData\Local\Microsoft\WinGet\Packages\Dockmo\dockmo.exe",
                Blocked::Winget,
            ),
            ("/usr/bin/dockmo", Blocked::PackageManager),
        ] {
            assert_eq!(blocked(Path::new(p)), Some(b), "{p}");
        }
        let (_d, exe, _) = setup();
        assert_eq!(blocked(&exe), None);
        assert_eq!(
            blocked(Path::new("/no/such/folder/dockmo")),
            Some(Blocked::NotWritable)
        );
    }

    #[test]
    fn unpacks_both_formats_by_exact_name() {
        let top = "dockmo-0.2.0-x";
        let exe = format!("{top}/dockmo{EXT}");
        let files = [
            (format!("{top}/docs/dockmo{EXT}"), "decoy"),
            (exe, "program"),
            (format!("{top}/{LICENSES}"), "texts"),
            (
                format!("{top}/Dockmo.app/Contents/MacOS/dockmo"),
                "app program",
            ),
        ];
        let mut t = tar::Builder::new(flate2::write::GzEncoder::new(
            Vec::new(),
            flate2::Compression::fast(),
        ));
        let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, body) in &files {
            let mut h = tar::Header::new_gnu();
            h.set_size(body.len() as u64);
            h.set_mode(0o755);
            t.append_data(&mut h, name, body.as_bytes()).unwrap();
            z.start_file(name.as_str(), zip::write::SimpleFileOptions::default())
                .unwrap();
            z.write_all(body.as_bytes()).unwrap();
        }
        let tgz = t.into_inner().unwrap().finish().unwrap();
        let zipped = z.finish().unwrap().into_inner();
        for (name, data) in [("a.tar.gz", tgz), ("a.zip", zipped)] {
            let u = unpack(name, &data, false).unwrap();
            assert_eq!(u.exe, b"program", "{name}");
            assert_eq!(u.licenses.as_deref(), Some(&b"texts"[..]));
            assert_eq!(unpack(name, &data, true).unwrap().exe, b"app program");
            assert!(unpack(name, b"junk", false).is_err());
        }
    }

    #[cfg(unix)]
    #[test]
    fn self_test_needs_the_right_version() {
        let (_d, exe, _) = setup();
        let new = stage(&exe, b"#!/bin/sh\necho 'dockmo 0.2.0'\n").unwrap();
        assert!(self_test(&new, "0.2.0").is_ok());
        assert!(self_test(&new, "0.3.0").is_err());
        let junk = stage(&exe, b"not a program").unwrap();
        assert!(self_test(&junk, "0.2.0").is_err());
    }
}
