//! Discord Rich Presence over Discord's local IPC socket (no extra crates).
//! A background thread tracks running games, so it works while the UI is idle.
//! When the launcher closes, a detached copy of this executable keeps the
//! activity alive and finishes the playtime of the game (`--presence-watch`).

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const APP_ID: &str = "1581237058545127557";
const ICON_URL: &str = "https://raw.githubusercontent.com/achxearon/Astryx/main/assets/icon.png?v=2";
const SITE_URL: &str = "https://astryxlauncher.xyz.ci";
const TICK: Duration = Duration::from_secs(3);
/// The helper re-sends its activity this often, so it survives a Discord restart.
const REFRESH: Duration = Duration::from_secs(15);
const SERVER_FILE: &str = "astryx-server.txt";
/// Written by the AstryxClient mod while it shows the game activity itself.
const MOD_FILE: &str = "astryx-presence.txt";
const WATCH_FLAG: &str = "--presence-watch";

#[cfg(unix)]
type Pipe = std::os::unix::net::UnixStream;
#[cfg(windows)]
type Pipe = std::fs::File;

struct Game {
    name: String,
    version: String,
    /// Instance folder, where the AstryxClient mod writes the current server.
    dir: PathBuf,
    started: u64,
    child: Arc<Mutex<Option<Child>>>,
}

#[derive(Default)]
struct State {
    enabled: bool,
    /// Keep the activity alive after the launcher closes.
    keep: bool,
    /// Show the server address the player is on.
    show_server: bool,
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

    pub fn update(&self, enabled: bool, keep: bool, show_server: bool, viewing: Option<String>) {
        if let Ok(mut s) = self.0.lock() {
            s.enabled = enabled;
            s.keep = keep;
            s.show_server = show_server;
            s.viewing = viewing;
        }
    }

    pub fn game_started(&self, name: String, version: String, dir: PathBuf, child: Arc<Mutex<Option<Child>>>) {
        let started = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_millis() as u64);
        if let Ok(mut s) = self.0.lock() {
            s.games.push(Game { name, version, dir, started, child });
        }
    }

    /// Called when the launcher exits: a detached helper stays with every
    /// running game to finish its playtime, and the helper of the newest game
    /// also holds the Discord activity.
    pub fn hand_off(&self) {
        let Ok(mut s) = self.0.lock() else { return };
        activity(&mut s);
        let pid_of = |g: &Game| g.child.lock().ok().and_then(|c| c.as_ref().map(Child::id));
        let discord_game = if s.enabled && s.keep { s.games.last() } else { None };
        let discord_pid = discord_game.and_then(pid_of);
        let mut covered = false;
        for (pid, dir, started) in crate::playtime::running() {
            let game = s.games.iter().find(|g| pid_of(g) == Some(pid));
            let (name, version) = game.map(|g| (g.name.as_str(), g.version.as_str())).unwrap_or_default();
            let discord = discord_pid == Some(pid);
            covered |= discord;
            let server_dir = game.filter(|_| s.show_server).map(|g| g.dir.as_path());
            spawn_helper(pid, started, version, name, Some(&dir), discord, server_dir);
        }
        if let (Some(g), Some(pid), false) = (discord_game, discord_pid, covered) {
            spawn_helper(pid, g.started, &g.version, &g.name, None, true, Some(&g.dir).filter(|_| s.show_server).map(PathBuf::as_path));
        }
    }
}

fn assets() -> Value {
    json!({ "large_image": ICON_URL, "large_text": "Astryx" })
}

fn buttons() -> Value {
    json!([{ "label": "Website", "url": SITE_URL }])
}

/// True when the mod wrote its marker during this session.
fn mod_presence(dir: &Path, started: u64) -> bool {
    std::fs::metadata(dir.join(MOD_FILE))
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .is_some_and(|m| m.as_millis() as u64 >= started)
}

/// Server written by the AstryxClient mod to `astryx-server.txt` in the
/// instance folder. Empty or missing means singleplayer or the menu; a file
/// older than the game session is left over from an earlier run.
fn server_of(dir: &Path, started: u64) -> Option<String> {
    let file = dir.join(SERVER_FILE);
    let fresh = std::fs::metadata(&file)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .map(|m| m.as_millis() as u64)
        .is_some_and(|m| m >= started);
    if !fresh {
        // No mod file for this session: fall back to the game log.
        return server_from_log(dir, started);
    }
    let text = std::fs::read_to_string(file).ok()?;
    let text = text.trim();
    (!text.is_empty() && text.len() <= 100).then(|| text.to_string())
}

