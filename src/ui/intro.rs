use super::*;
use super::blackhole;

const DURATION: f32 = 1.0;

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
        let out = (1.0 - (t - (DURATION - 0.30)) / 0.30).clamp(0.0, 1.0);

        egui::CentralPanel::default()
            .frame(egui::Frame::none().fill(Color32::TRANSPARENT))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let painter = ui.painter();
                let px = 6.0;
                let size = px * LOGO as f32;
                let origin = egui::pos2(
                    rect.center().x - size / 2.0,
                    rect.center().y - size / 2.0 - 28.0,
                );
                for (i, color) in blackhole::logo().pixels.iter().enumerate() {
                    let (x, y) = (i % LOGO, i / LOGO);
                    let delay = (x + y) as f32 / (2 * LOGO) as f32 * 0.35;
                    let alpha = ((t - 0.10 - delay) / 0.20).clamp(0.0, 1.0) * out;
                    if color.a() == 0 || alpha <= 0.0 {
                        continue;
                    }
                    let min = origin + Vec2::new(x as f32 * px, y as f32 * px);
                    painter.rect_filled(
                        Rect::from_min_size(min, Vec2::splat(px)),
                        Rounding::ZERO,
                        color.gamma_multiply(alpha),
                    );
                }
            });
    }
}
