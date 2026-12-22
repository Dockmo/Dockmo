//! Ping to the default gateway (stays on the local network). Uses the
//! system `ping` tool, which has the needed permission on every OS.

use crate::run;
use std::net::Ipv4Addr;

pub fn gateway() -> Option<Ipv4Addr> {
    if cfg!(target_os = "linux") {
        // "default via 192.168.1.1 dev wlan0 ..."
        let s = run("ip", &["-4", "route", "show", "default"])?;
        return s
            .split_whitespace()
            .skip_while(|w| *w != "via")
            .nth(1)?
            .parse()
            .ok();
    }
    if cfg!(target_os = "macos") {
        let s = run("route", &["-n", "get", "default"])?;
        return s
            .lines()
            .find_map(|l| l.trim().strip_prefix("gateway:"))
            .and_then(|g| g.trim().parse().ok());
    }
    if cfg!(windows) {
        let s = run("route", &["print", "-4", "0.0.0.0"])?;
        return parse_windows_route(&s);
    }
    None
}

fn parse_windows_route(s: &str) -> Option<Ipv4Addr> {
    s.lines().find_map(|l| {
        let w: Vec<&str> = l.split_whitespace().collect();
        (w.len() >= 3 && w[0] == "0.0.0.0" && w[1] == "0.0.0.0")
            .then(|| w[2].parse().ok())
            .flatten()
    })
}

/// Round-trip time in milliseconds, or None if no reply within ~1 s.
pub fn ping(ip: Ipv4Addr) -> Option<f64> {
    let ip = ip.to_string();
    let out = if cfg!(windows) {
        run("ping", &["-n", "1", "-w", "1000", &ip])?
    } else if cfg!(target_os = "macos") {
        run("ping", &["-c", "1", "-t", "1", &ip])?
    } else {
        run("ping", &["-c", "1", "-W", "1", &ip])?
    };
    parse_ping(&out)
}

/// Finds "time=12.3 ms", "time<1ms" or "Zeit=3ms" style values.
pub fn parse_ping(out: &str) -> Option<f64> {
    let i = out
        .find("time=")
        .map(|i| i + 5)
        .or_else(|| out.find("time<").map(|i| i + 5))?;
    let num: String = out[i..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    num.replace(',', ".").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_outputs() {
        assert_eq!(
            parse_ping("64 bytes from 192.168.1.1: icmp_seq=1 ttl=64 time=3.41 ms"),
            Some(3.41)
        );
        assert_eq!(
            parse_ping("Reply from 192.168.1.1: bytes=32 time<1ms TTL=64"),
            Some(1.0)
        );
        assert_eq!(
            parse_ping("Reply from 192.168.1.1: bytes=32 time=12ms TTL=64"),
            Some(12.0)
        );
        assert_eq!(parse_ping("Request timed out."), None);
        let r = "===\nNetwork Destination        Netmask          Gateway       Interface  Metric\n          0.0.0.0          0.0.0.0      192.168.1.1    192.168.1.5     25\n";
        assert_eq!(parse_windows_route(r), Some(Ipv4Addr::new(192, 168, 1, 1)));
    }
}
