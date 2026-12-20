//! A 3D player model standing in a dark grid box, drawn as textured quads.
//! The texture is an atlas: the 64x64 skin on top, the 64x32 cape below it.

use super::*;
use egui::Pos2;

/// Default camera pitch; the user can add to it by dragging.
pub(super) const PITCH: f32 = 0.3;
/// Camera distance in model units, for a mild perspective.
const DIST: f32 = 150.0;
/// Half the width of the box the player stands in, and its height.
/// The box is big enough that its grid fills the whole preview.
const BOX_W: f32 = 70.0;
const BOX_H: f32 = 70.0;
/// Distance between grid lines.
const CELL: f32 = 10.0;
/// Background of the preview.
pub(super) const BG: Color32 = Color32::from_rgb(9, 9, 13);
/// How much of the head turn the body follows.
const BODY_FOLLOW: f32 = 0.2;
/// How far the upper body leans forward at full crouch, in radians.
const LEAN: f32 = 0.5;
/// Seconds to go down into a crouch and to stand up again.
const SNEAK_DOWN: f64 = 0.16;
const SNEAK_UP: f64 = 0.2;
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
    kind: Kind,
}

/// Which limb a part belongs to, for posing.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Torso,
    Leg,
    Head,
    ArmR,
    ArmL,
}

fn part(min: [f32; 3], max: [f32; 3], uv: (f32, f32), size: (f32, f32, f32), grow: f32) -> Part {
    Part { min, max, uv, size, grow, cape: false, kind: Kind::Torso }
}

fn rot_yaw(p: [f32; 3], o: [f32; 3], a: f32) -> [f32; 3] {
    let (s, c) = a.sin_cos();
    let (x, z) = (p[0] - o[0], p[2] - o[2]);
    [o[0] + x * c + z * s, p[1], o[2] - x * s + z * c]
}

/// Positive angles tip the front down.
fn rot_pitch(p: [f32; 3], o: [f32; 3], a: f32) -> [f32; 3] {
    let (s, c) = a.sin_cos();
    let (y, z) = (p[1] - o[1], p[2] - o[2]);
    [p[0], o[1] + y * c - z * s, o[2] + y * s + z * c]
}

/// The player's idle pose: where the head looks, how the arms hang and how far it crouches.
#[derive(Clone, Copy, Default)]
pub(super) struct Pose {
    pub head_yaw: f32,
    pub head_pitch: f32,
    pub swing: f32,
    /// 0 standing, 1 fully crouched.
    pub crouch: f32,
}

impl Pose {
    fn apply(&self, kind: Kind, p: [f32; 3]) -> [f32; 3] {
        // Crouching leans the upper body forward about the shoulders; the hips
        // swing back, so the legs move back with them and the whole player settles
        // a little lower.
        let lean = LEAN * self.crouch;
        let drop = 12.0 * (1.0 - lean.cos());
        let back = 12.0 * lean.sin();
        let neck = [0.0, 24.0, 0.0];
        let lowered = |q: [f32; 3]| [q[0], q[1] - drop, q[2]];
        let p = match kind {
            Kind::Head => lowered(rot_yaw(rot_pitch(p, neck, self.head_pitch), neck, self.head_yaw * (1.0 - BODY_FOLLOW))),
            Kind::ArmR => lowered(rot_pitch(rot_pitch(p, [-5.0, 24.0, 0.0], self.swing + 0.4 * self.crouch), neck, lean)),
            Kind::ArmL => lowered(rot_pitch(rot_pitch(p, [5.0, 24.0, 0.0], -self.swing + 0.4 * self.crouch), neck, lean)),
            Kind::Torso => lowered(rot_pitch(p, neck, lean)),
            Kind::Leg => [p[0], p[1], p[2] - back],
        };
        // Keep the player centered over its shadow.
        let p = [p[0], p[1], p[2] + back / 2.0];
        rot_yaw(p, [0.0; 3], self.head_yaw * BODY_FOLLOW)
    }

    fn dir(&self, kind: Kind, n: [f32; 3]) -> [f32; 3] {
        let (a, o) = (self.apply(kind, n), self.apply(kind, [0.0; 3]));
        [a[0] - o[0], a[1] - o[1], a[2] - o[2]]
    }
}

