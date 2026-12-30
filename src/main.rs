#![cfg_attr(all(target_os = "windows", not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod art;
mod auth;
mod avatar;
mod config;
mod curseforge;
mod export;
mod fsutil;
mod instance;
mod java;
mod launch;
mod loader;
mod logs;
mod modcheck;
mod modicons;
mod modpack;
mod modrinth;
mod mojang;
mod nbt;
mod packs;
mod ping;
mod playtime;
mod presence;
mod project;
mod screenshots;
mod selfupdate;
mod servers;
mod shared;
mod skins;
mod worlds;

use anyhow::{Context, Result};
use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;

use config::Config;

mod ui;

// Accent colours are user-configurable, so they live in atomics.
static ACCENT_RGB: AtomicU32 = AtomicU32::new(0x00A7_8BFA);
static ACCENT_DIM_RGB: AtomicU32 = AtomicU32::new(0x007C_3AED);

fn unpack_rgb(v: u32) -> Color32 {
    Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)
}

fn pack_rgb(c: [u8; 3]) -> u32 {
    ((c[0] as u32) << 16) | ((c[1] as u32) << 8) | c[2] as u32
}

fn accent() -> Color32 {
    unpack_rgb(ACCENT_RGB.load(Ordering::Relaxed))
}

fn accent_dim() -> Color32 {
    unpack_rgb(ACCENT_DIM_RGB.load(Ordering::Relaxed))
}

fn lighten(c: Color32, by: u8) -> Color32 {
    Color32::from_rgb(
        c.r().saturating_add(by),
        c.g().saturating_add(by),
        c.b().saturating_add(by),
    )
}
const BG: Color32 = Color32::from_rgb(8, 8, 10);
const PANEL: Color32 = Color32::from_rgb(15, 15, 19);
const CARD: Color32 = Color32::from_rgba_premultiplied(12, 12, 17, 178);
const CARD_HI: Color32 = Color32::from_rgba_premultiplied(36, 36, 45, 235);
const BORDER: Color32 = Color32::from_rgb(40, 40, 48);
const BORDER_HI: Color32 = Color32::from_rgb(66, 66, 78);
const TEXT: Color32 = Color32::from_rgb(238, 238, 243);
const MUTED: Color32 = Color32::from_rgb(145, 145, 156);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Mods,
    New,
    Settings,
    Instance,
    Account,
    Skins,
    Patch,
    Help,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DetailTab {
    Mods,
    Packs,
    Worlds,
    Servers,
    Screenshots,
    Logs,
    Settings,
}

/// Window icon, the same logo as the side bar.
fn app_icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("bundled icon")
}

fn main() -> eframe::Result<()> {
    launch::load_data_dir();
    selfupdate::cleanup();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([900.0, 600.0])
            .with_icon(app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Astryx",
        options,
        Box::new(|cc| {
            let mut fonts = egui::FontDefinitions::default();
            fonts.font_data.insert(
                "nebula_retro".into(),
                egui::FontData::from_static(include_bytes!("../assets/fonts/PressStart2P-Regular.ttf")),
            );
            fonts.families.insert(
                egui::FontFamily::Name("nebula_retro".into()),
                vec!["nebula_retro".to_owned()],
            );
            fonts.font_data.insert(
                "title".into(),
                egui::FontData::from_static(include_bytes!("../assets/fonts/AstryxTitle.ttf")),
            );
            fonts.families.insert(egui::FontFamily::Name("title".into()), vec!["title".to_owned()]);
            fonts.font_data.insert(
                "jost".into(),
                egui::FontData::from_static(include_bytes!("../assets/fonts/Jost-Regular.ttf")),
            );
            // Jost first; egui's own fonts stay behind it for missing glyphs.
            fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "jost".to_owned());
            cc.egui_ctx.set_fonts(fonts);
            setup_style(&cc.egui_ctx);
            Ok(Box::new(NebulaApp::new()))
        }),
    )
}

