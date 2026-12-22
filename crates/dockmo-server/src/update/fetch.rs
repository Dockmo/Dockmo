//! Downloads for updates: GitHub release files only, over HTTPS.

use super::release::{Asset, MANIFEST, SIGNATURE};
use std::io::Read;
use std::time::Duration;

const RELEASES: &str = "https://github.com/Dockmo/Dockmo/releases";
const MAX_REDIRECTS: usize = 5;

fn base() -> String {
    #[cfg(feature = "update-test")]
    if let Ok(u) = std::env::var("DOCKMO_TEST_UPDATE_URL") {
        return u;
    }
    RELEASES.into()
}

/// Page a person can open to read about or download a version.
pub fn page(version: &str) -> String {
    format!("{RELEASES}/tag/v{version}")
}

/// GitHub sends release files from its own download hosts.
fn allowed(url: &str) -> bool {
    #[cfg(feature = "update-test")]
    if url.starts_with("http://127.0.0.1:") {
        return true;
    }
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    host == "github.com"
        || (host.ends_with(".githubusercontent.com") && !host.contains(['@', ':', '\\']))
}

/// `Ok(None)` = the file does not exist (404).
fn open(url: &str, timeout: Duration) -> Result<Option<ureq::Body>, String> {
    crate::online::init_tls();
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .https_only(!cfg!(feature = "update-test"))
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .user_agent("dockmo-update-check")
        .build()
        .into();
    let mut url = url.to_string();
    for _ in 0..=MAX_REDIRECTS {
        if !allowed(&url) {
            tracing::warn!("update: refused to follow a link outside GitHub");
            return Err("bad_redirect".into());
        }
        let resp = agent.get(&url).call().map_err(|e| {
            tracing::debug!("update request: {e}");
            "unreachable".to_string()
        })?;
        match resp.status().as_u16() {
            200 => return Ok(Some(resp.into_body())),
            404 => return Ok(None),
            301 | 302 | 303 | 307 | 308 => {
                url = resp
                    .headers()
                    .get("location")
                    .and_then(|l| l.to_str().ok())
                    .ok_or("bad_redirect")?
                    .to_string();
            }
            s => {
                tracing::debug!("update request: HTTP {s}");
                return Err("unreachable".into());
            }
        }
    }
    Err("bad_redirect".into())
}

fn text(url: &str) -> Result<Option<String>, String> {
    let Some(mut body) = open(url, Duration::from_secs(20))? else {
        return Ok(None);
    };
    body.with_config()
        .limit(256 * 1024)
        .read_to_string()
        .map(Some)
        .map_err(|_| "unreachable".into())
}

/// The newest release's update list and its signature, not yet verified.
/// `None` when that release has none.
pub fn manifest() -> Result<Option<(String, String)>, String> {
    let base = base();
    let Some(body) = text(&format!("{base}/latest/download/{MANIFEST}"))? else {
        return Ok(None);
    };
    let sig = text(&format!("{base}/latest/download/{SIGNATURE}"))?.ok_or("bad_signature")?;
    Ok(Some((body, sig)))
}

/// Downloads one release file into memory, so nothing can change it between
/// the check and the use. Never reads past the size in the signed list.
pub fn asset(version: &str, a: &Asset, mut progress: impl FnMut(u8)) -> Result<Vec<u8>, String> {
    let url = format!("{}/download/v{version}/{}", base(), a.file);
    let body = open(&url, Duration::from_secs(15 * 60))?.ok_or("bad_download")?;
    let mut reader = body.into_reader().take(a.size + 1);
    let mut data = Vec::with_capacity(a.size as usize);
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buf).map_err(|_| "unreachable")?;
        if n == 0 {
            return Ok(data);
        }
        data.extend_from_slice(&buf[..n]);
        progress((data.len() as u64 * 100 / a.size).min(100) as u8);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_only() {
        for ok in [
            "https://github.com/x",
            "https://release-assets.githubusercontent.com/a?b=c",
        ] {
            assert!(allowed(ok), "{ok}");
        }
        for bad in [
            "http://github.com/x",
            "https://github.com.evil.example/x",
            "https://evilgithubusercontent.com/x",
            "https://evil.example/https://github.com/",
            "https://evil.example#.githubusercontent.com",
            "https://github.com@evil.example/x",
            "https://evil.example\\.githubusercontent.com/",
            "file:///etc/passwd",
            "/relative",
        ] {
            assert!(!allowed(bad), "{bad}");
        }
    }

    /// Needs the internet; run by update.yml with `--ignored`.
    #[test]
    #[ignore = "contacts GitHub"]
    fn reaches_real_github() {
        // Any answer but an error: with or without a signed release out there.
        manifest().unwrap();
        // A small, fixed release file, to follow GitHub's redirect for real.
        let url = "https://github.com/gitleaks/gitleaks/releases/download/v8.30.1/gitleaks_8.30.1_checksums.txt";
        assert!(text(url).unwrap().unwrap().contains("gitleaks_8.30.1"));
    }
}
