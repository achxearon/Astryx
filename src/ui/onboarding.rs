use super::*;
use std::path::PathBuf;

impl NebulaApp {
    // ----- First launch setup ------------------------------------------

    pub(crate) fn onboarding_ui(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.onboarding_pick {
            match rx.try_recv() {
                Ok(picked) => {
                    if let Some(dir) = picked {
                        self.onboarding_path = dir.to_string_lossy().to_string();
                        self.onboarding_err.clear();
                    }
                    self.onboarding_pick = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.onboarding_pick = None,
                Err(mpsc::TryRecvError::Empty) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                }
            }
        }

        let mut browse = false;
        let mut use_default = false;
        let mut finish = false;
        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::TRANSPARENT))
            .show(ctx, |_| {});
        egui::Window::new("Welcome to Astryx")
            .title_bar(false)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, motion::rise_dy(ctx, "welcome")])
            .show(ctx, |ui| {
                ui.set_width(520.0);
                ui.add_space(6.0);
                ui.label(RichText::new("Welcome to Astryx").size(22.0));
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "Choose where Astryx stores game files: instances, mods, \
                         Java runtimes, libraries and assets. Make sure the drive \
                         has several GB free.",
                    )
                    .color(MUTED)
                    .size(13.0),
                );
                ui.add_space(14.0);
                field_label(ui, "Install location");
                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.onboarding_path)
                            .margin(Vec2::new(14.0, 12.0))
                            .desired_width(ui.available_width() - 100.0),
                    );
                    if self.onboarding_pick.is_some() {
                        ui.spinner();
                    } else if ui
                        .add(ghost_button("Browse").min_size(Vec2::new(0.0, 40.0)))
                        .clicked()
                    {
                        browse = true;
                    }
                });
                if !self.onboarding_err.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(&self.onboarding_err)
                            .color(Color32::from_rgb(240, 120, 120))
                            .size(12.5),
                    );
                }
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui
                        .add(primary_button("Continue").min_size(Vec2::new(110.0, 38.0)))
                        .clicked()
                    {
                        finish = true;
                    }
                    if ui
                        .add(ghost_button("Use default").min_size(Vec2::new(0.0, 38.0)))
                        .clicked()
                    {
                        use_default = true;
                    }
                });
                ui.add_space(6.0);
            });

        if use_default {
            self.onboarding_path = launch::default_data_dir()
                .map(|p| p.to_string_lossy().to_string())
                .unwrap_or_default();
            self.onboarding_err.clear();
        }
        if browse {
            let start = PathBuf::from(self.onboarding_path.trim());
            let (tx, rx) = mpsc::channel();
            self.onboarding_pick = Some(rx);
            let ctx = ctx.clone();
            thread::spawn(move || {
                let mut dialog = rfd::FileDialog::new().set_title("Choose install location");
                if start.is_dir() {
                    dialog = dialog.set_directory(&start);
                }
                let _ = tx.send(dialog.pick_folder());
                ctx.request_repaint();
            });
        }
        if finish {
            self.finish_onboarding();
        }
    }

    fn finish_onboarding(&mut self) {
        let dir = PathBuf::from(self.onboarding_path.trim());
        if let Err(e) = launch::set_data_dir(&dir) {
            self.onboarding_err = format!("{e:#}");
            return;
        }
        self.config = Config::load();
        if let Err(e) = self.config.save() {
            self.onboarding_err = format!("Failed to save settings: {e:#}");
            return;
        }
        self.session = auth::load_session().ok().flatten();
        self.accounts = auth::list_accounts();
        self.instances = scan_instances();
        self.status = "Choose a version to get started.".to_string();
        self.onboarding = false;
    }
}
