//! The pixel-art black hole: the brand logo, and an optional animation that
//! pulls the screen in while an instance starts and stays until the game window
//! opens. To drop only the animation, remove its hooks (`start_instance`,
//! `update`, the launch events, the Settings toggle), `Config::launch_animation`
//! and the overlay code; keep the renderer for the logo.

use super::*;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

const SIZE: usize = 120;
pub(crate) const LOGO: usize = 32;
const GROW: f32 = 1.4;
const OUT: f32 = 0.8;
/// Length of the ending when the window is pulled in with it.
const OUT_WARP: f32 = 2.1;
/// Share of the ending the window needs to fall in; the hole closes after.
const SINK_END: f32 = 0.85;
/// Turn in radians the middle of the window picks up while it falls; low keeps
/// the fall nearly straight.
const TWIST: f32 = 0.7;
/// How much later the edge of the window starts to fall than its centre.
const LAG: f32 = 0.9;
/// Cells of the mesh the frozen window is drawn on.
const GRID_X: usize = 64;
const GRID_Y: usize = 40;
const MIN_HOLD: f32 = 2.2;
const HOLE: f32 = 0.2;
/// Longest wait for the game window after the process has started.
const MAX_WAIT: f64 = 120.0;
/// Log lines the game writes once its window is up.
const WINDOW_LINES: [&str; 2] = ["Reloading ResourceManager", "Sound engine started"];

const BAYER: [[f32; 4]; 4] = [
    [0.0, 8.0, 2.0, 10.0],
    [12.0, 4.0, 14.0, 6.0],
    [3.0, 11.0, 1.0, 9.0],
    [15.0, 7.0, 13.0, 5.0],
];

pub(crate) struct BlackHole {
    launch_id: u64,
    start: f64,
    last: f64,
    end: Option<f64>,
    flow: f32,
    spin: f32,
    log: PathBuf,
    since: SystemTime,
    spawned: Option<f64>,
    checked: f64,
    ready: bool,
    /// The launcher as it looked when the launch began, for the ending.
    shot: Option<egui::TextureHandle>,
    shot_asked: bool,
    /// The ending pulls `shot` in; without it the hole only shrinks.
    warp: bool,
}

impl BlackHole {
    pub(crate) fn new(launch_id: u64, now: f64, game_dir: PathBuf) -> Self {
        Self {
            launch_id,
            start: now,
            last: now,
            end: None,
            flow: 0.0,
            spin: 0.0,
            log: game_dir.join("logs").join("latest.log"),
            since: SystemTime::now(),
            spawned: None,
            checked: 0.0,
            ready: false,
            shot: None,
            shot_asked: false,
            warp: false,
        }
    }
}

/// True once this run's log shows that the game window is open.
fn window_open(log: &Path, since: SystemTime) -> bool {
    let Ok(file) = std::fs::File::open(log) else { return false };
    // A log left over from an earlier run is older than this launch.
    if !file.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= since) {
        return false;
    }
    let mut bytes = Vec::new();
    if file.take(2 * 1024 * 1024).read_to_end(&mut bytes).is_err() {
        return false;
    }
    let text = String::from_utf8_lossy(&bytes);
    WINDOW_LINES.iter().any(|line| text.contains(line))
}

