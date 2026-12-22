//! Reads this computer's network interfaces and name.

use dockmo_core::netpolicy::{self, NetPolicy, Subnet};
use std::net::{IpAddr, Ipv4Addr};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Iface {
    pub name: String,
    pub ip: Ipv4Addr,
    pub subnet: Option<Subnet>,
}

/// Non-loopback IPv4 interfaces.
pub fn interfaces() -> Vec<Iface> {
    let mut v: Vec<Iface> = if_addrs::get_if_addrs()
        .unwrap_or_default()
        .into_iter()
        .filter_map(|i| match &i.addr {
            if_addrs::IfAddr::V4(a) if !a.ip.is_loopback() && !a.ip.is_unspecified() => {
                Some(Iface {
                    name: i.name.clone(),
                    ip: a.ip,
                    subnet: Subnet::from_addr_mask(a.ip, a.netmask),
                })
            }
            _ => None,
        })
        .collect();
    v.sort_by_key(|i| (i.ip, i.name.clone()));
    v.dedup_by_key(|i| i.ip);
    v
}

/// Addresses phones may use to reach us under `policy`, best first
/// (private LAN, then trusted subnets, then VPN).
pub fn advertised(ifaces: &[Iface], policy: &NetPolicy) -> Vec<IpAddr> {
    use netpolicy::PeerClass::*;
    let mut ranked: Vec<(u8, Ipv4Addr)> = ifaces
        .iter()
        .filter_map(|i| {
            let rank = match policy.classify(IpAddr::V4(i.ip)) {
                Private => 0,
                TrustedSubnet => 1,
                Vpn => 2,
                _ => return None,
            };
            Some((rank, i.ip))
        })
        .collect();
    ranked.sort();
    ranked.into_iter().map(|(_, ip)| IpAddr::V4(ip)).collect()
}

/// Interfaces on a non-private network whose subnet the user could trust.
pub fn trustable(ifaces: &[Iface]) -> Vec<(String, Ipv4Addr, Subnet)> {
    ifaces
        .iter()
        .filter(|i| netpolicy::subnet_trustable(i.ip))
        .filter_map(|i| i.subnet.map(|s| (i.name.clone(), i.ip, s)))
        .collect()
}

/// The name the machine answers to on mDNS, lowercased (without ".local").
pub fn local_name() -> String {
    let run = |cmd: &str, args: &[&str]| {
        std::process::Command::new(cmd)
            .args(args)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
            .filter(|s| !s.is_empty())
    };
    let name = if cfg!(target_os = "macos") {
        run("scutil", &["--get", "LocalHostName"])
    } else {
        None
    }
    .or_else(|| std::env::var("COMPUTERNAME").ok())
    .or_else(|| run("hostname", &[]))
    .unwrap_or_else(|| "computer".into());
    let n: String = name
        .split('.')
        .next()
        .unwrap_or("computer")
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect::<String>()
        .to_ascii_lowercase();
    if n.is_empty() {
        "computer".into()
    } else {
        n
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface(ip: &str, mask: &str) -> Iface {
        let ip: Ipv4Addr = ip.parse().unwrap();
        Iface {
            name: "en0".into(),
            ip,
            subnet: Subnet::from_addr_mask(ip, mask.parse().unwrap()),
        }
    }

    #[test]
    fn advertised_respects_policy() {
        let ifs = vec![
            iface("11.22.0.10", "255.255.0.0"),
            iface("192.168.1.5", "255.255.255.0"),
            iface("100.100.1.1", "255.192.0.0"),
        ];
        let p = NetPolicy::default();
        assert_eq!(advertised(&ifs, &p), vec![IpAddr::from([192, 168, 1, 5])]);
        let p = NetPolicy {
            allow_vpn: true,
            trusted: vec![ifs[0].subnet.unwrap()],
        };
        let a = advertised(&ifs, &p);
        assert_eq!(a.len(), 3);
        assert_eq!(a[0], IpAddr::from([192, 168, 1, 5]));
        assert_eq!(a[1], IpAddr::from([11, 22, 0, 10]));
        let t = trustable(&ifs);
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].2.to_string(), "11.22.0.0/16");
    }
}
