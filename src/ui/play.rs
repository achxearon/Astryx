//! The main menu, laid out from the 1366x768 design: greeting at the top,
//! a Play button and a row of art cards along the bottom.

use super::*;
use chrono::Timelike;

const CARD_W: f32 = 220.0;
const CARD_H: f32 = 124.0;
/// Distance between the left edges of two cards.
const CARD_STEP: f32 = 229.0;
/// Cap height of the title font as a share of the font size.
const TITLE_CAP: f32 = 0.69;

fn selected_id() -> egui::Id {
    egui::Id::new("play-selected")
}

fn loader_label(inst: &instance::InstanceSummary) -> String {
    let mut chars = inst.loader.chars();
    chars.next().map_or_else(|| "Vanilla".to_string(), |c| c.to_uppercase().chain(chars).collect())
}

/// The greeting for an hour of the day (0-23).
fn greeting(hour: u32) -> &'static str {
    match hour {
        5..=11 => "GOOD MORNING",
        12..=17 => "GOOD AFTERNOON",
        _ => "GOOD EVENING",
    }
}

/// Draws a title line whose capitals are `cap` high with their top left at `pos`,
/// shrunk if needed to stay within `width`.
fn title(painter: &egui::Painter, text: &str, pos: egui::Pos2, cap: f32, width: f32) {
    let layout = |size: f32| {
        let font = FontId::new(size, egui::FontFamily::Name("title".into()));
        painter.layout_no_wrap(text.to_string(), font, Color32::WHITE)
    };
    let mut size = cap / TITLE_CAP;
    let mut galley = layout(size);
    if galley.size().x > width {
        size *= width / galley.size().x;
        galley = layout(size);
    }
    // Space between the top of the line and the top of its capitals.
    let top = galley.mesh_bounds.top();
    painter.galley(pos - Vec2::new(0.0, top), galley, Color32::WHITE);
}

