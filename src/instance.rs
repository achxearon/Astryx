use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::launch;

const META_FILE: &str = "nebula-instance.json";

fn default_loader() -> String {
    "Vanilla".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InstanceMeta {
    #[serde(default)]
    pub name: String,
    #[serde(rename = "minecraft", default)]
    pub mc_version: String,
    #[serde(default = "default_loader")]
    pub loader: String,
    #[serde(default)]
    pub loader_version: String,
    /// Display name of the source modpack, if this instance was imported.
    #[serde(default)]
    pub modpack: Option<String>,
    #[serde(default)]
    pub version_url: String,
    /// Per-instance Java executable override. When empty, the global setting is used.
    #[serde(default)]
    pub java_path: Option<String>,
    /// Per-instance memory override in MB. When 0/None, the global setting is used.
    #[serde(default)]
    pub memory_mb: Option<u32>,
    /// Free-form notes for this instance.
    #[serde(default)]
    pub notes: String,
    /// Extra JVM arguments, one per line or space separated.
    #[serde(default)]
    pub jvm_args: String,
    /// Window width override. None uses the global setting.
    #[serde(default)]
    pub width: Option<u32>,
    /// Window height override. None uses the global setting.
    #[serde(default)]
    pub height: Option<u32>,
    /// Launch in fullscreen. None follows the default (windowed).
    #[serde(default)]
    pub fullscreen: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct InstanceSummary {
    pub dir: String,
    pub name: String,
    pub mc_version: String,
    pub loader: String,
    pub loader_version: String,
    pub modpack: Option<String>,
    pub version_url: String,
    /// Per-instance Java executable override, if any.
    pub java_path: Option<String>,
    /// Per-instance memory override in MB, if any.
    pub memory_mb: Option<u32>,
    /// Free-form notes for this instance.
    pub notes: String,
    /// Extra JVM arguments.
    pub jvm_args: String,
    /// Window width override, if any.
    pub width: Option<u32>,
    /// Window height override, if any.
    pub height: Option<u32>,
    /// Launch in fullscreen, if set.
    pub fullscreen: Option<bool>,
    /// Total time played, in seconds.
    pub playtime_secs: u64,
}

pub fn meta_path(dir: &Path) -> PathBuf {
    dir.join(META_FILE)
}

pub fn load(dir: &Path) -> Option<InstanceMeta> {
    fs::read_to_string(meta_path(dir))
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
}

pub fn save(dir: &Path, meta: &InstanceMeta) -> Result<()> {
    fs::create_dir_all(dir).context("failed to create instance dir")?;
    let text = serde_json::to_string_pretty(meta).context("failed to encode instance metadata")?;
    fs::write(meta_path(dir), text).context("failed to write instance metadata")
}

pub fn summary(dir_name: &str, dir: &Path) -> InstanceSummary {
    crate::playtime::recover(dir);
    let playtime_secs = crate::playtime::load(dir).total_secs;
    match load(dir) {
        Some(meta) => InstanceSummary {
            dir: dir_name.to_string(),
            name: if meta.name.is_empty() {
                dir_name.to_string()
            } else {
                meta.name
            },
            mc_version: if meta.mc_version.is_empty() {
                dir_name.to_string()
            } else {
                meta.mc_version
            },
            loader: meta.loader,
            loader_version: meta.loader_version,
            modpack: meta.modpack,
            version_url: meta.version_url,
            java_path: meta.java_path,
            memory_mb: meta.memory_mb,
            notes: meta.notes,
            jvm_args: meta.jvm_args,
            width: meta.width,
            height: meta.height,
            fullscreen: meta.fullscreen,
            playtime_secs,
        },
        None => InstanceSummary {
            dir: dir_name.to_string(),
            name: dir_name.to_string(),
            // Legacy instances were stored in a folder named after the MC version.
            mc_version: dir_name.to_string(),
            loader: default_loader(),
            loader_version: String::new(),
            modpack: None,
            version_url: String::new(),
            java_path: None,
            memory_mb: None,
            notes: String::new(),
            jvm_args: String::new(),
            width: None,
            height: None,
            fullscreen: None,
            playtime_secs,
        },
    }
}

pub fn list() -> Vec<InstanceSummary> {
    let Ok(dir) = launch::data_dir() else {
        return Vec::new();
    };
    let Ok(entries) = fs::read_dir(dir.join("instances")) else {
        return Vec::new();
    };
    let mut out: Vec<InstanceSummary> = entries
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        // Folders starting with a dot are copies in progress.
        .filter(|entry| !entry.file_name().to_string_lossy().starts_with('.'))
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            Some(summary(&name, &entry.path()))
        })
        .collect();
    out.sort_by(|a, b| {
        b.playtime_secs
            .cmp(&a.playtime_secs)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

/// Turns a display name into a safe instance folder name.
pub fn slugify(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "modpack".to_string()
    } else {
        trimmed
    }
}

/// Picks a free instance folder name, appending -2, -3, ... if needed.
pub fn unique_dir(base: &str) -> Result<String> {
    let base = slugify(base);
    let mut candidate = base.clone();
    let mut n = 2;
    loop {
        let path = launch::instance_dir(&candidate)?;
        if !path.exists() {
            return Ok(candidate);
        }
        candidate = format!("{base}-{n}");
        n += 1;
        if n > 99 {
            anyhow::bail!("could not find a free instance name for {base}");
        }
    }
}

/// Deletes an instance directory and all of its contents. Does nothing if the
/// directory is already gone.
pub fn delete(dir: &str) -> Result<()> {
    let path = launch::instance_dir(dir)?;
    if path.exists() {
        fs::remove_dir_all(&path)
            .with_context(|| format!("failed to delete instance directory {}", path.display()))?;
    }
    Ok(())
}

/// Top-level entries that stay behind in a copy: regenerated by the game,
/// history that belongs to the original, or backups of its worlds.
const NOT_COPIED: [&str; 5] = ["natives", "logs", "crash-reports", "nebula-backups", "nebula-playtime.json"];

/// Files and folders below `dir` that a copy takes, relative to `root`.
fn copy_list(root: &Path, dir: &Path, out: &mut Vec<(PathBuf, bool)>) -> std::io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let rel = path.strip_prefix(root).expect("below root").to_path_buf();
        let name = entry.file_name().to_string_lossy().into_owned();
        if (rel.components().count() == 1 && NOT_COPIED.contains(&name.as_str()))
            || name == "session.lock"
            || name.ends_with(".part")
        {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            out.push((rel, true));
            copy_list(root, &path, out)?;
        } else if kind.is_file() {
            out.push((rel, false));
        }
    }
    Ok(())
}

