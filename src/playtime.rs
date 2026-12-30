//! Time played per instance, stored in `<instance>/nebula-playtime.json`.
//! A tracker thread times each game started by the launcher. If the launcher
//! closes first, the session is finished from the game log on a later start.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FILE: &str = "nebula-playtime.json";
/// The open session, as "pid start".
const SESSION_FILE: &str = "nebula-session.txt";
/// Sessions shorter than this (a crash on startup) are not counted.
const MIN_SESSION_SECS: u64 = 10;
const POLL: Duration = Duration::from_secs(2);

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playtime {
    pub total_secs: u64,
    pub sessions: u32,
    /// Unix milliseconds of the end of the last counted session.
    pub last_played_ms: u64,
    /// Seconds played per local date (`YYYY-MM-DD`), newest 30 days.
    #[serde(default)]
    pub days: std::collections::BTreeMap<String, u64>,
}

/// A game started by this launcher.
struct Session {
    pid: u32,
    dir: PathBuf,
    started_ms: u64,
    child: Arc<Mutex<Option<Child>>>,
}

static RUNNING: Mutex<Vec<Session>> = Mutex::new(Vec::new());
static FILE_LOCK: Mutex<()> = Mutex::new(());
static DIRTY: AtomicBool = AtomicBool::new(false);

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

