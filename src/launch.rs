use anyhow::{bail, Context, Result};
use serde::Deserialize;
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use crate::mojang;

#[derive(Debug, Deserialize, Clone)]
pub struct VersionMeta {
    pub id: String,
    #[serde(rename = "mainClass")]
    pub main_class: String,
    #[serde(rename = "assetIndex")]
    pub asset_index: AssetIndex,
    #[allow(dead_code)]
    pub assets: String,
    pub downloads: Downloads,
    pub libraries: Vec<Library>,
    #[serde(default)]
    pub arguments: Option<Arguments>,
    #[serde(rename = "minecraftArguments", default)]
    pub minecraft_arguments: Option<String>,
    #[serde(rename = "javaVersion", default)]
    pub java_version: Option<JavaVersion>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct JavaVersion {
    #[serde(rename = "majorVersion")]
    pub major_version: u32,
}

#[derive(Debug, Deserialize, Clone)]
pub struct AssetIndex {
    pub id: String,
    pub url: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Downloads {
    pub client: Download,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Download {
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Library {
    pub name: String,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub downloads: Option<LibraryDownloads>,
    #[serde(default)]
    pub rules: Vec<Rule>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct LibraryDownloads {
    #[serde(default)]
    pub artifact: Option<Artifact>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Artifact {
    #[serde(default)]
    pub path: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub sha1: Option<String>,
    #[serde(default)]
    pub size: Option<u64>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Rule {
    pub action: String,
    #[serde(default)]
    pub os: Option<OsRule>,
    #[serde(default)]
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct OsRule {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub arch: Option<String>,
}

#[derive(Debug, Deserialize, Default, Clone)]
pub struct Arguments {
    #[serde(default)]
    pub game: Vec<Value>,
    #[serde(default)]
    pub jvm: Vec<Value>,
}

#[derive(Clone)]
pub struct LaunchPlan {
    pub version_id: String,
    pub java: String,
    pub memory_mb: u32,
    pub jvm_extra: String,
    pub fullscreen: bool,
    pub main_class: String,
    pub classpath: String,
    pub game_dir: PathBuf,
    pub assets_dir: PathBuf,
    pub asset_index: String,
    pub libraries_dir: PathBuf,
    pub username: String,
    pub uuid: String,
    pub access_token: String,
    pub user_type: String,
    pub arguments: Option<Arguments>,
    pub minecraft_arguments: Option<String>,
    pub width: u32,
    pub height: u32,
    /// Server to connect to as soon as the game has loaded.
    pub join: Option<Join>,
}

static DATA_DIR_OVERRIDE: Mutex<Option<PathBuf>> = Mutex::new(None);

fn project_dirs(lower: &str, name: &str) -> Result<directories::ProjectDirs> {
    directories::ProjectDirs::from("dev", lower, name).context("could not determine app directories")
}

/// The old Nebula path while it is the only one there, so existing instances
/// and sign-ins carry over from before the rename.
fn keep_existing(new: PathBuf, old: PathBuf) -> PathBuf {
    if !new.exists() && old.exists() {
        old
    } else {
        new
    }
}

/// Platform default, used until the user picks a location.
pub fn default_data_dir() -> Result<PathBuf> {
    let new = project_dirs("astryx", "Astryx")?;
    let old = project_dirs("nebula", "Nebula")?;
    Ok(keep_existing(new.data_dir().to_path_buf(), old.data_dir().to_path_buf()))
}

/// Small file in the config dir remembering the chosen data folder. It cannot
/// live inside the data folder itself.
fn location_file() -> Result<PathBuf> {
    let new = project_dirs("astryx", "Astryx")?.config_dir().join("location.txt");
    let old = project_dirs("nebula", "Nebula")?.config_dir().join("location.txt");
    Ok(keep_existing(new, old))
}

fn env_data_dir() -> Option<PathBuf> {
    std::env::var_os("ASTRYX_DATA_DIR")
        .or_else(|| std::env::var_os("NEBULA_DATA_DIR"))
        .map(PathBuf::from)
}

pub fn data_dir() -> Result<PathBuf> {
    if let Some(dir) = env_data_dir() {
        return Ok(dir);
    }
    if let Some(dir) = DATA_DIR_OVERRIDE.lock().ok().and_then(|g| g.clone()) {
        return Ok(dir);
    }
    default_data_dir()
}

/// Applies the saved location. Call once at startup.
pub fn load_data_dir() {
    let saved = location_file()
        .ok()
        .and_then(|f| fs::read_to_string(f).ok())
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty());
    if let (Some(dir), Ok(mut guard)) = (saved, DATA_DIR_OVERRIDE.lock()) {
        *guard = Some(PathBuf::from(dir));
    }
}

/// True on a first launch: no saved location and no existing install.
pub fn needs_onboarding() -> bool {
    if env_data_dir().is_some() {
        return false;
    }
    let saved = location_file().is_ok_and(|f| f.exists());
    let existing = default_data_dir().is_ok_and(|d| d.join("config.json").exists());
    !saved && !existing
}

/// Validates, creates and remembers the data folder.
pub fn set_data_dir(dir: &Path) -> Result<()> {
    if !dir.is_absolute() {
        bail!("Enter a full path, such as /home/you/Astryx.");
    }
    fs::create_dir_all(dir).with_context(|| format!("Could not create {}.", dir.display()))?;
    let probe = dir.join(".astryx-write-test");
    fs::write(&probe, b"").context("That folder is not writable.")?;
    let _ = fs::remove_file(&probe);
    let file = location_file()?;
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).context("Could not save the location.")?;
    }
    fs::write(&file, dir.to_string_lossy().as_bytes()).context("Could not save the location.")?;
    if let Ok(mut guard) = DATA_DIR_OVERRIDE.lock() {
        *guard = Some(dir.to_path_buf());
    }
    Ok(())
}

pub fn instance_dir(version_id: &str) -> Result<PathBuf> {
    Ok(data_dir()?.join("instances").join(version_id))
}

pub fn libraries_dir() -> Result<PathBuf> {
    Ok(data_dir()?.join("libraries"))
}

/// One pooled HTTP client for all downloads, so connections and TLS sessions
/// are reused instead of rebuilt for every file.
pub(crate) fn shared_client() -> &'static reqwest::blocking::Client {
    static CLIENT: OnceLock<reqwest::blocking::Client> = OnceLock::new();
    CLIENT.get_or_init(|| {
        reqwest::blocking::Client::builder()
            .user_agent(concat!("Astryx/", env!("CARGO_PKG_VERSION")))
            .connect_timeout(Duration::from_secs(15))
            .timeout(Duration::from_secs(300))
            .pool_max_idle_per_host(16)
            .build()
            .unwrap_or_else(|_| reqwest::blocking::Client::new())
    })
}

pub fn fetch_version_json(entry: &mojang::VersionEntry) -> Result<Value> {
    fetch_json_url(&entry.url)
}

pub fn fetch_json_url(url: &str) -> Result<Value> {
    let resp = shared_client()
        .get(url)
        .send()
        .context("failed to fetch version metadata")?
        .error_for_status()
        .context("version metadata returned an error")?;
    resp.json().context("failed to parse version metadata")
}

pub fn version_meta_from_json(json: &Value) -> Result<VersionMeta> {
    serde_json::from_value(json.clone()).context("failed to parse version metadata")
}

/// Maven coordinate to relative path: group:artifact:version[:classifier][@ext].
pub fn maven_rel_path(coord: &str) -> Option<String> {
    let (base, ext) = match coord.split_once('@') {
        Some((b, e)) => (b, e),
        None => (coord, "jar"),
    };
    let parts: Vec<&str> = base.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let (group, artifact, version) = (parts[0], parts[1], parts[2]);
    let classifier = parts.get(3).copied();
    let mut file = format!("{artifact}-{version}");
    if let Some(c) = classifier {
        file.push('-');
        file.push_str(c);
    }
    file.push('.');
    file.push_str(ext);
    Some(format!(
        "{}/{}/{}/{}",
        group.replace('.', "/"),
        artifact,
        version,
        file
    ))
}

pub fn ensure_client_jar(meta: &VersionMeta) -> Result<PathBuf> {
    let versions_dir = data_dir()?.join("versions").join(&meta.id);
    fs::create_dir_all(&versions_dir).context("failed to create versions dir")?;
    let path = versions_dir.join(format!("{}.jar", meta.id));
    download_verified(
        &meta.downloads.client.url,
        &path,
        meta.downloads.client.sha1.as_deref(),
        meta.downloads.client.size,
    )?;
    Ok(path)
}

fn set_progress(progress: &Mutex<String>, msg: String) {
    if let Ok(mut p) = progress.lock() {
        *p = msg;
    }
}

pub(crate) fn download_file(url: &str, dest: &Path) -> Result<()> {
    download_verified(url, dest, None, None)
}

fn sha1_hex(bytes: &[u8]) -> String {
    use sha1::{Digest, Sha1};
    let mut h = Sha1::new();
    h.update(bytes);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Downloads `url` to `dest`, retrying and verifying size and SHA-1 when known.
/// An existing file is kept only if its size matches (when a size is given).
pub(crate) fn download_verified(
    url: &str,
    dest: &Path,
    sha1: Option<&str>,
    size: Option<u64>,
) -> Result<()> {
    if let Ok(meta) = fs::metadata(dest) {
        if meta.is_file() && size.map(|s| s == meta.len()).unwrap_or(true) {
            return Ok(());
        }
        let _ = fs::remove_file(dest);
    }
    if url.is_empty() {
        bail!("cannot download {}: missing URL", dest.display());
    }
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent).context("failed to create download dir")?;
    }
    let name = dest
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let mut last_err = None;
    for attempt in 1..=3u64 {
        if crate::modrinth::cancel_requested() {
            bail!("install cancelled");
        }
        match fetch_checked(url, sha1, size) {
            Ok(bytes) => {
                if crate::modrinth::cancel_requested() {
                    bail!("install cancelled");
                }
                let mut tmp_name = dest.as_os_str().to_owned();
                tmp_name.push(".part");
                let tmp = PathBuf::from(tmp_name);
                fs::write(&tmp, &bytes)
                    .with_context(|| format!("failed to write {name}"))?;
                fs::rename(&tmp, dest).with_context(|| format!("failed to save {name}"))?;
                return Ok(());
            }
            Err(e) => {
                last_err = Some(e);
                if attempt < 3 {
                    std::thread::sleep(Duration::from_millis(500 * attempt));
                }
            }
        }
    }
    Err(last_err
        .unwrap_or_else(|| anyhow::anyhow!("download failed"))
        .context(format!("could not download {name} after 3 attempts")))
}

fn fetch_checked(url: &str, sha1: Option<&str>, size: Option<u64>) -> Result<Vec<u8>> {
    let bytes = shared_client()
        .get(url)
        .send()
        .with_context(|| format!("request failed: {url}"))?
        .error_for_status()
        .with_context(|| format!("server returned an error: {url}"))?
        .bytes()
        .context("connection dropped while downloading")?;
    if let Some(expected) = size {
        if bytes.len() as u64 != expected {
            bail!("size mismatch: expected {expected} bytes, got {}", bytes.len());
        }
    }
    if let Some(expected) = sha1 {
        let actual = sha1_hex(&bytes);
        if !actual.eq_ignore_ascii_case(expected) {
            bail!("SHA-1 mismatch: expected {expected}, got {actual}");
        }
    }
    Ok(bytes.to_vec())
}

fn feature_enabled(_name: &str) -> bool {
    false
}

/// Separator between classpath entries.
pub(crate) const CP_SEP: &str = if cfg!(windows) { ";" } else { ":" };

pub fn rules_allow(rules: &[Rule]) -> bool {
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        let os_ok = match &rule.os {
            None => true,
            Some(os) => {
                let name_ok = match os.name.as_deref() {
                    Some("linux") => cfg!(target_os = "linux"),
                    Some("windows") => cfg!(windows),
                    Some("osx") => cfg!(target_os = "macos"),
                    Some(_) => false,
                    None => true,
                };
                let arch_ok = match os.arch.as_deref() {
                    Some("x86") => cfg!(target_arch = "x86"),
                    Some("x86_64") | Some("amd64") => cfg!(target_arch = "x86_64"),
                    Some("arm64") | Some("aarch64") => cfg!(target_arch = "aarch64"),
                    _ => true,
                };
                name_ok && arch_ok
            }
        };
        let features_ok = match &rule.features {
            None => true,
            Some(features) => features
                .iter()
                .all(|(k, wanted)| feature_enabled(k) == *wanted),
        };
        if os_ok && features_ok {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

fn library_artifact(lib: &Library) -> Option<Artifact> {
    if let Some(artifact) = lib.downloads.as_ref().and_then(|d| d.artifact.clone()) {
        if !artifact.path.is_empty() {
            return Some(artifact);
        }
    }
    let path = maven_rel_path(&lib.name)?;
    let base = lib.url.as_deref()?;
    let url = format!("{}/{}", base.trim_end_matches('/'), path);
    Some(Artifact {
        path,
        url,
        sha1: None,
        size: None,
    })
}

/// Installs the version into a named instance directory instead of the default
/// one named after the Minecraft version.
pub fn install_into(
    meta: &VersionMeta,
    instance_name: &str,
    progress: Arc<Mutex<String>>,
    cancel: Arc<AtomicBool>,
) -> Result<LaunchPlan> {
    if cancel.load(Ordering::Relaxed) {
        bail!("install cancelled");
    }
    let base = data_dir()?;
    let libraries_dir = base.join("libraries");
    let assets_dir = base.join("assets");
    let game_dir = instance_dir(instance_name)?;
    fs::create_dir_all(&game_dir).context("failed to create instance dir")?;

    set_progress(&progress, format!("Downloading client {}...", meta.id));
    let client_path = ensure_client_jar(meta)?;

    let libs: Vec<Artifact> = meta
        .libraries
        .iter()
        .filter(|l| rules_allow(&l.rules))
        .filter_map(library_artifact)
        .collect();

    let total = libs.len();
    for (i, art) in libs.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            bail!("install cancelled");
        }
        if art.url.is_empty() {
            continue; // generated locally by loader installers
        }
        set_progress(&progress, format!("Libraries {}/{}...", i + 1, total));
        download_verified(
            &art.url,
            &libraries_dir.join(&art.path),
            art.sha1.as_deref(),
            art.size,
        )?;
    }

    set_progress(&progress, "Downloading asset index...".to_string());
    let index_path = assets_dir
        .join("indexes")
        .join(format!("{}.json", meta.asset_index.id));
    download_file(&meta.asset_index.url, &index_path)?;

    let index_text = fs::read_to_string(&index_path).context("failed to read asset index")?;
    let index_json: Value =
        serde_json::from_str(&index_text).context("failed to parse asset index")?;
    let objects = index_json
        .get("objects")
        .and_then(|o| o.as_object())
        .context("asset index missing objects")?;

    let hashes: Vec<(String, u64)> = objects
        .values()
        .filter_map(|v| {
            let hash = v.get("hash")?.as_str()?.to_string();
            let size = v.get("size").and_then(|s| s.as_u64()).unwrap_or(0);
            Some((hash, size))
        })
        .collect();
    let total_assets = hashes.len();
    let hashes = Arc::new(hashes);
    let next = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicUsize::new(0));
    let failed = Arc::new(AtomicBool::new(false));
    let workers = 16.min(total_assets.max(1));
    let mut handles = Vec::with_capacity(workers);
    for _ in 0..workers {
        let hashes = hashes.clone();
        let assets_dir = assets_dir.clone();
        let progress = progress.clone();
        let next = next.clone();
        let done = done.clone();
        let failed = failed.clone();
        let cancel = cancel.clone();
        handles.push(std::thread::spawn(move || -> Result<()> {
            loop {
                if failed.load(Ordering::Relaxed) {
                    return Ok(());
                }
                if cancel.load(Ordering::Relaxed) {
                    failed.store(true, Ordering::Relaxed);
                    bail!("install cancelled");
                }
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some((hash, size)) = hashes.get(i) else {
                    return Ok(());
                };
                if hash.len() < 2 {
                    continue;
                }
                let prefix = &hash[0..2];
                let url = format!("https://resources.download.minecraft.net/{prefix}/{hash}");
                let dest = assets_dir.join("objects").join(prefix).join(hash);
                let size = if *size > 0 { Some(*size) } else { None };
                if let Err(e) = download_verified(&url, &dest, Some(hash), size) {
                    failed.store(true, Ordering::Relaxed);
                    return Err(e);
                }
                let d = done.fetch_add(1, Ordering::Relaxed) + 1;
                if d.is_multiple_of(100) {
                    set_progress(&progress, format!("Assets {d}/{total_assets}..."));
                }
            }
        }));
    }
    let mut first_err: Option<anyhow::Error> = None;
    for h in handles {
        match h.join() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
            Err(_) => {
                if first_err.is_none() {
                    first_err = Some(anyhow::anyhow!("asset download thread panicked"));
                }
            }
        }
    }
    if let Some(e) = first_err {
        return Err(e);
    }

