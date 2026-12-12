use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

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
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            Some(summary(&name, &entry.path()))
        })
        .collect();
    out.sort_by_key(|a| a.name.to_lowercase());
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
