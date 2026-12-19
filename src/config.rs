use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::launch;

fn default_java() -> String {
    "java".to_string()
}

fn default_memory() -> u32 {
    2048
}

fn default_width() -> u32 {
    1280
}

fn default_height() -> u32 {
    720
}

fn default_theme() -> String {
    "Dark".to_string()
}

fn default_accent() -> String {
    "Violet".to_string()
}

fn default_accent_custom() -> [u8; 3] {
    [167, 139, 250]
}

fn default_scale() -> f32 {
    1.0
}

fn default_card_size() -> String {
    "Medium".to_string()
}

fn default_true() -> bool {
    true
}

/// Named accent colours: (name, accent, darker shade for fills).
pub const ACCENT_PRESETS: [(&str, [u8; 3], [u8; 3]); 8] = [
    ("Violet", [167, 139, 250], [124, 58, 237]),
    ("Blue", [96, 165, 250], [37, 99, 235]),
    ("Cyan", [103, 232, 249], [8, 145, 178]),
    ("Green", [110, 231, 183], [5, 150, 105]),
    ("Gold", [250, 204, 21], [202, 138, 4]),
    ("Orange", [251, 146, 60], [234, 88, 12]),
    ("Red", [248, 113, 113], [220, 38, 38]),
    ("Pink", [244, 114, 182], [219, 39, 119]),
];

pub const SCALE_STEPS: [f32; 6] = [0.8, 0.9, 1.0, 1.1, 1.25, 1.5];

#[derive(Clone, PartialEq, Serialize, Deserialize)]
pub struct Config {
    #[serde(default = "default_java")]
    pub java_path: String,
    #[serde(default = "default_memory")]
    pub memory_mb: u32,
    #[serde(default)]
    pub close_after_launch: bool,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_width")]
    pub window_width: u32,
    #[serde(default = "default_height")]
    pub window_height: u32,
    #[serde(default)]
    pub last_played: String,
    /// Optional override for the CurseForge key built into the release.
    #[serde(default)]
    pub curseforge_key: String,
    /// Accent colour preset name, or "Custom".
    #[serde(default = "default_accent")]
    pub accent: String,
    #[serde(default = "default_accent_custom")]
    pub accent_custom: [u8; 3],
    /// Interface zoom, 1.0 = 100%.
    #[serde(default = "default_scale")]
    pub ui_scale: f32,
    /// "Small", "Medium" or "Large" cards in Browse mods.
    #[serde(default = "default_card_size")]
    pub mod_card_size: String,
    /// Background glow and dot grid.
    #[serde(default = "default_true")]
    pub show_background: bool,
    /// Minecraft version cover art on Home and Library.
    #[serde(default = "default_true")]
    pub show_cover_art: bool,
    #[serde(default = "default_true")]
    pub discord_presence: bool,
    /// Keep the Discord activity while a game runs after the launcher closes.
    #[serde(default = "default_true")]
    pub keep_presence: bool,
    /// Show the multiplayer server address in the Discord activity.
    #[serde(default = "default_true")]
    pub show_server: bool,
    /// Logo splash on startup.
    #[serde(default = "default_true")]
    pub show_intro: bool,
    /// Black hole animation while an instance starts.
    #[serde(default = "default_true")]
    pub launch_animation: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            java_path: default_java(),
            memory_mb: default_memory(),
            close_after_launch: false,
            theme: default_theme(),
            window_width: default_width(),
            window_height: default_height(),
            last_played: String::new(),
            curseforge_key: String::new(),
            accent: default_accent(),
            accent_custom: default_accent_custom(),
            ui_scale: default_scale(),
            mod_card_size: default_card_size(),
            show_background: true,
            show_cover_art: true,
            discord_presence: true,
            keep_presence: true,
            show_server: true,
            show_intro: true,
            launch_animation: true,
        }
    }
}

fn path() -> Result<PathBuf> {
    Ok(launch::data_dir()?.join("config.json"))
}

/// Set `CURSEFORGE_API_KEY` when building. Never committed to the repo.
pub const BUNDLED_CF_KEY: Option<&str> = option_env!("CURSEFORGE_API_KEY");

impl Config {
    /// The user's key if set, else the one supplied at build time.
    pub fn cf_key(&self) -> String {
        match self.curseforge_key.trim() {
            "" => BUNDLED_CF_KEY.unwrap_or("").to_string(),
            key => key.to_string(),
        }
    }

    pub fn load() -> Self {
        let mut config: Config = path()
            .ok()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        config.memory_mb = config.memory_mb.clamp(512, 8192);
        config.window_width = config.window_width.clamp(320, 7680);
        config.window_height = config.window_height.clamp(240, 4320);
        config.ui_scale = config.ui_scale.clamp(0.7, 1.6);
        if config.ui_scale.is_nan() {
            config.ui_scale = 1.0;
        }
        if config.java_path.trim().is_empty() {
            config.java_path = default_java();
        }
        config
    }

    /// (accent, darker accent) as RGB.
    pub fn accent_colors(&self) -> ([u8; 3], [u8; 3]) {
        if let Some((_, a, d)) = ACCENT_PRESETS.iter().find(|(n, _, _)| *n == self.accent) {
            return (*a, *d);
        }
        let c = self.accent_custom;
        let dim = |v: u8| (v as f32 * 0.7) as u8;
        (c, [dim(c[0]), dim(c[1]), dim(c[2])])
    }

    pub fn mod_card_min_width(&self) -> f32 {
        match self.mod_card_size.as_str() {
            "Small" => 140.0,
            "Large" => 220.0,
            _ => 170.0,
        }
    }

    pub fn reset_appearance(&mut self) {
        self.accent = default_accent();
        self.accent_custom = default_accent_custom();
        self.ui_scale = default_scale();
        self.mod_card_size = default_card_size();
        self.show_background = true;
        self.show_cover_art = true;
    }

    pub fn save(&self) -> Result<()> {
        let path = path()?;
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).context("failed to create config dir")?;
        }
        let text = serde_json::to_string_pretty(self).context("failed to encode config")?;
        fs::write(&path, text).context("failed to write config")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_config_files_get_new_defaults() {
        let c: Config = serde_json::from_str(r#"{"memory_mb": 4096}"#).unwrap();
        assert_eq!(c.memory_mb, 4096);
        assert_eq!(c.accent, "Violet");
        assert!((c.ui_scale - 1.0).abs() < f32::EPSILON);
        assert!(c.show_background && c.show_cover_art);
        assert_eq!(c.accent_colors().0, [167, 139, 250]);
    }

    #[test]
    fn custom_accent_gets_darker_shade() {
        let c = Config {
            accent: "Custom".into(),
            accent_custom: [200, 100, 50],
            ..Config::default()
        };
        let (a, d) = c.accent_colors();
        assert_eq!(a, [200, 100, 50]);
        assert_eq!(d, [140, 70, 35]);
    }
}
