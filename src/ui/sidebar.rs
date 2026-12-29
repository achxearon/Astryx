use super::*;

const WIDTH: f32 = 48.0;
const TABS: [(&str, Page); 6] = [
    ("Home", Page::Home),
    ("Skins", Page::Skins),
    ("Browse", Page::Mods),
    ("Patch notes", Page::Patch),
    ("Settings", Page::Settings),
    ("Help", Page::Help),
];

/// Line icon for a page, centred on `c` in an 18 px box.
fn icon(painter: &egui::Painter, page: Page, c: egui::Pos2, color: Color32) {
    let p = |x: f32, y: f32| c + Vec2::new(x, y);
    let s = Stroke::new(2.0_f32, color);
    let line = |pts: &[(f32, f32)]| {
        painter.add(egui::Shape::line(pts.iter().map(|&(x, y)| p(x, y)).collect(), s));
    };
    match page {
        Page::Home => {
            line(&[(-9.0, -1.0), (0.0, -8.0), (9.0, -1.0)]);
            line(&[(-6.0, -2.0), (-6.0, 8.0), (6.0, 8.0), (6.0, -2.0)]);
        }
        Page::Skins => line(&[
            (-4.0, -7.0), (-9.0, -4.0), (-7.0, 1.0), (-4.0, 0.0), (-4.0, 8.0), (4.0, 8.0), (4.0, 0.0),
            (7.0, 1.0), (9.0, -4.0), (4.0, -7.0), (0.0, -4.0), (-4.0, -7.0),
        ]),
        Page::Mods => {
            painter.circle_stroke(p(-2.0, -2.0), 6.0, s);
            line(&[(2.5, 2.5), (8.0, 8.0)]);
        }
        Page::Patch => {
            line(&[(-6.0, -8.0), (6.0, -8.0), (6.0, 8.0), (-6.0, 8.0), (-6.0, -8.0)]);
            for y in [-3.5, 0.0, 3.5] {
                line(&[(-2.5, y), (2.5, y)]);
            }
        }
        Page::Settings => {
            painter.circle_stroke(c, 5.0, Stroke::new(3.0_f32, color));
            for k in 0..8 {
                let dir = Vec2::angled(k as f32 * std::f32::consts::TAU / 8.0);
                painter.line_segment([c + dir * 6.0, c + dir * 9.0], Stroke::new(3.0_f32, color));
            }
        }
        _ => {
            painter.text(c, Align2::CENTER_CENTER, "?", FontId::proportional(18.0), color);
        }
    }
}

impl NebulaApp {
    // ----- side bar ----------------------------------------------------

    /// Logo, page icons and the account, down the left edge of the window.
    pub(crate) fn side_bar(&mut self, ctx: &egui::Context) {
        self.update_head(ctx);
        let head = self.head.clone();
        let initial = self
            .session
            .as_ref()
            .and_then(|s| s.name.chars().next())
            .map_or_else(|| "?".to_string(), |c| c.to_uppercase().to_string());
        let current = match self.page {
            Page::Instance | Page::New => Page::Home,
            other => other,
        };
        let mut go = None;
        egui::SidePanel::left("sidebar")
            .exact_width(WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(Color32::BLACK))
            .show(ctx, |ui| {
                let bar = ui.max_rect();
                let id = egui::Id::new("sidebar");
                let cx = bar.center().x;
                brand_icon(ui, Rect::from_center_size(egui::pos2(cx, bar.top() + 30.0), Vec2::splat(40.0)));
                let mut y = bar.top() + 78.0;
                for (text, page) in TABS {
                    let rect = Rect::from_center_size(egui::pos2(cx, y), Vec2::splat(32.0));
                    let response = ui
                        .interact(rect, id.with(text), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(text);
                    let on = current == page;
                    if on {
                        ui.painter().rect_filled(rect, Rounding::same(7.0), Color32::WHITE);
                    } else if response.hovered() {
                        ui.painter().rect_filled(rect, Rounding::same(7.0), Color32::from_white_alpha(30));
                    }
                    icon(ui.painter(), page, rect.center(), if on { Color32::BLACK } else { Color32::WHITE });
                    if response.clicked() {
                        go = Some(page);
                    }
                    y += 44.0;
                }
                let rect = Rect::from_center_size(egui::pos2(cx, bar.bottom() - 26.0), Vec2::splat(36.0));
                let account = ui
                    .interact(rect, id.with("account"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Account");
                if account.hovered() || current == Page::Account {
                    ui.painter().rect_filled(rect, Rounding::same(7.0), Color32::from_white_alpha(40));
                }
                paint_head(ui, &head, rect.shrink(5.0), &initial);
                if account.clicked() {
                    go = Some(Page::Account);
                }
            });
        if let Some(page) = go {
            self.page = page;
        }
    }
}