fn setup_style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    let mut visuals = egui::Visuals::dark();

    visuals.override_text_color = Some(TEXT);
    visuals.panel_fill = BG;
    visuals.window_fill = PANEL;
    visuals.extreme_bg_color = CARD;
    visuals.faint_bg_color = CARD;
    visuals.selection.bg_fill = accent_dim();
    visuals.selection.stroke = Stroke::new(1.0_f32, Color32::WHITE);
    visuals.hyperlink_color = accent();
    // No sharp corners anywhere.
    visuals.window_rounding = Rounding::ZERO;
    visuals.menu_rounding = Rounding::ZERO;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.window_shadow = egui::epaint::Shadow {
        offset: Vec2::new(0.0, 12.0),
        blur: 32.0,
        spread: 0.0,
        color: Color32::from_black_alpha(140),
    };
    visuals.popup_shadow = visuals.window_shadow;

    visuals.widgets.noninteractive.bg_fill = CARD;
    visuals.widgets.noninteractive.weak_bg_fill = CARD;
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, MUTED);
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.noninteractive.rounding = Rounding::ZERO;
    visuals.widgets.inactive.bg_fill = CARD_HI;
    visuals.widgets.inactive.weak_bg_fill = CARD_HI;
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT);
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.inactive.rounding = Rounding::ZERO;
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(40, 40, 48);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(40, 40, 48);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent());
    visuals.widgets.hovered.rounding = Rounding::ZERO;
    visuals.widgets.active.bg_fill = accent_dim();
    visuals.widgets.active.weak_bg_fill = accent_dim();
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, accent());
    visuals.widgets.active.rounding = Rounding::ZERO;
    visuals.widgets.open.bg_fill = Color32::from_rgb(32, 32, 36);
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.open.rounding = Rounding::ZERO;

    style.visuals = visuals;
    style.animation_time = 0.24;
    style.spacing.item_spacing = Vec2::new(12.0, 10.0);
    style.spacing.button_padding = Vec2::new(16.0, 8.0);
    style.spacing.interact_size = Vec2::new(44.0, 28.0);
    style.spacing.combo_width = 140.0;
    // Explicitly bind every text style to the retro font so nothing falls back
    // to the system font.
    style
        .text_styles
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(26.0));
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(15.0));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(14.0));
    style
        .text_styles
        .insert(egui::TextStyle::Small, egui::FontId::proportional(12.0));
    ctx.set_style(style);
    ctx.style_mut(|style| {
        style.spacing.scroll.floating = false;
        style.spacing.item_spacing = Vec2::new(10.0, 10.0);
        style.spacing.button_padding = Vec2::new(16.0, 8.0);
        style.spacing.scroll.bar_width = 10.0;
        style.spacing.scroll.bar_inner_margin = 8.0;
    });
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let mix = |from: u8, to: u8| (from as f32 + (to as f32 - from as f32) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

fn primary_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).color(Color32::WHITE).strong())
        .fill(accent_dim())
        .stroke(Stroke::new(1.0_f32, lerp_color(accent_dim(), accent(), 0.55)))
        .rounding(Rounding::ZERO)
        .min_size(Vec2::new(0.0, 34.0))
}

fn ghost_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).color(TEXT).strong())
        .fill(CARD_HI)
        .stroke(Stroke::new(1.0_f32, BORDER_HI))
        .rounding(Rounding::ZERO)
        .min_size(Vec2::new(0.0, 34.0))
}

struct NebulaApp {
    status: String,
    versions: Vec<mojang::VersionEntry>,
    selected_version: Option<usize>,
    loading_versions: bool,
    progress: Arc<Mutex<String>>,

    mod_query: String,
    mod_curseforge: bool,
    mod_rec_key: String,
    mod_results: Vec<modrinth::ProjectHit>,
    mod_searching: bool,
    installed_mods: Vec<modrinth::ModEntry>,
    installed_packs: Vec<modrinth::ModEntry>,
    installed_shaders: Vec<modrinth::ModEntry>,
    /// Which pack type the browse page lists; `None` lists mods.
    browse_packs: Option<modrinth::PackKind>,
    /// The browse page lists modpacks (Modrinth only); takes over from `browse_packs`.
    browse_modpacks: bool,
    updates: Vec<(String, modrinth::UpdateInfo)>,
    checking_updates: bool,
    mod_problems: Vec<modcheck::Problem>,
    mods_checked: f64,
    mod_offset: u32,
    mod_requested: u32,
    mod_more: bool,
    mod_failed: bool,
    inst_mc: String,
    inst_loader: String,
    mods_stamp: Option<(std::path::PathBuf, std::time::SystemTime)>,

