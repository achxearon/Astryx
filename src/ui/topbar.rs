use super::*;

const HEIGHT: f32 = 60.0;
const TABS: [(&str, Page); 6] = [
    ("Home", Page::Home),
    ("Browse", Page::Mods),
    ("Skins", Page::Skins),
    ("Patch notes", Page::Patch),
    ("Settings", Page::Settings),
    ("Help", Page::Help),
];

impl NebulaApp {
    // ----- top bar -----------------------------------------------------

    /// Brand, page tabs and the account, across the top of the window.
    pub(crate) fn top_bar(&mut self, ctx: &egui::Context) {
        self.update_head(ctx);
        let head = self.head.clone();
        let label = self.session.as_ref().map_or_else(|| "Sign in".to_string(), |s| s.name.clone());
        let initial = self
            .session
            .as_ref()
            .and_then(|s| s.name.chars().next())
            .map_or_else(|| "?".to_string(), |c| c.to_uppercase().to_string());
        let current = match self.page {
            Page::Instance | Page::New => Page::Home,
            other => other,
        };
        let fill = if self.page == Page::Home { Color32::from_black_alpha(110) } else { PANEL };
        let mut go = None;
        egui::TopBottomPanel::top("topbar")
            .exact_height(HEIGHT)
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(fill))
            .show(ctx, |ui| {
                let bar = ui.max_rect();
                let id = egui::Id::new("topbar");
                let cy = bar.center().y;
                let icon = Rect::from_center_size(egui::pos2(bar.left() + 34.0, cy), Vec2::splat(28.0));
                brand_icon(ui, icon);
                let brand = ui.painter().text(
                    egui::pos2(icon.right() + 10.0, cy + 1.0),
                    Align2::LEFT_CENTER,
                    "Astryx",
                    FontId::new(16.0, egui::FontFamily::Name("nebula_retro".into())),
                    accent(),
                );
                let mut x = brand.right() + 36.0;
                let mut span = None;
                for (text, page) in TABS {
                    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::proportional(14.5), TEXT);
                    let w = galley.size().x;
                    let rect = Rect::from_min_size(egui::pos2(x, bar.top()), Vec2::new(w, bar.height()));
                    let response = ui
                        .interact(rect.expand2(Vec2::new(8.0, 0.0)), id.with(text), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand);
                    let on = current == page;
                    let color = if on || response.hovered() { TEXT } else { Color32::from_white_alpha(160) };
                    ui.painter().galley_with_override_text_color(egui::pos2(x, cy - galley.size().y / 2.0), galley, color);
                    if on {
                        span = Some((x, x + w));
                    }
                    if response.clicked() {
                        go = Some(page);
                    }
                    x += w + 26.0;
                }
                // The underline glides between tabs.
                if let Some((a, b, alpha)) = motion::glide(ctx, id.with("underline"), span) {
                    let line = Rect::from_x_y_ranges(a..=b, bar.bottom() - 2.0..=bar.bottom());
                    ui.painter().rect_filled(line, Rounding::ZERO, accent().gamma_multiply(alpha));
                }

                // Account, on the right.
                let name = ui.painter().layout_no_wrap(label.clone(), FontId::proportional(14.0), TEXT);
                let rect = Rect::from_min_max(
                    egui::pos2(bar.right() - name.size().x - 76.0, cy - 22.0),
                    egui::pos2(bar.right() - 16.0, cy + 22.0),
                );
                let account = ui
                    .interact(rect, id.with("account"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if account.hovered() || current == Page::Account {
                    ui.painter().rect_filled(rect, Rounding::ZERO, Color32::from_white_alpha(20));
                }
                let avatar = Rect::from_center_size(egui::pos2(rect.left() + 22.0, cy), Vec2::splat(30.0));
                paint_head(ui, &head, avatar, &initial);
                ui.painter().galley(egui::pos2(avatar.right() + 10.0, cy - name.size().y / 2.0), name, TEXT);
                if account.clicked() {
                    go = Some(Page::Account);
                }
            });
        if let Some(page) = go {
            self.page = page;
        }
    }
}
