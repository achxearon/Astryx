use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

const MODRINTH_API: &str = "https://api.modrinth.com/v2";
const MANIFEST_FILE: &str = "nebula-mods.json";

/// Pack types that live in their own folder and are not tied to a loader.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackKind {
    Resource,
    Shader,
}

impl PackKind {
    pub fn dir(self) -> &'static str {
        match self {
            PackKind::Resource => "resourcepacks",
            PackKind::Shader => "shaderpacks",
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            PackKind::Resource => "resource packs",
            PackKind::Shader => "shader packs",
        }
    }

    pub fn singular(self) -> &'static str {
        match self {
            PackKind::Resource => "Resource pack",
            PackKind::Shader => "Shader pack",
        }
    }

    fn project_type(self) -> &'static str {
        match self {
            PackKind::Resource => "resourcepack",
            PackKind::Shader => "shader",
        }
    }

    fn manifest_file(self) -> &'static str {
        match self {
            PackKind::Resource => "nebula-resourcepacks.json",
            PackKind::Shader => "nebula-shaderpacks.json",
        }
    }
}

#[derive(Debug, Deserialize, Clone)]
pub struct SearchResponse {
    pub hits: Vec<ProjectHit>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct ProjectHit {
    pub project_id: String,
    #[allow(dead_code)]
    pub slug: String,
    pub title: String,
    pub description: String,
    #[allow(dead_code)]
    pub downloads: u64,
    #[serde(default)]
    pub icon_url: Option<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Version {
    pub id: String,
    pub project_id: String,
    pub version_number: String,
    pub files: Vec<VersionFile>,
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
    #[serde(default)]
    #[allow(dead_code)]
    pub loaders: Vec<String>,
}

#[derive(Debug, Deserialize, Clone)]
pub struct VersionFile {
    pub url: String,
    pub filename: String,
    pub primary: bool,
}

#[derive(Debug, Deserialize, Clone)]
pub struct Dependency {
    #[serde(default)]
    pub version_id: Option<String>,
    #[serde(default)]
    pub project_id: Option<String>,
    #[serde(default)]
    pub dependency_type: String,
}

#[derive(Debug, Deserialize)]
struct ProjectInfo {
    title: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, Default)]
pub struct ModEntry {
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub version_id: String,
    #[serde(default)]
    pub version_number: String,
    #[serde(default)]
    pub file: String,
    #[serde(default)]
    pub name: String,
    /// True when installed directly by the user, false for required dependencies.
    #[serde(default = "default_true")]
    pub explicit: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Serialize, Deserialize, Default)]
pub struct ModManifest {
    #[serde(default)]
    pub mods: Vec<ModEntry>,
}

#[derive(Clone, Debug)]
pub struct UpdateInfo {
    #[allow(dead_code)]
    pub version_id: String,
    pub version_number: String,
}

fn client() -> Result<reqwest::blocking::Client> {
    Ok(crate::launch::shared_client().clone())
}

fn set_progress(progress: &Mutex<String>, msg: String) {
    if let Ok(mut p) = progress.lock() {
        *p = msg;
    }
}

fn loader_tags(loader: &str) -> Vec<&'static str> {
    match loader {
        "Fabric" => vec!["fabric"],
        "Quilt" => vec!["quilt", "fabric"],
        "NeoForge" => vec!["neoforge"],
        "Forge" => vec!["forge"],
        _ => Vec::new(),
    }
}

fn loader_json(loader: &str) -> Option<String> {
    let tags = loader_tags(loader);
    if tags.is_empty() {
        return None;
    }
    Some(Value::Array(tags.iter().map(|t| json!(t)).collect()).to_string())
}

fn loader_facet(loader: &str) -> Option<Value> {
    let tags = loader_tags(loader);
    if tags.is_empty() {
        return None;
    }
    Some(Value::Array(
        tags.iter().map(|tag| json!(format!("categories:{tag}"))).collect(),
    ))
}