    loaders: Vec<String>,
    selected_loader: usize,

    session: Option<auth::Session>,
    accounts: Vec<auth::Session>,
    intro: bool,
    intro_start: Option<f64>,
    onboarding: bool,
    onboarding_path: String,
    onboarding_err: String,
    onboarding_pick: Option<Receiver<Option<std::path::PathBuf>>>,
    offline_open: bool,
    offline_name: String,
    offline_err: String,
    offline_fresh: bool,
    auth_pending: Option<auth::DeviceCodeInfo>,
    auth_rx: Option<Receiver<auth::AuthEvent>>,

    page: Page,
    anim_page: Page,
    page_anim_start: f64,
    page_dir: f32,
    config: Config,
    instances: Vec<instance::InstanceSummary>,
    mods_instance: Option<String>,
    import_open: bool,
    import_path: String,
    /// (instance folder, cause, explanation) of a crash not yet dismissed.
    crash: Option<(String, &'static str, String)>,
    initial_fetch_started: bool,

    new_name: String,
    detail_dir: Option<String>,
    detail_tab: DetailTab,
    /// Packs tab: which kind is listed, and its files.
    packs_view: modrinth::PackKind,
    pack_files: Vec<packs::PackFile>,
    topo: Option<egui::TextureHandle>,
    topo_bg: Option<egui::TextureHandle>,
    art: art::Art,
    dash: ui::Dash,
    mod_icons: modicons::ModIcons,
    head: Option<egui::TextureHandle>,
    head_uuid: String,
    head_rx: Option<Receiver<(String, Option<egui::ColorImage>)>>,
    applied_accent: u64,

    /// Concurrent installs/launches. Replaces the old single `busy` + overlay.
    active_launches: Vec<ActiveLaunch>,
    presence: presence::Presence,
    next_launch_id: u64,

    /// Events from launch threads, tagged with their launch id.
    launch_rx: Option<Receiver<(u64, LaunchEvent)>>,
    launch_tx: Option<Sender<(u64, LaunchEvent)>>,

    /// Instance being renamed (dir) and the new name being typed.
    rename_dir: Option<String>,
    rename_text: String,
    /// Instance awaiting delete confirmation.
    delete_dir: Option<String>,

    /// Per-instance override editor state (populated when the detail page opens).
    inst_java: String,
    inst_memory: u32,
    inst_notes: String,
    inst_jvm_args: String,
    inst_width: u32,
    inst_height: u32,
    inst_fullscreen: bool,

    ver_rx: Option<Receiver<Result<Vec<mojang::VersionEntry>>>>,
    mod_rx: Option<Receiver<Result<Vec<modrinth::ProjectHit>>>>,
    project_view: Option<ui::ProjectView>,
    project_images: project::ImageCache,
    update_rx: Option<Receiver<Updates>>,

    upd: selfupdate::State,
    upd_rx: Option<Receiver<selfupdate::Event>>,
    upd_started: bool,
    upd_manual: bool,

    skins: ui::SkinState,
    blackhole: Option<ui::BlackHole>,
    worlds: ui::WorldState,
    servers: ui::ServerState,
    shots: ui::ShotState,
    logs: ui::LogState,
}

/// Result of a mod update check: (file name, newer version).
type Updates = Result<Vec<(String, modrinth::UpdateInfo)>>;

#[derive(Debug)]
enum LaunchEvent {
    Progress(String),
    Done(Result<String>),
}

/// One in-flight install or launch task.
#[derive(Clone, Debug)]
struct ActiveLaunch {
    id: u64,
    name: String,
    mc_version: String,
    kind: LaunchKind,
    status: String,
    progress: String,
    failed: Option<String>,
    cancelled: bool,
    done: bool,
    cancel: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    /// Live progress text written by the worker thread.
    live: Arc<Mutex<String>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LaunchKind {
    Install,
    Launch,
    /// World backup or restore.
    Task,
}

fn scan_instances() -> Vec<instance::InstanceSummary> {
    instance::list()
}

/// Picks the instance the Mods page works on: an explicitly chosen instance,
/// then the instance matching the Home selection, then the first instance.
fn resolve_mods_target(
    mods_instance: Option<&str>,
    instances: &[instance::InstanceSummary],
    selected_version: Option<&str>,
    selected_loader: &str,
) -> Option<(String, String, String)> {
    if let Some(dir) = mods_instance {
        if let Some(inst) = instances.iter().find(|inst| inst.dir == dir) {
            return Some((inst.dir.clone(), inst.mc_version.clone(), inst.loader.clone()));
        }
    }
    if let Some(version) = selected_version {
        if let Some(inst) = instances.iter().find(|inst| inst.dir == version) {
            return Some((inst.dir.clone(), inst.mc_version.clone(), inst.loader.clone()));
        }
        return Some((
            version.to_string(),
            version.to_string(),
            selected_loader.to_string(),
        ));
    }
    instances
        .first()
        .map(|inst| (inst.dir.clone(), inst.mc_version.clone(), inst.loader.clone()))
}

fn open_path(path: &std::path::Path) {
    #[cfg(windows)]
    let opener = "explorer";
    #[cfg(not(windows))]
    let opener = "xdg-open";
    let _ = std::process::Command::new(opener).arg(path).spawn();
}

fn is_modpack_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("mrpack") || ext.eq_ignore_ascii_case("zip"))
        .unwrap_or(false)
        || path.join("mmc-pack.json").is_file()
}

