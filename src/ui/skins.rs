//! Skin page: what the account wears, and a library of skins to switch between.

use super::*;
use crate::skins::{self, Account, Change};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(crate) struct SkinState {
    uuid: String,
    account: Option<Account>,
    rx: Option<Receiver<Result<Account>>>,
    pick_rx: Option<Receiver<Option<PathBuf>>>,
    error: String,
    slim: bool,
    /// A skin being previewed but not yet applied.
    chosen: Option<Vec<u8>>,
    library: Vec<(PathBuf, egui::TextureHandle)>,
    preview: Option<(bool, egui::TextureHandle)>,
    /// The skin and the worn cape in one atlas, for the 3D model.
    model: Option<egui::TextureHandle>,
    model_cape: bool,
    /// The 3D view: yaw, extra pitch, and when the user last moved it.
    yaw: f32,
    tilt: f32,
    moved: f64,
    /// Where the player looks, so it glances around like a real one.
    look: skin_model::Look,
    /// When the player crouches.
    sneak: skin_model::Sneak,
    /// Front of every cape, for the picker.
    cape_tex: Vec<(String, egui::TextureHandle)>,
}

fn texture(ctx: &egui::Context, name: &str, png: &[u8], slim: bool) -> Option<egui::TextureHandle> {
    let img = skins::front(&skins::decode(png).ok()?, slim);
    let image = egui::ColorImage::from_rgba_unmultiplied([16, 32], img.as_raw());
    Some(ctx.load_texture(name, image, egui::TextureOptions::NEAREST))
}

/// The model atlas (skin on top, cape below) and whether it holds a cape.
fn model_texture(ctx: &egui::Context, png: &[u8], cape: Option<&[u8]>) -> Option<(egui::TextureHandle, bool)> {
    let mut atlas = image::RgbaImage::new(64, 96);
    image::imageops::replace(&mut atlas, &skins::full(&skins::decode(png).ok()?), 0, 0);
    let cape = cape.and_then(skins::cape_image);
    if let Some(c) = &cape {
        image::imageops::replace(&mut atlas, c, 0, 64);
    }
    let image = egui::ColorImage::from_rgba_unmultiplied([64, 96], atlas.as_raw());
    Some((ctx.load_texture("skin-model", image, egui::TextureOptions::NEAREST), cape.is_some()))
}

fn cape_textures(ctx: &egui::Context, account: &Account) -> Vec<(String, egui::TextureHandle)> {
    account
        .capes
        .iter()
        .filter_map(|c| {
            let front = skins::cape_front(&skins::cape_image(c.png.as_ref()?)?);
            let image = egui::ColorImage::from_rgba_unmultiplied([10, 16], front.as_raw());
            Some((c.id.clone(), ctx.load_texture(format!("cape-{}", c.id), image, egui::TextureOptions::NEAREST)))
        })
        .collect()
}

/// A selectable tile in the cape picker; `tex` is None for "no cape".
fn cape_tile(ui: &mut egui::Ui, tex: Option<&egui::TextureHandle>, selected: bool, name: &str) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(48.0, 72.0), Sense::click());
    ui.painter().rect_filled(rect, Rounding::ZERO, hover_fill(ui, response.id.with("hv"), response.hovered()));
    match tex {
        Some(t) => {
            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter().image(t.id(), rect.shrink2(Vec2::new(4.0, 4.0)), uv, Color32::WHITE);
        }
        None => {
            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "None", egui::FontId::proportional(12.0), MUTED);
        }
    }
    let stroke = if selected { Stroke::new(2.0_f32, accent()) } else { Stroke::new(1.0_f32, BORDER) };
    ui.painter().rect_stroke(rect, Rounding::ZERO, stroke);
    response.on_hover_text(name)
}

