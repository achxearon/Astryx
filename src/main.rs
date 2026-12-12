mod art;
mod auth;
mod avatar;
mod config;
mod curseforge;
mod instance;
mod java;
mod launch;
mod loader;
mod modicons;
mod modpack;
mod modrinth;
mod mojang;
mod presence;

use anyhow::{Context, Result};
use eframe::egui::{self, Align2, Color32, FontId, Rect, RichText, Rounding, Sense, Stroke, Vec2};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{self, Receiver};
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
const BG: Color32 = Color32::from_rgb(10, 10, 12);
const PANEL: Color32 = Color32::from_rgb(10, 10, 12);
const CARD: Color32 = Color32::from_rgba_premultiplied(18, 18, 24, 205);
const CARD_HI: Color32 = Color32::from_rgba_premultiplied(32, 32, 40, 225);
const BORDER: Color32 = Color32::from_rgba_premultiplied(24, 24, 24, 24);
const TEXT: Color32 = Color32::from_rgb(236, 236, 241);
const MUTED: Color32 = Color32::from_rgb(152, 152, 160);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Mods,
    New,
    Settings,
    Instance,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum DetailTab {
    Mods,
    Worlds,
    Logs,
    Settings,
}

/// Window icon: the 10x10 spiral galaxy used as the brand mark, scaled up.
fn app_icon() -> egui::IconData {
    const G: [&str; 10] = [
        "..........", "....mmddd.", "...ml....d", "...ll.....", "...lww....",
        "....wwl...", ".....ll...", "d....lm...", ".dddmm....", "..........",
    ];
    const SCALE: usize = 12;
    const SIZE: usize = 10 * SCALE;
    let mut rgba = vec![0u8; SIZE * SIZE * 4];
    for (y, row) in G.iter().enumerate() {
        for (x, ch) in row.bytes().enumerate() {
            let c: [u8; 4] = match ch {
                b'w' => [255, 255, 255, 255],
                b'l' => [167, 139, 250, 255],
                b'm' => [124, 58, 237, 255],
                b'd' => [76, 29, 149, 255],
                _ => continue,
            };
            for dy in 0..SCALE {
                for dx in 0..SCALE {
                    let i = ((y * SCALE + dy) * SIZE + x * SCALE + dx) * 4;
                    rgba[i..i + 4].copy_from_slice(&c);
                }
            }
        }
    }
    egui::IconData { rgba, width: SIZE as u32, height: SIZE as u32 }
}

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1180.0, 760.0])
            .with_min_inner_size([900.0, 600.0])
            .with_icon(app_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "Nebula",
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
    visuals.window_fill = CARD;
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
    visuals.widgets.hovered.bg_fill = Color32::from_rgb(38, 38, 43);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(38, 38, 43);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, accent_dim());
    visuals.widgets.hovered.rounding = Rounding::ZERO;
    visuals.widgets.active.bg_fill = accent_dim();
    visuals.widgets.active.weak_bg_fill = accent_dim();
    visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, accent());
    visuals.widgets.active.rounding = Rounding::ZERO;
    visuals.widgets.open.bg_fill = Color32::from_rgb(32, 32, 36);
    visuals.widgets.open.bg_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.widgets.open.rounding = Rounding::ZERO;

    style.visuals = visuals;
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
        .stroke(Stroke::NONE)
        .rounding(Rounding::ZERO)
        .min_size(Vec2::new(0.0, 34.0))
}

fn ghost_button(text: &str) -> egui::Button<'static> {
    egui::Button::new(RichText::new(text.to_string()).color(TEXT).strong())
        .fill(CARD_HI)
        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(48, 48, 53)))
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
    updates: Vec<(String, modrinth::UpdateInfo)>,
    checking_updates: bool,

    loaders: Vec<String>,
    selected_loader: usize,

    session: Option<auth::Session>,
    accounts: Vec<auth::Session>,
    offline_open: bool,
    offline_name: String,
    offline_err: String,
    offline_fresh: bool,
    auth_pending: Option<auth::DeviceCodeInfo>,
    auth_rx: Option<Receiver<auth::AuthEvent>>,

    page: Page,
    config: Config,
    instances: Vec<instance::InstanceSummary>,
    mods_instance: Option<String>,
    import_open: bool,
    import_path: String,
    initial_fetch_started: bool,

    new_name: String,
    detail_dir: Option<String>,
    detail_tab: DetailTab,
    topo: Option<egui::TextureHandle>,
    topo_bg: Option<egui::TextureHandle>,
    art: art::Art,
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

    /// Instance being renamed (dir) and the new name being typed.
    rename_dir: Option<String>,
    rename_text: String,
    /// Instance awaiting delete confirmation.
    delete_dir: Option<String>,

    /// Per-instance override editor state (populated when the detail page opens).
    inst_java: String,
    inst_memory: u32,

    ver_rx: Option<Receiver<Result<Vec<mojang::VersionEntry>>>>,
    mod_rx: Option<Receiver<Result<Vec<modrinth::ProjectHit>>>>,
    update_rx: Option<Receiver<Result<Vec<(String, modrinth::UpdateInfo)>>>>,

}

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
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LaunchKind {
    Install,
    Launch,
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
    let _ = std::process::Command::new("xdg-open").arg(path).spawn();
}

