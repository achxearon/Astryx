//! Resource packs and shader packs on disk: listing, enabling, ordering and
//! removing. Enabled resource packs live in `options.txt`
//! (`resourcePacks:["vanilla","file/Pack.zip"]`); a later entry has priority.

use anyhow::{bail, Context, Result};
use std::fs;
use std::path::Path;

use crate::curseforge;
use crate::modrinth::{self, PackKind};

const OPTIONS: &str = "options.txt";
const KEY: &str = "resourcePacks:";
const FILE_PREFIX: &str = "file/";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackFile {
    /// File or folder name inside the pack folder.
    pub file: String,
    pub name: String,
    pub source: &'static str,
    pub size: u64,
    pub enabled: bool,
}

fn newline(text: &str) -> &'static str {
    if text.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// Entries of the `resourcePacks:` line, in game order.
fn parse_enabled(text: &str) -> Vec<String> {
    text.lines()
        .find_map(|l| l.strip_prefix(KEY))
        .and_then(|v| serde_json::from_str::<Vec<String>>(v.trim()).ok())
        .unwrap_or_default()
}

/// Rewrites the `resourcePacks:` line and keeps every other line as it was.
fn with_enabled(text: &str, list: &[String]) -> String {
    let nl = newline(text);
    let line = format!("{KEY}{}", serde_json::to_string(list).unwrap_or_else(|_| "[]".into()));
    let mut found = false;
    let mut lines: Vec<String> = text
        .lines()
        .map(|l| {
            if l.starts_with(KEY) {
                found = true;
                line.clone()
            } else {
                l.to_string()
            }
        })
        .collect();
    if !found {
        lines.push(line);
    }
    let mut out = lines.join(nl);
    out.push_str(nl);
    out
}

fn read_options(instance: &Path) -> String {
    fs::read_to_string(instance.join(OPTIONS)).unwrap_or_default()
}

fn write_list(instance: &Path, text: &str, list: &[String]) -> Result<()> {
    fs::write(instance.join(OPTIONS), with_enabled(text, list)).context("failed to write options.txt")
}

/// Enabled pack files, lowest priority first.
fn enabled_files(instance: &Path) -> Vec<String> {
    parse_enabled(&read_options(instance))
        .into_iter()
        .filter_map(|e| e.strip_prefix(FILE_PREFIX).map(str::to_string))
        .collect()
}

fn check_name(file: &str) -> Result<()> {
    if file.is_empty() || file.contains(['/', '\\']) || file == ".." || file == "." {
        bail!("invalid file name {file:?}");
    }
    Ok(())
}

pub fn list(kind: PackKind, instance: &Path) -> Vec<PackFile> {
    let manifest = modrinth::load_pack_manifest(kind, instance).mods;
    let enabled = if kind == PackKind::Resource {
        enabled_files(instance)
    } else {
        Vec::new()
    };
    let entries = fs::read_dir(instance.join(kind.dir())).into_iter().flatten().flatten();
    let mut out: Vec<PackFile> = entries
        .filter_map(|e| {
            let file = e.file_name().to_string_lossy().to_string();
            let meta = e.metadata().ok()?;
            let zip = file.to_lowercase().ends_with(".zip");
            if file.starts_with('.') || !(meta.is_dir() || zip) {
                return None;
            }
            let known = manifest.iter().find(|m| m.file == file);
            let name = known
                .map(|m| m.name.clone())
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| file.strip_suffix(".zip").unwrap_or(&file).to_string());
            let source = match known {
                Some(m) if m.project_id.starts_with(curseforge::ID_PREFIX) => "CurseForge",
                Some(_) => "Modrinth",
                None => "Local",
            };
            Some(PackFile {
                enabled: enabled.contains(&file),
                size: if meta.is_file() { meta.len() } else { 0 },
                file,
                name,
                source,
            })
        })
        .collect();
    // Enabled packs first, highest priority on top (as the game shows them).
    out.sort_by_key(|p| {
        let rank = enabled.iter().rposition(|e| *e == p.file).map(|i| enabled.len() - i);
        (rank.is_none(), rank.unwrap_or(0), p.name.to_lowercase())
    });
    out
}

pub fn set_enabled(instance: &Path, file: &str, on: bool) -> Result<()> {
    check_name(file)?;
    let text = read_options(instance);
    let mut list = parse_enabled(&text);
    if list.is_empty() {
        list.push("vanilla".to_string());
    }
    let entry = format!("{FILE_PREFIX}{file}");
    list.retain(|e| *e != entry);
    if on {
        list.push(entry);
    }
    write_list(instance, &text, &list)
}

