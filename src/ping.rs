//! Minecraft server status ping (Server List Ping), with SRV lookup.

use anyhow::{bail, Context, Result};
use std::io::{Cursor, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(5);
const DEFAULT_PORT: u16 = 25565;
/// Largest status packet accepted.
const MAX_PACKET: usize = 1 << 20;

#[derive(Debug, Clone, PartialEq)]
pub struct Status {
    pub motd: String,
    pub online: i64,
    pub max: i64,
    pub version: String,
    pub latency_ms: u64,
    /// Base64 PNG, without the `data:` prefix.
    pub favicon: Option<String>,
}

// ----- Address -------------------------------------------------------------

/// Splits `host`, `host:port`, `[v6]` and `[v6]:port`.
pub fn parse_address(address: &str) -> Result<(String, Option<u16>)> {
    let address = address.trim();
    if address.is_empty() {
        bail!("the address is empty");
    }
    let port = |p: &str| p.parse::<u16>().ok().filter(|&p| p != 0).context("the port is not valid");
    if let Some(rest) = address.strip_prefix('[') {
        let (host, tail) = rest.split_once(']').context("the address is not valid")?;
        return match tail {
            "" => Ok((host.to_string(), None)),
            t => Ok((host.to_string(), Some(port(t.strip_prefix(':').context("the address is not valid")?)?))),
        };
    }
    if address.matches(':').count() == 1 {
        let (host, p) = address.split_once(':').expect("one colon");
        if host.is_empty() {
            bail!("the address is not valid");
        }
        return Ok((host.to_string(), Some(port(p)?)));
    }
    // No colon, or a bare IPv6 address.
    Ok((address.to_string(), None))
}

fn is_ip(host: &str) -> bool {
    host.parse::<std::net::IpAddr>().is_ok()
}

/// `_minecraft._tcp` SRV record through DNS over HTTPS: (target, port).
fn srv_lookup(host: &str) -> Option<(String, u16)> {
    let client = reqwest::blocking::Client::builder().timeout(TIMEOUT).build().ok()?;
    let json: serde_json::Value = client
        .get("https://cloudflare-dns.com/dns-query")
        .query(&[("name", format!("_minecraft._tcp.{host}")), ("type", "SRV".to_string())])
        .header("accept", "application/dns-json")
        .send()
        .ok()?
        .error_for_status()
        .ok()?
        .json()
        .ok()?;
    best_srv(json["Answer"].as_array()?.iter().filter_map(|a| a["data"].as_str()))
}

/// Lowest priority wins; among equals, the highest weight.
fn best_srv<'a>(records: impl Iterator<Item = &'a str>) -> Option<(String, u16)> {
    records
        .filter_map(|data| {
            let mut parts = data.split_whitespace();
            let priority: u32 = parts.next()?.parse().ok()?;
            let weight: u32 = parts.next()?.parse().ok()?;
            let port: u16 = parts.next()?.parse().ok()?;
            let target = parts.next()?.trim_end_matches('.').to_string();
            (!target.is_empty()).then_some((priority, std::cmp::Reverse(weight), target, port))
        })
        .min()
        .map(|(_, _, target, port)| (target, port))
}

// ----- Protocol ------------------------------------------------------------

fn write_varint(out: &mut Vec<u8>, value: i32) {
    let mut v = value as u32;
    loop {
        if v & !0x7F == 0 {
            out.push(v as u8);
            return;
        }
        out.push((v & 0x7F) as u8 | 0x80);
        v >>= 7;
    }
}

fn read_varint(r: &mut impl Read) -> Result<i32> {
    let mut value = 0u32;
    for i in 0..5 {
        let mut byte = [0u8];
        r.read_exact(&mut byte).context("the server closed the connection")?;
        value |= u32::from(byte[0] & 0x7F) << (7 * i);
        if byte[0] & 0x80 == 0 {
            return Ok(value as i32);
        }
    }
    bail!("the server sent an invalid packet")
}

fn write_string(out: &mut Vec<u8>, s: &str) {
    write_varint(out, s.len() as i32);
    out.extend_from_slice(s.as_bytes());
}

fn send(stream: &mut TcpStream, body: &[u8]) -> Result<()> {
    let mut packet = Vec::with_capacity(body.len() + 5);
    write_varint(&mut packet, body.len() as i32);
    packet.extend_from_slice(body);
    stream.write_all(&packet)?;
    Ok(())
}