pub fn load(dir: &Path) -> Playtime {
    fs::read_to_string(dir.join(FILE))
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Finishes a session left open because the launcher closed before the game.
/// The last write to `logs/latest.log` is taken as the end of the game.
pub fn recover(dir: &Path) {
    if RUNNING.lock().is_ok_and(|r| r.iter().any(|s| s.dir == dir)) {
        return;
    }
    let file = dir.join(SESSION_FILE);
    let Ok(text) = fs::read_to_string(&file) else { return };
    let mut parts = text.split_whitespace();
    let pid = parts.next().and_then(|p| p.parse::<u32>().ok());
    let started = parts.next().and_then(|p| p.parse::<u64>().ok());
    if pid.is_some_and(process_alive) {
        return;
    }
    if fs::remove_file(&file).is_err() {
        return;
    }
    let ended = fs::metadata(dir.join("logs").join("latest.log"))
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
        .map(|m| m.as_millis() as u64);
    if let (Some(started), Some(ended)) = (started, ended) {
        record(dir, started, ended);
    }
}

#[cfg(target_os = "linux")]
fn process_alive(pid: u32) -> bool {
    // A zombie has exited but is not reaped yet.
    std::fs::read_to_string(format!("/proc/{pid}/stat"))
        .is_ok_and(|s| !s.rsplit(')').next().unwrap_or("").trim_start().starts_with('Z'))
}

#[cfg(all(unix, not(target_os = "linux")))]
fn process_alive(pid: u32) -> bool {
    std::process::Command::new("kill")
        .args(["-0", &pid.to_string()])
        .stderr(std::process::Stdio::null())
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

/// Adds one finished session. Returns false when it was too short to count.
pub fn record(dir: &Path, started_ms: u64, ended_ms: u64) -> bool {
    let secs = ended_ms.saturating_sub(started_ms) / 1000;
    if secs < MIN_SESSION_SECS {
        return false;
    }
    let _guard = FILE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut p = load(dir);
    p.total_secs += secs;
    p.sessions += 1;
    p.last_played_ms = ended_ms;
    if let Some(t) = chrono::DateTime::from_timestamp_millis(ended_ms as i64) {
        *p.days.entry(t.with_timezone(&chrono::Local).format("%Y-%m-%d").to_string()).or_default() += secs;
        while p.days.len() > 30 {
            p.days.pop_first();
        }
    }
    let Ok(text) = serde_json::to_string_pretty(&p) else {
        return false;
    };
    let tmp = dir.join(format!("{FILE}.tmp"));
    let saved = fs::write(&tmp, text).is_ok() && fs::rename(&tmp, dir.join(FILE)).is_ok();
    if saved {
        DIRTY.store(true, Ordering::Relaxed);
    }
    saved
}

/// True once after a session was recorded, so the UI can reload its numbers.
pub fn take_dirty() -> bool {
    DIRTY.swap(false, Ordering::Relaxed)
}

/// "45 min", "3 h", "12 h 5 min".
pub fn format_duration(secs: u64) -> String {
    let minutes = secs / 60;
    match (minutes / 60, minutes % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

/// Times a game started by the launcher, in the background, until it exits.
pub fn track(dir: PathBuf, child: Arc<Mutex<Option<Child>>>, repaint: impl Fn() + Send + 'static) {
    let Some(pid) = child.lock().ok().and_then(|c| c.as_ref().map(Child::id)) else {
        return;
    };
    let started_ms = now_ms();
    if let Ok(mut running) = RUNNING.lock() {
        running.push(Session { pid, dir: dir.clone(), started_ms, child: child.clone() });
    }
    let _ = fs::write(dir.join(SESSION_FILE), format!("{pid} {started_ms}"));
    std::thread::spawn(move || {
        while is_alive(&child) {
            std::thread::sleep(POLL);
        }
        let failed = child
            .lock()
            .ok()
            .and_then(|mut c| c.as_mut().and_then(|c| c.try_wait().ok().flatten()))
            .is_some_and(|status| !status.success());
        if failed && !STOPPED.lock().is_ok_and(|s| s.contains(&pid)) {
            if let Ok(mut crashed) = CRASHED.lock() {
                crashed.push(dir.clone());
            }
            repaint();
        }
        let _ = fs::remove_file(dir.join(SESSION_FILE));
        if let Ok(mut running) = RUNNING.lock() {
            running.retain(|s| s.pid != pid);
        }
        if record(&dir, started_ms, now_ms()) {
            repaint();
        }
    });
}

pub fn is_alive(child: &Mutex<Option<Child>>) -> bool {
    child
        .lock()
        .is_ok_and(|mut c| c.as_mut().is_some_and(|c| matches!(c.try_wait(), Ok(None))))
}

/// Games of this launcher that are still running: (pid, instance dir, start time).
pub fn running() -> Vec<(u32, PathBuf, u64)> {
    RUNNING
        .lock()
        .map(|r| {
            r.iter()
                .filter(|s| is_alive(&s.child))
                .map(|s| (s.pid, s.dir.clone(), s.started_ms))
                .collect()
        })
        .unwrap_or_default()
}

/// Instances whose game ended with an error, and games the user stopped.
static CRASHED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static STOPPED: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// The next instance whose game crashed, if any.
pub fn take_crash() -> Option<PathBuf> {
    CRASHED.lock().ok()?.pop()
}

/// Asks a game to quit so it can save, and kills it if it is still there after
/// eight seconds. Play time is recorded by the tracker as usual.
pub fn stop(child: Arc<Mutex<Option<Child>>>) {
    let Some(pid) = child.lock().ok().and_then(|c| c.as_ref().map(Child::id)) else {
        return;
    };
    if let Ok(mut stopped) = STOPPED.lock() {
        stopped.push(pid);
    }
    std::thread::spawn(move || {
        #[cfg(unix)]
        {
            let _ = std::process::Command::new("kill").arg("-TERM").arg(pid.to_string()).status();
        }
        #[cfg(not(unix))]
        {
            // Without /F this closes the game window, so the world is saved.
            let mut cmd = std::process::Command::new("taskkill");
            let _ = crate::java::quiet(&mut cmd).arg("/PID").arg(pid.to_string()).status();
        }
        for _ in 0..16 {
            std::thread::sleep(Duration::from_millis(500));
            if !is_alive(&child) {
                return;
            }
        }
        kill(&child);
    });
}

fn kill(child: &Mutex<Option<Child>>) {
    if let Ok(mut guard) = child.lock() {
        if let Some(c) = guard.as_mut() {
            let _ = c.kill();
            let _ = c.wait();
        }
    }
}

/// When the running game of the instance folder `name` started, if it is running.
pub fn running_instance(name: &str) -> Option<u64> {
    let dir = crate::launch::instance_dir(name).ok()?;
    running().into_iter().find(|(_, d, _)| *d == dir).map(|r| r.2)
}

/// When the game behind `child` started, if it is still running.
pub fn started_of(child: &Mutex<Option<Child>>) -> Option<u64> {
    let pid = child.lock().ok()?.as_ref().map(Child::id)?;
    running().into_iter().find(|r| r.0 == pid).map(|r| r.2)
}

/// "just started" for the first minute, then "12 min", "1 h 5 min".
pub fn since_label(started_ms: u64) -> String {
    let secs = now_ms().saturating_sub(started_ms) / 1000;
    if secs < 60 { "just started".to_string() } else { format_duration(secs) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn stop_ends_a_running_process() {
        let child = std::process::Command::new("sleep").arg("60").spawn().expect("spawn sleep");
        let child = Arc::new(Mutex::new(Some(child)));
        assert!(is_alive(&child));
        stop(child.clone());
        for _ in 0..40 {
            if !is_alive(&child) {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        panic!("the process was still running");
    }

    #[test]
    fn since_label_starts_with_just_started() {
        assert_eq!(since_label(now_ms()), "just started");
        assert_eq!(since_label(now_ms() - 5 * 60_000), "5 min");
    }

    #[test]
    fn formats_durations() {
        assert_eq!(format_duration(0), "0 min");
        assert_eq!(format_duration(59), "0 min");
        assert_eq!(format_duration(45 * 60), "45 min");
        assert_eq!(format_duration(3 * 3600), "3 h");
        assert_eq!(format_duration(12 * 3600 + 5 * 60 + 30), "12 h 5 min");
    }

    #[test]
    fn records_sessions_and_skips_crashes() {
        let dir = std::env::temp_dir().join(format!("nebula-playtime-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("dir");
        assert_eq!(load(&dir), Playtime::default());
        assert!(!record(&dir, 1_000, 6_000), "5 s is a crash, not play time");
        assert!(record(&dir, 0, 126_000));
        assert!(record(&dir, 200_000, 260_000));
        let p = load(&dir);
        assert_eq!((p.total_secs, p.sessions, p.last_played_ms), (186, 2, 260_000));
        assert!(!dir.join(format!("{FILE}.tmp")).exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
