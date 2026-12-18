//! Screenshots tab of the instance view.

use super::*;
use crate::screenshots;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

const MIN_W: f32 = 200.0;
const THUMB_W: u32 = 640;
const THUMB_H: u32 = 360;
const GAP: f32 = 12.0;

type Decoded = (String, Option<egui::ColorImage>);

pub(crate) struct ShotState {
    /// Instance the list belongs to; cleared to reload it.
    pub(crate) dir: String,
    list: Vec<screenshots::Shot>,
    textures: HashMap<String, egui::TextureHandle>,
    requested: HashSet<String>,
    confirm_delete: Option<String>,
    to_worker: Option<Sender<PathBuf>>,
    from_worker: Receiver<Decoded>,
}

impl Default for ShotState {
    fn default() -> Self {
        ShotState {
            dir: String::new(),
            list: Vec::new(),
            textures: HashMap::new(),
            requested: HashSet::new(),
            confirm_delete: None,
            to_worker: None,
            from_worker: mpsc::channel().1,
        }
    }
}

/// Decodes thumbnails one at a time, off the UI thread. It stops when the
/// state drops its sender.
fn spawn_worker(ctx: &egui::Context) -> (Sender<PathBuf>, Receiver<Decoded>) {
    let (to_worker, requests) = mpsc::channel::<PathBuf>();
    let (results, from_worker) = mpsc::channel::<Decoded>();
    let ctx = ctx.clone();
    thread::spawn(move || {
        for path in requests {
            let image = image::open(&path).ok().map(|img| {
                let thumb = img.thumbnail(THUMB_W, THUMB_H).to_rgba8();
                let size = [thumb.width() as usize, thumb.height() as usize];
                egui::ColorImage::from_rgba_unmultiplied(size, thumb.as_raw())
            });
            if results.send((path.to_string_lossy().into_owned(), image)).is_err() {
                break;
            }
            ctx.request_repaint();
        }
    });
    (to_worker, from_worker)
}

impl NebulaApp {
    pub(crate) fn detail_screenshots(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, path: Option<&Path>) {
        let Some(path) = path else { return };
        let key = path.to_string_lossy().into_owned();
        if self.shots.dir != key {
            let (to_worker, from_worker) = spawn_worker(ctx);
            self.shots = ShotState {
                dir: key,
                list: screenshots::list(path),
                to_worker: Some(to_worker),
                from_worker,
                ..Default::default()
            };
        }
        while let Ok((file, image)) = self.shots.from_worker.try_recv() {
            if let Some(image) = image {
                let texture = ctx.load_texture(format!("shot-{file}"), image, egui::TextureOptions::LINEAR);
                self.shots.textures.insert(file, texture);
            }
        }

        let folder = screenshots::dir(path);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("{} screenshots", self.shots.list.len())).color(MUTED).size(13.0));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(ghost_button("Open folder").min_size(Vec2::new(0.0, 30.0))).clicked() {
                    let _ = std::fs::create_dir_all(&folder);
                    open_path(&folder);
                }
            });
        });
        ui.add_space(8.0);

        if self.shots.list.is_empty() {
            ui.label(RichText::new("No screenshots yet. Press F2 in the game to take one.").color(MUTED));
            return;
        }

        let avail = ui.available_width();
        let columns = (((avail + GAP) / (MIN_W + GAP)).floor() as usize).max(1);
        let cell_w = ((avail - GAP * (columns as f32 - 1.0)) / columns as f32).floor();
        let cell_h = (cell_w * 9.0 / 16.0).floor();
        let mut delete = None;
        let dir_key = path.to_string_lossy().into_owned();
        let mut confirm = self.shots.confirm_delete.clone();
        for (row_i, row) in self.shots.list.chunks(columns).enumerate() {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for (c, shot) in row.iter().enumerate() {
                    let file = shot.path.to_string_lossy().into_owned();
                    let entrance = motion::begin(ui, "shots", &dir_key, &file, row_i + c, 0.05);
                    ui.vertical(|ui| {
                        ui.set_width(cell_w);
                        let (rect, response) = ui.allocate_exact_size(Vec2::new(cell_w, cell_h), Sense::click());
                        ui.painter().rect_filled(rect, Rounding::ZERO, Color32::from_rgb(20, 20, 26));
                        match self.shots.textures.get(&file) {
                            Some(texture) => {
                                let size = texture.size_vec2();
                                let scale = (cell_w / size.x).min(cell_h / size.y);
                                let image = Rect::from_center_size(rect.center(), size * scale);
                                ui.painter().image(
                                    texture.id(),
                                    image,
                                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                                    Color32::WHITE,
                                );
                            }
                            None => {
                                // Only what is on screen gets decoded.
                                if ui.is_rect_visible(rect) && self.shots.requested.insert(file.clone()) {
                                    if let Some(tx) = &self.shots.to_worker {
                                        let _ = tx.send(shot.path.clone());
                                    }
                                }
                            }
                        }
                        if response.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                            open_path(&shot.path);
                        }
                        ui.label(
                            RichText::new(shot.name.rsplit_once('.').map_or(shot.name.as_str(), |(stem, _)| stem))
                                .color(MUTED)
                                .size(11.0),
                        );
                        ui.horizontal(|ui| {
                            if confirm.as_deref() == Some(shot.name.as_str()) {
                                let red = egui::Button::new(RichText::new("Delete").color(Color32::WHITE))
                                    .fill(Color32::from_rgb(190, 60, 60));
                                if ui.add(red).clicked() {
                                    delete = Some(shot.name.clone());
                                }
                                if ui.button("Keep").clicked() {
                                    confirm = None;
                                }
                            } else if trash_button(ui, "Delete").clicked() {
                                confirm = Some(shot.name.clone());
                            }
                        });
                    });
                    motion::end(ui, entrance);
                }
            });
            ui.add_space(GAP);
        }
        self.shots.confirm_delete = confirm;

        if let Some(name) = delete {
            self.status = match screenshots::delete(path, &name) {
                Ok(()) => format!("Deleted {name}."),
                Err(e) => format!("{e:#}"),
            };
            self.shots.dir.clear();
        }
    }
}
