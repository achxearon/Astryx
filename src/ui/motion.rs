//! Shared motion helpers: spans that glide between targets and stretch
//! while they travel, used by the sidebar and the instance tab strip.

use super::*;

/// Corner radius of the sliding indicators. 0 keeps the square look;
/// raise it (for example to 8.0) for rounded pills.
pub(crate) const INDICATOR_RADIUS: f32 = 0.0;

const LEAD_RATE: f32 = 26.0;
const TRAIL_RATE: f32 = 13.0;

fn approach(from: f32, to: f32, rate: f32, dt: f32) -> f32 {
    from + (to - from) * (1.0 - (-rate * dt).exp())
}

/// Moves the span `(min, max)` toward `target` along one axis. The edge in
/// the direction of travel moves faster than the other, so the span stretches
/// while it travels and settles back. With `None` the span fades out in place;
/// when it comes back it appears at its new spot instead of sliding from the
/// old one. Returns the current span and its opacity, or `None` while hidden.
pub(crate) fn glide(
    ctx: &egui::Context,
    id: egui::Id,
    target: Option<(f32, f32)>,
) -> Option<(f32, f32, f32)> {
    let alpha = ctx.animate_bool_with_time_and_easing(
        id.with("vis"),
        target.is_some(),
        0.14,
        egui::emath::easing::cubic_out,
    );
    let state: Option<(f32, f32, bool)> = ctx.data(|d| d.get_temp(id));
    let (mut a, mut b, shown) = match (state, target) {
        (Some(s), _) => s,
        (None, Some((ta, tb))) => (ta, tb, false),
        (None, None) => return None,
    };
    if let Some((ta, tb)) = target {
        if !shown {
            a = ta;
            b = tb;
        } else {
            let dt = ctx.input(|i| i.stable_dt).min(0.05);
            let travel = (ta + tb) - (a + b);
            let (rate_a, rate_b) = if travel.abs() < 0.01 {
                (LEAD_RATE, LEAD_RATE)
            } else if travel > 0.0 {
                (TRAIL_RATE, LEAD_RATE)
            } else {
                (LEAD_RATE, TRAIL_RATE)
            };
            a = approach(a, ta, rate_a, dt);
            b = approach(b, tb, rate_b, dt);
            if (ta - a).abs() < 0.1 {
                a = ta;
            }
            if (tb - b).abs() < 0.1 {
                b = tb;
            }
            if a != ta || b != tb {
                ctx.request_repaint();
            }
        }
    }
    ctx.data_mut(|d| d.insert_temp(id, (a, b, target.is_some())));
    (alpha > 0.0).then_some((a, b, alpha))
}

/// Tab label without a fill of its own; the selection pill is drawn behind
/// the strip by the caller. The text color eases between muted and bright.
pub(crate) fn tab_button(ui: &mut egui::Ui, label: &str, selected: bool) -> egui::Response {
    let t = ui
        .ctx()
        .animate_bool_with_time(ui.id().with(("tab-text", label)), selected, 0.16);
    let text = RichText::new(label)
        .size(13.5)
        .color(lerp_color(MUTED, TEXT, t));
    ui.add(
        egui::Button::new(text)
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .rounding(Rounding::ZERO)
            .min_size(Vec2::new(0.0, 34.0)),
    )
}

/// Row of tabs with one pill that slides behind the selected label. Call it
/// inside `ui.horizontal`. Returns the index of a clicked tab. The pill is
/// tracked relative to the row's left edge, so page slides do not drag it.
pub(crate) fn tab_row(ui: &mut egui::Ui, key: &str, labels: &[&str], selected: usize) -> Option<usize> {
    let slot = ui.painter().add(egui::Shape::Noop);
    let mut clicked = None;
    let mut origin = None;
    let mut current = None;
    for (i, label) in labels.iter().enumerate() {
        let response = tab_button(ui, label, i == selected);
        origin.get_or_insert(response.rect.left());
        if i == selected {
            current = Some(response.rect);
        }
        if response.clicked() {
            clicked = Some(i);
        }
    }
    if let (Some(cur), Some(origin)) = (current, origin) {
        let target = Some((cur.left() - origin, cur.right() - origin));
        if let Some((a, b, alpha)) = glide(ui.ctx(), ui.id().with(("tab-row", key)), target) {
            let rect = Rect::from_x_y_ranges(origin + a..=origin + b, cur.top()..=cur.bottom());
            ui.painter().set(
                slot,
                egui::epaint::RectShape::new(
                    rect,
                    Rounding::same(INDICATOR_RADIUS),
                    CARD_HI.gamma_multiply(alpha),
                    Stroke::new(1.0_f32, accent_dim().gamma_multiply(alpha)),
                ),
            );
        }
    }
    clicked
}

