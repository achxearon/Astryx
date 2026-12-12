use anyhow::{Context, Result};
use serde::Deserialize;

const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const MIN_VERSION: &str = "1.21.11";

#[derive(Debug, Deserialize)]
pub struct VersionManifest {
    pub latest: Latest,
    pub versions: Vec<VersionEntry>,
}

#[derive(Debug, Deserialize)]
pub struct Latest {
    pub release: String,
    #[allow(dead_code)]
    pub snapshot: String,
}

#[derive(Debug, Deserialize, Clone)]
pub struct VersionEntry {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    #[serde(rename = "releaseTime")]
    #[allow(dead_code)]
    pub release_time: String,
}

impl VersionManifest {
    pub fn fetch() -> Result<Self> {
        let resp = crate::launch::shared_client()
            .get(MANIFEST_URL)
            .send()
            .context("failed to fetch version manifest")?
            .error_for_status()
            .context("version manifest returned error status")?;
        resp.json().context("failed to parse version manifest")
    }

    /// Releases from MIN_VERSION up to latest, in manifest order (newest first).
    pub fn supported_releases(&self) -> Vec<VersionEntry> {
        let mut out = Vec::new();
        let mut found_min = false;
        for v in &self.versions {
            if v.kind != "release" {
                continue;
            }
            // Manifest is newest-first; include releases until MIN_VERSION.
            out.push(v.clone());
            if v.id == MIN_VERSION {
                found_min = true;
                break;
            }
        }
        // If MIN_VERSION wasn't encountered (e.g. future change), fall back to latest only.
        if !found_min {
            out.clear();
            if let Some(latest) = self
                .versions
                .iter()
                .find(|v| v.kind == "release" && v.id == self.latest.release)
            {
                out.push(latest.clone());
            }
        }
        out
    }
}
