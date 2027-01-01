//! The middle of Home: playtime stats, worlds and servers to jump back into,
//! and the latest Minecraft patch notes.

use super::*;
use super::play::PURPLE;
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
    shots: Vec<std::path::PathBuf>,
}

/// A mod with a newer version.
struct Pending {
    project: String,
    name: String,
    version: String,
}

#[derive(Default)]
struct Live {
    asked: f64,
    status: Option<crate::ping::Status>,
    icon: Option<egui::TextureHandle>,
}

struct Note {
    title: String,
    text: String,
    image: Option<egui::ColorImage>,
    texture: Option<egui::TextureHandle>,
}

enum Msg {
    Info(String, Info),
    Updates(String, Option<Vec<Pending>>),
    Ping(String, Option<crate::ping::Status>),
    Thumb(std::path::PathBuf, Option<egui::ColorImage>),
    News(Vec<Note>),
}

pub(crate) struct Dash {
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    /// What was read for each instance folder, and when it was asked for.
    info: HashMap<String, (f64, Info)>,
    /// Mods with a newer version; `None` while checking or if the check failed.
    updates: HashMap<String, Option<Vec<Pending>>>,
    live: HashMap<String, Live>,
    thumbs: HashMap<std::path::PathBuf, Option<egui::TextureHandle>>,
    news: Vec<Note>,
    news_asked: bool,
    open: Option<usize>,
}

