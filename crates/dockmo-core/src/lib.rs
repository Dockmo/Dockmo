//! Dockmo core logic. No OS-specific code and no networking here, so all of it
//! can be unit-tested: pairing, device keys, permissions, the network policy,
//! rate limits and config.

pub mod ai;
pub mod automation;
pub mod config;
pub mod crypto;
pub mod devices;
pub mod ics;
pub mod integrations;
pub mod layout;
pub mod netpolicy;
pub mod pairing;
pub mod permissions;
pub mod photos;
pub mod protocol;
pub mod ratelimit;
pub mod sitting;

/// Milliseconds since the Unix epoch.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}