    set_progress(&progress, "Install complete.".to_string());

    let mut cp_entries: Vec<PathBuf> = libs
        .iter()
        .map(|a| libraries_dir.join(&a.path))
        .collect();
    cp_entries.push(client_path);
    let classpath = cp_entries
        .iter()
        .map(|p| p.to_string_lossy().to_string())
        .collect::<Vec<_>>()
        .join(CP_SEP);

    Ok(LaunchPlan {
        version_id: meta.id.clone(),
        java: "java".to_string(),
        memory_mb: 2048,
        jvm_extra: String::new(),
        fullscreen: false,
        main_class: meta.main_class.clone(),
        classpath,
        game_dir,
        assets_dir,
        asset_index: meta.asset_index.id.clone(),
        libraries_dir,
        // Offline placeholder; main replaces these when a session is available.
        username: "Player".to_string(),
        uuid: "00000000-0000-0000-0000-000000000000".to_string(),
        access_token: "0".to_string(),
        user_type: "legacy".to_string(),
        arguments: meta.arguments.clone(),
        minecraft_arguments: meta.minecraft_arguments.clone(),
        width: 854,
        height: 480,
        join: None,
    })
}

/// Replaces `${name}` placeholders in launcher arguments.
pub fn subst(input: &str, vars: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find("${") {
        out.push_str(&rest[..start]);
        let after = &rest[start + 2..];
        match after.find('}') {
            Some(end) => {
                let key = &after[..end];
                match vars.get(key) {
                    Some(value) => out.push_str(value),
                    None => out.push_str(&rest[start..start + 2 + end + 1]),
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push_str(&rest[start..]);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

fn expand_values(values: &[Value], vars: &HashMap<String, String>) -> Vec<String> {
    let mut out = Vec::new();
    for value in values {
        match value {
            Value::String(s) => out.push(subst(s, vars)),
            Value::Object(obj) => {
                let rules: Vec<Rule> = obj
                    .get("rules")
                    .and_then(|r| serde_json::from_value(r.clone()).ok())
                    .unwrap_or_default();
                if !rules_allow(&rules) {
                    continue;
                }
                match obj.get("value") {
                    Some(Value::String(s)) => out.push(subst(s, vars)),
                    Some(Value::Array(items)) => {
                        for item in items {
                            if let Some(s) = item.as_str() {
                                out.push(subst(s, vars));
                            }
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

fn split_legacy(arguments: &str) -> Vec<String> {
    arguments
        .split_whitespace()
        .map(str::to_string)
        .collect()
}

/// Where a launch goes straight to after loading.
#[derive(Debug, Clone)]
pub enum Join {
    Server(String),
    /// Folder name in `saves`.
    World(String),
}

/// Minecraft 1.20 and later use Quick Play; older versions take `--server`.
fn join_args(address: &str, arguments: Option<&Arguments>) -> Vec<String> {
    let quick_play = arguments.is_some_and(|a| {
        a.game.iter().any(|v| v.to_string().contains("--quickPlayMultiplayer"))
    });
    if quick_play {
        return vec!["--quickPlayMultiplayer".to_string(), address.trim().to_string()];
    }
    let Ok((host, port)) = crate::ping::parse_address(address) else {
        return Vec::new();
    };
    let mut args = vec!["--server".to_string(), host];
    if let Some(port) = port {
        args.extend(["--port".to_string(), port.to_string()]);
    }
    args
}

pub fn launch(plan: &LaunchPlan) -> Result<Child> {
    let natives_dir = plan.game_dir.join("natives");
    fs::create_dir_all(&natives_dir).context("failed to create natives dir")?;

    let mut vars = HashMap::new();
    vars.insert("classpath".to_string(), plan.classpath.clone());
    vars.insert("classpath_separator".to_string(), CP_SEP.to_string());
    vars.insert(
        "library_directory".to_string(),
        plan.libraries_dir.to_string_lossy().to_string(),
    );
    vars.insert(
        "natives_directory".to_string(),
        natives_dir.to_string_lossy().to_string(),
    );
    vars.insert("launcher_name".to_string(), "astryx".to_string());
    vars.insert(
        "launcher_version".to_string(),
        env!("CARGO_PKG_VERSION").to_string(),
    );
    vars.insert("auth_player_name".to_string(), plan.username.clone());
    vars.insert("version_name".to_string(), plan.version_id.clone());
    vars.insert(
        "game_directory".to_string(),
        plan.game_dir.to_string_lossy().to_string(),
    );
    vars.insert(
        "assets_root".to_string(),
        plan.assets_dir.to_string_lossy().to_string(),
    );
    vars.insert("assets_index_name".to_string(), plan.asset_index.clone());
    vars.insert("auth_uuid".to_string(), plan.uuid.clone());
    vars.insert("auth_access_token".to_string(), plan.access_token.clone());
    vars.insert("auth_xuid".to_string(), String::new());
    vars.insert("clientid".to_string(), String::new());
    vars.insert("user_type".to_string(), plan.user_type.clone());
    vars.insert("version_type".to_string(), "release".to_string());
    vars.insert("resolution_width".to_string(), plan.width.to_string());
    vars.insert("resolution_height".to_string(), plan.height.to_string());

    let (jvm_args, game_args) = match &plan.arguments {
        Some(args) => (expand_values(&args.jvm, &vars), expand_values(&args.game, &vars)),
        None => (
            Vec::new(),
            split_legacy(plan.minecraft_arguments.as_deref().unwrap_or("")),
        ),
    };

    let has_classpath = jvm_args
        .iter()
        .any(|a| a == "-cp" || a == "-classpath" || a.starts_with("-cp="));
    let has_library_path = jvm_args
        .iter()
        .any(|a| a.starts_with("-Djava.library.path"));

    let mut cmd = Command::new(&plan.java);
    crate::java::quiet(&mut cmd);
    cmd.arg("-Xms512M")
        .arg(format!("-Xmx{}M", plan.memory_mb.clamp(512, 16384)))
        .arg("-XX:+UseG1GC")
        .arg("-XX:+UnlockExperimentalVMOptions")
        .arg("-XX:G1NewSizePercent=20")
        .arg("-XX:G1ReservePercent=20")
        .arg("-XX:MaxGCPauseMillis=50")
        .arg("-XX:G1HeapRegionSize=32M");
    cmd.args(&jvm_args);
    if !plan.jvm_extra.trim().is_empty() {
        for arg in plan.jvm_extra.split_whitespace() {
            cmd.arg(arg);
        }
    }
    if !has_classpath {
        cmd.arg("-cp").arg(&plan.classpath);
    }
    if !has_library_path {
        cmd.arg(format!("-Djava.library.path={}", natives_dir.display()));
    }
    cmd.arg(&plan.main_class);
    let mut game_args = game_args;
    if plan.fullscreen {
        game_args.push("--fullscreen".to_string());
    }
    match &plan.join {
        Some(Join::Server(address)) => game_args.extend(join_args(address, plan.arguments.as_ref())),
        // Quick Play; every version Astryx offers has it.
        Some(Join::World(name)) => game_args.extend(["--quickPlaySingleplayer".to_string(), name.clone()]),
        None => {}
    }
    cmd.args(&game_args);
    cmd.current_dir(&plan.game_dir);

    let child = cmd.spawn().context("failed to launch java")?;
    Ok(child)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_args_match_the_version() {
        let modern = Arguments {
            game: vec![serde_json::json!({"value": ["--quickPlayMultiplayer", "${quickPlayMultiplayer}"]})],
            jvm: Vec::new(),
        };
        assert_eq!(join_args("a.net:1", Some(&modern)), ["--quickPlayMultiplayer", "a.net:1"]);
        assert_eq!(join_args("a.net:1", None), ["--server", "a.net", "--port", "1"]);
        assert_eq!(join_args("a.net", None), ["--server", "a.net"]);
    }
    use std::time::{Duration, Instant};

    /// Manual end-to-end check: installs 1.21.11, spawns the real Java client, and
    /// verifies it is still alive after loading. Opens a game window.
    // try_wait reaps the child when it exits on its own.
    #[allow(clippy::zombie_processes)]
    #[test]
    #[ignore = "launches the real game window (needs a display, Java 21+, and network)"]
    fn live_launch_1_21_11() {
        let _ = fs::remove_file("/tmp/nebula-launch-ready");
        let manifest = crate::mojang::VersionManifest::fetch().expect("manifest");
        let entry = manifest
            .versions
            .iter()
            .find(|v| v.id == "1.21.11")
            .expect("1.21.11 in manifest");
        let json = fetch_version_json(entry).expect("version json");
        let meta = version_meta_from_json(&json).expect("version meta");
        let progress = Arc::new(Mutex::new(String::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        let mut plan = install_into(&meta, &meta.id.clone(), progress, cancel).expect("install");
        eprintln!("install complete: {}", meta.id);

        match crate::auth::load_session() {
            Ok(Some(session)) => match crate::auth::ensure_valid(&session) {
                Ok(session) => {
                    plan.user_type = crate::auth::user_type(&session).to_string();
                    plan.username = session.name;
                    plan.uuid = session.uuid;
                    plan.access_token = session.access_token;
                    eprintln!("using account {}", plan.username);
                }
                Err(e) => eprintln!("auth refresh failed, using offline profile: {e:#}"),
            },
            Ok(None) => eprintln!("no saved account, using offline profile"),
            Err(e) => eprintln!("session load failed, using offline profile: {e:#}"),
        }

        plan.java = "java".to_string();
        plan.memory_mb = 2048;
        let mut child = launch(&plan).expect("spawn java");
        eprintln!("LIVE_LAUNCH_READY pid={}", child.id());
        let _ = fs::write("/tmp/nebula-launch-ready", child.id().to_string());

        let start = Instant::now();
        let mut alive_at_15 = false;
        let mut clean_exit = false;
        while start.elapsed() < Duration::from_secs(35) {
            std::thread::sleep(Duration::from_secs(1));
            if start.elapsed() >= Duration::from_secs(15) {
                alive_at_15 = true;
            }
            if let Ok(Some(status)) = child.try_wait() {
                if status.success() {
                    // Someone closed the window; that is a successful launch.
                    eprintln!("game closed cleanly after {:?}", start.elapsed());
                    clean_exit = true;
                    break;
                }
                panic!("game exited after {:?} with {status}", start.elapsed());
            }
        }
        if !clean_exit {
            let _ = child.kill();
            let _ = child.wait();
        }
        assert!(alive_at_15, "game did not stay running past 15s");
        eprintln!("LIVE_LAUNCH_OK");
    }
}
