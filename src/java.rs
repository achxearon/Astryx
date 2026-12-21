//! Java discovery and download (Eclipse Temurin JRE via the Adoptium API).

use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use crate::launch;

fn set_progress(progress: &Mutex<String>, msg: String) {
    if let Ok(mut p) = progress.lock() {
        *p = msg;
    }
}

/// True when the setting means "pick Java automatically".
pub fn is_auto(setting: &str) -> bool {
    let s = setting.trim();
    s.is_empty() || s == "java"
}

/// Parses the major version out of `java -version` output.
pub fn parse_major(output: &str) -> Option<u32> {
    let start = output.find('"')? + 1;
    let rest = &output[start..];
    let end = rest.find('"')?;
    let ver = &rest[..end];
    let mut parts = ver.split(['.', '_', '-', '+']);
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 {
        parts.next()?.parse().ok() // 1.8.0_xxx -> 8
    } else {
        Some(first)
    }
}

/// Keeps Windows from opening a console window for a child process.
pub(crate) fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    cmd
}

pub fn major_of(java: &Path) -> Option<u32> {
    let out = quiet(&mut Command::new(java)).arg("-version").output().ok()?;
    let text = String::from_utf8_lossy(&out.stderr).to_string()
        + &String::from_utf8_lossy(&out.stdout);
    parse_major(&text)
}

/// File name of the Java launcher on this system.
const JAVA_BIN: &str = if cfg!(windows) { "java.exe" } else { "java" };

fn managed_root() -> Result<PathBuf> {
    Ok(launch::data_dir()?.join("java"))
}

fn managed_java(major: u32) -> Option<PathBuf> {
    let dir = managed_root().ok()?.join(major.to_string());
    let candidate = dir.join("bin").join(JAVA_BIN);
    candidate.is_file().then_some(candidate)
}

fn candidates() -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    if let Some(home) = std::env::var_os("JAVA_HOME") {
        out.push(PathBuf::from(home).join("bin").join(JAVA_BIN));
    }
    let mut roots: Vec<PathBuf> = vec![PathBuf::from("/usr/lib/jvm"), PathBuf::from("/usr/lib64/jvm")];
    if let Some(home) = std::env::var_os("HOME") {
        let home = PathBuf::from(home);
        roots.push(home.join(".sdkman/candidates/java"));
        roots.push(home.join(".jdks"));
    }
    for root in roots {
        if let Ok(entries) = fs::read_dir(root) {
            for e in entries.flatten() {
                out.push(e.path().join("bin").join(JAVA_BIN));
            }
        }
    }
    out.push(PathBuf::from("java"));
    out
}

/// Finds an installed Java: exact major first, otherwise the lowest newer one.
fn find_installed(required: u32) -> Option<PathBuf> {
    if let Some(p) = managed_java(required) {
        return Some(p);
    }
    let mut best: Option<(u32, PathBuf)> = None;
    for path in candidates() {
        if path.is_absolute() && !path.is_file() {
            continue;
        }
        let Some(major) = major_of(&path) else { continue };
        if major < required {
            continue;
        }
        if major == required {
            return Some(path);
        }
        if best.as_ref().map(|(m, _)| major < *m).unwrap_or(true) {
            best = Some((major, path));
        }
    }
    best.map(|(_, p)| p)
}

fn untar_stripped(archive: &Path, dest: &Path) -> Result<()> {
    let status = Command::new("tar")
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(dest)
        .arg("--strip-components=1")
        .status()
        .context("failed to run tar")?;
    if !status.success() {
        bail!("tar exited with {status}");
    }
    Ok(())
}

