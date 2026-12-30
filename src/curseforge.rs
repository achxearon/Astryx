//! CurseForge mod search and install. Requires a user-supplied API key.

use anyhow::{bail, Context, Result};
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

use crate::launch;
use crate::modrinth::{self, ModEntry, ProjectHit};

const API: &str = "https://api.curseforge.com/v1";
const GAME_MINECRAFT: u32 = 432;
const CLASS_MODS: u32 = 6;
const CLASS_RESOURCE_PACKS: u32 = 12;
const CLASS_SHADERS: u32 = 6552;
pub const ID_PREFIX: &str = "cf:";

#[derive(Deserialize)]
struct Page<T> {
    data: T,
}

#[derive(Deserialize)]
struct CfMod {
    id: u64,
    name: String,
    #[serde(default)]
    slug: String,
    #[serde(default)]
    summary: String,
    #[serde(rename = "downloadCount", default)]
    download_count: f64,
    #[serde(default)]
    logo: Option<CfLogo>,
}

#[derive(Deserialize)]
struct CfLogo {
    #[serde(rename = "thumbnailUrl", default)]
    thumbnail_url: String,
}

#[derive(Deserialize)]
struct CfFile {
    id: u64,
    #[serde(rename = "displayName", default)]
    display_name: String,
    #[serde(rename = "fileName")]
    file_name: String,
    #[serde(rename = "fileDate", default)]
    file_date: String,
    #[serde(rename = "downloadUrl", default)]
    download_url: Option<String>,
    #[serde(rename = "fileLength", default)]
    file_length: Option<u64>,
    #[serde(default)]
    hashes: Vec<CfHash>,
    #[serde(default)]
    dependencies: Vec<CfDep>,
}

#[derive(Deserialize)]
struct CfHash {
    value: String,
    algo: u32,
}

#[derive(Deserialize)]
struct CfDep {
    #[serde(rename = "modId")]
    mod_id: u64,
    #[serde(rename = "relationType")]
    relation_type: u32,
}

fn client(key: &str) -> Result<reqwest::blocking::Client> {
    if key.trim().is_empty() {
        bail!("Add your CurseForge API key in Settings first.");
    }
    let mut headers = reqwest::header::HeaderMap::new();
    let mut value = reqwest::header::HeaderValue::from_str(key.trim())
        .context("CurseForge API key contains invalid characters")?;
    value.set_sensitive(true);
    headers.insert("x-api-key", value);
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60))
        .user_agent(format!("astryx/{}", env!("CARGO_PKG_VERSION")))
        .default_headers(headers)
        .build()
        .context("failed to build http client")
}

fn loader_type(loader: &str) -> Option<u32> {
    match loader {
        "Forge" => Some(1),
        "Fabric" => Some(4),
        "Quilt" => Some(5),
        "NeoForge" => Some(6),
        _ => None,
    }
}

fn get<T: for<'de> Deserialize<'de>>(
    client: &reqwest::blocking::Client,
    url: &str,
    query: &[(&str, String)],
) -> Result<T> {
    let resp = client
        .get(url)
        .query(query)
        .send()
        .context("CurseForge request failed")?;
    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        bail!("CurseForge rejected the API key. Check it in Settings.");
    }
    resp.error_for_status()
        .context("CurseForge returned an error")?
        .json()
        .context("failed to parse CurseForge response")
}

/// One file of a CurseForge modpack.
pub struct PackFile {
    mod_id: u64,
    name: String,
    url: Option<String>,
    sha1: Option<String>,
}

#[derive(Deserialize)]
struct CfPackFile {
    #[serde(rename = "modId")]
    mod_id: u64,
    #[serde(flatten)]
    file: CfFile,
}

#[derive(Deserialize)]
struct CfProject {
    id: u64,
    #[serde(rename = "classId", default)]
    class_id: u32,
    #[serde(default)]
    slug: String,
}

fn post<T: for<'de> Deserialize<'de>>(client: &reqwest::blocking::Client, url: &str, body: serde_json::Value) -> Result<T> {
    let resp = client.post(url).json(&body).send().context("CurseForge request failed")?;
    let status = resp.status();
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        bail!("CurseForge rejected the API key. Check it in Settings.");
    }
    resp.error_for_status()
        .context("CurseForge returned an error")?
        .json()
        .context("failed to parse CurseForge response")
}

