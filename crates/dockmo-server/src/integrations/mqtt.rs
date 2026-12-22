//! Minimal MQTT 3.1.1 client: connect, subscribe, QoS 0 publish, ping.
//! Enough for a broker's retained/live values and Bambu Lab LAN mode.

use super::net::Io;
use tokio::io::{AsyncReadExt, AsyncWriteExt, ReadHalf, WriteHalf};

const MAX_PACKET: usize = 1 << 20;

fn put_str(out: &mut Vec<u8>, s: &[u8]) {
    out.extend_from_slice(&(s.len() as u16).to_be_bytes());
    out.extend_from_slice(s);
}

fn frame(kind: u8, body: Vec<u8>) -> Vec<u8> {
    let mut out = vec![kind];
    let mut n = body.len();
    loop {
        let mut b = (n % 128) as u8;
        n /= 128;
        if n > 0 {
            b |= 0x80;
        }
        out.push(b);
        if n == 0 {
            break;
        }
    }
    out.extend(body);
    out
}

pub fn connect_packet(client_id: &str, user: &str, pass: &str, keepalive_s: u16) -> Vec<u8> {
    let mut b = Vec::new();
    put_str(&mut b, b"MQTT");
    b.push(4); // 3.1.1
    let mut flags = 0x02; // clean session
    if !user.is_empty() {
        flags |= 0x80;
        if !pass.is_empty() {
            flags |= 0x40;
        }
    }
    b.push(flags);
    b.extend_from_slice(&keepalive_s.to_be_bytes());
    put_str(&mut b, client_id.as_bytes());
    if !user.is_empty() {
        put_str(&mut b, user.as_bytes());
        if !pass.is_empty() {
            put_str(&mut b, pass.as_bytes());
        }
    }
    frame(0x10, b)
}

pub fn subscribe_packet(pid: u16, topics: &[String]) -> Vec<u8> {
    let mut b = pid.to_be_bytes().to_vec();
    for t in topics {
        put_str(&mut b, t.as_bytes());
        b.push(0); // QoS 0
    }
    frame(0x82, b)
}

pub fn publish_packet(topic: &str, payload: &[u8], retain: bool) -> Vec<u8> {
    let mut b = Vec::new();
    put_str(&mut b, topic.as_bytes());
    b.extend_from_slice(payload);
    frame(0x30 | retain as u8, b)
}

pub const PINGREQ: [u8; 2] = [0xC0, 0];

#[derive(Debug, PartialEq)]
pub enum Packet {
    ConnAck(u8),
    Publish { topic: String, payload: Vec<u8> },
    Other(u8),
}

pub async fn read_packet<R: AsyncReadExt + Unpin>(r: &mut R) -> Result<Packet, String> {
    let kind = r.read_u8().await.map_err(|_| "closed")?;
    let mut len = 0usize;
    let mut mul = 1usize;
    for i in 0..4 {
        let b = r.read_u8().await.map_err(|_| "closed")?;
        len += (b & 0x7f) as usize * mul;
        mul *= 128;
        if b & 0x80 == 0 {
            break;
        }
        if i == 3 {
            return Err("bad_reply".into());
        }
    }
    if len > MAX_PACKET {
        return Err("bad_reply".into());
    }
    let mut body = vec![0u8; len];
    r.read_exact(&mut body).await.map_err(|_| "closed")?;
    Ok(match kind >> 4 {
        2 => Packet::ConnAck(*body.get(1).unwrap_or(&0xff)),
        3 => {
            if body.len() < 2 {
                return Err("bad_reply".into());
            }
            let tl = u16::from_be_bytes([body[0], body[1]]) as usize;
            let mut start = 2 + tl;
            if body.len() < start {
                return Err("bad_reply".into());
            }
            let topic = String::from_utf8_lossy(&body[2..start]).to_string();
            if (kind >> 1) & 3 > 0 {
                start += 2; // packet id (QoS 1/2 from the broker)
            }
            Packet::Publish {
                topic,
                payload: body.get(start..).unwrap_or(&[]).to_vec(),
            }
        }
        k => Packet::Other(k),
    })
}

pub struct Client {
    pub rd: ReadHalf<Box<dyn Io>>,
    pub wr: WriteHalf<Box<dyn Io>>,
}

