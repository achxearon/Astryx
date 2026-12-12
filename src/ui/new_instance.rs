use super::*;

impl NebulaApp {
    // ----- New instance ------------------------------------------------

    pub(crate) fn new_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        page_title(ui, "New instance");
        ui.add_space(12.0);

        let avail = ui.available_rect_before_wrap();
        let gap = 28.0;
        let right_w = 380.0_f32.min(avail.width() * 0.4);
        let left_w = avail.width() - right_w - gap;
        let left = Rect::from_min_size(avail.min, Vec2::new(left_w, 560.0));
        let right = Rect::from_min_size(
            egui::pos2(avail.left() + left_w + gap, avail.top()),
            Vec2::new(right_w, 300.0),
        );

        let mut create = false;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left), |ui| {
            field_label(ui, "Name");
            ui.add_space(2.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.new_name)
                    .hint_text("My instance")
                    .margin(Vec2::new(14.0, 12.0))
                    .desired_width(left_w),
            );
            ui.add_space(14.0);
            field_label(ui, "Game version");
            ui.add_space(2.0);
            if self.versions.is_empty() {
                ui.label(
                    RichText::new(if self.loading_versions {
                        "Loading versions..."
                    } else {
                        "No versions loaded yet."
                    })
                    .color(MUTED),
                );
                if !self.loading_versions
                    && ui.add(ghost_button("Refresh")).clicked()
                {
                    self.start_refresh(ctx.clone());
                }
            } else {
                card_frame().show(ui, |ui| {
                    ui.set_width(left_w - 2.0);
                    egui::ScrollArea::vertical()
                        .max_height(236.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let count = self.versions.len();
                            for i in 0..count {
                                let (rect, response) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 46.0),
                                    Sense::click(),
                                );
                                let selected = self.selected_version == Some(i);
                                if selected {
                                    ui.painter()
                                        .rect_filled(rect, Rounding::ZERO, CARD_HI);
                                } else if response.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        Rounding::ZERO,
                                        Color32::from_rgb(24, 24, 26),
                                    );
                                }
                                // Minecraft-style grass block icon next to each version.
                                let block = Rect::from_min_size(
                                    egui::pos2(rect.left() + 8.0, rect.center().y - 10.0),
                                    Vec2::splat(20.0),
                                );
                                let painter = ui.painter();
                                painter.rect_filled(
                                    block,
                                    Rounding::ZERO,
                                    Color32::from_rgb(106, 160, 64),
                                ); // grass top
                                painter.rect_filled(
                                    Rect::from_min_max(
                                        egui::pos2(block.left(), block.center().y),
                                        egui::pos2(block.right(), block.bottom()),
                                    ),
                                    Rounding::ZERO,
                                    Color32::from_rgb(139, 119, 101),
                                ); // dirt
                                painter.rect_stroke(
                                    block,
                                    Rounding::ZERO,
                                    Stroke::new(1.0_f32, Color32::from_rgb(60, 80, 40)),
                                );
                                ui.painter().text(
                                    egui::pos2(rect.left() + 36.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &self.versions[i].id,
                                    FontId::proportional(15.0),
                                    TEXT,
                                );
                                ui.painter().text(
                                    egui::pos2(rect.right() - 18.0, rect.center().y),
                                    Align2::RIGHT_CENTER,
                                    if i == 0 { "Latest release" } else { "Release" },
                                    FontId::proportional(13.0),
                                    MUTED,
                                );
                                if i + 1 < count {
                                    ui.painter().hline(
                                        rect.x_range(),
                                        rect.bottom(),
                                        Stroke::new(1.0_f32, BORDER),
                                    );
                                }
                                if response.clicked() {
                                    self.selected_version = Some(i);
                                }
                                response.on_hover_cursor(egui::CursorIcon::PointingHand);
                            }
                        });
                });
            }
            ui.add_space(14.0);
            field_label(ui, "Loader");
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let loaders = self.loaders.clone();
                for (i, name) in loaders.iter().enumerate() {
                    if pill(ui, name, self.selected_loader == i).clicked() {
                        self.selected_loader = i;
                        self.updates.clear();
                    }
                }
            });
        });

        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(right), |ui| {
            card_frame()
                .inner_margin(egui::Margin::same(20.0))
                .show(ui, |ui| {
                    ui.set_width(right_w - 42.0);
                    ui.label(RichText::new("Summary").size(16.0));
                    ui.add_space(8.0);
                    let version = self
                        .selected_version_id()
                        .unwrap_or_else(|| "Choose a version".to_string());
                    ui.label(
                        RichText::new(format!("{} · {}", self.loader_label(), version))
                            .color(MUTED)
                            .size(14.0),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("Memory: {}", gb_text(self.config.memory_mb)))
                            .color(MUTED)
                            .size(14.0),
                    );
                    ui.add_space(4.0);
                    let mut memory = self.config.memory_mb;
                    memory_bar(ui, &mut memory, false);
                    ui.add_space(10.0);
                    let can = !self.is_any_launch_active() && self.selected_version.is_some();
                    ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                can,
                                primary_button("Create")
                                    .min_size(Vec2::new(ui.available_width(), 46.0)),
                            )
                            .clicked()
                        {
                            create = true;
                        }
                    });
                });
        });

        ui.allocate_rect(
            Rect::from_min_size(avail.min, Vec2::new(avail.width(), 520.0)),
            Sense::hover(),
        );
        if create {
            self.start_install(false, ctx.clone());
        }
    }
}
