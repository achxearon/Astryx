use super::*;

/// Page, hover name, icon and vertical centre in design pixels.
macro_rules! tab {
    ($page:expr, $text:literal, $file:literal, $y:expr) => {
        ($page, $text, $file, include_bytes!(concat!("../../assets/ui/", $file, ".png")).as_slice(), $y)
    };
}

const TABS: [(Page, &str, &str, &[u8], f32); 5] = [
    tab!(Page::Home, "Home", "home", 132.0),
    tab!(Page::Skins, "Skins", "skins", 178.0),
    tab!(Page::Mods, "Browse", "browse", 223.5),
    tab!(Page::Patch, "Patch notes", "patch_notes", 269.0),
    tab!(Page::Settings, "Settings", "settings", 314.5),
];
/// Help sits at the foot of the bar, this far above the bottom edge.
const HELP_UP: f32 = 30.0;

impl NebulaApp {
    // ----- side bar ----------------------------------------------------

    /// The black bar down the left edge: logo (opens the account page) and page icons.
    pub(crate) fn side_bar(&mut self, ctx: &egui::Context) {
        self.update_head(ctx);
        let s = design_scale(ctx);
        let screen = ctx.screen_rect();
        let current = match self.page {
            Page::Instance | Page::New => Page::Home,
            other => other,
        };
        let help = tab!(Page::Help, "Help", "help", 0.0);
        let help = (help.0, help.1, help.2, help.3, screen.height() / s - HELP_UP);
        let mut go = None;
        egui::SidePanel::left("sidebar")
            .exact_width(44.0 * s)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(Color32::BLACK))
            .show(ctx, |ui| {
                let id = egui::Id::new("sidebar");
                // One highlight that slides to the open page.
                let target = TABS
                    .into_iter()
                    .chain([help])
                    .find(|tab| tab.0 == current)
                    .map(|tab| ((tab.4 - 17.0) * s, (tab.4 + 17.0) * s));
                if let Some((a, b, alpha)) = motion::glide(ui.ctx(), id.with("pill"), target) {
                    let x = screen.left() + 4.5 * s..=screen.left() + 39.5 * s;
                    let pill = Rect::from_x_y_ranges(x, screen.top() + a..=screen.top() + b);
                    let fill = Color32::from_rgb(33, 33, 33).gamma_multiply(alpha);
                    ui.painter().rect_filled(pill, Rounding::same(6.0 * s), fill);
                }
                for (page, text, name, png, y) in TABS.into_iter().chain([help]) {
                    let centre = screen.min + Vec2::new(22.0, y) * s;
                    let rect = Rect::from_center_size(centre, Vec2::new(35.0, 34.0) * s);
                    let response = ui
                        .interact(rect, id.with(text), Sense::click())
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(text);
                    let hover = motion::hover_t(ui.ctx(), response.id, response.hovered());
                    if current != page && hover > 0.0 {
                        let fill = Color32::from_white_alpha((14.0 * hover) as u8);
                        ui.painter().rect_filled(rect, Rounding::same(6.0 * s), fill);
                    }
                    let tex = ui_texture(ui.ctx(), name, png);
                    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                    ui.painter().image(tex.id(), Rect::from_center_size(centre, Vec2::splat((26.0 + 2.0 * hover) * s)), uv, Color32::WHITE);
                    if response.clicked() {
                        go = Some(page);
                    }
                }
            });

        // The logo sits on a rounded tab that reaches past the bar.
        let tab = Rect::from_min_size(screen.min, Vec2::new(64.0, 54.0) * s);
        egui::Area::new(egui::Id::new("logo-tab"))
            .order(egui::Order::Middle)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let response = ui
                    .allocate_rect(tab, Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text("Account");
                let hover = motion::hover_t(ui.ctx(), response.id, response.hovered());
                let round = Rounding { nw: 0.0, ne: 0.0, sw: 0.0, se: 22.0 * s };
                ui.painter().rect_filled(tab, round, Color32::BLACK);
                let tex = ui_texture(ui.ctx(), "logo", include_bytes!("../../assets/ui/logo.png"));
                let logo = Rect::from_center_size(screen.min + Vec2::new(31.0, 27.0) * s, Vec2::splat((62.0 + 4.0 * hover) * s));
                let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
                ui.painter().image(tex.id(), logo, uv, Color32::WHITE);
                if response.clicked() {
                    go = Some(Page::Account);
                }
            });
        if let Some(page) = go {
            self.page = page;
        }
    }
}
