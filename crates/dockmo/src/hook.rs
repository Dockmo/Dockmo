//! `dockmo hook <claude|codex|cursor>`: the command AI tools run as a hook.
//!
//! Reads the event JSON on stdin, passes it to the running helper over
//! 127.0.0.1 (port and secret from the private hook.json file), and prints
//! what the phone answered. It must never get in the way: if the helper is
//! not running, nobody answers, or anything fails, it prints nothing and
//! exits 0, so the tool shows its normal prompt on the PC.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::time::Duration;

const MAX_INPUT: u64 = 4 * 1024 * 1024;

pub fn run(tool: &str) -> ! {
    if let Some(out) = ask(tool) {
        let mut so = std::io::stdout();
        let _ = so.write_all(out.as_bytes());
        let _ = so.flush();
    }
    std::process::exit(0);
}

fn read_stdin() -> Option<(Vec<u8>, serde_json::Value)> {
    let mut input = Vec::new();
    std::io::stdin()
        .take(MAX_INPUT)
        .read_to_end(&mut input)
        .ok()?;
    // Some tools prefix a UTF-8 byte order mark on Windows.
    let text = String::from_utf8_lossy(&input);
    let text = text.trim_start_matches('\u{feff}');
    let payload = serde_json::from_str(text).ok()?;
    Some((input, payload))
}

fn ask(tool: &str) -> Option<String> {
    let (_, payload) = read_stdin()?;
    let dir = dockmo_core::config::data_dir();
    let wait = dockmo_core::config::Config::parse(
        &std::fs::read_to_string(dir.join("config.toml")).unwrap_or_default(),
    )
    .map(|c| c.ai_hook_wait_s)
    .unwrap_or(90)
    .min(dockmo_core::config::MAX_HOOK_WAIT_S);
    let body = serde_json::json!({ "tool": tool, "payload": payload }).to_string();
    send(
        &body,
        Duration::from_secs(1),
        Duration::from_secs(wait + 10),
    )
}

/// Asks a Dockmo that is already running for this user to open its settings
/// page. False if none answers.
pub fn open_running() -> bool {
    post(
        dockmo_server::admin::OPEN_PATH,
        "",
        Duration::from_millis(500),
        Duration::from_secs(3),
    )
    .is_some()
}

/// Asks a running Dockmo to quit and waits until it is gone. `Err` if it
/// stays (an older version doesn't know the question).
pub fn quit_running() -> Result<(), ()> {
    let up = || {
        let dir = dockmo_core::config::data_dir();
        std::fs::read_to_string(dir.join(dockmo_server::HOOK_INFO_FILE))
            .ok()
            .and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok())
            .and_then(|v| v.get("port")?.as_u64())
            .is_some_and(|p| {
                let addr = SocketAddr::from(([127, 0, 0, 1], p as u16));
                TcpStream::connect_timeout(&addr, Duration::from_millis(500)).is_ok()
            })
    };
    // The port alone could belong to some other program by now.
    let known = post(
        dockmo_server::admin::QUIT_PATH,
        "",
        Duration::from_millis(500),
        Duration::from_secs(3),
    )
    .is_some();
    if !known {
        return if open_running() { Err(()) } else { Ok(()) };
    }
    for _ in 0..50 {
        if !up() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Err(())
}

fn send(body: &str, connect: Duration, read: Duration) -> Option<String> {
    post(dockmo_server::admin::HOOK_PATH, body, connect, read)
}

