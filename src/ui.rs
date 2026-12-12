//! Nebula UI: sidebar, Home, Library, Browse mods, New instance, Instance
//! detail, Settings and the launch screen.

use super::*;

// ---------------------------------------------------------------------------
// Small widgets and helpers
// ---------------------------------------------------------------------------

fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .rounding(Rounding::ZERO)
        .shadow(egui::epaint::Shadow {
            offset: Vec2::new(0.0, 8.0),
            blur: 24.0,
            spread: 0.0,
            color: Color32::from_black_alpha(80),
        })
}

pub(super) fn scrim(ui: &egui::Ui, rect: Rect, base: u8) {
    ui.painter().rect_filled(rect, Rounding::ZERO, Color32::from_black_alpha(base));
    let n = 12;
    for i in 0..n {
        let w = rect.width() * (0.85 * (1.0 - i as f32 / n as f32));
        let r = Rect::from_min_size(rect.min, Vec2::new(w, rect.height()));
        ui.painter().rect_filled(r, Rounding::ZERO, Color32::from_black_alpha(17));
    }
}

fn brand_icon(ui: &mut egui::Ui, px: f32) {
    const G: [&str; 10] = [
        "..........", "....mmddd.", "...ml....d", "...ll.....", "...lww....",
        "....wwl...", ".....ll...", "d....lm...", ".dddmm....", "..........",
    ];
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(px * 10.0), Sense::hover());
    for (y, row) in G.iter().enumerate() {
        for (x, ch) in row.bytes().enumerate() {
            let c = match ch {
                b'w' => Color32::WHITE,
                b'l' => accent(),
                b'm' => accent_dim(),
                b'd' => Color32::from_rgb(76, 29, 149),
                _ => continue,
            };
            let min = rect.min + Vec2::new(x as f32 * px, y as f32 * px);
            ui.painter().rect_filled(Rect::from_min_size(min, Vec2::splat(px)), Rounding::ZERO, c);
        }
    }
}

/// Lays out a single line of text, truncated with an ellipsis to `width`.
fn fit_text(ui: &egui::Ui, text: &str, size: f32, color: Color32, width: f32) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat::simple(FontId::proportional(size), color),
    );
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    ui.fonts(|f| f.layout_job(job))
}

fn wrapped_galley(
    ui: &egui::Ui,
    text: &str,
    size: f32,
    color: Color32,
    width: f32,
    max_rows: usize,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple(
        text.to_owned(),
        FontId::proportional(size),
        color,
        width,
    );
    job.wrap.max_rows = max_rows;
    ui.fonts(|f| f.layout_job(job))
}

fn paint_head(ui: &egui::Ui, head: &Option<egui::TextureHandle>, rect: Rect, initial: &str) {
    match head {
        Some(t) => {
            egui::Image::new(egui::load::SizedTexture::new(t.id(), t.size_vec2()))
                .rounding(Rounding::ZERO)
                .paint_at(ui, rect);
        }
        None => {
            ui.painter()
                .rect_filled(rect, Rounding::ZERO, Color32::from_rgb(44, 44, 50));
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                initial,
                FontId::proportional(13.0),
                TEXT,
            );
        }
    }
}

fn section_title(ui: &mut egui::Ui, text: &str) {
    ui.add_space(24.0);
    ui.label(RichText::new(text).size(18.0).strong());
    ui.add_space(6.0);
}

fn setting_toggle(ui: &mut egui::Ui, label: &str, on: &mut bool) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).size(14.5));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            toggle(ui, on);
        });
    });
}

fn page_title(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).size(30.0).strong());
}

fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).color(MUTED).size(13.0));
}

fn pill(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let text = RichText::new(label)
        .size(13.5)
        .color(if selected { TEXT } else { MUTED });
    ui.add(
        egui::Button::new(text)
            .fill(if selected { CARD_HI } else { Color32::TRANSPARENT })
            .stroke(Stroke::NONE)
            .rounding(Rounding::ZERO)
            .min_size(Vec2::new(0.0, 34.0)),
    )
}

fn nav_item(ui: &mut egui::Ui, label: &str, selected: bool) -> bool {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 36.0), Sense::click());
    if selected {
        ui.painter().rect_filled(rect, Rounding::ZERO, CARD_HI);
    } else if response.hovered() {
        ui.painter().rect_filled(rect, Rounding::ZERO, CARD);
    }
    let color = if selected {
        TEXT
    } else if response.hovered() {
        Color32::from_rgb(200, 200, 208)
    } else {
        MUTED
    };
    ui.painter().text(
        egui::pos2(rect.left() + 14.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.0),
        color,
    );
    ui.add_space(2.0);
    let clicked = response.clicked();
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
    clicked
}

fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool(response.id, *on);
    let track = lerp_color(Color32::from_rgb(54, 54, 60), accent_dim(), t);
    ui.painter().rect_filled(rect, Rounding::ZERO, track);
    let x = rect.left() + 11.0 + t * (rect.width() - 22.0);
    let knob = lerp_color(Color32::from_rgb(168, 168, 176), Color32::WHITE, t);
    ui.painter()
        .circle_filled(egui::pos2(x, rect.center().y), 8.0, knob);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

const MEM_MIN: u32 = 1024;
const MEM_MAX: u32 = 8192;

/// A flat horizontal bar. Draggable when `interactive`. Returns true on change.
fn memory_bar(ui: &mut egui::Ui, value: &mut u32, interactive: bool) -> bool {
    let width = ui.available_width();
    let sense = if interactive {
        Sense::click_and_drag()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 18.0), sense);
    let mut changed = false;
    if interactive && (response.dragged() || response.clicked()) {
        if let Some(pos) = response.interact_pointer_pos() {
            let t = ((pos.x - rect.left()) / rect.width()).clamp(0.0, 1.0);
            let mb = MEM_MIN as f32 + t * (MEM_MAX - MEM_MIN) as f32;
            let snapped = (((mb / 512.0).round() as u32) * 512).clamp(MEM_MIN, MEM_MAX);
            if snapped != *value {
                *value = snapped;
                changed = true;
            }
        }
    }
    let track = Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 6.0));
    let frac = ((*value as f32 - MEM_MIN as f32) / (MEM_MAX - MEM_MIN) as f32).clamp(0.03, 1.0);
    ui.painter()
        .rect_filled(track, Rounding::ZERO, Color32::from_rgb(36, 36, 41));
    let fill = Rect::from_min_max(
        track.min,
        egui::pos2(track.left() + track.width() * frac, track.bottom()),
    );
    ui.painter().rect_filled(fill, Rounding::ZERO, accent_dim());
    if interactive {
        response.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    changed
}

fn gb_text(mb: u32) -> String {
    let gb = mb as f32 / 1024.0;
    if (gb - gb.round()).abs() < 0.01 {
        format!("{} GB", gb.round() as u32)
    } else {
        format!("{gb:.1} GB")
    }
}

fn mod_count(dir: &str) -> usize {
    launch::instance_dir(dir)
        .ok()
        .and_then(|path| std::fs::read_dir(path.join("mods")).ok())
        .map(|entries| {
            entries
                .filter_map(|e| e.ok())
                .filter(|e| {
                    let name = e.file_name().to_string_lossy().to_string();
                    name.ends_with(".jar") || name.ends_with(".jar.disabled")
                })
                .count()
        })
        .unwrap_or(0)
}

// ---------------------------------------------------------------------------
// Topographic background texture
// ---------------------------------------------------------------------------

fn hash2(ix: i32, iy: i32) -> f32 {
    let mut h = (ix as u32)
        .wrapping_mul(374_761_393)
        .wrapping_add((iy as u32).wrapping_mul(668_265_263));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    ((h ^ (h >> 16)) & 0xffff) as f32 / 65_535.0
}

fn value_noise(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let sx = fx * fx * (3.0 - 2.0 * fx);
    let sy = fy * fy * (3.0 - 2.0 * fy);
    let a = hash2(ix, iy);
    let b = hash2(ix + 1, iy);
    let c = hash2(ix, iy + 1);
    let d = hash2(ix + 1, iy + 1);
    let top = a + (b - a) * sx;
    let bottom = c + (d - c) * sx;
    top + (bottom - top) * sy
}

fn fbm(x: f32, y: f32) -> f32 {
    let (mut amp, mut freq, mut sum) = (0.5_f32, 1.0_f32, 0.0_f32);
    for _ in 0..4 {
        sum += amp * value_noise(x * freq + 17.3, y * freq + 4.1);
        freq *= 2.0;
        amp *= 0.5;
    }
    sum / 0.9375
}