pub fn pack_files(key: &str, file_ids: &[u64]) -> Result<Vec<PackFile>> {
    let client = client(key)?;
    if file_ids.is_empty() {
        return Ok(Vec::new());
    }
    let page: Page<Vec<CfPackFile>> =
        post(&client, &format!("{API}/mods/files"), serde_json::json!({ "fileIds": file_ids }))?;
    if page.data.len() < file_ids.len() {
        bail!("CurseForge no longer has some files of this pack");
    }
    Ok(page
        .data
        .into_iter()
        .map(|f| PackFile {
            mod_id: f.mod_id,
            name: f.file.file_name,
            url: f.file.download_url,
            sha1: f.file.hashes.into_iter().find(|h| h.algo == 1).map(|h| h.value),
        })
        .collect())
}

/// Downloads the files into their folders. Returns those whose authors only allow manual downloads.
pub fn download_pack(
    key: &str,
    files: &[PackFile],
    dest: &Path,
    progress: &Mutex<String>,
    cancel: &std::sync::atomic::AtomicBool,
) -> Result<Vec<String>> {
    if files.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<u64> = files.iter().map(|f| f.mod_id).collect();
    let projects: Page<Vec<CfProject>> =
        post(&client(key)?, &format!("{API}/mods"), serde_json::json!({ "modIds": ids }))?;
    let mut manual = Vec::new();
    for (i, file) in files.iter().enumerate() {
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            bail!("import cancelled");
        }
        // The name comes from the server, so it must be a bare file name.
        if Path::new(&file.name).file_name() != Some(std::ffi::OsStr::new(&file.name)) {
            bail!("unsafe file name in modpack: {}", file.name);
        }
        let project = projects.data.iter().find(|p| p.id == file.mod_id);
        let (folder, page) = match project.map(|p| p.class_id) {
            Some(CLASS_RESOURCE_PACKS) => ("resourcepacks", "texture-packs"),
            Some(CLASS_SHADERS) => ("shaderpacks", "shaders"),
            _ => ("mods", "mc-mods"),
        };
        let Some(url) = &file.url else {
            let slug = project.map(|p| p.slug.as_str()).unwrap_or_default();
            manual.push(format!(
                "{} -> {folder}: https://www.curseforge.com/minecraft/{page}/{slug}",
                file.name
            ));
            continue;
        };
        if let Ok(mut p) = progress.lock() {
            *p = format!("Modpack files {}/{}: {}", i + 1, files.len(), file.name);
        }
        let dir = dest.join(folder);
        fs::create_dir_all(&dir)?;
        let out = dir.join(&file.name);
        launch::download_file(url, &out)?;
        if let Some(expected) = &file.sha1 {
            use sha1::Digest;
            let actual: String = sha1::Sha1::digest(fs::read(&out)?).iter().map(|b| format!("{b:02x}")).collect();
            if !actual.eq_ignore_ascii_case(expected) {
                bail!("checksum mismatch for {}", file.name);
            }
        }
    }
    Ok(manual)
}

/// Searches mods; results use `cf:<id>` as project_id so installs can be routed.
pub fn search(
    key: &str,
    query: &str,
    game_version: &str,
    loader: &str,
    limit: u32,
    offset: u32,
) -> Result<Vec<ProjectHit>> {
    search_class(key, CLASS_MODS, query, game_version, loader, limit, offset)
}

fn pack_class(kind: modrinth::PackKind) -> u32 {
    match kind {
        modrinth::PackKind::Resource => CLASS_RESOURCE_PACKS,
        modrinth::PackKind::Shader => CLASS_SHADERS,
    }
}

/// Searches packs. They are not tied to a loader.
pub fn search_packs(
    kind: modrinth::PackKind,
    key: &str,
    query: &str,
    game_version: &str,
    limit: u32,
    offset: u32,
) -> Result<Vec<ProjectHit>> {
    search_class(key, pack_class(kind), query, game_version, "Vanilla", limit, offset)
}