#[cfg(windows)]
fn pick_modpack_file() -> Option<String> {
    rfd::FileDialog::new()
        .set_title("Import modpack")
        .add_filter("Modpacks", &["mrpack", "zip"])
        .pick_file()
        .map(|path| path.to_string_lossy().to_string())
}

#[cfg(not(windows))]
fn pick_modpack_file() -> Option<String> {
    if let Ok(output) = Command::new("zenity")
        .args([
            "--file-selection",
            "--title=Import modpack",
            "--file-filter=Modpacks (*.mrpack *.zip) | *.mrpack *.zip",
        ])
        .output()
    {
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !path.is_empty() {
                return Some(path);
            }
        }
    }
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".to_string());
    if let Ok(output) = Command::new("kdialog")
        .args([
            "--getopenfilename",
            &home,
            "*.mrpack *.zip|Modpacks",
        ])
        .output()
    {
        if output.status.success() {
            let path = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if !path.is_empty() {
                return Some(path);
            }
        }
    }
    None
}

impl NebulaApp {
    fn new() -> Self {
        let config = Config::load();
        let session = auth::load_session().ok().flatten();
        let status = match &session {
            Some(s) => format!("Signed in as {}.", s.name),
            None => "Choose a version to get started.".to_string(),
        };
        Self {
            status,
            versions: Vec::new(),
            selected_version: None,
            loading_versions: false,
            progress: Arc::new(Mutex::new(String::new())),
            mod_query: String::new(),
            mod_curseforge: false,
            mod_rec_key: String::new(),
            mod_results: Vec::new(),
            mod_searching: false,
            installed_mods: Vec::new(),
            installed_packs: Vec::new(),
            installed_shaders: Vec::new(),
            browse_packs: None,
            browse_modpacks: false,
            updates: Vec::new(),
            checking_updates: false,
            mod_problems: Vec::new(),
            mods_checked: 0.0,
            mod_offset: 0,
            mod_requested: 0,
            mod_more: false,
            mod_failed: false,
            inst_mc: String::new(),
            inst_loader: String::new(),
            mods_stamp: None,
            loaders: vec![
                "Vanilla".into(),
                "Fabric".into(),
                "Quilt".into(),
                "NeoForge".into(),
                "Forge".into(),
            ],
            selected_loader: 0,
            session,
            accounts: auth::list_accounts(),
            intro: config.show_intro,
            intro_start: None,
            onboarding: launch::needs_onboarding(),
            onboarding_path: launch::default_data_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default(),
            onboarding_err: String::new(),
            onboarding_pick: None,
            offline_open: false,
            offline_name: String::new(),
            offline_err: String::new(),
            offline_fresh: false,
            auth_pending: None,
            auth_rx: None,
            skins: Default::default(),
            blackhole: None,
            worlds: Default::default(),
            servers: Default::default(),
            shots: Default::default(),
            logs: Default::default(),
            page: Page::Home,
            anim_page: Page::Home,
            page_anim_start: f64::NEG_INFINITY,
            page_dir: 1.0,
            config: config.clone(),
            instances: scan_instances(),
            mods_instance: None,
            import_open: false,
            import_path: String::new(),
            crash: None,
            initial_fetch_started: false,
            new_name: String::new(),
            detail_dir: None,
            detail_tab: DetailTab::Mods,
            packs_view: modrinth::PackKind::Resource,
            pack_files: Vec::new(),
            topo: None,
            topo_bg: None,
            art: art::Art::new(),
            dash: ui::Dash::new(),
            mod_icons: modicons::ModIcons::new(),
            head: None,
            head_uuid: String::new(),
            head_rx: None,
            applied_accent: 0,
            active_launches: Vec::new(),
            presence: presence::Presence::start(),
            next_launch_id: 0,
            launch_rx: None,
            launch_tx: None,
            rename_dir: None,
            rename_text: String::new(),
            delete_dir: None,
            inst_java: config.java_path.clone(),
            inst_memory: config.memory_mb,
            inst_notes: String::new(),
            inst_jvm_args: String::new(),
            inst_width: 0,
            inst_height: 0,
            inst_fullscreen: false,
            ver_rx: None,
            mod_rx: None,
            project_view: None,
            project_images: project::ImageCache::new(),
            update_rx: None,
            upd: selfupdate::State::Idle,
            upd_rx: None,
            upd_started: false,
            upd_manual: false,
        }
    }

