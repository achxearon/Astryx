//! A 3D player model on a grid floor, drawn as textured quads.
//! The texture is an atlas: the 64x64 skin on top, the 64x32 cape below it.

use super::*;
use egui::Pos2;

/// Default camera pitch; the user can add to it by dragging.
pub(super) const PITCH: f32 = 0.3;
/// Camera distance in model units, for a mild perspective.
const DIST: f32 = 150.0;
/// The floor reaches this far from the model on every side.
const FLOOR: f32 = 24.0;
const ATLAS: (f32, f32) = (64.0, 96.0);
const CAPE_V: f32 = 64.0;
/// How far the cape hangs away from the back, in radians.
const CAPE_TILT: f32 = 0.12;

struct Part {
    min: [f32; 3],
    max: [f32; 3],
    /// Texture origin of the box and its width, height and depth in pixels.
    uv: (f32, f32),
    size: (f32, f32, f32),
    grow: f32,
    /// The cape shows its outer side on the back, so its front and back textures trade places.
    cape: bool,
}

fn part(min: [f32; 3], max: [f32; 3], uv: (f32, f32), size: (f32, f32, f32), grow: f32) -> Part {
    Part { min, max, uv, size, grow, cape: false }
}

fn parts(slim: bool, cape: bool) -> Vec<Part> {
    let a = if slim { 3.0 } else { 4.0 };
    let arm = (a, 12.0, 4.0);
    let leg = (4.0, 12.0, 4.0);
    let head = (8.0, 8.0, 8.0);
    let body = (8.0, 12.0, 4.0);
    let (h0, h1) = ([-4.0, 24.0, -4.0], [4.0, 32.0, 4.0]);
    let (b0, b1) = ([-4.0, 12.0, -2.0], [4.0, 24.0, 2.0]);
    let (ra0, ra1) = ([-4.0 - a, 12.0, -2.0], [-4.0, 24.0, 2.0]);
    let (la0, la1) = ([4.0, 12.0, -2.0], [4.0 + a, 24.0, 2.0]);
    let (rl0, rl1) = ([-4.0, 0.0, -2.0], [0.0, 12.0, 2.0]);
    let (ll0, ll1) = ([0.0, 0.0, -2.0], [4.0, 12.0, 2.0]);
    let mut out = vec![
        part(h0, h1, (0.0, 0.0), head, 0.0),
        part(b0, b1, (16.0, 16.0), body, 0.0),
        part(ra0, ra1, (40.0, 16.0), arm, 0.0),
        part(la0, la1, (32.0, 48.0), arm, 0.0),
        part(rl0, rl1, (0.0, 16.0), leg, 0.0),
        part(ll0, ll1, (16.0, 48.0), leg, 0.0),
        part(h0, h1, (32.0, 0.0), head, 0.5),
        part(b0, b1, (16.0, 32.0), body, 0.25),
        part(ra0, ra1, (40.0, 32.0), arm, 0.25),
        part(la0, la1, (48.0, 48.0), arm, 0.25),
        part(rl0, rl1, (0.0, 32.0), leg, 0.25),
        part(ll0, ll1, (0.0, 48.0), leg, 0.25),
    ];
    if cape {
        let mut c = part([-5.0, 8.0, -3.0], [5.0, 24.0, -2.0], (0.0, CAPE_V), (10.0, 16.0, 1.0), 0.0);
        c.cape = true;
        out.push(c);
    }
    out
}

/// The camera: turns the model by yaw and pitch, then projects it with a mild perspective.
struct Camera {
    sy: f32,
    cy: f32,
    sp: f32,
    cp: f32,
    center: Pos2,
    scale: f32,
}

impl Camera {
    fn new(yaw: f32, pitch: f32, center: Pos2, scale: f32) -> Self {
        let (sy, cy) = yaw.sin_cos();
        let (sp, cp) = pitch.sin_cos();
        Self { sy, cy, sp, cp, center, scale }
    }

    /// Model space (feet at y = 0) to view space (centered, x right, y up, z toward the viewer).
    fn view(&self, p: [f32; 3]) -> [f32; 3] {
        let (x, y) = (p[0], p[1] - 16.0);
        let (xr, zr) = (x * self.cy + p[2] * self.sy, -x * self.sy + p[2] * self.cy);
        [xr, y * self.cp - zr * self.sp, y * self.sp + zr * self.cp]
    }

