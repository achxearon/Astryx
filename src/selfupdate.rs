//! In-app updates: checks GitHub Releases and replaces the running binary.

use crate::*;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://api.github.com/repos/achxearon/Nebula/releases/latest";

#[cfg(target_os = "windows")]
const ASSET: &str = "Nebula-windows-x86_64.exe";
#[cfg(not(target_os = "windows"))]
const ASSET: &str = "Nebula-x86_64.AppImage";

#[derive(Clone)]
pub struct Release {
    pub version: String,
    url: String,
}

#[derive(Clone)]
pub enum State {
    Idle,
    Checking,
    UpToDate,
    Available(Release),
    Downloading(Release, f32),
    Ready,
}

pub enum Event {
    Checked(Result<Option<Release>>),
    Progress(f32),
    Done(Result<()>),
}

fn parse(v: &str) -> Vec<u32> {
    v.trim_start_matches('v')
        .split('.')
        .map_while(|p| p.parse().ok())
        .collect()
}

fn is_newer(latest: &str, current: &str) -> bool {
    parse(latest) > parse(current)
}

fn check() -> Result<Option<Release>> {
    let json: serde_json::Value = launch::shared_client()
        .get(LATEST)
        .header("Accept", "application/vnd.github+json")
        .send()
        .context("could not reach GitHub")?
        .error_for_status()
        .context("GitHub returned an error")?
        .json()
        .context("unexpected response from GitHub")?;
    let tag = json["tag_name"].as_str().context("release has no tag")?;
    if !is_newer(tag, VERSION) {
        return Ok(None);
    }
    let url = json["assets"]
        .as_array()
        .and_then(|a| a.iter().find(|x| x["name"] == ASSET))
        .and_then(|x| x["browser_download_url"].as_str())
        .context("release has no download for this platform")?;
    Ok(Some(Release {
        version: tag.trim_start_matches('v').to_string(),
        url: url.to_string(),
    }))
}

/// The file that gets replaced: the AppImage on Linux, the exe on Windows.
fn target() -> Result<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        Ok(std::env::current_exe()?)
    }
    #[cfg(not(target_os = "windows"))]
    {
        std::env::var_os("APPIMAGE")
            .map(PathBuf::from)
            .context("Updates work from the AppImage. Download the new version from GitHub.")
    }
}

fn sibling(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

fn install(tmp: &Path, target: &Path) -> Result<()> {
    #[cfg(target_os = "windows")]
    {
        // A running exe can be renamed but not overwritten.
        let old = sibling(target, ".old");
        let _ = std::fs::remove_file(&old);
        std::fs::rename(target, &old).context("could not move the current exe")?;
        if let Err(e) = std::fs::rename(tmp, target) {
            let _ = std::fs::rename(&old, target);
            return Err(e).context("could not install the new exe");
        }
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(tmp, std::fs::Permissions::from_mode(0o755))?;
        std::fs::rename(tmp, target).context("could not replace the AppImage")
    }
}

fn apply(rel: &Release, tx: &Sender<Event>, ctx: &egui::Context) -> Result<()> {
    let target = target()?;
    let tmp = sibling(&target, ".new");
    let result = (|| -> Result<()> {
        let mut res = launch::shared_client()
            .get(&rel.url)
            .send()
            .context("download failed")?
            .error_for_status()
            .context("download failed")?;
        let total = res.content_length().unwrap_or(0);
        let mut file = std::fs::File::create(&tmp).context("could not write next to the app")?;
        let mut buf = [0u8; 64 * 1024];
        let (mut got, mut last) = (0u64, 0.0_f32);
        loop {
            let n = res.read(&mut buf).context("download interrupted")?;
            if n == 0 {
                break;
            }
            file.write_all(&buf[..n])?;
            got += n as u64;
            if total > 0 {
                let p = got as f32 / total as f32;
                if p - last >= 0.01 {
                    last = p;
                    let _ = tx.send(Event::Progress(p));
                    ctx.request_repaint();
                }
            }
        }
        file.flush()?;
        drop(file);
        if total > 0 && got != total {
            anyhow::bail!("download incomplete");
        }
        install(&tmp, &target)
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

/// Removes the exe left behind by the previous update (Windows).
pub fn cleanup() {
    #[cfg(target_os = "windows")]
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(sibling(&exe, ".old"));
    }
}

fn restart() -> ! {
    if let Ok(path) = target() {
        let _ = Command::new(path)
            .env_remove("APPIMAGE")
            .env_remove("APPDIR")
            .env_remove("ARGV0")
            .env_remove("OWD")
            .spawn();
    }
    std::process::exit(0)
}

impl NebulaApp {
    pub(crate) fn check_update(&mut self, ctx: &egui::Context, manual: bool) {
        if matches!(self.upd, State::Checking | State::Downloading(..)) {
            return;
        }
        self.upd = State::Checking;
        self.upd_manual = manual;
        let (tx, rx) = mpsc::channel();
        self.upd_rx = Some(rx);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(Event::Checked(check()));
            ctx.request_repaint();
        });
    }

    pub(crate) fn install_update(&mut self, ctx: &egui::Context, rel: Release) {
        self.upd = State::Downloading(rel.clone(), 0.0);
        let (tx, rx) = mpsc::channel();
        self.upd_rx = Some(rx);
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = apply(&rel, &tx, &ctx);
            let _ = tx.send(Event::Done(res));
            ctx.request_repaint();
        });
    }

    pub(crate) fn restart_app(&self) -> ! {
        restart()
    }

    pub(crate) fn poll_selfupdate(&mut self) {
        let Some(rx) = &self.upd_rx else { return };
        let events: Vec<Event> = rx.try_iter().collect();
        for event in events {
            match event {
                Event::Checked(Ok(Some(rel))) => self.upd = State::Available(rel),
                Event::Checked(Ok(None)) => {
                    self.upd = State::UpToDate;
                    if self.upd_manual {
                        self.status = "You are on the latest version.".to_string();
                    }
                }
                Event::Checked(Err(e)) => {
                    self.upd = State::Idle;
                    if self.upd_manual {
                        self.status = format!("Update check failed: {e:#}");
                    }
                }
                Event::Progress(p) => {
                    if let State::Downloading(rel, _) = &self.upd {
                        self.upd = State::Downloading(rel.clone(), p);
                    }
                }
                Event::Done(Ok(())) => self.upd = State::Ready,
                Event::Done(Err(e)) => {
                    if let State::Downloading(rel, _) = &self.upd {
                        self.upd = State::Available(rel.clone());
                    }
                    self.status = format!("Update failed: {e:#}");
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_numerically() {
        assert!(is_newer("v0.1.10", "0.1.2"));
        assert!(is_newer("0.2.0", "0.1.9"));
        assert!(!is_newer("v0.1.2", "0.1.2"));
        assert!(!is_newer("0.1.1", "0.1.2"));
    }
}