/// Where the player looks: glances to a new spot, holds it, then looks elsewhere.
#[derive(Clone, Default)]
pub(super) struct Look {
    from: (f32, f32),
    to: (f32, f32),
    start: f64,
    next: f64,
    seed: u32,
}

impl Look {
    fn rand(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.seed >> 8) & 0xFFFF) as f32 / 65535.0
    }

    fn sample(&self, now: f64) -> (f32, f32) {
        let t = (((now - self.start) / 0.55) as f32).clamp(0.0, 1.0);
        let e = t * t * (3.0 - 2.0 * t);
        (self.from.0 + (self.to.0 - self.from.0) * e, self.from.1 + (self.to.1 - self.from.1) * e)
    }

    /// Head (yaw, pitch) at time `now`, picking a new glance when the last one is over.
    pub(super) fn at(&mut self, now: f64) -> (f32, f32) {
        if self.seed == 0 {
            self.seed = 0x9E37_79B9;
            self.start = now;
            self.next = now + 0.8;
        }
        if now >= self.next {
            self.from = self.sample(now);
            self.start = now;
            let straight = self.rand() < 0.25;
            let yaw = if straight { 0.0 } else { (self.rand() * 2.0 - 1.0) * 0.95 };
            let pitch = if straight { 0.0 } else { (self.rand() * 2.0 - 1.0) * 0.32 + 0.04 };
            self.to = (yaw, pitch);
            self.next = now + 1.4 + f64::from(self.rand()) * 2.6;
        }
        self.sample(now)
    }
}

/// When the player crouches: now and then a quick tap (sometimes two) or a longer hold.
#[derive(Clone, Default)]
pub(super) struct Sneak {
    start: f64,
    end: f64,
    next: f64,
    seed: u32,
    again: bool,
}

impl Sneak {
    fn rand(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        ((self.seed >> 8) & 0xFFFF) as f32 / 65535.0
    }

