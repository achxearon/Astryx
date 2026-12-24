//! Finds missing and incompatible mods from the jars' `fabric.mod.json`,
//! before the game is launched. Fabric and Quilt instances only.

use serde_json::Value;
use std::collections::HashMap;
use std::io::{Cursor, Read, Seek};
use std::path::Path;

#[derive(Debug, Clone, PartialEq)]
pub struct Problem {
    /// File name of the mod the problem belongs to.
    pub file: String,
    pub text: String,
    /// False for Fabric's `conflicts`, which still lets the game start.
    pub fatal: bool,
}

const BUILTIN: [&str; 5] = ["java", "fabricloader", "fabric-loader", "quilt_loader", "mixinextras"];

struct Mod {
    file: String,
    enabled: bool,
    meta: Value,
    /// (id, version) of this mod, its aliases and the jars bundled inside.
    provides: Vec<(String, String)>,
}

fn metadata<R: Read + Seek>(zip: &mut zip::ZipArchive<R>) -> Option<Value> {
    let mut text = String::new();
    zip.by_name("fabric.mod.json").ok()?.read_to_string(&mut text).ok()?;
    // Some mods put raw line breaks inside strings, which the loader accepts.
    serde_json::from_str(&text.replace(['\n', '\r', '\t'], " ")).ok()
}

fn collect<R: Read + Seek>(
    zip: &mut zip::ZipArchive<R>,
    meta: &Value,
    depth: u8,
    out: &mut Vec<(String, String)>,
) {
    let version = meta["version"].as_str().unwrap_or_default().to_string();
    let aliases = meta["provides"].as_array().into_iter().flatten().filter_map(Value::as_str);
    for id in meta["id"].as_str().into_iter().chain(aliases) {
        out.push((id.to_string(), version.clone()));
    }
    if depth == 0 {
        return;
    }
    for path in meta["jars"].as_array().into_iter().flatten().filter_map(|j| j["file"].as_str()) {
        let mut bytes = Vec::new();
        let read = zip.by_name(path).ok().and_then(|mut f| f.read_to_end(&mut bytes).ok());
        if read.is_none() {
            continue;
        }
        if let Ok(mut inner) = zip::ZipArchive::new(Cursor::new(bytes)) {
            if let Some(meta) = metadata(&mut inner) {
                collect(&mut inner, &meta, depth - 1, out);
            }
        }
    }
}

fn read_mods(dir: &Path) -> Vec<Mod> {
    let mut mods = Vec::new();
    for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let file = entry.file_name().to_string_lossy().to_string();
        let enabled = file.ends_with(".jar");
        if !enabled && !file.ends_with(".jar.disabled") {
            continue;
        }
        let Ok(handle) = std::fs::File::open(entry.path()) else { continue };
        let Ok(mut zip) = zip::ZipArchive::new(handle) else { continue };
        let Some(meta) = metadata(&mut zip) else { continue };
        let mut provides = Vec::new();
        collect(&mut zip, &meta, 3, &mut provides);
        mods.push(Mod { file, enabled, meta, provides });
    }
    mods.sort_by(|a, b| a.file.cmp(&b.file));
    mods
}

/// Numeric parts and pre-release tag; `None` when the text is not a version.
fn parse(version: &str) -> Option<(Vec<u64>, String)> {
    let version = version.split('+').next()?;
    let (core, pre) = version.split_once('-').unwrap_or((version, ""));
    let parts = core.split('.').map(|p| p.parse().ok()).collect::<Option<Vec<u64>>>()?;
    Some((parts, pre.to_string()))
}

fn compare(a: &(Vec<u64>, String), b: &(Vec<u64>, String)) -> std::cmp::Ordering {
    use std::cmp::Ordering::*;
    let at = |v: &[u64], i: usize| v.get(i).copied().unwrap_or(0);
    for i in 0..a.0.len().max(b.0.len()) {
        match at(&a.0, i).cmp(&at(&b.0, i)) {
            Equal => {}
            other => return other,
        }
    }
    // A pre-release sorts before the release itself.
    match (a.1.is_empty(), b.1.is_empty()) {
        (true, false) => Greater,
        (false, true) => Less,
        _ => a.1.cmp(&b.1),
    }
}

/// Whether one term such as `>=1.2`, `~0.5` or `1.21.x` accepts `version`.
/// `None` when it cannot be judged.
fn term_matches(term: &str, version: &(Vec<u64>, String)) -> Option<bool> {
    if term == "*" {
        return Some(true);
    }
    let op = [">=", "<=", ">", "<", "=", "~", "^"].into_iter().find(|op| term.starts_with(op));
    let target = &term[op.map_or(0, str::len)..];
    // `1.21.x`: the leading parts must be equal.
    if let Some(prefix) = target.strip_suffix(".x").or_else(|| target.strip_suffix(".*")) {
        let prefix = parse(prefix.trim_end_matches(".x"))?.0;
        return Some(op.is_none() && version.0.starts_with(&prefix));
    }
    // A trailing `-` means "including pre-releases".
    let open = target.ends_with('-');
    let target = parse(target.trim_end_matches('-'))?;
    let mut version = version.clone();
    if open {
        version.1.clear();
    }
    let order = compare(&version, &target);
    let same = |n: usize| (0..n).all(|i| version.0.get(i).unwrap_or(&0) == target.0.get(i).unwrap_or(&0));
    Some(match op {
        Some(">=") => order.is_ge(),
        Some("<=") => order.is_le(),
        Some(">") => order.is_gt(),
        Some("<") => order.is_lt(),
        Some("~") => order.is_ge() && same(2),
        Some("^") => order.is_ge() && same(1),
        _ => order.is_eq(),
    })
}

