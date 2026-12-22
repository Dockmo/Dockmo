//! The signed update list (`dockmo-update.json` in a GitHub release) and the
//! checks that prove it, and the download it names, come from Dockmo.
//!
//! The list is signed with minisign (Ed25519). It holds the version and the
//! size and SHA-256 of each download, so one signature covers everything and
//! an old, validly signed file can't be passed off as a newer version.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const MANIFEST: &str = "dockmo-update.json";
pub const SIGNATURE: &str = "dockmo-update.json.minisig";
/// Upper bound for one download; real ones are around 10 MB.
pub const MAX_DOWNLOAD: u64 = 150 * 1024 * 1024;

const KEYS: &str = include_str!("keys.txt");

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version(u64, u64, u64);

impl Version {
    /// Plain `1.2.3` only, so there is one spelling per version.
    pub fn parse(s: &str) -> Option<Self> {
        let mut it = s.split('.').map(|p| {
            let ok = !p.is_empty()
                && p.len() <= 6
                && p.bytes().all(|b| b.is_ascii_digit())
                && (p == "0" || !p.starts_with('0'));
            ok.then(|| p.parse().ok()).flatten()
        });
        let v = Self(it.next()??, it.next()??, it.next()??);
        it.next().is_none().then_some(v)
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Asset {
    pub file: String,
    pub size: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Manifest {
    pub schema: u32,
    pub version: String,
    #[serde(default)]
    pub notes: String,
    /// Build name (`windows-x64`, `macos-arm64`...) to its download.
    pub assets: BTreeMap<String, Asset>,
}

fn safe_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 120
        && !s.starts_with('.')
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
}

impl Manifest {
    fn valid(&self) -> bool {
        self.schema == 1
            && Version::parse(&self.version).is_some()
            && self.notes.len() <= 8000
            && self.assets.values().all(|a| {
                safe_name(&a.file)
                    && a.size > 0
                    && a.size <= MAX_DOWNLOAD
                    && a.sha256.len() == 64
                    && a.sha256
                        .bytes()
                        .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
            })
    }

    pub fn newer_than(&self, current: &str) -> bool {
        match (Version::parse(&self.version), Version::parse(current)) {
            (Some(new), Some(cur)) => new > cur,
            _ => false,
        }
    }
}

/// The keys this build trusts.
pub fn trusted_keys() -> Vec<String> {
    #[cfg(feature = "update-test")]
    if let Ok(k) = std::env::var("DOCKMO_TEST_UPDATE_KEY") {
        return vec![k];
    }
    KEYS.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect()
}

/// Parses the list only after its signature checks out against a trusted key.
pub fn verify_manifest(body: &str, signature: &str, keys: &[String]) -> Result<Manifest, String> {
    let sig = minisign_verify::Signature::decode(signature).map_err(|_| "bad_signature")?;
    let signed = keys.iter().any(|k| {
        minisign_verify::PublicKey::from_base64(k)
            .is_ok_and(|k| k.verify(body.as_bytes(), &sig, false).is_ok())
    });
    if !signed {
        return Err("bad_signature".into());
    }
    let m: Manifest = serde_json::from_str(body).map_err(|_| "bad_manifest")?;
    if m.valid() {
        Ok(m)
    } else {
        Err("bad_manifest".into())
    }
}

/// The download must be exactly the bytes named in the signed list.
pub fn verify_asset(data: &[u8], a: &Asset) -> Result<(), String> {
    let hash = ring::digest::digest(&ring::digest::SHA256, data);
    let hex: String = hash.as_ref().iter().map(|b| format!("{b:02x}")).collect();
    if data.len() as u64 == a.size && hex == a.sha256 {
        Ok(())
    } else {
        Err("bad_download".into())
    }
}

/// This build's name in the list; the same names as in build.yml.
pub fn target() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x64",
        ("windows", "aarch64") => "windows-arm64",
        ("macos", "aarch64") => "macos-arm64",
        ("macos", "x86_64") => "macos-x64",
        ("linux", "x86_64") => "linux-x64",
        ("linux", "aarch64") => "linux-arm64",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sign(kp: &minisign::KeyPair, body: &str) -> String {
        minisign::sign(Some(&kp.pk), &kp.sk, body.as_bytes(), None, None)
            .unwrap()
            .into_string()
    }

    fn body(version: &str, file: &str) -> String {
        format!(
            r#"{{"schema":1,"version":"{version}","assets":{{"linux-x64":{{"file":"{file}","size":3,"sha256":"{}"}}}}}}"#,
            "a".repeat(64)
        )
    }

    #[test]
    fn versions() {
        let v = |s| Version::parse(s);
        assert!(v("0.10.0") > v("0.9.9"));
        assert!(v("1.0.0") > v("0.99.99"));
        for bad in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.2.x",
            "v1.2.3",
            "01.2.3",
            "1.2.3-rc1",
            "+1.2.3",
        ] {
            assert!(v(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn only_a_trusted_signature_passes() {
        let good = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let evil = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let keys = vec![good.pk.to_base64()];
        let b = body("0.2.0", "dockmo-0.2.0-linux-x64.tar.gz");
        let sig = sign(&good, &b);
        let m = verify_manifest(&b, &sig, &keys).unwrap();
        assert!(m.newer_than("0.1.0"));
        assert!(!m.newer_than("0.2.0"), "same version");
        assert!(!m.newer_than("0.3.0"), "no downgrades");

        let e = Err("bad_signature".to_string());
        assert_eq!(verify_manifest(&b, &sign(&evil, &b), &keys), e);
        assert_eq!(
            verify_manifest(&b.replace("0.2.0", "0.9.0"), &sig, &keys),
            e
        );
        assert_eq!(verify_manifest(&b, "", &keys), e);
        assert_eq!(verify_manifest(&b, &sig, &[]), e);
        // A second trusted key works too, so keys can be replaced.
        let two = vec![evil.pk.to_base64(), good.pk.to_base64()];
        assert!(verify_manifest(&b, &sig, &two).is_ok());
    }

    #[test]
    fn signed_but_malformed_is_refused() {
        let kp = minisign::KeyPair::generate_unencrypted_keypair().unwrap();
        let keys = vec![kp.pk.to_base64()];
        for b in [
            body("0.2.0", "../evil"),
            body("0.2.0", "a/b"),
            body("latest", "x.tar.gz"),
            "{}".into(),
        ] {
            assert_eq!(
                verify_manifest(&b, &sign(&kp, &b), &keys),
                Err("bad_manifest".into())
            );
        }
    }

    #[test]
    fn download_must_match() {
        let a = Asset {
            file: "x".into(),
            size: 3,
            // SHA-256 of "abc"
            sha256: "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad".into(),
        };
        assert!(verify_asset(b"abc", &a).is_ok());
        assert!(verify_asset(b"abd", &a).is_err());
        assert!(verify_asset(b"abcd", &a).is_err());
    }

    #[test]
    fn listed_keys_are_well_formed() {
        for k in KEYS.lines().map(str::trim) {
            if !k.is_empty() && !k.starts_with('#') {
                assert!(minisign_verify::PublicKey::from_base64(k).is_ok(), "{k}");
            }
        }
    }
}
