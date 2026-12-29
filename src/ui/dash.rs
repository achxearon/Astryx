//! The middle of Home: playtime stats, worlds and servers to jump back into,
//! and the latest Minecraft patch notes.

use super::*;
use std::collections::HashMap;
use std::sync::mpsc::{channel, Receiver, Sender};

const CONTENT: &str = "https://launchercontent.mojang.com";

#[derive(Clone)]
struct Entry {
    title: String,
    detail: &'static str,
    join: launch::Join,
}

#[derive(Clone, Default)]
struct Info {
    playtime: playtime::Playtime,
    jump: Vec<Entry>,
}

struct Note {
    title: String,
    text: String,
    image: Option<egui::ColorImage>,
    texture: Option<egui::TextureHandle>,
}

enum Msg {
    Info(String, Info),
    Updates(String, Option<usize>),
    News(Vec<Note>),
}

pub(crate) struct Dash {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    /// What was read for each instance folder, and when it was asked for.
    info: HashMap<String, (f64, Info)>,
    /// Mods with a newer version; `None` while checking or if the check failed.
    updates: HashMap<String, Option<usize>>,
    news: Vec<Note>,
    news_asked: bool,
    open: Option<usize>,
}

impl Dash {
    pub(crate) fn new() -> Self {
        let (tx, rx) = channel();
        Self { tx, rx, info: HashMap::new(), updates: HashMap::new(), news: Vec::new(), news_asked: false, open: None }
    }
}

/// Up to three places: the newest worlds, then the servers on the list.
fn read_info(dir: &str) -> Info {
    let Ok(path) = launch::instance_dir(dir) else { return Info::default() };
    // Only the dates are needed, so the world sizes are not added up here.
    let mut worlds: Vec<_> = std::fs::read_dir(path.join("saves"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let time = e.path().join("level.dat").metadata().ok()?.modified().ok()?;
            Some((time, e.file_name().to_string_lossy().into_owned()))
        })
        .collect();
    worlds.sort_by(|a, b| b.cmp(a));
    let servers = crate::servers::load(&path).map(|l| l.servers).unwrap_or_default();
    // Leave one row for a server when there is one.
    let keep = if servers.is_empty() { 3 } else { 2 };
    let mut jump: Vec<Entry> = worlds
        .into_iter()
        .take(keep)
        .map(|(_, name)| Entry { title: name.clone(), detail: "World", join: launch::Join::World(name) })
        .collect();
    let room = 3 - jump.len();
    jump.extend(servers.into_iter().take(room).map(|s| Entry { title: s.name, detail: "Server", join: launch::Join::Server(s.ip) }));
    Info { playtime: playtime::load(&path), jump }
}

fn count_updates(dir: &str, version: &str, loader: &str) -> Option<usize> {
    let path = launch::instance_dir(dir).ok()?;
    let entries = modrinth::installed_entries(&path);
    modrinth::check_updates(&entries, version, loader, &Mutex::new(String::new())).ok().map(|u| u.len())
}

fn fetch_news() -> Option<Vec<Note>> {
    let get = |url: String| {
        let res = launch::shared_client().get(url).send().ok()?;
        res.error_for_status().ok()?.bytes().ok()
    };
    let index: serde_json::Value = serde_json::from_slice(&get(format!("{CONTENT}/v2/javaPatchNotes.json"))?).ok()?;
    let mut entries: Vec<&serde_json::Value> = index["entries"].as_array()?.iter().collect();
    // ISO dates sort as text; newest first.
    entries.sort_by(|a, b| b["date"].as_str().cmp(&a["date"].as_str()));
    let text = |v: &serde_json::Value| v.as_str().unwrap_or_default().to_string();
    Some(
        entries
            .into_iter()
            .take(2)
            .map(|e| Note {
                title: text(&e["title"]),
                text: text(&e["shortText"]),
                image: e["image"]["url"].as_str().and_then(|u| {
                    let img = image::load_from_memory(&get(format!("{CONTENT}{u}"))?).ok()?.thumbnail(480, 480).to_rgba8();
                    let size = [img.width() as usize, img.height() as usize];
                    Some(egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()))
                }),
                texture: None,
            })
            .collect(),
    )
}

