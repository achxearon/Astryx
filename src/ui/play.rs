//! The main menu: greeting and Play at the top, then art cards along the bottom.

use super::*;
use chrono::Timelike;

/// Home keeps this purple whatever accent colour is set.
pub(super) const PURPLE: Color32 = Color32::from_rgb(167, 139, 250);
const CARD_W: f32 = 220.0;
const CARD_H: f32 = 124.0;
/// Distance between the left edges of two cards.
const CARD_STEP: f32 = 229.0;

/// A cropped picture with rounded corners.
fn picture(painter: &egui::Painter, tex: &egui::TextureHandle, rect: Rect, uv: Rect, round: Rounding, tint: Color32) {
    let mut shape = egui::epaint::RectShape::filled(rect, round, tint);
    shape.fill_texture_id = tex.id();
    shape.uv = uv;
    painter.add(shape);
}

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
fn title(painter: &egui::Painter, text: &str, pos: egui::Pos2, cap: f32, width: f32, color: Color32) {
    let layout = |size: f32| {
        let font = FontId::new(size, egui::FontFamily::Name("title".into()));
        painter.layout_no_wrap(text.to_string(), font, color)
    };
    let mut size = cap / TITLE_CAP;
    let mut galley = layout(size);
    if galley.size().x > width {
        size *= width / galley.size().x;
        galley = layout(size);
    }
    // Space between the top of the line and the top of its capitals.
    let top = galley.mesh_bounds.top();
    painter.galley(pos - Vec2::new(0.0, top), galley, color);
}

