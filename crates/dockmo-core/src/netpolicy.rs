//! Which peers may connect, and which Host and Origin headers are accepted.
//!
//! Default: loopback, RFC 1918, IPv4 link-local, IPv6 unique-local and
//! link-local. Two PC-only toggles widen this:
//! - `allow_vpn`: also CGNAT/VPN ranges (100.64.0.0/10, used by Tailscale and
//!   carrier NAT).
//! - trusted subnets ("Trust this network"): the PC's own subnet on a network
//!   that hands out non-private addresses (seen in M0: 11.22.0.0/16). Only the
//!   exact subnets the user trusted are added, never "any address".

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

/// An IPv4 subnet, e.g. 11.22.0.0/16.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Subnet {
    pub network: Ipv4Addr,
    pub prefix: u8,
}

impl Subnet {
    /// Subnet of `ip` with `netmask`. Prefix lengths below /8 are refused so a
    /// broken netmask can't turn into "trust the whole internet".
    pub fn from_addr_mask(ip: Ipv4Addr, netmask: Ipv4Addr) -> Option<Self> {
        let m = u32::from(netmask);
        let prefix = m.leading_ones() as u8;
        // Must be a contiguous mask.
        if m.checked_shl(prefix as u32).unwrap_or(0) != 0 || prefix < 8 {
            return None;
        }
        Some(Subnet {
            network: Ipv4Addr::from(u32::from(ip) & m),
            prefix,
        })
    }

    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        if self.prefix == 0 || self.prefix > 32 {
            return false;
        }
        let m = u32::MAX << (32 - self.prefix as u32);
        (u32::from(ip) & m) == (u32::from(self.network) & m)
    }
}

impl std::fmt::Display for Subnet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}/{}", self.network, self.prefix)
    }
}

#[derive(Clone, Debug, Default)]
pub struct NetPolicy {
    pub allow_vpn: bool,
    pub trusted: Vec<Subnet>,
}

/// Why an address was accepted; useful in logs and the admin page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeerClass {
    Loopback,
    Private,
    Vpn,
    TrustedSubnet,
    Refused,
}

pub fn is_cgnat(ip: Ipv4Addr) -> bool {
    (u32::from(ip) & 0xffc0_0000) == 0x6440_0000
}

fn v4_private(ip: Ipv4Addr) -> bool {
    ip.is_private() || ip.is_link_local()
}

fn v6_local(ip: Ipv6Addr) -> bool {
    let first = ip.segments()[0];
    (first & 0xfe00) == 0xfc00 || (first & 0xffc0) == 0xfe80
}

impl NetPolicy {
    pub fn classify(&self, ip: IpAddr) -> PeerClass {
        let ip = match ip {
            IpAddr::V6(v6) => match v6.to_ipv4_mapped() {
                Some(v4) => IpAddr::V4(v4),
                None => IpAddr::V6(v6),
            },
            v4 => v4,
        };
        match ip {
            IpAddr::V4(v4) => {
                if v4.is_loopback() {
                    PeerClass::Loopback
                } else if v4_private(v4) {
                    PeerClass::Private
                } else if is_cgnat(v4) {
                    if self.allow_vpn {
                        PeerClass::Vpn
                    } else {
                        PeerClass::Refused
                    }
                } else if !v4.is_unspecified()
                    && !v4.is_broadcast()
                    && !v4.is_multicast()
                    && self.trusted.iter().any(|s| s.contains(v4))
                {
                    PeerClass::TrustedSubnet
                } else {
                    PeerClass::Refused
                }
            }
            IpAddr::V6(v6) => {
                if v6.is_loopback() {
                    PeerClass::Loopback
                } else if v6_local(v6) {
                    PeerClass::Private
                } else {
                    PeerClass::Refused
                }
            }
        }
    }

    pub fn allows(&self, ip: IpAddr) -> bool {
        self.classify(ip) != PeerClass::Refused
    }
}

/// True if `ip` is a LAN IPv4 address we can advertise without any toggle.
pub fn is_private_lan_v4(ip: Ipv4Addr) -> bool {
    !ip.is_loopback() && v4_private(ip)
}

/// A subnet the user may choose to trust: not loopback, not CGNAT (that is the
/// VPN toggle), not private already, not unspecified.
pub fn subnet_trustable(ip: Ipv4Addr) -> bool {
    !(ip.is_loopback()
        || ip.is_unspecified()
        || ip.is_multicast()
        || ip.is_broadcast()
        || is_cgnat(ip)
        || v4_private(ip))
}

/// Accepted Host header values (lowercase, always with port; also bare names
/// when the port is 443).
pub fn allowed_hosts(ips: &[IpAddr], local_name: Option<&str>, port: u16) -> HashSet<String> {
    let mut names: Vec<String> = vec!["localhost".into(), "127.0.0.1".into(), "[::1]".into()];
    if let Some(n) = local_name.filter(|n| !n.is_empty()) {
        names.push(format!("{n}.local"));
    }
    for ip in ips {
        names.push(match ip {
            IpAddr::V4(v4) => v4.to_string(),
            IpAddr::V6(v6) => format!("[{v6}]"),
        });
    }
    let mut set = HashSet::new();
    for n in names {
        let n = n.to_ascii_lowercase();
        set.insert(format!("{n}:{port}"));
        if port == 443 {
            set.insert(n);
        }
    }
    set
}