    fn selected_version_id(&self) -> Option<String> {
        self.selected_version
            .and_then(|i| self.versions.get(i))
            .map(|v| v.id.clone())
    }

    fn loader_label(&self) -> String {
        self.loaders
            .get(self.selected_loader)
            .cloned()
            .unwrap_or_default()
    }

    /// The instance that the Mods page operates on: an explicitly chosen
    /// instance, otherwise the one matching the Home selection, otherwise the
    /// only/first installed instance.
    fn is_any_launch_active(&self) -> bool {
        self.active_launches.iter().any(|l| !l.done)
    }

    /// One shared channel carries the events of every running task.
    fn launch_sender(&mut self) -> Sender<(u64, LaunchEvent)> {
        if let (Some(tx), Some(_)) = (&self.launch_tx, &self.launch_rx) {
            return tx.clone();
        }
        let (tx, rx) = mpsc::channel();
        self.launch_rx = Some(rx);
        self.launch_tx = Some(tx.clone());
        tx
    }

    fn mods_target(&self) -> Option<(String, String, String)> {
        let selected = self.selected_version_id();
        let loader = self.loader_label();
        resolve_mods_target(
            self.mods_instance.as_deref(),
            &self.instances,
            selected.as_deref(),
            &loader,
        )
    }

    /// Lists the files of the pack kind shown on the Packs tab.
    pub(crate) fn refresh_packs(&mut self) {
        self.pack_files = self
            .mods_target()
            .and_then(|(dir, _, _)| launch::instance_dir(&dir).ok())
            .map(|path| packs::list(self.packs_view, &path))
            .unwrap_or_default();
    }

    /// Reloads the mod list when the mods folder changes on disk.
    fn watch_mods_folder(&mut self, ctx: &egui::Context) {
        if !matches!(self.page, Page::Mods | Page::Instance) {
            return;
        }
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
        // Installs refresh the list themselves when they finish.
        if self.active_launches.iter().any(|l| !l.done) {
            return;
        }
        let now = ctx.input(|i| i.time);
        if now - self.mods_checked < 1.0 {
            return;
        }
        self.mods_checked = now;
        let stamp = self
            .mods_target()
            .and_then(|(dir, _, _)| launch::instance_dir(&dir).ok())
            .and_then(|path| {
                let modified = std::fs::metadata(path.join("mods")).ok()?.modified().ok()?;
                Some((path, modified))
            });
        if stamp != self.mods_stamp {
            self.mods_stamp = stamp;
            let pending = std::mem::take(&mut self.updates);
            self.refresh_mods();
            let installed = &self.installed_mods;
            self.updates = pending
                .into_iter()
                .filter(|(project, info)| {
                    installed
                        .iter()
                        .any(|m| &m.project_id == project && m.version_id != info.version_id)
                })
                .collect();
        }
    }