/// Sends CONNECT and waits for CONNACK. Errors: auth, refused, closed.
pub async fn handshake(
    io: Box<dyn Io>,
    client_id: &str,
    user: &str,
    pass: &str,
) -> Result<Client, String> {
    let (mut rd, mut wr) = tokio::io::split(io);
    wr.write_all(&connect_packet(client_id, user, pass, 30))
        .await
        .map_err(|_| "closed")?;
    let ack = tokio::time::timeout(super::net::TIMEOUT, read_packet(&mut rd))
        .await
        .map_err(|_| "timeout")??;
    match ack {
        Packet::ConnAck(0) => Ok(Client { rd, wr }),
        Packet::ConnAck(4 | 5) => Err("auth".into()),
        _ => Err("refused".into()),
    }
}

impl Client {
    pub async fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        self.wr
            .write_all(bytes)
            .await
            .map_err(|_| "closed".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remaining_length_encoding() {
        let p = publish_packet("t", &[0u8; 200], false);
        // 2 + 1 + 200 = 203 -> 0xCB 0x01
        assert_eq!(&p[..3], &[0x30, 0xCB, 0x01]);
        let c = connect_packet("id", "u", "p", 30);
        assert_eq!(c[0], 0x10);
        assert_eq!(c[2..8], [0, 4, b'M', b'Q', b'T', b'T']);
        assert_eq!(c[9], 0xC2);
    }

    #[tokio::test]
    async fn parse_publish() {
        let p = publish_packet("a/b", b"42", true);
        let mut r: &[u8] = &p;
        assert_eq!(
            read_packet(&mut r).await.unwrap(),
            Packet::Publish {
                topic: "a/b".into(),
                payload: b"42".to_vec()
            }
        );
    }

    /// Fake broker: checks CONNECT credentials, answers SUBSCRIBE with a
    /// retained value, echoes our PUBLISH back.
    #[tokio::test]
    async fn fake_broker_roundtrip() {
        use tokio::io::AsyncWriteExt;
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                tokio::spawn(async move {
                    let mut kind = [0u8; 1];
                    let _ = tokio::io::AsyncReadExt::read_exact(&mut s, &mut kind).await;
                    let len = tokio::io::AsyncReadExt::read_u8(&mut s).await.unwrap() as usize;
                    let mut body = vec![0u8; len];
                    tokio::io::AsyncReadExt::read_exact(&mut s, &mut body)
                        .await
                        .unwrap();
                    let good = body.windows(4).any(|w| w == b"\0\x02pw");
                    s.write_all(&[0x20, 2, 0, if good { 0 } else { 5 }])
                        .await
                        .unwrap();
                    if !good {
                        return;
                    }
                    loop {
                        let Ok(p) = read_raw(&mut s).await else {
                            return;
                        };
                        match p.0 >> 4 {
                            8 => s
                                .write_all(&publish_packet("home/temp", b"21.5", true))
                                .await
                                .unwrap(),
                            3 => s.write_all(&frame(p.0, p.1)).await.unwrap(),
                            _ => {}
                        }
                    }
                });
            }
        });
        async fn read_raw(s: &mut tokio::net::TcpStream) -> Result<(u8, Vec<u8>), ()> {
            use tokio::io::AsyncReadExt;
            let k = s.read_u8().await.map_err(|_| ())?;
            let n = s.read_u8().await.map_err(|_| ())? as usize;
            let mut b = vec![0u8; n];
            s.read_exact(&mut b).await.map_err(|_| ())?;
            Ok((k, b))
        }
        let io = super::super::net::connect("127.0.0.1", port, false, "")
            .await
            .unwrap();
        assert_eq!(handshake(io, "t", "u", "bad").await.err().unwrap(), "auth");
        let io = super::super::net::connect("127.0.0.1", port, false, "")
            .await
            .unwrap();
        let mut c = handshake(io, "t", "u", "pw").await.unwrap();
        c.send(&subscribe_packet(1, &["home/#".into()]))
            .await
            .unwrap();
        assert_eq!(
            read_packet(&mut c.rd).await.unwrap(),
            Packet::Publish {
                topic: "home/temp".into(),
                payload: b"21.5".to_vec()
            }
        );
        c.send(&publish_packet("home/lamp/set", b"ON", false))
            .await
            .unwrap();
        assert_eq!(
            read_packet(&mut c.rd).await.unwrap(),
            Packet::Publish {
                topic: "home/lamp/set".into(),
                payload: b"ON".to_vec()
            }
        );
    }
}
