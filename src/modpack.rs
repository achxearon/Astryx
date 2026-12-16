use anyhow::{bail, Context, Result};
use serde::Deserialize;
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::{instance, launch, loader, mojang};
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Debug, Deserialize)]
struct PackIndex {
    #[serde(default)]
    name: String,
    #[serde(default)]
    files: Vec<PackFile>,
    #[serde(default)]
    dependencies: HashMap<String, String>,
}

#[derive(Debug, Deserialize)]
struct PackFile {
    path: String,
    #[serde(default)]
    hashes: HashMap<String, String>,
    #[serde(default)]
    env: Option<PackEnv>,
    #[serde(default)]
    downloads: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct PackEnv {
    #[serde(default)]
    client: Option<String>,
}

#[derive(Debug, Clone)]
#[allow(dead_code)] // dir/loader_version are used by callers and tests
pub struct ImportedPack {
    pub dir: String,
    pub name: String,
    pub mc_version: String,
    pub loader: String,
    pub loader_version: String,
}

fn set_progress(progress: &Mutex<String>, msg: String) {
    if let Ok(mut p) = progress.lock() {
        *p = msg;
    }
}

fn is_url(source: &str) -> bool {
    source.starts_with("http://") || source.starts_with("https://")
}

fn resolve_source(source: &str, progress: &Mutex<String>) -> Result<PathBuf> {
    if !is_url(source) {
        let path = PathBuf::from(source);
        if !path.is_file() {
            bail!("modpack file not found: {}", path.display());
        }
        return Ok(path);
    }

    let cache = launch::data_dir()?.join("cache").join("modpacks");
    fs::create_dir_all(&cache).context("failed to create modpack cache")?;
    let clean = source.split(['?', '#']).next().unwrap_or(source);
    let name = clean
        .rsplit('/')
        .find(|part| !part.is_empty())
        .unwrap_or("modpack.mrpack");
    let name = if name.ends_with(".mrpack") || name.ends_with(".zip") {
        name.to_string()
    } else {
        "modpack.mrpack".to_string()
    };
    let dest = cache.join(instance::slugify(&name));
    set_progress(progress, format!("Downloading modpack {name}..."));
    launch::download_file(source, &dest)?;
    Ok(dest)
}

/// Accepts only relative paths without `.`/`..` components.
fn safe_relative(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    if path.is_absolute() {
        return None;
    }
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

fn sha1_hex(bytes: &[u8]) -> String {
    let digest = Sha1::digest(bytes);
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

fn read_index(archive: &mut zip::ZipArchive<fs::File>) -> Result<PackIndex> {
    let has_modrinth = archive.by_name("modrinth.index.json").is_ok();
    if !has_modrinth {
        let has_curseforge = archive.by_name("manifest.json").is_ok();
        if has_curseforge {
            bail!(
                "this is a CurseForge modpack. CurseForge import needs an API key and is not supported yet; use a Modrinth .mrpack pack."
            );
        }
        bail!("not a modpack: missing modrinth.index.json");
    }

    let mut entry = archive
        .by_name("modrinth.index.json")
        .context("failed to read modrinth.index.json")?;
    let mut text = String::new();
    entry
        .read_to_string(&mut text)
        .context("failed to read modpack index")?;
    serde_json::from_str(&text).context("failed to parse modpack index")
}

fn download_file_bytes(client: &reqwest::blocking::Client, url: &str) -> Result<Vec<u8>> {
    let resp = client
        .get(url)
        .send()
        .with_context(|| format!("failed to download {url}"))?
        .error_for_status()
        .with_context(|| format!("download returned an error: {url}"))?;
    Ok(resp
        .bytes()
        .context("failed to read download body")?
        .to_vec())
}

fn download_pack_files(
    index: &PackIndex,
    dest: &Path,
    progress: &Mutex<String>,
    cancel: &AtomicBool,
) -> Result<()> {
    let client = reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(120))
        .user_agent(format!("astryx/{}", env!("CARGO_PKG_VERSION")))
        .build()
        .context("failed to build http client")?;

    let files: Vec<&PackFile> = index
        .files
        .iter()
        .filter(|file| {
            file.env
                .as_ref()
                .and_then(|env| env.client.as_deref())
                != Some("unsupported")
        })
        .collect();
    let total = files.len();

    for (i, file) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            bail!("import cancelled");
        }
        let rel = safe_relative(&file.path)
            .with_context(|| format!("unsafe path in modpack: {}", file.path))?;
        let display = rel
            .file_name()
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| file.path.clone());
        set_progress(
            progress,
            format!("Modpack files {}/{}: {}", i + 1, total, display),
        );