const RISE_TIME: f64 = 0.32;
const RISE_DISTANCE: f32 = 18.0;

/// Eased 0..1 progress of an entrance for the element `key`. It restarts
/// whenever the element was not drawn in the previous pass (it was closed or
/// hidden), so every reopening animates and an idle open element does not.
pub(crate) fn rise(ctx: &egui::Context, key: &str) -> f32 {
    let id = egui::Id::new(("rise", key));
    let pass = ctx.cumulative_pass_nr();
    let now = ctx.input(|i| i.time);
    let (start, last): (f64, u64) = ctx.data(|d| d.get_temp(id)).unwrap_or((now, pass));
    let start = if pass > last + 1 { now } else { start };
    ctx.data_mut(|d| d.insert_temp(id, (start, pass)));
    let t = (((now - start) / RISE_TIME) as f32).clamp(0.0, 1.0);
    if t < 1.0 {
        ctx.request_repaint();
    }
    egui::emath::easing::cubic_out(t)
}

/// Downward offset in points for a fade-up entrance: starts low, ends at 0.
pub(crate) fn rise_dy(ctx: &egui::Context, key: &str) -> f32 {
    (1.0 - rise(ctx, key)) * RISE_DISTANCE
}

const ENTER_TIME: f64 = 0.38;
const ENTER_STEP: f64 = 0.05;
const ENTER_RISE: f32 = 22.0;
const ENTER_WINDOW: f64 = 0.7;
const ENTER_MAX_DELAY: f64 = 0.6;

/// Staggered entrance for one card of a grid. Returns `(opacity, dy)`: the card
/// fades in while rising `dy` points, starting `order * 0.05 s` after the grid
/// first appeared, so a diagonal order (row + column) gives a wave. `scope`
/// names the card kind, `group` the grid contents (a new group replays the
/// wave) and `key` the card. A card that was not drawn in the previous pass
/// (scrolled back into view, page reopened) animates again without a delay.
pub(crate) fn enter(ctx: &egui::Context, scope: &str, group: &str, key: &str, order: usize) -> (f32, f32) {
    enter_step(ctx, scope, group, key, order, ENTER_STEP)
}

/// Like [`enter`] with a custom delay between consecutive `order` values.
pub(crate) fn enter_step(
    ctx: &egui::Context,
    scope: &str,
    group: &str,
    key: &str,
    order: usize,
    step: f64,
) -> (f32, f32) {
    let pass = ctx.cumulative_pass_nr();
    let now = ctx.input(|i| i.time);
    let gid = egui::Id::new(("enter-group", scope, group));
    let (gstart, glast): (f64, u64) = ctx.data(|d| d.get_temp(gid)).unwrap_or((now, pass));
    let gstart = if pass > glast + 1 { now } else { gstart };
    ctx.data_mut(|d| d.insert_temp(gid, (gstart, pass)));

    let iid = egui::Id::new(("enter", scope, key));
    let state: Option<(f64, u64)> = ctx.data(|d| d.get_temp(iid));
    let start = match state {
        Some((s, last)) if pass <= last + 1 => s,
        _ => {
            let delay = if now - gstart < ENTER_WINDOW {
                (order as f64 * step).min(ENTER_MAX_DELAY)
            } else {
                0.0
            };
            now + delay
        }
    };
    ctx.data_mut(|d| d.insert_temp(iid, (start, pass)));
    if now - start < ENTER_TIME {
        ctx.request_repaint();
    }
    let t = (((now - start) / ENTER_TIME) as f32).clamp(0.0, 1.0);
    let e = egui::emath::easing::cubic_out(t);
    (e, (1.0 - e) * ENTER_RISE)
}

use egui::layers::ShapeIdx;
use egui::emath::TSTransform;

