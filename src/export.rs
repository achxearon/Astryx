//! Export an instance as a Modrinth `.mrpack`.
//!
//! Files that Modrinth knows (matched by SHA-1) are listed as downloads;
//! everything else is packed into `overrides/`. Worlds, logs, screenshots and
//! the server list are left out.

use anyhow::{bail, Context, Result};
use serde_json::{json, Map, Value};
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use zip::write::SimpleFileOptions;

use crate::{instance, launch, modrinth};

/// Folders whose files may be downloads from Modrinth.
const CONTENT: [&str; 3] = ["mods", "resourcepacks", "shaderpacks"];
/// Folders that are always packed as they are.
const EXTRA: [&str; 4] = ["config", "defaultconfigs", "kubejs", "scripts"];

struct Entry {
    /// Path inside the instance, with `/` separators.
    rel: String,
    path: PathBuf,
}

/// Regular files under `dir`, recursively. Links and disabled mods are skipped.
fn collect(root: &Path, rel: &str, out: &mut Vec<Entry>) -> Result<()> {
    let Ok(read) = fs::read_dir(root.join(rel)) else { return Ok(()) };
    for entry in read {
        let entry = entry.context("failed to read the instance folder")?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.ends_with(".disabled") || name.ends_with(".part") {
            continue;
        }
        let child = format!("{rel}/{name}");
        let kind = entry.file_type().context("failed to read the instance folder")?;
        if kind.is_dir() {
            collect(root, &child, out)?;
        } else if kind.is_file() {
            out.push(Entry { rel: child, path: entry.path() });
        }
    }
    Ok(())
}

