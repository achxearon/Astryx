use super::*;

impl NebulaApp {
    // ----- Settings ----------------------------------------------------

    pub(crate) fn settings_ui(&mut self, ui: &mut egui::Ui) {
        let before = self.config.clone();
        page_title(ui, "Settings");
        ui.add_space(12.0);

        // ----- Appearance ---------------------------------------------
        section_title(ui, "Appearance");
        field_label(ui, "Accent colour");
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            for (name, rgb, _) in config::ACCENT_PRESETS.iter() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                ui.painter()
                    .rect_filled(rect, Rounding::ZERO, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
                if self.config.accent == *name {
                    ui.painter().rect_stroke(
                        rect.expand(3.0),
                        Rounding::ZERO,
                        Stroke::new(2.0_f32, TEXT),
                    );
                }
                if resp.clicked() {
                    self.config.accent = name.to_string();
                }
                resp.on_hover_text(*name)
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
            }
            let custom = self.config.accent == "Custom";
            let mut c = self.config.accent_custom;
            if ui.color_edit_button_srgb(&mut c).changed() {
                self.config.accent_custom = c;
                self.config.accent = "Custom".to_string();
            }
            ui.label(
                RichText::new("Custom")
                    .size(12.5)
                    .color(if custom { TEXT } else { MUTED }),
            );
        });

        ui.add_space(14.0);
        field_label(ui, "Interface scale");
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for step in config::SCALE_STEPS {
                let selected = (self.config.ui_scale - step).abs() < 0.01;
                if pill(ui, &format!("{:.0}%", step * 100.0), selected).clicked() {
                    self.config.ui_scale = step;
                }
            }
        });

        ui.add_space(14.0);
        field_label(ui, "Mod card size");
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for size in ["Small", "Medium", "Large"] {
                if pill(ui, size, self.config.mod_card_size == size).clicked() {
                    self.config.mod_card_size = size.to_string();
                }
            }
        });

        ui.add_space(16.0);
        setting_toggle(ui, "Background glow", &mut self.config.show_background);
        ui.add_space(6.0);
        setting_toggle(ui, "Minecraft version cover art", &mut self.config.show_cover_art);
        ui.add_space(6.0);
        setting_toggle(ui, "Intro animation", &mut self.config.show_intro);
        ui.add_space(6.0);
        setting_toggle(ui, "Launch animation", &mut self.config.launch_animation);
        ui.add_space(12.0);
        if ui
            .add(ghost_button("Reset appearance").min_size(Vec2::new(0.0, 34.0)))
            .clicked()
        {
            self.config.reset_appearance();
        }

        // ----- Game ---------------------------------------------------
        section_title(ui, "Game");
        field_label(ui, "Java path");
        ui.add_space(2.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.config.java_path)
                .hint_text("Auto-detect")
                .margin(Vec2::new(14.0, 12.0))
                .desired_width(f32::INFINITY),
        );

        ui.add_space(16.0);
        field_label(ui, "Data folder");
        ui.add_space(2.0);
        let data = launch::data_dir()
            .map(|p| p.to_string_lossy().to_string())
            .unwrap_or_default();
        ui.label(RichText::new(data).color(MUTED).size(12.5));

        ui.add_space(16.0);
        field_label(
            ui,
            &format!("Default memory · {}", gb_text(self.config.memory_mb)),
        );
        ui.add_space(2.0);
        let mut memory = self.config.memory_mb;
        if memory_bar(ui, &mut memory, true) {
            self.config.memory_mb = memory;
        }

        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.vertical(|ui| {
                field_label(ui, "Window width");
                ui.add_space(2.0);
                ui.add(egui::DragValue::new(&mut self.config.window_width).range(320..=7680));
            });
            ui.vertical(|ui| {
                field_label(ui, "Window height");
                ui.add_space(2.0);
                ui.add(egui::DragValue::new(&mut self.config.window_height).range(240..=4320));
            });
        });

        ui.add_space(16.0);
        setting_toggle(
            ui,
            "Close launcher when game starts",
            &mut self.config.close_after_launch,
        );
        setting_toggle(ui, "Discord Rich Presence", &mut self.config.discord_presence);
        ui.add_enabled_ui(self.config.discord_presence, |ui| {
            setting_toggle(
                ui,
                "Show server address in Discord activity",
                &mut self.config.show_server,
            );
        });

        section_title(ui, "Instances");
        setting_toggle(
            ui,
            "Share game settings and server list between instances",
            &mut self.config.share_settings,
        );

        if crate::config::BUNDLED_CF_KEY.is_none_or(str::is_empty) {
            // ----- Services -----------------------------------------------
            section_title(ui, "Services");
            field_label(ui, "CurseForge API key");
            ui.add_space(2.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.config.curseforge_key)
                    .password(true)
                    .hint_text("Optional, from console.curseforge.com")
                    .margin(Vec2::new(14.0, 12.0))
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);
        }

        if before != self.config {
            if let Err(e) = self.config.save() {
                self.status = format!("Failed to save settings: {e:#}");
            }
        }
    }
}
