//! Screenshots in `<instance>/screenshots`.

use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub struct Shot {
    /// File name, for example `2026-12-13_21.30.45.png`.
    pub name: String,
    pub path: PathBuf,
    pub modified: Option<SystemTime>,
}

pub fn dir(instance: &Path) -> PathBuf {
    instance.join("screenshots")
}

fn is_image(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg"].iter().any(|ext| lower.ends_with(ext))
}

/// Screenshots, newest first.
pub fn list(instance: &Path) -> Vec<Shot> {
    let Ok(entries) = fs::read_dir(dir(instance)) else { return Vec::new() };
    let mut shots: Vec<Shot> = entries
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            is_image(&name).then(|| Shot {
                modified: e.metadata().and_then(|m| m.modified()).ok(),
                path: e.path(),
                name,
            })
        })
        .collect();
    shots.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| b.name.cmp(&a.name)));
    shots
}

/// Deletes one screenshot by file name. Only plain image files inside the
/// screenshots folder can be removed.
pub fn delete(instance: &Path, name: &str) -> Result<()> {
    if name.is_empty() || name.contains(['/', '\\']) || name == "." || name == ".." || !is_image(name) {
        bail!("not a screenshot: {name}");
    }
    let path = dir(instance).join(name);
    if !path.is_file() {
        bail!("{name} no longer exists");
    }
    fs::remove_file(&path).with_context(|| format!("could not delete {name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("astryx-shots-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("screenshots")).unwrap();
        dir
    }

    #[test]
    fn lists_only_images_newest_first() {
        let dir = temp("list");
        let shots = dir.join("screenshots");
        for name in ["2026-01-01_10.00.00.png", "2026-01-02_10.00.00.png", "x.JPG", "notes.txt"] {
            fs::write(shots.join(name), b"x").unwrap();
        }
        fs::create_dir(shots.join("folder.png")).unwrap();
        let names: Vec<String> = list(&dir).into_iter().map(|s| s.name).collect();
        assert_eq!(names.len(), 3);
        assert!(!names.contains(&"notes.txt".to_string()));
        assert!(!names.contains(&"folder.png".to_string()));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn missing_folder_is_empty() {
        assert!(list(Path::new("/nonexistent/astryx")).is_empty());
    }

    #[test]
    fn delete_is_limited_to_screenshots() {
        let dir = temp("delete");
        fs::write(dir.join("screenshots/a.png"), b"x").unwrap();
        fs::write(dir.join("options.txt"), b"x").unwrap();
        for bad in ["../options.txt", "..\\options.txt", "options.txt", "", "..", "missing.png"] {
            assert!(delete(&dir, bad).is_err(), "{bad}");
        }
        assert!(dir.join("options.txt").exists());
        delete(&dir, "a.png").unwrap();
        assert!(!dir.join("screenshots/a.png").exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
