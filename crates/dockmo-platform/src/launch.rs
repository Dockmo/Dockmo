//! Opening URLs and starting apps configured on the PC. Never through a
//! shell, so arguments can't be reinterpreted.

use crate::Result;
use std::process::{Command, Stdio};

/// Schemes a shortcut may open. Excludes file:, javascript: and data:.
pub fn url_allowed(url: &str) -> bool {
    let lower = url.trim().to_ascii_lowercase();
    let Some((scheme, rest)) = lower.split_once(':') else {
        return false;
    };
    if rest.is_empty()
        || !scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.')
    {
        return false;
    }
    !matches!(scheme, "file" | "javascript" | "data" | "vbscript" | "blob")
}

pub fn open_url(url: &str) -> Result<()> {
    if !url_allowed(url) {
        return Err(format!("URL scheme not allowed: {url}"));
    }
    let mut cmd = if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg(url);
        c
    } else if cfg!(windows) {
        let mut c = Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    spawn(&mut cmd)
}

/// Starts an app. On macOS a name without a slash (e.g. "Safari") or a
/// ".app" path is opened with `open -a`.
pub fn launch(path: &str, args: &[String]) -> Result<()> {
    if path.trim().is_empty() {
        return Err("no app set".into());
    }
    if cfg!(target_os = "macos") && (!path.contains('/') || path.ends_with(".app")) {
        let mut c = Command::new("open");
        c.arg("-a").arg(path);
        if !args.is_empty() {
            c.arg("--args").args(args);
        }
        return spawn(&mut c);
    }
    spawn(Command::new(path).args(args))
}

fn spawn(cmd: &mut Command) -> Result<()> {
    cmd.stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    cmd.spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemes() {
        assert!(url_allowed("https://example.com"));
        assert!(url_allowed("mailto:a@b.c"));
        assert!(url_allowed("spotify:track:1"));
        assert!(url_allowed("obsidian://open?vault=x"));
        assert!(!url_allowed("file:///etc/passwd"));
        assert!(!url_allowed("JavaScript:alert(1)"));
        assert!(!url_allowed("data:text/html,hi"));
        assert!(!url_allowed("no-scheme"));
        assert!(!url_allowed("https:"));
    }
}
