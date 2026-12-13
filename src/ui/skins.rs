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
}

fn texture(ctx: &egui::Context, name: &str, png: &[u8], slim: bool) -> Option<egui::TextureHandle> {
    let img = skins::front(&skins::decode(png).ok()?, slim);
    let image = egui::ColorImage::from_rgba_unmultiplied([16, 32], img.as_raw());
    Some(ctx.load_texture(name, image, egui::TextureOptions::NEAREST))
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
                self.skins.slim = account.slim;
                self.skins.chosen = None;
                self.skins.preview = None;
                self.skins.account = Some(account);
            }
            Err(e) => self.skins.error = format!("{e:#}"),
        }
    }

    pub(crate) fn skins_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        ui.label(RichText::new("Skin").size(26.0));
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

        let busy = self.skins.rx.is_some();
        let mut change = None;
        let mut picked = None;
        ui.add_space(8.0);
        ui.horizontal_top(|ui| {
            let slim = self.skins.slim;
            if self.skins.preview.as_ref().is_none_or(|p| p.0 != slim) {
                let png = self.skins.chosen.as_ref().or(self.skins.account.as_ref().and_then(|a| a.skin.as_ref()));
                self.skins.preview = png.and_then(|png| texture(ctx, "skin-preview", png, slim)).map(|t| (slim, t));
            }
            let (rect, _) = ui.allocate_exact_size(Vec2::new(192.0, 352.0), Sense::hover());
            ui.painter().rect_filled(rect, Rounding::ZERO, CARD);
            if let Some((_, t)) = &self.skins.preview {
                let body = Rect::from_center_size(rect.center(), Vec2::new(160.0, 320.0));
                egui::Image::new(t).paint_at(ui, body);
            }
            ui.add_space(14.0);

            ui.vertical(|ui| {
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
                ui.horizontal(|ui| {
                    if ui.add_enabled(!busy && changed, primary_button("Apply")).clicked() {
                        change = png.map(|png| Change::Skin { png, slim: self.skins.slim });
                    }
                    if ui.add_enabled(!busy, ghost_button("Reset to default")).clicked() {
                        change = Some(Change::Reset);
                    }
                    if ui.add_enabled(!busy, ghost_button("Refresh")).clicked() {
                        self.skins.uuid.clear();
                    }
                });

                if let Some(account) = self.skins.account.as_ref().filter(|a| !a.capes.is_empty()) {
                    ui.add_space(8.0);
                    ui.label("Cape");
                    let mut cape = account.cape.clone();
                    let name = account.capes.iter().find(|c| Some(&c.0) == cape.as_ref()).map_or("None", |c| c.1.as_str());
                    ui.add_enabled_ui(!busy, |ui| {
                        egui::ComboBox::from_id_salt("cape").selected_text(name).show_ui(ui, |ui| {
                            ui.selectable_value(&mut cape, None, "None");
                            for (id, alias) in &account.capes {
                                ui.selectable_value(&mut cape, Some(id.clone()), alias);
                            }
                        });
                    });
                    if cape != account.cape {
                        change = Some(Change::Cape(cape));
                    }
                }
            });
        });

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
