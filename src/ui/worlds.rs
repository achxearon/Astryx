//! Worlds tab of the instance view.

use super::*;
use crate::fsutil::human_size;
use crate::worlds;
use std::path::Path;

#[derive(Default)]
pub(crate) struct WorldState {
    /// Instance the lists belong to; cleared to reload them.
    pub(crate) dir: String,
    list: Vec<worlds::World>,
    backups: Vec<String>,
    confirm_delete: Option<String>,
}

enum Action {
    Backup(String),
    Restore(String),
    Delete(String),
}

impl NebulaApp {
    pub(crate) fn detail_worlds(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, path: Option<&Path>) {
        let Some(path) = path else { return };
        let key = path.to_string_lossy().into_owned();
        if self.worlds.dir != key {
            self.worlds = WorldState {
                dir: key,
                list: worlds::list(path),
                backups: worlds::backups(path),
                confirm_delete: None,
            };
        }
        let idle = !self.is_any_launch_active();
        let mut action = None;

        if self.worlds.list.is_empty() {
            ui.label(RichText::new("No worlds yet. Play once to create one.").color(MUTED));
        }
        let confirming = self.worlds.confirm_delete.clone();
        let mut confirm = confirming.clone();
        for (i, world) in self.worlds.list.iter().enumerate() {
            let entrance = motion::begin(ui, "worlds", "worlds", &world.name, i, 0.06);
            card_frame().inner_margin(egui::Margin::symmetric(18.0, 12.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&world.name).size(15.0));
                        let info = format!("{} · {}", human_size(world.size), worlds::ago(world.last_played));
                        ui.label(RichText::new(info).color(MUTED).size(12.0));
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if confirming.as_deref() == Some(world.name.as_str()) {
                            if ui.button("Keep").clicked() {
                                confirm = None;
                            }
                            let red = egui::Button::new(RichText::new("Delete").color(Color32::WHITE))
                                .fill(Color32::from_rgb(190, 60, 60));
                            if ui.add_enabled(idle, red).clicked() {
                                action = Some(Action::Delete(world.name.clone()));
                            }
                            ui.label(RichText::new("Delete for good? Close the game first.").color(MUTED));
                        } else {
                            if ui.add_enabled(idle, ghost_button("Delete")).clicked() {
                                confirm = Some(world.name.clone());
                            }
                            if ui.add_enabled(idle, ghost_button("Back up")).clicked() {
                                action = Some(Action::Backup(world.name.clone()));
                            }
                        }
                    });
                });
            });
            motion::end(ui, entrance);
        }
        self.worlds.confirm_delete = confirm;

        if !self.worlds.backups.is_empty() {
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Backups").size(18.0));
                if ui.add(ghost_button("Open folder")).clicked() {
                    open_path(&worlds::backups_dir(path));
                }
            });
            for backup in &self.worlds.backups {
                ui.horizontal(|ui| {
                    if ui.add_enabled(idle, ghost_button("Restore")).clicked() {
                        action = Some(Action::Restore(backup.clone()));
                    }
                    ui.label(RichText::new(backup.trim_end_matches(".zip").replace("__", " · ")).color(MUTED));
                });
            }
        }

        match action {
            Some(Action::Backup(world)) => {
                let instance = path.to_path_buf();
                self.world_task(format!("Back up {world}"), ctx, move |progress| {
                    worlds::backup(&instance, &world, progress).map(|()| "World backed up.".to_string())
                });
            }
            Some(Action::Restore(backup)) => {
                let instance = path.to_path_buf();
                self.world_task("Restore world".to_string(), ctx, move |progress| {
                    worlds::restore(&instance, &backup, progress).map(|name| format!("World restored as {name}."))
                });
            }
            Some(Action::Delete(world)) => {
                self.status = match worlds::delete(path, &world) {
                    Ok(()) => format!("Deleted {world}."),
                    Err(e) => format!("{e:#}"),
                };
                self.worlds.dir.clear();
            }
            None => {}
        }
    }

    /// Runs a backup or restore as a cancellable card in the task panel.
    pub(crate) fn world_task(
        &mut self,
        name: String,
        ctx: &egui::Context,
        work: impl FnOnce(&Mutex<String>) -> Result<String> + Send + 'static,
    ) {
        let id = self.next_launch_id;
        self.next_launch_id += 1;
        let progress = Arc::new(Mutex::new(String::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        self.active_launches.push(ActiveLaunch {
            id,
            name,
            mc_version: String::new(),
            kind: LaunchKind::Task,
            status: String::new(),
            progress: String::new(),
            failed: None,
            cancelled: false,
            done: false,
            cancel: cancel.clone(),
            child: Arc::new(Mutex::new(None)),
            live: progress.clone(),
        });
        let tx = self.launch_sender();
        let ctx = ctx.clone();
        thread::spawn(move || {
            modrinth::watch_cancel(cancel);
            let result = work(&progress);
            let result = if modrinth::cancel_requested() { Ok("Cancelled.".to_string()) } else { result };
            let _ = tx.send((id, LaunchEvent::Done(result)));
            ctx.request_repaint();
        });
    }
}