fn copy_tree(src: &Path, dst: &Path, progress: &Mutex<String>) -> Result<()> {
    let mut list = Vec::new();
    copy_list(src, src, &mut list).context("could not read the instance")?;
    fs::create_dir_all(dst).context("could not create the copy")?;
    let files = list.iter().filter(|(_, dir)| !dir).count();
    let mut done = 0;
    for (rel, is_dir) in &list {
        if crate::modrinth::cancel_requested() {
            anyhow::bail!("copy cancelled");
        }
        if *is_dir {
            fs::create_dir_all(dst.join(rel))?;
        } else {
            fs::copy(src.join(rel), dst.join(rel)).with_context(|| format!("could not copy {}", rel.display()))?;
            done += 1;
            if let Ok(mut p) = progress.lock() {
                *p = format!("Copying {done}/{files} files");
            }
        }
    }
    Ok(())
}

/// Copies an instance under a new folder and the name "<name> (copy)".
/// Playtime, logs and world backups are not copied. Returns the new folder name.
pub fn duplicate(dir: &str, progress: &Mutex<String>) -> Result<String> {
    let src = launch::instance_dir(dir)?;
    let summary = summary(dir, &src);
    let mut meta = load(&src).unwrap_or(InstanceMeta {
        name: summary.name.clone(),
        mc_version: summary.mc_version.clone(),
        loader: summary.loader.clone(),
        loader_version: summary.loader_version.clone(),
        modpack: summary.modpack.clone(),
        version_url: summary.version_url.clone(),
        java_path: summary.java_path.clone(),
        memory_mb: summary.memory_mb,
        notes: summary.notes.clone(),
        jvm_args: summary.jvm_args.clone(),
        width: summary.width,
        height: summary.height,
        fullscreen: summary.fullscreen,
    });
    meta.name = format!("{} (copy)", summary.name);
    let new_dir = unique_dir(&meta.name)?;
    let target = launch::instance_dir(&new_dir)?;
    let temp = target.with_file_name(format!(".copy-{new_dir}"));
    let _ = fs::remove_dir_all(&temp);

    let result = copy_tree(&src, &temp, progress)
        .and_then(|()| save(&temp, &meta))
        .and_then(|()| fs::rename(&temp, &target).context("could not finish the copy"));
    if result.is_err() {
        let _ = fs::remove_dir_all(&temp);
    }
    result.map(|()| new_dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copy_skips_history_and_keeps_the_rest() {
        let base = std::env::temp_dir().join(format!("astryx-dup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (src, dst) = (base.join("src"), base.join("dst"));
        for dir in ["saves/w1", "mods", "logs", "natives", "nebula-backups", "config", "saves/empty"] {
            fs::create_dir_all(src.join(dir)).unwrap();
        }
        for file in [
            "saves/w1/level.dat",
            "saves/w1/session.lock",
            "mods/a.jar",
            "mods/b.jar.part",
            "logs/latest.log",
            "natives/x.so",
            "nebula-backups/w1__1.zip",
            "nebula-playtime.json",
            "nebula-mods.json",
            "options.txt",
            "logs.txt",
        ] {
            fs::write(src.join(file), b"x").unwrap();
        }
        copy_tree(&src, &dst, &Mutex::new(String::new())).unwrap();
        for kept in ["saves/w1/level.dat", "mods/a.jar", "nebula-mods.json", "options.txt", "logs.txt"] {
            assert!(dst.join(kept).is_file(), "{kept} should be copied");
        }
        for left in [
            "saves/w1/session.lock",
            "mods/b.jar.part",
            "logs",
            "natives",
            "nebula-backups",
            "nebula-playtime.json",
        ] {
            assert!(!dst.join(left).exists(), "{left} should not be copied");
        }
        assert!(dst.join("config").is_dir() && dst.join("saves/empty").is_dir());
        fs::remove_dir_all(&base).unwrap();
    }
}
