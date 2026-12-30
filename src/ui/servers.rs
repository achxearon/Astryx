//! Servers tab of the instance view.

use super::*;
use crate::{ping, servers};
use base64::Engine;
use std::collections::HashMap;
use std::path::Path;

const GREEN: Color32 = Color32::from_rgb(90, 200, 120);
const RED: Color32 = Color32::from_rgb(210, 90, 90);

enum Live {
    Checking,
    Online(ping::Status),
    Offline(String),
}

struct Edit {
    /// Index in the list, or `None` for a new server.
    index: Option<usize>,
    name: String,
    ip: String,
    error: String,
}

pub(crate) struct ServerState {
    /// Instance the list belongs to; cleared to reload it.
    pub(crate) dir: String,
    list: servers::ServerList,
    error: Option<String>,
    live: HashMap<String, Live>,
    textures: HashMap<String, egui::TextureHandle>,
    edit: Option<Edit>,
    confirm_remove: Option<usize>,
    tx: Sender<(String, Result<ping::Status, String>)>,
    rx: Receiver<(String, Result<ping::Status, String>)>,
}

impl Default for ServerState {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        ServerState {
            dir: String::new(),
            list: servers::ServerList::default(),
            error: None,
            live: HashMap::new(),
            textures: HashMap::new(),
            edit: None,
            confirm_remove: None,
            tx,
            rx,
        }
    }
}

enum Action {
    Edit(usize),
    Remove(usize),
}

impl ServerState {
    fn refresh(&mut self, ctx: &egui::Context) {
        let addresses: Vec<String> = self.list.servers.iter().map(|s| s.ip.clone()).collect();
        for ip in addresses {
            self.check(&ip, ctx);
        }
    }

    fn check(&mut self, ip: &str, ctx: &egui::Context) {
        if matches!(self.live.get(ip), Some(Live::Checking)) {
            return;
        }
        self.live.insert(ip.to_string(), Live::Checking);
        let (tx, ctx, ip) = (self.tx.clone(), ctx.clone(), ip.to_string());
        thread::spawn(move || {
            let result = ping::ping(&ip).map_err(|e| format!("{e:#}"));
            let _ = tx.send((ip, result));
            ctx.request_repaint();
        });
    }

    /// Saved icon first, else the one the server just sent.
    fn texture(&mut self, ctx: &egui::Context, index: usize) -> Option<egui::TextureHandle> {
        let server = &self.list.servers[index];
        if let Some(t) = self.textures.get(&server.ip) {
            return Some(t.clone());
        }
        let favicon = match self.live.get(&server.ip) {
            Some(Live::Online(status)) => status.favicon.clone(),
            _ => None,
        };
        let data = server.icon.clone().or(favicon)?;
        let bytes = base64::engine::general_purpose::STANDARD.decode(data.trim()).ok()?;
        let image = image::load_from_memory(&bytes).ok()?.to_rgba8();
        let size = [image.width() as usize, image.height() as usize];
        let color = egui::ColorImage::from_rgba_unmultiplied(size, image.as_raw());
        let texture = ctx.load_texture(format!("server-{}", server.ip), color, egui::TextureOptions::LINEAR);
        self.textures.insert(server.ip.clone(), texture.clone());
        Some(texture)
    }
}