/// Reads one packet: its id and the bytes after the id.
fn receive(stream: &mut TcpStream) -> Result<(i32, Vec<u8>)> {
    let len = read_varint(stream)?;
    let len = usize::try_from(len).ok().filter(|&n| n > 0 && n <= MAX_PACKET);
    let Some(len) = len else { bail!("the server sent an invalid packet") };
    let mut buf = vec![0u8; len];
    stream.read_exact(&mut buf).context("the server closed the connection")?;
    let mut cursor = Cursor::new(buf);
    let id = read_varint(&mut cursor)?;
    let at = cursor.position() as usize;
    Ok((id, cursor.into_inner().split_off(at)))
}

fn connect(host: &str, port: u16) -> Result<TcpStream> {
    let addrs = (host, port).to_socket_addrs().context("could not find the server")?;
    let mut last = None;
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, TIMEOUT) {
            Ok(stream) => {
                stream.set_read_timeout(Some(TIMEOUT))?;
                stream.set_write_timeout(Some(TIMEOUT))?;
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Err(e) => last = Some(e),
        }
    }
    match last {
        Some(e) if e.kind() == std::io::ErrorKind::TimedOut => bail!("the connection timed out"),
        Some(e) => Err(e).context("could not connect"),
        None => bail!("could not find the server"),
    }
}

/// Pings `address` (`host`, `host:port`). Without a port, an SRV record is
/// tried before the default port.
pub fn ping(address: &str) -> Result<Status> {
    let (host, port) = parse_address(address)?;
    let (host, port) = match port {
        Some(port) => (host, port),
        None if !is_ip(&host) => srv_lookup(&host).unwrap_or((host, DEFAULT_PORT)),
        None => (host, DEFAULT_PORT),
    };
    ping_at(&host, port)
}

pub fn ping_at(host: &str, port: u16) -> Result<Status> {
    let mut stream = connect(host, port)?;

    let mut handshake = Vec::new();
    write_varint(&mut handshake, 0x00);
    write_varint(&mut handshake, -1);
    write_string(&mut handshake, host);
    handshake.extend_from_slice(&port.to_be_bytes());
    write_varint(&mut handshake, 1);
    send(&mut stream, &handshake)?;

    let started = Instant::now();
    send(&mut stream, &[0x00])?;
    let (id, body) = receive(&mut stream)?;
    if id != 0x00 {
        bail!("the server sent an unexpected reply");
    }
    let status_ms = started.elapsed().as_millis() as u64;
    let mut cursor = Cursor::new(body);
    let n = usize::try_from(read_varint(&mut cursor)?).map_err(|_| anyhow::anyhow!("the server sent an invalid reply"))?;
    let at = cursor.position() as usize;
    let body = cursor.into_inner();
    let Some(json) = body.get(at..).filter(|b| b.len() >= n).map(|b| &b[..n]) else {
        bail!("the server sent an invalid reply");
    };
    let mut status = parse_status(json)?;
    status.latency_ms = status_ms;

    // The pong gives a cleaner latency; the status round trip stands in
    // for servers that do not answer it.
    let mut ping = vec![0x01];
    ping.extend_from_slice(&0i64.to_be_bytes());
    let started = Instant::now();
    if send(&mut stream, &ping).is_ok() {
        if let Ok((1, _)) = receive(&mut stream) {
            status.latency_ms = started.elapsed().as_millis() as u64;
        }
    }
    Ok(status)
}

// ----- Status JSON ---------------------------------------------------------

fn flatten(value: &serde_json::Value, out: &mut String) {
    match value {
        serde_json::Value::String(s) => out.push_str(s),
        serde_json::Value::Array(items) => items.iter().for_each(|v| flatten(v, out)),
        serde_json::Value::Object(map) => {
            if let Some(text) = map.get("text") {
                flatten(text, out);
            }
            if let Some(extra) = map.get("extra") {
                flatten(extra, out);
            }
        }
        _ => {}
    }
}

/// Removes `§x` formatting codes.
fn strip_codes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c == '§' {
            chars.next();
        } else {
            out.push(c);
        }
    }
    out
}

