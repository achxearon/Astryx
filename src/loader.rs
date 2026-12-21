use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::launch::{self, VersionMeta};

const FABRIC_META: &str = "https://meta.fabricmc.net/v2";
const QUILT_META: &str = "https://meta.quiltmc.org/v3";
const FORGE_MAVEN: &str = "https://maven.minecraftforge.net";
const NEOFORGE_MAVEN: &str = "https://maven.neoforged.net/releases";
const FORGE_METADATA: &str =
    "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml";
const NEOFORGE_METADATA: &str =
    "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml";

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Loader {
    Vanilla,
    Fabric,
    Quilt,
    NeoForge,
    Forge,
}

impl Loader {
    pub fn from_label(label: &str) -> Self {
        match label {
            "Fabric" => Self::Fabric,
            "Quilt" => Self::Quilt,
            "NeoForge" => Self::NeoForge,
            "Forge" => Self::Forge,
            _ => Self::Vanilla,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Vanilla => "Vanilla",
            Self::Fabric => "Fabric",
            Self::Quilt => "Quilt",
            Self::NeoForge => "NeoForge",
            Self::Forge => "Forge",
        }
    }

    fn slug(self) -> &'static str {
        match self {
            Self::Vanilla => "vanilla",
            Self::Fabric => "fabric",
            Self::Quilt => "quilt",
            Self::NeoForge => "neoforge",
            Self::Forge => "forge",
        }
    }
}

fn set_progress(progress: &Mutex<String>, msg: String) {
    if let Ok(mut p) = progress.lock() {
        *p = msg;
    }
}

fn http() -> Result<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .context("failed to build http client")
}

fn get_json(client: &reqwest::blocking::Client, url: &str) -> Result<Value> {
    client
        .get(url)
        .send()
        .with_context(|| format!("request failed: {url}"))?
        .error_for_status()
        .with_context(|| format!("request returned an error: {url}"))?
        .json()
        .with_context(|| format!("failed to parse JSON from {url}"))
}

fn get_text(client: &reqwest::blocking::Client, url: &str) -> Result<String> {
    client
        .get(url)
        .send()
        .with_context(|| format!("request failed: {url}"))?
        .error_for_status()
        .with_context(|| format!("request returned an error: {url}"))?
        .text()
        .with_context(|| format!("failed to read response from {url}"))
}

fn meta_profile(
    client: &reqwest::blocking::Client,
    base: &str,
    mc: &str,
    loader_version: Option<&str>,
) -> Result<(Value, String)> {
    let version = match loader_version {
        Some(version) => version.to_string(),
        None => {
            let list = get_json(client, &format!("{base}/versions/loader/{mc}"))?;
            let entries = list
                .as_array()
                .context("unexpected loader metadata format")?;
            let stable = entries.iter().find(|e| {
                e.get("loader")
                    .and_then(|l| l.get("stable"))
                    .and_then(Value::as_bool)
                    .unwrap_or(false)
            });
            let chosen = stable
                .or_else(|| entries.first())
                .context("no loader builds available for this Minecraft version")?;
            chosen
                .get("loader")
                .and_then(|l| l.get("version"))
                .and_then(Value::as_str)
                .context("loader metadata is missing the loader version")?
                .to_string()
        }
    };
    let profile = get_json(
        client,
        &format!("{base}/versions/loader/{mc}/{version}/profile/json"),
    )?;
    Ok((profile, version))
}

fn xml_versions(xml: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find("<version>") {
        let after = &rest[start + "<version>".len()..];
        let Some(end) = after.find("</version>") else {
            break;
        };
        out.push(after[..end].trim().to_string());
        rest = &after[end + "</version>".len()..];
    }
    out
}

fn forge_version(client: &reqwest::blocking::Client, mc: &str) -> Result<String> {
    let xml = get_text(client, FORGE_METADATA)?;
    let prefix = format!("{mc}-");
    let mut found: Option<String> = None;
    for version in xml_versions(&xml) {
        if version.starts_with(&prefix) {
            found = Some(version);
        }
    }
    found.with_context(|| format!("no Forge build found for Minecraft {mc}"))
}