/// Fallback without the mod: the client logs `Connecting to <host>, <port>`
/// in `logs/latest.log`. The last such line wins; joining a singleplayer
/// world afterwards clears it. Leaving a server cannot be seen in the log, so
/// this stays until the game closes or a world is opened.
fn server_from_log(dir: &Path, started: u64) -> Option<String> {
    let path = dir.join("logs").join("latest.log");
    let meta = std::fs::metadata(&path).ok()?;
    let modified = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis() as u64;
    if modified < started {
        return None;
    }
    let mut f = std::fs::File::open(&path).ok()?;
    let len = meta.len();
    let from = len.saturating_sub(256 * 1024);
    std::io::Seek::seek(&mut f, std::io::SeekFrom::Start(from)).ok()?;
    let mut bytes = Vec::new();
    f.read_to_end(&mut bytes).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    let mut found = None;
    for line in text.lines() {
        if line.contains("Starting integrated minecraft server") {
            found = None;
        } else if let Some(rest) = line.split("]: Connecting to ").nth(1) {
            let Some((host, port)) = rest.split_once(", ") else { continue };
            let (host, port) = (host.trim(), port.trim());
            if host.is_empty() || host.len() > 90 {
                continue;
            }
            found = Some(if port == "25565" || port.is_empty() {
                host.to_string()
            } else {
                format!("{host}:{port}")
            });
        }
    }
    found
}

fn playing(name: &str, version: &str, started: u64, server: Option<&str>) -> Value {
    let state = match server {
        Some(s) => format!("On {s} · Minecraft {version}"),
        None => format!("Minecraft {version}"),
    };
    json!({
        "details": format!("Playing {name}"),
        "state": state,
        "timestamps": { "start": started },
        "assets": assets(),
        "buttons": buttons(),
    })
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
    let assets = assets();
    match (state.games.last(), &state.viewing) {
        (Some(g), _) if mod_presence(&g.dir, g.started) => Value::Null,
        (Some(g), _) => {
            let server = if state.show_server { server_of(&g.dir, g.started) } else { None };
            playing(&g.name, &g.version, g.started, server.as_deref())
        }
        (None, Some(v)) => json!({ "details": "Browsing Astryx", "state": v, "assets": assets, "buttons": buttons() }),
        (None, None) => json!({ "details": "Browsing Astryx", "assets": assets, "buttons": buttons() }),
    }
}

fn run(state: &Mutex<State>) {
    let mut pipe: Option<Pipe> = None;
    let mut sent = Value::Null;
    let mut nonce = 0u64;
    loop {
        // While a helper holds a game's activity, the launcher stays quiet.
        let held = helper_running();
        let Ok(wanted) = state.lock().map(|mut s| {
            let a = activity(&mut s);
            if held && s.games.is_empty() {
                Value::Null
            } else {
                a
            }
        }) else {
            return;
        };
        if pipe.is_none() && !wanted.is_null() {
            pipe = connect();
            sent = Value::Null;
        }
        if let Some(p) = pipe.as_mut() {
            // Re-sent only on change; a dead pipe is noticed on the next change.
            if wanted != sent {
                match set_activity(p, &wanted, &mut nonce) {
                    Ok(()) => sent = wanted,
                    Err(_) => pipe = None,
                }
            }
        }
        std::thread::sleep(TICK);
    }
}