/// Right-click actions, which the design has no buttons for.
fn actions(response: &egui::Response, dir: Option<&String>, manage: &mut Option<String>, new: &mut bool, import: &mut bool) {
    response.context_menu(|ui| {
        if let Some(dir) = dir {
            if ui.button("Manage").clicked() {
                *manage = Some(dir.clone());
                ui.close_menu();
            }
        }
        if ui.button("New instance").clicked() {
            *new = true;
            ui.close_menu();
        }
        if ui.button("Import modpack").clicked() {
            *import = true;
            ui.close_menu();
        }
    });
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

    /// Softened art of the selected installation behind the window.
    /// Must run before the panels so that they draw on top of it.
    pub(crate) fn paint_home_art(&mut self, ctx: &egui::Context) {
        let Some(inst) = self.selected_instance(ctx) else { return };
        self.art.request(&inst.mc_version, ctx);
        let Some(tex) = self.art.get_blurred(&inst.mc_version) else { return };
        let screen = ctx.screen_rect();
        let size = tex.size_vec2();
        let (aspect, tex_aspect) = (screen.width() / screen.height().max(1.0), size.x / size.y);
        let view = if aspect > tex_aspect { Vec2::new(1.0, tex_aspect / aspect) } else { Vec2::new(aspect / tex_aspect, 1.0) };
        let uv = Rect::from_center_size(egui::pos2(0.5, 0.5), view);
        // A new picture fades in.
        let fade = ctx.animate_bool_with_time(egui::Id::new(("home-art", &inst.mc_version)), true, 0.4);
        let painter = ctx.layer_painter(egui::LayerId::background());
        painter.image(tex.id(), screen, uv, Color32::from_white_alpha((fade * 255.0) as u8));
        painter.rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(99));
        // Other pages hold text and lists, so they get a much darker backdrop.
        if self.page != Page::Home {
            painter.rect_filled(screen, Rounding::ZERO, Color32::from_black_alpha(170));
        }
    }

    pub(crate) fn home_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let s = design_scale(ctx);
        let screen = ctx.screen_rect();
        // Design coordinates, measured from the top or the bottom edge.
        let top = |x: f32, y: f32| screen.left_top() + Vec2::new(x, y) * s;
        let bottom = |x: f32, y: f32| screen.left_bottom() + Vec2::new(x, y - 768.0) * s;
        let painter = ui.painter().with_clip_rect(screen);
        let selected = self.selected_instance(ctx);
        let dir = selected.as_ref().map(|i| i.dir.clone());
        let (mut manage, mut go_new, mut go_import) = (None, false, false);
        let (mut pick, mut launch) = (None, None);

        let player = self.session.as_ref().map_or_else(|| "PLAYER".to_string(), |v| v.name.to_uppercase());
        let hello = greeting(chrono::Local::now().hour());
        // Wake up once a minute so an idle window still changes the greeting.
        ctx.request_repaint_after(std::time::Duration::from_secs(60));
        title(&painter, hello, top(92.0, 36.0), 22.0 * s, 700.0 * s);
        title(&painter, &player, top(115.0, 59.0), 40.0 * s, 700.0 * s);
        let sub = match &selected {
            Some(i) => format!("{} · {} · {} · {} mods", i.name, loader_label(i), i.mc_version, mod_count(&i.dir)),
            None => "Press play to create an installation".to_string(),
        };
        painter.text(top(92.0, 118.5), Align2::LEFT_CENTER, sub, FontId::proportional(10.5 * s), Color32::from_white_alpha(230));

        // Play button.
        let rect = Rect::from_min_max(bottom(65.0, 517.0), bottom(100.5, 551.0));
        let play = ui
            .interact(rect, egui::Id::new("home-play"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let fill = if play.hovered() { 55 } else { 33 };
        painter.rect_filled(rect, Rounding::same(6.0 * s), Color32::from_rgb(fill, fill, fill));
        let arrow = if self.is_any_launch_active() { MUTED } else { Color32::WHITE };
        painter.add(egui::Shape::convex_polygon(
            vec![bottom(75.5, 525.5), bottom(91.5, 534.0), bottom(75.5, 542.5)],
            arrow,
            Stroke::NONE,
        ));
        if play.clicked() && !self.is_any_launch_active() {
            match &dir {
                Some(dir) => launch = Some(dir.clone()),
                None => go_new = true,
            }
        }
        actions(&play, dir.as_ref(), &mut manage, &mut go_new, &mut go_import);
        if let Some(started) = selected.as_ref().and_then(|i| playtime::running_instance(&i.dir)) {
            let text = format!("Running · {}", playtime::since_label(started));
            painter.text(bottom(112.0, 534.0), Align2::LEFT_CENTER, text, FontId::proportional(15.0 * s), Color32::WHITE);
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }

        // Art cards, the last used first. The mouse wheel moves along the row.
        let mut instances = self.instances.clone();
        instances.sort_by_key(|i| i.dir != self.config.last_played);
        let row = Rect::from_min_max(bottom(44.0, 601.0), egui::pos2(screen.right(), bottom(0.0, 725.0).y));
        let scroll_id = egui::Id::new("home-row");
        let mut scroll: f32 = ctx.data(|d| d.get_temp(scroll_id)).unwrap_or(0.0);
        if ui.rect_contains_pointer(row) {
            let delta = ctx.input(|i| i.smooth_scroll_delta);
            scroll -= delta.x + delta.y;
        }
        let end = 54.0 + instances.len() as f32 * CARD_STEP;
        scroll = scroll.clamp(0.0, (end * s - screen.width()).max(0.0));
        ctx.data_mut(|d| d.insert_temp(scroll_id, scroll));
        let cards = painter.with_clip_rect(row);
        for (n, inst) in instances.iter().enumerate() {
            let min = bottom(54.0 + n as f32 * CARD_STEP, 601.0) - Vec2::new(scroll, 0.0);
            let rect = Rect::from_min_size(min, Vec2::new(CARD_W, CARD_H) * s);
            if !rect.intersects(row) {
                continue;
            }
            let card = ui
                .interact(rect.intersect(row), egui::Id::new(("home-card", &inst.dir)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let hover = motion::hover_t(ctx, card.id, card.hovered());
            cards.rect_filled(rect, Rounding::ZERO, CARD);
            self.art.request(&inst.mc_version, ctx);
            if let Some(tex) = self.art.get(&inst.mc_version) {
                let before = ui.clip_rect();
                ui.set_clip_rect(rect.intersect(row));
                crate::art::paint_cover_with(ui, tex, rect, 1.0 + 0.08 * hover, Vec2::ZERO, 1.0);
                ui.set_clip_rect(before);
            }
            if card.double_clicked() && !self.is_any_launch_active() {
                launch = Some(inst.dir.clone());
            } else if card.clicked() {
                pick = Some(inst.dir.clone());
            }
            actions(&card, Some(&inst.dir), &mut manage, &mut go_new, &mut go_import);
            card.on_hover_text(format!("{} · {}\nDouble-click to launch", inst.name, inst.mc_version));
        }

        if let Some(dir) = pick {
            ctx.data_mut(|d| d.insert_temp(selected_id(), dir));
        }
        if let Some(dir) = manage {
            self.open_detail(dir);
        }
        if let Some(dir) = launch {
            self.start_instance(dir, ctx.clone());
        }
        if go_new {
            self.page = Page::New;
        }
        if go_import {
            self.import_open = true;
        }
    }
}
