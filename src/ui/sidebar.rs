use super::*;

const WIDTH: f32 = 224.0;
const ROW: f32 = 40.0;
const PITCH: f32 = 44.0;
const SIDE: f32 = 10.0;
const ACCOUNT_H: f32 = 56.0;

/// The sidebar entry a page belongs to: the Home tabs all live under Home.
pub(super) fn nav_of(page: Page) -> Page {
    match page {
        Page::Instance | Page::New | Page::Skins | Page::Patch => Page::Home,
        other => other,
    }
}

/// Small line icons for the sidebar rows.
fn nav_icon(painter: &egui::Painter, page: Page, c: egui::Pos2, color: Color32) {
    let stroke = Stroke::new(1.6_f32, color);
    let at = |x: f32, y: f32| c + Vec2::new(x, y);
    let line = |a: egui::Pos2, b: egui::Pos2| {
        painter.line_segment([a, b], stroke);
    };
    match page {
        Page::Home => {
            line(at(-8.0, -1.0), at(0.0, -8.0));
            line(at(0.0, -8.0), at(8.0, -1.0));
            line(at(-6.0, -2.0), at(-6.0, 7.0));
            line(at(6.0, -2.0), at(6.0, 7.0));
            line(at(-6.0, 7.0), at(6.0, 7.0));
        }
        Page::Mods => {
            for (x, y) in [(-4.0, -4.0), (4.0, -4.0), (-4.0, 4.0), (4.0, 4.0)] {
                let square = Rect::from_center_size(at(x, y), Vec2::splat(6.0));
                painter.rect_stroke(square, Rounding::ZERO, stroke);
            }
        }
        Page::Account => {
            let head = Rect::from_center_size(at(0.0, -4.0), Vec2::splat(7.0));
            painter.rect_stroke(head, Rounding::ZERO, stroke);
            line(at(-7.0, 8.0), at(-7.0, 2.0));
            line(at(-7.0, 2.0), at(7.0, 2.0));
            line(at(7.0, 2.0), at(7.0, 8.0));
        }
        Page::Help => {
            painter.rect_stroke(Rect::from_center_size(c, Vec2::splat(16.0)), Rounding::ZERO, stroke);
            painter.text(c, Align2::CENTER_CENTER, "?", FontId::proportional(12.0), color);
        }
        _ => {
            for (y, knob) in [(-5.0, 3.0), (0.0, -4.0), (5.0, 1.0)] {
                line(at(-8.0, y), at(8.0, y));
                painter.rect_filled(
                    Rect::from_center_size(at(knob, y), Vec2::splat(4.0)),
                    Rounding::ZERO,
                    color,
                );
            }
        }
    }
}

impl NebulaApp {
    // ----- sidebar -----------------------------------------------------