/// Host header check (blocks DNS rebinding).
pub fn host_allowed(host: &str, allowed: &HashSet<String>) -> bool {
    allowed.contains(&host.trim().to_ascii_lowercase())
}

/// Origin must be exactly our own origin for that Host. `scheme` is "https"
/// for the LAN listener and "http" for the admin listener.
pub fn origin_allowed(origin: &str, scheme: &str, host: &str) -> bool {
    origin.eq_ignore_ascii_case(&format!("{scheme}://{host}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ip(s: &str) -> IpAddr {
        s.parse().unwrap()
    }
    fn v4(s: &str) -> Ipv4Addr {
        s.parse().unwrap()
    }

    #[test]
    fn default_allows_local_ranges() {
        let p = NetPolicy::default();
        for s in [
            "127.0.0.1",
            "10.0.0.5",
            "172.16.0.1",
            "172.31.255.254",
            "192.168.1.20",
            "169.254.10.10",
            "::1",
            "fd12:3456::1",
            "fe80::1",
            "::ffff:192.168.1.2",
        ] {
            assert!(p.allows(ip(s)), "{s} should be allowed");
        }
    }

    #[test]
    fn default_refuses_public_vpn_and_odd() {
        let p = NetPolicy::default();
        for s in [
            "8.8.8.8",
            "172.32.0.1",
            "172.15.255.255",
            "100.64.1.1",
            "100.127.0.1",
            "11.22.1.1",
            "0.0.0.0",
            "255.255.255.255",
            "224.0.0.1",
            "2001:db8::1",
            "::ffff:8.8.8.8",
            "::ffff:100.64.0.1",
            "fec0::1",
            "::",
        ] {
            assert!(!p.allows(ip(s)), "{s} should be refused");
        }
    }

    #[test]
    fn vpn_toggle() {
        let p = NetPolicy {
            allow_vpn: true,
            trusted: vec![],
        };
        assert_eq!(p.classify(ip("100.100.1.1")), PeerClass::Vpn);
        assert!(!p.allows(ip("8.8.8.8")));
    }

    #[test]
    fn trusted_subnet_only_that_subnet() {
        let s = Subnet::from_addr_mask(v4("11.22.0.10"), v4("255.255.0.0")).unwrap();
        assert_eq!(s.to_string(), "11.22.0.0/16");
        let p = NetPolicy {
            allow_vpn: false,
            trusted: vec![s],
        };
        assert_eq!(p.classify(ip("11.22.0.11")), PeerClass::TrustedSubnet);
        assert_eq!(p.classify(ip("::ffff:11.22.0.9")), PeerClass::TrustedSubnet);
        assert!(!p.allows(ip("11.23.0.1")));
        assert!(!p.allows(ip("8.8.8.8")));
        assert!(!p.allows(ip("100.64.0.1")));
    }

    #[test]
    fn subnet_masks() {
        assert!(Subnet::from_addr_mask(v4("1.2.3.4"), v4("0.0.0.0")).is_none());
        assert!(Subnet::from_addr_mask(v4("1.2.3.4"), v4("254.0.0.0")).is_none());
        assert!(Subnet::from_addr_mask(v4("1.2.3.4"), v4("255.0.255.0")).is_none());
        let s = Subnet::from_addr_mask(v4("1.2.3.4"), v4("255.255.255.255")).unwrap();
        assert!(s.contains(v4("1.2.3.4")));
        assert!(!s.contains(v4("1.2.3.5")));
    }

    #[test]
    fn trustable() {
        assert!(subnet_trustable(v4("11.22.0.10")));
        assert!(!subnet_trustable(v4("100.100.1.1")));
        assert!(!subnet_trustable(v4("127.0.0.1")));
        assert!(!subnet_trustable(v4("192.168.1.1")));
    }

    #[test]
    fn hosts_and_origins() {
        let h = allowed_hosts(&[ip("192.168.1.20")], Some("My-Mac"), 8765);
        for ok in [
            "192.168.1.20:8765",
            "localhost:8765",
            "[::1]:8765",
            "MY-MAC.local:8765",
        ] {
            assert!(host_allowed(ok, &h), "{ok}");
        }
        for bad in [
            "",
            "192.168.1.20",
            "192.168.1.20:8766",
            "evil.example:8765",
            "my-mac.local.evil.example:8765",
            "my-mac:8765",
        ] {
            assert!(!host_allowed(bad, &h), "{bad}");
        }
        let h443 = allowed_hosts(&[], Some("mac"), 443);
        assert!(host_allowed("mac.local", &h443));
        let host = "192.168.1.20:8765";
        assert!(origin_allowed("https://192.168.1.20:8765", "https", host));
        assert!(!origin_allowed("http://192.168.1.20:8765", "https", host));
        assert!(!origin_allowed("null", "https", host));
        assert!(!origin_allowed("https://evil.example", "https", host));
    }
}