pub fn search(
    query: &str,
    game_version: &str,
    loader: &str,
    limit: u32,
    offset: u32,
) -> Result<Vec<ProjectHit>> {
    search_type("mod", query, Some(game_version), loader_facet(loader), limit, offset)
}

/// Modpacks carry their own Minecraft version and loader, so no filter applies.
pub fn search_modpacks(query: &str, limit: u32, offset: u32) -> Result<Vec<ProjectHit>> {
    search_type("modpack", query, None, None, limit, offset)
}

/// Packs are not tied to a loader, so Vanilla instances can use them too.
pub fn search_packs(kind: PackKind, query: &str, game_version: &str, limit: u32, offset: u32) -> Result<Vec<ProjectHit>> {
    search_type(kind.project_type(), query, Some(game_version), None, limit, offset)
}

fn search_type(
    project_type: &str,
    query: &str,
    game_version: Option<&str>,
    loader_facet: Option<Value>,
    limit: u32,
    offset: u32,
) -> Result<Vec<ProjectHit>> {
    let mut facets = vec![json!([format!("project_type:{project_type}")])];
    if let Some(game_version) = game_version {
        facets.push(json!([format!("versions:{game_version}")]));
    }
    if let Some(facet) = loader_facet {
        facets.push(facet);
    }
    let facets = Value::Array(facets).to_string();
    let limit = limit.to_string();
    let client = client()?;
    let resp = client
        .get(format!("{MODRINTH_API}/search"))
        .query(&[
            ("query", query),
            ("facets", facets.as_str()),
            ("limit", limit.as_str()),
            ("offset", offset.to_string().as_str()),
            // With no search text, list the most downloaded projects.
            ("index", if query.is_empty() { "downloads" } else { "relevance" }),
        ])
        .send()
        .context("modrinth search request failed")?
        .error_for_status()
        .context("modrinth search returned an error")?;
    let body: SearchResponse = resp.json().context("failed to parse modrinth search")?;
    Ok(body.hits)
}

pub fn project_versions(
    project_id: &str,
    game_version: &str,
    loader: &str,
) -> Result<Vec<Version>> {
    let game_versions = json!([game_version]).to_string();
    let loaders = loader_json(loader);
    let client = client()?;
    let mut request = client
        .get(format!("{MODRINTH_API}/project/{project_id}/version"))
        .query(&[("game_versions", game_versions.as_str())]);
    if let Some(loaders) = &loaders {
        request = request.query(&[("loaders", loaders.as_str())]);
    }
    let resp = request
        .send()
        .context("modrinth versions request failed")?
        .error_for_status()
        .context("modrinth versions returned an error")?;
    resp.json().context("failed to parse modrinth versions")
}

/// Download link of the newest `.mrpack` of a modpack project.
pub fn modpack_download(project_id: &str, pick: Option<&str>) -> Result<String> {
    if let Some(id) = pick {
        return pick_mrpack(&[version_by_id(id)?])
            .context("this version has no downloadable .mrpack file");
    }
    let client = client()?;
    let versions: Vec<Version> = client
        .get(format!("{MODRINTH_API}/project/{project_id}/version"))
        .send()
        .context("modrinth versions request failed")?
        .error_for_status()
        .context("modrinth versions returned an error")?
        .json()
        .context("failed to parse modrinth versions")?;
    pick_mrpack(&versions).context("this modpack has no downloadable .mrpack file")
}

/// Versions come newest first; the first one with an `.mrpack` file wins.
fn pick_mrpack(versions: &[Version]) -> Option<String> {
    versions.iter().find_map(|v| {
        let is_pack = |f: &&VersionFile| f.filename.to_ascii_lowercase().ends_with(".mrpack");
        v.files
            .iter()
            .filter(is_pack)
            .find(|f| f.primary)
            .or_else(|| v.files.iter().find(is_pack))
            .map(|f| f.url.clone())
    })
}