fn is_modpack_file(path: &std::path::Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .map(|ext| ext.eq_ignore_ascii_case("mrpack") || ext.eq_ignore_ascii_case("zip"))
        .unwrap_or(false)
}

fn pick_modpack_file() -> Option<String> {
    if let Ok(output) = Command::new("zenity")
        .args([
            "--file-selection",
            "--title=Import modpack",
            "--file-filter=Modrinth modpacks (*.mrpack) | *.mrpack",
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
            "*.mrpack|Modrinth modpacks",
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
            updates: Vec::new(),
            checking_updates: false,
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
            offline_open: false,
            offline_name: String::new(),
            offline_err: String::new(),
            offline_fresh: false,
            auth_pending: None,
            auth_rx: None,
            page: Page::Home,
            config: config.clone(),
            instances: scan_instances(),
            mods_instance: None,
            import_open: false,
            import_path: String::new(),
            initial_fetch_started: false,
            new_name: String::new(),
            detail_dir: None,
            detail_tab: DetailTab::Mods,
            topo: None,
            topo_bg: None,
            art: art::Art::new(),
            mod_icons: modicons::ModIcons::new(),
            head: None,
            head_uuid: String::new(),
            head_rx: None,
            applied_accent: 0,
            active_launches: Vec::new(),
            presence: presence::Presence::start(),
            next_launch_id: 0,
            launch_rx: None,
            rename_dir: None,
            rename_text: String::new(),
            delete_dir: None,
            inst_java: config.java_path.clone(),
            inst_memory: config.memory_mb,
            ver_rx: None,
            mod_rx: None,
            update_rx: None,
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

    fn refresh_mods(&mut self) {
        self.installed_mods = match self.mods_target() {
            Some((dir, _, _)) => launch::instance_dir(&dir)
                .map(|path| modrinth::installed_entries(&path))
                .unwrap_or_default(),
            None => Vec::new(),
        };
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

    fn start_install(&mut self, launch_after: bool, ctx: egui::Context) {
        let Some(idx) = self.selected_version else {
            return;
        };
        let Some(entry) = self.versions.get(idx).cloned() else {
            return;
        };
        let custom_name = self.new_name.trim().to_string();
        let display_name = if custom_name.is_empty() {
            entry.id.clone()
        } else {
            custom_name.clone()
        };
        let id = self.next_launch_id;
        self.next_launch_id += 1;
        let launch_name = display_name.clone();
        let launch_kind = if launch_after {
            LaunchKind::Launch
        } else {
            LaunchKind::Install
        };
        let progress = Arc::new(Mutex::new(String::new()));
        self.active_launches.push(ActiveLaunch {
            id,
            name: launch_name.clone(),
            mc_version: entry.id.clone(),
            kind: launch_kind,
            status: if launch_after { "Launching..." } else { "Installing..." }.to_string(),
            progress: String::new(),
            failed: None,
            cancelled: false,
            done: false,
            cancel: Arc::new(AtomicBool::new(false)),
            child: Arc::new(Mutex::new(None)),
        });
        let launch_idx = self.active_launches.len() - 1;
        let (tx, rx) = mpsc::channel();
        self.launch_rx = Some(rx);
        let (win_w, win_h) = (self.config.window_width, self.config.window_height);
        let java = self.config.java_path.clone();
        let memory_mb = self.config.memory_mb;
        let loader_name = self.loader_label();
        let session = self.session.clone();
        let entry = entry.clone();
        let display_name_for_meta = display_name.clone();
        let progress_clone = progress.clone();
        ctx.request_repaint();

        let launch_id = id;
        let tx = tx.clone();
        let cancel = self.active_launches[launch_idx].cancel.clone();
        let child_slot = self.active_launches[launch_idx].child.clone();
        thread::spawn(move || {
            let _ = (|| -> Result<()> {
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Cancelled.".to_string()))));
                    return Ok(());
                }
                let _ = tx.send((
                    launch_id,
                    LaunchEvent::Progress("Fetching version...".to_string()),
                ));
                let base_json = launch::fetch_version_json(&entry)?;
                let base_meta = launch::version_meta_from_json(&base_json)?;
                let (meta, loader_version) = loader::install_exact(
                    loader::Loader::from_label(&loader_name),
                    &base_json,
                    &base_meta,
                    None,
                    &progress_clone,
                )?;
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Cancelled.".to_string()))));
                    return Ok(());
                }
                // Each instance gets its own folder so two instances can share a
                // Minecraft version and loader without colliding.
                let dir_name = instance::unique_dir(&display_name_for_meta)?;
                let mut plan = launch::install_into(
                    &meta,
                    &dir_name,
                    progress_clone.clone(),
                    cancel.clone(),
                )?;
                let is_modpack = instance::load(&plan.game_dir)
                    .map(|m| m.modpack.is_some())
                    .unwrap_or(false);
                if !is_modpack {
                    let instance_meta = instance::InstanceMeta {
                        name: display_name_for_meta.clone(),
                        mc_version: entry.id.clone(),
                        loader: loader_name.clone(),
                        loader_version,
                        modpack: None,
                        version_url: entry.url.clone(),
                        java_path: if java::is_auto(&java) { None } else { Some(java.clone()) },
                        memory_mb: Some(memory_mb),
                    };
                    instance::save(&plan.game_dir, &instance_meta)?;
                }
                plan.java = java::resolve(
                    &java,
                    meta.java_version.as_ref().map(|j| j.major_version),
                    &progress_clone,
                )?;
                plan.memory_mb = memory_mb;
                plan.width = win_w;
                plan.height = win_h;
                if let Some(session) = session {
                    let session = auth::ensure_valid(&session)?;
                    plan.user_type = auth::user_type(&session).to_string();
                    plan.username = session.name;
                    plan.uuid = session.uuid;
                    plan.access_token = session.access_token;
                }
                if launch_after {
                    if cancel.load(Ordering::Relaxed) {
                        let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Cancelled.".to_string()))));
                        return Ok(());
                    }
                    let _ = tx.send((
                        launch_id,
                        LaunchEvent::Progress("Starting game...".to_string()),
                    ));
                    let child = launch::launch(&plan)?;
                    *child_slot.lock().unwrap() = Some(child);
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Launched.".to_string()))));
                } else {
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Install complete.".to_string()))));
                }
                Ok(())
            })();
            ctx.request_repaint();
        });
    }

    fn start_instance(&mut self, dir: String, ctx: egui::Context) {
        let Some(inst) = self
            .instances
            .iter()
            .find(|candidate| candidate.dir == dir)
            .cloned()
        else {
            self.status = format!("Instance {dir} was not found.");
            return;
        };

        let id = self.next_launch_id;
        self.next_launch_id += 1;
        let progress = Arc::new(Mutex::new(String::new()));
        self.active_launches.push(ActiveLaunch {
            id,
            name: inst.name.clone(),
            mc_version: inst.mc_version.clone(),
            kind: LaunchKind::Launch,
            status: "Launching...".to_string(),
            progress: String::new(),
            failed: None,
            cancelled: false,
            done: false,
            cancel: Arc::new(AtomicBool::new(false)),
            child: Arc::new(Mutex::new(None)),
        });
        let launch_idx = self.active_launches.len() - 1;
        let (tx, rx) = mpsc::channel();
        self.launch_rx = Some(rx);
        let (win_w, win_h) = (self.config.window_width, self.config.window_height);
        let session = self.session.clone();
        let java = inst
            .java_path
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.config.java_path)
            .to_string();
        let memory_mb = inst.memory_mb.unwrap_or(self.config.memory_mb);
        let loader_label = inst.loader.clone();
        let mc_version = inst.mc_version.clone();
        let version_url = inst.version_url.clone();
        let loader_version = inst.loader_version.clone();
        let progress_clone = progress.clone();
        ctx.request_repaint();

        self.config.last_played = dir.clone();
        let _ = self.config.save();

        let launch_id = id;
        let tx = tx.clone();
        let cancel = self.active_launches[launch_idx].cancel.clone();
        let child_slot = self.active_launches[launch_idx].child.clone();
        thread::spawn(move || {
            let _ = (|| -> Result<()> {
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Cancelled.".to_string()))));
                    return Ok(());
                }
                let _ = tx.send((
                    launch_id,
                    LaunchEvent::Progress("Fetching version...".to_string()),
                ));
                let base_json = if version_url.is_empty() {
                    let manifest = mojang::VersionManifest::fetch()?;
                    let entry = manifest
                        .versions
                        .iter()
                        .find(|version| version.id == mc_version)
                        .with_context(|| {
                            format!(
                                "Minecraft {} is not in the version manifest",
                                mc_version
                            )
                        })?;
                    launch::fetch_version_json(entry)?
                } else {
                    launch::fetch_json_url(&version_url)?
                };
                let base_meta = launch::version_meta_from_json(&base_json)?;
                let exact = if loader_version.is_empty() {
                    None
                } else {
                    Some(loader_version.as_str())
                };
                let (meta, _) = loader::install_exact(
                    loader::Loader::from_label(&loader_label),
                    &base_json,
                    &base_meta,
                    exact,
                    &progress_clone,
                )?;
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Cancelled.".to_string()))));
                    return Ok(());
                }
                let mut plan =
                    launch::install_into(&meta, &dir, progress_clone.clone(), cancel.clone())?;
                plan.java = java::resolve(
                    &java,
                    meta.java_version.as_ref().map(|j| j.major_version),
                    &progress_clone,
                )?;
                plan.memory_mb = memory_mb;
                plan.width = win_w;
                plan.height = win_h;
                if let Some(session) = session {
                    let session = auth::ensure_valid(&session)?;
                    plan.user_type = auth::user_type(&session).to_string();
                    plan.username = session.name;
                    plan.uuid = session.uuid;
                    plan.access_token = session.access_token;
                }
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Cancelled.".to_string()))));
                    return Ok(());
                }
                let _ = tx.send((
                    launch_id,
                    LaunchEvent::Progress("Starting game...".to_string()),
                ));
                let child = launch::launch(&plan)?;
                *child_slot.lock().unwrap() = Some(child);
                let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Launched.".to_string()))));
                Ok(())
            })();
            ctx.request_repaint();
        });
    }

    /// Cancel a specific in-flight launch by id, killing its game process if
    /// already spawned.
    fn cancel_launch(&mut self, id: u64) {
        if let Some(launch) = self.active_launches.iter_mut().find(|l| l.id == id && !l.done) {
            launch.cancelled = true;
            launch.cancel.store(true, Ordering::Relaxed);
            if let Ok(mut guard) = launch.child.lock() {
                if let Some(mut child) = guard.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
    }

    fn start_modpack_import(&mut self, source: String, ctx: egui::Context) {
        if source.trim().is_empty() {
            return;
        }
        let id = self.next_launch_id;
        self.next_launch_id += 1;
        let progress = Arc::new(Mutex::new(String::new()));
        self.active_launches.push(ActiveLaunch {
            id,
            name: "Modpack import".to_string(),
            mc_version: String::new(),
            kind: LaunchKind::Install,
            status: "Importing modpack...".to_string(),
            progress: String::new(),
            failed: None,
            cancelled: false,
            done: false,
            cancel: Arc::new(AtomicBool::new(false)),
            child: Arc::new(Mutex::new(None)),
        });
        let launch_idx = self.active_launches.len() - 1;
        let (tx, rx) = mpsc::channel();
        self.launch_rx = Some(rx);
        let source = source.trim().to_string();
        let progress_clone = progress.clone();
        ctx.request_repaint();

        let launch_id = id;
        let tx = tx.clone();
        let cancel = self.active_launches[launch_idx].cancel.clone();
        thread::spawn(move || {
            let _ = (|| -> Result<()> {
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Cancelled.".to_string()))));
                    return Ok(());
                }
                let _ = tx.send((
                    launch_id,
                    LaunchEvent::Progress("Reading modpack...".to_string()),
                ));
                let pack = modpack::import(&source, &progress_clone, cancel.clone())?;
                let _ = tx.send((
                    launch_id,
                    LaunchEvent::Done(Ok(format!(
                        "Imported modpack: {} ({} / {} {})",
                        pack.name, pack.mc_version, pack.loader, pack.loader_version
                    ))),
                ));
                Ok(())
            })();
            ctx.request_repaint();
        });
    }

    fn start_mod_search(&mut self, ctx: egui::Context) {
        let Some((_, version, loader)) = self.mods_target() else {
            return;
        };
        let query = self.mod_query.trim().to_string();
        if self.mod_searching {
            return;
        }
        let use_cf = self.mod_curseforge;
        let cf_key = self.config.cf_key();
        if use_cf && cf_key.trim().is_empty() {
            self.status = "Add your CurseForge API key in Settings first.".to_string();
            return;
        }
        self.mod_searching = true;
        self.status = "Searching mods...".to_string();
        let (tx, rx) = mpsc::channel();
        self.mod_rx = Some(rx);
        thread::spawn(move || {
            let res = if use_cf {
                curseforge::search(&cf_key, &query, &version, &loader, 20)
            } else {
                modrinth::search(&query, &version, &loader, 20)
            };
            let _ = tx.send(res);
            ctx.request_repaint();
        });
    }

    fn start_mod_install(&mut self, project_id: String, title: String, ctx: egui::Context) {
        let Some((instance, version, loader)) = self.mods_target() else {
            return;
        };
        if loader == "Vanilla" {
            self.status = "Choose Fabric, Quilt, NeoForge or Forge to install mods.".to_string();
            return;
        }
        let Ok(instance) = launch::instance_dir(&instance) else {
            return;
        };
        let id = self.next_launch_id;
        self.next_launch_id += 1;
        self.active_launches.push(ActiveLaunch {
            id,
            name: format!("Install {title}"),
            mc_version: version.clone(),
            kind: LaunchKind::Install,
            status: "Installing mod...".to_string(),
            progress: String::new(),
            failed: None,
            cancelled: false,
            done: false,
            cancel: Arc::new(AtomicBool::new(false)),
            child: Arc::new(Mutex::new(None)),
        });
        let (tx, rx) = mpsc::channel();
        self.launch_rx = Some(rx);
        let progress = self.progress.clone();
        ctx.request_repaint();

        let launch_id = id;
        let tx = tx.clone();
        let cf_key = self.config.cf_key();
        thread::spawn(move || {
            let _ = (|| -> Result<()> {
                let installed = if project_id.starts_with(curseforge::ID_PREFIX) {
                    curseforge::install_with_dependencies(
                        &cf_key,
                        &project_id,
                        &title,
                        &version,
                        &loader,
                        &instance,
                        &progress,
                    )?
                } else {
                    modrinth::install_with_dependencies(
                        &project_id,
                        &title,
                        &version,
                        &loader,
                        &instance,
                        &progress,
                    )?
                };
                let names = installed
                    .iter()
                    .map(|m| m.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                let _ = tx.send((
                    launch_id,
                    LaunchEvent::Done(Ok(format!("Mods installed: {names}"))),
                ));
                Ok(())
            })();
            ctx.request_repaint();
        });
    }

    fn start_update_check(&mut self, ctx: egui::Context) {
        let Some((_, version, loader)) = self.mods_target() else {
            return;
        };
        if self.checking_updates {
            return;
        }
        let entries = self.installed_mods.clone();
        if entries.iter().all(|m| m.project_id.is_empty() || !m.explicit) {
            self.status = "No Modrinth mods to check.".to_string();
            return;
        }
        self.checking_updates = true;
        self.status = "Checking mod updates...".to_string();
        let progress = self.progress.clone();
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        thread::spawn(move || {
            let res = modrinth::check_updates(&entries, &version, &loader, &progress);
            let _ = tx.send(res);
            ctx.request_repaint();
        });
    }

    fn remove_mod(&mut self, file: &str) {
        let Some((instance, _, _)) = self.mods_target() else {
            return;
        };
        let Ok(dir) = launch::instance_dir(&instance) else {
            return;
        };
        match modrinth::remove_mod(&dir, file) {
            Ok(()) => {
                self.status = format!("Removed {file}.");
                self.refresh_mods();
            }
            Err(e) => self.status = format!("Could not remove {file}: {e:#}"),
        }
    }

    fn start_sign_in(&mut self) {
        if self.auth_rx.is_some() {
            return;
        }
        self.auth_pending = None;
        self.status = "Starting Microsoft sign-in...".to_string();
        self.auth_rx = Some(auth::spawn_login());
    }

    /// Removes the active account; the next saved one (if any) becomes active.
    fn sign_out(&mut self) {
        match auth::clear_session() {
            Ok(()) => {
                self.session = auth::load_session().ok().flatten();
                self.accounts = auth::list_accounts();
                self.status = match &self.session {
                    Some(s) => format!("Switched to {}.", s.name),
                    None => "Signed out.".to_string(),
                };
            }
            Err(e) => self.status = format!("Sign-out error: {e:#}"),
        }
    }

    fn switch_account(&mut self, uuid: &str) {
        match auth::set_active(uuid) {
            Ok(Some(session)) => {
                self.status = format!("Switched to {}.", session.name);
                self.session = Some(session);
            }
            Ok(None) => self.status = "That account no longer exists.".to_string(),
            Err(e) => self.status = format!("Could not switch account: {e:#}"),
        }
        self.accounts = auth::list_accounts();
    }

    fn open_offline_dialog(&mut self) {
        self.offline_open = true;
        self.offline_name.clear();
        self.offline_err.clear();
        self.offline_fresh = true;
    }

    fn add_offline_account(&mut self) {
        match auth::add_offline(&self.offline_name) {
            Ok(session) => {
                self.status = format!("Added offline account {}.", session.name);
                self.session = Some(session);
                self.offline_open = false;
                self.accounts = auth::list_accounts();
            }
            Err(e) => self.offline_err = format!("{e:#}"),
        }
    }

    fn poll_receivers(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.auth_rx {
            match rx.try_recv() {
                Ok(auth::AuthEvent::Code(info)) => {
                    self.auth_pending = Some(info);
                    self.status = "Waiting for Microsoft sign-in...".to_string();
                }
                Ok(auth::AuthEvent::Done(res)) => {
                    self.auth_rx = None;
                    self.auth_pending = None;
                    match res {
                        Ok(session) => {
                            self.status = format!("Signed in as {}.", session.name);
                            self.session = Some(session);
                            self.accounts = auth::list_accounts();
                        }
                        Err(e) => self.status = format!("Sign-in error: {e:#}"),
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.auth_rx = None;
                    self.auth_pending = None;
                }
            }
        }
        if let Some(rx) = &self.ver_rx {
            if let Ok(res) = rx.try_recv() {
                self.loading_versions = false;
                self.ver_rx = None;
                match res {
                    Ok(versions) => {
                        self.status = format!("Loaded {} versions.", versions.len());
                        self.versions = versions;
                        if self.selected_version.is_none() && !self.versions.is_empty() {
                            self.selected_version = Some(0);
                        }
                    }
                    Err(e) => self.status = format!("Error: {e:#}"),
                }
            }
        }
        if let Some(rx) = &self.mod_rx {
            if let Ok(res) = rx.try_recv() {
                self.mod_searching = false;
                self.mod_rx = None;
                match res {
                    Ok(hits) => {
                        self.status = format!("Found {} mods.", hits.len());
                        self.mod_results = hits;
                    }
                    Err(e) => self.status = format!("Mod search error: {e:#}"),
                }
            }
        }
        if let Some(rx) = &self.update_rx {
            if let Ok(res) = rx.try_recv() {
                self.checking_updates = false;
                self.update_rx = None;
                match res {
                    Ok(updates) => {
                        self.status = if updates.is_empty() {
                            "All mods are up to date.".to_string()
                        } else {
                            format!("{} mod update(s) available.", updates.len())
                        };
                        self.updates = updates;
                    }
                    Err(e) => self.status = format!("Update check error: {e:#}"),
                }
            }
        }
        // Poll launch events from all in-flight tasks.
        if let Some(rx) = &self.launch_rx {
            let mut events: Vec<(u64, LaunchEvent)> = Vec::new();
            while let Ok(e) = rx.try_recv() {
                events.push(e);
            }
            for (id, event) in events {
                match event {
                    LaunchEvent::Progress(msg) => {
                        if let Some(launch) = self.active_launches.iter_mut().find(|l| l.id == id)
                        {
                            launch.progress = msg.clone();
                            launch.status = msg;
                        }
                    }
                    LaunchEvent::Done(res) => {
                        let is_import = res
                            .as_ref()
                            .ok()
                            .map(|m| m.starts_with("Imported modpack"))
                            .unwrap_or(false);
                        let is_launched = res
                            .as_ref()
                            .ok()
                            .map(|m| m == "Launched.")
                            .unwrap_or(false);
                        if let Some(pos) = self
                            .active_launches
                            .iter()
                            .position(|l| l.id == id)
                        {
                            let launch = &mut self.active_launches[pos];
                            launch.done = true;
                            match res {
                                Ok(msg) => {
                                    launch.status = msg.clone();
                                    if msg == "Cancelled." {
                                        launch.cancelled = true;
                                    }
                                    if msg == "Install complete." && self.page == Page::New {
                                        self.new_name.clear();
                                        self.page = Page::Home;
                                    }
                                    if msg == "Launched." {
                                        self.presence.game_started(
                                            launch.name.clone(),
                                            launch.mc_version.clone(),
                                            launch.child.clone(),
                                        );
                                    }
                                    if msg == "Launched." && self.config.close_after_launch {
                                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                    }
                                }
                                Err(e) => {
                                    let msg = format!("Error: {e:#}");
                                    launch.status = msg.clone();
                                    launch.failed = Some(msg);
                                }
                            }
                        }
                        if is_import {
                            self.import_open = false;
                            self.import_path.clear();
                        } else {
                            self.instances = scan_instances();
                        }
                        if is_launched && self.page == Page::Mods {
                            self.refresh_mods();
                        }
                    }
                }
            }
        }
    }

    fn bottom_bar(&mut self, ctx: &egui::Context) {
        if self.status.is_empty() && !self.is_any_launch_active() {
            return;
        }
        egui::TopBottomPanel::bottom("statusbar")
            .frame(
                egui::Frame::none()
                    .fill(BG)
                    .inner_margin(egui::Margin::symmetric(28.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if self.is_any_launch_active() {
                        ui.spinner();
                    }
                    ui.label(RichText::new(&self.status).color(MUTED).size(11.0));
                });
            });
    }

    /// Right-side panel showing all in-flight installs/launches with per-task
    /// progress, logs, and individual cancel buttons.
    fn launch_panel(&mut self, ctx: &egui::Context) {
        if self.active_launches.is_empty() {
            return;
        }
        // Snapshot launch data for rendering; actions are applied after egui
        // returns so we don't borrow self mutably while iterating.
        let rows: Vec<(u64, String, bool, bool, Option<String>, String, String)> = self
            .active_launches
            .iter()
            .map(|l| {
                let kind_label = match l.kind {
                    LaunchKind::Install => "Installing",
                    LaunchKind::Launch => "Launching",
                };
                let progress_text = format!("{kind_label} · {}", l.progress);
                (
                    l.id,
                    l.name.clone(),
                    l.done,
                    l.cancelled,
                    l.failed.clone(),
                    progress_text,
                    l.mc_version.clone(),
                )
            })
            .collect();

        let mut cancel_ids: Vec<u64> = Vec::new();
        let mut dismiss_ids: Vec<u64> = Vec::new();

        egui::SidePanel::right("launch_panel")
            .default_width(340.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(10.0, 10.0)),
            )
            .show(ctx, |ui| {
                ui.label(RichText::new("Active launches").size(13.0).strong());
                ui.add_space(8.0);

                for (id, name, done, cancelled, failed, progress_text, mc_version) in &rows {
                    if !mc_version.is_empty() {
                        self.art.request(mc_version, ctx);
                    }
                    let art_tex = self.art.get(mc_version).cloned();
                    egui::Frame::none()
                        .fill(CARD)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .rounding(Rounding::ZERO)
                        .inner_margin(egui::Margin::symmetric(12.0, 10.0))
                        .show(ui, |ui| {
                            if let Some(tex) = &art_tex {
                                let (banner, _) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 40.0),
                                    Sense::hover(),
                                );
                                art::paint_cover(ui, tex, banner);
                                ui::scrim(ui, banner, 30);
                                ui.add_space(6.0);
                            }
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(name).size(13.0).strong());
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if *done {
                                        if failed.is_some() {
                                            ui.label(
                                                RichText::new("FAILED")
                                                    .color(Color32::from_rgb(240, 120, 120))
                                                    .size(10.0)
                                                    .strong(),
                                            );
                                        } else if *cancelled {
                                            ui.label(
                                                RichText::new("Cancelled")
                                                    .color(MUTED)
                                                    .size(10.0),
                                            );
                                        } else {
                                            ui.label(
                                                RichText::new("Done")
                                                    .color(Color32::from_rgb(104, 217, 150))
                                                    .size(10.0),
                                            );
                                        }
                                        if ui
                                            .add(ghost_button("Dismiss").small())
                                            .clicked()
                                        {
                                            dismiss_ids.push(*id);
                                        }
                                    } else {
                                        if ui
                                            .add(
                                                egui::Button::new(RichText::new("Cancel").color(Color32::WHITE))
                                                    .fill(Color32::from_rgb(90, 60, 60))
                                                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(150, 90, 90)))
                                                    .rounding(Rounding::ZERO)
                                                    .min_size(Vec2::new(64.0, 28.0)),
                                            )
                                            .clicked()
                                        {
                                            cancel_ids.push(*id);
                                        }
                                    }
                                });
                            });
                            ui.add_space(4.0);
                            ui.label(
                                RichText::new(progress_text).color(MUTED).size(11.0),
                            );
                            // Simple progress bar from the status text (no % available).
                            let rect = ui.available_rect_before_wrap();
                            ui.painter().rect_filled(
                                rect,
                                Rounding::ZERO,
                                Color32::from_rgb(36, 36, 41),
                            );
                            let frac = if progress_text.contains("complete")
                                || progress_text.contains("Launched")
                                || progress_text.contains("Cancelled")
                                || progress_text.contains("Error")
                            {
                                1.0
                            } else {
                                0.5
                            };
                            if frac > 0.0 {
                                let fill = Rect::from_min_max(
                                    rect.min,
                                    egui::pos2(
                                        rect.left() + rect.width() * frac,
                                        rect.bottom(),
                                    ),
                                );
                                ui.painter().rect_filled(fill, Rounding::ZERO, accent_dim());
                            }
                        });
                    ui.add_space(8.0);
                }
            });

        for id in cancel_ids {
            self.cancel_launch(id);
        }
        for id in dismiss_ids {
            self.active_launches.retain(|l| l.id != id);
        }
        if self.active_launches.is_empty() {
            self.launch_rx = None;
        }
    }

    fn import_window(&mut self, ctx: &egui::Context) {
        let mut open = self.import_open;
        let mut browse = false;
        let mut start = false;

        egui::Window::new("Import modpack")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(440.0);
                ui.label(
                    RichText::new("Modrinth .mrpack file or URL")
                        .color(MUTED)
                        .size(11.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.import_path)
                        .hint_text("/path/to/pack.mrpack")
                        .desired_width(f32::INFINITY),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("Browse...").clicked() {
                        browse = true;
                    }
                    if ui
                        .add_enabled(
                            !self.is_any_launch_active() && !self.import_path.trim().is_empty(),
                            egui::Button::new(RichText::new("Import").color(Color32::WHITE))
                                .fill(accent()),
                        )
                        .clicked()
                    {
                        start = true;
                    }
                    if self.is_any_launch_active() {
                        ui.spinner();
                    }
                });
                ui.add_space(4.0);
                ui.small("You can also drag a .mrpack file onto the window.");
                ui.small(
                    "CurseForge .zip packs are not supported yet; importing those needs an API key.",
                );
            });

        if browse {
            if let Some(path) = pick_modpack_file() {
                self.import_path = path;
            } else {
                self.status = "No file selected (zenity or kdialog is required to browse).".to_string();
            }
        }
        if start {
            let source = self.import_path.trim().to_string();
            self.start_modpack_import(source, ctx.clone());
        }
        self.import_open = open;
    }
}

