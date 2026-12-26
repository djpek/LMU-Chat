//! LMU's chat endpoint: GET returns the messages, POST with the plain text
//! sends one. No plugins; it's the game's own local web API.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::Duration;

pub const DEFAULT_HOST: &str = "127.0.0.1:6397";

#[derive(Clone, Debug, PartialEq)]
pub struct ChatLine {
    pub text: String,
    /// the game's own stamp, microseconds
    pub stamp: i64,
}

fn request(host: &str, method: &str, path: &str, body: Option<&str>) -> Result<(u16, Vec<u8>), String> {
    let addr = host.to_socket_addrs().map_err(|e| e.to_string())?.next().ok_or("no address")?;
    let mut s = TcpStream::connect_timeout(&addr, Duration::from_millis(900)).map_err(|_| "the game isn't answering (is LMU running?)".to_string())?;
    s.set_read_timeout(Some(Duration::from_millis(2500))).ok();
    s.set_write_timeout(Some(Duration::from_millis(900))).ok();
    let body = body.unwrap_or("");
    let extra = if method == "POST" { format!("Content-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\n", body.len()) } else { String::new() };
    write!(s, "{method} {path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\nAccept: application/json\r\n{extra}\r\n{body}").map_err(|e| e.to_string())?;
    let mut buf = Vec::new();
    // the game closes its end briskly; a reset after the answer arrived is fine
    if let Err(e) = s.read_to_end(&mut buf) {
        if buf.is_empty() || e.kind() != std::io::ErrorKind::ConnectionReset {
            return Err(e.to_string());
        }
    }
    let split = buf.windows(4).position(|w| w == b"\r\n\r\n").ok_or("no response header")?;
    let head = String::from_utf8_lossy(&buf[..split]).to_string();
    let status: u16 = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    let body = &buf[split + 4..];
    let body = if head.to_lowercase().contains("transfer-encoding: chunked") { dechunk(body) } else { body.to_vec() };
    Ok((status, body))
}

fn dechunk(mut b: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    while let Some(nl) = b.windows(2).position(|w| w == b"\r\n") {
        let n = usize::from_str_radix(String::from_utf8_lossy(&b[..nl]).trim().split(';').next().unwrap_or(""), 16).unwrap_or(0);
        if n == 0 || nl + 2 + n > b.len() {
            break;
        }
        out.extend_from_slice(&b[nl + 2..nl + 2 + n]);
        b = &b[(nl + 2 + n + 2).min(b.len())..];
    }
    out
}

pub fn parse_chat(body: &[u8]) -> Vec<ChatLine> {
    let v: serde_json::Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(_) => return vec![],
    };
    let list = if v.is_array() { v } else { v.get("messages").or(v.get("chat")).cloned().unwrap_or(serde_json::Value::Null) };
    list.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|m| {
                    let text = m.get("message").or(m.get("text"))?.as_str()?.to_string();
                    let stamp = m.get("timestamp").and_then(|t| t.as_i64().or_else(|| t.as_f64().map(|f| f as i64))).unwrap_or(0);
                    Some(ChatLine { text, stamp })
                })
                .collect()
        })
        .unwrap_or_default()
}

pub fn get_chat(host: &str) -> Result<Vec<ChatLine>, String> {
    let (status, body) = request(host, "GET", "/rest/chat/", None)?;
    if status != 200 {
        return Err(format!("the game answered {status}"));
    }
    Ok(parse_chat(&body))
}

/// Sends one message. The game takes the raw body as the text.
pub fn send(host: &str, text: &str) -> Result<(), String> {
    let text: String = text.trim().chars().take(200).collect();
    if text.is_empty() {
        return Err("nothing to send".into());
    }
    let (status, _) = request(host, "POST", "/rest/chat/", Some(&text))?;
    if (200..300).contains(&status) {
        Ok(())
    } else {
        Err(format!("the game refused the message ({status})"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn reads_the_chat_list_in_either_shape() {
        let a = parse_chat(br#"[{"message":"Sam: hi","timestamp":1700000000000000},{"message":"Jo: gg","timestamp":1700000001000000}]"#);
        assert_eq!(a.len(), 2);
        assert_eq!(a[1].text, "Jo: gg");
        assert_eq!(a[0].stamp, 1700000000000000);
        let b = parse_chat(br#"{"messages":[{"text":"x"}]}"#);
        assert_eq!(b.len(), 1);
        assert!(parse_chat(b"garbage").is_empty());
    }

    #[test]
    fn talks_http_to_a_pretend_game() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let got = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        let g2 = got.clone();
        std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut s, _) = l.accept().unwrap();
                let mut buf = vec![0u8; 4096];
                let mut n = 0;
                while n < buf.len() {
                    match s.read(&mut buf[n..]) {
                        Ok(0) | Err(_) => break,
                        Ok(k) => {
                            n += k;
                            let so_far = String::from_utf8_lossy(&buf[..n]).to_string();
                            if let Some(h) = so_far.find("\r\n\r\n") {
                                let want: usize = so_far.lines().find_map(|l| l.strip_prefix("Content-Length: ")).and_then(|v| v.trim().parse().ok()).unwrap_or(0);
                                if n >= h + 4 + want {
                                    break;
                                }
                            }
                        }
                    }
                }
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                if req.starts_with("POST") {
                    *g2.lock().unwrap() = req;
                    s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n").unwrap();
                } else {
                    s.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 42\r\n\r\n[{\"message\":\"Sam: hello\",\"timestamp\":5}]").unwrap();
                }
            }
        });
        let host = format!("127.0.0.1:{port}");
        let chat = get_chat(&host).unwrap();
        assert_eq!(chat[0].text, "Sam: hello");
        send(&host, "  on my way  ").unwrap();
        let req = got.lock().unwrap().clone();
        assert!(req.contains("Content-Type: text/plain"));
        assert!(req.ends_with("on my way"), "{req}");
    }

    #[test]
    fn a_missing_game_is_a_plain_error() {
        let e = get_chat("127.0.0.1:1").unwrap_err();
        assert!(e.contains("isn't answering"));
        assert!(send("127.0.0.1:1", "   ").unwrap_err().contains("nothing"));
    }
}
