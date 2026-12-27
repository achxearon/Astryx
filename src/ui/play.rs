//! The main menu: the selected installation's art behind the whole window, its
//! title and Launch button, and a row of installation cards along the bottom.

use super::*;

const CARD_W: f32 = 240.0;
const CARD_H: f32 = 135.0;
/// Delay between the lines of the title entrance.
const HERO_STEP: f64 = 0.07;
/// Text on top of an accent-colored fill.
const ON_ACCENT: Color32 = Color32::from_rgb(18, 12, 32);
const GREEN: Color32 = Color32::from_rgb(104, 217, 150);

fn selected_id() -> egui::Id {
    egui::Id::new("play-selected")
}

fn loader_label(inst: &instance::InstanceSummary) -> String {
    if inst.loader.is_empty() {
        "Vanilla".to_string()
    } else {
        inst.loader.clone()
    }
}

/// How far the Home art is magnified to leave room for the parallax drift.
const PARALLAX_ZOOM: f32 = 1.06;

/// `color` scaled up to a bright shade of the same hue.
fn vivid(color: Color32) -> Color32 {
    let k = 235.0 / f32::from(color.r().max(color.g()).max(color.b()).max(1));
    let up = |c: u8| (f32::from(c) * k.max(1.0)).min(255.0) as u8;
    Color32::from_rgb(up(color.r()), up(color.g()), up(color.b()))
}

/// A two-colour gradient over `rect`, top to bottom or left to right.
fn gradient(rect: Rect, from: Color32, to: Color32, vertical: bool) -> egui::Mesh {
    let mut mesh = egui::Mesh::default();
    let (tr, bl) = if vertical { (from, to) } else { (to, from) };
    mesh.colored_vertex(rect.left_top(), from);
    mesh.colored_vertex(rect.right_top(), tr);
    mesh.colored_vertex(rect.right_bottom(), to);
    mesh.colored_vertex(rect.left_bottom(), bl);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(0, 2, 3);
    mesh
}

/// A darkening that is clear in the middle and deepens towards the corners.
fn vignette(rect: Rect) -> egui::Mesh {
    const COLS: u32 = 24;
    const ROWS: u32 = 16;
    let mut mesh = egui::Mesh::default();
    for row in 0..=ROWS {
        for col in 0..=COLS {
            let (u, v) = (col as f32 / COLS as f32, row as f32 / ROWS as f32);
            let dist = Vec2::new(u * 2.0 - 1.0, v * 2.0 - 1.0).length() / std::f32::consts::SQRT_2;
            let t = ((dist - 0.3) / 0.7).clamp(0.0, 1.0);
            let pos = rect.min + Vec2::new(u * rect.width(), v * rect.height());
            mesh.colored_vertex(pos, Color32::from_black_alpha((t * t * (3.0 - 2.0 * t) * 155.0) as u8));
        }
    }
    for row in 0..ROWS {
        for col in 0..COLS {
            let a = row * (COLS + 1) + col;
            let b = a + COLS + 1;
            mesh.add_triangle(a, a + 1, b + 1);
            mesh.add_triangle(a, b + 1, b);
        }
    }
    mesh
}

impl NebulaApp {
    // ----- Play --------------------------------------------------------

    pub(crate) fn last_played_instance(&self) -> Option<instance::InstanceSummary> {
        self.instances
            .iter()
            .find(|inst| inst.dir == self.config.last_played)
            .or_else(|| self.instances.first())
            .cloned()
    }

    /// The installation the Play tab shows: the one picked here, else the last played.
    pub(crate) fn selected_instance(&self, ctx: &egui::Context) -> Option<instance::InstanceSummary> {
        let dir: Option<String> = ctx.data(|d| d.get_temp(selected_id()));
        dir.and_then(|dir| self.instances.iter().find(|i| i.dir == dir).cloned())
            .or_else(|| self.last_played_instance())
    }