impl NebulaApp {
    fn skin_request(&mut self, ctx: &egui::Context, change: Option<Change>) {
        let Some(session) = self.session.clone() else { return };
        let (tx, rx) = mpsc::channel();
        self.skins.rx = Some(rx);
        self.skins.error.clear();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let _ = tx.send(skins::sync(&session, change));
            ctx.request_repaint();
        });
    }

    fn skin_library_reload(&mut self, ctx: &egui::Context) {
        self.skins.library = skins::library()
            .into_iter()
            .filter_map(|p| {
                let png = std::fs::read(&p).ok()?;
                let t = texture(ctx, &p.to_string_lossy(), &png, false)?;
                Some((p, t))
            })
            .collect();
    }

    /// Previews a PNG from disk and keeps a copy in the library.
    pub(crate) fn choose_skin(&mut self, ctx: &egui::Context, path: &Path) {
        let result = std::fs::read(path).context("could not read that file").and_then(|png| {
            skins::decode(&png)?;
            let name = path.file_stem().unwrap_or_default().to_string_lossy();
            skins::save(&png, &name)?;
            Ok(png)
        });
        match result {
            Ok(png) => {
                self.skins.chosen = Some(png);
                self.skins.preview = None;
                self.skins.error.clear();
                self.skin_library_reload(ctx);
            }
            Err(e) => self.skins.error = format!("{e:#}"),
        }
    }

    fn poll_skins(&mut self, ctx: &egui::Context) {
        if let Some(path) = self.skins.pick_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.skins.pick_rx = None;
            if let Some(path) = path {
                self.choose_skin(ctx, &path);
            }
        }
        let Some(result) = self.skins.rx.as_ref().and_then(|rx| rx.try_recv().ok()) else { return };
        self.skins.rx = None;
        match result {
            Ok(account) => {
                if let Some(png) = &account.skin {
                    avatar::cache_head(&account.session.uuid, png);
                    // Keep the worn skin, so changing or resetting never loses it.
                    if skins::save(png, &account.session.name).is_ok() {
                        self.skin_library_reload(ctx);
                    }
                    self.head_uuid.clear(); // reload the sidebar avatar
                }
                self.session = Some(account.session.clone());
                self.skins.cape_tex = cape_textures(ctx, &account);
                self.skins.slim = account.slim;
                self.skins.chosen = None;
                self.skins.preview = None;
                self.skins.account = Some(account);
            }
            Err(e) => self.skins.error = format!("{e:#}"),
        }
    }

    /// The 3D model card. Click-drag turns it; it turns slowly on its own.
    fn skin_preview(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, w: f32, h: f32) {
        let slim = self.skins.slim;
        if self.skins.preview.as_ref().is_none_or(|p| p.0 != slim) {
            let png = self.skins.chosen.as_ref().or(self.skins.account.as_ref().and_then(|a| a.skin.as_ref()));
            self.skins.preview = png.and_then(|png| texture(ctx, "skin-preview", png, slim)).map(|t| (slim, t));
            let account = self.skins.account.as_ref();
            let worn = account.and_then(|a| a.capes.iter().find(|c| Some(&c.id) == a.cape.as_ref()));
            let model = png.and_then(|png| model_texture(ctx, png, worn.and_then(|c| c.png.as_deref())));
            (self.skins.model, self.skins.model_cape) = match model {
                Some((t, cape)) => (Some(t), cape),
                None => (None, false),
            };
        }
        let (rect, response) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click_and_drag());
        ui.painter().rect_filled(rect, Rounding::ZERO, skin_model::BG);
        let now = ctx.input(|i| i.time);
        if response.dragged() {
            let d = response.drag_delta();
            self.skins.yaw += d.x * 0.01;
            self.skins.tilt = (self.skins.tilt + d.y * 0.01).clamp(-0.25, 0.8);
            self.skins.moved = now;
        } else if now - self.skins.moved > 4.0 {
            // Left alone, the model turns very slowly again.
            self.skins.yaw += ctx.input(|i| i.stable_dt).min(0.1) * 0.15;
        }
        if response.double_clicked() {
            (self.skins.yaw, self.skins.tilt, self.skins.moved) = (0.4, 0.0, 0.0);
        }
        if response.hovered() {
            ctx.set_cursor_icon(if response.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        }
        if let Some(t) = &self.skins.model {
            let pitch = (skin_model::PITCH + self.skins.tilt).clamp(0.05, 1.2);
            let (head_yaw, head_pitch) = self.skins.look.at(now);
            let pose = skin_model::Pose {
                head_yaw,
                head_pitch,
                swing: 0.03 + 0.035 * (now as f32 * 1.6).sin(),
                crouch: self.skins.sneak.at(now),
            };
            skin_model::paint_model(ui, t, slim, self.skins.model_cape, rect, self.skins.yaw, pitch, &pose);
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
        ui.label(RichText::new("Drag to rotate, double-click to reset").color(MUTED).size(12.0));
    }

    /// Model, PNG, Apply, and cape controls.
    fn skin_controls(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, change: &mut Option<Change>) {
        let busy = self.skins.rx.is_some();
        if busy {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(RichText::new("Contacting Minecraft services…").color(MUTED));
            });
        }
        if !self.skins.error.is_empty() {
            ui.colored_label(Color32::from_rgb(248, 113, 113), &self.skins.error);
        }
        ui.label("Model");
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.skins.slim, false, "Classic");
            ui.radio_value(&mut self.skins.slim, true, "Slim");
        });
        ui.add_space(6.0);
        if ui.add(ghost_button("Choose PNG…")).clicked() && self.skins.pick_rx.is_none() {
            let (tx, rx) = mpsc::channel();
            self.skins.pick_rx = Some(rx);
            let ctx = ctx.clone();
            thread::spawn(move || {
                let dialog = rfd::FileDialog::new().set_title("Choose a skin").add_filter("Skin", &["png"]);
                let _ = tx.send(dialog.pick_file());
                ctx.request_repaint();
            });
        }
        ui.label(RichText::new("or drop a PNG onto the window").color(MUTED).size(12.0));

        let worn = self.skins.account.as_ref();
        let png = self.skins.chosen.clone().or_else(|| worn.and_then(|a| a.skin.clone()));
        let changed = self.skins.chosen.is_some() || worn.is_some_and(|a| a.slim != self.skins.slim);
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(!busy && changed, primary_button("Apply")).clicked() {
                *change = png.map(|png| Change::Skin { png, slim: self.skins.slim });
            }
            if ui.add_enabled(!busy, ghost_button("Reset to default")).clicked() {
                *change = Some(Change::Reset);
            }
            if ui.add_enabled(!busy, ghost_button("Refresh")).clicked() {
                self.skins.uuid.clear();
            }
        });

        if let Some(account) = self.skins.account.as_ref().filter(|a| !a.capes.is_empty()) {
            ui.add_space(12.0);
            ui.label("Cape");
            ui.add_space(4.0);
            let mut cape = account.cape.clone();
            ui.add_enabled_ui(!busy, |ui| {
                ui.horizontal_wrapped(|ui| {
                    if cape_tile(ui, None, cape.is_none(), "No cape").clicked() {
                        cape = None;
                    }
                    for c in &account.capes {
                        let tex = self.skins.cape_tex.iter().find(|t| t.0 == c.id).map(|t| &t.1);
                        if cape_tile(ui, tex, cape.as_ref() == Some(&c.id), &c.name).clicked() {
                            cape = Some(c.id.clone());
                        }
                    }
                });
            });
            if cape != account.cape {
                *change = Some(Change::Cape(cape));
            }
        }
    }

    pub(crate) fn account_ui(&mut self, ui: &mut egui::Ui) {
        page_title(ui, "Accounts");
        ui.add_space(12.0);
        egui::Frame::none()
            .fill(CARD)
            .inner_margin(egui::Margin::symmetric(16.0, 14.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                self.accounts_section(ui);
            });
    }

    /// The Skins tab: the 3D preview, skin controls and the saved skins.
    pub(crate) fn skins_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        page_title(ui, "Skins");
        ui.add_space(12.0);
        let Some(session) = self.session.clone().filter(|s| !s.offline) else {
            ui.label(RichText::new("Sign in with a Microsoft account to change your skin.").color(MUTED));
            return;
        };
        if self.skins.uuid != session.uuid {
            self.skins = SkinState { uuid: session.uuid.clone(), ..Default::default() };
            self.skin_library_reload(ctx);
            self.skin_request(ctx, None);
        }
        self.poll_skins(ctx);

        let mut change = None;
        let mut picked = None;
        let avail = ui.available_width();
        let wide = avail >= 760.0;
        let side_w = if wide { 400.0_f32.min(avail * 0.4) } else { avail };
        let gap = if wide { 24.0 } else { 10.0 };
        let model_w = if wide { (avail - side_w - gap).max(320.0) } else { avail };
        let model_h = if wide { 420.0 } else { 360.0 };

        if wide {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(model_w);
                    self.skin_preview(ui, ctx, model_w, model_h);
                });
                ui.add_space(gap);
                ui.vertical(|ui| {
                    ui.set_width(side_w);
                    self.skin_controls(ui, ctx, &mut change);
                });
            });
        } else {
            ui.vertical(|ui| {
                ui.set_width(model_w);
                self.skin_preview(ui, ctx, model_w, model_h);
                ui.add_space(10.0);
                self.skin_controls(ui, ctx, &mut change);
            });
        }

        if !self.skins.library.is_empty() {
            ui.add_space(14.0);
            ui.label(RichText::new("Saved skins").size(18.0));
            ui.label(RichText::new("Click to preview, right-click to delete.").color(MUTED).size(12.0));
            let mut deleted = false;
            ui.horizontal_wrapped(|ui| {
                for (path, t) in &self.skins.library {
                    let image = egui::Image::new((t.id(), Vec2::new(64.0, 128.0)));
                    let name = path.file_stem().unwrap_or_default().to_string_lossy();
                    let response = ui.add(egui::ImageButton::new(image)).on_hover_text(name.to_string());
                    if response.clicked() {
                        picked = Some(path.clone());
                    }
                    response.context_menu(|ui| {
                        if ui.button("Delete").clicked() {
                            deleted = std::fs::remove_file(path).is_ok();
                            ui.close_menu();
                        }
                    });
                }
            });
            if deleted {
                self.skin_library_reload(ctx);
            }
        }

        if let Some(path) = picked {
            self.choose_skin(ctx, &path);
        }
        if let Some(change) = change {
            self.skin_request(ctx, Some(change));
        }
    }
}
