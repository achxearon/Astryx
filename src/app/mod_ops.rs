use crate::*;

impl NebulaApp {
    pub(crate) fn start_mod_search(&mut self, ctx: egui::Context) {
        let Some((_, version, loader)) = self.mods_target() else {
            return;
        };
        let query = self.mod_query.trim().to_string();
        if self.mod_searching {
            return;
        }
        let use_cf = self.mod_curseforge;
        let cf_key = self.config.cf_key();
        if use_cf && cf_key.trim().is_empty() {
            self.status = "Add your CurseForge API key in Settings first.".to_string();
            return;
        }
        let packs = self.browse_packs;
        self.mod_searching = true;
        self.status = if packs { "Searching resource packs..." } else { "Searching mods..." }.to_string();
        let (tx, rx) = mpsc::channel();
        self.mod_rx = Some(rx);
        thread::spawn(move || {
            let res = match (packs, use_cf) {
                (true, true) => curseforge::search_packs(&cf_key, &query, &version, 20),
                (true, false) => modrinth::search_packs(&query, &version, 20),
                (false, true) => curseforge::search(&cf_key, &query, &version, &loader, 20),
                (false, false) => modrinth::search(&query, &version, &loader, 20),
            };
            let _ = tx.send(res);
            ctx.request_repaint();
        });
    }

    pub(crate) fn start_mod_install(&mut self, project_id: String, title: String, ctx: egui::Context) {
        let Some((instance, version, loader)) = self.mods_target() else {
            return;
        };
        let packs = self.browse_packs;
        if !packs && loader == "Vanilla" {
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
        self.active_launches.push(ActiveLaunch {
            id,
            name,
            mc_version: version.clone(),
            kind: LaunchKind::Install,
            status: if packs { "Installing resource pack..." } else { "Installing mod..." }.to_string(),
            progress: String::new(),
            failed: None,
            cancelled: false,
            done: false,
            cancel: Arc::new(AtomicBool::new(false)),
            child: Arc::new(Mutex::new(None)),
            live: progress.clone(),
        });
        let tx = self.launch_sender();
        ctx.request_repaint();

        let launch_id = id;
        let cf_key = self.config.cf_key();
        thread::spawn(move || {
            let res = (|| -> Result<String> {
                let installed = if packs {
                    vec![if project_id.starts_with(curseforge::ID_PREFIX) {
                        curseforge::install_pack(&cf_key, &project_id, &title, &version, &instance, &progress)?
                    } else {
                        modrinth::install_pack(&project_id, &title, &version, &instance, &progress)?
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
                    )?
                } else {
                    modrinth::install_with_dependencies(
                        &project_id,
                        &title,
                        &version,
                        &loader,
                        &instance,
                        &progress,
                    )?
                };
                let names = installed
                    .iter()
                    .map(|m| m.name.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                Ok(format!(
                    "{}: {names}",
                    if packs { "Resource pack installed" } else { "Mods installed" }
                ))
            })();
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
        let entries = self.installed_mods.clone();
        if entries.iter().all(|m| m.project_id.is_empty() || !m.explicit) {
            self.status = "No Modrinth mods to check.".to_string();
            return;
        }
        self.checking_updates = true;
        self.status = "Checking mod updates...".to_string();
        let progress = self.progress.clone();
        let (tx, rx) = mpsc::channel();
        self.update_rx = Some(rx);
        thread::spawn(move || {
            let res = modrinth::check_updates(&entries, &version, &loader, &progress);
            let _ = tx.send(res);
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
