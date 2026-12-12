use super::*;

const DURATION: f32 = 2.0;

impl NebulaApp {
    // ----- Intro splash ------------------------------------------------

    pub(crate) fn intro_ui(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let start = *self.intro_start.get_or_insert(now);
        let t = (now - start) as f32;
        let skip = ctx.input(|i| {
            i.events.iter().any(|e| {
                matches!(
                    e,
                    egui::Event::Key { pressed: true, .. }
                        | egui::Event::PointerButton { pressed: true, .. }
                )
            })
        });
        ctx.request_repaint();
        if t >= DURATION || skip {
            self.intro = false;
            return;
        }
        let out = (1.0 - (t - (DURATION - 0.35)) / 0.35).clamp(0.0, 1.0);

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::TRANSPARENT))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let painter = ui.painter();
                let px = 16.0;
                let size = px * 10.0;
                let origin = egui::pos2(
                    rect.center().x - size / 2.0,
                    rect.center().y - size / 2.0 - 28.0,
                );
                for (y, row) in ICON_GRID.iter().enumerate() {
                    for (x, ch) in row.bytes().enumerate() {
                        let Some(color) = icon_color(ch) else { continue };
                        let delay = (x + y) as f32 / 18.0 * 0.55;
                        let alpha = ((t - 0.15 - delay) / 0.25).clamp(0.0, 1.0) * out;
                        if alpha <= 0.0 {
                            continue;
                        }
                        let min = origin + Vec2::new(x as f32 * px, y as f32 * px);
                        painter.rect_filled(
                            Rect::from_min_size(min, Vec2::splat(px)),
                            Rounding::ZERO,
                            color.gamma_multiply(alpha),
                        );
                    }
                }
                let text_alpha = ((t - 0.8) / 0.4).clamp(0.0, 1.0) * out;
                painter.text(
                    egui::pos2(rect.center().x, origin.y + size + 40.0),
                    Align2::CENTER_CENTER,
                    "Nebula",
                    FontId::new(26.0, egui::FontFamily::Name("nebula_retro".into())),
                    accent().gamma_multiply(text_alpha),
                );
            });
    }
}