fn search_class(
    key: &str,
    class_id: u32,
    query: &str,
    game_version: &str,
    loader: &str,
    limit: u32,
    offset: u32,
) -> Result<Vec<ProjectHit>> {
    let client = client(key)?;
    let mut q: Vec<(&str, String)> = vec![
        ("gameId", GAME_MINECRAFT.to_string()),
        ("classId", class_id.to_string()),
        ("searchFilter", query.to_string()),
        ("gameVersion", game_version.to_string()),
        ("sortField", "2".to_string()),
        ("sortOrder", "desc".to_string()),
        ("pageSize", limit.to_string()),
        ("index", offset.to_string()),
    ];
    if let Some(t) = loader_type(loader) {
        q.push(("modLoaderType", t.to_string()));
    }
    let page: Page<Vec<CfMod>> = get(&client, &format!("{API}/mods/search"), &q)?;
    Ok(page
        .data
        .into_iter()
        .map(|m| ProjectHit {
            project_id: format!("{ID_PREFIX}{}", m.id),
            slug: m.slug,
            title: m.name,
            description: m.summary,
            downloads: m.download_count as u64,
            icon_url: m.logo.map(|l| l.thumbnail_url).filter(|u| !u.is_empty()),
        })
        .collect())
}

fn latest_file(
    client: &reqwest::blocking::Client,
    mod_id: u64,
    game_version: &str,
    loader: &str,
) -> Result<CfFile> {
    let mut q: Vec<(&str, String)> = vec![
        ("gameVersion", game_version.to_string()),
        ("pageSize", "20".to_string()),
    ];
    if let Some(t) = loader_type(loader) {
        q.push(("modLoaderType", t.to_string()));
    }
    let page: Page<Vec<CfFile>> = get(client, &format!("{API}/mods/{mod_id}/files"), &q)?;
    let mut files = page.data;
    files.sort_by(|a, b| b.file_date.cmp(&a.file_date));
    files
        .into_iter()
        .next()
        .with_context(|| format!("no CurseForge file for {game_version} / {loader}"))
}

fn file_by_id(client: &reqwest::blocking::Client, mod_id: u64, file_id: &str) -> Result<CfFile> {
    let page: Page<CfFile> = get(client, &format!("{API}/mods/{mod_id}/files/{file_id}"), &[])?;
    Ok(page.data)
}

fn mod_name(client: &reqwest::blocking::Client, mod_id: u64) -> String {
    get::<Page<CfMod>>(client, &format!("{API}/mods/{mod_id}"), &[])
        .map(|p| p.data.name)
        .unwrap_or_else(|_| format!("CurseForge {mod_id}"))
}

