//! Is the program at the other end of a loopback connection run by the same
//! user as Dockmo? Anything unclear counts as no.

use std::net::SocketAddr;

#[cfg(target_os = "linux")]
pub fn is_same_user(peer: SocketAddr, server_port: u16) -> bool {
    // SAFETY: getuid has no preconditions and can't fail.
    let me = unsafe { libc::getuid() };
    let read = |p| std::fs::read_to_string(p).unwrap_or_default();
    let tables = read("/proc/net/tcp") + &read("/proc/net/tcp6");
    owned_by(&tables, peer.port(), server_port, me)
}

/// Checks the client's end of the connection in `/proc/net/tcp` format. Every
/// established match has to belong to `uid`.
#[cfg(any(target_os = "linux", test))]
fn owned_by(tables: &str, client_port: u16, server_port: u16, uid: u32) -> bool {
    let port = |addr: &str| {
        addr.rsplit_once(':')
            .and_then(|(_, p)| u16::from_str_radix(p, 16).ok())
    };
    let mut found = false;
    for line in tables.lines() {
        // sl local remote state queues timer retransmits uid ...
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 8
            || f[3] != "01"
            || port(f[1]) != Some(client_port)
            || port(f[2]) != Some(server_port)
        {
            continue;
        }
        if f[7].parse() != Ok(uid) {
            return false;
        }
        found = true;
    }
    found
}

#[cfg(target_os = "macos")]
pub fn is_same_user(peer: SocketAddr, server_port: u16) -> bool {
    // SAFETY: getuid has no preconditions and can't fail.
    let me = unsafe { libc::getuid() };
    let out = std::process::Command::new("/usr/sbin/lsof")
        .args(["-nP", "-a", "-u", &me.to_string()])
        .args([
            &format!("-iTCP:{}", peer.port()),
            "-sTCP:ESTABLISHED",
            "-Fn",
        ])
        .output();
    let want = format!("n{peer}->");
    let end = format!(":{server_port}");
    out.is_ok_and(|o| {
        String::from_utf8_lossy(&o.stdout)
            .lines()
            .any(|l| l.starts_with(&want) && l.ends_with(&end))
    })
}

/// Windows doesn't show other accounts a program's command line, so there is
/// nothing to protect here.
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
pub fn is_same_user(_peer: SocketAddr, _server_port: u16) -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_socket_table() {
        let row = |local: &str, remote: &str, state: &str, uid: u32| {
            format!("   1: {local} {remote} {state} 00000000:00000000 00:00000000 00000000  {uid}        0 12345 1\n")
        };
        // 0x223E = 8766, 0xC350 = 50000.
        let (c, s) = ("0100007F:C350", "0100007F:223E");
        let server_end = row(s, c, "01", 1000);
        let mine = server_end.clone() + &row(c, s, "01", 1000);
        assert!(owned_by(&mine, 50000, 8766, 1000));
        assert!(!owned_by(&mine, 50000, 8766, 1001));
        assert!(!owned_by(&server_end, 50000, 8766, 1000));
        assert!(!owned_by(&row(c, s, "06", 1000), 50000, 8766, 1000));
        // Same port on another loopback address, other user: refuse.
        let both = mine + &row("0200007F:C350", s, "01", 1001);
        assert!(!owned_by(&both, 50000, 8766, 1000));
    }

    #[test]
    fn own_connection() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let c = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
        let (_s, peer) = l.accept().unwrap();
        assert_eq!(peer, c.local_addr().unwrap());
        assert!(is_same_user(peer, port));
    }
}