/// POSTs to the running helper; returns the `out` field.
fn post(path: &str, body: &str, connect: Duration, read: Duration) -> Option<String> {
    let dir = dockmo_core::config::data_dir();
    let info: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(dockmo_server::HOOK_INFO_FILE)).ok()?,
    )
    .ok()?;
    let port = info.get("port")?.as_u64()? as u16;
    let token = info.get("token")?.as_str()?;
    let addr = SocketAddr::from(([127, 0, 0, 1], port));
    let mut s = TcpStream::connect_timeout(&addr, connect).ok()?;
    s.set_read_timeout(Some(read)).ok()?;
    s.set_write_timeout(Some(Duration::from_secs(5))).ok()?;
    let req = format!(
        "POST {path} HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nContent-Type: application/json\r\n{}: {token}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        dockmo_server::admin::HOOK_HEADER,
        body.len()
    );
    s.write_all(req.as_bytes()).ok()?;
    s.write_all(body.as_bytes()).ok()?;
    let mut resp = Vec::new();
    s.take(MAX_INPUT).read_to_end(&mut resp).ok()?;
    parse_response(&resp)
}

/// `dockmo statusline <claude|antigravity>`: the tool's status line command.
/// Hands the JSON (with the account's real limits) to the helper, then
/// prints the user's own status line if they had one, else a short line.
/// Never fails: errors just mean no Dockmo update.
pub fn statusline(tool_arg: &str) -> ! {
    let Some((raw, payload)) = read_stdin() else {
        std::process::exit(0);
    };
    let body = serde_json::json!({ "tool": tool_arg, "kind": "statusline", "payload": payload })
        .to_string();
    let _ = send(&body, Duration::from_millis(300), Duration::from_secs(1));
    let tool = dockmo_core::ai::Tool::parse(tool_arg);
    let dir = dockmo_core::config::data_dir();
    let prev = tool.and_then(|t| dockmo_server::ai_hooks::previous_statusline(&dir, t));
    let out = match prev {
        Some(cmd) => run_previous(&cmd, &raw).unwrap_or_default(),
        None => tool
            .map(|t| {
                let s = dockmo_core::ai::limits::parse(t, &payload, 0);
                dockmo_core::ai::limits::default_line(t, &payload, &s)
            })
            .unwrap_or_default(),
    };
    let mut so = std::io::stdout();
    let _ = so.write_all(out.as_bytes());
    let _ = so.flush();
    std::process::exit(0);
}

/// Runs the user's previous status line command with the same stdin.
fn run_previous(cmd: &str, input: &[u8]) -> Option<String> {
    use std::process::{Command, Stdio};
    let mut c = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", cmd]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", cmd]);
        c
    };
    let mut child = c
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .ok()?;
    if let Some(mut si) = child.stdin.take() {
        let _ = si.write_all(input);
    }
    let out = child.wait_with_output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Pulls `out` from a `200 OK` JSON response (Content-Length or chunked).
fn parse_response(resp: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(resp);
    let (head, body) = text.split_once("\r\n\r\n")?;
    if !head.starts_with("HTTP/1.1 200") {
        return None;
    }
    let body = if head
        .to_ascii_lowercase()
        .contains("transfer-encoding: chunked")
    {
        dechunk(body)?
    } else {
        body.to_string()
    };
    let v: serde_json::Value = serde_json::from_str(&body).ok()?;
    v.get("out")?.as_str().map(String::from)
}

fn dechunk(mut s: &str) -> Option<String> {
    let mut out = String::new();
    loop {
        let (size, rest) = s.split_once("\r\n")?;
        let n = usize::from_str_radix(size.trim(), 16).ok()?;
        if n == 0 {
            return Some(out);
        }
        out.push_str(rest.get(..n)?);
        s = rest.get(n + 2..)?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn responses() {
        let ok = b"HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: 20\r\n\r\n{\"out\":\"{\\\"a\\\":1}\"}";
        assert_eq!(parse_response(ok).as_deref(), Some("{\"a\":1}"));
        let none = b"HTTP/1.1 200 OK\r\n\r\n{\"out\":null}";
        assert_eq!(parse_response(none), None);
        let bad = b"HTTP/1.1 403 Forbidden\r\n\r\n{\"out\":\"x\"}";
        assert_eq!(parse_response(bad), None);
        let chunked =
            b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n5\r\n{\"out\r\n7\r\n\":\"hi\"}\r\n0\r\n\r\n";
        assert_eq!(parse_response(chunked).as_deref(), Some("hi"));
    }
}
