//! Discord Rich Presence over Discord's local IPC socket (no extra crates).
//! A background thread tracks running games, so it works while the UI is idle.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::process::Child;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const APP_ID: &str = "1581237058545127557";
const ICON_URL: &str = "https://raw.githubusercontent.com/achxearon/Nebula/main/assets/icon.png";
const TICK: Duration = Duration::from_secs(3);

#[cfg(unix)]
type Pipe = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Pipe = std::fs::File;

struct Game {
    name: String,
    version: String,
    started: u64,
    child: Arc<Mutex<Option<Child>>>,
}

#[derive(Default)]
struct State {
    enabled: bool,
    /// Instance open in the launcher, as "name · version".
    viewing: Option<String>,
    games: Vec<Game>,
}

#[derive(Clone)]
pub struct Presence(Arc<Mutex<State>>);

impl Presence {
    pub fn start() -> Self {
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        std::thread::spawn(move || run(&shared));
        Self(state)
    }

    pub fn update(&self, enabled: bool, viewing: Option<String>) {
        if let Ok(mut s) = self.0.lock() {
            s.enabled = enabled;
            s.viewing = viewing;
        }
    }

    pub fn game_started(&self, name: String, version: String, child: Arc<Mutex<Option<Child>>>) {
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        if let Ok(mut s) = self.0.lock() {
            s.games.push(Game { name, version, started, child });
        }
    }
}

/// The newest running game wins; otherwise the launcher itself is shown.
fn activity(state: &mut State) -> Value {
    state.games.retain(|g| {
        g.child
            .lock()
            .is_ok_and(|mut c| c.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))))
    });
    if !state.enabled {
        return Value::Null;
    }
    let assets = json!({ "large_image": ICON_URL, "large_text": "Nebula" });
    match (state.games.last(), &state.viewing) {
        (Some(g), _) => json!({
            "details": format!("Playing {}", g.name),
            "state": format!("Minecraft {}", g.version),
            "timestamps": { "start": g.started },
            "assets": assets,
        }),
        (None, Some(v)) => json!({ "details": "Browsing Nebula", "state": v, "assets": assets }),
        (None, None) => json!({ "details": "Browsing Nebula", "assets": assets }),
    }
}

fn run(state: &Mutex<State>) {
    let mut pipe: Option<Pipe> = None;
    let mut sent = Value::Null;
    let mut nonce = 0u64;
    loop {
        let Ok(wanted) = state.lock().map(|mut s| activity(&mut s)) else {
            return;
        };
        if pipe.is_none() && !wanted.is_null() {
            pipe = connect();
            sent = Value::Null;
        }
        if let Some(p) = pipe.as_mut() {
            // Re-sent only on change; a dead pipe is noticed on the next change.
            if wanted != sent {
                nonce += 1;
                let msg = json!({
                    "cmd": "SET_ACTIVITY",
                    "args": { "pid": std::process::id(), "activity": wanted },
                    "nonce": nonce.to_string(),
                });
                match exchange(p, 1, &msg) {
                    Ok(()) => sent = wanted,
                    Err(_) => pipe = None,
                }
            }
        }
        std::thread::sleep(TICK);
    }
}

/// Writes one frame (opcode, length, JSON) and consumes Discord's reply.
fn exchange<P: Read + Write>(pipe: &mut P, op: u32, msg: &Value) -> std::io::Result<()> {
    let body = msg.to_string();
    let mut frame = op.to_le_bytes().to_vec();
    frame.extend((body.len() as u32).to_le_bytes());
    frame.extend(body.as_bytes());
    pipe.write_all(&frame)?;

    let mut head = [0u8; 8];
    pipe.read_exact(&mut head)?;
    let len = u32::from_le_bytes([head[4], head[5], head[6], head[7]]).min(1 << 16);
    pipe.read_exact(&mut vec![0; len as usize])?;
    // Opcode 2 means Discord closed the connection.
    if u32::from_le_bytes([head[0], head[1], head[2], head[3]]) == 2 {
        return Err(std::io::ErrorKind::ConnectionAborted.into());
    }
    Ok(())
}

fn handshake(mut pipe: Pipe) -> Option<Pipe> {
    exchange(&mut pipe, 0, &json!({ "v": 1, "client_id": APP_ID })).ok()?;
    Some(pipe)
}

#[cfg(unix)]
fn connect() -> Option<Pipe> {
    let base = std::env::var("XDG_RUNTIME_DIR")
        .or_else(|_| std::env::var("TMPDIR"))
        .unwrap_or_else(|_| "/tmp".to_string());
    // Native, Flatpak and Snap Discord, plus Flatpak Vesktop.
    let dirs = [
        "",
        "app/com.discordapp.Discord/",
        "app/com.discordapp.DiscordCanary/",
        "snap.discord/",
        ".flatpak/dev.vencord.Vesktop/xdg-run/",
    ];
    dirs.iter()
        .flat_map(|d| (0..10).map(move |i| format!("{d}discord-ipc-{i}")))
        .find_map(|name| {
            let pipe = Pipe::connect(std::path::Path::new(&base).join(name)).ok()?;
            pipe.set_read_timeout(Some(TICK)).ok()?;
            pipe.set_write_timeout(Some(TICK)).ok()?;
            handshake(pipe)
        })
}

#[cfg(windows)]
fn connect() -> Option<Pipe> {
    (0..10).find_map(|i| {
        let path = format!(r"\\?\pipe\discord-ipc-{i}");
        let pipe = std::fs::OpenOptions::new().read(true).write(true).open(path).ok()?;
        handshake(pipe)
    })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn frames_are_length_prefixed() {
        let (mut a, mut b) = Pipe::pair().unwrap();
        b.write_all(&[1, 0, 0, 0, 2, 0, 0, 0, b'{', b'}']).unwrap();
        exchange(&mut a, 0, &json!({"v": 1})).unwrap();
        let mut got = [0u8; 15];
        b.read_exact(&mut got).unwrap();
        assert_eq!(&got[..8], &[0, 0, 0, 0, 7, 0, 0, 0]);
        assert_eq!(&got[8..], br#"{"v":1}"#);
    }

    #[test]
    fn shows_browsing_unless_disabled() {
        let mut s = State::default();
        assert!(activity(&mut s).is_null());
        s.enabled = true;
        assert_eq!(activity(&mut s)["details"], "Browsing Nebula");
    }
}
