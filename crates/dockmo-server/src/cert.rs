//! Self-signed certificate. The ECDSA P-256 key is created once and kept
//! (owner-only file). The certificate is re-issued with the same key when the
//! list of names/IPs changes. Phones identify the PC by the SHA-256 of the
//! public key (SPKI), which stays the same across re-issues.

use crate::files::write_private;
use dockmo_core::crypto;
use rcgen::{CertificateParams, DistinguishedName, DnType, KeyPair, PKCS_ECDSA_P256_SHA256};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer};
use std::error::Error;
use std::fs;
use std::path::Path;

pub struct CertBundle {
    pub cert: CertificateDer<'static>,
    pub key: PrivateKeyDer<'static>,
    /// SHA-256 of the public key (SubjectPublicKeyInfo). Stable identity.
    pub spki_sha256: [u8; 32],
    /// SHA-256 of the whole certificate, which is what browsers display.
    pub cert_sha256: [u8; 32],
    pub reissued: bool,
}

/// `sans` are host names and IP strings; order does not matter.
pub fn load_or_create(
    dir: &Path,
    sans: &[String],
) -> Result<CertBundle, Box<dyn Error + Send + Sync>> {
    let key_path = dir.join("tls-key.pem");
    let cert_path = dir.join("tls-cert.der");
    let sans_path = dir.join("tls-names.txt");

    let key = match fs::read_to_string(&key_path) {
        Ok(pem) => KeyPair::from_pem(&pem)?,
        Err(_) => {
            let k = KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256)?;
            write_private(&key_path, k.serialize_pem().as_bytes())?;
            k
        }
    };

    let mut sorted = sans.to_vec();
    sorted.sort();
    sorted.dedup();
    let wanted = sorted.join("\n");

    let stored_sans = fs::read_to_string(&sans_path).unwrap_or_default();
    let (cert_der, reissued) = match fs::read(&cert_path) {
        Ok(der) if stored_sans == wanted => (der, false),
        _ => {
            let mut params = CertificateParams::new(sorted.clone())?;
            let mut dn = DistinguishedName::new();
            dn.push(DnType::CommonName, "Dockmo helper");
            dn.push(
                DnType::OrganizationName,
                "Dockmo (self-signed, this computer only)",
            );
            params.distinguished_name = dn;
            // Browsers ignore validity for self-signed exceptions, but keep it sane.
            params.not_before = rcgen::date_time_ymd(2025, 1, 1);
            params.not_after = rcgen::date_time_ymd(2035, 12, 31);
            params.serial_number = Some(rcgen::SerialNumber::from_slice(&crypto::random_bytes(16)));
            let cert = params.self_signed(&key)?;
            let der = cert.der().to_vec();
            write_private(&cert_path, &der)?;
            write_private(&sans_path, wanted.as_bytes())?;
            (der, true)
        }
    };

    Ok(CertBundle {
        spki_sha256: crypto::sha256(&key.public_key_der()),
        cert_sha256: crypto::sha256(&cert_der),
        cert: CertificateDer::from(cert_der),
        key: PrivateKeyDer::Pkcs8(PrivatePkcs8KeyDer::from(key.serialize_der())),
        reissued,
    })
}

// ring: deprecated only for lacking post-quantum key exchange. It builds
// everywhere without a C toolchain beyond cc, which keeps cross-compiling simple.
#[allow(deprecated)]
pub fn tls_acceptor(b: &CertBundle) -> Result<tokio_rustls::TlsAcceptor, rustls::Error> {
    let mut cfg = rustls::ServerConfig::builder_with_provider(std::sync::Arc::new(
        rustls::crypto::ring::default_provider(),
    ))
    .with_safe_default_protocol_versions()?
    .with_no_client_auth()
    .with_single_cert(vec![b.cert.clone()], b.key.clone_key())?;
    cfg.alpn_protocols = vec![b"http/1.1".to_vec()];
    Ok(tokio_rustls::TlsAcceptor::from(std::sync::Arc::new(cfg)))
}

/// "AB:CD:..." form, as browsers show it.
pub fn colon_hex(fp: &[u8]) -> String {
    fp.iter()
        .map(|b| format!("{b:02X}"))
        .collect::<Vec<_>>()
        .join(":")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_stable_across_reissue() {
        let dir = tempfile::tempdir().unwrap();
        let a = load_or_create(dir.path(), &["localhost".into(), "192.168.1.2".into()]).unwrap();
        assert!(a.reissued);
        let b = load_or_create(dir.path(), &["192.168.1.2".into(), "localhost".into()]).unwrap();
        assert!(!b.reissued, "same names in another order: reuse");
        assert_eq!(a.cert_sha256, b.cert_sha256);
        let c = load_or_create(dir.path(), &["localhost".into(), "192.168.1.3".into()]).unwrap();
        assert!(c.reissued);
        assert_ne!(a.cert_sha256, c.cert_sha256);
        assert_eq!(a.spki_sha256, c.spki_sha256, "identity survives IP change");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let m = fs::metadata(dir.path().join("tls-key.pem"))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(m & 0o777, 0o600);
        }
        assert!(tls_acceptor(&c).is_ok());
    }
}