    fn refresh_mods(&mut self) {
        self.installed_mods = match self.mods_target() {
            Some((dir, _, _)) => launch::instance_dir(&dir)
                .map(|path| modrinth::installed_entries(&path))
                .unwrap_or_default(),
            None => Vec::new(),
        };
        let target = self.mods_target();
        self.mod_problems = match &target {
            Some((dir, version, loader)) if loader == "Fabric" || loader == "Quilt" => launch::instance_dir(dir)
                .map(|path| modcheck::check(&path, version))
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let packs = |kind| match &target {
            Some((dir, _, _)) => launch::instance_dir(dir)
                .map(|path| modrinth::load_pack_manifest(kind, &path).mods)
                .unwrap_or_default(),
            None => Vec::new(),
        };
        self.installed_packs = packs(modrinth::PackKind::Resource);
        self.installed_shaders = packs(modrinth::PackKind::Shader);
        self.refresh_packs();
        self.updates.clear();
        self.mod_icons.clear();
    }

    /// Applies accent colour, interface scale and cover-art settings.
    fn apply_appearance(&mut self, ctx: &egui::Context) {
        let (accent_rgb, dim_rgb) = self.config.accent_colors();
        let key = (1u64 << 48) | ((pack_rgb(accent_rgb) as u64) << 24) | pack_rgb(dim_rgb) as u64;
        if key != self.applied_accent {
            self.applied_accent = key;
            ACCENT_RGB.store(pack_rgb(accent_rgb), Ordering::Relaxed);
            ACCENT_DIM_RGB.store(pack_rgb(dim_rgb), Ordering::Relaxed);
            setup_style(ctx);
        }
        if (ctx.zoom_factor() - self.config.ui_scale).abs() > 0.001 {
            ctx.set_zoom_factor(self.config.ui_scale);
        }
        self.art.enabled = self.config.show_cover_art;
    }

    /// Loads the signed-in account's head in the background.
    fn update_head(&mut self, ctx: &egui::Context) {
        let uuid = self.session.as_ref().map(|s| s.uuid.clone()).unwrap_or_default();
        if uuid != self.head_uuid {
            self.head_uuid = uuid.clone();
            self.head = None;
            self.head_rx = None;
            if !uuid.is_empty() {
                let (tx, rx) = mpsc::channel();
                self.head_rx = Some(rx);
                let ctx = ctx.clone();
                thread::spawn(move || {
                    let img = avatar::fetch_head(&uuid);
                    let _ = tx.send((uuid, img));
                    ctx.request_repaint();
                });
            }
        }
        let got = self.head_rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some((uuid, img)) = got {
            self.head_rx = None;
            if uuid == self.head_uuid {
                self.head = img.map(|i| {
                    ctx.load_texture("player-head", i, egui::TextureOptions::NEAREST)
                });
            }
        }
    }

    fn start_refresh(&mut self, ctx: egui::Context) {
        if self.loading_versions {
            return;
        }
        self.loading_versions = true;
        self.status = "Fetching versions...".to_string();
        let (tx, rx) = mpsc::channel();
        self.ver_rx = Some(rx);
        thread::spawn(move || {
            let res = mojang::VersionManifest::fetch().map(|m| m.supported_releases());
            let _ = tx.send(res);
            ctx.request_repaint();
        });
    }
}

impl eframe::App for NebulaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.apply_appearance(ctx);
        self.paint_ambient(ctx);
        if self.intro {
            self.intro_ui(ctx);
            return;
        }
        if self.onboarding {
            self.onboarding_ui(ctx);
            return;
        }
        if !self.initial_fetch_started && self.versions.is_empty() && !self.loading_versions {
            self.initial_fetch_started = true;
            self.start_refresh(ctx.clone());
        }