fn mix(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

fn rnd(seed: u32, k: u32) -> f32 {
    (mix(seed.wrapping_add(k.wrapping_mul(0x9e37_79b9))) >> 8) as f32 / 16_777_216.0
}

fn scaled(c: Color32, k: f32) -> Color32 {
    Color32::from_rgb((c.r() as f32 * k) as u8, (c.g() as f32 * k) as u8, (c.b() as f32 * k) as u8)
}

/// Dark violet, accent, then hot white towards the centre.
fn ramp(i: f32, acc: Color32, dim: Color32) -> Color32 {
    let hot = Color32::from_rgb(255, 226, 196);
    let stops = [(0.0, scaled(dim, 0.3)), (0.35, dim), (0.65, acc), (0.85, hot), (1.0, Color32::WHITE)];
    for w in stops.windows(2) {
        let (a, b) = (w[0], w[1]);
        if i <= b.0 {
            return lerp_color(a.1, b.1, (i - a.0) / (b.0 - a.0));
        }
    }
    Color32::WHITE
}

/// The still black hole used as the brand icon, `LOGO` pixels square.
pub(crate) fn logo() -> egui::ColorImage {
    render(LOGO, 1.0, 1.2, None)
}

/// The logo on a dark square, upscaled by `scale`, as RGBA bytes.
pub(crate) fn icon_rgba(scale: usize) -> Vec<u8> {
    const BG: [u8; 3] = [12, 8, 24];
    let logo = logo();
    let size = LOGO * scale;
    let mut rgba = Vec::with_capacity(size * size * 4);
    for y in 0..size {
        for x in 0..size {
            let c = logo.pixels[y / scale * LOGO + x / scale];
            // `Color32` is premultiplied by its alpha.
            let k = 1.0 - c.a() as f32 / 255.0;
            let over = |v: u8, b: u8| (v as f32 + b as f32 * k).min(255.0) as u8;
            rgba.extend([over(c.r(), BG[0]), over(c.g(), BG[1]), over(c.b(), BG[2]), 255]);
        }
    }
    rgba
}

/// `flow` moves the falling particles; `None` leaves them out.
#[allow(non_snake_case)]
fn render(W: usize, scale: f32, spin: f32, flow: Option<f32>) -> egui::ColorImage {
    let mut px = vec![Color32::TRANSPARENT; W * W];
    if scale < 0.02 {
        return egui::ColorImage { size: [W, W], pixels: px };
    }
    let (acc, dim) = (accent(), accent_dim());
    let half = W as f32 / 2.0;
    for py in 0..W {
        for pxl in 0..W {
            let u = ((pxl as f32 + 0.5 - half) / half) / scale;
            let v = ((py as f32 + 0.5 - half) / half) / scale;
            let r = (u * u + v * v).sqrt();
            let vf = v / 0.30;
            let d = (u * u + vf * vf).sqrt();
            let bayer = if flow.is_some() { BAYER[py % 4][pxl % 4] / 16.0 - 0.5 } else { 0.5 };

            let mut disk = 0.0_f32;
            if d > 0.26 && d < 1.0 && (v >= 0.0 || r > HOLE * 1.02) {
                let ang = vf.atan2(u) - spin / d.sqrt();
                let s = 0.5 + 0.5 * (ang * 3.0 + d * 11.0).sin();
                let fall = (1.0 - (d - 0.26) / 0.74).powf(1.3);
                let doppler = 1.0 - 0.45 * (u / d);
                let edge = ((d - 0.26) / 0.05).clamp(0.0, 1.0);
                disk = (fall * (0.3 + 0.7 * s) * doppler * edge * 1.4).min(1.0);
            }
            let mut halo = 0.0_f32;
            if r >= HOLE && r < HOLE + 0.24 {
                let h = (1.0 - (r - HOLE) / 0.24).powf(2.2);
                halo = h * (0.3 + 0.7 * (v.abs() / r).powf(0.8));
            }
            let front = v >= 0.0 && disk > 0.0;
            let at = py * W + pxl;
            if r < HOLE && !front {
                px[at] = Color32::BLACK;
                continue;
            }
            let mut i = disk.max(halo * 0.9);
            if flow.is_none() {
                i = (i * 1.5).min(1.0);
            }
            if r >= HOLE && r < HOLE + 0.035 {
                i = 1.0;
            }
            let q = ((i * 5.0 + bayer).floor() / 5.0).clamp(0.0, 1.0);
            if q <= 0.0 {
                continue;
            }
            let c = ramp(q, acc, dim);
            px[at] = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (255.0 * (q * 2.4).min(1.0)) as u8);
        }
    }

    // Particles falling in along a winding path, with a short tail.
    let particles = if flow.is_some() { 150 } else { 0 };
    let flow = flow.unwrap_or_default();
    for k in 0..particles {
        let ph = rnd(31, k * 3);
        let sp = 0.16 + 0.2 * rnd(31, k * 3 + 1);
        let th0 = rnd(31, k * 3 + 2) * std::f32::consts::TAU;
        for tail in 0..4u32 {
            let f = (ph + flow * sp - tail as f32 * 0.012).rem_euclid(1.0);
            let rho = (1.0 - f * f) * scale;
            if rho < HOLE * scale * 0.9 {
                continue;
            }
            let th = th0 + 5.0 * f * f;
            let (x, y) = (rho * th.cos(), rho * th.sin() * 0.55);
            let (ix, iy) = ((x * half + half) as i32, (y * half + half) as i32);
            if ix < 0 || iy < 0 || ix >= W as i32 || iy >= W as i32 {
                continue;
            }
            let fade = (f * 8.0).min(1.0) * (1.0 - tail as f32 * 0.25);
            let c = lerp_color(acc, Color32::WHITE, f);
            let a = (255.0 * fade) as u8;
            let at = iy as usize * W + ix as usize;
            if px[at].a() < a {
                px[at] = Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), a);
            }
        }
    }
    egui::ColorImage { size: [W, W], pixels: px }
}