        let url = file
            .downloads
            .first()
            .with_context(|| format!("no download URL for {}", file.path))?;
        let bytes = download_file_bytes(&client, url)?;
        if let Some(expected) = file.hashes.get("sha1") {
            let actual = sha1_hex(&bytes);
            if !actual.eq_ignore_ascii_case(expected) {
                bail!("checksum mismatch for {}", file.path);
            }
        }

        let out = dest.join(&rel);
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent).context("failed to create modpack folder")?;
        }
        fs::write(&out, bytes)
            .with_context(|| format!("failed to write {}", out.display()))?;
    }
    Ok(())
}

fn extract_overrides(
    archive: &mut zip::ZipArchive<fs::File>,
    dest: &Path,
    progress: &Mutex<String>,
) -> Result<()> {
    let mut count = 0usize;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).context("failed to read archive entry")?;
        let name = entry.name().to_string();
        let stripped = if let Some(rest) = name.strip_prefix("overrides/") {
            rest
        } else if let Some(rest) = name.strip_prefix("client-overrides/") {
            rest
        } else {
            continue;
        };
        if stripped.is_empty() {
            continue;
        }
        let Some(rel) = safe_relative(stripped) else {
            continue;
        };
        let out = dest.join(&rel);
        if entry.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = fs::File::create(&out)
            .with_context(|| format!("failed to create {}", out.display()))?;
        std::io::copy(&mut entry, &mut file)
            .with_context(|| format!("failed to extract {}", out.display()))?;
        count += 1;
        if count.is_multiple_of(50) {
            set_progress(progress, format!("Extracting overrides: {count} files..."));
        }
    }
    Ok(())
}

fn detect_loader(deps: &HashMap<String, String>) -> (&'static str, String) {
    for (key, label) in [
        ("neoforge", "NeoForge"),
        ("forge", "Forge"),
        ("quilt-loader", "Quilt"),
        ("fabric-loader", "Fabric"),
    ] {
        if let Some(version) = deps.get(key) {
            return (label, version.clone());
        }
    }
    ("Vanilla", String::new())
}

