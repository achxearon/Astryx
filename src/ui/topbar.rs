use super::sidebar::nav_of;
use super::*;

const HEIGHT: f32 = 52.0;
const TABS: [&str; 3] = ["Play", "Skins", "Patch notes"];

impl NebulaApp {
    // ----- top bar -----------------------------------------------------

    /// Section title and, under Home, the Play, Skins and Patch notes tabs.
    pub(crate) fn top_bar(&mut self, ctx: &egui::Context) {
        let section = nav_of(self.page);
        let title = match section {
            Page::Home => "JAVA EDITION",
            Page::Mods => "BROWSE",
            Page::Account => "ACCOUNTS",
            Page::Settings => "SETTINGS",
            Page::Help => "HELP",
            _ => "",
        };
        let active = match self.page {
            Page::Home | Page::Instance | Page::New => Some(0),
            Page::Skins => Some(1),
            Page::Patch => Some(2),
            _ => None,
        };
        let mut go = None;
        egui::TopBottomPanel::top("topbar")
            .exact_height(HEIGHT)
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(PANEL))
            .show(ctx, |ui| {
                let bar = ui.max_rect();
                let id = egui::Id::new("topbar");
                ui.painter().hline(bar.x_range(), bar.bottom() - 0.5, Stroke::new(1.0_f32, BORDER));
                let cy = bar.center().y;
                let heading = ui.painter().layout_no_wrap(title.to_string(), FontId::proportional(15.0), TEXT);
                let mut x = bar.left() + 28.0;
                let heading_w = heading.size().x;
                ui.painter().galley(egui::pos2(x, cy - heading.size().y / 2.0), heading, TEXT);
                x += heading_w + 22.0;

                let mut span = None;
                if let Some(active) = active {
                    ui.painter().vline(x, cy - 10.0..=cy + 10.0, Stroke::new(1.0_f32, BORDER_HI));
                    x += 24.0;
                    for (i, text) in TABS.iter().enumerate() {
                        let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(14.5), TEXT);
                        let w = galley.size().x;
                        let rect = Rect::from_min_size(egui::pos2(x, bar.top()), Vec2::new(w, bar.height()));
                        let response = ui
                            .interact(rect.expand2(Vec2::new(8.0, 0.0)), id.with(*text), Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand);
                        let sel_t = ctx.animate_bool_with_time(id.with(("sel", *text)), i == active, 0.16);
                        let hov_t = ctx.animate_bool_with_time(id.with(("hov", *text)), response.hovered(), 0.12);
                        let color = lerp_color(MUTED, TEXT, sel_t.max(hov_t * 0.6));
                        ui.painter().galley_with_override_text_color(
                            egui::pos2(x, cy - galley.size().y / 2.0),
                            galley,
                            color,
                        );
                        if i == active {
                            span = Some((x, x + w));
                        }
                        if response.clicked() {
                            go = Some(match i {
                                0 => Page::Home,
                                1 => Page::Skins,
                                _ => Page::Patch,
                            });
                        }
                        x += w + 28.0;
                    }
                }
                // The underline glides between tabs.
                if let Some((a, b, alpha)) = motion::glide(ctx, id.with("underline"), span) {
                    let line = Rect::from_x_y_ranges(a..=b, bar.bottom() - 2.0..=bar.bottom());
                    ui.painter().rect_filled(line, Rounding::ZERO, accent().gamma_multiply(alpha));
                }
            });
        if let Some(page) = go {
            self.page = page;
        }
    }
}
