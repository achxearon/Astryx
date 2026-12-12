//! Time played per instance, stored in `<instance>/nebula-playtime.json`.
//! A tracker thread times each game started by the launcher; when the launcher
//! closes first, a detached helper (see `presence.rs`) finishes the session.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const FILE: &str = "nebula-playtime.json";
/// Sessions shorter than this (a crash on startup) are not counted.
const MIN_SESSION_SECS: u64 = 10;
const POLL: Duration = Duration::from_secs(2);

#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Playtime {
    pub total_secs: u64,
    pub sessions: u32,
    /// Unix milliseconds of the end of the last counted session.
    pub last_played_ms: u64,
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
    std::thread::spawn(move || {
        while is_alive(&child) {
            std::thread::sleep(POLL);
        }
        if let Ok(mut running) = RUNNING.lock() {
            running.retain(|s| s.pid != pid);
        }
        if record(&dir, started_ms, now_ms()) {
            repaint();
        }
    });
}

fn is_alive(child: &Mutex<Option<Child>>) -> bool {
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

#[cfg(test)]
mod tests {
    use super::*;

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
