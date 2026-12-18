use super::*;

const COLLAPSED: f32 = 56.0;
const EXPANDED: f32 = 204.0;
const HEIGHT: f32 = 236.0;
const BRAND_HEIGHT: f32 = 44.0;
const MARGIN: f32 = 12.0;

/// Small line icons for the collapsed island.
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

        // Brand sits in the top-left corner, outside the floating island.
        egui::TopBottomPanel::top("brand")
            .exact_height(BRAND_HEIGHT)
            .show_separator_line(false)
            .frame(egui::Frame::none())
            .show(ctx, |ui| {
                let bar = ui.max_rect();
                let cy = bar.center().y + 4.0;
                let icon = Rect::from_center_size(
                    egui::pos2(bar.left() + MARGIN + 14.0, cy),
                    Vec2::splat(32.0),
                );
                brand_icon(ui, icon);
                ui.painter().text(
                    egui::pos2(icon.right() + 6.0, cy),
                    Align2::LEFT_CENTER,
                    "Astryx",
                    FontId::new(18.0, egui::FontFamily::Name("nebula_retro".into())),
                    accent(),
                );
            });

        // Reserve only the collapsed width, so expanding never reflows the page.
        egui::SidePanel::left("sidebar")
            .exact_width(COLLAPSED + MARGIN)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::none())
            .show(ctx, |_| {});

        let id = egui::Id::new("island");
        let last: Option<Rect> = ctx.data(|d| d.get_temp(id));
        let hovered = ctx.is_context_menu_open()
            || ctx
                .pointer_hover_pos()
                .is_some_and(|p| last.is_some_and(|r| r.contains(p)));
        let t = ctx.animate_bool_with_time_and_easing(
            id,
            hovered,
            0.22,
            egui::emath::easing::cubic_out,
        );
        let width = egui::lerp(COLLAPSED..=EXPANDED, t);
        let fade = |c: Color32| c.gamma_multiply(t);

        let enter = motion::rise(ctx, "island");
        egui::Area::new(id)
            .anchor(Align2::LEFT_CENTER, Vec2::new(MARGIN - (1.0 - enter) * 28.0, 0.0))
            .show(ctx, |ui| {
                ui.set_opacity(enter);
                let (island, _) =
                    ui.allocate_exact_size(Vec2::new(width, HEIGHT), Sense::hover());
                ui.ctx().data_mut(|d| d.insert_temp(id, island));
                ui.set_clip_rect(island.expand(30.0));
                ui.painter().add(
                    egui::epaint::Shadow {
                        offset: Vec2::new(0.0, 8.0),
                        blur: 24.0,
                        spread: 0.0,
                        color: Color32::from_black_alpha(120),
                    }
                    .as_shape(island, Rounding::ZERO),
                );
                ui.painter().rect_filled(island, Rounding::ZERO, PANEL);
                ui.painter()
                    .rect_stroke(island, Rounding::ZERO, Stroke::new(1.0_f32, BORDER));
                ui.set_clip_rect(island);

                let row = |top: f32, height: f32| {
                    Rect::from_min_size(
                        egui::pos2(island.left() + 6.0, island.top() + top),
                        Vec2::new(width - 12.0, height),
                    )
                };
                let icon_x = island.left() + COLLAPSED / 2.0;
                let text_x = island.left() + COLLAPSED;

                let items = [
                    (Page::Home, "Home"),
                    (Page::Mods, "Browse mods"),
                    (Page::Account, "Accounts"),
                    (Page::Settings, "Settings"),
                ];
                let rows: Vec<Rect> = (0..items.len())
                    .map(|i| row(10.0 + i as f32 * 40.0, 36.0))
                    .collect();
                let responses: Vec<egui::Response> = items
                    .iter()
                    .zip(&rows)
                    .map(|((_, text), rect)| {
                        ui.interact(*rect, id.with(*text), Sense::click())
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                    })
                    .collect();
                let selected_idx = items.iter().position(|(target, _)| {
                    self.page == *target || (*target == Page::Home && self.page == Page::Instance)
                });
                let hover_idx = responses.iter().position(|r| r.hovered());

                // One hover pill and one selection pill glide between rows.
                let span = |i: usize| (10.0 + i as f32 * 40.0, 10.0 + i as f32 * 40.0 + 36.0);
                let x_range = rows[0].x_range();
                let span_rect = |a: f32, b: f32| {
                    Rect::from_x_y_ranges(x_range, island.top() + a..=island.top() + b)
                };
                if let Some((a, b, alpha)) = motion::glide(ctx, id.with("hover-pill"), hover_idx.map(span)) {
                    ui.painter().rect_filled(
                        span_rect(a, b),
                        Rounding::same(motion::INDICATOR_RADIUS),
                        CARD.gamma_multiply(alpha),
                    );
                }
                if let Some((a, b, alpha)) = motion::glide(ctx, id.with("sel-pill"), selected_idx.map(span)) {
                    let rect = span_rect(a, b);
                    ui.painter().rect_filled(
                        rect,
                        Rounding::same(motion::INDICATOR_RADIUS),
                        CARD_HI.gamma_multiply(alpha),
                    );
                    let bar = Rect::from_min_size(rect.left_top(), Vec2::new(2.0, rect.height()));
                    ui.painter()
                        .rect_filled(bar, Rounding::ZERO, accent().gamma_multiply(alpha));
                }

                for (i, (target, text)) in items.into_iter().enumerate() {
                    let rect = rows[i];
                    let sel_t = ctx.animate_bool_with_time(id.with(("sel", text)), selected_idx == Some(i), 0.16);
                    let hov_t = ctx.animate_bool_with_time(id.with(("hov", text)), responses[i].hovered(), 0.12);
                    let color = lerp_color(MUTED, TEXT, sel_t.max(hov_t * 0.6));
                    nav_icon(ui.painter(), target, egui::pos2(icon_x, rect.center().y), color);
                    ui.painter().text(
                        egui::pos2(text_x, rect.center().y),
                        Align2::LEFT_CENTER,
                        text,
                        FontId::proportional(14.0),
                        fade(color),
                    );
                    if responses[i].clicked() {
                        self.page = target;
                    }
                }

                let divider = island.top() + 176.0;
                ui.painter().hline(
                    island.x_range().shrink(10.0),
                    divider,
                    Stroke::new(1.0_f32, BORDER),
                );

                let rect = row(184.0, 44.0);
                let account = ui
                    .interact(rect, id.with("account"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let acc_t = ctx.animate_bool_with_time(id.with("acc-hov"), account.hovered(), 0.12);
                if acc_t > 0.0 {
                    ui.painter().rect_filled(rect, Rounding::ZERO, CARD.gamma_multiply(acc_t));
                }
                paint_head(
                    ui,
                    &head,
                    Rect::from_center_size(egui::pos2(icon_x, rect.center().y), Vec2::splat(28.0)),
                    &initial,
                );
                ui.painter().text(
                    egui::pos2(text_x, rect.center().y),
                    Align2::LEFT_CENTER,
                    &label,
                    FontId::proportional(14.0),
                    fade(MUTED),
                );
                if account.clicked() {
                    self.page = Page::Account;
                }
            });
    }
}