    fn rotate(&self, n: [f32; 3]) -> [f32; 3] {
        let (xr, zr) = (n[0] * self.cy + n[2] * self.sy, -n[0] * self.sy + n[2] * self.cy);
        [xr, n[1] * self.cp - zr * self.sp, n[1] * self.sp + zr * self.cp]
    }

    fn screen(&self, r: [f32; 3]) -> Pos2 {
        let k = DIST / (DIST - r[2]) * self.scale;
        Pos2::new(self.center.x + r[0] * k, self.center.y - r[1] * k)
    }
}

/// Swings a point about `origin`, so the cape hangs a little away from the back.
fn tilt(p: [f32; 3], origin: [f32; 3]) -> [f32; 3] {
    let (s, c) = CAPE_TILT.sin_cos();
    let (dy, dz) = (p[1] - origin[1], p[2] - origin[2]);
    [p[0], origin[1] + dy * c - dz * s, origin[2] + dz * c + dy * s]
}

pub(super) struct Quad {
    pub pos: [Pos2; 4],
    pub uv: [Pos2; 4],
    pub shade: f32,
    depth: f32,
}

/// Visible faces of the model, farthest first.
fn quads(cam: &Camera, slim: bool, cape: bool) -> Vec<Quad> {
    let light = [-0.3_f32, 0.6, 0.74];
    let mut out = Vec::new();
    for p in parts(slim, cape) {
        let [x0, y0, z0] = p.min.map(|v| v - p.grow);
        let [x1, y1, z1] = p.max.map(|v| v + p.grow);
        let (u, v) = p.uv;
        let (w, h, d) = p.size;
        // Texture origins of the front and back faces.
        let (front, back) = (u + d, u + 2.0 * d + w);
        let (front, back) = if p.cape { (back, front) } else { (front, back) };
        // Corners as seen from outside: top-left, top-right, bottom-right, bottom-left.
        let faces: [([f32; 3], [[f32; 3]; 4], (f32, f32, f32, f32)); 6] = [
            ([0.0, 0.0, 1.0], [[x0, y1, z1], [x1, y1, z1], [x1, y0, z1], [x0, y0, z1]], (front, v + d, front + w, v + d + h)),
            ([0.0, 0.0, -1.0], [[x1, y1, z0], [x0, y1, z0], [x0, y0, z0], [x1, y0, z0]], (back, v + d, back + w, v + d + h)),
            ([-1.0, 0.0, 0.0], [[x0, y1, z0], [x0, y1, z1], [x0, y0, z1], [x0, y0, z0]], (u, v + d, u + d, v + d + h)),
            ([1.0, 0.0, 0.0], [[x1, y1, z1], [x1, y1, z0], [x1, y0, z0], [x1, y0, z1]], (u + d + w, v + d, u + 2.0 * d + w, v + d + h)),
            ([0.0, 1.0, 0.0], [[x0, y1, z0], [x1, y1, z0], [x1, y1, z1], [x0, y1, z1]], (u + d, v, u + d + w, v + d)),
            ([0.0, -1.0, 0.0], [[x0, y0, z1], [x1, y0, z1], [x1, y0, z0], [x0, y0, z0]], (u + d + w, v, u + d + 2.0 * w, v + d)),
        ];
        for (normal, corners, (ua, va, ub, vb)) in faces {
            let normal = if p.cape { tilt(normal, [0.0; 3]) } else { normal };
            let r = corners.map(|c| cam.view(if p.cape { tilt(c, [0.0, 24.0, -2.0]) } else { c }));
            let pos = r.map(|c| cam.screen(c));
            let cross = (pos[1].x - pos[0].x) * (pos[2].y - pos[1].y) - (pos[1].y - pos[0].y) * (pos[2].x - pos[1].x);
            if cross <= 0.0 {
                continue;
            }
            let e = 0.01_f32;
            let (ua, ub, va, vb) = ((ua + e) / ATLAS.0, (ub - e) / ATLAS.0, (va + e) / ATLAS.1, (vb - e) / ATLAS.1);
            let n = cam.rotate(normal);
            let dot = n[0] * light[0] + n[1] * light[1] + n[2] * light[2];
            out.push(Quad {
                pos,
                uv: [Pos2::new(ua, va), Pos2::new(ub, va), Pos2::new(ub, vb), Pos2::new(ua, vb)],
                shade: 0.55 + 0.45 * dot.max(0.0),
                depth: r.iter().map(|c| c[2]).sum::<f32>() / 4.0,
            });
        }
    }
    out.sort_by(|a, b| a.depth.total_cmp(&b.depth));
    out
}