impl Dash {
    pub(crate) fn new() -> Self {
        let (tx, rx) = channel();
        Self { tx, rx, info: HashMap::new(), updates: HashMap::new(), live: HashMap::new(), thumbs: HashMap::new(), news: Vec::new(), news_asked: false, open: None }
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
    let shots = crate::screenshots::list(&path).into_iter().take(4).map(|s| s.path).collect();
    Info { playtime: playtime::load(&path), jump, shots }
}

fn pending_updates(dir: &str, version: &str, loader: &str) -> Option<Vec<Pending>> {
    let path = launch::instance_dir(dir).ok()?;
    let entries = modrinth::installed_entries(&path);
    let found = modrinth::check_updates(&entries, version, loader, &Mutex::new(String::new())).ok()?;
    let pending = found.into_iter().map(|(project, info)| {
        let name = entries.iter().find(|e| e.project_id == project).map_or_else(|| project.clone(), |e| e.name.clone());
        Pending { project, name, version: info.version_number }
    });
    Some(pending.collect())
}

fn server_icon(ctx: &egui::Context, ip: &str, data: &str) -> Option<egui::TextureHandle> {
    use base64::Engine;
    let bytes = base64::engine::general_purpose::STANDARD.decode(data.trim()).ok()?;
    let img = image::load_from_memory(&bytes).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let color = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture(format!("dash-server-{ip}"), color, egui::TextureOptions::LINEAR))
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
                Msg::Ping(ip, status) => {
                    let icon = status.as_ref().and_then(|s| server_icon(ctx, &ip, s.favicon.as_deref()?));
                    let live = self.dash.live.entry(ip).or_default();
                    live.status = status;
                    live.icon = icon;
                }
                Msg::Thumb(path, image) => {
                    let texture = image.map(|i| ctx.load_texture("dash-shot", i, egui::TextureOptions::LINEAR));
                    self.dash.thumbs.insert(path, texture);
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
                let n = pending_updates(&dir, &version, &loader);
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
            let (mut x, mut under) = (86.0, entry.detail.to_string());
            if let launch::Join::Server(ip) = &entry.join {
                let live = self.dash.live.entry(ip.clone()).or_default();
                // Ping again after a minute.
                if live.asked == 0.0 || now - live.asked > 60.0 {
                    live.asked = now.max(0.001);
                    let (tx, ip, ctx) = (self.dash.tx.clone(), ip.clone(), ctx.clone());
                    thread::spawn(move || {
                        let status = crate::ping::ping(&ip).ok();
                        let _ = tx.send(Msg::Ping(ip, status));
                        ctx.request_repaint();
                    });
                }
                x = 122.0;
                if let Some(icon) = &live.icon {
                    let at = Rect::from_min_max(top(80.0, y + 6.0), top(112.0, y + 38.0));
                    painter.image(icon.id(), at, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                }
                match &live.status {
                    Some(st) => {
                        let motd = super::servers::drawable(ui, &st.motd).replace('\n', " ");
                        if !motd.is_empty() {
                            under = motd;
                        }
                        let text = format!("{}/{} · {} ms", st.online, st.max, st.latency_ms);
                        painter.text(top(380.0, y + 15.0), Align2::RIGHT_CENTER, text, font(11.0), dim);
                    }
                    None => under = "Server · no reply yet".to_string(),
                }
            }
            let title_clip = painter.with_clip_rect(Rect::from_min_max(rect.min, top(300.0, y + 44.0)));
            title_clip.text(top(x, y + 15.0), Align2::LEFT_CENTER, &entry.title, font(13.0), Color32::WHITE);
            clip.text(top(x, y + 31.0), Align2::LEFT_CENTER, under, font(11.0), dim);
            let ink = lerp_color(Color32::from_white_alpha(170), Color32::WHITE, hover);
            painter.text(top(418.0, y + 22.0), Align2::RIGHT_CENTER, "Join", font(12.5), ink);
            if row.clicked() && !self.is_any_launch_active() {
                join = Some(entry.join.clone());
            }
        }

        // Pending mod updates, under the jump list.
        let mut update_all = false;
        if let Some(list) = self.dash.updates.get(&dir).and_then(|u| u.as_ref()).filter(|u| !u.is_empty()) {
            heading(top(72.0, 420.0), &format!("Mod updates ({})", list.len()));
            let clip = painter.with_clip_rect(Rect::from_min_max(top(72.0, 430.0), top(432.0, 500.0)));
            for (n, m) in list.iter().take(3).enumerate() {
                let text = format!("{} → {}", m.name, m.version);
                clip.text(top(72.0, 440.0 + n as f32 * 18.0), Align2::LEFT_CENTER, text, font(12.0), dim);
            }
            if list.len() > 3 {
                painter.text(top(72.0, 494.0), Align2::LEFT_CENTER, format!("+{} more", list.len() - 3), font(11.0), dim);
            }
            let rect = Rect::from_min_max(top(72.0, 508.0), top(184.0, 536.0));
            let button = ui.interact(rect, egui::Id::new("dash-update"), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            painter.rect_filled(rect, round, Color32::from_white_alpha(if button.hovered() { 48 } else { 24 }));
            painter.text(rect.center(), Align2::CENTER_CENTER, "Update all", font(12.5), Color32::WHITE);
            update_all = button.clicked() && !self.is_any_launch_active();
        }

        // Screenshots and the last 7 days, under the patch notes.
        let right = |x: f32, y: f32| egui::pos2(screen.right() - (32.0 + 456.0 - x) * s, screen.top() + y * s);
        if !info.shots.is_empty() {
            heading(right(0.0, 428.0), "Screenshots");
        }
        for (n, path) in info.shots.iter().enumerate() {
            if !self.dash.thumbs.contains_key(path) {
                self.dash.thumbs.insert(path.clone(), None);
                let (tx, path, ctx) = (self.dash.tx.clone(), path.clone(), ctx.clone());
                thread::spawn(move || {
                    let image = image::open(&path).ok().map(|i| {
                        let i = i.thumbnail(240, 135).to_rgba8();
                        egui::ColorImage::from_rgba_unmultiplied([i.width() as usize, i.height() as usize], i.as_raw())
                    });
                    let _ = tx.send(Msg::Thumb(path, image));
                    ctx.request_repaint();
                });
            }
            let x = n as f32 * 116.0;
            let rect = Rect::from_min_max(right(x, 442.0), right(x + 108.0, 503.0));
            let shot = ui.interact(rect, egui::Id::new(("dash-shot", n)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            painter.rect_filled(rect, Rounding::ZERO, Color32::from_black_alpha(110));
            if let Some(Some(tex)) = self.dash.thumbs.get(path) {
                let tint = Color32::from_gray(if shot.hovered() { 255 } else { 215 });
                painter.image(tex.id(), rect, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), tint);
            }
            if shot.clicked() {
                open_path(path);
            }
        }
        if info.playtime.total_secs > 0 {
            heading(right(0.0, 522.0), "Last 7 days");
            let today = chrono::Local::now().date_naive();
            let days: Vec<_> = (0..7u64).rev().filter_map(|b| today.checked_sub_days(chrono::Days::new(b))).collect();
            let secs: Vec<u64> = days.iter().map(|d| info.playtime.days.get(&d.format("%Y-%m-%d").to_string()).copied().unwrap_or(0)).collect();
            let most = secs.iter().copied().max().unwrap_or(0).max(1);
            for (n, (day, t)) in days.iter().zip(&secs).enumerate() {
                let x = n as f32 * 34.0;
                let h = (28.0 * *t as f32 / most as f32).max(2.0);
                let bar = Rect::from_min_max(right(x, 562.0 - h), right(x + 24.0, 562.0));
                painter.rect_filled(bar, Rounding::ZERO, if *t > 0 { PURPLE } else { Color32::from_white_alpha(40) });
                painter.text(right(x + 12.0, 573.0), Align2::CENTER_CENTER, day.format("%a").to_string(), font(9.5), dim);
                if ui.rect_contains_pointer(Rect::from_min_max(right(x, 534.0), right(x + 24.0, 562.0))) {
                    painter.text(right(250.0, 552.0), Align2::LEFT_CENTER, duration(*t), font(12.0), Color32::WHITE);
                }
            }
        }

        // ASCII black hole above the patch notes; it stops repainting when unfocused.
        painter.text(
            right(228.0, 136.0),
            Align2::CENTER_CENTER,
            ascii_hole(ctx.input(|i| i.time) as f32),
            FontId::monospace(9.0 * s),
            PURPLE,
        );
        if ctx.input(|i| i.focused) {
            ctx.request_repaint_after(std::time::Duration::from_millis(80));
        }

        #[cfg(target_os = "linux")]
        {
            let y = 248.0 + info.jump.len() as f32 * 52.0 + 26.0;
            heading(top(72.0, y), "Now playing");
            let rect = Rect::from_min_max(top(72.0, y + 18.0), top(432.0, y + 70.0));
            super::music::card(ui, ctx, &painter, rect, s);
        }

        // Patch notes, against the right edge.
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

        if update_all {
            if let (Ok(path), Some(Some(list))) = (launch::instance_dir(&dir), self.dash.updates.insert(dir.clone(), Some(Vec::new()))) {
                let (version, loader) = (inst.mc_version.clone(), inst.loader.clone());
                self.world_task("Update mods".to_string(), ctx, move |progress| {
                    let mut failed = Vec::new();
                    for m in &list {
                        if let Err(e) = modrinth::install_with_dependencies(&m.project, &m.name, &version, &loader, &path, progress, None) {
                            failed.push(format!("{}: {e:#}", m.name));
                        }
                    }
                    if !failed.is_empty() {
                        anyhow::bail!(failed.join("; "));
                    }
                    Ok(format!("Updated {} mod(s).", list.len()))
                });
            }
        }
        if let Some(join) = join {
            self.start_instance_joining(dir, Some(join), ctx.clone());
        }
    }
}

/// One frame of the ASCII black hole: a dark centre, a photon ring and a turning disk.
fn ascii_hole(t: f32) -> String {
    const COLS: usize = 64;
    const ROWS: usize = 15;
    const SHADES: &[u8] = b".:-=+*#%@";
    let mut out = String::with_capacity((COLS + 1) * ROWS);
    for row in 0..ROWS {
        for col in 0..COLS {
            // Character cells are about twice as tall as they are wide.
            let x = col as f32 - (COLS - 1) as f32 / 2.0;
            let y = (row as f32 - (ROWS - 1) as f32 / 2.0) * 2.0;
            let r = x.hypot(y);
            let (dx, dy) = (x / 30.0, y / 6.5);
            let d = dx.hypot(dy);
            let disk = (0.36..1.05).contains(&d) && (y > 0.0 || r > 11.5);
            let light = if disk {
                // Inner orbits turn faster than outer ones.
                let spin = dy.atan2(dx) * 3.0 - t * 2.4 / d + d * 11.0;
                (1.15 - d) * (0.75 + 0.45 * spin.sin())
            } else if r < 10.0 {
                0.0
            } else {
                let glow = (1.0 - (r - 11.5).abs() / 2.6).max(0.0);
                glow * (0.65 + 0.2 * (y.atan2(x) * 2.0 - t * 1.6).sin())
            };
            if light < 0.08 {
                out.push(' ');
            } else {
                let i = (light.min(1.0) * (SHADES.len() - 1) as f32) as usize;
                out.push(SHADES[i] as char);
            }
        }
        out.push('\n');
    }
    out
}
