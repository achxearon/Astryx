//! Game settings and server list shared between instances.

use anyhow::Result;
use std::fs;
use std::path::{Path, PathBuf};

use crate::launch;

/// Lines that belong to one instance and are never carried over.
const OWN: [&str; 4] = ["version", "resourcePacks", "incompatibleResourcePacks", "lastServer"];

fn key(line: &str) -> &str {
    line.split_once(':').map_or(line, |(key, _)| key)
}

/// `target` with the settings of `source` laid over it.
fn merge(source: &str, target: Option<&str>) -> String {
    let Some(target) = target else {
        // A new instance keeps the source's version line, so the game can upgrade the file.
        let lines = source.lines().filter(|l| key(l) == "version" || !OWN.contains(&key(l)));
        return lines.map(|l| format!("{l}\n")).collect();
    };
    let shared = |k: &str| source.lines().find(|l| key(l) == k && !OWN.contains(&k));
    let mut out: Vec<&str> = target.lines().map(|l| shared(key(l)).unwrap_or(l)).collect();
    for line in source.lines() {
        let k = key(line);
        if !OWN.contains(&k) && !target.lines().any(|l| key(l) == k) {
            out.push(line);
        }
    }
    out.iter().map(|l| format!("{l}\n")).collect()
}

fn copy_settings(from: &Path, to: &Path) -> Result<()> {
    if let Ok(source) = fs::read_to_string(from.join("options.txt")) {
        let target = fs::read_to_string(to.join("options.txt")).ok();
        fs::create_dir_all(to)?;
        fs::write(to.join("options.txt"), merge(&source, target.as_deref()))?;
    }
    if from.join("servers.dat").is_file() {
        fs::create_dir_all(to)?;
        fs::copy(from.join("servers.dat"), to.join("servers.dat"))?;
    }
    Ok(())
}

/// Call before a launch: brings over the settings of the instance played last.
pub fn sync(game_dir: &Path) -> Result<()> {
    let pointer = launch::data_dir()?.join("shared-from.txt");
    if let Ok(last) = fs::read_to_string(&pointer) {
        let last = PathBuf::from(last.trim());
        if last != game_dir && last.is_dir() {
            copy_settings(&last, game_dir)?;
        }
    }
    fs::write(pointer, game_dir.display().to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_keeps_instance_lines() {
        let out = merge("version:2\nfov:1.0\nresourcePacks:[a]\n", Some("version:1\nfov:0.0\nresourcePacks:[b]\n"));
        assert_eq!(out, "version:1\nfov:1.0\nresourcePacks:[b]\n");
        assert_eq!(merge("version:2\nresourcePacks:[a]\n", None), "version:2\n");
    }
}
