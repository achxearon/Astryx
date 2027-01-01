//! Now-playing card on Home. Talks to any MPRIS player (Spotify and others)
//! through `busctl`, which ships with systemd.

use super::*;
use crate::ui::play::PURPLE;
use std::process::Command;
use std::sync::{Mutex, OnceLock};

const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";

#[derive(Clone, Default)]
struct Track {
    bus: String,
    title: String,
    artist: String,
    playing: bool,
}

#[derive(Default)]
struct State {
    track: Option<Track>,
    asked: f64,
    busy: bool,
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(Default::default)
}

fn busctl(args: &[&str]) -> Option<serde_json::Value> {
    // The AppImage's library path must not reach the host's tool.
    let out = Command::new("busctl").env_remove("LD_LIBRARY_PATH").args(["--user", "--json=short", "--timeout=2"]).args(args).output().ok()?;
    out.status.success().then(|| serde_json::from_slice(&out.stdout).unwrap_or_default())
}

fn property(bus: &str, name: &str) -> Option<serde_json::Value> {
    busctl(&["get-property", bus, PATH, PLAYER, name]).map(|v| v["data"].clone())
}

/// The player that is playing, else the first one found.
fn read_track() -> Option<Track> {
    let names = busctl(&["call", "org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "ListNames"])?;
    let mut first = None;
    for bus in names["data"][0].as_array()?.iter().filter_map(|n| n.as_str()) {
        if !bus.starts_with("org.mpris.MediaPlayer2.") {
            continue;
        }
        let playing = property(bus, "PlaybackStatus").is_some_and(|v| v == "Playing");
        let meta = property(bus, "Metadata").unwrap_or_default();
        let artist = meta["xesam:artist"]["data"]
            .as_array()
            .map(|a| a.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>().join(", "))
            .unwrap_or_default();
        let title = meta["xesam:title"]["data"].as_str().unwrap_or_default().to_string();
        let track = Track { bus: bus.to_string(), title, artist, playing };
        if playing {
            return Some(track);
        }
        first.get_or_insert(track);
    }
    first
}

fn refresh(ctx: &egui::Context) {
    let ctx = ctx.clone();
    thread::spawn(move || {
        let track = read_track();
        if let Ok(mut s) = state().lock() {
            s.track = track;
            s.busy = false;
        }
        ctx.request_repaint();
    });
}

/// Draws the card in `rect`; `s` is the Home design scale.
pub(super) fn card(ui: &mut egui::Ui, ctx: &egui::Context, painter: &egui::Painter, rect: Rect, s: f32) {
    let now = ctx.input(|i| i.time);
    let track = {
        let Ok(mut st) = state().lock() else { return };
        if !st.busy && (st.asked == 0.0 || now - st.asked > 2.0) {
            st.busy = true;
            st.asked = now.max(0.001);
            refresh(ctx);
        }
        st.track.clone()
    };
    if ctx.input(|i| i.focused) {
        ctx.request_repaint_after(std::time::Duration::from_secs(2));
    }

    painter.rect_filled(rect, Rounding::ZERO, Color32::from_black_alpha(110));
    let font = |size: f32| FontId::proportional(size * s);
    let dim = Color32::from_white_alpha(150);
    let left = rect.left() + 14.0 * s;
    let Some(track) = track else {
        painter.text(egui::pos2(left, rect.center().y), Align2::LEFT_CENTER, "Nothing playing. Open a music player.", font(12.0), dim);
        return;
    };
    let clip = painter.with_clip_rect(Rect::from_min_max(rect.min, egui::pos2(rect.right() - 150.0 * s, rect.bottom())));
    let title = if track.title.is_empty() { "Unknown track" } else { &track.title };
    clip.text(egui::pos2(left, rect.center().y - 9.0 * s), Align2::LEFT_CENTER, title, font(13.0), Color32::WHITE);
    clip.text(egui::pos2(left, rect.center().y + 10.0 * s), Align2::LEFT_CENTER, &track.artist, font(11.5), dim);

    let toggle = if track.playing { "Pause" } else { "Play" };
    for (n, (label, method)) in [("Prev", "Previous"), (toggle, "PlayPause"), ("Next", "Next")].into_iter().enumerate() {
        let x = rect.right() - (144.0 - n as f32 * 48.0) * s;
        let button = Rect::from_min_size(egui::pos2(x, rect.top()), Vec2::new(46.0 * s, rect.height()));
        let response = ui
            .interact(button, egui::Id::new(("music", n)), Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        let colour = if response.hovered() { PURPLE } else { Color32::WHITE };
        painter.text(button.center(), Align2::CENTER_CENTER, label, font(12.0), colour);
        if response.clicked() {
            let (bus, ctx) = (track.bus.clone(), ctx.clone());
            thread::spawn(move || {
                busctl(&["call", &bus, PATH, PLAYER, method]);
                thread::sleep(std::time::Duration::from_millis(300));
                if let Ok(mut s) = state().lock() {
                    s.asked = 0.0;
                }
                ctx.request_repaint();
            });
        }
    }
}
