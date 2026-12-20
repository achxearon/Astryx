//! The Play tab: a banner for the selected installation, every installation as a
//! card to pick from, and the bar with the installation selector and the Play button.

use super::*;

const HERO_H: f32 = 340.0;
/// Smallest installation card height.
const CARD_H: f32 = 96.0;
const PLAY_BAR_H: f32 = 76.0;
/// Delay between the lines of the banner entrance.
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

/// Wrapped text in at most `rows` rows.
fn wrapped(painter: &egui::Painter, text: &str, size: f32, color: Color32, width: f32, rows: usize) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_string(), FontId::proportional(size), color, width);
    job.wrap.max_rows = rows;
    painter.layout_job(job)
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

    pub(crate) fn home_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.ensure_topo(ctx);
        let selected = self.selected_instance(ctx);
        // Picking another installation, or coming back to this tab, replays the entrance.
        let key = selected.as_ref().map(|i| i.dir.clone()).unwrap_or_default();
        let width = ui.available_width();
        let (hero, _) = ui.allocate_exact_size(Vec2::new(width, HERO_H), Sense::hover());
        self.paint_topo(ui, hero);
        let art_ver = selected.as_ref().map(|i| i.mc_version.clone()).unwrap_or_default();
        self.art.request(&art_ver, ctx);
        if let Some(tex) = self.art.get(&art_ver) {
            // The cover fades in and drifts a little against the pointer.
            let (fade, _) = motion::enter_step(ctx, "hero", &key, &format!("{key}:cover"), 0, HERO_STEP);
            let (tx, ty) = ctx.pointer_hover_pos().filter(|p| hero.contains(*p)).map_or((0.0, 0.0), |p| {
                (-(p.x - hero.center().x) / hero.width() * 0.03, -(p.y - hero.center().y) / hero.height() * 0.03)
            });
            let pan = Vec2::new(
                ctx.animate_value_with_time(egui::Id::new("hero-pan-x"), tx, 0.45),
                ctx.animate_value_with_time(egui::Id::new("hero-pan-y"), ty, 0.45),
            );
            crate::art::paint_cover_with(ui, tex, hero, 1.06, pan, fade);
        }
        scrim(ui, hero, 70);
        ui.painter().rect_stroke(hero, Rounding::ZERO, Stroke::new(1.0_f32, BORDER));

        let painter = ui.painter().with_clip_rect(hero);
        // Each line of the banner rises in after the one before it.
        let line = |n: usize| {
            let (alpha, dy) = motion::enter_step(ctx, "hero", &key, &format!("{key}:{n}"), n, HERO_STEP);
            let mut p = painter.clone();
            p.set_opacity(alpha);
            (p, dy)
        };
        let x = hero.left() + 36.0;
        let mut y = hero.top() + 40.0;
        let text_w = (hero.width() * 0.5).max(280.0);
        let (mut go_new, mut go_import, mut go_notes) = (false, false, false);

        let tag = match &selected {
            Some(inst) if playtime::running_instance(&inst.dir).is_some() => "RUNNING",
            Some(inst) if inst.playtime_secs > 0 => "LAST PLAYED",
            Some(_) => "READY TO PLAY",
            None => "WELCOME",
        };
        let (p, dy) = line(1);
        let galley = p.layout_no_wrap(tag.to_string(), FontId::monospace(10.5), ON_ACCENT);
        let chip = Rect::from_min_size(egui::pos2(x, y), galley.size() + Vec2::new(32.0, 12.0));
        let shown = chip.translate(Vec2::new(0.0, dy));
        p.rect_filled(shown, Rounding::ZERO, accent());
        p.rect_filled(Rect::from_center_size(egui::pos2(shown.left() + 12.0, shown.center().y), Vec2::splat(6.0)), Rounding::ZERO, ON_ACCENT);
        p.galley(egui::pos2(shown.left() + 22.0, shown.top() + 6.0), galley, ON_ACCENT);
        y += chip.height() + 18.0;

        match &selected {
            Some(inst) => {
                let (p, dy) = line(2);
                let title = wrapped(&p, &inst.name, 52.0, TEXT, text_w, 2);
                let title_h = title.size().y;
                p.galley(egui::pos2(x, y + dy), title, TEXT);
                y += title_h + 10.0;
                let (p, dy) = line(3);
                let sub = format!("{} · {} · {} mods", loader_label(inst), inst.mc_version, mod_count(&inst.dir));
                let sub = wrapped(&p, &sub, 15.0, Color32::from_white_alpha(215), text_w, 1);
                let sub_h = sub.size().y;
                p.galley(egui::pos2(x, y + dy), sub, Color32::from_white_alpha(215));
                y += sub_h + 4.0;
                if inst.playtime_secs > 0 {
                    let (p, dy) = line(4);
                    let played = format!("{} played", playtime::format_duration(inst.playtime_secs));
                    let galley = wrapped(&p, &played, 13.0, MUTED, text_w, 1);
                    let h = galley.size().y;
                    p.galley(egui::pos2(x, y + dy), galley, MUTED);
                    y += h + 4.0;
                }
                y += 14.0;
                let link = Rect::from_min_size(egui::pos2(x, y), Vec2::new(120.0, 26.0));
                let response = ui
                    .interact(link, ui.id().with("whats-new"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let hover = ctx.animate_bool_with_time(response.id.with("hover"), response.hovered(), 0.16);
                let (p, dy) = line(5);
                let color = lerp_color(accent(), lighten(accent(), 40), hover);
                let label = p.layout_no_wrap("What's new".to_string(), FontId::proportional(14.5), color);
                let label_w = label.size().x;
                let cy = link.center().y + dy;
                p.galley(egui::pos2(link.left(), cy - label.size().y / 2.0), label, color);
                p.text(egui::pos2(link.left() + label_w + 8.0 + 4.0 * hover, cy), Align2::LEFT_CENTER, "→", FontId::proportional(14.5), color);
                // The underline grows out from the left.
                p.hline(link.left()..=link.left() + label_w * hover, cy + 11.0, Stroke::new(1.0_f32, color));
                go_notes = response.clicked();

                let (p, dy) = line(6);
                let chip_text = format!("JAVA  /  {}", inst.mc_version.to_uppercase());
                let galley = p.layout_no_wrap(chip_text, FontId::monospace(11.0), TEXT);
                let box_rect = Rect::from_min_size(
                    egui::pos2(hero.right() - 16.0 - galley.size().x - 24.0, hero.bottom() - 16.0 - galley.size().y - 16.0 + dy),
                    galley.size() + Vec2::new(24.0, 16.0),
                );
                p.rect_filled(box_rect, Rounding::ZERO, Color32::from_black_alpha(150));
                p.rect_stroke(box_rect, Rounding::ZERO, Stroke::new(1.0_f32, BORDER_HI));
                p.galley(box_rect.min + Vec2::new(12.0, 8.0), galley, TEXT);
            }
            None => {
                let (p, dy) = line(2);
                let title = wrapped(&p, "Welcome to Astryx", 52.0, TEXT, text_w, 2);
                let title_h = title.size().y;
                p.galley(egui::pos2(x, y + dy), title, TEXT);
                y += title_h + 10.0;
                let (p, dy) = line(3);
                p.text(egui::pos2(x, y + dy), Align2::LEFT_TOP, "Create an installation to start playing.", FontId::proportional(15.0), Color32::from_white_alpha(215));
                y += 40.0;
                let area = Rect::from_min_size(egui::pos2(x, y), Vec2::new(420.0, 40.0));
                let entrance = motion::begin(ui, "hero", &key, &format!("{key}:buttons"), 4, HERO_STEP);
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(area), |ui| {
                    ui.horizontal(|ui| {
                        if ui.add(primary_button("New instance").min_size(Vec2::new(0.0, 38.0))).clicked() {
                            go_new = true;
                        }
                        if ui.add(ghost_button("Import modpack").min_size(Vec2::new(0.0, 38.0))).clicked() {
                            go_import = true;
                        }
                    });
                });
                motion::end(ui, entrance);
            }
        }

        if !self.instances.is_empty() {
            self.explore_row(ui, ctx, selected.as_ref().map(|i| i.dir.clone()));
        }
        if go_new {
            self.page = Page::New;
        }
        if go_import {
            self.import_open = true;
        }
        if go_notes {
            self.page = Page::Patch;
        }
    }

    /// Every installation as a card, filling the space under the banner.
    fn explore_row(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, selected: Option<String>) {
        let width = ui.available_width();
        let (mut go_new, mut go_import) = (false, false);
        ui.add_space(24.0);
        let heading = motion::begin(ui, "play-head", "play", "head", 0, 0.05);
        let (head, _) = ui.allocate_exact_size(Vec2::new(width, 38.0), Sense::hover());
        let title = ui.painter().layout_no_wrap("Installations".to_string(), FontId::proportional(17.0), TEXT);
        let title_w = title.size().x;
        ui.painter().galley(egui::pos2(head.left(), head.center().y - title.size().y / 2.0), title, TEXT);
        ui.painter().text(
            egui::pos2(head.left() + title_w + 14.0, head.center().y + 1.0),
            Align2::LEFT_CENTER,
            format!("JAVA EDITION  /  {:02}", self.instances.len()),
            FontId::monospace(11.0),
            MUTED,
        );
        let buttons = Rect::from_min_max(egui::pos2(head.right() - 340.0, head.top()), head.right_bottom());
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(buttons), |ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(primary_button("New instance").min_size(Vec2::new(0.0, 34.0))).clicked() {
                    go_new = true;
                }
                if ui.add(ghost_button("Import modpack").min_size(Vec2::new(0.0, 34.0))).clicked() {
                    go_import = true;
                }
            });
        });
        motion::end(ui, heading);
        ui.add_space(8.0);

        let instances = self.instances.clone();
        let gap = 16.0;
        let cols = if width >= 760.0 { 3 } else { 2 };
        let rows = instances.len().div_ceil(cols).max(1);
        let card_w = (width - gap * (cols as f32 - 1.0)) / cols as f32;
        // Few installations get taller cards so the page stays filled; many scroll.
        let space = ui.clip_rect().bottom() - ui.cursor().top() - 24.0;
        let card_h = ((space - gap * (rows as f32 - 1.0)) / rows as f32).clamp(CARD_H, 190.0);
        let (mut pick, mut open) = (None, None);
        let mut any_running = false;
        let pulse = ((ctx.input(|i| i.time) * 4.0).sin() * 0.5 + 0.5) as f32;
        let manage_at = |r: Rect| Rect::from_min_size(egui::pos2(r.right() - 12.0 - 72.0, r.bottom() - 12.0 - 24.0), Vec2::new(72.0, 24.0));
        for (row_i, row) in instances.chunks(cols).enumerate() {
            let (row_rect, _) = ui.allocate_exact_size(Vec2::new(width, card_h), Sense::hover());
            for (c, inst) in row.iter().enumerate() {
                // The wave starts after the heading.
                let (alpha, dy) = motion::enter(ctx, "play", "play", &inst.dir, row_i + c + 2);
                let base = Rect::from_min_size(
                    egui::pos2(row_rect.left() + c as f32 * (card_w + gap), row_rect.top() + dy),
                    Vec2::new(card_w, card_h),
                );
                let base_opacity = ui.opacity();
                ui.set_opacity(base_opacity * alpha);
                let card = ui
                    .interact(base, ui.id().with(("explore", &inst.dir)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let manage = ui
                    .interact(manage_at(base), ui.id().with(("manage", &inst.dir)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let is_selected = selected.as_deref() == Some(inst.dir.as_str());
                let hover = motion::hover_t(ctx, card.id, card.hovered() || manage.hovered());
                let sel_t = ctx.animate_bool_with_time_and_easing(card.id.with("sel"), is_selected, 0.22, egui::emath::easing::cubic_out);
                let manage_t = ctx.animate_bool_with_time(manage.id.with("hover"), manage.hovered(), 0.14);
                // The card rises, its picture swells and an accent line draws itself.
                let rect = base.translate(Vec2::new(0.0, -motion::LIFT * hover));
                let painter = ui.painter().with_clip_rect(rect);
                painter.rect_filled(rect, Rounding::ZERO, CARD);
                self.art.request(&inst.mc_version, ctx);
                if let Some(tex) = self.art.get(&inst.mc_version) {
                    crate::art::paint_cover_with(ui, tex, rect, 1.0 + 0.08 * hover, Vec2::ZERO, 1.0);
                }
                painter.rect_filled(rect, Rounding::ZERO, Color32::from_black_alpha((150.0 - 45.0 * hover) as u8));
                let border = lerp_color(lerp_color(BORDER, BORDER_HI, hover), accent(), sel_t);
                painter.rect_stroke(rect, Rounding::ZERO, Stroke::new(1.0_f32, border));
                let line_t = sel_t.max(hover * 0.85);
                if line_t > 0.01 {
                    let line = Rect::from_min_size(egui::pos2(rect.left(), rect.bottom() - 2.0), Vec2::new(rect.width() * line_t, 2.0));
                    painter.rect_filled(line, Rounding::ZERO, accent());
                }
                let nudge = 3.0 * hover;
                let manage_rect = manage_at(rect).translate(Vec2::new(0.0, 4.0 * (1.0 - hover)));
                let text_clip = painter.with_clip_rect(Rect::from_min_max(
                    egui::pos2(rect.left() + 14.0, rect.top()),
                    egui::pos2(manage_rect.left() - 8.0, rect.bottom()),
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
                // MANAGE fades up with the card and lights on its own hover.
                let mut button = painter.clone();
                button.multiply_opacity(0.4 + 0.6 * hover);
                let back = lerp_color(Color32::BLACK, accent_dim(), manage_t * 0.7);
                button.rect_filled(manage_rect, Rounding::ZERO, Color32::from_rgba_unmultiplied(back.r(), back.g(), back.b(), (150.0 + 60.0 * manage_t) as u8));
                button.rect_stroke(manage_rect, Rounding::ZERO, Stroke::new(1.0_f32, lerp_color(BORDER_HI, accent(), manage_t)));
                button.text(
                    manage_rect.center(),
                    Align2::CENTER_CENTER,
                    "MANAGE",
                    FontId::monospace(10.0),
                    lerp_color(Color32::from_gray(200), TEXT, manage_t),
                );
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
                if manage.clicked() {
                    open = Some(inst.dir.clone());
                } else if card.clicked() {
                    pick = Some(inst.dir.clone());
                }
            }
            if gap > ui.spacing().item_spacing.y {
                ui.add_space(gap - ui.spacing().item_spacing.y);
            }
        }
        if any_running {
            ctx.request_repaint_after(std::time::Duration::from_millis(50));
        }
        if let Some(dir) = pick {
            ctx.data_mut(|d| d.insert_temp(selected_id(), dir));
        }
        if let Some(dir) = open {
            self.open_detail(dir);
        }
        if go_new {
            self.page = Page::New;
        }
        if go_import {
            self.import_open = true;
        }
    }

    // ----- Play bar ----------------------------------------------------

    /// Bottom bar of the Play tab: installation selector, status and the Play button.
    pub(crate) fn play_bar(&mut self, ctx: &egui::Context) {
        let selected = self.selected_instance(ctx);
        let busy = self.is_any_launch_active();
        let (mut play, mut pick, mut go_new) = (None, None, false);
        egui::TopBottomPanel::bottom("playbar")
            .exact_height(PLAY_BAR_H)
            .show_separator_line(false)
            .frame(egui::Frame::none().fill(PANEL))
            .show(ctx, |ui| {
                let bar = ui.max_rect();
                let id = egui::Id::new("playbar");
                ui.painter().hline(bar.x_range(), bar.top() + 0.5, Stroke::new(1.0_f32, BORDER));
                let pad = 28.0;
                let cy = bar.center().y;

                // Installation selector.
                let sel = Rect::from_min_size(egui::pos2(bar.left() + pad, cy - 25.0), Vec2::new(290.0, 50.0));
                let response = ui
                    .interact(sel, id.with("selector"), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let popup_id = id.with("popup");
                if response.clicked() {
                    ui.memory_mut(|m| m.toggle_popup(popup_id));
                }
                let open = ui.memory(|m| m.is_popup_open(popup_id));
                let hover = ctx.animate_bool_with_time(id.with("sel-hover"), response.hovered() || open, 0.12);
                ui.painter().rect_filled(sel, Rounding::ZERO, lerp_color(CARD, CARD_HI, hover));
                let open_t = ctx.animate_bool_with_time_and_easing(id.with("chevron"), open, 0.2, egui::emath::easing::cubic_out);
                ui.painter().rect_stroke(sel, Rounding::ZERO, Stroke::new(1.0_f32, lerp_color(BORDER_HI, accent_dim(), open_t.max(hover * 0.5))));
                brand_icon(ui, Rect::from_center_size(egui::pos2(sel.left() + 28.0, cy), Vec2::splat(28.0)));
                let clip = ui.painter().with_clip_rect(Rect::from_min_max(egui::pos2(sel.left() + 52.0, sel.top()), egui::pos2(sel.right() - 34.0, sel.bottom())));
                match &selected {
                    Some(inst) => {
                        clip.text(egui::pos2(sel.left() + 52.0, cy - 8.0), Align2::LEFT_CENTER, &inst.name, FontId::proportional(14.5), TEXT);
                        clip.text(
                            egui::pos2(sel.left() + 52.0, cy + 9.0),
                            Align2::LEFT_CENTER,
                            format!("{} {}", loader_label(inst), inst.mc_version),
                            FontId::proportional(11.5),
                            MUTED,
                        );
                    }
                    None => {
                        clip.text(egui::pos2(sel.left() + 52.0, cy), Align2::LEFT_CENTER, "No installation", FontId::proportional(14.5), MUTED);
                    }
                }
                // The chevron turns over while the list is open.
                let c = egui::pos2(sel.right() - 18.0, cy);
                let stroke = Stroke::new(1.4_f32, lerp_color(MUTED, TEXT, open_t.max(hover * 0.6)));
                let k = 1.0 - 2.0 * open_t;
                ui.painter().line_segment([c + Vec2::new(-4.0, 2.0 * k), c + Vec2::new(0.0, -2.0 * k)], stroke);
                ui.painter().line_segment([c + Vec2::new(0.0, -2.0 * k), c + Vec2::new(4.0, 2.0 * k)], stroke);
                egui::popup_above_or_below_widget(
                    ui,
                    popup_id,
                    &response,
                    egui::AboveOrBelow::Above,
                    egui::PopupCloseBehavior::CloseOnClick,
                    |ui| {
                        ui.set_min_width(sel.width() - 16.0);
                        for inst in &self.instances {
                            let is_sel = selected.as_ref().is_some_and(|s| s.dir == inst.dir);
                            let label = format!("{}   ·   {} {}", inst.name, loader_label(inst), inst.mc_version);
                            if ui.selectable_label(is_sel, label).clicked() {
                                pick = Some(inst.dir.clone());
                            }
                        }
                    },
                );

                // Status in the middle.
                let (status, color) = match &selected {
                    _ if busy => ("Launching…".to_string(), accent()),
                    Some(inst) => match playtime::running_instance(&inst.dir) {
                        Some(started) => (format!("Running · {}", playtime::since_label(started)), GREEN),
                        None => ("Ready to play".to_string(), GREEN),
                    },
                    None => ("Create an installation first".to_string(), MUTED),
                };
                let galley = ui.painter().layout_no_wrap(status, FontId::proportional(13.0), MUTED);
                let start = bar.center().x - (galley.size().x + 17.0) / 2.0;
                // The dot breathes while the game is starting.
                let beat = if busy {
                    ctx.request_repaint_after(std::time::Duration::from_millis(33));
                    0.45 + 0.55 * ((ctx.input(|i| i.time) * 5.0).sin() * 0.5 + 0.5) as f32
                } else {
                    1.0
                };
                ui.painter().rect_filled(Rect::from_center_size(egui::pos2(start + 3.5, cy), Vec2::splat(7.0)), Rounding::ZERO, color.gamma_multiply(beat));
                ui.painter().galley(egui::pos2(start + 17.0, cy - galley.size().y / 2.0), galley, MUTED);

                // Play button.
                let button = Rect::from_min_size(egui::pos2(bar.right() - pad - 190.0, cy - 26.0), Vec2::new(190.0, 52.0));
                match &selected {
                    Some(inst) => {
                        let enabled = !busy;
                        let response = ui
                            .interact(button, id.with("play"), if enabled { Sense::click() } else { Sense::hover() })
                            .on_hover_cursor(if enabled { egui::CursorIcon::PointingHand } else { egui::CursorIcon::Default });
                        let hov = ctx.animate_bool_with_time(id.with("play-hover"), enabled && response.hovered(), 0.14);
                        let prs = ctx.animate_bool_with_time(id.with("play-press"), enabled && response.is_pointer_button_down_on(), 0.06);
                        let (face, edge, ink) = if !enabled {
                            (CARD_HI, CARD, MUTED)
                        } else {
                            (lerp_color(accent(), lighten(accent(), 18), hov), accent_dim(), ON_ACCENT)
                        };
                        // A glow swells around the button and the face sinks when pressed.
                        if hov > 0.0 {
                            ui.painter().rect_filled(button.expand(6.0 * hov), Rounding::ZERO, accent().gamma_multiply(0.14 * hov));
                        }
                        let down = 2.0 * prs;
                        ui.painter().rect_filled(button, Rounding::ZERO, edge);
                        let top = Rect::from_min_size(button.min + Vec2::new(0.0, down), Vec2::new(button.width(), button.height() - 4.0));
                        ui.painter().rect_filled(top, Rounding::ZERO, face);
                        let label = ui.painter().layout_no_wrap("PLAY".to_string(), FontId::proportional(17.0), ink);
                        let total = 12.0 + 10.0 + label.size().x;
                        // The arrow leans forward on hover.
                        let left = top.center().x - total / 2.0 + 3.0 * hov;
                        let m = egui::pos2(left, top.center().y);
                        ui.painter().add(egui::Shape::convex_polygon(
                            vec![m + Vec2::new(0.0, -7.0), m + Vec2::new(12.0, 0.0), m + Vec2::new(0.0, 7.0)],
                            ink,
                            Stroke::NONE,
                        ));
                        ui.painter().galley(egui::pos2(left + 22.0, top.center().y - label.size().y / 2.0), label, ink);
                        if enabled && response.clicked() {
                            play = Some(inst.dir.clone());
                        }
                    }
                    None => {
                        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(button), |ui| {
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui.add(primary_button("New instance").min_size(Vec2::new(0.0, 40.0))).clicked() {
                                    go_new = true;
                                }
                            });
                        });
                    }
                }
            });
        if let Some(dir) = pick {
            ctx.data_mut(|d| d.insert_temp(selected_id(), dir));
        }
        if let Some(dir) = play {
            self.start_instance(dir, ctx.clone());
        }
        if go_new {
            self.page = Page::New;
        }
    }
}