        self.poll_receivers(ctx);
        self.watch_mods_folder(ctx);
        if playtime::take_dirty() {
            self.instances = scan_instances();
        }
        // Keep the "Running" labels current while a game is open.
        if !playtime::running().is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_secs(5));
        }
        if !self.upd_started {
            self.upd_started = true;
            self.check_update(ctx, false);
        }
        self.poll_selfupdate();

        if let Some(path) = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .find_map(|file| file.path.clone())
        }) {
            if self.page == Page::Skins && path.extension().is_some_and(|x| x.eq_ignore_ascii_case("png")) {
                self.choose_skin(ctx, &path);
            } else if is_modpack_file(&path) {
                self.import_path = path.to_string_lossy().to_string();
                self.import_open = true;
            } else {
                self.status = "Drop a .mrpack, CurseForge .zip or Prism instance to import it.".to_string();
            }
        }

        let previous_page = self.page;

        self.paint_home_art(ctx);
        self.side_bar(ctx);
        // The design has no status bar on Home; it returns when there is news.
        if self.page != Page::Home || !self.status.is_empty() {
            self.bottom_bar(ctx);
        }
        self.launch_panel(ctx);
        self.blackhole_overlay(ctx);

        let now = ctx.input(|i| i.time);
        if self.page != self.anim_page {
            let rank = |p: Page| match p {
                Page::Home => 0,
                Page::Instance | Page::New => 1,
                Page::Skins => 2,
                Page::Patch => 3,
                Page::Mods => 4,
                Page::Account => 5,
                Page::Settings => 6,
                Page::Help => 7,
            };
            self.page_dir = if rank(self.page) >= rank(self.anim_page) { 1.0 } else { -1.0 };
            self.anim_page = self.page;
            self.page_anim_start = now;
        }
        let progress = (((now - self.page_anim_start) / 0.30) as f32).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - progress).powi(4);
        if progress < 1.0 {
            ctx.request_repaint();
        }

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::TRANSPARENT).inner_margin(egui::Margin::symmetric(48.0, 24.0)))
            .show(ctx, |ui| {
                ui.set_opacity(eased);
                let dx = self.page_dir * (1.0 - eased) * 48.0;
                // Card grids size themselves from the width, so a scrollbar that
                // comes and goes would resize them every frame.
                let bar = if self.page == Page::Mods {
                    egui::scroll_area::ScrollBarVisibility::AlwaysVisible
                } else {
                    egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
                };
                // The main menu fits the window and does not scroll.
                if self.page == Page::Home {
                    ui::slide_in(ui, dx, |ui| self.home_ui(ui, ctx));
                    return;
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .scroll_bar_visibility(bar)
                    .show(ui, |ui| {
                        ui::slide_in(ui, dx, |ui| match self.page {
                            Page::Home => {}
                            Page::Mods => self.mods_ui(ui, ctx),
                            Page::New => self.new_ui(ui, ctx),
                            Page::Settings => {
                                ui::motion::page_begin(ui, "settings");
                                self.settings_ui(ui);
                                ui::motion::page_end(ui);
                            }
                            Page::Instance => self.instance_ui(ui, ctx),
                            Page::Account => {
                                ui::motion::page_begin(ui, "account");
                                self.account_ui(ui);
                                ui::motion::page_end(ui);
                            }
                            Page::Skins => {
                                ui::motion::page_begin(ui, "skins");
                                self.skins_ui(ui, ctx);
                                ui::motion::page_end(ui);
                            }
                            Page::Patch => self.patch_ui(ui),
                            Page::Help => self.help_ui(ui, ctx),
                        })
                    });
            });

        let viewing = self
            .detail_dir
            .as_ref()
            .filter(|_| self.page == Page::Instance)
            .and_then(|dir| self.instances.iter().find(|i| &i.dir == dir))
            .map(|i| format!("{} · {}", i.name, i.mc_version));
        self.presence
            .update(self.config.discord_presence, self.config.show_server, viewing);

        if self.page != previous_page {
            if !self.is_any_launch_active() {
                self.status.clear();
            }
            match self.page {
                Page::Mods => {
                    if self.mods_instance.is_none() && !self.config.last_played.is_empty() {
                        self.mods_instance = Some(self.config.last_played.clone());
                    }
                    self.refresh_mods();
                }
                Page::Home => self.instances = scan_instances(),
                _ => {}
            }
        }

        self.auth_window(ctx);
        self.offline_window(ctx);
        self.crash_window(ctx);

        if self.import_open {
            self.import_window(ctx);
        }

        if let Some(dir) = self.delete_dir.clone() {
            let mut open = true;
            egui::Window::new("Delete instance")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::new(0.0, ui::motion::rise_dy(ctx, "delete")))
                .show(ctx, |ui| {
                    ui.set_min_width(360.0);
                    ui.label(
                        RichText::new(format!("Delete \"{dir}\"?"))
                            .size(15.0)
                            .strong(),
                    );
                    ui.label(
                        RichText::new(
                            "This removes the instance folder and all of its worlds, mods, and configs. It cannot be undone.",
                        )
                        .color(MUTED)
                        .size(12.0),
                    );
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Delete").color(Color32::WHITE))
                                    .fill(Color32::from_rgb(190, 60, 60))
                                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(150, 50, 50)))
                                    .rounding(Rounding::ZERO)
                                    .min_size(Vec2::new(80.0, 34.0)),
                            )
                            .clicked()
                        {
                            let _ = instance::delete(&dir);
                            self.instances = scan_instances();
                            self.delete_dir = None;
                            if self.detail_dir.as_deref() == Some(&dir) {
                                self.detail_dir = None;
                                self.page = Page::Home;
                            }
                            if self.config.last_played == dir {
                                self.config.last_played = String::new();
                                let _ = self.config.save();
                            }
                            self.status = "Instance deleted.".to_string();
                        }
                        if ui.add(ghost_button("Cancel")).clicked() {
                            self.delete_dir = None;
                        }
                    });
                });
            if !open {
                self.delete_dir = None;
            }
        }

        if self.is_any_launch_active()
            || self.loading_versions
            || self.mod_searching
            || self.auth_rx.is_some()
            || self.launch_rx.is_some()
        {
            // Poll background work at ~30 fps instead of redrawing every vsync.
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inst(dir: &str, mc: &str, loader: &str) -> instance::InstanceSummary {
        instance::InstanceSummary {
            dir: dir.to_string(),
            name: dir.to_string(),
            mc_version: mc.to_string(),
            loader: loader.to_string(),
            loader_version: String::new(),
            modpack: None,
            version_url: String::new(),
            java_path: None,
            memory_mb: None,
            notes: String::new(),
            jvm_args: String::new(),
            width: None,
            height: None,
            fullscreen: None,
            playtime_secs: 0,
        }
    }

    #[test]
    fn mods_target_prefers_explicit_instance() {
        let instances = vec![inst("pack", "1.20.1", "Forge"), inst("1.21.11", "1.21.11", "Fabric")];
        let target = resolve_mods_target(Some("pack"), &instances, Some("1.21.11"), "Fabric");
        assert_eq!(target, Some(("pack".into(), "1.20.1".into(), "Forge".into())));
    }

    #[test]
    fn mods_target_uses_selected_instance_metadata() {
        let instances = vec![inst("pack", "1.20.1", "Forge")];
        let target = resolve_mods_target(None, &instances, Some("pack"), "Vanilla");
        assert_eq!(target, Some(("pack".into(), "1.20.1".into(), "Forge".into())));
    }

    #[test]
    fn mods_target_falls_back_to_selected_version() {
        let instances = vec![inst("pack", "1.20.1", "Forge")];
        let target = resolve_mods_target(None, &instances, Some("1.21.11"), "NeoForge");
        assert_eq!(
            target,
            Some(("1.21.11".into(), "1.21.11".into(), "NeoForge".into()))
        );
    }

    #[test]
    fn mods_target_falls_back_to_first_instance() {
        let instances = vec![inst("pack", "1.20.1", "Forge")];
        let target = resolve_mods_target(None, &instances, None, "Vanilla");
        assert_eq!(target, Some(("pack".into(), "1.20.1".into(), "Forge".into())));
    }

    #[test]
    fn mods_target_is_empty_without_instances_or_selection() {
        assert_eq!(resolve_mods_target(None, &[], None, "Vanilla"), None);
    }
}
