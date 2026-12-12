use super::*;

enum PackAction {
    Toggle(String, bool),
    Raise(String),
    Lower(String),
    Remove(String),
}

impl NebulaApp {
    // ----- Instance detail: resource packs and shaders -------------------

    pub(crate) fn detail_packs(&mut self, ui: &mut egui::Ui, path: Option<&std::path::Path>) {
        let Some(path) = path else {
            return;
        };
        let kind = self.packs_view;
        ui.horizontal(|ui| {
            for (label, k) in [
                ("Resource packs", modrinth::PackKind::Resource),
                ("Shader packs", modrinth::PackKind::Shader),
            ] {
                if pill(ui, label, self.packs_view == k).clicked() && self.packs_view != k {
                    self.packs_view = k;
                    self.refresh_packs();
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(ghost_button("Open folder").min_size(Vec2::new(0.0, 30.0)))
                    .clicked()
                {
                    let dir = path.join(kind.dir());
                    let _ = std::fs::create_dir_all(&dir);
                    open_path(&dir);
                }
            });
        });
        ui.add_space(6.0);
        ui.label(
            RichText::new(match kind {
                modrinth::PackKind::Resource => {
                    "The top pack has the highest priority. Changes apply on the next launch."
                }
                modrinth::PackKind::Shader => {
                    "Shaders need Iris (Fabric, Quilt) or OptiFine. Pick the pack in the game's video settings."
                }
            })
            .color(MUTED)
            .size(12.5),
        );
        ui.add_space(8.0);

        if self.pack_files.is_empty() {
            ui.label(
                RichText::new(format!("No {} installed. Use Browse mods to add some.", kind.plural()))
                    .color(MUTED)
                    .size(13.0),
            );
            return;
        }

        let files = self.pack_files.clone();
        let enabled_count = files.iter().filter(|p| p.enabled).count();
        let mut action: Option<PackAction> = None;
        card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, p) in files.iter().enumerate() {
                let row = egui::Frame::none()
                    .inner_margin(egui::Margin::symmetric(18.0, 12.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.push_id(&p.file, |ui| {
                            ui.horizontal(|ui| {
                                let lit = p.enabled || kind == modrinth::PackKind::Shader;
                                ui.vertical(|ui| {
                                    ui.label(
                                        RichText::new(&p.name)
                                            .size(15.0)
                                            .color(if lit { TEXT } else { MUTED }),
                                    );
                                    let sub = if p.size > 0 {
                                        format!("{} · {}", p.source, fsutil::human_size(p.size))
                                    } else {
                                        p.source.to_string()
                                    };
                                    ui.label(RichText::new(sub).color(MUTED).size(12.5));
                                });
                                ui.with_layout(
                                    egui::Layout::right_to_left(egui::Align::Center),
                                    |ui| {
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    RichText::new("Remove").color(MUTED).size(12.5),
                                                )
                                                .frame(false),
                                            )
                                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                                            .clicked()
                                        {
                                            action = Some(PackAction::Remove(p.file.clone()));
                                        }
                                        if kind == modrinth::PackKind::Resource {
                                            let mut on = p.enabled;
                                            if toggle(ui, &mut on).changed() {
                                                action = Some(PackAction::Toggle(p.file.clone(), on));
                                            }
                                            if p.enabled {
                                                if ui
                                                    .add_enabled(
                                                        i + 1 < enabled_count,
                                                        ghost_button("Down").small(),
                                                    )
                                                    .clicked()
                                                {
                                                    action = Some(PackAction::Lower(p.file.clone()));
                                                }
                                                if ui
                                                    .add_enabled(i > 0, ghost_button("Up").small())
                                                    .clicked()
                                                {
                                                    action = Some(PackAction::Raise(p.file.clone()));
                                                }
                                            }
                                        }
                                    },
                                );
                            });
                        });
                    });
                if i + 1 < files.len() {
                    let r = row.response.rect;
                    ui.painter()
                        .hline(r.x_range(), r.bottom(), Stroke::new(1.0_f32, BORDER));
                }
            }
        });

        let Some(action) = action else {
            return;
        };
        let result = match &action {
            PackAction::Toggle(f, on) => crate::packs::set_enabled(path, f, *on),
            PackAction::Raise(f) => crate::packs::move_pack(path, f, true),
            PackAction::Lower(f) => crate::packs::move_pack(path, f, false),
            PackAction::Remove(f) => crate::packs::remove(kind, path, f),
        };
        match result {
            Ok(()) => {
                if let PackAction::Remove(f) = &action {
                    self.status = format!("Removed {f}.");
                    self.refresh_mods();
                } else {
                    self.refresh_packs();
                }
            }
            Err(e) => self.status = format!("Error: {e:#}"),
        }
    }
}