fn version_by_id(version_id: &str) -> Result<Version> {
    let client = client()?;
    let resp = client
        .get(format!("{MODRINTH_API}/version/{version_id}"))
        .send()
        .context("failed to fetch mod version")?
        .error_for_status()
        .context("mod version request returned an error")?;
    resp.json().context("failed to parse mod version")
}

fn latest_compatible(project_id: &str, game_version: &str, loader: &str) -> Result<Version> {
    project_versions(project_id, game_version, loader)?
        .into_iter()
        .next()
        .with_context(|| {
            format!("no compatible version of {project_id} for Minecraft {game_version} ({loader})")
        })
}

fn project_title(client: &reqwest::blocking::Client, project_id: &str) -> Option<String> {
    let resp = client
        .get(format!("{MODRINTH_API}/project/{project_id}"))
        .send()
        .ok()?
        .error_for_status()
        .ok()?;
    let info: ProjectInfo = resp.json().ok()?;
    Some(info.title)
}

fn primary_file(version: &Version) -> Result<&VersionFile> {
    version
        .files
        .iter()
        .find(|f| f.primary)
        .or_else(|| version.files.first())
        .context("mod version has no downloadable files")
}

thread_local! {
    static CANCEL: std::cell::RefCell<Option<Arc<AtomicBool>>> = const { std::cell::RefCell::new(None) };
}

/// Makes the downloads on this thread stop once `flag` is set.
pub fn watch_cancel(flag: Arc<AtomicBool>) {
    CANCEL.with(|c| *c.borrow_mut() = Some(flag));
}

pub fn cancel_requested() -> bool {
    CANCEL.with(|c| c.borrow().as_ref().is_some_and(|f| f.load(Ordering::Relaxed)))
}

fn download(client: &reqwest::blocking::Client, file: &VersionFile, mods_dir: &Path) -> Result<()> {
    fs::create_dir_all(mods_dir).context("failed to create the install folder")?;
    let dest = mods_dir.join(&file.filename);
    let bytes = client
        .get(&file.url)
        .send()
        .with_context(|| format!("failed to download {}", file.filename))?
        .error_for_status()
        .context("mod download returned an error")?
        .bytes()
        .context("failed to read mod bytes")?;
    if cancel_requested() {
        bail!("install cancelled");
    }
    fs::write(&dest, &bytes).context("failed to write mod file")
}

fn manifest_path(instance: &Path) -> std::path::PathBuf {
    instance.join(MANIFEST_FILE)
}

fn read_manifest(path: std::path::PathBuf) -> ModManifest {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default()
}

pub fn load_manifest(instance: &Path) -> ModManifest {
    read_manifest(manifest_path(instance))
}

/// Packs installed through Nebula (kept apart from the mod manifest).
pub fn load_pack_manifest(kind: PackKind, instance: &Path) -> ModManifest {
    read_manifest(instance.join(kind.manifest_file()))
}

pub fn save_pack_manifest(kind: PackKind, instance: &Path, manifest: &ModManifest) -> Result<()> {
    let text = serde_json::to_string_pretty(manifest).context("failed to encode pack manifest")?;
    fs::write(instance.join(kind.manifest_file()), text).context("failed to write pack manifest")
}

/// Records a pack in the manifest, replacing an older install of the same project.
/// Returns the file name of the replaced pack when it differs from the new one.
pub fn record_pack(kind: PackKind, instance: &Path, entry: ModEntry) -> Result<Option<String>> {
    let _guard = manifest_guard();
    let mut manifest = load_pack_manifest(kind, instance);
    let mut stale = None;
    if let Some(pos) = manifest.mods.iter().position(|m| m.project_id == entry.project_id) {
        let old = manifest.mods.remove(pos);
        if old.file != entry.file {
            stale = Some(old.file);
        }
    }
    manifest.mods.push(entry);
    manifest.mods.sort_by_key(|a| a.name.to_lowercase());
    save_pack_manifest(kind, instance, &manifest)?;
    Ok(stale)
}