/// Extracts a zip into `dest`, dropping the top-level folder.
fn unzip_stripped(archive: &Path, dest: &Path) -> Result<()> {
    let mut zip = zip::ZipArchive::new(fs::File::open(archive)?)?;
    for i in 0..zip.len() {
        if crate::modrinth::cancel_requested() {
            bail!("install cancelled");
        }
        if crate::modrinth::cancel_requested() {
            bail!("install cancelled");
        }
        let mut entry = zip.by_index(i)?;
        // `enclosed_name` rejects paths that would escape `dest`.
        let Some(name) = entry.enclosed_name() else { continue };
        let rel: PathBuf = name.components().skip(1).collect();
        if rel.as_os_str().is_empty() {
            continue;
        }
        let out = dest.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&out)?;
        } else {
            if let Some(parent) = out.parent() {
                fs::create_dir_all(parent)?;
            }
            std::io::copy(&mut entry, &mut fs::File::create(&out)?)?;
        }
    }
    Ok(())
}

fn download_jre(major: u32, progress: &Mutex<String>) -> Result<PathBuf> {
    let root = managed_root()?;
    fs::create_dir_all(&root).context("failed to create java dir")?;
    let os = if cfg!(windows) { "windows" } else { "linux" };
    let arch = if cfg!(target_arch = "aarch64") { "aarch64" } else { "x64" };
    let url = format!(
        "https://api.adoptium.net/v3/binary/latest/{major}/ga/{os}/{arch}/jre/hotspot/normal/eclipse"
    );
    set_progress(progress, format!("Downloading Java {major}..."));
    let archive = root.join(format!(
        "jre-{major}.{}",
        if cfg!(windows) { "zip" } else { "tar.gz" }
    ));
    let _ = fs::remove_file(&archive);
    launch::download_verified(&url, &archive, None, None)
        .with_context(|| format!("failed to download Java {major}"))?;

    set_progress(progress, format!("Unpacking Java {major}..."));
    let tmp = root.join(format!("{major}.tmp"));
    let _ = fs::remove_dir_all(&tmp);
    fs::create_dir_all(&tmp)?;
    // Windows downloads are zips, unpacked here because `tar` may be missing (Wine).
    // Linux keeps `tar`, which preserves permissions and links.
    let unpacked = if cfg!(windows) {
        unzip_stripped(&archive, &tmp)
    } else {
        untar_stripped(&archive, &tmp)
    };
    let _ = fs::remove_file(&archive);
    if let Err(e) = unpacked {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e).with_context(|| format!("failed to unpack Java {major}"));
    }
    let dest = root.join(major.to_string());
    let _ = fs::remove_dir_all(&dest);
    fs::rename(&tmp, &dest).context("failed to install Java")?;
    managed_java(major).with_context(|| format!("Java {major} unpacked without bin/java"))
}

/// Resolves the Java executable to launch with. A user-set path always wins.
pub fn resolve(setting: &str, required: Option<u32>, progress: &Mutex<String>) -> Result<String> {
    if !is_auto(setting) {
        return Ok(setting.trim().to_string());
    }
    let required = required.unwrap_or(8);
    if let Some(path) = find_installed(required) {
        return Ok(path.to_string_lossy().to_string());
    }
    let path = download_jre(required, progress)?;
    Ok(path.to_string_lossy().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions() {
        assert_eq!(parse_major("openjdk version \"21.0.4\" 2024"), Some(21));
        assert_eq!(parse_major("java version \"1.8.0_392\""), Some(8));
        assert_eq!(parse_major("openjdk version \"25\" 2025"), Some(25));
        assert_eq!(parse_major("nothing"), None);
    }

    #[test]
    fn unzip_drops_top_folder() {
        use std::io::Write;
        let dir = std::env::temp_dir().join(format!("astryx-unzip-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let archive = dir.join("jre.zip");
        let mut zip = zip::ZipWriter::new(fs::File::create(&archive).unwrap());
        zip.start_file("jdk-25/bin/java.exe", zip::write::SimpleFileOptions::default()).unwrap();
        zip.write_all(b"x").unwrap();
        zip.finish().unwrap();
        unzip_stripped(&archive, &dir.join("out")).unwrap();
        assert_eq!(fs::read(dir.join("out/bin/java.exe")).unwrap(), b"x");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn auto_setting() {
        assert!(is_auto(""));
        assert!(is_auto("java"));
        assert!(!is_auto("/usr/bin/java"));
    }
}