    /// Crouch amount (0 to 1) at time `now`.
    pub(super) fn at(&mut self, now: f64) -> f32 {
        if self.seed == 0 {
            self.seed = 0x85EB_CA6B;
            self.next = now + 3.0 + f64::from(self.rand()) * 3.0;
        }
        if now >= self.next {
            let second = self.again;
            let quick = second || self.rand() < 0.5;
            let hold = if quick { 0.25 + f64::from(self.rand()) * 0.25 } else { 1.5 + f64::from(self.rand()) * 2.0 };
            self.start = now;
            self.end = now + SNEAK_DOWN + hold;
            self.again = quick && !second && self.rand() < 0.4;
            let gap = if self.again { 0.12 } else { 6.0 + f64::from(self.rand()) * 8.0 };
            self.next = self.end + SNEAK_UP + gap;
        }
        let down = (now - self.start) / SNEAK_DOWN;
        let up = (self.end + SNEAK_UP - now) / SNEAK_UP;
        let t = down.min(up).clamp(0.0, 1.0) as f32;
        t * t * (3.0 - 2.0 * t)
    }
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
    for i in [4, 5, 10, 11] {
        out[i].kind = Kind::Leg;
    }
    for i in [0, 6] {
        out[i].kind = Kind::Head;
    }
    for i in [2, 8] {
        out[i].kind = Kind::ArmR;
    }
    for i in [3, 9] {
        out[i].kind = Kind::ArmL;
    }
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
fn quads(cam: &Camera, slim: bool, cape: bool, pose: &Pose) -> Vec<Quad> {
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
            let normal = pose.dir(p.kind, if p.cape { tilt(normal, [0.0; 3]) } else { normal });
            let r = corners.map(|c| cam.view(pose.apply(p.kind, if p.cape { tilt(c, [0.0, 24.0, -2.0]) } else { c })));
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

/// One flat face of the box with a white grid on it.
struct Wall {
    origin: [f32; 3],
    u: [f32; 3],
    v: [f32; 3],
    lu: f32,
    lv: f32,
    /// Normal pointing into the box.
    inward: [f32; 3],
    fill: Color32,
}

fn along(w: &Wall, s: f32, t: f32) -> [f32; 3] {
    [
        w.origin[0] + w.u[0] * s + w.v[0] * t,
        w.origin[1] + w.u[1] * s + w.v[1] * t,
        w.origin[2] + w.u[2] * s + w.v[2] * t,
    ]
}

/// Whether the camera sees the inside of the wall. The camera sits in front of
/// the box on the view axis, so side walls count as seen too.
fn faces_camera(cam: &Camera, w: &Wall) -> bool {
    let c = cam.view(along(w, w.lu / 2.0, w.lv / 2.0));
    let n = cam.rotate(w.inward);
    n[0] * -c[0] + n[1] * -c[1] + n[2] * (DIST - c[2]) > 0.0
}

fn paint_wall(painter: &egui::Painter, cam: &Camera, w: &Wall) {
    if !faces_camera(cam, w) {
        return;
    }
    let at = |s: f32, t: f32| cam.screen(cam.view(along(w, s, t)));
    let edge = Stroke::new(1.0_f32, Color32::from_white_alpha(32));
    painter.add(egui::Shape::convex_polygon(
        vec![at(0.0, 0.0), at(w.lu, 0.0), at(w.lu, w.lv), at(0.0, w.lv)],
        w.fill,
        Stroke::NONE,
    ));
    let line = |i: i32| Stroke::new(1.0_f32, Color32::from_white_alpha(if i % 2 == 0 { 20 } else { 11 }));
    for i in 1..(w.lu / CELL) as i32 {
        let s = i as f32 * CELL;
        painter.line_segment([at(s, 0.0), at(s, w.lv)], line(i));
    }
    for j in 1..(w.lv / CELL) as i32 {
        let t = j as f32 * CELL;
        painter.line_segment([at(0.0, t), at(w.lu, t)], line(j));
    }
    painter.add(egui::Shape::closed_line(vec![at(0.0, 0.0), at(w.lu, 0.0), at(w.lu, w.lv), at(0.0, w.lv)], edge));
}

/// The box around the player: a floor and the walls whose inside faces the camera.
fn box_walls() -> [Wall; 5] {
    let (w, h) = (BOX_W, BOX_H);
    let floor = Color32::from_rgb(20, 20, 27);
    let wall = Color32::from_rgb(14, 14, 20);
    [
        Wall { origin: [-w, 0.0, -w], u: [1.0, 0.0, 0.0], v: [0.0, 0.0, 1.0], lu: 2.0 * w, lv: 2.0 * w, inward: [0.0, 1.0, 0.0], fill: floor },
        Wall { origin: [-w, 0.0, w], u: [1.0, 0.0, 0.0], v: [0.0, 1.0, 0.0], lu: 2.0 * w, lv: h, inward: [0.0, 0.0, -1.0], fill: wall },
        Wall { origin: [-w, 0.0, -w], u: [1.0, 0.0, 0.0], v: [0.0, 1.0, 0.0], lu: 2.0 * w, lv: h, inward: [0.0, 0.0, 1.0], fill: wall },
        Wall { origin: [w, 0.0, -w], u: [0.0, 0.0, 1.0], v: [0.0, 1.0, 0.0], lu: 2.0 * w, lv: h, inward: [-1.0, 0.0, 0.0], fill: wall },
        Wall { origin: [-w, 0.0, -w], u: [0.0, 0.0, 1.0], v: [0.0, 1.0, 0.0], lu: 2.0 * w, lv: h, inward: [1.0, 0.0, 0.0], fill: wall },
    ]
}

fn paint_box(painter: &egui::Painter, cam: &Camera) {
    for wall in &box_walls() {
        paint_wall(painter, cam, wall);
    }
    // Soft contact shadow under the feet.
    let ring: Vec<Pos2> = (0..28)
        .map(|i| {
            let a = i as f32 / 28.0 * std::f32::consts::TAU;
            cam.screen(cam.view([a.cos() * 8.0, 0.02, a.sin() * 5.0]))
        })
        .collect();
    painter.add(egui::Shape::convex_polygon(ring, Color32::from_black_alpha(110), Stroke::NONE));
}

/// Paints the box and the model inside `rect`.
pub(super) fn paint_model(
    ui: &egui::Ui,
    tex: &egui::TextureHandle,
    slim: bool,
    cape: bool,
    rect: Rect,
    yaw: f32,
    pitch: f32,
    pose: &Pose,
) {
    let scale = rect.height() * 0.0135;
    let cam = Camera::new(yaw, pitch, rect.center() + Vec2::new(0.0, 6.0), scale);
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, Rounding::ZERO, BG);
    paint_box(&painter, &cam);
    let mut mesh = egui::Mesh::with_texture(tex.id());
    for q in quads(&cam, slim, cape, pose) {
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
        quads(&cam, false, true, &Pose::default()).into_iter().filter(|q| q.uv[0].y >= 65.0 / ATLAS.1 && q.uv[2].x - q.uv[0].x > 5.0 / ATLAS.0).collect()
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
        assert!(quads(&cam, true, false, &Pose::default()).iter().all(|q| q.uv[0].y < 64.0 / ATLAS.1));
    }

    #[test]
    fn camera_sees_the_inside_of_the_far_and_side_walls() {
        let cam = Camera::new(0.0, PITCH, Pos2::ZERO, 10.0);
        // Floor, far wall, both side walls; not the near wall.
        let seen: Vec<bool> = box_walls().iter().map(|w| faces_camera(&cam, w)).collect();
        assert_eq!(seen, [true, false, true, true, true]);
    }

    #[test]
    fn box_stays_in_front_of_the_camera() {
        for yaw in [0.0_f32, 0.8, 1.6, 2.4, 3.1, 4.0, 5.5] {
            for pitch in [0.05_f32, 0.3, 1.2] {
                let cam = Camera::new(yaw, pitch, Pos2::ZERO, 10.0);
                for w in box_walls().iter().filter(|w| faces_camera(&cam, w)) {
                    for (s, t) in [(0.0, 0.0), (w.lu, 0.0), (w.lu, w.lv), (0.0, w.lv)] {
                        assert!(cam.view(along(w, s, t))[2] < DIST - 20.0, "corner too close at yaw {yaw}, pitch {pitch}");
                    }
                }
            }
        }
    }

    #[test]
    fn head_turn_moves_only_the_head() {
        let pose = Pose { head_yaw: 0.8, head_pitch: 0.2, ..Pose::default() };
        let leg = [1.0, 6.0, 0.0];
        let moved = pose.apply(Kind::Leg, leg);
        // The body follows the head only a little, and the feet stay on the floor.
        assert!(moved[1] == leg[1] && (moved[0] - leg[0]).abs() < 0.6);
        let nose = [0.0, 28.0, 4.0];
        let turned = pose.apply(Kind::Head, nose);
        assert!((turned[0] - nose[0]).abs() > 1.5, "the head turns sideways");
    }

    #[test]
    fn look_stays_in_range_and_changes() {
        let mut look = Look::default();
        let mut seen = std::collections::BTreeSet::new();
        for i in 0..2000 {
            let (yaw, pitch) = look.at(i as f64 * 0.05);
            assert!(yaw.abs() <= 1.0 && pitch.abs() <= 0.4);
            seen.insert((yaw * 10.0) as i32);
        }
        assert!(seen.len() > 6, "the player looks at several spots");
    }

    #[test]
    fn crouch_leans_forward_and_keeps_feet_on_the_floor() {
        let pose = Pose { crouch: 1.0, ..Pose::default() };
        let stand = Pose::default();
        let head = [0.0, 28.0, 0.0];
        let (a, b) = (pose.apply(Kind::Head, head), stand.apply(Kind::Head, head));
        assert!(a[1] < b[1] - 1.0, "the head lowers");
        let chest = [0.0, 12.0, 0.0];
        let (a, b) = (pose.apply(Kind::Torso, chest), stand.apply(Kind::Torso, chest));
        assert!(a[2] < b[2], "the lower torso swings back");
        let foot = [0.0, 0.0, 0.0];
        assert_eq!(pose.apply(Kind::Leg, foot)[1], 0.0);
        let hip = pose.apply(Kind::Leg, [0.0, 12.0, 0.0]);
        let waist = pose.apply(Kind::Torso, [0.0, 12.0, 0.0]);
        assert!((hip[1] - waist[1]).abs() < 0.01 && (hip[2] - waist[2]).abs() < 0.01, "legs meet the torso");
    }

    #[test]
    fn sneak_stays_in_range_and_happens() {
        let mut sneak = Sneak::default();
        let (mut max, mut crouched) = (0.0_f32, 0);
        for i in 0..6000 {
            let c = sneak.at(i as f64 * 0.033);
            assert!((0.0..=1.0).contains(&c));
            max = max.max(c);
            if c > 0.99 {
                crouched += 1;
            }
        }
        assert!(max > 0.99 && crouched > 10, "the player crouches fully now and then");
    }
}