/// Installs a pack into its folder: version `pick`, or the newest compatible one.
pub fn install_pack(
    kind: PackKind,
    project_id: &str,
    title: &str,
    game_version: &str,
    instance: &Path,
    progress: &Mutex<String>,
    pick: Option<&str>,
) -> Result<ModEntry> {
    let client = client()?;
    let version = match pick {
        Some(id) => version_by_id(id)?,
        None => latest_compatible(project_id, game_version, "Vanilla")?,
    };
    let file = primary_file(&version)?.clone();
    set_progress(progress, format!("Installing {title}..."));
    let dir = instance.join(kind.dir());
    download(&client, &file, &dir)?;
    let entry = ModEntry {
        project_id: project_id.to_string(),
        version_id: version.id.clone(),
        version_number: version.version_number.clone(),
        file: file.filename.clone(),
        name: title.to_string(),
        explicit: true,
    };
    if let Some(old) = record_pack(kind, instance, entry.clone())? {
        let _ = fs::remove_file(dir.join(old));
    }
    Ok(entry)
}

/// Drops a deleted pack file from the manifest.
pub fn forget_pack(kind: PackKind, instance: &Path, file: &str) -> Result<()> {
    let _guard = manifest_guard();
    let mut manifest = load_pack_manifest(kind, instance);
    let before = manifest.mods.len();
    manifest.mods.retain(|m| m.file != file);
    if manifest.mods.len() != before {
        save_pack_manifest(kind, instance, &manifest)?;
    }
    Ok(())
}

/// Serialises manifest read-modify-write cycles so installs running in
/// parallel do not overwrite each other's entries.
static MANIFEST_LOCK: Mutex<()> = Mutex::new(());

fn manifest_guard() -> std::sync::MutexGuard<'static, ()> {
    MANIFEST_LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Merges the entries of one finished install into the manifest on disk.
/// `promoted` lists projects that were already installed and are now explicit.
pub fn commit_entries(instance: &Path, installed: &[ModEntry], promoted: &[String]) -> Result<()> {
    let _guard = manifest_guard();
    let mut manifest = load_manifest(instance);
    for pid in promoted {
        if let Some(entry) = manifest.mods.iter_mut().find(|m| &m.project_id == pid) {
            entry.explicit = true;
        }
    }
    for entry in installed {
        let mut entry = entry.clone();
        if let Some(pos) = manifest.mods.iter().position(|m| m.project_id == entry.project_id) {
            let old = manifest.mods.remove(pos);
            entry.explicit = entry.explicit || old.explicit;
        }
        manifest.mods.push(entry);
    }
    manifest.mods.sort_by_key(|a| a.name.to_lowercase());
    save_manifest(instance, &manifest)
}

pub fn set_progress_pub(progress: &Mutex<String>, msg: String) {
    set_progress(progress, msg);
}

fn save_manifest(instance: &Path, manifest: &ModManifest) -> Result<()> {
    let text = serde_json::to_string_pretty(manifest).context("failed to encode mod manifest")?;
    fs::write(manifest_path(instance), text).context("failed to write mod manifest")
}

/// Matches the manifest to the mods folder, so jars deleted or renamed
/// outside the launcher do not linger.
fn sync_manifest(instance: &Path) -> ModManifest {
    let _guard = manifest_guard();
    let mut manifest = load_manifest(instance);
    let dir = instance.join("mods");
    let mut changed = false;
    manifest.mods.retain_mut(|m| {
        // Keep the entry when the file system cannot be read.
        if dir.join(&m.file).try_exists().unwrap_or(true) {
            return true;
        }
        changed = true;
        let other = match m.file.strip_suffix(".disabled") {
            Some(enabled) => enabled.to_string(),
            None => format!("{}.disabled", m.file),
        };
        let renamed = dir.join(&other).exists();
        if renamed {
            m.file = other;
        }
        renamed
    });
    if changed {
        // A failed write only means the next refresh repeats the work.
        let _ = save_manifest(instance, &manifest);
    }
    manifest
}

