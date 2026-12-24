use crate::*;

/// Results per Browse request; CurseForge allows at most 50.
pub(crate) const PAGE_SIZE: u32 = 48;

impl NebulaApp {
    pub(crate) fn start_mod_search(&mut self, ctx: egui::Context) {
        self.fetch_mods(0, ctx);
    }

    /// Fetches the next page of the current results.
    pub(crate) fn start_mod_more(&mut self, ctx: egui::Context) {
        self.fetch_mods(self.mod_offset, ctx);
    }

    fn fetch_mods(&mut self, offset: u32, ctx: egui::Context) {
        let modpacks = self.browse_modpacks;
        // Modpacks make their own instance, so no target is needed.
        let (version, loader) = match self.mods_target() {
            Some((_, version, loader)) => (version, loader),
            None if modpacks => (String::new(), String::new()),
            None => return,
        };
        let query = self.mod_query.trim().to_string();
        if self.mod_searching {
            return;
        }
        let use_cf = self.mod_curseforge && !modpacks;
        let cf_key = self.config.cf_key();
        if use_cf && cf_key.trim().is_empty() {
            self.status = "Add your CurseForge API key in Settings first.".to_string();
            return;
        }
        let packs = self.browse_packs;
        self.mod_searching = true;
        self.mod_requested = offset;
        self.mod_failed = false;
        self.status = format!(
            "Searching {}...",
            if modpacks { "modpacks" } else { packs.map_or("mods", |k| k.plural()) }
        );
        let (tx, rx) = mpsc::channel();
        self.mod_rx = Some(rx);
        thread::spawn(move || {
            let res = match (packs, use_cf) {
                _ if modpacks => modrinth::search_modpacks(&query, PAGE_SIZE, offset),
                (Some(kind), true) => curseforge::search_packs(kind, &cf_key, &query, &version, PAGE_SIZE, offset),
                (Some(kind), false) => modrinth::search_packs(kind, &query, &version, PAGE_SIZE, offset),
                (None, true) => curseforge::search(&cf_key, &query, &version, &loader, PAGE_SIZE, offset),
                (None, false) => modrinth::search(&query, &version, &loader, PAGE_SIZE, offset),
            };
            let _ = tx.send(res);
            ctx.request_repaint();
        });
    }