fn duration(secs: u64) -> String {
    match (secs / 3600, secs / 60 % 60) {
        (0, m) => format!("{m}m"),
        (h, m) => format!("{h}h {m}m"),
    }
}

fn ago(then_ms: u64) -> String {
    let mins = playtime::now_ms().saturating_sub(then_ms) / 60_000;
    match mins {
        0 => "just now".to_string(),
        1..=59 => format!("{mins}m ago"),
        60..=1439 => format!("{}h ago", mins / 60),
        _ => format!("{}d ago", mins / 1440),
    }
}

impl NebulaApp {
    /// Draws between the Play button and the instance cards.
    pub(crate) fn dash_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, inst: &instance::InstanceSummary) {
        let s = design_scale(ctx);
        let screen = ctx.screen_rect();
        let now = ctx.input(|i| i.time);
        let painter = ui.painter().with_clip_rect(screen);
        while let Ok(msg) = self.dash.rx.try_recv() {
            match msg {
                Msg::Info(dir, info) => self.dash.info.entry(dir).or_default().1 = info,
                Msg::Updates(dir, n) => {
                    self.dash.updates.insert(dir, n);
                }
                Msg::News(mut notes) => {
                    for note in &mut notes {
                        note.texture = note.image.take().map(|i| ctx.load_texture("news", i, egui::TextureOptions::LINEAR));
                    }
                    self.dash.news = notes;
                }
            }
        }

        let dir = inst.dir.clone();
        // Read again now and then, so a finished session or a new world shows up.
        if self.dash.info.get(&dir).map_or(true, |(at, _)| now - at > 10.0) {
            self.dash.info.entry(dir.clone()).or_default().0 = now;
            let (tx, dir, ctx) = (self.dash.tx.clone(), dir.clone(), ctx.clone());
            thread::spawn(move || {
                let info = read_info(&dir);
                let _ = tx.send(Msg::Info(dir, info));
                ctx.request_repaint();
            });
        }
        // The update check uses the network, so only once per instance per run.
        if !inst.loader.is_empty() && !self.dash.updates.contains_key(&dir) {
            self.dash.updates.insert(dir.clone(), None);
            let (tx, dir, ctx) = (self.dash.tx.clone(), dir.clone(), ctx.clone());
            let (version, loader) = (inst.mc_version.clone(), inst.loader.clone());
            thread::spawn(move || {
                let n = count_updates(&dir, &version, &loader);
                let _ = tx.send(Msg::Updates(dir, n));
                ctx.request_repaint();
            });
        }
        if !self.dash.news_asked {
            self.dash.news_asked = true;
            let (tx, ctx) = (self.dash.tx.clone(), ctx.clone());
            thread::spawn(move || {
                let _ = tx.send(Msg::News(fetch_news().unwrap_or_default()));
                ctx.request_repaint();
            });
        }

        let top = |x: f32, y: f32| screen.left_top() + Vec2::new(x, y) * s;
        let info = self.dash.info.get(&dir).map(|(_, i)| i.clone()).unwrap_or_default();
        let round = Rounding::same(8.0 * s);
        let dim = Color32::from_white_alpha(150);
        let font = |size: f32| FontId::proportional(size * s);
        let heading = |pos: egui::Pos2, text: &str| {
            painter.text(pos, Align2::LEFT_CENTER, text, FontId::new(15.0 * s, egui::FontFamily::Name("title".into())), Color32::WHITE);
        };

        // Stats, one line under Play.
        let mut stats = Vec::new();
        if info.playtime.total_secs > 0 {
            stats.push(format!("Played {}", duration(info.playtime.total_secs)));
            stats.push(format!("Last played {}", ago(info.playtime.last_played_ms)));
        }
        match self.dash.updates.get(&dir).copied().flatten() {
            Some(1) => stats.push("1 mod update".to_string()),
            Some(n) if n > 1 => stats.push(format!("{n} mod updates")),
            _ => {}
        }
        painter.text(top(72.0, 188.0), Align2::LEFT_CENTER, stats.join("  ·  "), font(12.0), dim);

        let mut join = None;
        if !info.jump.is_empty() {
            heading(top(72.0, 230.0), "Jump back in");
        }
        for (n, entry) in info.jump.iter().enumerate() {
            let y = 248.0 + n as f32 * 52.0;
            let rect = Rect::from_min_max(top(72.0, y), top(432.0, y + 44.0));
            let row = ui
                .interact(rect, egui::Id::new(("dash-jump", n)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let hover = motion::hover_t(ctx, row.id, row.hovered());
            painter.rect_filled(rect, round, Color32::from_black_alpha((110.0 - 50.0 * hover) as u8));
            let clip = painter.with_clip_rect(Rect::from_min_max(rect.min, top(372.0, y + 44.0)));
            clip.text(top(86.0, y + 15.0), Align2::LEFT_CENTER, &entry.title, font(13.0), Color32::WHITE);
            clip.text(top(86.0, y + 31.0), Align2::LEFT_CENTER, entry.detail, font(11.0), dim);
            let ink = lerp_color(Color32::from_white_alpha(170), Color32::WHITE, hover);
            painter.text(top(418.0, y + 22.0), Align2::RIGHT_CENTER, "Join", font(12.5), ink);
            if row.clicked() && !self.is_any_launch_active() {
                join = Some(entry.join.clone());
            }
        }

        // Patch notes, against the right edge.
        let right = |x: f32, y: f32| egui::pos2(screen.right() - (32.0 + 456.0 - x) * s, screen.top() + y * s);
        if !self.dash.news.is_empty() {
            heading(right(0.0, 230.0), "What's new");
        }
        for (n, note) in self.dash.news.iter().enumerate() {
            let x = n as f32 * 236.0;
            let rect = Rect::from_min_max(right(x, 248.0), right(x + 220.0, 408.0));
            let card = ui
                .interact(rect, egui::Id::new(("dash-news", n)), Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let hover = motion::hover_t(ctx, card.id, card.hovered());
            painter.rect_filled(rect, round, Color32::from_black_alpha((140.0 - 50.0 * hover) as u8));
            if let Some(tex) = &note.texture {
                let art = Rect::from_min_max(rect.min, right(x + 220.0, 372.0));
                let size = tex.size_vec2();
                let (aspect, tex_aspect) = (art.width() / art.height(), size.x / size.y);
                let view = if aspect > tex_aspect { Vec2::new(1.0, tex_aspect / aspect) } else { Vec2::new(aspect / tex_aspect, 1.0) };
                let mut shape = egui::epaint::RectShape::filled(art, Rounding { sw: 0.0, se: 0.0, ..round }, Color32::WHITE);
                shape.fill_texture_id = tex.id();
                shape.uv = Rect::from_center_size(egui::pos2(0.5, 0.5), view);
                painter.add(shape);
            }
            let clip = painter.with_clip_rect(rect.shrink(8.0 * s));
            clip.text(right(x + 10.0, 390.0), Align2::LEFT_CENTER, &note.title, font(12.5), Color32::WHITE);
            if card.clicked() {
                self.dash.open = Some(n);
            }
        }
        if let Some(note) = self.dash.open.and_then(|n| self.dash.news.get(n)) {
            let mut open = true;
            egui::Window::new(&note.title)
                .id(egui::Id::new("dash-note"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
                .show(ctx, |ui| {
                    ui.set_width(420.0 * s);
                    ui.label(&note.text);
                });
            if !open {
                self.dash.open = None;
            }
        }

        if let Some(join) = join {
            self.start_instance_joining(dir, Some(join), ctx.clone());
        }
    }
}