fn neoforge_version(client: &reqwest::blocking::Client, mc: &str) -> Result<String> {
    let prefix = mc.strip_prefix("1.").unwrap_or(mc);
    let needle = format!("{prefix}.");
    let xml = get_text(client, NEOFORGE_METADATA)?;
    let candidates: Vec<String> = xml_versions(&xml)
        .into_iter()
        .filter(|v| v.starts_with(&needle))
        .collect();
    let stable: Vec<&String> = candidates
        .iter()
        .filter(|v| !v.contains("-alpha") && !v.contains("-beta") && !v.contains('+'))
        .collect();
    stable
        .last()
        .map(|v| v.to_string())
        .or_else(|| candidates.last().cloned())
        .with_context(|| format!("no NeoForge build found for Minecraft {mc}"))
}

fn extract_zip(zip_path: &Path, dest: &Path) -> Result<()> {
    let file = fs::File::open(zip_path)
        .with_context(|| format!("failed to open {}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("failed to read installer archive")?;
    for i in 0..archive.len() {
        let mut entry = archive.by_index(i).context("failed to read archive entry")?;
        let Some(name) = entry.enclosed_name() else {
            continue;
        };
        let out = dest.join(name);
        if entry.is_dir() {
            fs::create_dir_all(&out)?;
            continue;
        }
        if let Some(parent) = out.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut f = fs::File::create(&out)?;
        std::io::copy(&mut entry, &mut f)?;
    }
    Ok(())
}

fn copy_dir(src: &Path, dst: &Path) -> Result<()> {
    if !src.is_dir() {
        return Ok(());
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let path = entry.path();
        let target = dst.join(entry.file_name());
        if path.is_dir() {
            copy_dir(&path, &target)?;
        } else {
            fs::copy(&path, &target)
                .with_context(|| format!("failed to copy {}", path.display()))?;
        }
    }
    Ok(())
}

fn repo_bases(group: &str) -> Vec<&'static str> {
    const CENTRAL: &str = "https://repo1.maven.org/maven2";
    if group.starts_with("net.neoforged") {
        vec![NEOFORGE_MAVEN, FORGE_MAVEN, CENTRAL]
    } else if group.starts_with("net.minecraftforge") {
        vec![FORGE_MAVEN, NEOFORGE_MAVEN, CENTRAL]
    } else if group.starts_with("net.fabricmc") {
        vec!["https://maven.fabricmc.net", CENTRAL]
    } else {
        vec![
            "https://libraries.minecraft.net",
            CENTRAL,
            FORGE_MAVEN,
            NEOFORGE_MAVEN,
        ]
    }
}

fn ensure_maven(coord: &str, libraries: &Path) -> Result<PathBuf> {
    let rel = launch::maven_rel_path(coord)
        .with_context(|| format!("invalid maven coordinate: {coord}"))?;
    let dest = libraries.join(&rel);
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    if dest.exists() {
        return Ok(dest);
    }
    let group = coord.split(':').next().unwrap_or("");
    let mut last_error = None;
    for base in repo_bases(group) {
        let url = format!("{}/{rel}", base.trim_end_matches('/'));
        match launch::download_file(&url, &dest) {
            Ok(()) => return Ok(dest),
            Err(e) => last_error = Some(e),
        }
    }
    match last_error {
        Some(e) => Err(e.context(format!("failed to download {coord}"))),
        None => bail!("failed to download {coord}"),
    }
}

fn main_class(jar: &Path) -> Result<String> {
    let file = fs::File::open(jar)
        .with_context(|| format!("failed to open processor jar {}", jar.display()))?;
    let mut archive = zip::ZipArchive::new(file).context("failed to read processor jar")?;
    let mut manifest = archive
        .by_name("META-INF/MANIFEST.MF")
        .context("processor jar has no manifest")?;
    let mut text = String::new();
    manifest.read_to_string(&mut text)?;

    // Unfold continuation lines (lines starting with a space).
    let mut unfolded = String::new();
    for line in text.lines() {
        if let Some(rest) = line.strip_prefix(' ') {
            unfolded.push_str(rest);
        } else {
            unfolded.push('\n');
            unfolded.push_str(line);
        }
    }
    for line in unfolded.lines() {
        if let Some(value) = line.strip_prefix("Main-Class:") {
            return Ok(value.trim().to_string());
        }
    }
    bail!("processor jar {} has no Main-Class", jar.display())
}

/// Replaces `{NAME}` placeholders (used by Forge/NeoForge install profiles).
fn subst_braces(input: &str, vars: &HashMap<String, String>) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) => {
                let key = &after[..end];
                match vars.get(key) {
                    Some(value) => out.push_str(value),
                    None => out.push_str(&rest[start..start + 1 + end + 1]),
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

fn resolve_data(
    raw: &str,
    installer_dir: &Path,
    libraries: &Path,
    mc_jar: &Path,
) -> Result<String> {
    if let Some(coord) = raw.strip_prefix('[').and_then(|r| r.strip_suffix(']')) {
        if coord.starts_with("net.minecraft:client:") {
            return Ok(mc_jar.to_string_lossy().to_string());
        }
        let rel = launch::maven_rel_path(coord)
            .with_context(|| format!("invalid maven coordinate: {coord}"))?;
        let dest = libraries.join(rel);
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        return Ok(dest.to_string_lossy().to_string());
    }
    if let Some(literal) = raw.strip_prefix('\'').and_then(|r| r.strip_suffix('\'')) {
        return Ok(literal.to_string());
    }
    if let Some(rel) = raw.strip_prefix('/') {
        return Ok(installer_dir.join(rel).to_string_lossy().to_string());
    }
    Ok(raw.to_string())
}

fn run_processors(
    profile: &Value,
    vars: &HashMap<String, String>,
    libraries: &Path,
    workdir: &Path,
    java: &str,
) -> Result<()> {
    let Some(processors) = profile.get("processors").and_then(Value::as_array) else {
        return Ok(());
    };
    for processor in processors {
        let sides = processor.get("sides").and_then(Value::as_array);
        if let Some(sides) = sides {
            let client = sides.iter().any(|s| s.as_str() == Some("client"));
            if !client {
                continue;
            }
        }

        let jar_coord = processor
            .get("jar")
            .and_then(Value::as_str)
            .context("installer processor is missing its jar")?;
        let jar = ensure_maven(jar_coord, libraries)?;
        let entry = main_class(&jar)?;

        let mut cp: Vec<PathBuf> = Vec::new();
        if let Some(classpath) = processor.get("classpath").and_then(Value::as_array) {
            for coord in classpath.iter().filter_map(|c| c.as_str()) {
                cp.push(ensure_maven(coord, libraries)?);
            }
        }
        // Some processors (Forge's binarypatcher) omit their own jar from the classpath.
        if !cp.iter().any(|p| p == &jar) {
            cp.push(jar.clone());
        }
        let classpath = cp
            .iter()
            .map(|p| p.to_string_lossy().to_string())
            .collect::<Vec<_>>()
            .join(crate::launch::CP_SEP);

        let mut args = Vec::new();
        if let Some(list) = processor.get("args").and_then(Value::as_array) {
            for arg in list.iter().filter_map(|a| a.as_str()) {
                args.push(subst_braces(arg, vars));
            }
        }

        let output = crate::java::quiet(&mut Command::new(java))
            .arg("-cp")
            .arg(&classpath)
            .arg(&entry)
            .args(&args)
            .current_dir(workdir)
            .output()
            .context("failed to run loader installer step")?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let lines: Vec<&str> = stderr.lines().filter(|l| !l.trim().is_empty()).collect();
            let tail = lines
                .iter()
                .rev()
                .take(3)
                .rev()
                .copied()
                .collect::<Vec<_>>()
                .join(" | ");
            bail!("loader installer step failed: {tail}");
        }
    }
    Ok(())
}

fn normalize_forge_version(mc: &str, version: &str) -> String {
    let prefix = format!("{mc}-");
    if version.starts_with(&prefix) {
        version.to_string()
    } else {
        format!("{prefix}{version}")
    }
}

fn installer_profile(
    loader: Loader,
    mc: &str,
    base: &VersionMeta,
    loader_version: Option<&str>,
    progress: &Arc<Mutex<String>>,
) -> Result<(Value, Vec<Value>, String)> {
    let client = http()?;
    let (version, url, file) = match loader {
        Loader::Forge => {
            let version = match loader_version {
                Some(version) => normalize_forge_version(mc, version),
                None => forge_version(&client, mc)?,
            };
            (
                version.clone(),
                format!("{FORGE_MAVEN}/net/minecraftforge/forge/{version}/forge-{version}-installer.jar"),
                format!("forge-{version}-installer.jar"),
            )
        }
        Loader::NeoForge => {
            let version = match loader_version {
                Some(version) => version.to_string(),
                None => neoforge_version(&client, mc)?,
            };
            (
                version.clone(),
                format!("{NEOFORGE_MAVEN}/net/neoforged/neoforge/{version}/neoforge-{version}-installer.jar"),
                format!("neoforge-{version}-installer.jar"),
            )
        }
        _ => bail!("{} is not an installer-based loader", loader.label()),
    };

    let cache = launch::data_dir()?.join("cache").join("loaders");
    fs::create_dir_all(&cache).context("failed to create loader cache")?;
    let jar = cache.join(&file);
    set_progress(progress, format!("Downloading {} {}...", loader.label(), version));
    launch::download_file(&url, &jar)?;

    let dir = cache.join(format!("{}-{version}", loader.slug()));
    let profile_path = dir.join("install_profile.json");
    if !profile_path.exists() {
        set_progress(progress, format!("Extracting {} installer...", loader.label()));
        fs::create_dir_all(&dir)?;
        extract_zip(&jar, &dir)?;
    }

    let profile: Value = serde_json::from_str(
        &fs::read_to_string(&profile_path).context("failed to read install_profile.json")?,
    )
    .context("failed to parse install_profile.json")?;

    let json_rel = profile
        .get("json")
        .and_then(Value::as_str)
        .unwrap_or("/version.json")
        .trim_start_matches('/');
    let version_json: Value = serde_json::from_str(
        &fs::read_to_string(dir.join(json_rel))
            .with_context(|| format!("failed to read {json_rel} from installer"))?,
    )
    .context("failed to parse installer version.json")?;

    let libraries = launch::libraries_dir()?;
    fs::create_dir_all(&libraries)?;
    copy_dir(&dir.join("maven"), &libraries)?;

    let mc_jar = launch::ensure_client_jar(base)?;

    let mut vars = HashMap::new();
    vars.insert("SIDE".to_string(), "client".to_string());
    vars.insert(
        "MINECRAFT_JAR".to_string(),
        mc_jar.to_string_lossy().to_string(),
    );
    vars.insert("INSTALLER".to_string(), jar.to_string_lossy().to_string());
    vars.insert(
        "ROOT".to_string(),
        launch::data_dir()?.to_string_lossy().to_string(),
    );
    vars.insert(
        "LIBRARY_DIR".to_string(),
        libraries.to_string_lossy().to_string(),
    );

    if let Some(data) = profile.get("data").and_then(Value::as_object) {
        for (key, entry) in data {
            if let Some(raw) = entry.get("client").and_then(Value::as_str) {
                vars.insert(
                    key.clone(),
                    resolve_data(raw, &dir, &libraries, &mc_jar)?,
                );
            }
        }
    }

    set_progress(progress, format!("Running {} installer steps...", loader.label()));
    // The same Java the game gets, so no system install is needed.
    let java = crate::java::resolve(
        "",
        base.java_version.as_ref().map(|j| j.major_version),
        progress,
    )?;
    run_processors(&profile, &vars, &libraries, &dir, &java)?;

    let mut libs: Vec<Value> = version_json
        .get("libraries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some(extra) = profile.get("libraries").and_then(Value::as_array) {
        for lib in extra {
            let name = lib.get("name").and_then(Value::as_str).unwrap_or("");
            let already = libs
                .iter()
                .any(|l| l.get("name").and_then(Value::as_str) == Some(name));
            if !already {
                libs.push(lib.clone());
            }
        }
    }

    Ok((version_json, libs, version))
}

fn lib_key(name: &str) -> String {
    let parts: Vec<&str> = name.split(':').collect();
    if parts.len() >= 3 {
        let classifier = parts.get(3).copied().unwrap_or("");
        format!("{}:{}:{}", parts[0], parts[1], classifier)
    } else {
        name.to_string()
    }
}

fn merge_libraries(base: Vec<Value>, extra: Vec<Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let mut index: HashMap<String, usize> = HashMap::new();
    for lib in base.into_iter().chain(extra) {
        let name = lib.get("name").and_then(Value::as_str).unwrap_or("");
        let key = lib_key(name);
        match index.get(&key) {
            Some(&i) => out[i] = lib,
            None => {
                index.insert(key, out.len());
                out.push(lib);
            }
        }
    }
    out
}

fn merge(base: &Value, extra: &Value) -> Result<Value> {
    let mut out = base.clone();
    out["mainClass"] = extra
        .get("mainClass")
        .cloned()
        .context("loader profile has no mainClass")?;

    let base_libs = base
        .get("libraries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let extra_libs = extra
        .get("libraries")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    out["libraries"] = Value::Array(merge_libraries(base_libs, extra_libs));

    if let (Some(base_args), Some(extra_args)) =
        (base.get("arguments"), extra.get("arguments"))
    {
        let mut args = base_args.clone();
        for key in ["game", "jvm"] {
            let mut list = base_args
                .get(key)
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default();
            if let Some(extra_list) = extra_args.get(key).and_then(Value::as_array) {
                list.extend(extra_list.iter().cloned());
            }
            args[key] = Value::Array(list);
        }
        out["arguments"] = args;
    } else if base.get("arguments").is_none() {
        if let Some(extra_args) = extra.get("arguments") {
            out["arguments"] = extra_args.clone();
        }
    }

    if let Some(legacy) = extra
        .get("minecraftArguments")
        .and_then(Value::as_str)
    {
        let existing = out
            .get("minecraftArguments")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        out["minecraftArguments"] = json!(format!("{existing} {legacy}").trim());
    }

    Ok(out)
}

#[allow(dead_code)] // used by manual loader tests and future callers
pub fn install(
    loader: Loader,
    base_json: &Value,
    base: &VersionMeta,
    progress: &Arc<Mutex<String>>,
) -> Result<VersionMeta> {
    install_exact(loader, base_json, base, None, progress).map(|(meta, _)| meta)
}

/// Installs a specific loader version, as required by modpacks. Returns the merged
/// version metadata and the resolved loader version.
pub fn install_exact(
    loader: Loader,
    base_json: &Value,
    base: &VersionMeta,
    loader_version: Option<&str>,
    progress: &Arc<Mutex<String>>,
) -> Result<(VersionMeta, String)> {
    let (extra, profile_libs, resolved) = match loader {
        Loader::Vanilla => return Ok((base.clone(), String::new())),
        Loader::Fabric => {
            set_progress(progress, format!("Resolving Fabric for {}...", base.id));
            let client = http()?;
            let (profile, version) =
                meta_profile(&client, FABRIC_META, &base.id, loader_version)?;
            (profile, Vec::new(), version)
        }
        Loader::Quilt => {
            set_progress(progress, format!("Resolving Quilt for {}...", base.id));
            let client = http()?;
            let (profile, version) =
                meta_profile(&client, QUILT_META, &base.id, loader_version)?;
            (profile, Vec::new(), version)
        }
        Loader::Forge | Loader::NeoForge => {
            installer_profile(loader, &base.id, base, loader_version, progress)?
        }
    };

    let mut extra = extra;
    if !profile_libs.is_empty() {
        let mut libs = extra
            .get("libraries")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for lib in profile_libs {
            let name = lib.get("name").and_then(Value::as_str).unwrap_or("");
            let already = libs
                .iter()
                .any(|l| l.get("name").and_then(Value::as_str) == Some(name));
            if !already {
                libs.push(lib);
            }
        }
        extra["libraries"] = Value::Array(libs);
    }

    set_progress(progress, format!("Merging {} profile...", loader.label()));
    let merged = merge(base_json, &extra)?;
    let meta: VersionMeta =
        serde_json::from_value(merged).context("failed to parse merged loader version")?;
    Ok((meta, resolved))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mojang;

    fn base_for(manifest: &mojang::VersionManifest, mc: &str) -> (Value, VersionMeta) {
        let entry = manifest
            .versions
            .iter()
            .find(|v| v.id == mc && v.kind == "release")
            .unwrap_or_else(|| panic!("release {mc} not in manifest"));
        let json = launch::fetch_version_json(entry).expect("fetch base json");
        let meta = launch::version_meta_from_json(&json).expect("parse base json");
        (json, meta)
    }

    fn check(mc: &str, label: &str) {
        let manifest = mojang::VersionManifest::fetch().expect("manifest");
        let (base_json, base) = base_for(&manifest, mc);
        let progress = Arc::new(Mutex::new(String::new()));
        let loader = Loader::from_label(label);
        let meta = install(loader, &base_json, &base, &progress)
            .unwrap_or_else(|e| panic!("{label} {mc}: {e:#}"));
        assert_ne!(meta.main_class, base.main_class, "{label} mainClass not merged");
        assert!(
            meta.libraries.len() > base.libraries.len(),
            "{label} libraries not merged"
        );
        println!("{label} {mc}: {} ({} libs)", meta.main_class, meta.libraries.len());
    }

    #[test]
    #[ignore = "requires network and downloads loader artifacts"]
    fn fabric_forge_neoforge_26_4() {
        std::env::set_var("NEBULA_DATA_DIR", "/tmp/nebula-loader-test");
        check("26.4", "Fabric");
        check("26.4", "Forge");
        check("26.4", "NeoForge");
    }

    #[test]
    #[ignore = "requires network and downloads loader artifacts"]
    fn quilt_1_21_1() {
        std::env::set_var("NEBULA_DATA_DIR", "/tmp/nebula-loader-test");
        check("1.21.1", "Quilt");
    }
}
