//! Outgoing connections for integrations: a small HTTP/1.1 client over TCP,
//! TLS, a Unix socket or a Windows named pipe, and plain/TLS streams for MQTT.
//!
//! TLS uses the bundled Mozilla roots. Home servers often have self-signed
//! certificates; those fail with `untrusted_cert:<sha256>` and the PC page
//! offers to trust exactly that certificate (pinned by SHA-256).

use http_body_util::{BodyExt, Full, Limited};
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use ring::digest;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::client::WebPkiServerVerifier;
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncWrite};
use tokio::net::TcpStream;

pub const TIMEOUT: Duration = Duration::from_secs(8);
/// Largest reply read from a service.
const MAX_BODY: usize = 4 << 20;

pub trait Io: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Io for T {}

pub fn sha256_hex(data: &[u8]) -> String {
    digest::digest(&digest::SHA256, data)
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[derive(Debug)]
struct PinVerifier {
    inner: Arc<WebPkiServerVerifier>,
    pin: String,
    seen: Arc<Mutex<String>>,
}

impl ServerCertVerifier for PinVerifier {
    fn verify_server_cert(
        &self,
        end_entity: &CertificateDer<'_>,
        intermediates: &[CertificateDer<'_>],
        server_name: &ServerName<'_>,
        ocsp: &[u8],
        now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let fp = sha256_hex(end_entity.as_ref());
        if !self.pin.is_empty() && fp.eq_ignore_ascii_case(&self.pin) {
            return Ok(ServerCertVerified::assertion());
        }
        *self.seen.lock().unwrap_or_else(|e| e.into_inner()) = fp;
        self.inner
            .verify_server_cert(end_entity, intermediates, server_name, ocsp, now)
    }
    fn verify_tls12_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls12_signature(m, c, d)
    }
    fn verify_tls13_signature(
        &self,
        m: &[u8],
        c: &CertificateDer<'_>,
        d: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        self.inner.verify_tls13_signature(m, c, d)
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.inner.supported_verify_schemes()
    }
}

/// TCP (optionally TLS) stream to host:port. `pin` = trusted cert SHA-256.
pub async fn connect(host: &str, port: u16, tls: bool, pin: &str) -> Result<Box<dyn Io>, String> {
    let tcp = tokio::time::timeout(TIMEOUT, TcpStream::connect((host, port)))
        .await
        .map_err(|_| "timeout".to_string())?
        .map_err(|_| "unreachable".to_string())?;
    let _ = tcp.set_nodelay(true);
    if !tls {
        return Ok(Box::new(tcp));
    }
    #[allow(deprecated)] // same provider as the LAN listener (cert.rs)
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let roots = Arc::new(rustls::RootCertStore {
        roots: webpki_roots::TLS_SERVER_ROOTS.to_vec(),
    });
    let inner = WebPkiServerVerifier::builder_with_provider(roots, provider.clone())
        .build()
        .map_err(|_| "tls".to_string())?;
    let seen = Arc::new(Mutex::new(String::new()));
    let verifier = PinVerifier {
        inner,
        pin: pin.to_string(),
        seen: seen.clone(),
    };
    let cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .map_err(|_| "tls".to_string())?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(verifier))
        .with_no_client_auth();
    let name = ServerName::try_from(host.to_string()).map_err(|_| "bad_host".to_string())?;
    let conn = tokio_rustls::TlsConnector::from(Arc::new(cfg));
    match tokio::time::timeout(TIMEOUT, conn.connect(name, tcp)).await {
        Err(_) => Err("timeout".into()),
        Ok(Ok(s)) => Ok(Box::new(s)),
        Ok(Err(_)) => {
            let fp = seen.lock().unwrap_or_else(|e| e.into_inner()).clone();
            Err(if fp.is_empty() {
                "tls".into()
            } else {
                format!("untrusted_cert:{fp}")
            })
        }
    }
}

/// Parsed `http(s)://host[:port][/path]`.
#[derive(Debug, PartialEq)]
pub struct Url {
    pub tls: bool,
    pub host: String,
    pub port: u16,
    pub path: String,
}