/// Manifest entries plus any jars dropped in manually.
pub fn installed_entries(instance: &Path) -> Vec<ModEntry> {
    let mut manifest = sync_manifest(instance);
    let known: HashSet<String> = manifest.mods.iter().map(|m| m.file.clone()).collect();
    if let Ok(entries) = fs::read_dir(instance.join("mods")) {
        for entry in entries.filter_map(|e| e.ok()) {
            let name = entry.file_name().to_string_lossy().to_string();
            if (name.ends_with(".jar") || name.ends_with(".jar.disabled")) && !known.contains(&name) {
                manifest.mods.push(ModEntry {
                    file: name.clone(),
                    name,
                    ..Default::default()
                });
            }
        }
    }
    manifest
        .mods
        .sort_by_key(|a| a.name.to_lowercase());
    manifest.mods
}

/// Enables or disables a mod by renaming its jar to/from `<file>.disabled`.
/// Returns the new file name.
pub fn set_mod_enabled(instance: &Path, file: &str, enabled: bool) -> Result<String> {
    let new_name = if enabled {
        file.strip_suffix(".disabled").unwrap_or(file).to_string()
    } else if file.ends_with(".disabled") {
        file.to_string()
    } else {
        format!("{file}.disabled")
    };
    if new_name == file {
        return Ok(new_name);
    }
    let dir = instance.join("mods");
    fs::rename(dir.join(file), dir.join(&new_name))
        .with_context(|| format!("failed to rename {file}"))?;
    let mut manifest = load_manifest(instance);
    for entry in manifest.mods.iter_mut() {
        if entry.file == file {
            entry.file = new_name.clone();
        }
    }
    save_manifest(instance, &manifest)?;
    Ok(new_name)
}

pub fn remove_mod(instance: &Path, file: &str) -> Result<()> {
    let path = instance.join("mods").join(file);
    if path.exists() {
        fs::remove_file(&path).with_context(|| format!("failed to delete {file}"))?;
    }
    let mut manifest = load_manifest(instance);
    manifest.mods.retain(|m| m.file != file);
    save_manifest(instance, &manifest)
}

