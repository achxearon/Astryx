use anyhow::{bail, Context, Result};
use serde::Deserialize;
use sha1::{Digest, Sha1};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::{curseforge, instance, launch, loader, mojang};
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
    /// Files the user has to download by hand.
    pub manual: usize,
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
        if !path.is_file() && !path.join("mmc-pack.json").is_file() {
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

fn read_text(archive: &mut zip::ZipArchive<fs::File>, name: &str) -> Result<String> {
    let mut text = String::new();
    archive
        .by_name(name)
        .with_context(|| format!("failed to read {name}"))?
        .read_to_string(&mut text)
        .with_context(|| format!("failed to read {name}"))?;
    Ok(text)
}

fn read_index(archive: &mut zip::ZipArchive<fs::File>) -> Result<PackIndex> {
    let text = read_text(archive, "modrinth.index.json")?;
    serde_json::from_str(&text).context("failed to parse modpack index")
}

#[derive(Deserialize)]
struct CurseManifest {
    #[serde(default)]
    name: String,
    minecraft: CurseMinecraft,
    #[serde(default)]
    files: Vec<CurseEntry>,
    #[serde(default)]
    overrides: String,
}

#[derive(Deserialize)]
struct CurseMinecraft {
    version: String,
    #[serde(rename = "modLoaders", default)]
    loaders: Vec<CurseLoader>,
}

#[derive(Deserialize)]
struct CurseLoader {
    id: String,
    #[serde(default)]
    primary: bool,
}

#[derive(Deserialize)]
struct CurseEntry {
    #[serde(rename = "fileID")]
    file_id: u64,
}

/// Splits a CurseForge loader id such as `fabric-0.16.0`.
fn curse_loader(id: &str) -> (&'static str, String) {
    let (kind, version) = id.split_once('-').unwrap_or((id, ""));
    let label = match kind {
        "forge" => "Forge",
        "neoforge" => "NeoForge",
        "fabric" => "Fabric",
        "quilt" => "Quilt",
        _ => return ("Vanilla", String::new()),
    };
    (label, version.to_string())
}

/// A Prism (or MultiMC) instance, as a folder or an exported zip.
#[derive(Debug, PartialEq)]
struct PrismPack {
    name: String,
    mc_version: String,
    loader: &'static str,
    loader_version: String,
}

fn parse_prism(components: &str, cfg: &str, fallback: &str) -> Result<PrismPack> {
    let json: serde_json::Value = serde_json::from_str(components).context("failed to parse mmc-pack.json")?;
    let mut mc_version = String::new();
    let (mut loader, mut loader_version) = ("Vanilla", String::new());
    for component in json["components"].as_array().into_iter().flatten() {
        let version = component["version"].as_str().unwrap_or_default().to_string();
        let label = match component["uid"].as_str().unwrap_or_default() {
            "net.minecraft" => {
                mc_version = version;
                continue;
            }
            "net.fabricmc.fabric-loader" => "Fabric",
            "org.quiltmc.quilt-loader" => "Quilt",
            "net.minecraftforge" => "Forge",
            "net.neoforged" => "NeoForge",
            _ => continue,
        };
        loader = label;
        loader_version = version;
    }
    if mc_version.is_empty() {
        bail!("Prism instance does not specify a Minecraft version");
    }
    let name = cfg
        .lines()
        .find_map(|line| line.trim().strip_prefix("name="))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(fallback)
        .to_string();
    Ok(PrismPack { name, mc_version, loader, loader_version })
}

/// Instances found in the usual Prism folders, as (name, folder).
pub fn prism_instances() -> Vec<(String, PathBuf)> {
    let mut roots = Vec::new();
    if let Some(home) = std::env::var_os("HOME").map(PathBuf::from) {
        roots.push(home.join(".local/share/PrismLauncher/instances"));
        roots.push(home.join(".var/app/org.prismlauncher.PrismLauncher/data/PrismLauncher/instances"));
    }
    if let Some(data) = std::env::var_os("APPDATA").map(PathBuf::from) {
        roots.push(data.join("PrismLauncher/instances"));
    }
    let mut found: Vec<(String, PathBuf)> = roots
        .iter()
        .filter_map(|root| fs::read_dir(root).ok())
        .flatten()
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().join("mmc-pack.json").is_file())
        .map(|entry| (entry.file_name().to_string_lossy().to_string(), entry.path()))
        .collect();
    found.sort();
    found
}

