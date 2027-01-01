use super::*;

const SITE: &str = "https://astryxlauncher.xyz.ci";
const REPO: &str = "https://github.com/achxearon/Astryx";
const CHANGELOG: &str = include_str!("../../CHANGELOG.md");

/// One card row: a title and a line of text, with a button on the right.
fn help_row(ui: &mut egui::Ui, title: &str, text: &str, button: &str) -> bool {
    let mut clicked = false;
    egui::Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .inner_margin(egui::Margin::symmetric(16.0, 14.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(title).size(15.0).strong());
                    ui.label(RichText::new(text).color(MUTED).size(13.0));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    clicked = ui.add(ghost_button(button).min_size(Vec2::new(96.0, 34.0))).clicked();
                });
            });
        });
    ui.add_space(8.0);
    clicked
}

impl NebulaApp {
    // ----- Help --------------------------------------------------------

    pub(crate) fn help_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        page_title(ui, "Help");
        ui.add_space(12.0);
        if help_row(ui, "Website", "Downloads, screenshots and features.", "Open") {
            ctx.open_url(egui::OpenUrl::new_tab(SITE));
        }
        if help_row(ui, "Report a problem", "Open an issue and include your version and the log from the Logs tab.", "Open") {
            ctx.open_url(egui::OpenUrl::new_tab(format!("{REPO}/issues")));
        }
        if help_row(ui, "Source code", "Browse the code and the release notes.", "Open") {
            ctx.open_url(egui::OpenUrl::new_tab(REPO));
        }
        if help_row(ui, "Data folder", "Instances, skins, backups and settings are stored here.", "Open folder") {
            if let Ok(dir) = launch::data_dir() {
                open_path(&dir);
            }
        }
        ui.add_space(6.0);
        ui.label(
            RichText::new(format!("Astryx v{} · MIT licensed", selfupdate::VERSION))
                .color(MUTED)
                .size(12.0),
        );
        ui.add_space(20.0);
        ui.label(RichText::new("Changelog").size(18.0).strong());
        for line in CHANGELOG.lines() {
            if let Some(version) = line.strip_prefix("## ") {
                ui.add_space(12.0);
                ui.label(RichText::new(version).size(14.0).strong());
            } else if let Some(item) = line.strip_prefix("- ") {
                ui.label(RichText::new(format!("• {item}")).color(MUTED).size(13.0));
            }
        }
    }

    pub(crate) fn patch_ui(&mut self, ui: &mut egui::Ui) {
        page_title(ui, "Patch notes");
        ui.add_space(12.0);
        ui.label(RichText::new("Minecraft and Astryx patch notes will appear here.").color(MUTED));
    }
}