/// A predicate is a string of terms that must all match, or an array of such
/// strings of which one must match. `None` when unsure, so nothing is reported.
fn matches(predicate: &Value, version: &str) -> Option<bool> {
    if let Some(any) = predicate.as_array() {
        let results: Vec<_> = any.iter().map(|p| matches(p, version)).collect();
        if results.contains(&Some(true)) {
            return Some(true);
        }
        return results.iter().all(|r| *r == Some(false)).then_some(false);
    }
    let text = predicate.as_str()?;
    if text.trim() == "*" {
        return Some(true);
    }
    let version = parse(version)?;
    let results: Vec<_> = text.split_whitespace().map(|t| term_matches(t, &version)).collect();
    if results.contains(&Some(false)) {
        return Some(false);
    }
    results.iter().all(|r| *r == Some(true)).then_some(true)
}

fn wanted(predicate: &Value) -> String {
    match predicate.as_array() {
        Some(any) => any.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(" or "),
        None => predicate.as_str().unwrap_or("*").to_string(),
    }
}

pub fn check(instance: &Path, game_version: &str) -> Vec<Problem> {
    let mods = read_mods(&instance.join("mods"));
    let mut active: HashMap<&str, (&str, &str)> = HashMap::new();
    let mut out = Vec::new();
    let mut add = |file: &str, text: String, fatal: bool| {
        out.push(Problem { file: file.to_string(), text, fatal });
    };
    for m in mods.iter().filter(|m| m.enabled) {
        let own = m.meta["id"].as_str().unwrap_or_default();
        for (id, version) in &m.provides {
            let previous = active.insert(id, (version, &m.file));
            // Bundled libraries may repeat; two copies of a top-level mod may not.
            if let Some((_, other)) = previous {
                let other_is_own = mods.iter().any(|o| o.file == other && o.meta["id"].as_str() == Some(id));
                if id == own && other_is_own {
                    add(&m.file, format!("Duplicate of {other}"), true);
                }
            }
        }
    }
    for m in mods.iter().filter(|m| m.enabled) {
        for (key, fatal) in [("depends", true), ("breaks", true), ("conflicts", false)] {
            for (id, predicate) in m.meta[key].as_object().into_iter().flatten() {
                if BUILTIN.contains(&id.as_str()) {
                    continue;
                }
                let found = if id == "minecraft" {
                    Some(game_version)
                } else {
                    active.get(id.as_str()).map(|(version, _)| *version)
                };
                let text = match (key, found) {
                    ("depends", None) => {
                        let off = mods.iter().any(|o| !o.enabled && o.provides.iter().any(|(p, _)| p == id));
                        if off { format!("Needs {id} (disabled)") } else { format!("Missing: {id}") }
                    }
                    ("depends", Some(v)) if matches(predicate, v) == Some(false) => {
                        format!("Needs {id} {} (have {v})", wanted(predicate))
                    }
                    ("breaks" | "conflicts", Some(v)) if matches(predicate, v) == Some(true) => {
                        format!("Incompatible with {id} {v}")
                    }
                    _ => continue,
                };
                add(&m.file, text, fatal);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    #[test]
    fn predicates() {
        assert_eq!(matches(&json!(">=1.2 <2"), "1.5.0+mc1"), Some(true));
        assert_eq!(matches(&json!("<1.2"), "1.2.0"), Some(false));
        assert_eq!(matches(&json!("1.21.x"), "1.21.11"), Some(true));
        assert_eq!(matches(&json!("~26.4-"), "26.4.1"), Some(true));
        assert_eq!(matches(&json!(["<1", ">=3"]), "3.1"), Some(true));
        assert_eq!(matches(&json!(">=1"), "24w14a"), None);
    }

    #[test]
    fn finds_missing_and_incompatible() {
        let dir = std::env::temp_dir().join(format!("astryx-modcheck-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("mods")).unwrap();
        let jar = |name: &str, meta: Value| {
            let mut w = zip::ZipWriter::new(std::fs::File::create(dir.join("mods").join(name)).unwrap());
            w.start_file("fabric.mod.json", zip::write::SimpleFileOptions::default()).unwrap();
            w.write_all(meta.to_string().as_bytes()).unwrap();
            w.finish().unwrap();
        };
        jar("a.jar", json!({"id": "a", "version": "1.0", "depends": {"lib": "*", "off": "*"}, "breaks": {"b": "<2"}}));
        jar("b.jar", json!({"id": "b", "version": "1.0"}));
        jar("c.jar.disabled", json!({"id": "off", "version": "1.0"}));
        let mut found: Vec<String> = check(&dir, "26.4").into_iter().map(|p| p.text).collect();
        std::fs::remove_dir_all(&dir).unwrap();
        found.sort();
        assert_eq!(found, ["Incompatible with b 1.0", "Missing: lib", "Needs off (disabled)"]);
    }
}
