//! Worlds in `<instance>/saves`, and their zip backups in
//! `<instance>/nebula-backups`.

use anyhow::{bail, Context, Result};
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::modrinth::cancel_requested;

const BACKUPS: &str = "nebula-backups";

pub struct World {
    /// Folder name in `saves`.
    pub name: String,
    pub size: u64,
    pub last_played: Option<SystemTime>,
}

/// Every file below `dir`, skipping symlinks.
fn files(dir: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            files(&entry.path(), out)?;
        } else if kind.is_file() {
            out.push(entry.path());
        }
    }
    Ok(())
}

/// Worlds, most recently played first.
pub fn list(instance: &Path) -> Vec<World> {
    let Ok(entries) = fs::read_dir(instance.join("saves")) else { return Vec::new() };
    let mut worlds: Vec<World> = entries
        .flatten()
        .filter(|e| e.path().join("level.dat").is_file())
        .map(|e| {
            let mut all = Vec::new();
            let _ = files(&e.path(), &mut all);
            World {
                name: e.file_name().to_string_lossy().into_owned(),
                size: all.iter().filter_map(|p| p.metadata().ok()).map(|m| m.len()).sum(),
                last_played: e.path().join("level.dat").metadata().and_then(|m| m.modified()).ok(),
            }
        })
        .collect();
    worlds.sort_by(|a, b| b.last_played.cmp(&a.last_played).then_with(|| a.name.cmp(&b.name)));
    worlds
}

/// Backup file names, newest first.
pub fn backups(instance: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(instance.join(BACKUPS)) else { return Vec::new() };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.ends_with(".zip"))
        .collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.rsplit_once("__").map(|(_, t)| t.to_string())));
    names
}

pub fn backups_dir(instance: &Path) -> PathBuf {
    instance.join(BACKUPS)
}

/// `YYYYMMDD-HHMMSS` in UTC.
fn stamp(secs: u64) -> String {
    let (days, rest) = ((secs / 86_400) as i64, secs % 86_400);
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}{month:02}{day:02}-{:02}{:02}{:02}", rest / 3600, rest / 60 % 60, rest % 60)
}

fn report(progress: &Mutex<String>, what: &str, done: usize, total: usize) {
    if let Ok(mut p) = progress.lock() {
        *p = format!("{what} {done}/{total} files");
    }
}

pub fn backup(instance: &Path, world: &str, progress: &Mutex<String>) -> Result<()> {
    let source = instance.join("saves").join(world);
    let mut all = Vec::new();
    files(&source, &mut all).context("could not read the world")?;
    let dir = instance.join(BACKUPS);
    fs::create_dir_all(&dir).context("could not create the backups folder")?;
    let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    let target = dir.join(format!("{world}__{}.zip", stamp(now)));
    let part = target.with_extension("part");

    let result = (|| -> Result<()> {
        let mut zip = zip::ZipWriter::new(File::create(&part)?);
        for (i, path) in all.iter().enumerate() {
            if cancel_requested() {
                bail!("backup cancelled");
            }
            // The running game holds this file; it has no world data.
            if path.file_name().is_some_and(|n| n == "session.lock") {
                continue;
            }
            let name = path.strip_prefix(&source)?.to_string_lossy().replace('\\', "/");
            let options = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Deflated)
                .large_file(path.metadata()?.len() > u64::from(u32::MAX));
            zip.start_file(name, options)?;
            io::copy(&mut File::open(path)?, &mut zip)?;
            report(progress, "Backing up", i + 1, all.len());
        }
        zip.finish()?;
        fs::rename(&part, &target)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

/// Unpacks a backup into `saves`. Never overwrites: an existing world keeps its
/// folder and the backup is restored beside it. Returns the folder used.
pub fn restore(instance: &Path, backup: &str, progress: &Mutex<String>) -> Result<String> {
    let world = backup.rsplit_once("__").map_or(backup.trim_end_matches(".zip"), |(w, _)| w);
    let saves = instance.join("saves");
    let mut name = world.to_string();
    let mut n = 1;
    while saves.join(&name).exists() {
        n += 1;
        name = format!("{world} ({n})");
    }
    let temp = saves.join(".restoring");
    let _ = fs::remove_dir_all(&temp);
    let result = (|| -> Result<()> {
        let mut zip = zip::ZipArchive::new(File::open(instance.join(BACKUPS).join(backup))?)
            .context("the backup is damaged")?;
        let total = zip.len();
        for i in 0..total {
            if cancel_requested() {
                bail!("restore cancelled");
            }
            let mut entry = zip.by_index(i)?;
            let path = temp.join(entry.enclosed_name().context("the backup has an unsafe path")?);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            io::copy(&mut entry, &mut File::create(path)?)?;
            report(progress, "Restoring", i + 1, total);
        }
        fs::rename(&temp, saves.join(&name))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_dir_all(&temp);
    }
    result.map(|()| name)
}

pub fn delete(instance: &Path, world: &str) -> Result<()> {
    fs::remove_dir_all(instance.join("saves").join(world)).context("could not delete the world")
}

/// "Played today", "Played 3 days ago".
pub fn ago(when: Option<SystemTime>) -> String {
    match when.and_then(|t| t.elapsed().ok()).map(|d| d.as_secs() / 86_400) {
        Some(0) => "Played today".into(),
        Some(1) => "Played yesterday".into(),
        Some(days) => format!("Played {days} days ago"),
        None => "Last played unknown".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps_are_calendar_dates() {
        assert_eq!(stamp(0), "19700101-000000");
        assert_eq!(stamp(1_709_164_799), "20240228-235959");
        assert_eq!(stamp(1_709_164_800), "20240229-000000");
    }

    #[test]
    fn backs_up_and_restores_without_overwriting() {
        let dir = std::env::temp_dir().join(format!("astryx-worlds-{}", std::process::id()));
        let world = dir.join("saves/My World");
        fs::create_dir_all(world.join("region")).unwrap();
        fs::write(world.join("level.dat"), b"level").unwrap();
        fs::write(world.join("region/r.0.0.mca"), b"chunks").unwrap();
        let progress = Mutex::new(String::new());

        backup(&dir, "My World", &progress).unwrap();
        let zip = backups(&dir).remove(0);
        assert_eq!(restore(&dir, &zip, &progress).unwrap(), "My World (2)");
        assert_eq!(fs::read(dir.join("saves/My World (2)/region/r.0.0.mca")).unwrap(), b"chunks");
        assert_eq!(list(&dir).len(), 2);
        assert_eq!(list(&dir)[0].size, 11);
        delete(&dir, "My World").unwrap();
        assert_eq!(restore(&dir, &zip, &progress).unwrap(), "My World");
        let _ = fs::remove_dir_all(dir);
    }
}
