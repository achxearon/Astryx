use crate::*;

/// id, name, done, cancelled, error, progress, Minecraft version.
type LaunchRow = (u64, String, bool, bool, Option<String>, String, String, Option<bool>);

impl NebulaApp {
    pub(crate) fn bottom_bar(&mut self, ctx: &egui::Context) {
        enum Act {
            Check,
            Install(selfupdate::Release),
            Restart,
        }
        let mut act = None;
        let state = self.upd.clone();
        let small = |text: String, fill: Color32, color: Color32| {
            egui::Button::new(RichText::new(text).color(color).size(12.0))
                .fill(fill)
                .stroke(Stroke::NONE)
                .rounding(Rounding::ZERO)
                .min_size(Vec2::new(0.0, 22.0))
        };
        egui::TopBottomPanel::bottom("statusbar")
            .show_separator_line(false)
            .frame(
                egui::Frame::none()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(egui::Margin::symmetric(28.0, 6.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if self.is_any_launch_active() {
                        ui.spinner();
                    }
                    ui.label(RichText::new(&self.status).color(MUTED).size(11.0));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("v{}", selfupdate::VERSION))
                                .color(MUTED)
                                .size(11.0),
                        );
                        ui.add_space(8.0);
                        match &state {
                            selfupdate::State::Idle => {
                                if ui.add(small("Check for updates".into(), CARD_HI, TEXT)).clicked() {
                                    act = Some(Act::Check);
                                }
                            }
                            selfupdate::State::Checking => {
                                ui.label(RichText::new("Checking for updates...").color(MUTED).size(11.0));
                            }
                            selfupdate::State::UpToDate => {
                                ui.label(RichText::new("Up to date").color(MUTED).size(11.0));
                            }
                            selfupdate::State::Available(rel) => {
                                let text = format!("Update to v{}", rel.version);
                                if ui.add(small(text, accent_dim(), Color32::WHITE)).clicked() {
                                    act = Some(Act::Install(rel.clone()));
                                }
                            }
                            selfupdate::State::Downloading(_, p) => {
                                ui.label(
                                    RichText::new(format!("Updating... {}%", (p * 100.0) as u32))
                                        .color(MUTED)
                                        .size(11.0),
                                );
                            }
                            selfupdate::State::Ready => {
                                if ui
                                    .add(small("Restart to finish update".into(), accent_dim(), Color32::WHITE))
                                    .clicked()
                                {
                                    act = Some(Act::Restart);
                                }
                            }
                        }
                    });
                });
            });
        match act {
            Some(Act::Check) => self.check_update(ctx, true),
            Some(Act::Install(rel)) => self.install_update(ctx, rel),
            Some(Act::Restart) => self.restart_app(),
            None => {}
        }
    }

    /// Right-side panel showing all in-flight installs/launches with per-task
    /// progress, logs, and individual cancel buttons.
    pub(crate) fn launch_panel(&mut self, ctx: &egui::Context) {
        // The panel slides in from the right edge and back out when it empties.
        let open = !self.active_launches.is_empty();
        let slide = ctx.animate_bool_with_time_and_easing(
            egui::Id::new("launch-panel-open"),
            open,
            0.4,
            egui::emath::easing::cubic_out,
        );
        if !open && slide <= 0.0 {
            return;
        }
        // Snapshot launch data for rendering; actions are applied after egui
        // returns so we don't borrow self mutably while iterating.
        let rows: Vec<LaunchRow> = self
            .active_launches
            .iter()
            .map(|l| {
                let kind_label = match l.kind {
                    LaunchKind::Install => "Installing",
                    LaunchKind::Launch => "Launching",
                    LaunchKind::Task => "Working",
                };
                let live = l.live.lock().map(|p| p.clone()).unwrap_or_default();
                let detail = if live.is_empty() { l.progress.clone() } else { live };
                let mut progress_text = if l.done && l.kind == LaunchKind::Install {
                    l.status.clone()
                } else if detail.is_empty() {
                    kind_label.to_string()
                } else {
                    format!("{kind_label} · {detail}")
                };
                // A launched game: running while its process lives, closed afterwards.
                let launched = l.kind == LaunchKind::Launch
                    && l.done
                    && l.failed.is_none()
                    && !l.cancelled
                    && l.child.lock().is_ok_and(|c| c.is_some());
                let game = launched.then(|| playtime::is_alive(&l.child));
                if let Some(alive) = game {
                    progress_text = match (alive, playtime::started_of(&l.child)) {
                        (true, Some(started)) => format!("Running · {}", playtime::since_label(started)),
                        (true, None) => "Running".to_string(),
                        (false, _) => "Game closed".to_string(),
                    };
                }
                (
                    l.id,
                    l.name.clone(),
                    l.done,
                    l.cancelled,
                    l.failed.clone(),
                    progress_text,
                    l.mc_version.clone(),
                    game,
                )
            })
            .collect();
        // While the panel slides out it still shows the rows it had.
        let rows_id = egui::Id::new("launch-rows");
        let rows: Vec<LaunchRow> = if open {
            ctx.data_mut(|d| d.insert_temp(rows_id, rows.clone()));
            rows
        } else {
            ctx.data(|d| d.get_temp(rows_id)).unwrap_or_default()
        };

        let mut cancel_ids: Vec<u64> = Vec::new();
        let mut dismiss_ids: Vec<u64> = Vec::new();
        let mut stop_ids: Vec<u64> = Vec::new();

        const PANEL_W: f32 = 340.0;
        egui::SidePanel::right("launch_panel")
            .exact_width(PANEL_W * slide)
            .resizable(false)
            .frame(egui::Frame::none().fill(Color32::from_black_alpha(170)))
            .show(ctx, |ui| {
                // The content keeps its full width and rides along with the panel's
                // left edge, so it is pushed in from the right instead of squeezed.
                let panel = ui.max_rect();
                let content = Rect::from_min_size(
                    egui::pos2(panel.left() + 10.0, panel.top() + 10.0),
                    Vec2::new(PANEL_W - 20.0, (panel.height() - 20.0).max(0.0)),
                );
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(content), |ui| {
                ui.set_opacity(slide);
                    ui.label(RichText::new("Active launches").size(13.0).strong());
                    ui.add_space(8.0);

                    for (id, name, done, cancelled, failed, progress_text, mc_version, game) in &rows {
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
                                            } else if *game == Some(true) {
                                                ui.label(
                                                    RichText::new("● Running")
                                                        .color(Color32::from_rgb(104, 217, 150))
                                                        .size(10.0)
                                                        .strong(),
                                                );
                                            } else if *game == Some(false) {
                                                ui.label(RichText::new("Closed").color(MUTED).size(10.0));
                                            } else {
                                                ui.label(
                                                    RichText::new("Done")
                                                        .color(Color32::from_rgb(104, 217, 150))
                                                        .size(10.0),
                                                );
                                            }
                                            if *game == Some(true) {
                                                // Two clicks, so a stray click does not end the game.
                                                let key = egui::Id::new(("stop-game", *id));
                                                let now = ui.input(|i| i.time);
                                                let armed = ui
                                                    .ctx()
                                                    .data(|d| d.get_temp::<f64>(key))
                                                    .is_some_and(|t| now - t < 4.0);
                                                let text = if armed { "Confirm stop" } else { "Stop" };
                                                let stop = egui::Button::new(RichText::new(text).color(Color32::WHITE))
                                                    .fill(Color32::from_rgb(90, 60, 60))
                                                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(150, 90, 90)))
                                                    .rounding(Rounding::ZERO)
                                                    .min_size(Vec2::new(64.0, 28.0));
                                                if ui.add(stop).clicked() {
                                                    if armed {
                                                        ui.ctx().data_mut(|d| d.remove::<f64>(key));
                                                        stop_ids.push(*id);
                                                    } else {
                                                        ui.ctx().data_mut(|d| d.insert_temp(key, now));
                                                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(4100));
                                                    }
                                                }
                                            } else if ui
                                                .add(ghost_button("Dismiss").small())
                                                .clicked()
                                            {
                                                dismiss_ids.push(*id);
                                            }
                                        } else if ui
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
                                    });
                                });
                                ui.add_space(4.0);
                                ui.label(
                                    RichText::new(progress_text).color(MUTED).size(11.0),
                                );
                                                ui.add_space(6.0);
                                let (rect, _) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 4.0),
                                    Sense::hover(),
                                );
                                let painter = ui.painter().with_clip_rect(rect);
                                painter.rect_filled(rect, Rounding::ZERO, Color32::from_rgb(36, 36, 41));
                                if *done {
                                    let color = if failed.is_some() {
                                        Color32::from_rgb(240, 120, 120)
                                    } else {
                                        accent_dim()
                                    };
                                    painter.rect_filled(rect, Rounding::ZERO, color);
                                } else {
                                    // Indeterminate: a segment sweeping across the bar.
                                    let t = (ui.input(|i| i.time) * 0.8).fract() as f32;
                                    let seg = rect.width() * 0.3;
                                    let x = rect.left() - seg + (rect.width() + seg) * t;
                                    let fill = Rect::from_min_max(
                                        egui::pos2(x, rect.top()),
                                        egui::pos2(x + seg, rect.bottom()),
                                    );
                                    painter.rect_filled(fill, Rounding::ZERO, accent_dim());
                                }
                            });
                        ui.add_space(8.0);
                    }
                });
            });

        for id in cancel_ids {
            self.cancel_launch(id);
        }
        for id in stop_ids {
            self.stop_game(id);
        }
        for id in dismiss_ids {
            self.active_launches.retain(|l| l.id != id);
        }
        if self.active_launches.is_empty() {
            self.launch_rx = None;
            self.launch_tx = None;
        }
    }

    pub(crate) fn import_window(&mut self, ctx: &egui::Context) {
        let mut open = self.import_open;
        let mut browse = false;
        let mut start = false;

        egui::Window::new("Import modpack")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::new(0.0, crate::ui::motion::rise_dy(ctx, "import")))
            .show(ctx, |ui| {
                ui.set_min_width(440.0);
                ui.label(
                    RichText::new("Modrinth, CurseForge or Prism pack: file, folder or URL")
                        .color(MUTED)
                        .size(11.0),
                );
                ui.add(
                    egui::TextEdit::singleline(&mut self.import_path)
                        .hint_text("/path/to/pack.mrpack or .zip")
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
                ui.small("You can also drag a pack file onto the window.");
                ui.small("CurseForge packs need a CurseForge API key.");
                let prism = crate::modpack::prism_instances();
                if !prism.is_empty() {
                    ui.add_space(6.0);
                    ui.label(RichText::new("Prism instances on this computer").color(MUTED).size(11.0));
                    egui::ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                        for (name, path) in &prism {
                            if ui.selectable_label(false, name).clicked() {
                                self.import_path = path.to_string_lossy().to_string();
                            }
                        }
                    });
                }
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
