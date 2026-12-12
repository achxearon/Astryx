use super::*;

impl NebulaApp {
    // ----- Sign-in popup ----------------------------------------------

    pub(crate) fn offline_window(&mut self, ctx: &egui::Context) {
        if !self.offline_open {
            return;
        }
        let mut add = false;
        let mut cancel = false;
        egui::Window::new("Add offline account")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(340.0);
                ui.label(
                    RichText::new(
                        "Play without a Microsoft account. Works in singleplayer and on \
                         offline-mode servers only.",
                    )
                    .color(MUTED)
                    .size(12.0),
                );
                ui.add_space(8.0);
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.offline_name)
                        .hint_text("Username (3-16 letters, numbers, _)")
                        .margin(Vec2::new(14.0, 12.0))
                        .char_limit(16)
                        .desired_width(f32::INFINITY),
                );
                if self.offline_fresh {
                    edit.request_focus();
                    self.offline_fresh = false;
                }
                if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    add = true;
                }
                if !self.offline_err.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(&self.offline_err)
                            .color(Color32::from_rgb(240, 120, 120))
                            .size(12.5),
                    );
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add(primary_button("Add").min_size(Vec2::new(84.0, 36.0))).clicked() {
                        add = true;
                    }
                    if ui.add(ghost_button("Cancel").min_size(Vec2::new(0.0, 36.0))).clicked() {
                        cancel = true;
                    }
                });
            });
        if add {
            self.add_offline_account();
        }
        if cancel {
            self.offline_open = false;
        }
    }

    pub(crate) fn accounts_window(&mut self, ctx: &egui::Context) {
        if !self.accounts_open {
            return;
        }
        let mut open = true;
        let mut switch_to: Option<String> = None;
        let mut remove: Option<String> = None;
        let mut add_microsoft = false;
        let mut add_offline = false;
        let active = self.session.as_ref().map(|s| s.uuid.clone());
        egui::Window::new("Accounts")
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(380.0);
                if self.accounts.is_empty() {
                    ui.label(RichText::new("No accounts yet.").color(MUTED).size(13.0));
                }
                for acc in &self.accounts {
                    let is_active = active.as_deref() == Some(acc.uuid.as_str());
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::hover());
                        let initial = acc
                            .name
                            .chars()
                            .next()
                            .map(|c| c.to_uppercase().to_string())
                            .unwrap_or_else(|| "?".to_string());
                        if is_active {
                            paint_head(ui, &self.head, rect, &initial);
                        } else {
                            paint_head(ui, &None, rect, &initial);
                        }
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&acc.name).size(14.0));
                            let kind = if acc.offline { "Offline" } else { "Microsoft" };
                            ui.label(RichText::new(kind).color(MUTED).size(12.0));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.add(ghost_button("Remove").min_size(Vec2::new(0.0, 32.0))).clicked() {
                                remove = Some(acc.uuid.clone());
                            }
                            if is_active {
                                ui.label(RichText::new("Active").color(accent()).size(12.5));
                            } else if ui
                                .add(ghost_button("Use").min_size(Vec2::new(0.0, 32.0)))
                                .clicked()
                            {
                                switch_to = Some(acc.uuid.clone());
                            }
                        });
                    });
                    ui.add_space(4.0);
                }
                ui.separator();
                ui.horizontal(|ui| {
                    if self.auth_rx.is_some() {
                        ui.spinner();
                    } else if ui
                        .add(primary_button("Add Microsoft").min_size(Vec2::new(0.0, 34.0)))
                        .clicked()
                    {
                        add_microsoft = true;
                    }
                    if ui
                        .add(ghost_button("Add offline").min_size(Vec2::new(0.0, 34.0)))
                        .clicked()
                    {
                        add_offline = true;
                    }
                });
            });
        if let Some(uuid) = switch_to {
            self.switch_account(&uuid);
        }
        if let Some(uuid) = remove {
            self.remove_account(&uuid);
        }
        if add_microsoft {
            self.start_sign_in();
        }
        if add_offline {
            self.open_offline_dialog();
        }
        if !open {
            self.accounts_open = false;
        }
    }

    pub(crate) fn auth_window(&mut self, ctx: &egui::Context) {
        let Some(info) = &self.auth_pending else {
            return;
        };
        let mut cancel = false;
        egui::Window::new("Sign in to Microsoft")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(340.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Open");
                    ui.hyperlink_to(&info.verification_uri, &info.verification_uri);
                    ui.label("and enter this code:");
                });
                ui.add_space(6.0);
                ui.label(RichText::new(&info.user_code).monospace().size(26.0).strong());
                ui.add_space(6.0);
                ui.label(RichText::new(&info.message).color(MUTED).size(12.0));
                ui.add_space(10.0);
                if ui.add(ghost_button("Cancel").min_size(Vec2::new(0.0, 36.0))).clicked() {
                    cancel = true;
                }
            });
        if cancel {
            self.auth_pending = None;
            self.auth_rx = None;
            self.status = "Sign-in cancelled.".to_string();
        }
    }

    // ----- Launch screen ----------------------------------------------
}