fn set_activity<P: Read + Write>(pipe: &mut P, activity: &Value, nonce: &mut u64) -> std::io::Result<()> {
    *nonce += 1;
    let msg = json!({
        "cmd": "SET_ACTIVITY",
        "args": { "pid": std::process::id(), "activity": activity },
        "nonce": nonce.to_string(),
    });
    exchange(pipe, 1, &msg)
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

// ----- Detached helper ---------------------------------------------------

/// Runs the headless watcher when started with `--presence-watch`.
/// Arguments: game pid, start time, Minecraft version, instance name, and
/// optionally the instance folder (playtime), "1" or "0" (Discord activity),
/// and the instance folder to read the server from (empty: hide the server).
/// Returns true when the process was a helper and should exit.
pub fn run_helper() -> bool {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(String::as_str) != Some(WATCH_FLAG) {
        return false;
    }
    if let (Some(pid), Some(started), Some(version), Some(name)) = (
        args.get(2).and_then(|a| a.parse::<u32>().ok()),
        args.get(3).and_then(|a| a.parse::<u64>().ok()),
        args.get(4),
        args.get(5),
    ) {
        let dir = args.get(6).filter(|d| !d.is_empty()).map(PathBuf::from);
        let discord = args.get(7).is_none_or(|a| a == "1");
        let server_dir = args.get(8).filter(|d| !d.is_empty()).map(PathBuf::from);
        watch(pid, started, version, name, dir.as_deref(), discord, server_dir.as_deref());
    }
    true
}

fn helper_file() -> Option<PathBuf> {
    crate::launch::data_dir().ok().map(|d| d.join("presence-helper.pid"))
}

fn read_helper_pid() -> Option<u32> {
    std::fs::read_to_string(helper_file()?).ok()?.trim().parse().ok()
}

fn helper_running() -> bool {
    read_helper_pid().is_some_and(|pid| pid != std::process::id() && process_alive(pid))
}

fn watch(game: u32, started: u64, version: &str, name: &str, dir: Option<&Path>, discord: bool, server_dir: Option<&Path>) {
    if discord {
        watch_activity(game, started, version, name, dir.or(server_dir), server_dir);
    } else {
        while process_alive(game) {
            std::thread::sleep(TICK);
        }
    }
    if let Some(dir) = dir {
        crate::playtime::record(dir, started, crate::playtime::now_ms());
    }
}

fn watch_activity(game: u32, started: u64, version: &str, name: &str, game_dir: Option<&Path>, server_dir: Option<&Path>) {
    let me = std::process::id();
    if let Some(f) = helper_file() {
        let _ = std::fs::write(f, me.to_string());
    }
    let mut wanted = Value::Null;
    let mut pipe: Option<Pipe> = None;
    let mut sent_at: Option<Instant> = None;
    let mut nonce = 0u64;
    // A newer helper takes over by writing its own pid to the file.
    while process_alive(game) && read_helper_pid() == Some(me) {
        if pipe.is_none() {
            pipe = connect();
            sent_at = None;
        }
        let now = if game_dir.is_some_and(|d| mod_presence(d, started)) {
            Value::Null
        } else {
            playing(name, version, started, server_dir.and_then(|d| server_of(d, started)).as_deref())
        };
        if now != wanted {
            wanted = now;
            sent_at = None;
        }
        if let Some(p) = pipe.as_mut() {
            if sent_at.is_none_or(|t| t.elapsed() >= REFRESH) {
                match set_activity(p, &wanted, &mut nonce) {
                    Ok(()) => sent_at = Some(Instant::now()),
                    Err(_) => pipe = None,
                }
            }
        }
        std::thread::sleep(TICK);
    }
    if read_helper_pid() == Some(me) {
        if let Some(p) = pipe.as_mut() {
            let _ = set_activity(p, &Value::Null, &mut nonce);
        }
        if let Some(f) = helper_file() {
            let _ = std::fs::remove_file(f);
        }
    }
}

fn spawn_helper(game: u32, started: u64, version: &str, name: &str, dir: Option<&Path>, discord: bool, server_dir: Option<&Path>) {
    // The AppImage path, not current_exe(): that one points into a temporary mount.
    let exe = std::env::var_os("APPIMAGE")
        .map(PathBuf::from)
        .or_else(|| std::env::current_exe().ok());
    let Some(exe) = exe else { return };
    let mut cmd = Command::new(exe);
    cmd.arg(WATCH_FLAG)
        .arg(game.to_string())
        .arg(started.to_string())
        .arg(version)
        .arg(name)
        .arg(dir.map(|d| d.as_os_str().to_owned()).unwrap_or_default())
        .arg(if discord { "1" } else { "0" })
        .arg(server_dir.map(|d| d.as_os_str().to_owned()).unwrap_or_default())
        .env_remove("APPIMAGE")
        .env_remove("APPDIR")
        .env_remove("ARGV0")
        .env_remove("OWD")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        // DETACHED_PROCESS | CREATE_NEW_PROCESS_GROUP
        cmd.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    let _ = cmd.spawn();
}

#[cfg(target_os = "linux")]
fn process_alive(pid: u32) -> bool {
    // A zombie has exited but is not reaped yet.
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|s| !s.rsplit(')').next().unwrap_or("").trim_start().starts_with('Z'))
}

#[cfg(all(unix, not(target_os = "linux")))]
fn process_alive(pid: u32) -> bool {
    Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(windows)]
fn process_alive(pid: u32) -> bool {
    use std::ffi::c_void;
    #[link(name = "kernel32")]
    extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> *mut c_void;
        fn WaitForSingleObject(handle: *mut c_void, ms: u32) -> u32;
        fn CloseHandle(handle: *mut c_void) -> i32;
    }
    const SYNCHRONIZE: u32 = 0x0010_0000;
    const WAIT_TIMEOUT: u32 = 0x0000_0102;
    // SAFETY: plain Win32 calls; the handle is closed before returning.
    unsafe {
        let handle = OpenProcess(SYNCHRONIZE, 0, pid);
        if handle.is_null() {
            return false;
        }
        let alive = WaitForSingleObject(handle, 0) == WAIT_TIMEOUT;
        CloseHandle(handle);
        alive
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_running_process() {
        assert!(process_alive(std::process::id()));
    }

    #[cfg(unix)]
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

    #[cfg(unix)]
    #[test]
    fn helper_records_playtime_when_the_game_exits() {
        let dir = std::env::temp_dir().join(format!("nebula-helper-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut game = Command::new("sleep").arg("1").spawn().unwrap();
        let started = crate::playtime::now_ms() - 126_000;
        let pid = game.id();
        let waiter = std::thread::spawn(move || game.wait());
        watch(pid, started, "1.21", "Test", Some(&dir), false, None);
        waiter.join().unwrap().unwrap();
        let p = crate::playtime::load(&dir);
        assert!((126..=130).contains(&p.total_secs), "got {}", p.total_secs);
        assert_eq!(p.sessions, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn shows_browsing_unless_disabled() {
        let mut s = State::default();
        assert!(activity(&mut s).is_null());
        s.enabled = true;
        assert_eq!(activity(&mut s)["details"], "Browsing Astryx");
    }
}