/// Marks the current end of this layer's paint list. Everything drawn after
/// the mark can be moved with [`shift`].
pub(crate) fn mark(ui: &egui::Ui) -> ShapeIdx {
    ui.ctx().graphics_mut(|g| g.entry(ui.layer_id()).next_idx())
}

/// Moves everything drawn since `start` by `dy` points. Only the painting
/// moves; hit areas stay, so hovering does not flicker at the edges.
pub(crate) fn shift(ui: &egui::Ui, start: ShapeIdx, dy: f32) {
    if dy.abs() < 0.01 {
        return;
    }
    ui.ctx().graphics_mut(|g| {
        let list = g.entry(ui.layer_id());
        let end = list.next_idx();
        list.transform_range(start, end, TSTransform::from_translation(Vec2::new(0.0, dy)));
    });
}

/// 0..1 hover progress for a card lift, eased.
pub(crate) fn hover_t(ctx: &egui::Context, id: egui::Id, hovered: bool) -> f32 {
    ctx.animate_bool_with_time_and_easing(id.with("lift"), hovered, 0.14, egui::emath::easing::cubic_out)
}

/// Eased 0..1 that overshoots to about 1.1 on the way, for things that pop in.
pub(crate) fn back_out(t: f32) -> f32 {
    const C1: f32 = 1.70158;
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + (C1 + 1.0) * t * t * t + C1 * t * t
}

/// Height in points a card rises while hovered.
pub(crate) const LIFT: f32 = 3.0;

/// A running entrance for content laid out by egui (frames, rows, columns).
pub(crate) struct Entrance {
    start: ShapeIdx,
    dy: f32,
    base: f32,
}

/// Starts the entrance of one element: fades what is drawn next and, on
/// [`end`], moves it up from `dy` points below. Always pair with [`end`].
pub(crate) fn begin(ui: &mut egui::Ui, scope: &str, group: &str, key: &str, order: usize, step: f64) -> Entrance {
    let (alpha, dy) = enter_step(ui.ctx(), scope, group, key, order, step);
    let base = ui.opacity();
    ui.set_opacity(base * alpha);
    Entrance { start: mark(ui), dy, base }
}

pub(crate) fn end(ui: &mut egui::Ui, e: Entrance) {
    ui.set_opacity(e.base);
    shift(ui, e.start, e.dy);
}

#[derive(Clone)]
struct Sections {
    scope: String,
    n: usize,
    open: Option<(ShapeIdx, f32, f32)>,
    pass: u64,
}

fn sections_id() -> egui::Id {
    egui::Id::new("page-sections")
}

fn close_section(ui: &mut egui::Ui, s: &mut Sections) {
    if let Some((start, dy, base)) = s.open.take() {
        ui.set_opacity(base);
        shift(ui, start, dy);
    }
}

/// Starts staggered section entrances for a page. `page_title` and
/// `section_title` open one section each; [`page_end`] closes the last.
pub(crate) fn page_begin(ui: &egui::Ui, scope: &str) {
    let s = Sections { scope: scope.to_string(), n: 0, open: None, pass: ui.ctx().cumulative_pass_nr() };
    ui.ctx().data_mut(|d| d.insert_temp(sections_id(), s));
}

/// Closes the previous section and starts the next one. Does nothing when
/// the page did not call [`page_begin`] in this pass.
pub(crate) fn section_next(ui: &mut egui::Ui, key: &str) {
    let ctx = ui.ctx().clone();
    let Some(mut s) = ctx.data(|d| d.get_temp::<Sections>(sections_id())) else {
        return;
    };
    if s.pass != ctx.cumulative_pass_nr() {
        ctx.data_mut(|d| d.remove::<Sections>(sections_id()));
        return;
    }
    close_section(ui, &mut s);
    let (alpha, dy) = enter_step(&ctx, &s.scope, &s.scope, key, s.n, 0.09);
    s.n += 1;
    let base = ui.opacity();
    ui.set_opacity(base * alpha);
    s.open = Some((mark(ui), dy, base));
    ctx.data_mut(|d| d.insert_temp(sections_id(), s));
}

pub(crate) fn page_end(ui: &mut egui::Ui) {
    let ctx = ui.ctx().clone();
    if let Some(mut s) = ctx.data(|d| d.get_temp::<Sections>(sections_id())) {
        close_section(ui, &mut s);
    }
    ctx.data_mut(|d| d.remove::<Sections>(sections_id()));
}