/// Where a point of the frozen window is once it has fallen `sink` (0..1) of
/// the way into the hole at `c`, and how opaque it still is. The middle falls
/// first and the edge follows `LAG` later, so the picture is stretched into
/// streaks around the hole before all of it drops in and flattens into the
/// disk. `reach` is the distance from `c` to the farthest corner.
fn fall(p: egui::Pos2, c: egui::Pos2, reach: f32, sink: f32) -> (egui::Pos2, f32) {
    let d = p - c;
    let r = d.length();
    let u = (r / reach).clamp(0.0, 1.0);
    let s = (sink * (1.0 + LAG) - u * LAG).clamp(0.0, 1.0);
    let e = s * s;
    if r < 0.001 {
        return (c, 1.0 - smooth(0.8, 1.0, e));
    }
    let twist = TWIST * e * (1.0 - 0.35 * u);
    let (sin, cos) = twist.sin_cos();
    let rho = r * (1.0 - e);
    let (dx, dy) = (d.x / r, d.y / r);
    let (x, y) = (dx * cos - dy * sin, dx * sin + dy * cos);
    // Matter settles into the plane of the disk, which is seen from the side.
    let pos = c + Vec2::new(x * rho, y * rho * (1.0 - 0.5 * e));
    (pos, 1.0 - smooth(0.8, 1.0, e))
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The frozen window as a grid of triangles with every corner moved by [`fall`].
fn window_mesh(tex: egui::TextureId, rect: Rect, c: egui::Pos2, sink: f32) -> egui::Mesh {
    let reach = [rect.left_top(), rect.right_top(), rect.left_bottom(), rect.right_bottom()]
        .iter()
        .map(|corner| (*corner - c).length())
        .fold(1.0, f32::max);
    let mut mesh = egui::Mesh::with_texture(tex);
    for j in 0..=GRID_Y {
        for i in 0..=GRID_X {
            let (fx, fy) = (i as f32 / GRID_X as f32, j as f32 / GRID_Y as f32);
            let p = rect.min + Vec2::new(fx * rect.width(), fy * rect.height());
            let (pos, alpha) = fall(p, c, reach, sink);
            mesh.vertices.push(egui::epaint::Vertex {
                pos,
                uv: egui::pos2(fx, fy),
                color: Color32::from_white_alpha((alpha * 255.0) as u8),
            });
        }
    }
    let row = (GRID_X + 1) as u32;
    for j in 0..GRID_Y as u32 {
        for i in 0..GRID_X as u32 {
            let a = j * row + i;
            let (b, c2) = (a + 1, a + row);
            mesh.add_triangle(a, b, c2);
            mesh.add_triangle(b, c2 + 1, c2);
        }
    }
    mesh
}

impl NebulaApp {
    pub(crate) fn blackhole_overlay(&mut self, ctx: &egui::Context) {
        let Some(mut bh) = self.blackhole.take() else { return };
        let now = ctx.input(|i| i.time);
        let t = (now - bh.start) as f32;
        let dt = (now - bh.last).clamp(0.0, 0.1) as f32;
        bh.last = now;

        let launch = self.active_launches.iter().find(|l| l.id == bh.launch_id);
        let (finished, failed, name, status) = match launch {
            Some(l) => (
                l.done,
                l.failed.is_some() || l.cancelled,
                l.name.clone(),
                if l.progress.is_empty() { l.status.clone() } else { l.progress.clone() },
            ),
            None => (true, true, String::new(), String::new()),
        };
        if failed {
            return;
        }
        // The process has started; now wait for its window (or for it to exit).
        let alive = launch.is_some_and(|l| playtime::is_alive(&l.child));
        if finished && !bh.ready {
            let spawned = *bh.spawned.get_or_insert(now);
            if now - bh.checked >= 0.25 {
                bh.checked = now;
                bh.ready = !alive || now - spawned > MAX_WAIT || window_open(&bh.log, bh.since);
            }
        }
        // Close-on-launch waits for the animation. A game that already exited
        // keeps the launcher open so the problem can be seen.
        let close = finished && alive && self.config.close_after_launch;
        let status = if finished { "Waiting for the game window...".to_string() } else { status };
        // Photograph the launcher in the first frame, before the overlay has
        // painted anything, so the ending can pull the window into the hole.
        if bh.shot.is_none() {
            if !bh.shot_asked {
                bh.shot_asked = true;
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot);
            }
            let image = ctx.input(|i| {
                i.raw.events.iter().find_map(|event| match event {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(image) = image {
                bh.shot = Some(ctx.load_texture("blackhole-shot", (*image).clone(), egui::TextureOptions::LINEAR));
            }
        }
        if bh.end.is_none() && bh.ready && t >= MIN_HOLD {
            bh.end = Some(now);
            bh.warp = bh.shot.is_some();
        }

        let warp = bh.warp;
        let out = if warp { OUT_WARP } else { OUT };
        let o = bh.end.map_or(0.0, |e| ((now - e) as f32 / out).clamp(0.0, 1.0));
        // With the window: it falls first, then the hole closes and the view returns.
        let sink = if warp { (o / SINK_END).clamp(0.0, 1.0) } else { 0.0 };
        let shrink = if warp { ((o - SINK_END) / (1.0 - SINK_END)).clamp(0.0, 1.0) } else { o };
        let reveal = if warp { ((o - 0.88) / 0.12).clamp(0.0, 1.0) } else { o };
        let grow = 1.0 - (1.0 - (t / GROW).clamp(0.0, 1.0)).powi(3);
        let scale = grow * (1.0 - shrink * shrink);
        bh.flow += dt * (1.0 + 2.0 * grow + 6.0 * o * o) * 1.8;
        bh.spin += dt * 0.9 * (1.0 + 5.0 * o);

        let tex_id = egui::Id::new("blackhole-tex");
        let image = render(SIZE, scale, bh.spin, Some(bh.flow));
        let tex: egui::TextureHandle = match ctx.data(|d| d.get_temp::<egui::TextureHandle>(tex_id)) {
            Some(mut tex) => {
                tex.set(image, egui::TextureOptions::NEAREST);
                tex
            }
            None => {
                let tex = ctx.load_texture("blackhole", image, egui::TextureOptions::NEAREST);
                ctx.data_mut(|d| d.insert_temp(tex_id, tex.clone()));
                tex
            }
        };

        let screen = ctx.screen_rect();
        let side = screen.width().min(screen.height()) * 0.8;
        let img_rect = Rect::from_center_size(screen.center() - Vec2::new(0.0, 10.0), Vec2::splat(side));
        let dim = (170.0 * (t / 0.7).clamp(0.0, 1.0) * (1.0 - reveal)) as u8;
        let text_a = ((t - 0.9) / 0.5).clamp(0.0, 1.0) * (1.0 - o * 3.0).clamp(0.0, 1.0);
        let flash = (1.0 - ((o - SINK_END).abs() / 0.15)).clamp(0.0, 1.0);

        let mut skip = false;
        egui::Area::new(egui::Id::new("blackhole"))
            .order(egui::Order::Foreground)
            .fixed_pos(screen.min)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(screen.size(), Sense::click());
                let painter = ui.painter_at(rect);
                if let (true, Some(shot)) = (warp, bh.shot.as_ref()) {
                    // The frozen launcher hides the live one and falls into the hole.
                    let space = Color32::from_rgb(4, 2, 14).gamma_multiply(1.0 - reveal);
                    painter.rect_filled(rect, Rounding::ZERO, space);
                    painter.add(egui::Shape::mesh(window_mesh(shot.id(), screen, img_rect.center(), sink)));
                }
                painter.rect_filled(rect, Rounding::ZERO, Color32::from_rgba_unmultiplied(4, 2, 14, dim));
                painter.image(
                    tex.id(),
                    img_rect,
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );
                if text_a > 0.0 {
                    let base = egui::pos2(rect.center().x, img_rect.bottom() - side * 0.04);
                    painter.text(
                        base,
                        Align2::CENTER_TOP,
                        format!("Launching {name}"),
                        FontId::proportional(18.0),
                        TEXT.gamma_multiply(text_a),
                    );
                    painter.text(
                        base + Vec2::new(0.0, 26.0),
                        Align2::CENTER_TOP,
                        status,
                        FontId::proportional(13.0),
                        MUTED.gamma_multiply(text_a),
                    );
                    painter.text(
                        rect.center_bottom() - Vec2::new(0.0, 14.0),
                        Align2::CENTER_BOTTOM,
                        "Click or press Esc to skip",
                        FontId::proportional(11.5),
                        MUTED.gamma_multiply(text_a * 0.6),
                    );
                }
                if flash > 0.0 {
                    painter.rect_filled(rect, Rounding::ZERO, Color32::from_white_alpha((flash * 150.0) as u8));
                }
                skip = resp.clicked();
            });
        ctx.request_repaint();
        let skipped = skip || ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if !skipped && o < 1.0 {
            self.blackhole = Some(bh);
        } else if close {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_stays_put_then_falls_into_the_hole() {
        let (c, reach) = (egui::pos2(400.0, 300.0), 500.0);
        for p in [egui::pos2(0.0, 0.0), egui::pos2(700.0, 120.0), egui::pos2(400.0, 590.0)] {
            let (at, alpha) = fall(p, c, reach, 0.0);
            assert!((at - p).length() < 0.01 && alpha > 0.99, "unmoved at the start");
            let (at, alpha) = fall(p, c, reach, 1.0);
            assert!((at - c).length() < 0.01 && alpha < 0.01, "gone at the end");
        }
    }

    #[test]
    fn middle_falls_before_the_edge() {
        let (c, reach) = (egui::pos2(400.0, 300.0), 500.0);
        let moved = |r: f32| 1.0 - (fall(c + Vec2::new(r, 0.0), c, reach, 0.3).0 - c).length() / r;
        assert!(moved(60.0) > 0.15, "near the hole it has already moved in");
        assert!(moved(480.0) < 0.02, "the edge has barely moved");
    }

    /// Rewrites `assets/icon.png` from the logo: `cargo test write_icon -- --ignored`.
    #[test]
    #[ignore]
    fn write_icon() {
        image::RgbaImage::from_raw(256, 256, super::icon_rgba(256 / super::LOGO))
            .unwrap()
            .save(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/icon.png"))
            .unwrap();
    }
}