    pub(crate) fn start_mod_install(&mut self, project_id: String, title: String, pick: Option<String>, ctx: egui::Context) {
        let Some((instance, version, loader)) = self.mods_target() else {
            return;
        };
        let packs = self.browse_packs;
        if packs.is_none() && loader == "Vanilla" {
            self.status = "Choose Fabric, Quilt, NeoForge or Forge to install mods.".to_string();
            return;
        }
        let Ok(instance) = launch::instance_dir(&instance) else {
            return;
        };
        let name = format!("Install {title}");
        if self
            .active_launches
            .iter()
            .any(|l| !l.done && l.name == name && l.mc_version == version)
        {
            self.status = format!("{title} is already installing.");
            return;
        }
        let id = self.next_launch_id;
        self.next_launch_id += 1;
        let progress = Arc::new(Mutex::new(String::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        self.active_launches.push(ActiveLaunch {
            id,
            name,
            mc_version: version.clone(),
            kind: LaunchKind::Install,
            status: format!("Installing {}...", packs.map_or("mod".to_string(), |k| k.singular().to_lowercase())),
            progress: String::new(),
            failed: None,
            cancelled: false,
            done: false,
            cancel: cancel.clone(),
            child: Arc::new(Mutex::new(None)),
            live: progress.clone(),
        });
        let tx = self.launch_sender();
        ctx.request_repaint();

        let launch_id = id;
        let cf_key = self.config.cf_key();
        thread::spawn(move || {
            modrinth::watch_cancel(cancel);
            let res = (|| -> Result<String> {
                let installed = if let Some(kind) = packs {
                    vec![if project_id.starts_with(curseforge::ID_PREFIX) {
                        curseforge::install_pack(kind, &cf_key, &project_id, &title, &version, &instance, &progress, pick.as_deref())?
                    } else {
                        modrinth::install_pack(kind, &project_id, &title, &version, &instance, &progress, pick.as_deref())?
                    }]
                } else if project_id.starts_with(curseforge::ID_PREFIX) {
                    curseforge::install_with_dependencies(
                        &cf_key,
                        &project_id,
                        &title,
                        &version,
                        &loader,
                        &instance,
                        &progress,
                        pick.as_deref(),
                    )?
                } else {
                    modrinth::install_with_dependencies(
                        &project_id,
                        &title,
                        &version,
                        &loader,
                        &instance,
                        &progress,
                        pick.as_deref(),
                    )?
                };
                let names = installed
                    .iter()
                    .map(|m| m.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                Ok(format!(
                    "{}: {names}",
                    packs.map_or("Mods installed".to_string(), |k| format!("{} installed", k.singular()))
                ))
            })();
            let res = if modrinth::cancel_requested() {
                Ok("Cancelled.".to_string())
            } else {
                res
            };
            let _ = tx.send((launch_id, LaunchEvent::Done(res)));
            ctx.request_repaint();
        });
    }

    pub(crate) fn start_update_check(&mut self, ctx: egui::Context) {
        let Some((_, version, loader)) = self.mods_target() else {
            return;
        };
        if self.checking_updates {
            return;
        }
        let Some(instance) = self.mods_target().and_then(|(dir, _, _)| launch::instance_dir(&dir).ok()) else {
            return;
        };
        if self.installed_mods.is_empty() {
            return;
        }
        self.checking_updates = true;
        self.status = "Checking mod updates...".to_string();
        let progress = self.progress.clone();
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        thread::spawn(move || {
            let res = modrinth::identify_local(&instance).and_then(|()| {
                let entries = modrinth::installed_entries(&instance);
                modrinth::check_updates(&entries, &version, &loader, &progress)
            });
            let _ = tx.send(res);
            ctx.request_repaint();
        });
    }

    /// Installs every pending update, one after another, as a single task.
    pub(crate) fn start_update_all(&mut self, ctx: egui::Context) {
        let Some((instance, version, loader)) = self.mods_target() else {
            return;
        };
        let Ok(instance) = launch::instance_dir(&instance) else {
            return;
        };
        let targets: Vec<(String, String)> = self
            .installed_mods
            .iter()
            .filter(|m| self.updates.iter().any(|(project, _)| project == &m.project_id))
            .map(|m| (m.project_id.clone(), m.name.clone()))
            .collect();
        let name = "Update mods".to_string();
        if targets.is_empty()
            || self
                .active_launches
                .iter()
                .any(|l| !l.done && l.name == name && l.mc_version == version)
        {
            return;
        }
        let id = self.next_launch_id;
        self.next_launch_id += 1;
        let progress = Arc::new(Mutex::new(String::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        self.active_launches.push(ActiveLaunch {
            id,
            name,
            mc_version: version.clone(),
            kind: LaunchKind::Install,
            status: "Updating mods...".to_string(),
            progress: String::new(),
            failed: None,
            cancelled: false,
            done: false,
            cancel: cancel.clone(),
            child: Arc::new(Mutex::new(None)),
            live: progress.clone(),
        });
        let tx = self.launch_sender();
        ctx.request_repaint();
        thread::spawn(move || {
            modrinth::watch_cancel(cancel);
            let mut done = Vec::new();
            let mut failed = Vec::new();
            for (project, title) in targets {
                if modrinth::cancel_requested() {
                    break;
                }
                match modrinth::install_with_dependencies(
                    &project, &title, &version, &loader, &instance, &progress, None,
                ) {
                    Ok(_) => done.push(title),
                    Err(e) => failed.push(format!("{title}: {e:#}")),
                }
            }
            let res = if modrinth::cancel_requested() {
                Ok("Cancelled.".to_string())
            } else if failed.is_empty() {
                Ok(format!("Mods installed: {}", done.join(", ")))
            } else {
                Err(anyhow::anyhow!(failed.join("; ")))
            };
            let _ = tx.send((id, LaunchEvent::Done(res)));
            ctx.request_repaint();
        });
    }

    pub(crate) fn remove_mod(&mut self, file: &str) {
        let Some((instance, _, _)) = self.mods_target() else {
            return;
        };
        let Ok(dir) = launch::instance_dir(&instance) else {
            return;
        };
        match modrinth::remove_mod(&dir, file) {
            Ok(()) => {
                self.status = format!("Removed {file}.");
                self.refresh_mods();
            }
            Err(e) => self.status = format!("Could not remove {file}: {e:#}"),
        }
    }
}