    pub(crate) fn sidebar(&mut self, ctx: &egui::Context) {
        self.update_head(ctx);
        let head = self.head.clone();
        let name = self.session.as_ref().map(|s| s.name.clone());
        let initial = name
            .as_ref()
            .and_then(|n| n.chars().next())
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".to_string());
        let label = name.clone().unwrap_or_else(|| "Sign in".to_string());
        let kind = match &self.session {
            Some(s) if s.offline => "Offline account",
            Some(_) => "Microsoft account",
            None => "Not signed in",
        };
        let selected_page = nav_of(self.page);
        let mut go = None;

        egui::SidePanel::left("sidebar")
            .exact_width(WIDTH)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(PANEL))
            .show(ctx, |ui| {
                let panel = ui.max_rect();
                let id = egui::Id::new("sidebar");
                ui.painter().vline(panel.right() - 0.5, panel.y_range(), Stroke::new(1.0_f32, BORDER));

                // Brand.
                let icon = Rect::from_center_size(egui::pos2(panel.left() + 32.0, panel.top() + 34.0), Vec2::splat(28.0));
                brand_icon(ui, icon);
                ui.painter().text(
                    egui::pos2(icon.right() + 10.0, icon.center().y + 1.0),
                    Align2::LEFT_CENTER,
                    "Astryx",
                    FontId::new(16.0, egui::FontFamily::Name("nebula_retro".into())),
                    accent(),
                );
                ui.painter().text(
                    egui::pos2(panel.left() + 20.0, panel.top() + 86.0),
                    Align2::LEFT_CENTER,
                    "LAUNCHER",
                    FontId::monospace(10.5),
                    MUTED,
                );

                // Rows: Home, Browse and Accounts on top; Settings and Help above the account.
                let first = panel.top() + 104.0;
                let account_top = panel.bottom() - 12.0 - ACCOUNT_H;
                let divider_y = account_top - 8.0;
                let help_top = divider_y - 8.0 - ROW;
                let settings_top = help_top - PITCH;
                let rows = [
                    (Page::Home, "Home", first),
                    (Page::Mods, "Browse", first + PITCH),
                    (Page::Account, "Accounts", first + 2.0 * PITCH),
                    (Page::Settings, "Settings", settings_top),
                    (Page::Help, "Help", help_top),
                ];
                let rect_of = |top: f32| {
                    Rect::from_min_size(
                        egui::pos2(panel.left() + SIDE, top),
                        Vec2::new(WIDTH - 2.0 * SIDE, ROW),
                    )
                };
                let responses: Vec<egui::Response> = rows
                    .iter()
                    .map(|(_, text, top)| {
                        ui.interact(rect_of(*top), id.with(*text), Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                    })
                    .collect();
                let selected_idx = rows.iter().position(|(page, _, _)| *page == selected_page);
                let hover_idx = responses.iter().position(|r| r.hovered());
                let span = |i: usize| (rows[i].2, rows[i].2 + ROW);
                let x_range = rect_of(0.0).x_range();

                // One hover pill and one selection pill glide between rows.
                if let Some((a, b, alpha)) = motion::glide(ctx, id.with("hover-pill"), hover_idx.map(span)) {
                    let rect = Rect::from_x_y_ranges(x_range, a..=b);
                    ui.painter().rect_filled(rect, Rounding::ZERO, CARD.gamma_multiply(alpha));
                }
                if let Some((a, b, alpha)) = motion::glide(ctx, id.with("sel-pill"), selected_idx.map(span)) {
                    let rect = Rect::from_x_y_ranges(x_range, a..=b);
                    let tint = accent();
                    let fill = Color32::from_rgba_unmultiplied(tint.r(), tint.g(), tint.b(), (30.0 * alpha) as u8);
                    ui.painter().rect_filled(rect, Rounding::ZERO, fill);
                    ui.painter().rect_stroke(rect, Rounding::ZERO, Stroke::new(1.0_f32, accent_dim().gamma_multiply(alpha)));
                }

                for (i, (target, text, top)) in rows.iter().enumerate() {
                    let rect = rect_of(*top);
                    let sel_t = ctx.animate_bool_with_time(id.with(("sel", *text)), selected_idx == Some(i), 0.16);
                    let hov_t = ctx.animate_bool_with_time(id.with(("hov", *text)), responses[i].hovered(), 0.12);
                    let color = lerp_color(MUTED, TEXT, sel_t.max(hov_t * 0.6));
                    nav_icon(ui.painter(), *target, egui::pos2(rect.left() + 22.0, rect.center().y), color);
                    ui.painter().text(
                        egui::pos2(rect.left() + 46.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        *text,
                        FontId::proportional(14.5),
                        color,
                    );
                    if responses[i].clicked() {
                        go = Some(*target);
                    }
                }

                ui.painter().hline(
                    panel.x_range().shrink(14.0),
                    divider_y,
                    Stroke::new(1.0_f32, BORDER),
                );

                // Account row.
                let rect = Rect::from_min_size(
                    egui::pos2(panel.left() + SIDE, account_top),
                    Vec2::new(WIDTH - 2.0 * SIDE, ACCOUNT_H),
                );
                let account = ui
                    .interact(rect, id.with("account"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let acc_t = ctx.animate_bool_with_time(id.with("acc-hov"), account.hovered(), 0.12);
                if acc_t > 0.0 {
                    ui.painter().rect_filled(rect, Rounding::ZERO, CARD.gamma_multiply(acc_t));
                }
                let avatar = Rect::from_center_size(
                    egui::pos2(rect.left() + 8.0 + 16.0, rect.center().y),
                    Vec2::splat(32.0),
                );
                paint_head(ui, &head, avatar, &initial);
                let text_x = avatar.right() + 10.0;
                let clip = Rect::from_min_max(
                    egui::pos2(text_x, rect.top()),
                    egui::pos2(rect.right() - 28.0, rect.bottom()),
                );
                let painter = ui.painter().with_clip_rect(clip);
                painter.text(
                    egui::pos2(text_x, rect.center().y - 8.0),
                    Align2::LEFT_CENTER,
                    &label,
                    FontId::proportional(14.0),
                    TEXT,
                );
                painter.text(
                    egui::pos2(text_x, rect.center().y + 9.0),
                    Align2::LEFT_CENTER,
                    kind,
                    FontId::proportional(11.5),
                    MUTED,
                );
                let c = egui::pos2(rect.right() - 16.0, rect.center().y);
                let stroke = Stroke::new(1.4_f32, MUTED);
                ui.painter().line_segment([c + Vec2::new(-4.0, -2.0), c + Vec2::new(0.0, 2.0)], stroke);
                ui.painter().line_segment([c + Vec2::new(0.0, 2.0), c + Vec2::new(4.0, -2.0)], stroke);
                if account.clicked() {
                    go = Some(Page::Account);
                }
            });
        if let Some(page) = go {
            self.page = page;
        }
    }
}
