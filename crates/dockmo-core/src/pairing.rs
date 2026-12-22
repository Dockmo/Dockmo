//! Pairing state machine.
//!
//! 1. The PC starts an offer: a 128-bit one-time code, valid 5 minutes. Only
//!    one offer exists at a time; starting a new one replaces the old one.
//! 2. The phone sends the code with its own nonce (`begin`). The code is used
//!    up on the first correct try. The PC answers with its nonce and a
//!    pending-request token; both sides now show the same check code.
//! 3. The user compares check codes and confirms (or denies) on the PC.
//! 4. The phone polls with its pending token; after confirmation it receives
//!    its device key once.
//!
//! Brute-force limits: 5 tries per minute per IP, and 20 wrong codes in total
//! cancel the offer until the user starts a new one.

use crate::crypto;
use crate::ratelimit::RateLimiter;
use serde::Serialize;
use std::net::IpAddr;

pub const CODE_TTL_MS: u64 = 5 * 60 * 1000;
pub const PENDING_TTL_MS: u64 = 3 * 60 * 1000;
pub const TRIES_PER_MINUTE: usize = 5;
pub const MAX_FAILURES: u32 = 20;
pub const MAX_PENDING: usize = 4;

#[derive(Debug, Clone, Serialize)]
pub struct Offer {
    /// base64url of 16 random bytes; goes after '#' in the pairing link.
    pub code: String,
    pub expires_at: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct PendingView {
    pub id: String,
    pub name: String,
    pub user_agent: String,
    pub ip: String,
    pub check_code: String,
    pub created_at: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PendingState {
    Waiting,
    Confirmed,
    Denied,
}

#[derive(Debug, Clone)]
struct Pending {
    /// Public id shown in the admin page.
    id: String,
    /// Secret the phone polls with (stored hashed).
    token_hash: String,
    name: String,
    user_agent: String,
    ip: IpAddr,
    check_code: String,
    created_at: u64,
    state: PendingState,
}

#[derive(Debug, PartialEq, Eq)]
pub enum BeginError {
    RateLimited,
    NoOffer,
    Expired,
    WrongCode,
    LockedOut,
    TooManyPending,
    BadInput,
}

#[derive(Debug, Clone, Serialize)]
pub struct BeginOk {
    /// Secret the phone uses to poll; base64url.
    pub pending_token: String,
    /// The PC's nonce; base64url.
    pub pc_nonce: String,
    pub check_code: String,
}

#[derive(Debug, PartialEq, Eq)]
pub enum PollResult {
    Waiting,
    Denied,
    /// Confirmed: create the device now. Carries the phone's name and UA.
    Confirmed {
        name: String,
        user_agent: String,
    },
    Unknown,
}

pub struct Pairing {
    offer: Option<(Offer, Vec<u8>)>,
    failures: u32,
    limiter: RateLimiter<IpAddr>,
    pending: Vec<Pending>,
    fingerprint: Vec<u8>,
}

fn clean_text(s: &str, max: usize) -> String {
    s.chars()
        .filter(|c| !c.is_control())
        .take(max)
        .collect::<String>()
        .trim()
        .to_string()
}

impl Pairing {
    /// `fingerprint` is the SHA-256 of the certificate's public key (SPKI).
    pub fn new(fingerprint: Vec<u8>) -> Self {
        Self {
            offer: None,
            failures: 0,
            limiter: RateLimiter::new(TRIES_PER_MINUTE, 60_000),
            pending: Vec::new(),
            fingerprint,
        }
    }

    pub fn set_fingerprint(&mut self, fp: Vec<u8>) {
        self.fingerprint = fp;
    }

    pub fn start(&mut self, now: u64) -> Offer {
        let raw = crypto::random_bytes(16);
        let offer = Offer {
            code: crypto::b64(&raw),
            expires_at: now + CODE_TTL_MS,
        };
        self.offer = Some((offer.clone(), raw));
        self.failures = 0;
        offer
    }

    pub fn cancel(&mut self) {
        self.offer = None;
    }

    pub fn active_offer(&mut self, now: u64) -> Option<Offer> {
        if self
            .offer
            .as_ref()
            .is_some_and(|(o, _)| now >= o.expires_at)
        {
            self.offer = None;
        }
        self.offer.as_ref().map(|(o, _)| o.clone())
    }

    fn expire(&mut self, now: u64) {
        self.pending
            .retain(|p| now.saturating_sub(p.created_at) < PENDING_TTL_MS);
    }

    pub fn begin(
        &mut self,
        ip: IpAddr,
        code: &str,
        phone_nonce: &str,
        name: &str,
        user_agent: &str,
        now: u64,
    ) -> Result<BeginOk, BeginError> {
        if !self.limiter.check(&ip, now) {
            return Err(BeginError::RateLimited);
        }
        self.expire(now);
        let Some(pn) = crypto::b64_decode(phone_nonce).filter(|n| n.len() >= 16 && n.len() <= 64)
        else {
            return Err(BeginError::BadInput);
        };
        let Some((offer, raw)) = self.offer.as_ref() else {
            return Err(if self.failures >= MAX_FAILURES {
                BeginError::LockedOut
            } else {
                BeginError::NoOffer
            });
        };
        if now >= offer.expires_at {
            self.offer = None;
            return Err(BeginError::Expired);
        }
        let given = crypto::b64_decode(code).unwrap_or_default();
        if !crypto::ct_eq(&given, raw) {
            self.failures += 1;
            if self.failures >= MAX_FAILURES {
                self.offer = None;
                return Err(BeginError::LockedOut);
            }
            return Err(BeginError::WrongCode);
        }
        if self
            .pending
            .iter()
            .filter(|p| p.state == PendingState::Waiting)
            .count()
            >= MAX_PENDING
        {
            return Err(BeginError::TooManyPending);
        }
        let raw = raw.clone();
        // Single use.
        self.offer = None;
        let sn = crypto::random_bytes(16);
        let check_code = crypto::check_code(&raw, &self.fingerprint, &pn, &sn);
        let token = crypto::random_token(32);
        let name = clean_text(name, 40);
        self.pending.push(Pending {
            id: crypto::random_token(9),
            token_hash: crypto::hash_token(&token),
            name: if name.is_empty() {
                "Phone".into()
            } else {
                name
            },
            user_agent: clean_text(user_agent, 200),
            ip,
            check_code: check_code.clone(),
            created_at: now,
            state: PendingState::Waiting,
        });
        Ok(BeginOk {
            pending_token: token,
            pc_nonce: crypto::b64(&sn),
            check_code,
        })
    }

    pub fn pending(&mut self, now: u64) -> Vec<PendingView> {
        self.expire(now);
        self.pending
            .iter()
            .filter(|p| p.state == PendingState::Waiting)
            .map(|p| PendingView {
                id: p.id.clone(),
                name: p.name.clone(),
                user_agent: p.user_agent.clone(),
                ip: p.ip.to_string(),
                check_code: p.check_code.clone(),
                created_at: p.created_at,
            })
            .collect()
    }

    /// PC side: confirm or deny a pending request by its public id.
    pub fn decide(&mut self, id: &str, confirm: bool, now: u64) -> bool {
        self.expire(now);
        match self
            .pending
            .iter_mut()
            .find(|p| p.id == id && p.state == PendingState::Waiting)
        {
            Some(p) => {
                p.state = if confirm {
                    PendingState::Confirmed
                } else {
                    PendingState::Denied
                };
                true
            }
            None => false,
        }
    }

    /// Phone side. A confirmed or denied request is removed once reported, so
    /// the device key can only be handed out once.
    pub fn poll(&mut self, token: &str, now: u64) -> PollResult {
        self.expire(now);
        let h = crypto::hash_token(token);
        let Some(i) = self
            .pending
            .iter()
            .position(|p| crypto::ct_eq(p.token_hash.as_bytes(), h.as_bytes()))
        else {
            return PollResult::Unknown;
        };
        match self.pending[i].state {
            PendingState::Waiting => PollResult::Waiting,
            PendingState::Denied => {
                self.pending.remove(i);
                PollResult::Denied
            }
            PendingState::Confirmed => {
                let p = self.pending.remove(i);
                PollResult::Confirmed {
                    name: p.name,
                    user_agent: p.user_agent,
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(n: u8) -> IpAddr {
        IpAddr::from([192, 168, 1, n])
    }
    fn nonce() -> String {
        crypto::random_token(16)
    }

    #[test]
    fn happy_path_and_single_use() {
        let mut p = Pairing::new(vec![7; 32]);
        let offer = p.start(0);
        let ok = p
            .begin(ip(2), &offer.code, &nonce(), "My phone", "UA", 1000)
            .unwrap();
        assert_eq!(ok.check_code.len(), 6);
        // Code is used up.
        assert_eq!(
            p.begin(ip(3), &offer.code, &nonce(), "x", "", 1001)
                .unwrap_err(),
            BeginError::NoOffer
        );
        assert_eq!(p.poll(&ok.pending_token, 1100), PollResult::Waiting);
        let list = p.pending(1100);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].check_code, ok.check_code);
        assert!(p.decide(&list[0].id, true, 1200));
        assert_eq!(
            p.poll(&ok.pending_token, 1300),
            PollResult::Confirmed {
                name: "My phone".into(),
                user_agent: "UA".into()
            }
        );
        // Key handed out only once.
        assert_eq!(p.poll(&ok.pending_token, 1400), PollResult::Unknown);
    }

    #[test]
    fn check_code_matches_formula() {
        let mut p = Pairing::new(vec![9; 32]);
        let offer = p.start(0);
        let pn = nonce();
        let ok = p.begin(ip(2), &offer.code, &pn, "", "", 1).unwrap();
        let expected = crypto::check_code(
            &crypto::b64_decode(&offer.code).unwrap(),
            &[9; 32],
            &crypto::b64_decode(&pn).unwrap(),
            &crypto::b64_decode(&ok.pc_nonce).unwrap(),
        );
        assert_eq!(ok.check_code, expected);
    }

    #[test]
    fn expiry() {
        let mut p = Pairing::new(vec![1; 32]);
        let offer = p.start(0);
        assert_eq!(
            p.begin(ip(2), &offer.code, &nonce(), "", "", CODE_TTL_MS)
                .unwrap_err(),
            BeginError::Expired
        );
        // Pending requests also expire.
        let offer = p.start(0);
        let ok = p.begin(ip(2), &offer.code, &nonce(), "", "", 10).unwrap();
        assert_eq!(
            p.poll(&ok.pending_token, 10 + PENDING_TTL_MS),
            PollResult::Unknown
        );
    }

    #[test]
    fn deny() {
        let mut p = Pairing::new(vec![1; 32]);
        let offer = p.start(0);
        let ok = p.begin(ip(2), &offer.code, &nonce(), "", "", 10).unwrap();
        let id = p.pending(10)[0].id.clone();
        assert!(p.decide(&id, false, 11));
        assert!(!p.decide(&id, true, 12), "already decided");
        assert_eq!(p.poll(&ok.pending_token, 12), PollResult::Denied);
        assert_eq!(p.poll(&ok.pending_token, 13), PollResult::Unknown);
    }

    #[test]
    fn rate_limit_per_ip() {
        let mut p = Pairing::new(vec![1; 32]);
        p.start(0);
        for i in 0..TRIES_PER_MINUTE {
            assert_eq!(
                p.begin(ip(2), "AAAA", &nonce(), "", "", i as u64)
                    .unwrap_err(),
                BeginError::WrongCode
            );
        }
        assert_eq!(
            p.begin(ip(2), "AAAA", &nonce(), "", "", 10).unwrap_err(),
            BeginError::RateLimited
        );
        assert_eq!(
            p.begin(ip(3), "AAAA", &nonce(), "", "", 10).unwrap_err(),
            BeginError::WrongCode
        );
    }

    #[test]
    fn global_lockout_after_failures() {
        let mut p = Pairing::new(vec![1; 32]);
        let offer = p.start(0);
        let mut last = None;
        for i in 0..MAX_FAILURES {
            last = Some(
                p.begin(ip(i as u8 + 1), "AAAA", &nonce(), "", "", 1)
                    .unwrap_err(),
            );
        }
        assert_eq!(last, Some(BeginError::LockedOut));
        // Even the right code no longer works.
        assert_eq!(
            p.begin(ip(200), &offer.code, &nonce(), "", "", 2)
                .unwrap_err(),
            BeginError::LockedOut
        );
        // A new offer resets it.
        let offer = p.start(3);
        assert!(p.begin(ip(201), &offer.code, &nonce(), "", "", 4).is_ok());
    }

    #[test]
    fn bad_nonce_rejected() {
        let mut p = Pairing::new(vec![1; 32]);
        let offer = p.start(0);
        assert_eq!(
            p.begin(ip(2), &offer.code, "short", "", "", 1).unwrap_err(),
            BeginError::BadInput
        );
        // Offer still usable after bad input.
        assert!(p.begin(ip(2), &offer.code, &nonce(), "", "", 2).is_ok());
    }

    #[test]
    fn names_are_cleaned() {
        let mut p = Pairing::new(vec![1; 32]);
        let offer = p.start(0);
        p.begin(
            ip(2),
            &offer.code,
            &nonce(),
            "  Evil\u{0}\nname that is way too long for the list ok  ",
            "",
            1,
        )
        .unwrap();
        let v = p.pending(1);
        assert!(!v[0].name.contains('\n'));
        assert!(v[0].name.chars().count() <= 40);
    }
}
