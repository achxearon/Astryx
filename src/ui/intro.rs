use super::*;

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
                // The logo fades in while growing to its full size.
                let grow = egui::emath::easing::cubic_out(((t - 0.10) / 0.45).clamp(0.0, 1.0));
                let tex = ui_texture(ui.ctx(), "logo", include_bytes!("../../assets/ui/logo.png"));
                let centre = rect.center() - Vec2::new(0.0, 28.0);
                let logo = Rect::from_center_size(centre, Vec2::splat(180.0 + 22.0 * grow));
                let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                painter.image(tex.id(), logo, uv, Color32::WHITE.gamma_multiply(grow * out));
            });
    }
}