/// Installs a mod and its required dependencies into `instance`.
/// `pick` is a specific file id for the mod itself; `None` takes the newest.
pub fn install_with_dependencies(
    key: &str,
    project_id: &str,
    title: &str,
    game_version: &str,
    loader: &str,
    instance: &Path,
    progress: &Mutex<String>,
    pick: Option<&str>,
) -> Result<Vec<ModEntry>> {
    let root: u64 = project_id
        .strip_prefix(ID_PREFIX)
        .unwrap_or(project_id)
        .parse()
        .context("invalid CurseForge project id")?;
    if loader_type(loader).is_none() {
        bail!("Select Fabric, Quilt, NeoForge or Forge to install mods.");
    }
    let client = client(key)?;
    let mods_dir = instance.join("mods");
    fs::create_dir_all(&mods_dir).context("failed to create mods dir")?;
    let mut manifest = modrinth::load_manifest(instance);
    let mut installed = Vec::new();
    let mut promoted: Vec<String> = Vec::new();
    let mut visited: HashSet<u64> = HashSet::new();
    let mut queue: Vec<(u64, String, bool)> = vec![(root, title.to_string(), true)];

    while let Some((id, name, explicit)) = queue.pop() {
        if modrinth::cancel_requested() {
            break;
        }
        if !visited.insert(id) {
            continue;
        }
        let pid = format!("{ID_PREFIX}{id}");
        let pinned = if explicit { pick } else { None };
        if let Some(existing) = manifest.mods.iter_mut().find(|m| m.project_id == pid) {
            if pinned.map_or(true, |p| p == existing.version_id) && mods_dir.join(&existing.file).exists() {
                if explicit {
                    existing.explicit = true;
                    promoted.push(pid.clone());
                }
                continue;
            }
        }
        let name = if name.is_empty() { mod_name(&client, id) } else { name };
        modrinth::set_progress_pub(progress, format!("Installing {name}..."));
        let found = match pinned {
            Some(file_id) => file_by_id(&client, id, file_id),
            None => latest_file(&client, id, game_version, loader),
        };
        let file = match found {
            Ok(f) => f,
            Err(e) if !explicit => {
                modrinth::set_progress_pub(progress, format!("Skipped dependency {name}: {e}"));
                continue;
            }
            Err(e) => return Err(e),
        };
        let Some(url) = file.download_url.clone().filter(|u| !u.is_empty()) else {
            if explicit {
                bail!("{name}: the author disabled downloads outside CurseForge. Install it manually.");
            }
            modrinth::set_progress_pub(
                progress,
                format!("Skipped dependency {name}: downloads disabled by its author"),
            );
            continue;
        };
        let sha1 = file
            .hashes
            .iter()
            .find(|h| h.algo == 1)
            .map(|h| h.value.clone());
        if let Err(e) =
            launch::download_verified(&url, &mods_dir.join(&file.file_name), sha1.as_deref(), file.file_length)
        {
            if modrinth::cancel_requested() {
                break;
            }
            return Err(e.context(format!("failed to install {name}")));
        }
        if let Some(pos) = manifest.mods.iter().position(|m| m.project_id == pid) {
            let old = manifest.mods.remove(pos);
            if old.file != file.file_name {
                let _ = fs::remove_file(mods_dir.join(old.file));
            }
        }
        let entry = ModEntry {
            project_id: pid,
            version_id: file.id.to_string(),
            version_number: file.display_name.clone(),
            file: file.file_name.clone(),
            name,
            explicit,
        };
        manifest.mods.push(entry.clone());
        installed.push(entry);
        for dep in &file.dependencies {
            if dep.relation_type == 3 {
                queue.push((dep.mod_id, String::new(), false));
            }
        }
    }
    modrinth::commit_entries(instance, &installed, &promoted)?;
    Ok(installed)
}

/// Installs the newest compatible file of a pack into its folder.
pub fn install_pack(
    kind: modrinth::PackKind,
    key: &str,
    project_id: &str,
    title: &str,
    game_version: &str,
    instance: &Path,
    progress: &Mutex<String>,
    pick: Option<&str>,
) -> Result<ModEntry> {
    let id: u64 = project_id
        .strip_prefix(ID_PREFIX)
        .unwrap_or(project_id)
        .parse()
        .context("invalid CurseForge project id")?;
    let client = client(key)?;
    let file = match pick {
        Some(file_id) => file_by_id(&client, id, file_id)?,
        None => latest_file(&client, id, game_version, "Vanilla")?,
    };
    let Some(url) = file.download_url.clone().filter(|u| !u.is_empty()) else {
        bail!("{title}: the author disabled downloads outside CurseForge. Install it manually.");
    };
    modrinth::set_progress_pub(progress, format!("Installing {title}..."));
    let dir = instance.join(kind.dir());
    fs::create_dir_all(&dir).context("failed to create the pack folder")?;
    let sha1 = file.hashes.iter().find(|h| h.algo == 1).map(|h| h.value.clone());
    launch::download_verified(&url, &dir.join(&file.file_name), sha1.as_deref(), file.file_length)
        .with_context(|| format!("failed to install {title}"))?;
    let entry = ModEntry {
        project_id: format!("{ID_PREFIX}{id}"),
        version_id: file.id.to_string(),
        version_number: file.display_name.clone(),
        file: file.file_name.clone(),
        name: title.to_string(),
        explicit: true,
    };
    if let Some(old) = modrinth::record_pack(kind, instance, entry.clone())? {
        let _ = fs::remove_file(dir.join(old));
    }
    Ok(entry)
}

fn cf_text(v: &serde_json::Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn cf_loader(id: u64) -> Option<&'static str> {
    match id {
        1 => Some("Forge"),
        4 => Some("Fabric"),
        5 => Some("Quilt"),
        6 => Some("NeoForge"),
        _ => None,
    }
}