fn parse_status(json: &[u8]) -> Result<Status> {
    let v: serde_json::Value = serde_json::from_slice(json).context("the server sent an invalid reply")?;
    let mut motd = String::new();
    flatten(&v["description"], &mut motd);
    let motd = strip_codes(&motd)
        .lines()
        .map(str::trim)
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_string();
    let favicon = v["favicon"].as_str().map(|f| {
        let f = f.split_once(',').map_or(f, |(_, data)| data);
        f.chars().filter(|c| !c.is_whitespace()).collect::<String>()
    });
    Ok(Status {
        motd,
        online: v["players"]["online"].as_i64().unwrap_or(0),
        max: v["players"]["max"].as_i64().unwrap_or(0),
        version: strip_codes(v["version"]["name"].as_str().unwrap_or("")),
        latency_ms: 0,
        favicon: favicon.filter(|f| !f.is_empty()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn parses_addresses() {
        assert_eq!(parse_address("example.com").unwrap(), ("example.com".into(), None));
        assert_eq!(parse_address(" example.com:25570 ").unwrap(), ("example.com".into(), Some(25570)));
        assert_eq!(parse_address("[::1]").unwrap(), ("::1".into(), None));
        assert_eq!(parse_address("[::1]:1234").unwrap(), ("::1".into(), Some(1234)));
        assert_eq!(parse_address("::1").unwrap(), ("::1".into(), None));
        assert!(parse_address("").is_err());
        assert!(parse_address("host:0").is_err());
        assert!(parse_address("host:99999").is_err());
        assert!(parse_address("host:abc").is_err());
        assert!(parse_address(":25565").is_err());
        assert!(parse_address("[::1").is_err());
    }

    #[test]
    fn picks_the_best_srv_record() {
        let records = ["10 5 25570 b.example.com.", "5 1 25571 a.example.com.", "5 9 25572 c.example.com."];
        assert_eq!(best_srv(records.into_iter()), Some(("c.example.com".into(), 25572)));
        assert_eq!(best_srv(["nonsense"].into_iter()), None);
        assert_eq!(best_srv(std::iter::empty()), None);
    }

    #[test]
    fn varints_round_trip() {
        for v in [0, 1, 127, 128, 25565, 2_097_151, i32::MAX, -1] {
            let mut buf = Vec::new();
            write_varint(&mut buf, v);
            assert_eq!(read_varint(&mut Cursor::new(buf)).unwrap(), v);
        }
        assert!(read_varint(&mut Cursor::new(vec![0x80; 6])).is_err());
    }

    #[test]
    fn flattens_the_motd_and_strips_codes() {
        let json = br#"{"description":{"text":"\u00a7aHello ","extra":[{"text":"World"},"!"]},
            "players":{"online":3,"max":20},"version":{"name":"Paper 1.21"},
            "favicon":"data:image/png;base64,AA\nAA"}"#;
        let s = parse_status(json).unwrap();
        assert_eq!(s.motd, "Hello World!");
        assert_eq!((s.online, s.max), (3, 20));
        assert_eq!(s.version, "Paper 1.21");
        assert_eq!(s.favicon.as_deref(), Some("AAAA"));

        let old = br#"{"description":"\u00a7l\u00a7cLine one\n  \u00a77Line two  ","players":{"online":0,"max":1}}"#;
        assert_eq!(parse_status(old).unwrap().motd, "Line one\nLine two");
        assert!(parse_status(b"not json").is_err());
    }

    /// Answers one status ping like a real server.
    fn fake_server(json: &'static str, answer_pong: bool) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let (id, body) = receive(&mut stream).unwrap();
            assert_eq!(id, 0x00);
            // protocol version, host, port, next state = 1
            let mut c = Cursor::new(body);
            read_varint(&mut c).unwrap();
            let host_len = read_varint(&mut c).unwrap() as usize;
            let at = c.position() as usize;
            let body = c.into_inner();
            assert_eq!(&body[at..at + host_len], b"127.0.0.1");
            assert_eq!(body[body.len() - 1], 1);
            let (id, _) = receive(&mut stream).unwrap();
            assert_eq!(id, 0x00);
            let mut reply = vec![0x00];
            write_string(&mut reply, json);
            send(&mut stream, &reply).unwrap();
            if answer_pong {
                if let Ok((1, payload)) = receive(&mut stream) {
                    let mut pong = vec![0x01];
                    pong.extend_from_slice(&payload);
                    send(&mut stream, &pong).unwrap();
                }
            }
        });
        port
    }

    #[test]
    fn pings_a_local_server() {
        let json = r#"{"description":{"text":"§6Local"},"players":{"online":2,"max":10},"version":{"name":"1.21"}}"#;
        let port = fake_server(json, true);
        let status = ping(&format!("127.0.0.1:{port}")).unwrap();
        assert_eq!(status.motd, "Local");
        assert_eq!((status.online, status.max), (2, 10));
        assert!(status.latency_ms < 5000);
    }

    #[test]
    fn works_when_the_server_skips_the_pong() {
        let json = r#"{"description":"Quiet","players":{"online":0,"max":5},"version":{"name":"x"}}"#;
        let port = fake_server(json, false);
        assert_eq!(ping(&format!("127.0.0.1:{port}")).unwrap().motd, "Quiet");
    }

    #[test]
    fn reports_a_refused_connection() {
        // Port 1 on localhost is not listening.
        assert!(ping("127.0.0.1:1").is_err());
    }
}