fn box_blur(img: &mut egui::ColorImage, r: usize) {
    let [w, h] = img.size;
    for _ in 0..2 {
        for horizontal in [true, false] {
            let src = img.pixels.clone();
            let (len, lines) = if horizontal { (w, h) } else { (h, w) };
            for l in 0..lines {
                for i in 0..len {
                    let lo = i.saturating_sub(r);
                    let hi = (i + r).min(len - 1);
                    let mut s = [0u32; 3];
                    for j in lo..=hi {
                        let p = if horizontal { src[l * w + j] } else { src[j * w + l] };
                        s[0] += p.r() as u32;
                        s[1] += p.g() as u32;
                        s[2] += p.b() as u32;
                    }
                    let n = (hi - lo + 1) as u32;
                    let c = Color32::from_rgb((s[0] / n) as u8, (s[1] / n) as u8, (s[2] / n) as u8);
                    if horizontal { img.pixels[l * w + i] = c } else { img.pixels[i * w + l] = c }
                }
            }
        }
    }
}

fn make_topo(w: usize, h: usize) -> egui::ColorImage {
    let palette = [
        Color32::from_rgb(9, 8, 13),
        Color32::from_rgb(19, 18, 24),
        Color32::from_rgb(29, 29, 34),
        Color32::from_rgb(38, 38, 43),
        Color32::from_rgb(47, 47, 52),
        Color32::from_rgb(56, 56, 61),
    ];
    let levels = 6.0_f32;
    let wf = w as f32;
    let field = |x: f32, y: f32| -> f32 {
        fbm(x * 0.011, y * 0.011) * 0.8 + 0.28 * (1.0 - x / wf) - 0.05
    };
    let craters = [
        (0.46 * wf, 1.02 * h as f32, 0.14 * wf),
        (0.63 * wf, -0.02 * h as f32, 0.055 * wf),
        (0.97 * wf, 0.92 * h as f32, 0.12 * wf),
    ];
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (x as f32, y as f32);
            let f = field(fx, fy).clamp(0.0, 0.999);
            let v = f * levels;
            let level = (v.floor() as usize).min(5);
            let frac = v - v.floor();
            let gx = field(fx + 1.0, fy) - f;
            let gy = field(fx, fy + 1.0) - f;
            let grad = (gx * gx + gy * gy).sqrt() * levels + 1e-4;
            let edge = frac.min(1.0 - frac) / grad;
            let mut col = palette[level];
            if edge < 1.2 {
                let a = (1.0 - edge / 1.2).clamp(0.0, 1.0) * 0.8;
                let line = if level <= 1 {
                    Color32::from_rgb(92, 62, 160)
                } else {
                    Color32::from_rgb(24, 24, 30)
                };
                col = lerp_color(col, line, a);
            }
            for (cx, cy, r) in craters {
                let d = ((fx - cx).powi(2) + (fy - cy).powi(2)).sqrt();
                if d < r {
                    let t = (d / r).powf(2.4);
                    col = lerp_color(Color32::from_rgb(3, 3, 7), Color32::from_rgb(22, 26, 86), t);
                } else if d < r + 3.0 {
                    col = lerp_color(col, Color32::from_rgb(80, 64, 150), 0.8);
                } else if d < r * 1.5 {
                    let g = 1.0 - (d - r) / (r * 0.5);
                    col = lerp_color(col, Color32::from_rgb(34, 36, 96), g * g * 0.35);
                }
            }
            let dark = ((fx / wf) - 0.55).max(0.0) * 1.1;
            col = lerp_color(col, Color32::from_rgb(6, 5, 10), dark.min(0.8));
            pixels.push(col);
        }
    }
    egui::ColorImage {
        size: [w, h],
        pixels,
    }
}

// ---------------------------------------------------------------------------
// App UI
// ---------------------------------------------------------------------------

impl NebulaApp {
    pub(super) fn paint_ambient(&mut self, ctx: &egui::Context) {
        self.ensure_topo(ctx);
        if !self.config.show_background {
            return;
        }
        let painter = ctx.layer_painter(egui::LayerId::background());
        let screen = ctx.screen_rect();
        if let Some(t) = &self.topo_bg {
            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            painter.image(t.id(), screen, uv, Color32::WHITE);
        }
    }

    pub(super) fn ensure_topo(&mut self, ctx: &egui::Context) {
        if self.topo_bg.is_none() {
            let mut img = make_topo(480, 270);
            box_blur(&mut img, 6);
            self.topo_bg = Some(ctx.load_texture("nebula-topo-bg", img, egui::TextureOptions::LINEAR));
        }
        if self.topo.is_none() {
            let image = make_topo(640, 360);
            self.topo = Some(ctx.load_texture("nebula-topo", image, egui::TextureOptions::LINEAR));
        }
    }

    fn paint_topo(&self, ui: &egui::Ui, rect: Rect) {
        match &self.topo {
            Some(tex) => {
                let size = tex.size_vec2();
                let tex_aspect = size.x / size.y;
                let rect_aspect = rect.width() / rect.height().max(1.0);
                let uv = if rect_aspect > tex_aspect {
                    let h = tex_aspect / rect_aspect;
                    Rect::from_min_max(
                        egui::pos2(0.0, (1.0 - h) / 2.0),
                        egui::pos2(1.0, (1.0 + h) / 2.0),
                    )
                } else {
                    let w = rect_aspect / tex_aspect;
                    Rect::from_min_max(
                        egui::pos2((1.0 - w) / 2.0, 0.0),
                        egui::pos2((1.0 + w) / 2.0, 1.0),
                    )
                };
                egui::Image::new(egui::load::SizedTexture::new(tex.id(), size))
                    .uv(uv)
                    .rounding(Rounding::ZERO)
                    .paint_at(ui, rect);
            }
            None => {
                ui.painter()
                    .rect_filled(rect, Rounding::ZERO, CARD);
            }
        }
    }

    fn open_detail(&mut self, dir: String) {
        self.detail_dir = Some(dir.clone());
        self.mods_instance = Some(dir);
        self.detail_tab = DetailTab::Mods;
        self.page = Page::Instance;
        self.refresh_mods();
    }

    // ----- sidebar -----------------------------------------------------

