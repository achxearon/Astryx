use super::*;

impl NebulaApp {
    // ----- Home --------------------------------------------------------

    pub(crate) fn last_played_instance(&self) -> Option<instance::InstanceSummary> {
        self.instances
            .iter()
            .find(|inst| inst.dir == self.config.last_played)
            .or_else(|| self.instances.first())
            .cloned()
    }

    pub(crate) fn home_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.ensure_topo(ctx);
        let mut go_new = false;
        let mut go_import = false;
        page_title(ui, "Home");
        ui.add_space(14.0);

        let last = self.last_played_instance();
        if last.is_some() {
            egui::Area::new(egui::Id::new("home_actions"))
                .anchor(Align2::RIGHT_TOP, Vec2::new(-52.0, 52.0 + motion::rise_dy(ctx, "home-actions")))
                .show(ctx, |ui| {
                    egui::Frame::none()
                        .fill(PANEL)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .shadow(egui::epaint::Shadow {
                            offset: Vec2::new(0.0, 8.0),
                            blur: 24.0,
                            spread: 0.0,
                            color: Color32::from_black_alpha(120),
                        })
                        .inner_margin(egui::Margin::same(6.0))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                if ui
                                    .add(primary_button("New instance").min_size(Vec2::new(0.0, 36.0)))
                                    .clicked()
                                {
                                    go_new = true;
                                }
                                if ui
                                    .add(ghost_button("Import modpack").min_size(Vec2::new(0.0, 36.0)))
                                    .clicked()
                                {
                                    go_import = true;
                                }
                            });
                        });
                });
        }
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 270.0), Sense::hover());
        self.paint_topo(ui, rect);
        let art_ver = last.as_ref().map(|i| i.mc_version.clone()).unwrap_or_default();
        self.art.request(&art_ver, ctx);
        if let Some(tex) = self.art.get(&art_ver) {
            crate::art::paint_cover(ui, tex, rect);
            ui.painter().rect_filled(rect, Rounding::ZERO, Color32::from_black_alpha(140));
        }
        ui.painter().rect_stroke(
            rect,
            Rounding::ZERO,
            Stroke::new(1.0_f32, Color32::from_rgb(52, 48, 70)),
        );

        let mut play: Option<String> = None;
        let mut open_folder: Option<String> = None;
        let inner = Rect::from_min_max(
            egui::pos2(rect.left() + 26.0, rect.top() + 24.0),
            egui::pos2(rect.right() - 26.0, rect.bottom() - 24.0),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                match &last {
                    Some(inst) => {
                        let running = playtime::running_instance(&inst.dir);
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    !self.is_any_launch_active(),
                                    primary_button("Play").min_size(Vec2::new(88.0, 38.0)),
                                )
                                .clicked()
                            {
                                play = Some(inst.dir.clone());
                            }
                            if ui
                                .add(ghost_button("Open folder").min_size(Vec2::new(0.0, 38.0)))
                                .clicked()
                            {
                                open_folder = Some(inst.dir.clone());
                            }
                        });
                        ui.add_space(8.0);
                        let loader = if inst.loader.is_empty() {
                            "Vanilla".to_string()
                        } else {
                            inst.loader.clone()
                        };
                        ui.label(
                            RichText::new(format!(
                                "{} · {} · {} mods",
                                loader,
                                inst.mc_version,
                                mod_count(&inst.dir)
                            ))
                            .color(MUTED)
                            .size(14.0),
                        );
                        ui.label(RichText::new(&inst.name).size(32.0).strong());
                        let played = if inst.playtime_secs > 0 {
                            format!("Last played · {} played", playtime::format_duration(inst.playtime_secs))
                        } else {
                            "Last played".to_string()
                        };
                        match running {
                            Some(started) => ui.label(
                                RichText::new(format!("● Running · {}", playtime::since_label(started)))
                                    .color(Color32::from_rgb(104, 217, 150))
                                    .size(13.0),
                            ),
                            None => ui.label(RichText::new(played).color(MUTED).size(13.0)),
                        };
                    }
                    None => {
                        ui.horizontal(|ui| {
                            if ui
                                .add(primary_button("New instance").min_size(Vec2::new(0.0, 38.0)))
                                .clicked()
                            {
                                go_new = true;
                            }
                            if ui
                                .add(ghost_button("Import modpack").min_size(Vec2::new(0.0, 38.0)))
                                .clicked()
                            {
                                go_import = true;
                            }
                        });
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Create an instance to start playing.")
                                .color(MUTED)
                                .size(14.0),
                        );
                        ui.label(RichText::new("Welcome to Astryx").size(32.0).strong());
                    }
                }
            });
        });

        if !self.instances.is_empty() {
            ui.add_space(24.0);
            ui.label(RichText::new("Library").size(18.0).strong());
            ui.add_space(8.0);
            self.library_grid(ui, ctx);
        }

        if let Some(dir) = play {
            self.start_instance(dir, ctx.clone());
        }
        if let Some(dir) = open_folder {
            if let Ok(path) = launch::instance_dir(&dir) {
                open_path(&path);
            }
        }
        if go_new {
            self.page = Page::New;
        }
        if go_import {
            self.import_open = true;
        }
    }

    // ----- Library -----------------------------------------------------

    pub(crate) fn library_grid(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let gap = 16.0;
        let avail = ui.available_width();
        let cols = if avail >= 760.0 { 3 } else { 2 };
        let card_w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;
        let card_h = 176.0;
        let instances = self.instances.clone();
        let mut open: Option<String> = None;
        let mut play: Option<String> = None;
        for (row_i, row) in instances.chunks(cols).enumerate() {
            let (row_rect, _) = ui.allocate_exact_size(Vec2::new(avail, card_h), Sense::hover());
            for (c, inst) in row.iter().enumerate() {
                let (alpha, dy) = motion::enter(ctx, "lib", "lib", &inst.dir, row_i + c);
                let rect = Rect::from_min_size(
                    egui::pos2(row_rect.left() + c as f32 * (card_w + gap), row_rect.top() + dy),
                    Vec2::new(card_w, card_h),
                );
                let base_opacity = ui.opacity();
                ui.set_opacity(base_opacity * alpha);
                let card = ui.interact(rect, ui.id().with(("card", &inst.dir)), Sense::click());
                let lift = motion::hover_t(ctx, card.id, ui.rect_contains_pointer(rect));
                let lift_mark = motion::mark(ui);
                let fill = hover_fill(ui, card.id.with("hv"), card.hovered());
                ui.painter().add(egui::epaint::Shadow {
                    offset: Vec2::new(0.0, 6.0),
                    blur: 18.0,
                    spread: 0.0,
                    color: Color32::from_black_alpha(70),
                }.as_shape(rect, Rounding::ZERO));
                ui.painter().rect_filled(rect, Rounding::ZERO, fill);
                self.art.request(&inst.mc_version, ctx);
                if let Some(tex) = self.art.get(&inst.mc_version) {
                    crate::art::paint_cover(ui, tex, rect);
                    let a = if card.hovered() { 45 } else { 70 };
                    scrim(ui, rect, a);
                }
                ui.painter().rect_stroke(
                    rect,
                    Rounding::ZERO,
                    Stroke::new(1.0_f32, lerp_color(BORDER, accent_dim(), lift)),
                );
                ui.painter().text(
                    egui::pos2(rect.left() + 20.0, rect.top() + 26.0),
                    Align2::LEFT_CENTER,
                    &inst.name,
                    FontId::proportional(15.0),
                    TEXT,
                );
                let loader = if inst.loader.is_empty() { "Vanilla" } else { &inst.loader };
                ui.painter().text(
                    egui::pos2(rect.left() + 20.0, rect.top() + 48.0),
                    Align2::LEFT_CENTER,
                    format!("{} · {}", loader, inst.mc_version),
                    FontId::proportional(13.0),
                    Color32::from_rgb(215, 215, 222),
                );
                let running = playtime::running_instance(&inst.dir);
                if let Some(started) = running {
                    ui.painter().text(
                        egui::pos2(rect.left() + 20.0, rect.top() + 68.0),
                        Align2::LEFT_CENTER,
                        format!("● Running · {}", playtime::since_label(started)),
                        FontId::proportional(13.0),
                        Color32::from_rgb(104, 217, 150),
                    );
                } else if inst.playtime_secs > 0 {
                    ui.painter().text(
                        egui::pos2(rect.left() + 20.0, rect.top() + 68.0),
                        Align2::LEFT_CENTER,
                        format!("{} played", playtime::format_duration(inst.playtime_secs)),
                        FontId::proportional(13.0),
                        Color32::from_rgb(170, 170, 180),
                    );
                }
                let button_rect = Rect::from_min_size(
                    egui::pos2(rect.left() + 20.0, rect.bottom() - 20.0 - 36.0),
                    Vec2::new(84.0, 36.0),
                );
                let button = ui.interact(button_rect, ui.id().with(("play", &inst.dir)), Sense::click());
                let button_fill = if button.hovered() {
                    Color32::from_rgb(38, 38, 42)
                } else {
                    CARD_HI
                };
                ui.painter()
                    .rect_filled(button_rect, Rounding::ZERO, button_fill);
                ui.painter().rect_stroke(
                    button_rect,
                    Rounding::ZERO,
                    Stroke::new(1.0_f32, Color32::from_rgb(48, 48, 53)),
                );
                ui.painter().text(
                    button_rect.center(),
                    Align2::CENTER_CENTER,
                    "Play",
                    FontId::proportional(14.0),
                    TEXT,
                );
                if button.clicked() {
                    play = Some(inst.dir.clone());
                } else if card.clicked() {
                    open = Some(inst.dir.clone());
                }
                button.on_hover_cursor(egui::CursorIcon::PointingHand);
                card.on_hover_cursor(egui::CursorIcon::PointingHand);

                let del_rect = Rect::from_min_size(
                    egui::pos2(rect.right() - 26.0, rect.top() + 10.0),
                    Vec2::splat(20.0),
                );
                let del = ui.interact(del_rect, ui.id().with(("delete", &inst.dir)), Sense::click());
                let del_fill = if del.hovered() {
                    Color32::from_rgba_unmultiplied(190, 60, 60, 40)
                } else {
                    Color32::from_rgba_unmultiplied(190, 60, 60, 20)
                };
                ui.painter().rect_filled(del_rect, Rounding::ZERO, del_fill);
                ui.painter().rect_stroke(
                    del_rect,
                    Rounding::ZERO,
                    Stroke::new(1.0_f32, Color32::from_rgb(190, 60, 60)),
                );
                ui.painter().text(
                    del_rect.center(),
                    Align2::CENTER_CENTER,
                    "×",
                    FontId::proportional(14.0),
                    Color32::from_rgb(240, 120, 120),
                );
                if del.clicked() {
                    self.delete_dir = Some(inst.dir.clone());
                }
                del.on_hover_cursor(egui::CursorIcon::PointingHand);
                motion::shift(ui, lift_mark, -motion::LIFT * lift);
                ui.set_opacity(base_opacity);
            }
            ui.add_space(gap - 6.0);
        }

        if let Some(dir) = play {
            self.start_instance(dir, ctx.clone());
        }
        if let Some(dir) = open {
            self.open_detail(dir);
        }
    }
}