pub fn import(
    source: &str,
    progress: &Arc<Mutex<String>>,
    cancel: Arc<AtomicBool>,
) -> Result<ImportedPack> {
    let path = resolve_source(source, progress)?;
    set_progress(progress, "Reading modpack...".to_string());

    let file = fs::File::open(&path)
        .with_context(|| format!("failed to open {}", path.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("failed to read modpack archive")?;
    let index = read_index(&mut archive)?;

    let mc_version = index
        .dependencies
        .get("minecraft")
        .cloned()
        .context("modpack does not specify a Minecraft version")?;
    let (loader_label, requested_loader) = detect_loader(&index.dependencies);

    let fallback_name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "Modpack".to_string());
    let display_name = if index.name.trim().is_empty() {
        fallback_name
    } else {
        index.name.trim().to_string()
    };

    set_progress(
        progress,
        format!("Resolving Minecraft {mc_version} ({loader_label})..."),
    );
    let manifest = mojang::VersionManifest::fetch().context("failed to fetch version manifest")?;
    let entry = manifest
        .versions
        .iter()
        .find(|v| v.id == mc_version)
        .with_context(|| format!("Minecraft {mc_version} is not in the version manifest"))?;
    let base_json = launch::fetch_version_json(entry)?;
    let base = launch::version_meta_from_json(&base_json)?;

    let loader_enum = loader::Loader::from_label(loader_label);
    let exact = if requested_loader.is_empty() {
        None
    } else {
        Some(requested_loader.as_str())
    };
    let (merged, resolved_loader) =
        loader::install_exact(loader_enum, &base_json, &base, exact, progress)?;

    if cancel.load(Ordering::Relaxed) {
        bail!("import cancelled");
    }

    let dir = instance::unique_dir(&display_name)?;
    let dest = launch::instance_dir(&dir)?;
    fs::create_dir_all(&dest).context("failed to create instance dir")?;

    set_progress(
        progress,
        format!("Installing Minecraft {mc_version} and {loader_label}..."),
    );
    launch::install_into(&merged, &dir, progress.clone(), cancel.clone())?;

    set_progress(progress, "Downloading modpack files...".to_string());
    download_pack_files(&index, &dest, progress, &cancel)?;

    set_progress(progress, "Extracting modpack overrides...".to_string());
    extract_overrides(&mut archive, &dest, progress)?;

    let meta = instance::InstanceMeta {
        name: display_name.clone(),
        mc_version: mc_version.clone(),
        loader: loader_label.to_string(),
        loader_version: resolved_loader.clone(),
        modpack: Some(display_name.clone()),
        version_url: entry.url.clone(),
        java_path: None,
        memory_mb: None,
        notes: String::new(),
        jvm_args: String::new(),
        width: None,
        height: None,
        fullscreen: None,
    };
    instance::save(&dest, &meta)?;

    set_progress(progress, format!("Imported {display_name}."));

    Ok(ImportedPack {
        dir,
        name: display_name,
        mc_version,
        loader: loader_label.to_string(),
        loader_version: resolved_loader,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    fn count_jars(dir: &Path) -> usize {
        fs::read_dir(dir)
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok())
                    .filter(|entry| {
                        entry
                            .path()
                            .extension()
                            .and_then(|ext| ext.to_str())
                            .map(|ext| ext.eq_ignore_ascii_case("jar"))
                            .unwrap_or(false)
                    })
                    .count()
            })
            .unwrap_or(0)
    }

    #[test]
    #[ignore = "requires network and downloads a real modpack"]
    fn import_fabulously_optimized() {
        let default = launch::data_dir().expect("default data dir");
        let temp = PathBuf::from("/tmp/nebula-modpack-test");
        let _ = fs::remove_dir_all(&temp);
        fs::create_dir_all(&temp).expect("temp data dir");
        // Reuse the real caches so the test only downloads the pack itself.
        for name in ["libraries", "assets", "versions", "auth"] {
            let src = default.join(name);
            if src.exists() {
                let _ = symlink(&src, temp.join(name));
            }
        }
        std::env::set_var("NEBULA_DATA_DIR", &temp);

        let pack_path = "/tmp/nebula-test-pack.mrpack";
        if !Path::new(pack_path).is_file() {
            launch::download_file(
                "https://cdn.modrinth.com/data/1KVo5zza/versions/K0lc692U/Fabulously.Optimized-v13.3.0-mr.1.mrpack",
                Path::new(pack_path),
            )
            .expect("download test modpack");
        }

        let progress = Arc::new(Mutex::new(String::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let pack = import(pack_path, &progress, cancel).expect("import modpack");
        assert_eq!(pack.mc_version, "1.21.11");
        assert_eq!(pack.loader, "Fabric");
        assert!(!pack.loader_version.is_empty());

        let dir = launch::instance_dir(&pack.dir).expect("instance dir");
        assert!(dir.join("nebula-instance.json").is_file());
        assert!(dir.join("config/modmenu.json").is_file(), "override missing");
        let jars = count_jars(&dir.join("mods"));
        assert!(jars >= 30, "expected mods, found {jars}");
        println!(
            "imported {} -> {} ({} mods, Fabric {})",
            pack.name, pack.dir, jars, pack.loader_version
        );
    }

    /// Run after `import_fabulously_optimized`; opens the modded game window.
    #[test]
    #[ignore = "requires an imported pack and opens the real game window"]
    fn live_launch_imported_pack() {
        let _ = fs::remove_file("/tmp/nebula-launch-ready");
        std::env::set_var("NEBULA_DATA_DIR", "/tmp/nebula-modpack-test");
        let dir_name = "fabulously-optimized";
        let dir = launch::instance_dir(dir_name).expect("instance dir");
        let meta = instance::load(&dir)
            .expect("imported instance missing; run import_fabulously_optimized first");
        let base_json = launch::fetch_json_url(&meta.version_url).expect("base json");
        let base = launch::version_meta_from_json(&base_json).expect("base meta");
        let progress = Arc::new(Mutex::new(String::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let exact = if meta.loader_version.is_empty() {
            None
        } else {
            Some(meta.loader_version.as_str())
        };
        let (merged, _) = loader::install_exact(
            loader::Loader::from_label(&meta.loader),
            &base_json,
            &base,
            exact,
            &progress,
        )
        .expect("loader");
        let mut plan =
            launch::install_into(&merged, dir_name, progress, cancel.clone()).expect("install");
        plan.java = "java".to_string();
        plan.memory_mb = 2048;

        let mut child = launch::launch(&plan).expect("launch");
        eprintln!("LIVE_LAUNCH_READY pid={}", child.id());
        let _ = fs::write("/tmp/nebula-launch-ready", child.id().to_string());
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(40) {
            std::thread::sleep(Duration::from_secs(1));
            if let Ok(Some(status)) = child.try_wait() {
                if status.success() {
                    eprintln!("game closed cleanly after {:?}", start.elapsed());
                    return;
                }
                panic!("game exited after {:?} with {status}", start.elapsed());
            }
        }
        let _ = child.kill();
        let _ = child.wait();
        eprintln!("LIVE_LAUNCH_OK");
    }
}