/// Project page data for the Browse detail view. `id` has no `cf:` prefix.
pub fn page(key: &str, id: &str) -> Result<crate::project::ProjectPage> {
    use crate::project::{release_versions, GalleryImage, ProjectPage, VersionRow};
    use serde_json::Value;

    let client = client(key)?;
    let m: Value = get(&client, &format!("{API}/mods/{id}"), &[])?;
    let d = &m["data"];
    let desc: Value = get(&client, &format!("{API}/mods/{id}/description"), &[]).unwrap_or_default();
    let mut files: Vec<Value> = Vec::new();
    for index in (0..200).step_by(50) {
        let page: Value = get(
            &client,
            &format!("{API}/mods/{id}/files"),
            &[("pageSize", "50".to_string()), ("index", index.to_string())],
        )
        .unwrap_or_default();
        let batch = page["data"].as_array().cloned().unwrap_or_default();
        let full = batch.len() == 50;
        files.extend(batch);
        if !full {
            break;
        }
    }

    let mut links = Vec::new();
    for (field, label) in [
        ("sourceUrl", "Source"),
        ("issuesUrl", "Issues"),
        ("wikiUrl", "Wiki"),
    ] {
        if let Some(url) = d["links"][field].as_str().filter(|u| u.starts_with("http")) {
            links.push((label.to_string(), url.to_string()));
        }
    }

    let gallery = d["screenshots"]
        .as_array()
        .map(|a| {
            a.iter()
                .map(|s| GalleryImage { url: cf_text(&s["url"]), title: cf_text(&s["title"]) })
                .filter(|g| g.url.starts_with("http"))
                .collect()
        })
        .unwrap_or_default();

    let mut loaders: Vec<String> = Vec::new();
    let mut versions: Vec<String> = Vec::new();
    for idx in d["latestFilesIndexes"].as_array().into_iter().flatten() {
        versions.push(cf_text(&idx["gameVersion"]));
        if let Some(l) = idx["modLoader"].as_u64().and_then(cf_loader) {
            if !loaders.iter().any(|x| x == l) {
                loaders.push(l.to_string());
            }
        }
    }

    let rows: Vec<VersionRow> = files
        .iter()
        .map(|f| {
                    let tags: Vec<String> = f["gameVersions"]
                        .as_array()
                        .map(|g| g.iter().filter_map(|x| x.as_str().map(str::to_string)).collect())
                        .unwrap_or_default();
                    let file_loaders = tags
                        .iter()
                        .filter(|t| matches!(t.as_str(), "Forge" | "Fabric" | "Quilt" | "NeoForge"))
                        .cloned()
                        .collect();
                    VersionRow {
                        id: f["id"].as_u64().map(|i| i.to_string()).unwrap_or_default(),
                        name: cf_text(&f["displayName"]),
                        number: cf_text(&f["fileName"]),
                        date: cf_text(&f["fileDate"]).chars().take(10).collect(),
                        kind: match f["releaseType"].as_u64() {
                            Some(2) => "beta",
                            Some(3) => "alpha",
                            _ => "release",
                        }
                        .to_string(),
                        game_versions: release_versions(tags),
                        loaders: file_loaders,
                        downloads: f["downloadCount"].as_f64().unwrap_or(0.0) as u64,
                    }
        })
        .collect();

    Ok(ProjectPage {
        title: cf_text(&d["name"]),
        summary: cf_text(&d["summary"]),
        author: cf_text(&d["authors"][0]["name"]),
        icon_url: d["logo"]["thumbnailUrl"].as_str().map(str::to_string).filter(|u| !u.is_empty()),
        downloads: d["downloadCount"].as_f64().unwrap_or(0.0) as u64,
        follows: None,
        categories: d["categories"]
            .as_array()
            .map(|a| a.iter().map(|c| cf_text(&c["name"])).collect())
            .unwrap_or_default(),
        loaders,
        game_versions: release_versions(versions),
        links,
        gallery,
        body: cf_text(&desc["data"]),
        versions: rows,
        license: None,
        web_url: cf_text(&d["links"]["websiteUrl"]),
        source: "CurseForge",
    })
}