/// Installs a mod and its required dependencies. Returns the installed entries.
pub fn install_with_dependencies(
    project_id: &str,
    title: &str,
    game_version: &str,
    loader: &str,
    instance: &Path,
    progress: &Mutex<String>,
    pick: Option<&str>,
) -> Result<Vec<ModEntry>> {
    if loader_tags(loader).is_empty() {
        bail!("Select Fabric, Quilt, NeoForge or Forge to install mods.");
    }
    let mods_dir = instance.join("mods");
    fs::create_dir_all(&mods_dir).context("failed to create mods dir")?;
    let client = client()?;
    let mut manifest = load_manifest(instance);
    let mut installed: Vec<ModEntry> = Vec::new();
    let mut promoted: Vec<String> = Vec::new();
    let mut visited: HashSet<String> = HashSet::new();

    // (project id, pinned version id, display name, explicitly requested); a missing
    // project id is resolved from the version.
    let mut queue: Vec<(Option<String>, Option<String>, String, bool)> =
        vec![(Some(project_id.to_string()), pick.map(str::to_string), title.to_string(), true)];

    while let Some((queued_project, version_id, name, mut explicit)) = queue.pop() {
        if cancel_requested() {
            break;
        }
        let version = match (&queued_project, &version_id) {
            (_, Some(vid)) => version_by_id(vid)?,
            (Some(pid), None) => latest_compatible(pid, game_version, loader)?,
            (None, None) => continue,
        };
        let pid = queued_project.unwrap_or_else(|| version.project_id.clone());
        if !visited.insert(pid.clone()) {
            continue;
        }

        if manifest
            .mods
            .iter()
            .any(|m| m.project_id == pid && m.version_id == version.id && mods_dir.join(&m.file).exists())
        {
            // Already installed; keep it marked as explicit if requested, then walk deps.
            if explicit {
                if let Some(entry) = manifest.mods.iter_mut().find(|m| m.project_id == pid) {
                    entry.explicit = true;
                }
                promoted.push(pid.clone());
            }
            enqueue_dependencies(&version, &mut queue);
            continue;
        }

        let display_name = if name.is_empty() {
            project_title(&client, &pid).unwrap_or_else(|| pid.clone())
        } else {
            name
        };

        let file = primary_file(&version)?.clone();
        set_progress(progress, format!("Installing {display_name}..."));
        if let Err(e) = download(&client, &file, &mods_dir) {
            if cancel_requested() {
                break;
            }
            return Err(e);
        }

        let mut file_name = file.filename.clone();
        if let Some(old) = manifest.mods.iter().position(|m| m.project_id == pid) {
            let old_entry = manifest.mods.remove(old);
            if old_entry.file != file.filename {
                let old_path = mods_dir.join(&old_entry.file);
                if old_path.exists() {
                    let _ = fs::remove_file(old_path);
                }
            }
            // Never downgrade an explicitly installed mod to a dependency.
            if old_entry.explicit {
                explicit = true;
            }
            // An update leaves a disabled mod disabled.
            if old_entry.file.ends_with(".disabled") {
                let off = format!("{file_name}.disabled");
                fs::rename(mods_dir.join(&file_name), mods_dir.join(&off))
                    .with_context(|| format!("failed to disable {file_name}"))?;
                file_name = off;
            }
        }

        let entry = ModEntry {
            project_id: pid.clone(),
            version_id: version.id.clone(),
            version_number: version.version_number.clone(),
            file: file_name,
            name: display_name,
            explicit,
        };
        manifest.mods.push(entry.clone());
        installed.push(entry);
        enqueue_dependencies(&version, &mut queue);
    }

    commit_entries(instance, &installed, &promoted)?;
    Ok(installed)
}

fn enqueue_dependencies(
    version: &Version,
    queue: &mut Vec<(Option<String>, Option<String>, String, bool)>,
) {
    for dependency in &version.dependencies {
        if dependency.dependency_type != "required" {
            continue;
        }
        match (&dependency.project_id, &dependency.version_id) {
            (Some(pid), version_id) => queue.push((
                Some(pid.clone()),
                version_id.clone(),
                String::new(),
                false,
            )),
            (None, Some(vid)) => queue.push((None, Some(vid.clone()), String::new(), false)),
            (None, None) => {}
        }
    }
}

/// Matches jars added by hand to Modrinth by their SHA-1 and records them in
/// the manifest, so they can be updated like any other mod.
pub fn identify_local(instance: &Path) -> Result<()> {
    let hashes: Vec<(String, ModEntry)> = installed_entries(instance)
        .into_iter()
        .filter(|m| m.project_id.is_empty())
        .filter_map(|m| Some((crate::modicons::sha1_file(&instance.join("mods").join(&m.file))?, m)))
        .collect();
    if hashes.is_empty() {
        return Ok(());
    }
    let keys: Vec<&str> = hashes.iter().map(|(hash, _)| hash.as_str()).collect();
    let found: Value = client()?
        .post("https://api.modrinth.com/v2/version_files")
        .json(&json!({ "hashes": keys, "algorithm": "sha1" }))
        .send()
        .context("could not reach Modrinth")?
        .error_for_status()
        .context("Modrinth rejected the file lookup")?
        .json()
        .context("unreadable file lookup")?;
    let mut entries = Vec::new();
    for (hash, mut entry) in hashes {
        let version = &found[&hash];
        let (Some(project), Some(id)) = (version["project_id"].as_str(), version["id"].as_str()) else {
            continue;
        };
        // A second copy of the same project stays a local file.
        if entries.iter().any(|e: &ModEntry| e.project_id == project)
            || load_manifest(instance).mods.iter().any(|e| e.project_id == project)
        {
            continue;
        }
        entry.project_id = project.to_string();
        entry.version_id = id.to_string();
        entry.version_number = version["version_number"].as_str().unwrap_or_default().to_string();
        entry.name = project_title(&client()?, project).unwrap_or_else(|| entry.file.clone());
        entry.explicit = true;
        entries.push(entry);
    }
    commit_entries(instance, &entries, &[])
}