impl NebulaApp {
    pub(crate) fn detail_servers(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, path: Option<&Path>) {
        let Some(path) = path else { return };
        let key = path.to_string_lossy().into_owned();
        if self.servers.dir != key {
            let state = &mut self.servers;
            state.dir = key;
            state.live.clear();
            state.textures.clear();
            state.edit = None;
            state.confirm_remove = None;
            match servers::load(path) {
                Ok(list) => {
                    state.list = list;
                    state.error = None;
                    state.refresh(ctx);
                }
                Err(e) => {
                    state.list = servers::ServerList::default();
                    state.error = Some(format!("{e:#}"));
                }
            }
        }
        while let Ok((ip, result)) = self.servers.rx.try_recv() {
            let entry = match result {
                Ok(status) => Live::Online(status),
                Err(e) => Live::Offline(e),
            };
            self.servers.live.insert(ip, entry);
        }
        if self.servers.live.values().any(|l| matches!(l, Live::Checking)) {
            ctx.request_repaint_after(std::time::Duration::from_millis(200));
        }

        let idle = !self.is_any_launch_active();
        let broken = self.servers.error.is_some();
        ui.horizontal(|ui| {
            if ui.add_enabled(idle && !broken, primary_button("Add server").small()).clicked() {
                self.servers.edit = Some(Edit { index: None, name: String::new(), ip: String::new(), error: String::new() });
            }
            if ui.add_enabled(!broken, ghost_button("Refresh")).clicked() {
                self.servers.refresh(ctx);
            }
        });
        ui.add_space(8.0);

        if let Some(error) = &self.servers.error {
            ui.label(RichText::new(error).color(RED));
            ui.label(RichText::new("servers.dat was not changed.").color(MUTED).size(12.0));
            return;
        }
        if !idle {
            ui.label(RichText::new("The list is read-only while a task or the game is running.").color(MUTED).size(12.0));
            ui.add_space(6.0);
        }

        self.edit_form(ui, ctx, path);

        if self.servers.list.servers.is_empty() && self.servers.edit.is_none() {
            ui.label(RichText::new("No servers yet. Add one to see its status here.").color(MUTED));
        }

        let mut action = None;
        let mut join = None;
        for index in 0..self.servers.list.servers.len() {
            let texture = self.servers.texture(ctx, index);
            let state = &self.servers;
            let server = &state.list.servers[index];
            let confirming = state.confirm_remove == Some(index);
            let mut confirm = state.confirm_remove;
            let entrance = motion::begin(ui, "servers", "servers", &server.ip, index, 0.06);
            card_frame().inner_margin(egui::Margin::symmetric(18.0, 12.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    match &texture {
                        Some(t) => {
                            ui.image((t.id(), Vec2::splat(48.0)));
                        }
                        None => {
                            ui.allocate_space(Vec2::splat(48.0));
                        }
                    }
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&server.name).size(15.0));
                        ui.label(RichText::new(&server.ip).color(MUTED).size(12.0));
                        match state.live.get(&server.ip) {
                            None | Some(Live::Checking) => {
                                ui.label(RichText::new("Checking...").color(MUTED).size(12.0));
                            }
                            Some(Live::Online(s)) => {
                                let motd = drawable(ui, &s.motd);
                                if !motd.is_empty() {
                                    ui.label(RichText::new(motd).size(12.0));
                                }
                                let mut info = format!("{}/{} players", s.online, s.max);
                                if !s.version.is_empty() {
                                    info = format!("{info} · {}", s.version);
                                }
                                ui.horizontal(|ui| {
                                    ui.label(RichText::new(format!("Online · {} ms", s.latency_ms)).color(GREEN).size(12.0));
                                    ui.label(RichText::new(info).color(MUTED).size(12.0));
                                });
                            }
                            Some(Live::Offline(e)) => {
                                ui.label(RichText::new(format!("Offline · {e}")).color(RED).size(12.0));
                            }
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if confirming {
                            if ui.button("Keep").clicked() {
                                confirm = None;
                            }
                            let red = egui::Button::new(RichText::new("Remove").color(Color32::WHITE))
                                .fill(Color32::from_rgb(190, 60, 60));
                            if ui.add_enabled(idle, red).clicked() {
                                action = Some(Action::Remove(index));
                            }
                        } else {
                            if ui.add(primary_button("Join").small()).clicked() {
                                join = Some(server.ip.clone());
                            }
                            if ui.add_enabled_ui(idle, |ui| trash_button(ui, "Remove")).inner.clicked() {
                                confirm = Some(index);
                            }
                            if ui.add_enabled(idle, ghost_button("Edit")).clicked() {
                                action = Some(Action::Edit(index));
                            }
                        }
                    });
                });
            });
            motion::end(ui, entrance);
            self.servers.confirm_remove = confirm;
        }

        if let (Some(ip), Some(dir)) = (join, path.file_name()) {
            self.start_instance_joining(dir.to_string_lossy().into_owned(), Some(launch::Join::Server(ip)), ctx.clone());
        }

        match action {
            Some(Action::Edit(index)) => {
                let server = &self.servers.list.servers[index];
                self.servers.edit = Some(Edit {
                    index: Some(index),
                    name: server.name.clone(),
                    ip: server.ip.clone(),
                    error: String::new(),
                });
                self.servers.confirm_remove = None;
            }
            Some(Action::Remove(index)) => {
                let mut list = self.servers.list.clone();
                let removed = list.servers.remove(index);
                match servers::save(path, &list) {
                    Ok(()) => {
                        self.servers.list = list;
                        self.servers.live.remove(&removed.ip);
                        self.servers.textures.remove(&removed.ip);
                        self.status = format!("Removed {}.", removed.name);
                    }
                    Err(e) => self.status = format!("{e:#}"),
                }
                self.servers.confirm_remove = None;
            }
            None => {}
        }
    }

    fn edit_form(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, path: &Path) {
        let Some(edit) = self.servers.edit.as_mut() else { return };
        let (mut save, mut cancel) = (false, false);
        card_frame().inner_margin(egui::Margin::same(18.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(if edit.index.is_some() { "Edit server" } else { "Add server" }).size(15.0));
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Name").color(MUTED).size(13.0));
                ui.add(egui::TextEdit::singleline(&mut edit.name).hint_text("Minecraft Server").desired_width(220.0));
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Address").color(MUTED).size(13.0));
                ui.add(egui::TextEdit::singleline(&mut edit.ip).hint_text("play.example.com").desired_width(220.0));
            });
            if !edit.error.is_empty() {
                ui.label(RichText::new(&edit.error).color(RED).size(12.0));
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                save = ui.add(primary_button("Save").small()).clicked();
                cancel = ui.add(ghost_button("Cancel")).clicked();
            });
        });
        ui.add_space(8.0);

        if cancel {
            self.servers.edit = None;
            return;
        }
        if !save {
            return;
        }
        let (name, ip) = (edit.name.trim().to_string(), edit.ip.trim().to_string());
        if let Err(e) = ping::parse_address(&ip) {
            edit.error = format!("{e:#}.");
            return;
        }
        let name = if name.is_empty() { "Minecraft Server".to_string() } else { name };
        let index = edit.index;

        let mut list = self.servers.list.clone();
        match index {
            Some(i) => {
                list.servers[i].name = name;
                list.servers[i].set_address(&ip);
            }
            None => list.servers.push(servers::Server::new(&name, &ip)),
        }
        match servers::save(path, &list) {
            Ok(()) => {
                if let Some(old) = index.map(|i| self.servers.list.servers[i].ip.clone()) {
                    if old != ip {
                        self.servers.live.remove(&old);
                        self.servers.textures.remove(&old);
                    }
                }
                self.servers.list = list;
                self.servers.edit = None;
                self.servers.check(&ip, ctx);
            }
            Err(e) => {
                if let Some(edit) = self.servers.edit.as_mut() {
                    edit.error = format!("{e:#}");
                }
            }
        }
    }
}

/// The MOTD without characters the UI font cannot draw (they show as boxes).
pub(crate) fn drawable(ui: &egui::Ui, text: &str) -> String {
    let font = egui::FontId::proportional(12.0);
    let kept: String = ui.fonts(|f| {
        text.chars()
            .filter(|&c| c == '\n' || f.has_glyph(&font, c))
            .collect()
    });
    kept.lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}