/// Right-click actions, which the design has no buttons for.
fn actions(response: &egui::Response, dir: Option<&String>, manage: &mut Option<String>, copy: &mut Option<String>, new: &mut bool, import: &mut bool, delete: &mut Option<String>) {
    response.context_menu(|ui| {
        if let Some(dir) = dir {
            if ui.button("Manage").clicked() {
                *manage = Some(dir.clone());
                ui.close_menu();
            }
            if ui.button("Duplicate").clicked() {
                *copy = Some(dir.clone());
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
        if let Some(dir) = dir {
            ui.separator();
            let label = RichText::new("Delete instance").color(Color32::from_rgb(240, 120, 120));
            if ui.button(label).clicked() {
                *delete = Some(dir.clone());
                ui.close_menu();
            }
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
        let screen = ctx.screen_rect();
        let Some(tex) = self.art.get_blurred(&inst.mc_version) else {
            // No art yet: still draw the framed panel on Home.
            if self.page == Page::Home {
                let k = design_scale(ctx);
                let painter = ctx.layer_painter(egui::LayerId::background());
                painter.rect_filled(screen, Rounding::ZERO, Color32::BLACK);
                let panel = Rect::from_min_max(screen.min + Vec2::new(44.0, 8.0) * k, screen.max - Vec2::splat(8.0 * k));
                painter.rect_filled(panel, Rounding::same(14.0 * k), Color32::from_rgb(12, 12, 14));
            }
            return;
        };
        let size = tex.size_vec2();
        let (aspect, tex_aspect) = (screen.width() / screen.height().max(1.0), size.x / size.y);
        let view = if aspect > tex_aspect { Vec2::new(1.0, tex_aspect / aspect) } else { Vec2::new(aspect / tex_aspect, 1.0) };
        let uv = Rect::from_center_size(egui::pos2(0.5, 0.5), view);
        // A new picture cross-fades over the one it replaces.
        let tex = tex.clone();
        let id = egui::Id::new("home-art");
        let now = ctx.input(|i| i.time);
        let (mut current, mut old, mut since): (egui::TextureHandle, Option<egui::TextureHandle>, f64) =
            ctx.data(|d| d.get_temp(id)).unwrap_or_else(|| (tex.clone(), None, now));
        if current.id() != tex.id() {
            old = Some(std::mem::replace(&mut current, tex));
            since = now;
        }
        let fade = (((now - since) / 0.45) as f32).clamp(0.0, 1.0);
        let painter = ctx.layer_painter(egui::LayerId::background());
        let home = self.page == Page::Home;
        let k = design_scale(ctx);
        let (panel, round) = if home {
            painter.rect_filled(screen, Rounding::ZERO, Color32::BLACK);
            let min = screen.min + Vec2::new(44.0, 8.0) * k;
            (Rect::from_min_max(min, screen.max - Vec2::splat(8.0 * k)), Rounding::same(14.0 * k))
        } else {
            (screen, Rounding::ZERO)
        };
        if fade < 1.0 {
            if let Some(old) = &old {
                picture(&painter, old, panel, uv, round, Color32::WHITE);
            }
            ctx.request_repaint();
        } else {
            old = None;
        }
        let alpha = egui::emath::easing::cubic_out(fade);
        picture(&painter, &current, panel, uv, round, Color32::WHITE.gamma_multiply(alpha));
        ctx.data_mut(|d| d.insert_temp(id, (current, old, since)));
        // Nearly black, so the art only shows as a soft glow.
        painter.rect_filled(panel, round, Color32::from_black_alpha(if home { 195 } else { 225 }));
    }

    pub(crate) fn home_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let s = design_scale(ctx);
        let screen = ctx.screen_rect();
        // Design coordinates, measured from the top left.
        let top = |x: f32, y: f32| screen.left_top() + Vec2::new(x, y) * s;
        let bottom = |x: f32, y: f32| screen.left_bottom() + Vec2::new(x, y - 768.0) * s;
        let painter = ui.painter().with_clip_rect(screen);
        let selected = self.selected_instance(ctx);
        let dir = selected.as_ref().map(|i| i.dir.clone());
        let (mut manage, mut go_new, mut go_import) = (None, false, false);
        let mut copy: Option<String> = None;
        let mut delete: Option<String> = None;
        let (mut pick, mut launch) = (None, None);

        let player = self.session.as_ref().map_or_else(|| "Player".to_string(), |v| v.name.clone()).to_uppercase();
        let line = |order: usize, key: &str| {
            let (alpha, dy) = motion::enter_step(ctx, "home-text", "home", key, order, 0.07);
            let mut faded = painter.clone();
            faded.multiply_opacity(alpha);
            (faded, Vec2::new(0.0, dy))
        };
        let hello = greeting(chrono::Local::now().hour());
        // Wake up once a minute so an idle window still changes the greeting.
        ctx.request_repaint_after(std::time::Duration::from_secs(60));
        let (p, rise) = line(0, "hello");
        title(&p, hello, top(72.0, 68.0) + rise, 12.0 * s, 700.0 * s, Color32::WHITE);
        let (p, rise) = line(1, "player");
        title(&p, &player, top(72.0, 85.0) + rise, 26.0 * s, 700.0 * s, PURPLE);
        let sub = match &selected {
            Some(i) => format!("{} · {} · {} · {} mods", i.name, loader_label(i), i.mc_version, mod_count(&i.dir)),
            None => "Press play to create an installation".to_string(),
        };
        let (p, rise) = line(2, "sub");
        p.text(top(72.0, 123.0) + rise, Align2::LEFT_CENTER, sub, FontId::proportional(11.0 * s), Color32::from_white_alpha(150));

        // Play, then a small button for the selected installation.
        let round = Rounding::same(8.0 * s);
        let rect = Rect::from_min_max(top(72.0, 138.0), top(204.0, 170.0));
        let play = ui
            .interact(rect, egui::Id::new("home-play"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let hover = motion::hover_t(ctx, play.id, play.hovered());
        painter.rect_filled(rect.expand(1.5 * hover * s), round, lerp_color(PURPLE, Color32::WHITE, 0.15 * hover));
        let ink = if self.is_any_launch_active() { MUTED } else { Color32::BLACK };
        painter.add(egui::Shape::convex_polygon(
            vec![top(118.0, 148.0), top(128.0, 154.0), top(118.0, 160.0)],
            ink,
            Stroke::NONE,
        ));
        painter.text(top(136.0, 154.0), Align2::LEFT_CENTER, "Play", FontId::proportional(14.0 * s), ink);
        if play.clicked() && !self.is_any_launch_active() {
            match &dir {
                Some(dir) => launch = Some(dir.clone()),
                None => go_new = true,
            }
        }
        actions(&play, dir.as_ref(), &mut manage, &mut copy, &mut go_new, &mut go_import, &mut delete);

        let rect = Rect::from_min_max(top(212.0, 138.0), top(256.0, 170.0));
        let more = ui
            .interact(rect, egui::Id::new("home-manage"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Manage");
        let hover = motion::hover_t(ctx, more.id, more.hovered());
        painter.rect_filled(rect, round, Color32::from_white_alpha((22.0 + 22.0 * hover) as u8));
        for x in [226.0, 234.0, 242.0] {
            painter.circle_filled(top(x, 154.0), 2.0 * s, Color32::WHITE);
        }
        if more.clicked() {
            manage = dir.clone();
        }
        if let Some(started) = selected.as_ref().and_then(|i| playtime::running_instance(&i.dir)) {
            let text = format!("Running · {}", playtime::since_label(started));
            painter.text(top(270.0, 154.0), Align2::LEFT_CENTER, text, FontId::proportional(13.0 * s), Color32::WHITE);
            ctx.request_repaint_after(std::time::Duration::from_secs(1));
        }

        if let Some(inst) = &selected {
            self.dash_ui(ui, ctx, inst);
        }

        // The player's head, top right, opens the accounts page.
        self.update_head(ctx);
        let rect = Rect::from_min_max(
            egui::pos2(screen.right() - 56.0 * s, screen.top() + 28.0 * s),
            egui::pos2(screen.right() - 28.0 * s, screen.top() + 56.0 * s),
        );
        let account = ui
            .interact(rect, egui::Id::new("home-head"), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Accounts");
        let hover = motion::hover_t(ctx, account.id, account.hovered());
        let initial = self.session.as_ref().and_then(|v| v.name.chars().next()).map_or_else(|| "?".to_string(), |c| c.to_uppercase().to_string());
        paint_head(ui, &self.head, rect, &initial);
        painter.rect_stroke(rect, Rounding::ZERO, Stroke::new(2.0 * s, lerp_color(Color32::from_white_alpha(40), PURPLE, hover)));
        if account.clicked() {
            self.page = Page::Account;
        }

        // "Your Instances", with the second word in the accent colour.
        let font = FontId::new(24.0 * s, egui::FontFamily::Name("title".into()));
        let used = painter.text(bottom(54.0, 578.0), Align2::LEFT_CENTER, "Your ", font.clone(), Color32::WHITE);
        painter.text(egui::pos2(used.right(), used.center().y), Align2::LEFT_CENTER, "Instances", font, PURPLE);

        // Art cards, the last used first. The mouse wheel moves along the row.
        let mut instances = self.instances.clone();
        instances.sort_by_key(|i| i.dir != self.config.last_played);
        let row = Rect::from_min_max(bottom(44.0, 595.0), egui::pos2(screen.right() - 8.0 * s, bottom(0.0, 768.0).y));
        let scroll_id = egui::Id::new("home-row");
        let mut scroll: f32 = ctx.data(|d| d.get_temp(scroll_id)).unwrap_or(0.0);
        if ui.rect_contains_pointer(row) {
            let delta = ctx.input(|i| i.smooth_scroll_delta);
            scroll -= delta.x + delta.y;
        }
        // One extra slot for the "new instance" card.
        let end = 54.0 + (instances.len() + 1) as f32 * CARD_STEP;
        scroll = scroll.clamp(0.0, (end * s - screen.width()).max(0.0));
        ctx.data_mut(|d| d.insert_temp(scroll_id, scroll));
        let cards = painter.with_clip_rect(row);
        let round = Rounding::same(8.0 * s);
        for n in 0..=instances.len() {
            let inst = instances.get(n);
            let min = bottom(54.0 + n as f32 * CARD_STEP, 601.0) - Vec2::new(scroll, 0.0);
            let slot = Rect::from_min_size(min, Vec2::new(CARD_W, CARD_H) * s);
            if !slot.intersects(row) {
                continue;
            }
            let key = inst.map_or("new", |i| i.dir.as_str());
            let card = ui
                .interact(slot.intersect(row), egui::Id::new(("home-card", key)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let hover = motion::hover_t(ctx, card.id, card.hovered());
            let (alpha, dy) = motion::enter(ctx, "home-card", "home", key, n);
            let rect = slot.translate(Vec2::new(0.0, dy - motion::LIFT * hover));
            let mut p = cards.clone();
            p.multiply_opacity(alpha);
            p.rect_filled(rect, round, ui::CARD);
            let Some(inst) = inst else {
                let ink = Color32::from_white_alpha((120.0 + 100.0 * hover) as u8);
                p.text(rect.center(), Align2::CENTER_CENTER, "+", FontId::proportional(44.0 * s), ink);
                p.text(rect.left_bottom() + Vec2::new(10.0, -16.0) * s, Align2::LEFT_CENTER, "New instance", FontId::proportional(13.0 * s), Color32::WHITE);
                go_new |= card.clicked();
                continue;
            };
            self.art.request(&inst.mc_version, ctx);
            if let Some(tex) = self.art.get(&inst.mc_version) {
                // Centre crop to the card, zooming a little on hover.
                let size = tex.size_vec2();
                let (aspect, tex_aspect) = (CARD_W / CARD_H, size.x / size.y);
                let view = if aspect > tex_aspect { Vec2::new(1.0, tex_aspect / aspect) } else { Vec2::new(aspect / tex_aspect, 1.0) };
                let uv = Rect::from_center_size(egui::pos2(0.5, 0.5), view / (1.0 + 0.08 * hover));
                picture(&p, tex, rect, uv, round, Color32::WHITE);
            }
            if dir.as_ref() == Some(&inst.dir) {
                p.rect_stroke(rect, round, Stroke::new(2.0 * s, PURPLE));
            }
            // Name and version on a dark strip; long names are cut at the card's edge.
            let strip = Rect::from_min_max(egui::pos2(rect.left(), rect.bottom() - 38.0 * s), rect.max);
            let foot = Rounding { nw: 0.0, ne: 0.0, sw: round.sw, se: round.se };
            p.rect_filled(strip, foot, Color32::from_black_alpha(165));
            let text = p.with_clip_rect(rect.shrink(6.0 * s).intersect(row));
            text.text(rect.left_bottom() + Vec2::new(10.0, -26.0) * s, Align2::LEFT_CENTER, &inst.name, FontId::proportional(13.0 * s), Color32::WHITE);
            let info = format!("{} · {}", loader_label(inst), inst.mc_version);
            text.text(rect.left_bottom() + Vec2::new(10.0, -11.0) * s, Align2::LEFT_CENTER, info, FontId::proportional(11.5 * s), Color32::from_white_alpha(170));
            if card.double_clicked() && !self.is_any_launch_active() {
                launch = Some(inst.dir.clone());
            } else if card.clicked() {
                pick = Some(inst.dir.clone());
            }
            actions(&card, Some(&inst.dir), &mut manage, &mut copy, &mut go_new, &mut go_import, &mut delete);
            card.on_hover_text("Double-click to launch");
        }

        if let Some(dir) = pick {
            ctx.data_mut(|d| d.insert_temp(selected_id(), dir));
        }
        if let Some(source) = copy {
            if self.is_any_launch_active() {
                self.status = "Wait for the current task to finish, then duplicate.".to_string();
            } else {
                let name = self.instances.iter().find(|i| i.dir == source).map_or(source.clone(), |i| i.name.clone());
                self.world_task(format!("Duplicate {name}"), ctx, move |progress| {
                    crate::instance::duplicate(&source, progress).map(|_| "Instance duplicated.".to_string())
                });
            }
        }
        // The confirmation window does the deleting.
        if delete.is_some() {
            self.delete_dir = delete;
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