fn sha1_file(path: &Path) -> Result<String> {
    let mut file = File::open(path).with_context(|| format!("failed to read {}", path.display()))?;
    let mut hash = Sha1::new();
    io::copy(&mut file, &mut hash)?;
    Ok(hash.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Index entries for the hashes Modrinth recognizes, keyed by SHA-1. `found`
/// is the reply of the `version_files` endpoint.
fn downloads(found: &Value) -> HashMap<String, Value> {
    let mut out = HashMap::new();
    let Some(versions) = found.as_object() else { return out };
    for (sha1, version) in versions {
        let file = version["files"]
            .as_array()
            .and_then(|files| files.iter().find(|f| f["hashes"]["sha1"].as_str() == Some(sha1.as_str())));
        let Some(file) = file else { continue };
        if file["url"].is_string() && file["hashes"]["sha512"].is_string() && file["size"].is_u64() {
            out.insert(
                sha1.clone(),
                json!({
                    "hashes": { "sha1": sha1, "sha512": file["hashes"]["sha512"] },
                    "downloads": [file["url"]],
                    "fileSize": file["size"],
                }),
            );
        }
    }
    out
}

fn lookup(hashes: &[String]) -> Result<HashMap<String, Value>> {
    if hashes.is_empty() {
        return Ok(HashMap::new());
    }
    let found: Value = launch::shared_client()
        .post("https://api.modrinth.com/v2/version_files")
        .json(&json!({ "hashes": hashes, "algorithm": "sha1" }))
        .send()
        .context("failed to reach Modrinth")?
        .error_for_status()
        .context("Modrinth returned an error")?
        .json()
        .context("failed to read the Modrinth reply")?;
    Ok(downloads(&found))
}

fn dependencies(meta: &instance::InstanceMeta) -> Result<Map<String, Value>> {
    let mut deps = Map::new();
    deps.insert("minecraft".into(), json!(meta.mc_version));
    let key = match meta.loader.as_str() {
        "Fabric" => "fabric-loader",
        "Quilt" => "quilt-loader",
        "Forge" => "forge",
        "NeoForge" => "neoforge",
        _ => return Ok(deps),
    };
    if meta.loader_version.is_empty() {
        bail!("the loader version is unknown; launch the instance once, then export again");
    }
    let prefix = format!("{}-", meta.mc_version);
    let version = meta.loader_version.strip_prefix(&prefix).unwrap_or(&meta.loader_version);
    deps.insert(key.into(), json!(version));
    Ok(deps)
}

fn write_pack(
    entries: &[(Entry, Option<Value>)],
    name: &str,
    deps: Map<String, Value>,
    out: &Path,
) -> Result<()> {
    let files: Vec<Value> = entries
        .iter()
        .filter_map(|(entry, remote)| {
            let mut file = remote.clone()?;
            file["path"] = json!(entry.rel);
            Some(file)
        })
        .collect();
    let index = json!({
        "formatVersion": 1,
        "game": "minecraft",
        "versionId": "1.0.0",
        "name": name,
        "files": files,
        "dependencies": deps,
    });

    let file = File::create(out).with_context(|| format!("failed to create {}", out.display()))?;
    let mut zip = zip::ZipWriter::new(file);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    zip.start_file("modrinth.index.json", options)?;
    zip.write_all(serde_json::to_string_pretty(&index)?.as_bytes())?;
    for (entry, _) in entries.iter().filter(|(_, remote)| remote.is_none()) {
        if modrinth::cancel_requested() {
            bail!("export cancelled");
        }
        zip.start_file(format!("overrides/{}", entry.rel), options)?;
        let mut source = File::open(&entry.path).with_context(|| format!("failed to read {}", entry.rel))?;
        io::copy(&mut source, &mut zip)?;
    }
    zip.finish()?;
    Ok(())
}

/// Writes the instance in folder `dir` to `out`. Returns the status message.
pub fn export(dir: &str, out: &Path, progress: &Mutex<String>) -> Result<String> {
    let root = launch::instance_dir(dir)?;
    let meta = instance::load(&root).context("instance settings are missing")?;
    let deps = dependencies(&meta)?;
    let name = if meta.name.trim().is_empty() { dir } else { meta.name.trim() };

    modrinth::set_progress_pub(progress, "Reading files...".to_string());
    let mut found = Vec::new();
    for folder in CONTENT.iter().chain(EXTRA.iter()) {
        collect(&root, folder, &mut found)?;
    }
    if root.join("options.txt").is_file() {
        found.push(Entry { rel: "options.txt".to_string(), path: root.join("options.txt") });
    }

    // Only top-level archives in the content folders can be Modrinth downloads.
    let mut hashes = Vec::with_capacity(found.len());
    for entry in &found {
        let content = entry.rel.split_once('/').is_some_and(|(folder, file)| {
            CONTENT.contains(&folder) && !file.contains('/') && (file.ends_with(".jar") || file.ends_with(".zip"))
        });
        hashes.push(if content { Some(sha1_file(&entry.path)?) } else { None });
    }
    modrinth::set_progress_pub(progress, "Matching files on Modrinth...".to_string());
    let remote = lookup(&hashes.iter().flatten().cloned().collect::<Vec<_>>())?;
    let entries: Vec<(Entry, Option<Value>)> = found
        .into_iter()
        .zip(hashes)
        .map(|(entry, hash)| (entry, hash.and_then(|h| remote.get(&h).cloned())))
        .collect();
    let linked = entries.iter().filter(|(_, r)| r.is_some()).count();

    modrinth::set_progress_pub(progress, "Writing the pack...".to_string());
    let part = out.with_extension("mrpack.part");
    let written = write_pack(&entries, name, deps, &part)
        .and_then(|()| fs::rename(&part, out).context("failed to save the pack"));
    if written.is_err() {
        let _ = fs::remove_file(&part);
    }
    written?;
    Ok(format!("Exported: {linked} from Modrinth, {} bundled.", entries.len() - linked))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[test]
    fn lists_known_files_and_bundles_the_rest() {
        let dir = std::env::temp_dir().join(format!("astryx-export-{}", std::process::id()));
        fs::create_dir_all(dir.join("mods")).unwrap();
        fs::write(dir.join("mods/known.jar"), b"a").unwrap();
        fs::write(dir.join("mods/own.jar"), b"b").unwrap();
        fs::write(dir.join("mods/off.jar.disabled"), b"c").unwrap();
        let mut found = Vec::new();
        collect(&dir, "mods", &mut found).unwrap();
        found.sort_by(|a, b| a.rel.cmp(&b.rel));
        assert_eq!(found.len(), 2);

        let sha1 = sha1_file(&found[0].path).unwrap();
        let reply = json!({ sha1.clone(): { "files": [{
            "url": "https://example.invalid/known.jar", "size": 1,
            "hashes": { "sha1": sha1, "sha512": "x" } }] } });
        let remote = downloads(&reply).remove(&sha1);
        let own = found.pop().unwrap();
        let entries = [(found.pop().unwrap(), remote), (own, None)];
        let meta: instance::InstanceMeta =
            serde_json::from_str(r#"{"minecraft":"1.20.1","loader":"Forge","loader_version":"1.20.1-47.2.0"}"#).unwrap();
        let out = dir.join("pack.mrpack");
        write_pack(&entries, "Test", dependencies(&meta).unwrap(), &out).unwrap();

        let mut zip = zip::ZipArchive::new(File::open(&out).unwrap()).unwrap();
        let mut text = String::new();
        zip.by_name("modrinth.index.json").unwrap().read_to_string(&mut text).unwrap();
        let index: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(index["files"][0]["path"], "mods/known.jar");
        assert_eq!(index["dependencies"]["forge"], "47.2.0");
        assert!(zip.by_name("overrides/mods/own.jar").is_ok());
        assert!(zip.by_name("overrides/mods/known.jar").is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