/// Returns (project id, latest update) for installed mods that have newer versions.
pub fn check_updates(
    entries: &[ModEntry],
    game_version: &str,
    loader: &str,
    progress: &Mutex<String>,
) -> Result<Vec<(String, UpdateInfo)>> {
    let mut out = Vec::new();
    for entry in entries {
        if entry.project_id.is_empty()
            || entry.project_id.starts_with(crate::curseforge::ID_PREFIX)
        {
            continue;
        }
        set_progress(
            progress,
            format!("Checking updates for {}...", entry.name),
        );
        match project_versions(&entry.project_id, game_version, loader) {
            Ok(versions) => {
                if let Some(latest) = versions.first() {
                    if latest.id != entry.version_id {
                        out.push((
                            entry.project_id.clone(),
                            UpdateInfo {
                                version_id: latest.id.clone(),
                                version_number: latest.version_number.clone(),
                            },
                        ));
                    }
                }
            }
            Err(e) => {
                set_progress(progress, format!("Update check failed for {}: {e}", entry.name));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    fn version(files: &[(&str, bool)]) -> Version {
        let files: Vec<Value> = files
            .iter()
            .map(|(name, primary)| json!({ "url": format!("https://cdn/{name}"), "filename": name, "primary": primary }))
            .collect();
        serde_json::from_value(json!({ "id": "v", "project_id": "p", "version_number": "1", "files": files })).unwrap()
    }

    #[test]
    fn picks_the_newest_mrpack() {
        let versions = [
            version(&[("readme.txt", true)]),
            version(&[("Pack-2.zip", false), ("Pack-2.MRPACK", false), ("Pack-2-alt.mrpack", true)]),
            version(&[("Pack-1.mrpack", true)]),
        ];
        // The first version has no pack file; the second has, and its primary one wins.
        assert_eq!(pick_mrpack(&versions).as_deref(), Some("https://cdn/Pack-2-alt.mrpack"));
        assert_eq!(pick_mrpack(&versions[2..]).as_deref(), Some("https://cdn/Pack-1.mrpack"));
        assert_eq!(pick_mrpack(&versions[..1]), None);
        assert_eq!(pick_mrpack(&[]), None);
    }

    #[test]
    fn loader_tags_and_facets() {
        assert_eq!(loader_tags("Fabric"), vec!["fabric"]);
        assert_eq!(loader_tags("Quilt"), vec!["quilt", "fabric"]);
        assert!(loader_facet("Vanilla").is_none());

        let facet = loader_facet("Forge").expect("forge facet");
        let values = facet.as_array().expect("array");
        assert!(values.iter().any(|v| v == "categories:forge"));
    }

    #[test]
    fn required_dependencies_are_queued() {
        let version = Version {
            id: "v1".into(),
            project_id: "main".into(),
            version_number: "1.0".into(),
            files: Vec::new(),
            dependencies: vec![
                Dependency {
                    version_id: Some("pinned".into()),
                    project_id: Some("dep-a".into()),
                    dependency_type: "required".into(),
                },
                Dependency {
                    version_id: None,
                    project_id: Some("dep-b".into()),
                    dependency_type: "optional".into(),
                },
                Dependency {
                    version_id: Some("orphan".into()),
                    project_id: None,
                    dependency_type: "required".into(),
                },
            ],
            loaders: vec!["fabric".into()],
        };
        let mut queue = Vec::new();
        enqueue_dependencies(&version, &mut queue);
        assert_eq!(queue.len(), 2);
        assert!(queue.iter().any(|(p, v, _, explicit)| p.as_deref() == Some("dep-a") && v.as_deref() == Some("pinned") && !explicit));
        assert!(queue.iter().any(|(p, v, _, _)| p.is_none() && v.as_deref() == Some("orphan")));
        assert!(!queue.iter().any(|(p, _, _, _)| p.as_deref() == Some("dep-b")));
    }

    #[test]
    fn pack_manifest_replaces_older_file_of_same_project() {
        let dir = std::env::temp_dir().join(format!("nebula-pack-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("dir");
        let entry = |file: &str| ModEntry {
            project_id: "abc".into(),
            file: file.into(),
            name: "Pack".into(),
            explicit: true,
            ..Default::default()
        };
        assert_eq!(record_pack(PackKind::Resource, &dir, entry("pack-1.zip")).expect("first"), None);
        assert_eq!(record_pack(PackKind::Resource, &dir, entry("pack-1.zip")).expect("same"), None);
        let stale = record_pack(PackKind::Resource, &dir, entry("pack-2.zip")).expect("second");
        assert_eq!(stale.as_deref(), Some("pack-1.zip"));
        let manifest = load_pack_manifest(PackKind::Resource, &dir);
        assert!(load_pack_manifest(PackKind::Shader, &dir).mods.is_empty(), "kinds must stay separate");
        assert_eq!(manifest.mods.len(), 1);
        assert_eq!(manifest.mods[0].file, "pack-2.zip");
        assert!(load_manifest(&dir).mods.is_empty(), "mod manifest must stay separate");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore = "requires network and downloads mods"]
    fn dependency_install_and_update_flow() {
        let data = Path::new("/tmp/nebula-modrinth-test");
        let _ = fs::remove_dir_all(data);
        std::env::set_var("NEBULA_DATA_DIR", data);
        let instance = Path::new("/tmp/nebula-modrinth-test/instances/test");
        fs::create_dir_all(instance).expect("instance dir");
        let progress = Mutex::new(String::new());

        // Indium requires Sodium (pinned version), so this installs two mods.
        let installed = install_with_dependencies(
            "indium",
            "Indium",
            "1.21.1",
            "Fabric",
            instance,
            &progress,
            None,
        )
        .expect("install");
        assert!(installed.len() >= 2, "expected dependencies to install");
        assert!(
            installed
                .iter()
                .any(|m| m.project_id == "AANobbMI" || m.name.to_lowercase().contains("sodium")),
            "Sodium dependency missing: {installed:?}"
        );

        let entries = installed_entries(instance);
        assert_eq!(entries.len(), installed.len());
        assert!(entries.iter().any(|m| m.explicit), "root mod not explicit");
        assert!(
            entries.iter().any(|m| !m.explicit),
            "dependency not marked non-explicit"
        );
        for entry in &entries {
            assert!(
                instance.join("mods").join(&entry.file).exists(),
                "missing jar for {}",
                entry.name
            );
        }

        let manifest = load_manifest(instance);
        assert_eq!(manifest.mods.len(), installed.len());

        let updates = check_updates(&entries, "1.21.1", "Fabric", &progress).expect("updates");
        assert!(updates.is_empty(), "unexpected updates: {updates:?}");

        // A stale explicit install should be reported.
        let mut stale = entries
            .iter()
            .find(|m| m.explicit && !m.project_id.is_empty())
            .expect("explicit mod")
            .clone();
        stale.version_id = "stale".to_string();
        let updates = check_updates(&[stale], "1.21.1", "Fabric", &progress).expect("updates");
        assert_eq!(updates.len(), 1, "stale mod not detected");

        let first = entries.first().expect("entry").clone();
        remove_mod(instance, &first.file).expect("remove");
        assert!(!instance.join("mods").join(&first.file).exists());
        assert_eq!(installed_entries(instance).len(), entries.len() - 1);

        println!(
            "installed: {:?}",
            installed.iter().map(|m| &m.name).collect::<Vec<_>>()
        );
    }
}