pub fn parse_url(url: &str) -> Result<Url, String> {
    let (tls, rest) = if let Some(r) = url.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = url.strip_prefix("http://") {
        (false, r)
    } else {
        return Err("bad_url".into());
    };
    let (auth, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    if auth.is_empty() || auth.contains('@') {
        return Err("bad_url".into());
    }
    let (host, port) = if let Some(h) = auth.strip_prefix('[') {
        let (h, p) = h.split_once(']').ok_or("bad_url")?;
        (h.to_string(), p.strip_prefix(':'))
    } else {
        match auth.rsplit_once(':') {
            Some((h, p)) => (h.to_string(), Some(p)),
            None => (auth.to_string(), None),
        }
    };
    let port = match port {
        Some(p) => p.parse().map_err(|_| "bad_url")?,
        None if tls => 443,
        None => 80,
    };
    if host.is_empty() || host.chars().any(|c| c.is_whitespace() || c == '/') {
        return Err("bad_url".into());
    }
    let path = path.trim_end_matches('/');
    Ok(Url {
        tls,
        host,
        port,
        path: path.to_string(),
    })
}

/// Where a request goes.
pub enum Via<'a> {
    /// Base URL from the settings; the request path is appended.
    Url(&'a str),
    /// Local engine socket (Docker/Podman): Unix path or `\\.\pipe\name`.
    Socket(&'a str),
}

pub struct Response {
    pub status: u16,
    pub body: Bytes,
}

impl Response {
    pub fn json(&self) -> Result<serde_json::Value, String> {
        serde_json::from_slice(&self.body).map_err(|_| "bad_reply".to_string())
    }
}

async fn open(via: &Via<'_>, pin: &str) -> Result<(Box<dyn Io>, String, String), String> {
    match via {
        Via::Url(u) => {
            let u = parse_url(u)?;
            let host_hdr = if (u.tls && u.port == 443) || (!u.tls && u.port == 80) {
                u.host.clone()
            } else if u.host.contains(':') {
                format!("[{}]:{}", u.host, u.port)
            } else {
                format!("{}:{}", u.host, u.port)
            };
            let io = connect(&u.host, u.port, u.tls, pin).await?;
            Ok((io, host_hdr, u.path))
        }
        Via::Socket(p) => Ok((open_socket(p).await?, "localhost".into(), String::new())),
    }
}

#[cfg(unix)]
async fn open_socket(path: &str) -> Result<Box<dyn Io>, String> {
    let s = tokio::time::timeout(TIMEOUT, tokio::net::UnixStream::connect(path))
        .await
        .map_err(|_| "timeout".to_string())?
        .map_err(|e| {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                "no_access".to_string()
            } else {
                "not_running".to_string()
            }
        })?;
    Ok(Box::new(s))
}

#[cfg(windows)]
async fn open_socket(path: &str) -> Result<Box<dyn Io>, String> {
    let p = tokio::net::windows::named_pipe::ClientOptions::new()
        .open(path)
        .map_err(|_| "not_running".to_string())?;
    Ok(Box::new(p))
}

/// One HTTP/1.1 request. `path` starts with '/'. Errors: unreachable,
/// timeout, tls, untrusted_cert:<fp>, bad_url, bad_reply.
pub async fn request(
    via: Via<'_>,
    pin: &str,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: Option<Vec<u8>>,
) -> Result<Response, String> {
    let fut = async {
        let (io, host, base) = open(&via, pin).await?;
        let (mut send, conn) = hyper::client::conn::http1::handshake(TokioIo::new(io))
            .await
            .map_err(|_| "unreachable".to_string())?;
        tokio::spawn(async move {
            let _ = conn.await;
        });
        let mut b = hyper::Request::builder()
            .method(method)
            .uri(match format!("{base}{path}") {
                u if u.is_empty() => "/".to_string(),
                u => u,
            })
            .header("host", host)
            .header("user-agent", concat!("Dockmo/", env!("CARGO_PKG_VERSION")))
            .header("accept", "application/json");
        for (k, v) in headers {
            b = b.header(*k, *v);
        }
        let has_body = body.is_some();
        if has_body {
            b = b.header("content-type", "application/json");
        }
        let req = b
            .body(Full::new(Bytes::from(body.unwrap_or_default())))
            .map_err(|_| "bad_url".to_string())?;
        let resp = send
            .send_request(req)
            .await
            .map_err(|_| "unreachable".to_string())?;
        let status = resp.status().as_u16();
        let body = Limited::new(resp.into_body(), MAX_BODY)
            .collect()
            .await
            .map_err(|_| "bad_reply".to_string())?
            .to_bytes();
        Ok(Response { status, body })
    };
    tokio::time::timeout(TIMEOUT * 2, fut)
        .await
        .map_err(|_| "timeout".to_string())?
}

/// GET returning JSON; non-2xx becomes `auth` (401/403) or `http_<code>`.
pub async fn get_json(
    via: Via<'_>,
    pin: &str,
    path: &str,
    headers: &[(&str, &str)],
) -> Result<serde_json::Value, String> {
    let r = request(via, pin, "GET", path, headers, None).await?;
    check(&r)?;
    r.json()
}

pub fn check(r: &Response) -> Result<(), String> {
    match r.status {
        200..=299 => Ok(()),
        401 | 403 => Err("auth".into()),
        404 => Err("not_found".into()),
        s => Err(format!("http_{s}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        let u = parse_url("http://ha.local:8123/").unwrap();
        assert_eq!(
            (u.tls, u.host.as_str(), u.port, u.path.as_str()),
            (false, "ha.local", 8123, "")
        );
        let u = parse_url("https://[fd00::1]/jf").unwrap();
        assert_eq!(
            (u.host.as_str(), u.port, u.path.as_str()),
            ("fd00::1", 443, "/jf")
        );
        assert!(parse_url("ftp://x").is_err());
        assert!(parse_url("http://user:pw@x").is_err());
        assert!(parse_url("http://").is_err());
        assert!(parse_url("http://x:notaport").is_err());
    }

    #[tokio::test]
    async fn http_roundtrip_and_errors() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            for _ in 0..2 {
                let (mut s, _) = l.accept().await.unwrap();
                let mut buf = vec![0u8; 4096];
                let n = s.read(&mut buf).await.unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let reply = if req.contains("x-token: t") {
                    "HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\n\r\n7\r\n{\"a\":1}\r\n0\r\n\r\n"
                } else {
                    "HTTP/1.1 401 No\r\ncontent-length: 0\r\n\r\n"
                };
                s.write_all(reply.as_bytes()).await.unwrap();
            }
        });
        let base = format!("http://127.0.0.1:{port}");
        let v = get_json(Via::Url(&base), "", "/x", &[("x-token", "t")])
            .await
            .unwrap();
        assert_eq!(v["a"], 1);
        let e = get_json(Via::Url(&base), "", "/x", &[]).await.unwrap_err();
        assert_eq!(e, "auth");
        let closed = format!("http://127.0.0.1:{}", 1);
        assert!(get_json(Via::Url(&closed), "", "/", &[]).await.is_err());
    }

    /// Self-signed cert: refused with its fingerprint, then accepted once pinned.
    #[tokio::test]
    async fn tls_pinning() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let dir = tempfile::tempdir().unwrap();
        let b = crate::cert::load_or_create(dir.path(), &["127.0.0.1".into()]).unwrap();
        let fp = sha256_hex(b.cert.as_ref());
        let acc = crate::cert::tls_acceptor(&b).unwrap();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        tokio::spawn(async move {
            loop {
                let (s, _) = l.accept().await.unwrap();
                let acc = acc.clone();
                tokio::spawn(async move {
                    if let Ok(mut t) = acc.accept(s).await {
                        let mut buf = [0u8; 2048];
                        let _ = t.read(&mut buf).await;
                        let _ = t
                            .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\n\r\n{}")
                            .await;
                        let _ = t.shutdown().await;
                    }
                });
            }
        });
        let url = format!("https://127.0.0.1:{port}");
        let e = get_json(Via::Url(&url), "", "/", &[]).await.unwrap_err();
        assert_eq!(e, format!("untrusted_cert:{fp}"));
        let wrong = "00".repeat(32);
        assert!(get_json(Via::Url(&url), &wrong, "/", &[]).await.is_err());
        assert!(get_json(Via::Url(&url), &fp, "/", &[])
            .await
            .unwrap()
            .is_object());
    }
}