    pub(super) fn sidebar(&mut self, ctx: &egui::Context) {
        self.update_head(ctx);
        let head = self.head.clone();
        let name = self.session.as_ref().map(|s| s.name.clone());
        let initial = name
            .as_ref()
            .and_then(|n| n.chars().next())
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".to_string());
        let label = name.clone().unwrap_or_else(|| "Sign in".to_string());
        let accounts = self.accounts.clone();
        let active_uuid = self.session.as_ref().map(|s| s.uuid.clone());
        let mut go_settings = false;
        let mut switch_to: Option<String> = None;
        let mut add_microsoft = false;
        let mut add_offline = false;
        let mut remove_active = false;

        egui::SidePanel::left("sidebar")
            .exact_width(214.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(12.0, 22.0)),
            )
            .show(ctx, |ui| {
                let panel = ui.clip_rect();
                ui.painter().vline(
                    panel.right() - 0.5,
                    panel.y_range(),
                    Stroke::new(1.0_f32, BORDER),
                );
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        brand_icon(ui, 2.0);
                        ui.label(RichText::new("Nebula").color(accent()).font(egui::FontId::new(18.0, egui::FontFamily::Name("nebula_retro".into()))));
                    });
                });
                ui.add_space(22.0);

                let items = [
                    (Page::Home, "Home"),
                    (Page::Library, "Library"),
                    (Page::Mods, "Browse mods"),
                    (Page::Settings, "Settings"),
                ];
                for (target, text) in items {
                    let selected = self.page == target
                        || (target == Page::Library && self.page == Page::Instance);
                    if nav_item(ui, text, selected) {
                        self.page = target;
                    }
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    let width = ui.available_width();
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(width, 44.0), Sense::click());
                    if response.hovered() {
                        ui.painter().rect_filled(rect, Rounding::ZERO, CARD);
                    }
                    let head_rect = Rect::from_center_size(
                        egui::pos2(rect.left() + 24.0, rect.center().y),
                        Vec2::splat(30.0),
                    );
                    paint_head(ui, &head, head_rect, &initial);
                    ui.painter().text(
                        egui::pos2(rect.left() + 48.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        &label,
                        FontId::proportional(14.0),
                        MUTED,
                    );
                    if response.clicked() {
                        go_settings = true;
                    }
                    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                    response.context_menu(|ui| {
                        ui.set_min_width(230.0);
                        if !accounts.is_empty() {
                            ui.label(RichText::new("Accounts").color(MUTED).size(12.0));
                            for acc in &accounts {
                                let active = active_uuid.as_deref() == Some(acc.uuid.as_str());
                                let kind = if acc.offline { "Offline" } else { "Microsoft" };
                                if ui
                                    .selectable_label(active, format!("{}  ·  {}", acc.name, kind))
                                    .clicked()
                                {
                                    switch_to = Some(acc.uuid.clone());
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                        }
                        if ui.button("Add Microsoft account").clicked() {
                            add_microsoft = true;
                            ui.close_menu();
                        }
                        if ui.button("Add offline account").clicked() {
                            add_offline = true;
                            ui.close_menu();
                        }
                        if active_uuid.is_some() {
                            ui.separator();
                            if ui
                                .button(
                                    RichText::new("Remove current account")
                                        .color(Color32::from_rgb(240, 120, 120)),
                                )
                                .clicked()
                            {
                                remove_active = true;
                                ui.close_menu();
                            }
                        }
                    });
                });
            });

        if let Some(uuid) = switch_to {
            self.switch_account(&uuid);
        }
        if add_microsoft {
            self.start_sign_in();
        }
        if add_offline {
            self.open_offline_dialog();
        }
        if remove_active {
            self.sign_out();
        }

        if go_settings {
            self.page = Page::Settings;
        }
    }

    // ----- Home --------------------------------------------------------

    fn last_played_instance(&self) -> Option<instance::InstanceSummary> {
        self.instances
            .iter()
            .find(|inst| inst.dir == self.config.last_played)
            .or_else(|| self.instances.first())
            .cloned()
    }

    pub(super) fn home_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        self.ensure_topo(ctx);
        let mut go_new = false;
        let mut go_import = false;
        ui.horizontal(|ui| {
            page_title(ui, "Home");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(primary_button("New instance").min_size(Vec2::new(0.0, 40.0)))
                    .clicked()
                {
                    go_new = true;
                }
            });
        });
        ui.add_space(14.0);

        let last = self.last_played_instance();
        let width = ui.available_width();
        let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 270.0), Sense::hover());
        self.paint_topo(ui, rect);
        let art_ver = last.as_ref().map(|i| i.mc_version.clone()).unwrap_or_default();
        self.art.request(&art_ver, ctx);
        if let Some(tex) = self.art.get(&art_ver) {
            crate::art::paint_cover(ui, tex, rect);
            ui.painter().rect_filled(rect, Rounding::ZERO, Color32::from_black_alpha(140));
        }
        ui.painter().rect_stroke(
            rect,
            Rounding::ZERO,
            Stroke::new(1.0_f32, Color32::from_rgb(52, 48, 70)),
        );

        let mut play: Option<String> = None;
        let mut open_folder: Option<String> = None;
        let inner = Rect::from_min_max(
            egui::pos2(rect.left() + 26.0, rect.top() + 24.0),
            egui::pos2(rect.right() - 26.0, rect.bottom() - 24.0),
        );
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(inner), |ui| {
            ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                match &last {
                    Some(inst) => {
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(
                                    !self.is_any_launch_active(),
                                    primary_button("Play").min_size(Vec2::new(88.0, 38.0)),
                                )
                                .clicked()
                            {
                                play = Some(inst.dir.clone());
                            }
                            if ui
                                .add(ghost_button("Open folder").min_size(Vec2::new(0.0, 38.0)))
                                .clicked()
                            {
                                open_folder = Some(inst.dir.clone());
                            }
                        });
                        ui.add_space(8.0);
                        let loader = if inst.loader.is_empty() {
                            "Vanilla".to_string()
                        } else {
                            inst.loader.clone()
                        };
                        ui.label(
                            RichText::new(format!(
                                "{} · {} · {} mods",
                                loader,
                                inst.mc_version,
                                mod_count(&inst.dir)
                            ))
                            .color(MUTED)
                            .size(14.0),
                        );
                        ui.label(RichText::new(&inst.name).size(32.0).strong());
                        ui.label(RichText::new("Last played").color(MUTED).size(13.0));
                    }
                    None => {
                        ui.horizontal(|ui| {
                            if ui
                                .add(primary_button("New instance").min_size(Vec2::new(0.0, 38.0)))
                                .clicked()
                            {
                                go_new = true;
                            }
                            if ui
                                .add(ghost_button("Import modpack").min_size(Vec2::new(0.0, 38.0)))
                                .clicked()
                            {
                                go_import = true;
                            }
                        });
                        ui.add_space(8.0);
                        ui.label(
                            RichText::new("Create an instance to start playing.")
                                .color(MUTED)
                                .size(14.0),
                        );
                        ui.label(RichText::new("Welcome to Nebula").size(32.0).strong());
                    }
                }
            });
        });

        ui.add_space(24.0);
        ui.label(RichText::new("Recent").size(18.0).strong());
        ui.add_space(8.0);

        let recent: Vec<instance::InstanceSummary> = self
            .instances
            .iter()
            .filter(|inst| last.as_ref().map(|l| l.dir != inst.dir).unwrap_or(true))
            .take(3)
            .cloned()
            .collect();
        let mut open: Option<String> = None;
        if recent.is_empty() {
            ui.label(
                RichText::new("Other instances you create will show up here.")
                    .color(MUTED)
                    .size(13.0),
            );
        } else {
            let gap = 16.0;
            let card_w = (ui.available_width() - gap * 2.0) / 3.0;
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for inst in &recent {
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(card_w, 74.0), Sense::click());
                    let fill = if response.hovered() { CARD_HI } else { CARD };
                    ui.painter().rect_filled(rect, Rounding::ZERO, fill);
                    self.art.request(&inst.mc_version, ctx);
                    if let Some(tex) = self.art.get(&inst.mc_version) {
                        crate::art::paint_cover(ui, tex, rect);
                        scrim(ui, rect, if response.hovered() { 5 } else { 30 });
                    }
                    ui.painter().rect_stroke(
                        rect,
                        Rounding::ZERO,
                        Stroke::new(1.0_f32, BORDER),
                    );
                    ui.painter().text(
                        egui::pos2(rect.left() + 20.0, rect.top() + 28.0),
                        Align2::LEFT_CENTER,
                        &inst.name,
                        FontId::proportional(15.0),
                        TEXT,
                    );
                    let loader = if inst.loader.is_empty() { "Vanilla" } else { &inst.loader };
                    ui.painter().text(
                        egui::pos2(rect.left() + 20.0, rect.top() + 50.0),
                        Align2::LEFT_CENTER,
                        format!("{} · {}", loader, inst.mc_version),
                        FontId::proportional(13.0),
                        MUTED,
                    );
                    if response.clicked() {
                        open = Some(inst.dir.clone());
                    }
                    response.on_hover_cursor(egui::CursorIcon::PointingHand);
                }
            });
        }

        if let Some(dir) = play {
            self.start_instance(dir, ctx.clone());
        }
        if let Some(dir) = open_folder {
            if let Ok(path) = launch::instance_dir(&dir) {
                open_path(&path);
            }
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

    // ----- Library -----------------------------------------------------

    pub(super) fn library_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let mut go_new = false;
        let mut go_import = false;
        ui.horizontal(|ui| {
            page_title(ui, "Library");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(primary_button("New instance").min_size(Vec2::new(0.0, 40.0)))
                    .clicked()
                {
                    go_new = true;
                }
                if ui
                    .add(ghost_button("Import modpack").min_size(Vec2::new(0.0, 40.0)))
                    .clicked()
                {
                    go_import = true;
                }
            });
        });
        ui.add_space(14.0);

        if self.instances.is_empty() {
            card_frame()
                .inner_margin(egui::Margin::same(20.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new("No instances yet").size(15.0).strong());
                    ui.label(
                        RichText::new("Create one, or import a Modrinth modpack.")
                            .color(MUTED)
                            .size(13.0),
                    );
                });
        }

        let gap = 16.0;
        let avail = ui.available_width();
        let cols = if avail >= 760.0 { 3 } else { 2 };
        let card_w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;
        let card_h = 176.0;
        let instances = self.instances.clone();
        let mut open: Option<String> = None;
        let mut play: Option<String> = None;
        for row in instances.chunks(cols) {
            let (row_rect, _) = ui.allocate_exact_size(Vec2::new(avail, card_h), Sense::hover());
            for (c, inst) in row.iter().enumerate() {
                let rect = Rect::from_min_size(
                    egui::pos2(row_rect.left() + c as f32 * (card_w + gap), row_rect.top()),
                    Vec2::new(card_w, card_h),
                );
                let card = ui.interact(rect, ui.id().with(("card", &inst.dir)), Sense::click());
                let fill = if card.hovered() { CARD_HI } else { CARD };
                ui.painter().add(egui::epaint::Shadow {
                    offset: Vec2::new(0.0, 6.0),
                    blur: 18.0,
                    spread: 0.0,
                    color: Color32::from_black_alpha(70),
                }.as_shape(rect, Rounding::ZERO));
                ui.painter().rect_filled(rect, Rounding::ZERO, fill);
                self.art.request(&inst.mc_version, ctx);
                if let Some(tex) = self.art.get(&inst.mc_version) {
                    crate::art::paint_cover(ui, tex, rect);
                    let a = if card.hovered() { 5 } else { 30 };
                    scrim(ui, rect, a);
                }
                ui.painter()
                    .rect_stroke(rect, Rounding::ZERO, Stroke::new(1.0_f32, BORDER));
                ui.painter().text(
                    egui::pos2(rect.left() + 20.0, rect.top() + 26.0),
                    Align2::LEFT_CENTER,
                    &inst.name,
                    FontId::proportional(15.0),
                    TEXT,
                );
                let loader = if inst.loader.is_empty() { "Vanilla" } else { &inst.loader };
                ui.painter().text(
                    egui::pos2(rect.left() + 20.0, rect.top() + 48.0),
                    Align2::LEFT_CENTER,
                    format!("{} · {}", loader, inst.mc_version),
                    FontId::proportional(13.0),
                    MUTED,
                );
                let button_rect = Rect::from_min_size(
                    egui::pos2(rect.left() + 20.0, rect.bottom() - 20.0 - 36.0),
                    Vec2::new(84.0, 36.0),
                );
                let button = ui.interact(button_rect, ui.id().with(("play", &inst.dir)), Sense::click());
                let button_fill = if button.hovered() {
                    Color32::from_rgb(38, 38, 42)
                } else {
                    CARD_HI
                };
                ui.painter()
                    .rect_filled(button_rect, Rounding::ZERO, button_fill);
                ui.painter().rect_stroke(
                    button_rect,
                    Rounding::ZERO,
                    Stroke::new(1.0_f32, Color32::from_rgb(48, 48, 53)),
                );
                ui.painter().text(
                    button_rect.center(),
                    Align2::CENTER_CENTER,
                    "Play",
                    FontId::proportional(14.0),
                    TEXT,
                );
                if button.clicked() {
                    play = Some(inst.dir.clone());
                } else if card.clicked() {
                    open = Some(inst.dir.clone());
                }
                button.on_hover_cursor(egui::CursorIcon::PointingHand);
                card.on_hover_cursor(egui::CursorIcon::PointingHand);

                let del_rect = Rect::from_min_size(
                    egui::pos2(rect.right() - 26.0, rect.top() + 10.0),
                    Vec2::splat(20.0),
                );
                let del = ui.interact(del_rect, ui.id().with(("delete", &inst.dir)), Sense::click());
                let del_fill = if del.hovered() {
                    Color32::from_rgba_unmultiplied(190, 60, 60, 40)
                } else {
                    Color32::from_rgba_unmultiplied(190, 60, 60, 20)
                };
                ui.painter().rect_filled(del_rect, Rounding::ZERO, del_fill);
                ui.painter().rect_stroke(
                    del_rect,
                    Rounding::ZERO,
                    Stroke::new(1.0_f32, Color32::from_rgb(190, 60, 60)),
                );
                ui.painter().text(
                    del_rect.center(),
                    Align2::CENTER_CENTER,
                    "×",
                    FontId::proportional(14.0),
                    Color32::from_rgb(240, 120, 120),
                );
                if del.clicked() {
                    self.delete_dir = Some(inst.dir.clone());
                }
                del.on_hover_cursor(egui::CursorIcon::PointingHand);
            }
            ui.add_space(gap - 6.0);
        }

        if let Some(dir) = play {
            self.start_instance(dir, ctx.clone());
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

    // ----- Browse mods -------------------------------------------------

    pub(super) fn mods_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        page_title(ui, "Browse mods");
        ui.add_space(12.0);

        let target = self.mods_target();
        let mut search = false;
        ui.horizontal(|ui| {
            let right = 250.0;
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.mod_query)
                    .hint_text("Search mods")
                    .margin(Vec2::new(14.0, 12.0))
                    .desired_width((ui.available_width() - right).max(160.0)),
            );
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                search = true;
            }
            if pill(ui, "Modrinth", !self.mod_curseforge).clicked() && self.mod_curseforge {
                self.mod_curseforge = false;
                self.mod_results.clear();
            }
            if pill(ui, "CurseForge", self.mod_curseforge).clicked() && !self.mod_curseforge {
                self.mod_curseforge = true;
                self.mod_results.clear();
            }
            if self.mod_searching {
                ui.spinner();
            }
        });
        if search && target.is_some() {
            self.start_mod_search(ctx.clone());
        }

        ui.add_space(10.0);
        let mut choices: Vec<(String, String)> = self
            .instances
            .iter()
            .map(|inst| (inst.dir.clone(), inst.name.clone()))
            .collect();
        if let Some((dir, version, _)) = &target {
            if !choices.iter().any(|(choice, _)| choice == dir) {
                choices.insert(0, (dir.clone(), version.clone()));
            }
        }
        let mut target_changed = false;
        ui.horizontal(|ui| {
            let profile = match &target {
                Some((dir, version, loader)) => {
                    let name = choices
                        .iter()
                        .find(|(choice, _)| choice == dir)
                        .map(|(_, name)| name.clone())
                        .unwrap_or_default();
                    format!("{} · {} · {}", loader, version, name)
                }
                None => "Create an instance first".to_string(),
            };
            ui.label(RichText::new(profile).color(MUTED).size(13.0));
            if choices.len() > 1 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("mods-instance")
                        .selected_text("Change instance")
                        .show_ui(ui, |ui| {
                            for (dir, name) in &choices {
                                let selected = target
                                    .as_ref()
                                    .map(|(current, _, _)| current == dir)
                                    .unwrap_or(false);
                                if ui.selectable_label(selected, name).clicked() {
                                    self.mods_instance = Some(dir.clone());
                                    target_changed = true;
                                }
                            }
                        });
                });
            }
        });
        if target_changed {
            self.refresh_mods();
            self.mod_results.clear();
        }
        ui.add_space(12.0);

        let is_vanilla = target
            .as_ref()
            .map(|(_, _, loader)| loader == "Vanilla")
            .unwrap_or(false);
        if is_vanilla {
            egui::Frame::none()
                .fill(CARD)
                .stroke(Stroke::new(1.0_f32, accent_dim()))
                .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(
                            "This instance is Vanilla, so mods can't be installed. Create a Fabric, \
                             Quilt, NeoForge or Forge instance in New instance, or switch with Change instance.",
                        )
                        .color(TEXT)
                        .size(13.0),
                    );
                });
            ui.add_space(10.0);
        }

        // Nothing searched yet: load the most popular mods for this instance.
        if self.mod_query.trim().is_empty() && !self.mod_searching {
            if let Some((dir, _, loader)) = &target {
                let key = format!("{dir}|{}|{}", self.mod_curseforge, self.config.curseforge_key.is_empty());
                if self.mod_rec_key != key && loader != "Vanilla" {
                    self.mod_rec_key = key;
                    if !(self.mod_curseforge && self.config.curseforge_key.trim().is_empty()) {
                        self.start_mod_search(ctx.clone());
                    }
                }
            }
        }
        if self.mod_results.is_empty() {
            ui.label(
                RichText::new(if self.mod_searching {
                    "Loading mods..."
                } else if self.mod_curseforge && self.config.curseforge_key.trim().is_empty() {
                    "Add your CurseForge API key in Settings to browse CurseForge."
                } else {
                    "No mods found."
                })
                .color(MUTED)
                .size(13.0),
            );
            return;
        }
        ui.label(
            RichText::new(if self.mod_query.trim().is_empty() {
                "Recommended"
            } else {
                "Results"
            })
            .size(18.0)
            .strong(),
        );
        ui.add_space(8.0);

        let can_install = target.is_some() && !is_vanilla && !self.is_any_launch_active();
        let disabled_reason = if target.is_none() {
            "Create an instance first."
        } else if is_vanilla {
            "Vanilla instances can't load mods. Use a Fabric, Quilt, NeoForge or Forge instance."
        } else {
            "Wait for the running game or install to finish."
        };
        let mut install: Option<(String, String)> = None;
        let results = self.mod_results.clone();

        const GAP: f32 = 12.0;
        const PAD: f32 = 12.0;
        let min_w = self.config.mod_card_min_width();
        const BTN: f32 = 30.0;
        // As many square cards per row as fit; they stretch to fill the width.
        let avail = ui.available_width() - 12.0;
        let cols = (((avail + GAP) / (min_w + GAP)).floor() as usize).clamp(1, 8);
        let side = ((avail - GAP * (cols as f32 - 1.0)) / cols as f32).floor();
        ui.spacing_mut().item_spacing = Vec2::new(GAP, GAP);

        for (row_i, row) in results.chunks(cols).enumerate() {
            ui.horizontal(|ui| {
                for hit in row {
                    let installed = self
                        .installed_mods
                        .iter()
                        .any(|m| !m.project_id.is_empty() && m.project_id == hit.project_id);
                    let (rect, card) = ui.allocate_exact_size(Vec2::splat(side), Sense::hover());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let active = can_install && !installed;
                    let btn_rect = Rect::from_min_size(
                        egui::pos2(rect.right() - PAD - BTN, rect.top() + PAD),
                        Vec2::splat(BTN),
                    );
                    let btn = ui.interact(
                        btn_rect,
                        ui.id().with(("mod-dl", row_i, &hit.project_id)),
                        if active { Sense::click() } else { Sense::hover() },
                    );

                    let painter = ui.painter();
                    painter.rect_filled(
                        rect,
                        Rounding::ZERO,
                        if card.hovered() { CARD_HI } else { CARD },
                    );
                    painter.rect_stroke(rect, Rounding::ZERO, Stroke::new(1.0_f32, BORDER));

                    // Icon (or letter placeholder)
                    let icon_rect = Rect::from_min_size(rect.min + Vec2::splat(PAD), Vec2::splat(40.0));
                    let icon_tex = hit
                        .icon_url
                        .as_deref()
                        .and_then(|u| self.mod_icons.get_url(u, ctx));
                    match icon_tex {
                        Some(t) => egui::Image::new(egui::load::SizedTexture::new(
                            t.id(),
                            t.size_vec2(),
                        ))
                        .rounding(Rounding::ZERO)
                        .paint_at(ui, icon_rect),
                        None => {
                            painter.rect_filled(icon_rect, Rounding::ZERO, Color32::from_rgb(34, 30, 52));
                            painter.text(
                                icon_rect.center(),
                                Align2::CENTER_CENTER,
                                hit.title
                                    .chars()
                                    .next()
                                    .map(|c| c.to_uppercase().to_string())
                                    .unwrap_or_default(),
                                FontId::proportional(18.0),
                                accent(),
                            );
                        }
                    }

                    // Title + description
                    let text_w = side - PAD * 2.0;
                    let title = wrapped_galley(ui, &hit.title, 14.5, TEXT, text_w, 2);
                    let title_pos = egui::pos2(rect.left() + PAD, icon_rect.bottom() + 8.0);
                    let title_h = title.size().y;
                    painter.galley(title_pos, title, TEXT);
                    let desc_y = title_pos.y + title_h + 4.0;
                    let rows = ((rect.bottom() - PAD + 2.0 - desc_y) / 15.5).floor().max(0.0) as usize;
                    if rows > 0 {
                        let desc = wrapped_galley(ui, &hit.description, 12.0, MUTED, text_w, rows.min(5));
                        painter.galley(egui::pos2(title_pos.x, desc_y), desc, MUTED);
                    }

                    // Small download button
                    let (fill, ink) = if installed {
                        (Color32::from_rgb(34, 30, 52), accent())
                    } else if !can_install {
                        (Color32::from_rgb(34, 34, 40), Color32::from_rgb(92, 92, 100))
                    } else if btn.hovered() {
                        (lighten(accent_dim(), 18), Color32::WHITE)
                    } else {
                        (accent_dim(), Color32::WHITE)
                    };
                    painter.rect_filled(btn_rect, Rounding::ZERO, fill);
                    let c = btn_rect.center();
                    let stroke = Stroke::new(2.0_f32, ink);
                    if installed {
                        painter.line_segment([c + Vec2::new(-6.0, 0.0), c + Vec2::new(-2.0, 5.0)], stroke);
                        painter.line_segment([c + Vec2::new(-2.0, 5.0), c + Vec2::new(7.0, -5.0)], stroke);
                    } else {
                        painter.line_segment([c + Vec2::new(0.0, -8.0), c + Vec2::new(0.0, 3.0)], stroke);
                        painter.line_segment([c + Vec2::new(0.0, 4.0), c + Vec2::new(-5.0, -1.0)], stroke);
                        painter.line_segment([c + Vec2::new(0.0, 4.0), c + Vec2::new(5.0, -1.0)], stroke);
                        painter.line_segment([c + Vec2::new(-7.0, 8.0), c + Vec2::new(7.0, 8.0)], stroke);
                    }
                    let tip = if installed {
                        "Installed"
                    } else if !can_install {
                        disabled_reason
                    } else {
                        "Install"
                    };
                    let btn = btn.on_hover_text(tip);
                    if active {
                        btn.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
                    }
                    if active && btn.clicked() {
                        install = Some((hit.project_id.clone(), hit.title.clone()));
                    }
                }
            });
        }
        if let Some((project_id, title)) = install {
            self.start_mod_install(project_id, title, ctx.clone());
        }
    }

    // ----- New instance ------------------------------------------------

    pub(super) fn new_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        page_title(ui, "New instance");
        ui.add_space(12.0);

        let avail = ui.available_rect_before_wrap();
        let gap = 28.0;
        let right_w = 380.0_f32.min(avail.width() * 0.4);
        let left_w = avail.width() - right_w - gap;
        let left = Rect::from_min_size(avail.min, Vec2::new(left_w, 560.0));
        let right = Rect::from_min_size(
            egui::pos2(avail.left() + left_w + gap, avail.top()),
            Vec2::new(right_w, 300.0),
        );

        let mut create = false;
        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(left), |ui| {
            field_label(ui, "Name");
            ui.add_space(2.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.new_name)
                    .hint_text("My instance")
                    .margin(Vec2::new(14.0, 12.0))
                    .desired_width(left_w),
            );
            ui.add_space(14.0);
            field_label(ui, "Game version");
            ui.add_space(2.0);
            if self.versions.is_empty() {
                ui.label(
                    RichText::new(if self.loading_versions {
                        "Loading versions..."
                    } else {
                        "No versions loaded yet."
                    })
                    .color(MUTED),
                );
                if !self.loading_versions
                    && ui.add(ghost_button("Refresh")).clicked()
                {
                    self.start_refresh(ctx.clone());
                }
            } else {
                card_frame().show(ui, |ui| {
                    ui.set_width(left_w - 2.0);
                    egui::ScrollArea::vertical()
                        .max_height(236.0)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            let count = self.versions.len();
                            for i in 0..count {
                                let (rect, response) = ui.allocate_exact_size(
                                    Vec2::new(ui.available_width(), 46.0),
                                    Sense::click(),
                                );
                                let selected = self.selected_version == Some(i);
                                if selected {
                                    ui.painter()
                                        .rect_filled(rect, Rounding::ZERO, CARD_HI);
                                } else if response.hovered() {
                                    ui.painter().rect_filled(
                                        rect,
                                        Rounding::ZERO,
                                        Color32::from_rgb(24, 24, 26),
                                    );
                                }
                                // Minecraft-style grass block icon next to each version.
                                let block = Rect::from_min_size(
                                    egui::pos2(rect.left() + 8.0, rect.center().y - 10.0),
                                    Vec2::splat(20.0),
                                );
                                let painter = ui.painter();
                                painter.rect_filled(
                                    block,
                                    Rounding::ZERO,
                                    Color32::from_rgb(106, 160, 64),
                                ); // grass top
                                painter.rect_filled(
                                    Rect::from_min_max(
                                        egui::pos2(block.left(), block.center().y),
                                        egui::pos2(block.right(), block.bottom()),
                                    ),
                                    Rounding::ZERO,
                                    Color32::from_rgb(139, 119, 101),
                                ); // dirt
                                painter.rect_stroke(
                                    block,
                                    Rounding::ZERO,
                                    Stroke::new(1.0_f32, Color32::from_rgb(60, 80, 40)),
                                );
                                ui.painter().text(
                                    egui::pos2(rect.left() + 36.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    &self.versions[i].id,
                                    FontId::proportional(15.0),
                                    TEXT,
                                );
                                ui.painter().text(
                                    egui::pos2(rect.right() - 18.0, rect.center().y),
                                    Align2::RIGHT_CENTER,
                                    if i == 0 { "Latest release" } else { "Release" },
                                    FontId::proportional(13.0),
                                    MUTED,
                                );
                                if i + 1 < count {
                                    ui.painter().hline(
                                        rect.x_range(),
                                        rect.bottom(),
                                        Stroke::new(1.0_f32, BORDER),
                                    );
                                }
                                if response.clicked() {
                                    self.selected_version = Some(i);
                                }
                                response.on_hover_cursor(egui::CursorIcon::PointingHand);
                            }
                        });
                });
            }
            ui.add_space(14.0);
            field_label(ui, "Loader");
            ui.add_space(2.0);
            ui.horizontal(|ui| {
                let loaders = self.loaders.clone();
                for (i, name) in loaders.iter().enumerate() {
                    if pill(ui, name, self.selected_loader == i).clicked() {
                        self.selected_loader = i;
                        self.updates.clear();
                    }
                }
            });
        });

        ui.allocate_new_ui(egui::UiBuilder::new().max_rect(right), |ui| {
            card_frame()
                .inner_margin(egui::Margin::same(20.0))
                .show(ui, |ui| {
                    ui.set_width(right_w - 42.0);
                    ui.label(RichText::new("Summary").size(16.0));
                    ui.add_space(8.0);
                    let version = self
                        .selected_version_id()
                        .unwrap_or_else(|| "Choose a version".to_string());
                    ui.label(
                        RichText::new(format!("{} · {}", self.loader_label(), version))
                            .color(MUTED)
                            .size(14.0),
                    );
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("Memory: {}", gb_text(self.config.memory_mb)))
                            .color(MUTED)
                            .size(14.0),
                    );
                    ui.add_space(4.0);
                    let mut memory = self.config.memory_mb;
                    memory_bar(ui, &mut memory, false);
                    ui.add_space(10.0);
                    let can = !self.is_any_launch_active() && self.selected_version.is_some();
                    ui.with_layout(egui::Layout::top_down(egui::Align::Center), |ui| {
                        if ui
                            .add_enabled(
                                can,
                                primary_button("Create")
                                    .min_size(Vec2::new(ui.available_width(), 46.0)),
                            )
                            .clicked()
                        {
                            create = true;
                        }
                    });
                });
        });

        ui.allocate_rect(
            Rect::from_min_size(avail.min, Vec2::new(avail.width(), 520.0)),
            Sense::hover(),
        );
        if create {
            self.start_install(false, ctx.clone());
        }
    }

    // ----- Instance detail --------------------------------------------

    pub(super) fn instance_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(dir) = self.detail_dir.clone() else {
            self.page = Page::Library;
            return;
        };
        let Some(inst) = self.instances.iter().find(|i| i.dir == dir).cloned() else {
            self.page = Page::Library;
            return;
        };
        if self.mods_instance.as_deref() != Some(dir.as_str()) {
            self.mods_instance = Some(dir.clone());
            self.refresh_mods();
        }

        let (back_rect, back) = ui.allocate_exact_size(Vec2::new(90.0, 22.0), Sense::click());
        let back_color = if back.hovered() { TEXT } else { MUTED };
        {
            let c = egui::pos2(back_rect.left() + 7.0, back_rect.center().y);
            let stroke = Stroke::new(1.4_f32, back_color);
            let painter = ui.painter();
            painter.line_segment([egui::pos2(c.x - 6.0, c.y), egui::pos2(c.x + 6.0, c.y)], stroke);
            painter.line_segment([egui::pos2(c.x - 6.0, c.y), egui::pos2(c.x - 2.0, c.y - 4.0)], stroke);
            painter.line_segment([egui::pos2(c.x - 6.0, c.y), egui::pos2(c.x - 2.0, c.y + 4.0)], stroke);
            painter.text(
                egui::pos2(back_rect.left() + 22.0, back_rect.center().y),
                Align2::LEFT_CENTER,
                "Library",
                FontId::proportional(14.0),
                back_color,
            );
        }
        if back.clicked() {
            self.page = Page::Library;
            return;
        }
        back.on_hover_cursor(egui::CursorIcon::PointingHand);
        ui.add_space(8.0);

        self.art.request(&inst.mc_version, ctx);
        if let Some(tex) = self.art.get(&inst.mc_version) {
            let (banner, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), 120.0),
                Sense::hover(),
            );
            crate::art::paint_cover(ui, tex, banner);
            scrim(ui, banner, 30);
            ui.painter()
                .rect_stroke(banner, Rounding::ZERO, Stroke::new(1.0_f32, BORDER));
            ui.add_space(14.0);
        }

        let mut play = false;
        let mut folder = false;
        let loader = if inst.loader.is_empty() { "Vanilla".to_string() } else { inst.loader.clone() };
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(&inst.name).size(28.0).strong());
                ui.label(
                    RichText::new(format!(
                        "{} · {} · {} mods",
                        loader,
                        inst.mc_version,
                        self.installed_mods.len()
                    ))
                    .color(MUTED)
                    .size(14.0),
                );
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !self.is_any_launch_active(),
                        primary_button("Play").min_size(Vec2::new(84.0, 42.0)),
                    )
                    .clicked()
                {
                    play = true;
                }
                if ui
                    .add(ghost_button("Folder").min_size(Vec2::new(0.0, 42.0)))
                    .clicked()
                {
                    folder = true;
                }
            });
        });
        ui.add_space(10.0);

        ui.horizontal(|ui| {
            for (tab, label) in [
                (DetailTab::Mods, "Mods"),
                (DetailTab::Worlds, "Worlds"),
                (DetailTab::Logs, "Logs"),
                (DetailTab::Settings, "Settings"),
            ] {
                if pill(ui, label, self.detail_tab == tab).clicked() {
                    self.detail_tab = tab;
                }
            }
        });
        ui.add_space(10.0);

        let instance_path = launch::instance_dir(&dir).ok();
        match self.detail_tab {
            DetailTab::Mods => self.detail_mods(ui, ctx, instance_path.as_deref()),
            DetailTab::Worlds => {
                let worlds: Vec<String> = instance_path
                    .as_ref()
                    .and_then(|p| std::fs::read_dir(p.join("saves")).ok())
                    .map(|entries| {
                        let mut names: Vec<String> = entries
                            .filter_map(|e| e.ok())
                            .filter(|e| e.path().is_dir())
                            .map(|e| e.file_name().to_string_lossy().to_string())
                            .collect();
                        names.sort();
                        names
                    })
                    .unwrap_or_default();
                if worlds.is_empty() {
                    ui.label(RichText::new("No worlds yet. Play once to create one.").color(MUTED));
                } else {
                    card_frame().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 0.0;
                        let count = worlds.len();
                        for (i, name) in worlds.iter().enumerate() {
                            let row = egui::Frame::none()
                                .inner_margin(egui::Margin::symmetric(18.0, 14.0))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(RichText::new(name).size(15.0));
                                });
                            if i + 1 < count {
                                let r = row.response.rect;
                                ui.painter()
                                    .hline(r.x_range(), r.bottom(), Stroke::new(1.0_f32, BORDER));
                            }
                        }
                    });
                }
            }
            DetailTab::Logs => {
                let text = instance_path
                    .as_ref()
                    .and_then(|p| std::fs::read_to_string(p.join("logs").join("latest.log")).ok())
                    .map(|text| {
                        let lines: Vec<&str> = text.lines().collect();
                        let start = lines.len().saturating_sub(200);
                        lines[start..].join("\n")
                    })
                    .unwrap_or_else(|| "No log yet. Launch the game to create one.".to_string());
                card_frame()
                    .inner_margin(egui::Margin::same(14.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        egui::ScrollArea::both()
                            .max_height(380.0)
                            .stick_to_bottom(true)
                            .show(ui, |ui| {
                                ui.label(RichText::new(text).monospace().size(12.0).color(MUTED));
                            });
                    });
            }
            DetailTab::Settings => {
                // Load this instance's metadata once; used by the Rename and
                // Apply overrides buttons below.
                let meta_path = instance_path
                    .as_ref()
                    .map(|p| p.join("nebula-instance.json"));
                let meta = meta_path
                    .as_ref()
                    .and_then(|p| std::fs::read_to_string(p).ok())
                    .and_then(|t| serde_json::from_str::<instance::InstanceMeta>(&t).ok());

                // Populate the override editor from this instance's metadata once,
                // when the detail page opens for a (new) instance.
                if self.rename_dir.as_deref() != Some(dir.as_str()) {
                    self.rename_dir = Some(dir.clone());
                    self.rename_text = inst.name.clone();
                    self.inst_java = meta
                        .as_ref()
                        .and_then(|m| m.java_path.as_deref())
                        .unwrap_or(&self.config.java_path)
                        .to_string();
                    self.inst_memory = meta
                        .as_ref()
                        .and_then(|m| m.memory_mb)
                        .unwrap_or(self.config.memory_mb);
                }

                card_frame()
                    .inner_margin(egui::Margin::same(20.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new("Identity").color(MUTED).size(11.0).strong());
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Name").color(MUTED).size(13.0));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.rename_text)
                                    .desired_width(220.0),
                            );
                            if ui
                                .add_enabled(
                                    !self.is_any_launch_active() && self.rename_text.trim() != inst.name,
                                    primary_button("Rename").small(),
                                )
                                .clicked()
                            {
                                let mut m = meta
                                    .as_ref()
                                    .cloned()
                                    .unwrap_or_else(|| instance::InstanceMeta {
                                        name: inst.name.clone(),
                                        mc_version: inst.mc_version.clone(),
                                        loader: inst.loader.clone(),
                                        loader_version: inst.loader_version.clone(),
                                        modpack: inst.modpack.clone(),
                                        version_url: inst.version_url.clone(),
                                        java_path: None,
                                        memory_mb: None,
                                    });
                                m.name = self.rename_text.trim().to_string();
                                if let Some(path) = &instance_path {
                                    let _ = instance::save(path, &m);
                                }
                                self.instances = scan_instances();
                                self.status = "Instance renamed.".to_string();
                            }
                        });
                        ui.add_space(10.0);

                        ui.label(RichText::new("Launch overrides").color(MUTED).size(11.0).strong());
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Java executable").color(MUTED).size(13.0));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.inst_java)
                                    .desired_width(260.0)
                                    .hint_text("e.g. /usr/lib/jvm/java-21/bin/java"),
                            );
                            ui.label(
                                RichText::new("Leave empty to use the global setting.")
                                    .color(MUTED)
                                    .size(10.5),
                            );
                        });
                        ui.add_space(6.0);
                        ui.label(RichText::new("Memory").color(MUTED).size(13.0));
                        let mut changed = memory_bar(ui, &mut self.inst_memory, true);
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!(
                                "{} ({} GB)",
                                self.inst_memory,
                                self.inst_memory / 1024
                            ))
                            .size(12.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add(
                                        ghost_button("Reset").small(),
                                    )
                                    .clicked()
                                {
                                    self.inst_java = self.config.java_path.clone();
                                    self.inst_memory = self.config.memory_mb;
                                    changed = true;
                                }
                            });
                        });
                        ui.add_space(8.0);
                        if changed
                            && ui
                                .add_enabled(
                                    !self.is_any_launch_active(),
                                    primary_button("Apply overrides"),
                                )
                                .clicked()
                            {
                                let mut m = meta
                                    .as_ref()
                                    .cloned()
                                    .unwrap_or_else(|| instance::InstanceMeta {
                                        name: inst.name.clone(),
                                        mc_version: inst.mc_version.clone(),
                                        loader: inst.loader.clone(),
                                        loader_version: inst.loader_version.clone(),
                                        modpack: inst.modpack.clone(),
                                        version_url: inst.version_url.clone(),
                                        java_path: None,
                                        memory_mb: None,
                                    });
                                m.java_path = if self.inst_java.trim().is_empty() {
                                    None
                                } else {
                                    Some(self.inst_java.trim().to_string())
                                };
                                m.memory_mb = Some(self.inst_memory);
                                if let Some(path) = &instance_path {
                                    if let Err(e) = instance::save(path, &m) {
                                        self.status = format!("Failed to save overrides: {e:#}");
                                    } else {
                                        self.instances = scan_instances();
                                        self.status = "Instance overrides saved.".to_string();
                                    }
                                }
                            }
                        ui.add_space(10.0);
                        ui.label(RichText::new("Danger zone").color(MUTED).size(11.0).strong());
                        ui.add_space(4.0);
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Delete instance").color(Color32::from_rgb(240, 120, 120)))
                                    .fill(Color32::from_rgba_unmultiplied(240, 120, 120, 25))
                                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(240, 120, 120)))
                                    .rounding(Rounding::ZERO)
                                    .min_size(Vec2::new(0.0, 34.0)),
                            )
                            .clicked()
                        {
                            self.delete_dir = Some(dir.clone());
                        }
                        ui.small(
                            "Deleting removes the instance folder and all of its worlds, mods, and configs.",
                        );
                    });
            }
        }

        if play {
            self.start_instance(dir.clone(), ctx.clone());
        }
        if folder {
            if let Some(path) = &instance_path {
                open_path(path);
            }
        }
    }

    fn detail_mods(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, path: Option<&std::path::Path>) {
        if self.installed_mods.is_empty() {
            ui.label(
                RichText::new("No mods installed. Use Browse mods to add some.")
                    .color(MUTED)
                    .size(13.0),
            );
            return;
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{} mods", self.installed_mods.len()))
                    .color(MUTED)
                    .size(13.0),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(!self.checking_updates, ghost_button("Check updates").min_size(Vec2::new(0.0, 30.0)))
                    .clicked()
                {
                    self.start_update_check(ctx.clone());
                }
                if self.checking_updates {
                    ui.spinner();
                }
            });
        });
        ui.add_space(6.0);

        let mods = self.installed_mods.clone();
        let mut toggle_req: Option<(String, bool)> = None;
        let mut remove: Option<String> = None;
        let mut update: Option<(String, String)> = None;
        let gap = 14.0;
        let card_h = 132.0;
        let min_w = 250.0;
        let avail = ui.available_width();
        let cols = (((avail + gap) / (min_w + gap)).floor() as usize).max(1);
        let card_w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;
        let instance_dir_path = path.map(|p| p.to_path_buf());

        for chunk in mods.chunks(cols) {
            let (_, row_rect) = ui.allocate_space(Vec2::new(avail, card_h));
            for (c, entry) in chunk.iter().enumerate() {
                let rect = Rect::from_min_size(
                    egui::pos2(row_rect.left() + c as f32 * (card_w + gap), row_rect.top()),
                    Vec2::new(card_w, card_h),
                );
                let mut enabled = !entry.file.ends_with(".disabled");
                let (tex, jar_name, jar_version) = match &instance_dir_path {
                    Some(p) => self.mod_icons.get(p, &entry.file, &entry.project_id, ctx),
                    None => (None, None, None),
                };
                let local = entry.project_id.is_empty();
                let title = if !local && !entry.name.is_empty() {
                    entry.name.clone()
                } else {
                    jar_name.clone().unwrap_or_else(|| {
                        entry
                            .name
                            .trim_end_matches(".disabled")
                            .trim_end_matches(".jar")
                            .to_string()
                    })
                };
                let version = if !entry.version_number.is_empty() {
                    entry.version_number.clone()
                } else {
                    jar_version.unwrap_or_default()
                };
                let source = if local {
                    "Local"
                } else if entry.project_id.starts_with(crate::curseforge::ID_PREFIX) {
                    "CurseForge"
                } else {
                    "Modrinth"
                };
                let update_number = self
                    .updates
                    .iter()
                    .find(|(project, _)| project == &entry.project_id)
                    .map(|(_, info)| info.version_number.clone());

                let hovered = ui.rect_contains_pointer(rect);
                ui.painter().add(egui::epaint::Shadow {
                    offset: Vec2::new(0.0, 6.0),
                    blur: 16.0,
                    spread: 0.0,
                    color: Color32::from_black_alpha(60),
                }.as_shape(rect, Rounding::ZERO));
                ui.painter().rect_filled(
                    rect,
                    Rounding::ZERO,
                    if hovered { CARD_HI } else { CARD },
                );
                ui.painter()
                    .rect_stroke(rect, Rounding::ZERO, Stroke::new(1.0_f32, BORDER));

                // Icon
                let icon_rect = Rect::from_min_size(
                    rect.min + Vec2::new(16.0, 16.0),
                    Vec2::splat(52.0),
                );
                match &tex {
                    Some(t) => {
                        let tint = if enabled { Color32::WHITE } else { Color32::from_white_alpha(90) };
                        egui::Image::new(egui::load::SizedTexture::new(t.id(), t.size_vec2()))
                            .rounding(Rounding::ZERO)
                            .tint(tint)
                            .paint_at(ui, icon_rect);
                    }
                    None => {
                        ui.painter()
                            .rect_filled(icon_rect, Rounding::ZERO, Color32::from_rgb(34, 30, 52));
                        ui.painter().rect_stroke(
                            icon_rect,
                            Rounding::ZERO,
                            Stroke::new(1.0_f32, BORDER),
                        );
                        let letter = title
                            .chars()
                            .find(|ch| ch.is_alphanumeric())
                            .map(|ch| ch.to_uppercase().to_string())
                            .unwrap_or_else(|| "?".to_string());
                        ui.painter().text(
                            icon_rect.center(),
                            Align2::CENTER_CENTER,
                            letter,
                            FontId::proportional(22.0),
                            if enabled { accent() } else { MUTED },
                        );
                    }
                }

                // Texts
                let text_x = icon_rect.right() + 12.0;
                let text_w = (rect.right() - 16.0 - text_x).max(40.0);
                let name_color = if enabled { TEXT } else { MUTED };
                let name_galley = fit_text(ui, &title, 15.0, name_color, text_w);
                ui.painter()
                    .galley(egui::pos2(text_x, rect.top() + 18.0), name_galley, name_color);
                let sub = if version.is_empty() {
                    source.to_string()
                } else {
                    format!("{source} · {version}")
                };
                let sub_galley = fit_text(ui, &sub, 12.5, MUTED, text_w);
                ui.painter()
                    .galley(egui::pos2(text_x, rect.top() + 42.0), sub_galley, MUTED);
                if let Some(number) = &update_number {
                    let g = fit_text(ui, &format!("new: {number}"), 12.0, accent(), text_w);
                    ui.painter().galley(egui::pos2(text_x, rect.top() + 60.0), g, accent());
                }

                // Bottom row: Remove (left), Update + toggle (right)
                let bottom = rect.bottom() - 16.0;
                let toggle_rect = Rect::from_min_size(
                    egui::pos2(rect.right() - 16.0 - 40.0, bottom - 22.0),
                    Vec2::new(40.0, 22.0),
                );
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(toggle_rect), |ui| {
                    if toggle(ui, &mut enabled).changed() {
                        toggle_req = Some((entry.file.clone(), enabled));
                    }
                });
                let remove_rect = Rect::from_min_size(
                    egui::pos2(rect.left() + 16.0, bottom - 22.0),
                    Vec2::new(70.0, 22.0),
                );
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(remove_rect), |ui| {
                    if ui
                        .add(egui::Button::new(RichText::new("Remove").color(MUTED).size(12.5)).frame(false))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                    {
                        remove = Some(entry.file.clone());
                    }
                });
                if update_number.is_some() {
                    let update_rect = Rect::from_min_size(
                        egui::pos2(toggle_rect.left() - 10.0 - 72.0, bottom - 26.0),
                        Vec2::new(72.0, 28.0),
                    );
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(update_rect), |ui| {
                        if ui
                            .add(ghost_button("Update").min_size(Vec2::new(72.0, 28.0)))
                            .clicked()
                        {
                            update = Some((entry.project_id.clone(), entry.name.clone()));
                        }
                    });
                }
            }
            ui.add_space(gap);
        }

        if let Some((file, enabled)) = toggle_req {
            if let Some(path) = path {
                match modrinth::set_mod_enabled(path, &file, enabled) {
                    Ok(_) => self.refresh_mods(),
                    Err(e) => self.status = format!("Could not change {file}: {e:#}"),
                }
            }
        }
        if let Some(file) = remove {
            self.remove_mod(&file);
        }
        if let Some((project_id, name)) = update {
            self.start_mod_install(project_id, name, ctx.clone());
        }
    }

    // ----- Settings ----------------------------------------------------

    pub(super) fn settings_ui(&mut self, ui: &mut egui::Ui) {
        let before = self.config.clone();
        page_title(ui, "Settings");
        ui.add_space(12.0);

        let mut sign_in = false;
        let mut sign_out = false;
        let mut add_offline = false;
        card_frame()
            .inner_margin(egui::Margin::symmetric(20.0, 16.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover());
                    let initial = self
                        .session
                        .as_ref()
                        .and_then(|s| s.name.chars().next())
                        .map(|c| c.to_uppercase().to_string())
                        .unwrap_or_else(|| "?".to_string());
                    paint_head(ui, &self.head, rect, &initial);
                    ui.vertical(|ui| {
                        match &self.session {
                            Some(session) => {
                                ui.label(RichText::new(&session.name).size(15.0));
                                ui.label(
                                    RichText::new(if session.offline {
                                        "Offline account"
                                    } else {
                                        "Microsoft account"
                                    })
                                    .color(MUTED)
                                    .size(13.0),
                                );
                            }
                            None => {
                                ui.label(RichText::new("Not signed in").size(15.0));
                                ui.label(
                                    RichText::new("Sign in to play with your own profile")
                                        .color(MUTED)
                                        .size(13.0),
                                );
                            }
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if self.session.is_some() {
                            if ui.add(ghost_button("Remove").min_size(Vec2::new(0.0, 40.0))).clicked() {
                                sign_out = true;
                            }
                            if ui.add(ghost_button("Add offline").min_size(Vec2::new(0.0, 40.0))).clicked() {
                                add_offline = true;
                            }
                            if ui.add(ghost_button("Add Microsoft").min_size(Vec2::new(0.0, 40.0))).clicked() {
                                sign_in = true;
                            }
                        } else if self.auth_rx.is_some() {
                            ui.spinner();
                        } else {
                            if ui.add(ghost_button("Offline").min_size(Vec2::new(0.0, 40.0))).clicked() {
                                add_offline = true;
                            }
                            if ui.add(primary_button("Sign in").min_size(Vec2::new(0.0, 40.0))).clicked() {
                                sign_in = true;
                            }
                        }
                    });
                });
            });
        if sign_in && self.auth_rx.is_none() {
            self.start_sign_in();
        }
        if sign_out {
            self.sign_out();
        }
        if add_offline {
            self.open_offline_dialog();
        }

        // ----- Appearance ---------------------------------------------
        section_title(ui, "Appearance");
        field_label(ui, "Accent colour");
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            for (name, rgb, _) in config::ACCENT_PRESETS.iter() {
                let (rect, resp) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::click());
                ui.painter()
                    .rect_filled(rect, Rounding::ZERO, Color32::from_rgb(rgb[0], rgb[1], rgb[2]));
                if self.config.accent == *name {
                    ui.painter().rect_stroke(
                        rect.expand(3.0),
                        Rounding::ZERO,
                        Stroke::new(2.0_f32, TEXT),
                    );
                }
                if resp.clicked() {
                    self.config.accent = name.to_string();
                }
                resp.on_hover_text(*name)
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
            }
            let custom = self.config.accent == "Custom";
            let mut c = self.config.accent_custom;
            if ui.color_edit_button_srgb(&mut c).changed() {
                self.config.accent_custom = c;
                self.config.accent = "Custom".to_string();
            }
            ui.label(
                RichText::new("Custom")
                    .size(12.5)
                    .color(if custom { TEXT } else { MUTED }),
            );
        });

        ui.add_space(14.0);
        field_label(ui, "Interface scale");
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for step in config::SCALE_STEPS {
                let selected = (self.config.ui_scale - step).abs() < 0.01;
                if pill(ui, &format!("{:.0}%", step * 100.0), selected).clicked() {
                    self.config.ui_scale = step;
                }
            }
        });

        ui.add_space(14.0);
        field_label(ui, "Mod card size");
        ui.add_space(2.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for size in ["Small", "Medium", "Large"] {
                if pill(ui, size, self.config.mod_card_size == size).clicked() {
                    self.config.mod_card_size = size.to_string();
                }
            }
        });

        ui.add_space(16.0);
        setting_toggle(ui, "Background glow", &mut self.config.show_background);
        ui.add_space(6.0);
        setting_toggle(ui, "Minecraft version cover art", &mut self.config.show_cover_art);
        ui.add_space(12.0);
        if ui
            .add(ghost_button("Reset appearance").min_size(Vec2::new(0.0, 34.0)))
            .clicked()
        {
            self.config.reset_appearance();
        }

        // ----- Game ---------------------------------------------------
        section_title(ui, "Game");
        field_label(ui, "Java path");
        ui.add_space(2.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.config.java_path)
                .hint_text("Auto-detect")
                .margin(Vec2::new(14.0, 12.0))
                .desired_width(f32::INFINITY),
        );

        ui.add_space(16.0);
        field_label(
            ui,
            &format!("Default memory · {}", gb_text(self.config.memory_mb)),
        );
        ui.add_space(2.0);
        let mut memory = self.config.memory_mb;
        if memory_bar(ui, &mut memory, true) {
            self.config.memory_mb = memory;
        }

        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 16.0;
            ui.vertical(|ui| {
                field_label(ui, "Window width");
                ui.add_space(2.0);
                ui.add(egui::DragValue::new(&mut self.config.window_width).range(320..=7680));
            });
            ui.vertical(|ui| {
                field_label(ui, "Window height");
                ui.add_space(2.0);
                ui.add(egui::DragValue::new(&mut self.config.window_height).range(240..=4320));
            });
        });

        ui.add_space(16.0);
        setting_toggle(
            ui,
            "Close launcher when game starts",
            &mut self.config.close_after_launch,
        );

        // ----- Services -----------------------------------------------
        section_title(ui, "Services");
        field_label(ui, "CurseForge API key");
        ui.add_space(2.0);
        ui.add(
            egui::TextEdit::singleline(&mut self.config.curseforge_key)
                .password(true)
                .hint_text("Optional, from console.curseforge.com")
                .margin(Vec2::new(14.0, 12.0))
                .desired_width(f32::INFINITY),
        );
        ui.add_space(8.0);

        if before != self.config {
            if let Err(e) = self.config.save() {
                self.status = format!("Failed to save settings: {e:#}");
            }
        }
    }

    // ----- Sign-in popup ----------------------------------------------

    pub(super) fn offline_window(&mut self, ctx: &egui::Context) {
        if !self.offline_open {
            return;
        }
        let mut add = false;
        let mut cancel = false;
        egui::Window::new("Add offline account")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(340.0);
                ui.label(
                    RichText::new(
                        "Play without a Microsoft account. Works in singleplayer and on \
                         offline-mode servers only.",
                    )
                    .color(MUTED)
                    .size(12.0),
                );
                ui.add_space(8.0);
                let edit = ui.add(
                    egui::TextEdit::singleline(&mut self.offline_name)
                        .hint_text("Username (3-16 letters, numbers, _)")
                        .margin(Vec2::new(14.0, 12.0))
                        .char_limit(16)
                        .desired_width(f32::INFINITY),
                );
                if self.offline_fresh {
                    edit.request_focus();
                    self.offline_fresh = false;
                }
                if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    add = true;
                }
                if !self.offline_err.is_empty() {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(&self.offline_err)
                            .color(Color32::from_rgb(240, 120, 120))
                            .size(12.5),
                    );
                }
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.add(primary_button("Add").min_size(Vec2::new(84.0, 36.0))).clicked() {
                        add = true;
                    }
                    if ui.add(ghost_button("Cancel").min_size(Vec2::new(0.0, 36.0))).clicked() {
                        cancel = true;
                    }
                });
            });
        if add {
            self.add_offline_account();
        }
        if cancel {
            self.offline_open = false;
        }
    }

    pub(super) fn auth_window(&mut self, ctx: &egui::Context) {
        let Some(info) = &self.auth_pending else {
            return;
        };
        egui::Window::new("Sign in to Microsoft")
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.set_width(340.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label("Open");
                    ui.hyperlink_to(&info.verification_uri, &info.verification_uri);
                    ui.label("and enter this code:");
                });
                ui.add_space(6.0);
                ui.label(RichText::new(&info.user_code).monospace().size(26.0).strong());
                ui.add_space(6.0);
                ui.label(RichText::new(&info.message).color(MUTED).size(12.0));
            });
    }

    // ----- Launch screen ----------------------------------------------

}