/// A square grid floor under the model that fades out toward its edges.
fn paint_floor(painter: &egui::Painter, cam: &Camera) {
    let fade = |x: f32, z: f32| (1.0 - (x * x + z * z).sqrt() / FLOOR).clamp(0.0, 1.0).powf(1.3);
    let at = |x: f32, z: f32| cam.screen(cam.view([x, 0.0, z]));

    // A soft plane: vertex colors fade to nothing at the edge.
    let n = 16;
    let mut mesh = egui::Mesh::default();
    for i in 0..=n {
        for j in 0..=n {
            let (x, z) = (-FLOOR + 2.0 * FLOOR * i as f32 / n as f32, -FLOOR + 2.0 * FLOOR * j as f32 / n as f32);
            let a = (fade(x, z) * 46.0) as u8;
            mesh.colored_vertex(at(x, z), Color32::from_rgba_unmultiplied(120, 130, 210, a));
        }
    }
    let row = n as u32 + 1;
    for i in 0..n as u32 {
        for j in 0..n as u32 {
            let k = i * row + j;
            mesh.add_triangle(k, k + 1, k + row);
            mesh.add_triangle(k + 1, k + row + 1, k + row);
        }
    }
    painter.add(egui::Shape::mesh(mesh));

    // Grid lines every 4 units, cut into short pieces so each can fade on its own.
    let steps = 24;
    for line in -6..=6 {
        let c = line as f32 * 4.0;
        for k in 0..steps {
            let (t0, t1) = (-FLOOR + 2.0 * FLOOR * k as f32 / steps as f32, -FLOOR + 2.0 * FLOOR * (k + 1) as f32 / steps as f32);
            let mid = (t0 + t1) / 2.0;
            for (a, b, m) in [((c, t0), (c, t1), (c, mid)), ((t0, c), (t1, c), (mid, c))] {
                let alpha = (fade(m.0, m.1) * 150.0) as u8;
                if alpha > 2 {
                    let color = Color32::from_rgba_unmultiplied(170, 176, 235, alpha);
                    painter.line_segment([at(a.0, a.1), at(b.0, b.1)], Stroke::new(1.0_f32, color));
                }
            }
        }
    }
}

/// Paints the floor and the model inside `rect`.
pub(super) fn paint_model(ui: &egui::Ui, tex: &egui::TextureHandle, slim: bool, cape: bool, rect: Rect, yaw: f32, pitch: f32) {
    let scale = rect.height() * 0.6 / 32.0;
    let cam = Camera::new(yaw, pitch, rect.center() - Vec2::new(0.0, 8.0), scale);
    let painter = ui.painter_at(rect);
    paint_floor(&painter, &cam);
    let mut mesh = egui::Mesh::with_texture(tex.id());
    for q in quads(&cam, slim, cape) {
        let i = mesh.vertices.len() as u32;
        let g = (q.shade.clamp(0.0, 1.0) * 255.0) as u8;
        let color = Color32::from_rgb(g, g, g);
        for k in 0..4 {
            mesh.vertices.push(egui::epaint::Vertex { pos: q.pos[k], uv: q.uv[k], color });
        }
        mesh.add_triangle(i, i + 1, i + 2);
        mesh.add_triangle(i, i + 2, i + 3);
    }
    painter.add(egui::Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Quads showing the large faces of the cape (not its thin edges).
    fn cape_faces(yaw: f32) -> Vec<Quad> {
        let cam = Camera::new(yaw, PITCH, Pos2::ZERO, 10.0);
        quads(&cam, false, true).into_iter().filter(|q| q.uv[0].y >= 65.0 / ATLAS.1 && q.uv[2].x - q.uv[0].x > 5.0 / ATLAS.0).collect()
    }

    #[test]
    fn cape_outer_side_is_seen_from_behind() {
        let behind = cape_faces(std::f32::consts::PI);
        assert_eq!(behind.len(), 1);
        assert!(behind[0].uv[0].x < 2.0 / ATLAS.0, "the outer side starts at x = 1");
    }

    #[test]
    fn cape_inner_side_is_seen_from_the_front() {
        let front = cape_faces(0.0);
        assert_eq!(front.len(), 1);
        assert!(front[0].uv[0].x > 11.0 / ATLAS.0, "the inner side starts at x = 12");
    }

    #[test]
    fn no_cape_means_no_cape_quads() {
        let cam = Camera::new(0.7, PITCH, Pos2::ZERO, 10.0);
        assert!(quads(&cam, true, false).iter().all(|q| q.uv[0].y < 64.0 / ATLAS.1));
    }
}