    /// Art of the selected (by default last used) installation behind the window.
    /// Must run before the panels so that they draw on top of it.
    pub(crate) fn paint_home_art(&mut self, ctx: &egui::Context) {
        let Some(inst) = self.selected_instance(ctx) else { return };
        self.art.request(&inst.mc_version, ctx);
        let Some(tex) = self.art.get(&inst.mc_version) else { return };
        let screen = ctx.screen_rect();
        let (size, aspect) = (tex.size_vec2(), screen.width() / screen.height().max(1.0));
        let tex_aspect = size.x / size.y;
        let view = if aspect > tex_aspect { Vec2::new(1.0, tex_aspect / aspect) } else { Vec2::new(aspect / tex_aspect, 1.0) };
        // Parallax: zoomed in a little so the picture can drift against the pointer.
        let view = view / PARALLAX_ZOOM;
        let margin = view * (PARALLAX_ZOOM - 1.0) * 0.5;
        let target = ctx.input(|i| i.pointer.hover_pos()).map_or(Vec2::ZERO, |p| {
            let d = (p - screen.center()) / (screen.size() * 0.5).max(Vec2::splat(1.0));
            d.clamp(Vec2::splat(-1.0), Vec2::splat(1.0))
        });
        let id = egui::Id::new("home-parallax");
        let dt = ctx.input(|i| i.stable_dt).min(0.1);
        let mut drift: Vec2 = ctx.data(|d| d.get_temp(id)).unwrap_or(Vec2::ZERO);
        drift += (target - drift) * (1.0 - (-6.0 * dt).exp());
        if (target - drift).length() > 0.002 {
            ctx.request_repaint();
        }
        ctx.data_mut(|d| d.insert_temp(id, drift));
        let offset = Vec2::new(drift.x * margin.x, drift.y * margin.y);
        let uv = Rect::from_center_size(egui::pos2(0.5, 0.5) + offset, view);
        // A new picture fades in.
        let fade = ctx.animate_bool_with_time(egui::Id::new(("home-art", &inst.mc_version)), true, 0.4);
        let painter = ctx.layer_painter(egui::LayerId::background());
        painter.image(tex.id(), screen, uv, Color32::from_white_alpha((fade * 255.0) as u8));
        painter.rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(60));
        painter.add(egui::Shape::mesh(vignette(screen)));
        // Darker towards the bottom, where the cards sit.
        let mut shade = egui::Mesh::default();
        let mid = screen.center().y;
        shade.colored_vertex(egui::pos2(screen.left(), mid), Color32::TRANSPARENT);
        shade.colored_vertex(egui::pos2(screen.right(), mid), Color32::TRANSPARENT);
        shade.colored_vertex(screen.right_bottom(), Color32::from_black_alpha(190));
        shade.colored_vertex(screen.left_bottom(), Color32::from_black_alpha(190));
        shade.add_triangle(0, 1, 2);
        shade.add_triangle(0, 2, 3);
        painter.add(egui::Shape::mesh(shade));
        // Darker on the left, behind the title and the Launch button.
        let mut side = screen;
        side.set_width(screen.width() * 0.45);
        painter.add(egui::Shape::mesh(gradient(side, Color32::from_black_alpha(140), Color32::TRANSPARENT, false)));
        // Other screens are text-heavy, so the art sits further back there.
        if self.page != Page::Home {
            painter.rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(100));
        }
    }

    pub(crate) fn home_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let selected = self.selected_instance(ctx);
        let key = selected.as_ref().map(|i| i.dir.clone()).unwrap_or_default();
        let busy = self.is_any_launch_active();
        let (mut play, mut go_new, mut go_import) = (None, false, false);
        // Space left for the title block above the card row.
        // Short windows get smaller cards so the row does not cover the title.
        let card_h = (ui.available_height() - 270.0).clamp(72.0, CARD_H);
        let row_h = card_h + 70.0;
        let top_h = (ui.available_height() - row_h - 24.0).max(200.0);
        ui.add_space((top_h - 190.0).max(0.0) * 0.6);

        let entrance = motion::begin(ui, "hero", &key, &format!("{key}:title"), 1, HERO_STEP);
        let title = selected.as_ref().map_or("Welcome to Astryx", |i| i.name.as_str());
        ui.add(egui::Label::new(RichText::new(title).size(52.0).strong().color(TEXT)).truncate());
        let sub = match &selected {
            Some(i) => format!("{} · {} · {} mods", loader_label(i), i.mc_version, mod_count(&i.dir)),
            None => "Create an installation to start playing.".to_string(),
        };
        ui.label(RichText::new(sub).size(15.0).color(Color32::from_white_alpha(220)));
        ui.add_space(14.0);
        ui.horizontal(|ui| match &selected {
            Some(inst) => {
                let button = egui::Button::new(RichText::new("▶  LAUNCH").size(17.0).strong().color(Color32::WHITE))
                    .fill(vivid(accent()))
                    .rounding(Rounding::ZERO)
                    .min_size(Vec2::new(190.0, 52.0));
                if ui.add_enabled(!busy, button).clicked() {
                    play = Some(inst.dir.clone());
                }
                ui.add_space(10.0);
                if busy {
                    ui.label(RichText::new("Launching…").color(TEXT));
                } else if let Some(started) = playtime::running_instance(&inst.dir) {
                    ui.label(RichText::new(format!("Running · {}", playtime::since_label(started))).color(GREEN));
                }
            }
            None => {
                go_new = ui.add(primary_button("New instance").min_size(Vec2::new(0.0, 40.0))).clicked();
                go_import = ui.add(ghost_button("Import modpack").min_size(Vec2::new(0.0, 40.0))).clicked();
            }
        });
        motion::end(ui, entrance);

        if !self.instances.is_empty() {
            // Pinned to the bottom edge, so the page never grows past the window.
            let mut area = ui.max_rect();
            area.min.y = area.bottom() - row_h;
            let dir = selected.as_ref().map(|i| i.dir.clone());
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(area), |ui| self.instance_row(ui, ctx, dir, card_h));
        }
        if let Some(dir) = play {
            self.start_instance(dir, ctx.clone());
        }
        if go_new {
            self.page = Page::New;
        }
        if go_import {
            self.import_open = true;
        }
    }

    /// Installation cards in one sideways-scrolling row, the last used first.
    fn instance_row(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, selected: Option<String>, card_h: f32) {
        let (mut go_new, mut go_import) = (false, false);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Installations").size(15.0).color(TEXT));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                go_new = ui.add(primary_button("New instance")).clicked();
                go_import = ui.add(ghost_button("Import modpack")).clicked();
            });
        });
        ui.add_space(8.0);
        let mut instances = self.instances.clone();
        instances.sort_by_key(|i| i.dir != self.config.last_played);
        let card_w = CARD_W * card_h / CARD_H;
        let mut pick = None;
        let mut any_running = false;
        let pulse = ((ctx.input(|i| i.time) * 4.0).sin() * 0.5 + 0.5) as f32;
        egui::ScrollArea::horizontal().id_salt("instance-row").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                for (n, inst) in instances.iter().enumerate() {
                    let (alpha, dy) = motion::enter(ctx, "play", "play", &inst.dir, n + 2);
                    let (slot, _) = ui.allocate_exact_size(Vec2::new(card_w, card_h + motion::LIFT), Sense::hover());
                    let base = Rect::from_min_size(slot.min + Vec2::new(0.0, motion::LIFT + dy), Vec2::new(card_w, card_h));
                let base_opacity = ui.opacity();
                ui.set_opacity(base_opacity * alpha);
                let card = ui
                    .interact(base, ui.id().with(("explore", &inst.dir)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let is_selected = selected.as_deref() == Some(inst.dir.as_str());
                let hover = motion::hover_t(ctx, card.id, card.hovered());
                let sel_t = ctx.animate_bool_with_time_and_easing(card.id.with("sel"), is_selected, 0.22, egui::emath::easing::cubic_out);
                // The card rises, its picture swells and an accent line draws itself.
                let rect = base.translate(Vec2::new(0.0, -motion::LIFT * hover));
                let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                painter.rect_filled(rect, Rounding::ZERO, CARD);
                self.art.request(&inst.mc_version, ctx);
                if let Some(tex) = self.art.get(&inst.mc_version) {
                    crate::art::paint_cover_with(ui, tex, rect, 1.0 + 0.08 * hover, Vec2::ZERO, 1.0);
                }
                painter.rect_filled(rect, Rounding::ZERO, Color32::from_black_alpha((150.0 - 110.0 * sel_t.max(hover)) as u8));
                // Keeps the name readable on the brighter picture.
                let mut foot = rect;
                foot.min.y = rect.bottom() - rect.height() * 0.55;
                painter.add(egui::Shape::mesh(gradient(foot, Color32::TRANSPARENT, Color32::from_black_alpha(170), true)));
                let border = lerp_color(lerp_color(BORDER, BORDER_HI, hover), accent(), sel_t);
                let width = 1.0 + sel_t;
                painter.rect_stroke(rect.shrink(width / 2.0), Rounding::ZERO, Stroke::new(width, border));
                let line_t = sel_t.max(hover * 0.85);
                if line_t > 0.01 {
                    let line = Rect::from_min_size(egui::pos2(rect.left(), rect.bottom() - 2.0), Vec2::new(rect.width() * line_t, 2.0));
                    painter.rect_filled(line, Rounding::ZERO, accent());
                }
                let nudge = 3.0 * hover;
                let text_clip = painter.with_clip_rect(Rect::from_min_max(
                    egui::pos2(rect.left() + 14.0, rect.top()),
                    egui::pos2(rect.right() - 14.0, rect.bottom()),
                ));
                text_clip.text(
                    egui::pos2(rect.left() + 14.0 + nudge, rect.bottom() - 36.0),
                    Align2::LEFT_CENTER,
                    &inst.name,
                    FontId::proportional(14.5),
                    TEXT,
                );
                text_clip.text(
                    egui::pos2(rect.left() + 14.0 + nudge, rect.bottom() - 17.0),
                    Align2::LEFT_CENTER,
                    format!("{}  /  {}", loader_label(inst).to_uppercase(), inst.mc_version.to_uppercase()),
                    FontId::monospace(10.5),
                    Color32::from_white_alpha(185),
                );
                if playtime::running_instance(&inst.dir).is_some() {
                    any_running = true;
                    let live = GREEN.gamma_multiply(0.55 + 0.45 * pulse);
                    painter.rect_filled(Rect::from_center_size(egui::pos2(rect.left() + 17.0, rect.top() + 16.0), Vec2::splat(6.0)), Rounding::ZERO, live);
                    painter.text(egui::pos2(rect.left() + 28.0, rect.top() + 16.0), Align2::LEFT_CENTER, "RUNNING", FontId::monospace(10.0), GREEN);
                }
                if sel_t > 0.01 {
                    // The tick pops in with a small overshoot.
                    let pop = motion::back_out(sel_t);
                    let tick = Rect::from_center_size(egui::pos2(rect.right() - 19.0, rect.top() + 19.0), Vec2::splat(22.0 * pop));
                    painter.rect_filled(tick, Rounding::ZERO, accent());
                    let (m, k) = (tick.center(), pop);
                    let stroke = Stroke::new(1.8_f32, ON_ACCENT);
                    painter.line_segment([m + Vec2::new(-5.0, 0.0) * k, m + Vec2::new(-1.5, 3.5) * k], stroke);
                    painter.line_segment([m + Vec2::new(-1.5, 3.5) * k, m + Vec2::new(5.0, -3.5) * k], stroke);
                }
                ui.set_opacity(base_opacity);
                    if card.clicked() {
                        pick = Some(inst.dir.clone());
                    }
                }
            });
        });
        if any_running {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if let Some(dir) = pick {
            ctx.data_mut(|d| d.insert_temp(selected_id(), dir.clone()));
            self.open_detail(dir);
        }
        if go_new {
            self.page = Page::New;
        }
        if go_import {
            self.import_open = true;
        }
    }
}