impl eframe::App for NebulaApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.apply_appearance(ctx);
        self.paint_ambient(ctx);
        if !self.initial_fetch_started && self.versions.is_empty() && !self.loading_versions {
            self.initial_fetch_started = true;
            self.start_refresh(ctx.clone());
        }

        self.poll_receivers(ctx);

        if let Some(path) = ctx.input(|input| {
            input
                .raw
                .dropped_files
                .iter()
                .find_map(|file| file.path.clone())
        }) {
            if is_modpack_file(&path) {
                self.import_path = path.to_string_lossy().to_string();
                self.import_open = true;
            } else {
                self.status = "Drop a .mrpack file to import a modpack.".to_string();
            }
        }

        let previous_page = self.page;

        self.sidebar(ctx);
        self.launch_panel(ctx);
        self.bottom_bar(ctx);

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::TRANSPARENT).inner_margin(egui::Margin::symmetric(30.0, 24.0)))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.page {
                        Page::Home => self.home_ui(ui, ctx),
                        Page::Mods => self.mods_ui(ui, ctx),
                        Page::New => self.new_ui(ui, ctx),
                        Page::Settings => self.settings_ui(ui),
                        Page::Instance => self.instance_ui(ui, ctx),
                    });
            });

        let viewing = self
            .detail_dir
            .as_ref()
            .filter(|_| self.page == Page::Instance)
            .and_then(|dir| self.instances.iter().find(|i| &i.dir == dir))
            .map(|i| format!("{} · {}", i.name, i.mc_version));
        self.presence.update(self.config.discord_presence, viewing);

        if self.page != previous_page {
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

        if self.import_open {
            self.import_window(ctx);
        }

        if let Some(dir) = self.delete_dir.clone() {
            let mut open = true;
            egui::Window::new("Delete instance")
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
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
