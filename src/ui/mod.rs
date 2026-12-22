//! Nebula UI: sidebar, Home, Browse mods, New instance, Instance
//! detail, Settings and the launch screen.

use super::*;

mod blackhole;
pub(crate) use blackhole::{icon_rgba, BlackHole, LOGO};
mod detail;
mod help;
mod intro;
mod logs;
pub(crate) mod motion;
pub(crate) use logs::LogState;
mod mods;
mod new_instance;
mod onboarding;
mod packs;
mod play;
mod popups;
mod project;
pub(crate) use project::ProjectView;
mod settings;
mod sidebar;
mod topbar;
mod skin_model;
mod skins;
pub(crate) use skins::SkinState;
mod screenshots;
pub(crate) use screenshots::ShotState;
mod servers;
pub(crate) use servers::ServerState;
mod worlds;
pub(crate) use worlds::WorldState;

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

/// The black hole logo in the current accent colour, filling `rect`.
fn brand_icon(ui: &egui::Ui, rect: Rect) {
    let id = egui::Id::new(("brand-logo", accent(), accent_dim()));
    let tex = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let tex = ui.ctx().load_texture("brand-logo", blackhole::logo(), egui::TextureOptions::NEAREST);
        ui.ctx().data_mut(|d| d.insert_temp(id, tex.clone()));
        tex
    });
    let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
    ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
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

/// Runs `add` in a copy of the available area shifted sideways by `dx`.
/// Always wraps, so widget ids stay the same while the slide runs.
pub(crate) fn slide_in<R>(ui: &mut egui::Ui, dx: f32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let rect = ui.available_rect_before_wrap().translate(Vec2::new(dx, 0.0));
    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(rect), add).inner
}

/// Card fill that fades between `CARD` and `CARD_HI` while hovering.
fn hover_fill(ui: &egui::Ui, id: egui::Id, hovered: bool) -> Color32 {
    let t = ui.ctx().animate_bool_with_time(id, hovered, 0.12);
    let mix = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        mix(CARD.r(), CARD_HI.r()),
        mix(CARD.g(), CARD_HI.g()),
        mix(CARD.b(), CARD_HI.b()),
        mix(CARD.a(), CARD_HI.a()),
    )
}

fn section_title(ui: &mut egui::Ui, text: &str) {
    motion::section_next(ui, text);
    ui.add_space(26.0);
    ui.horizontal(|ui| {
        let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, 18.0), Sense::hover());
        ui.painter().rect_filled(bar, Rounding::ZERO, accent());
        ui.add_space(4.0);
        ui.label(RichText::new(text).size(18.0).strong());
    });
    ui.add_space(8.0);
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
    motion::section_next(ui, text);
    ui.label(RichText::new(text).size(30.0).strong());
}

fn field_label(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text.to_uppercase()).color(MUTED).size(11.5).strong());
}

fn pill(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let text = RichText::new(label)
        .size(13.5)
        .color(if selected { TEXT } else { MUTED });
    ui.add(
        egui::Button::new(text)
            .fill(if selected { CARD_HI } else { Color32::TRANSPARENT })
            .stroke(if selected { Stroke::new(1.0_f32, accent_dim()) } else { Stroke::NONE })
            .rounding(Rounding::ZERO)
            .min_size(Vec2::new(0.0, 34.0)),
    )
}

/// Small line trash icon button; turns red on hover.
fn trash_button(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(24.0, 22.0), Sense::click());
    let color = if resp.hovered() {
        Color32::from_rgb(220, 90, 90)
    } else {
        MUTED
    };
    let stroke = Stroke::new(1.5_f32, color);
    let c = rect.center();
    let at = |x: f32, y: f32| c + Vec2::new(x, y);
    let painter = ui.painter();
    let line = |a: egui::Pos2, b: egui::Pos2| painter.line_segment([a, b], stroke);
    line(at(-7.0, -4.0), at(7.0, -4.0));
    line(at(-2.5, -4.0), at(-2.5, -7.0));
    line(at(-2.5, -7.0), at(2.5, -7.0));
    line(at(2.5, -7.0), at(2.5, -4.0));
    line(at(-5.0, -4.0), at(-4.0, 7.0));
    line(at(-4.0, 7.0), at(4.0, 7.0));
    line(at(4.0, 7.0), at(5.0, -4.0));
    line(at(-1.6, -1.0), at(-1.6, 4.0));
    line(at(1.6, -1.0), at(1.6, 4.0));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
}

fn update_button(ui: &mut egui::Ui, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(24.0, 22.0), Sense::click());
    let color = if resp.hovered() { TEXT } else { accent() };
    let stroke = Stroke::new(1.5_f32, color);
    let c = rect.center();
    let at = |x: f32, y: f32| c + Vec2::new(x, y);
    let painter = ui.painter();
    let line = |a: egui::Pos2, b: egui::Pos2| painter.line_segment([a, b], stroke);
    // Download arrow over a tray.
    line(at(0.0, -7.0), at(0.0, 2.0));
    line(at(-4.0, -2.0), at(0.0, 2.0));
    line(at(4.0, -2.0), at(0.0, 2.0));
    line(at(-6.0, 3.0), at(-6.0, 7.0));
    line(at(-6.0, 7.0), at(6.0, 7.0));
    line(at(6.0, 7.0), at(6.0, 3.0));
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tip)
}

fn toggle(ui: &mut egui::Ui, on: &mut bool) -> egui::Response {
    let (rect, mut response) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let t = ui.ctx().animate_bool_with_time_and_easing(
        response.id,
        *on,
        0.2,
        egui::emath::easing::cubic_out,
    );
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
    pub(crate) fn paint_ambient(&mut self, ctx: &egui::Context) {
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

    pub(crate) fn ensure_topo(&mut self, ctx: &egui::Context) {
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

    pub(crate) fn paint_topo(&self, ui: &egui::Ui, rect: Rect) {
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

    pub(crate) fn open_detail(&mut self, dir: String) {
        self.detail_dir = Some(dir.clone());
        self.mods_instance = Some(dir);
        self.detail_tab = DetailTab::Mods;
        self.page = Page::Instance;
        self.refresh_mods();
    }
}
