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

    pub(crate) fn auth_window(&mut self, ctx: &egui::Context) {
        let Some(info) = &self.auth_pending else {
            return;
        };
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
            });
    }

    // ----- Launch screen ----------------------------------------------
}