/// Copies a folder, leaving out symlinks.
fn copy_tree(from: &Path, to: &Path, cancel: &AtomicBool) -> Result<()> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)? {
        if cancel.load(Ordering::Relaxed) {
            bail!("import cancelled");
        }
        let entry = entry?;
        let kind = entry.file_type()?;
        let out = to.join(entry.file_name());
        if kind.is_dir() {
            copy_tree(&entry.path(), &out, cancel)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), &out)
                .with_context(|| format!("failed to copy {}", entry.path().display()))?;
        }
    }
    Ok(())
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
    prefixes: &[String],
    progress: &Mutex<String>,
) -> Result<()> {
    let mut count = 0usize;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).context("failed to read archive entry")?;
        let name = entry.name().to_string();
        let Some(stripped) = prefixes.iter().find_map(|p| name.strip_prefix(p.as_str())) else {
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
    cf_key: &str,
    progress: &Arc<Mutex<String>>,
    cancel: Arc<AtomicBool>,
) -> Result<ImportedPack> {
    let path = resolve_source(source, progress)?;
    set_progress(progress, "Reading modpack...".to_string());
    let stem = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().to_string())
        .unwrap_or_else(|| "Modpack".to_string());

    if path.is_dir() {
        return import_prism_dir(&path, &stem, progress, cancel);
    }

    let file = fs::File::open(&path)
        .with_context(|| format!("failed to open {}", path.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("failed to read modpack archive")?;

    if archive.by_name("modrinth.index.json").is_ok() {
        return import_modrinth(&mut archive, &stem, progress, cancel);
    }
    let prism_root = archive
        .file_names()
        .find_map(|name| name.strip_suffix("mmc-pack.json"))
        .map(str::to_string);
    if let Some(root) = prism_root {
        return import_prism_zip(&mut archive, &root, &stem, progress, cancel);
    }
    if archive.by_name("manifest.json").is_ok() {
        return import_curseforge(&mut archive, cf_key, &stem, progress, cancel);
    }
    bail!("not a Modrinth, CurseForge or Prism pack");
}

fn import_modrinth(
    archive: &mut zip::ZipArchive<fs::File>,
    stem: &str,
    progress: &Arc<Mutex<String>>,
    cancel: Arc<AtomicBool>,
) -> Result<ImportedPack> {
    let index = read_index(archive)?;
    let mc_version = index
        .dependencies
        .get("minecraft")
        .cloned()
        .context("modpack does not specify a Minecraft version")?;
    let (loader, loader_version) = detect_loader(&index.dependencies);
    let name = if index.name.trim().is_empty() { stem } else { index.name.trim() };
    let spec = PrismPack { name: name.to_string(), mc_version, loader, loader_version };
    create(spec, true, progress, cancel.clone(), |dest| {
        set_progress(progress, "Downloading modpack files...".to_string());
        download_pack_files(&index, dest, progress, &cancel)?;
        set_progress(progress, "Extracting modpack overrides...".to_string());
        let prefixes = ["overrides/".to_string(), "client-overrides/".to_string()];
        extract_overrides(archive, dest, &prefixes, progress)?;
        Ok(String::new())
    })
}

fn import_curseforge(
    archive: &mut zip::ZipArchive<fs::File>,
    cf_key: &str,
    stem: &str,
    progress: &Arc<Mutex<String>>,
    cancel: Arc<AtomicBool>,
) -> Result<ImportedPack> {
    let text = read_text(archive, "manifest.json")?;
    let manifest: CurseManifest = serde_json::from_str(&text).context("failed to parse manifest.json")?;
    let loader_id = manifest
        .minecraft
        .loaders
        .iter()
        .find(|l| l.primary)
        .or_else(|| manifest.minecraft.loaders.first())
        .map(|l| l.id.as_str())
        .unwrap_or_default();
    let (loader, loader_version) = curse_loader(loader_id);
    let name = if manifest.name.trim().is_empty() { stem } else { manifest.name.trim() };
    let spec = PrismPack {
        name: name.to_string(),
        mc_version: manifest.minecraft.version.clone(),
        loader,
        loader_version,
    };
    // Resolved first, so a missing or rejected key leaves no half-made instance.
    set_progress(progress, "Asking CurseForge for the pack files...".to_string());
    let ids: Vec<u64> = manifest.files.iter().map(|f| f.file_id).collect();
    let files = curseforge::pack_files(cf_key, &ids)?;
    let folder = if manifest.overrides.is_empty() { "overrides" } else { &manifest.overrides };
    let prefixes = [format!("{}/", folder.trim_end_matches('/'))];

    create(spec, true, progress, cancel.clone(), |dest| {
        let manual = curseforge::download_pack(cf_key, &files, dest, progress, &cancel)?;
        set_progress(progress, "Extracting modpack overrides...".to_string());
        extract_overrides(archive, dest, &prefixes, progress)?;
        Ok(if manual.is_empty() {
            String::new()
        } else {
            format!(
                "These authors block third-party downloads. Download each file yourself:\n{}",
                manual.join("\n")
            )
        })
    })
}

fn import_prism_dir(
    path: &Path,
    stem: &str,
    progress: &Arc<Mutex<String>>,
    cancel: Arc<AtomicBool>,
) -> Result<ImportedPack> {
    let components = fs::read_to_string(path.join("mmc-pack.json")).context("failed to read mmc-pack.json")?;
    let cfg = fs::read_to_string(path.join("instance.cfg")).unwrap_or_default();
    let spec = parse_prism(&components, &cfg, stem)?;
    let game = [".minecraft", "minecraft"]
        .iter()
        .map(|name| path.join(name))
        .find(|dir| dir.is_dir());
    create(spec, false, progress, cancel.clone(), |dest| {
        if let Some(game) = &game {
            set_progress(progress, "Copying the Prism instance...".to_string());
            copy_tree(game, dest, &cancel)?;
        }
        Ok(String::new())
    })
}

fn import_prism_zip(
    archive: &mut zip::ZipArchive<fs::File>,
    root: &str,
    stem: &str,
    progress: &Arc<Mutex<String>>,
    cancel: Arc<AtomicBool>,
) -> Result<ImportedPack> {
    let components = read_text(archive, &format!("{root}mmc-pack.json"))?;
    let cfg = read_text(archive, &format!("{root}instance.cfg")).unwrap_or_default();
    let spec = parse_prism(&components, &cfg, stem)?;
    let prefixes = [format!("{root}.minecraft/"), format!("{root}minecraft/")];
    create(spec, false, progress, cancel, |dest| {
        set_progress(progress, "Extracting the Prism instance...".to_string());
        extract_overrides(archive, dest, &prefixes, progress)?;
        Ok(String::new())
    })
}

/// Installs the game and loader, makes the instance, then lets `fill` add its files.
/// `fill` returns notes to keep on the instance.
fn create(
    spec: PrismPack,
    modpack: bool,
    progress: &Arc<Mutex<String>>,
    cancel: Arc<AtomicBool>,
    fill: impl FnOnce(&Path) -> Result<String>,
) -> Result<ImportedPack> {
    let PrismPack { name: display_name, mc_version, loader: loader_label, loader_version: requested_loader } = spec;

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

    let notes = fill(&dest)?;

    let meta = instance::InstanceMeta {
        name: display_name.clone(),
        mc_version: mc_version.clone(),
        loader: loader_label.to_string(),
        loader_version: resolved_loader.clone(),
        modpack: modpack.then(|| display_name.clone()),
        version_url: entry.url.clone(),
        java_path: None,
        memory_mb: None,
        notes: notes.clone(),
        jvm_args: String::new(),
        width: None,
        height: None,
        fullscreen: None,
    };
    instance::save(&dest, &meta)?;

    let blocked = notes.lines().count().saturating_sub(1);
    set_progress(progress, match blocked {
        0 => format!("Imported {display_name}."),
        n => format!("Imported {display_name}. {n} files need a manual download: see the instance notes."),
    });

    Ok(ImportedPack {
        dir,
        name: display_name,
        mc_version,
        loader: loader_label.to_string(),
        loader_version: resolved_loader,
        manual: blocked,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    #[test]
    fn reads_prism_and_curseforge_loaders() {
        let json = r#"{"components":[{"uid":"net.minecraft","version":"1.21.11"},{"uid":"net.fabricmc.fabric-loader","version":"0.17.0"}]}"#;
        let pack = parse_prism(json, "[General]\nname=My Pack\n", "x").unwrap();
        assert_eq!((pack.name.as_str(), pack.mc_version.as_str(), pack.loader), ("My Pack", "1.21.11", "Fabric"));
        assert_eq!(curse_loader("neoforge-21.1.5"), ("NeoForge", "21.1.5".to_string()));
    }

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
        let pack = import(pack_path, "", &progress, cancel).expect("import modpack");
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