/// Moves an enabled pack one step up (higher priority) or down. Built-in packs
/// such as `vanilla` keep their place.
pub fn move_pack(instance: &Path, file: &str, raise: bool) -> Result<()> {
    check_name(file)?;
    let text = read_options(instance);
    let mut list = parse_enabled(&text);
    let entry = format!("{FILE_PREFIX}{file}");
    let Some(from) = list.iter().position(|e| *e == entry) else {
        return Ok(());
    };
    let is_file = |i: &usize| list[*i].starts_with(FILE_PREFIX);
    let to = if raise {
        (from + 1..list.len()).find(is_file)
    } else {
        (0..from).rev().find(is_file)
    };
    if let Some(to) = to {
        list.swap(from, to);
        write_list(instance, &text, &list)?;
    }
    Ok(())
}

/// Deletes a pack from disk and from Nebula's manifest, and disables it.
pub fn remove(kind: PackKind, instance: &Path, file: &str) -> Result<()> {
    check_name(file)?;
    let path = instance.join(kind.dir()).join(file);
    if path.is_dir() {
        fs::remove_dir_all(&path)
    } else {
        fs::remove_file(&path)
    }
    .with_context(|| format!("failed to delete {file}"))?;
    modrinth::forget_pack(kind, instance, file)?;
    if kind == PackKind::Resource && instance.join(OPTIONS).exists() {
        set_enabled(instance, file, false)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn rewrites_only_the_pack_line() {
        let text = "version:3955\nresourcePacks:[\"vanilla\"]\nlang:en_us\n";
        assert_eq!(parse_enabled(text), names(&["vanilla"]));
        let out = with_enabled(text, &names(&["vanilla", "file/A.zip"]));
        assert_eq!(
            out,
            "version:3955\nresourcePacks:[\"vanilla\",\"file/A.zip\"]\nlang:en_us\n"
        );
    }

    #[test]
    fn keeps_windows_line_endings_and_adds_missing_key() {
        let out = with_enabled("lang:en_us\r\n", &names(&["vanilla"]));
        assert_eq!(out, "lang:en_us\r\nresourcePacks:[\"vanilla\"]\r\n");
    }

    #[test]
    fn toggles_and_orders_packs() {
        let dir = std::env::temp_dir().join(format!("nebula-packs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("dir");
        fs::write(dir.join(OPTIONS), "resourcePacks:[\"vanilla\",\"fabric\"]\nfoo:bar\n").expect("options");
        set_enabled(&dir, "A.zip", true).expect("a");
        set_enabled(&dir, "B.zip", true).expect("b");
        assert_eq!(enabled_files(&dir), names(&["A.zip", "B.zip"]));
        move_pack(&dir, "A.zip", true).expect("raise");
        assert_eq!(enabled_files(&dir), names(&["B.zip", "A.zip"]));
        move_pack(&dir, "A.zip", true).expect("already on top");
        assert_eq!(enabled_files(&dir), names(&["B.zip", "A.zip"]));
        let kept = parse_enabled(&read_options(&dir));
        assert_eq!(kept[..2], names(&["vanilla", "fabric"])[..]);
        set_enabled(&dir, "B.zip", false).expect("off");
        assert_eq!(enabled_files(&dir), names(&["A.zip"]));
        assert!(read_options(&dir).contains("foo:bar"));
        assert!(set_enabled(&dir, "../x.zip", true).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lists_remove_and_forget() {
        let dir = std::env::temp_dir().join(format!("nebula-packlist-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let packs = dir.join("resourcepacks");
        fs::create_dir_all(packs.join("Folder Pack")).expect("dirs");
        fs::write(packs.join("A.zip"), b"zip").expect("a");
        fs::write(packs.join("notes.txt"), b"x").expect("txt");
        fs::write(dir.join(OPTIONS), "resourcePacks:[\"vanilla\"]\n").expect("options");
        set_enabled(&dir, "A.zip", true).expect("enable");
        let all = list(PackKind::Resource, &dir);
        assert_eq!(all.len(), 2, "text files are ignored");
        assert_eq!((all[0].file.as_str(), all[0].enabled), ("A.zip", true));
        assert_eq!(all[1].file, "Folder Pack");
        remove(PackKind::Resource, &dir, "A.zip").expect("remove");
        assert!(!packs.join("A.zip").exists());
        assert!(enabled_files(&dir).is_empty());
        remove(PackKind::Resource, &dir, "Folder Pack").expect("remove folder");
        assert!(list(PackKind::Resource, &dir).is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
