//! Small crypto helpers on top of `ring`: random tokens, hashing, HMAC,
//! constant-time comparison and the pairing check code.

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use ring::rand::{SecureRandom, SystemRandom};
use ring::{digest, hmac};

/// `n` random bytes from the OS generator.
pub fn random_bytes(n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    SystemRandom::new()
        .fill(&mut buf)
        .expect("OS random number generator failed");
    buf
}

/// Random token of `bytes` length, base64url without padding.
pub fn random_token(bytes: usize) -> String {
    b64(&random_bytes(bytes))
}

pub fn b64(data: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(data)
}

pub fn b64_decode(s: &str) -> Option<Vec<u8>> {
    URL_SAFE_NO_PAD.decode(s.trim()).ok()
}

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let d = digest::digest(&digest::SHA256, data);
    let mut out = [0u8; 32];
    out.copy_from_slice(d.as_ref());
    out
}

/// SHA-256 of a token string, base64url. Used to store device keys and
/// admin tokens without keeping the token itself.
pub fn hash_token(token: &str) -> String {
    b64(&sha256(token.as_bytes()))
}

pub fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let k = hmac::Key::new(hmac::HMAC_SHA256, key);
    let mut ctx = hmac::Context::with_key(&k);
    for p in parts {
        // Length-prefix every part so different splits can't collide.
        ctx.update(&(p.len() as u32).to_be_bytes());
        ctx.update(p);
    }
    let tag = ctx.sign();
    let mut out = [0u8; 32];
    out.copy_from_slice(tag.as_ref());
    out
}

/// Constant-time equality for secrets of equal length.
pub fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// The 6-digit check code both screens show during pairing.
///
/// HMAC-SHA256 keyed with the one-time code over the certificate key
/// fingerprint and both nonces (each length-prefixed), first 4 bytes mod 10^6.
/// The panel computes the same value with WebCrypto, see
/// `web/shared/checkcode.ts`.
pub fn check_code(code: &[u8], fingerprint: &[u8], phone_nonce: &[u8], pc_nonce: &[u8]) -> String {
    let mac = hmac_sha256(
        code,
        &[b"dockmo-check-v1", fingerprint, phone_nonce, pc_nonce],
    );
    let n = u32::from_be_bytes([mac[0], mac[1], mac[2], mac[3]]) % 1_000_000;
    format!("{n:06}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_unique_and_sized() {
        let a = random_token(32);
        let b = random_token(32);
        assert_ne!(a, b);
        assert_eq!(a.len(), 43);
        assert_eq!(b64_decode(&a).unwrap().len(), 32);
    }

    #[test]
    fn ct_eq_works() {
        assert!(ct_eq(b"abc", b"abc"));
        assert!(!ct_eq(b"abc", b"abd"));
        assert!(!ct_eq(b"abc", b"ab"));
    }

    #[test]
    fn check_code_is_stable_and_input_sensitive() {
        let c = check_code(b"code", b"fp", b"pn", b"sn");
        assert_eq!(c.len(), 6);
        assert!(c.chars().all(|ch| ch.is_ascii_digit()));
        assert_eq!(c, check_code(b"code", b"fp", b"pn", b"sn"));
        assert_ne!(c, check_code(b"code", b"fp", b"pn", b"sX"));
        // Length prefixing: moving bytes between parts changes the result.
        assert_ne!(
            hmac_sha256(b"k", &[b"ab", b"c"]),
            hmac_sha256(b"k", &[b"a", b"bc"])
        );
    }

    /// Fixed vector shared with the TypeScript implementation's test.
    #[test]
    fn check_code_vector() {
        let code = [1u8; 16];
        let fp = [2u8; 32];
        let pn = [3u8; 16];
        let sn = [4u8; 16];
        let c = check_code(&code, &fp, &pn, &sn);
        println!("vector check code: {c}");
        assert_eq!(
            c,
            include_str!("../../../web/shared/checkcode.vector").trim()
        );
    }
}
