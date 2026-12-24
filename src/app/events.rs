use crate::*;

impl NebulaApp {
    pub(crate) fn poll_receivers(&mut self, ctx: &egui::Context) {
        if let Some(rx) = &self.auth_rx {
            match rx.try_recv() {
                Ok(auth::AuthEvent::Code(info)) => {
                    self.auth_pending = Some(info);
                    self.status = "Waiting for Microsoft sign-in...".to_string();
                }
                Ok(auth::AuthEvent::Done(res)) => {
                    self.auth_rx = None;
                    self.auth_pending = None;
                    match res {
                        Ok(session) => {
                            self.status = format!("Signed in as {}.", session.name);
                            self.session = Some(session);
                            self.accounts = auth::list_accounts();
                        }
                        Err(e) => self.status = format!("Sign-in error: {e:#}"),
                    }
                }
                Err(mpsc::TryRecvError::Empty) => {}
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.auth_rx = None;
                    self.auth_pending = None;
                }
            }
        }
        if let Some(rx) = &self.ver_rx {
            if let Ok(res) = rx.try_recv() {
                self.loading_versions = false;
                self.ver_rx = None;
                match res {
                    Ok(versions) => {
                        self.status = format!("Loaded {} versions.", versions.len());
                        self.versions = versions;
                        if self.selected_version.is_none() && !self.versions.is_empty() {
                            self.selected_version = Some(0);
                        }
                    }
                    Err(e) => self.status = format!("Error: {e:#}"),
                }
            }
        }
        if let Some(rx) = &self.mod_rx {
            if let Ok(res) = rx.try_recv() {
                self.mod_searching = false;
                self.mod_rx = None;
                match res {
                    Ok(hits) => {
                        let offset = self.mod_requested;
                        // A later page is stale once the list was cleared or replaced.
                        if offset == 0 || (offset == self.mod_offset && !self.mod_results.is_empty()) {
                            let full = hits.len() as u32 == crate::app::mod_ops::PAGE_SIZE;
                            if offset == 0 {
                                self.mod_results.clear();
                            }
                            self.mod_offset = offset + hits.len() as u32;
                            // Neither site serves results past 10,000.
                            self.mod_more = full && self.mod_offset + crate::app::mod_ops::PAGE_SIZE <= 10_000;
                            let mut seen: std::collections::HashSet<String> =
                                self.mod_results.iter().map(|h| h.project_id.clone()).collect();
                            self.mod_results
                                .extend(hits.into_iter().filter(|h| seen.insert(h.project_id.clone())));
                        }
                        if self.page == Page::Mods {
                            let noun = if self.browse_modpacks { "modpacks" } else { self.browse_packs.map_or("mods", |k| k.plural()) };
                            self.status = format!("Showing {} {noun}.", self.mod_results.len());
                        } else {
                            self.status.clear();
                        }
                    }
                    Err(e) => {
                        self.mod_failed = self.mod_requested > 0;
                        self.status = format!("Mod search error: {e:#}");
                    }
                }
            }
        }
        if let Some(rx) = &self.update_rx {
            if let Ok(res) = rx.try_recv() {
                self.checking_updates = false;
                self.update_rx = None;
                match res {
                    Ok(updates) => {
                        self.status = if updates.is_empty() {
                            "All mods are up to date.".to_string()
                        } else {
                            format!("{} mod update(s) available.", updates.len())
                        };
                        // Picks up mods the check has just identified.
                        self.refresh_mods();
                        self.updates = updates;
                    }
                    Err(e) => self.status = format!("Update check error: {e:#}"),
                }
            }
        }
        // Poll launch events from all in-flight tasks.
        if let Some(rx) = &self.launch_rx {
            let mut events: Vec<(u64, LaunchEvent)> = Vec::new();
            while let Ok(e) = rx.try_recv() {
                events.push(e);
            }
            for (id, event) in events {
                match event {
                    LaunchEvent::Progress(msg) => {
                        if let Some(launch) = self.active_launches.iter_mut().find(|l| l.id == id)
                        {
                            launch.progress = msg.clone();
                            launch.status = msg;
                        }
                    }
                    LaunchEvent::Done(res) => {
                        let is_import = res
                            .as_ref()
                            .ok()
                            .map(|m| m.starts_with("Imported modpack"))
                            .unwrap_or(false);
                        let is_pack = res
                            .as_ref()
                            .ok()
                            .map(|m| m.starts_with("Resource pack installed") || m.starts_with("Shader pack installed"))
                            .unwrap_or(false);
                        let is_mods = matches!(&res, Ok(m) if m.starts_with("Mods installed"));
                        let is_cancelled = matches!(&res, Ok(m) if m == "Cancelled.");
                        let is_launched = res
                            .as_ref()
                            .ok()
                            .map(|m| m == "Launched.")
                            .unwrap_or(false);
                        if let Some(pos) = self
                            .active_launches
                            .iter()
                            .position(|l| l.id == id)
                        {
                            let launch = &mut self.active_launches[pos];
                            launch.done = true;
                            // A cancelled step ends in an error; that is not a failure.
                            let res = if launch.cancelled && res.is_err() {
                                Ok("Cancelled.".to_string())
                            } else {
                                res
                            };
                            match res {
                                Ok(msg) => {
                                    launch.status = msg.clone();
                                    if msg == "Cancelled." {
                                        launch.cancelled = true;
                                    }
                                    if msg == "Install complete." && self.page == Page::New {
                                        self.new_name.clear();
                                        self.page = Page::Home;
                                    }
                                    if msg == "Launched." {
                                        self.presence.game_started(
                                            launch.name.clone(),
                                            launch.mc_version.clone(),
                                            self.instances
                                                .iter()
                                                .find(|i| i.name == launch.name)
                                                .and_then(|i| crate::launch::instance_dir(&i.dir).ok())
                                                .unwrap_or_default(),
                                            launch.child.clone(),
                                        );
                                    }
                                    // With the launch animation on screen, it closes the
                                    // launcher itself once the game window is open.
                                    if msg == "Launched."
                                        && self.config.close_after_launch
                                        && self.blackhole.is_none()
                                    {
                                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                                    }
                                }
                                Err(e) => {
                                    let msg = format!("Error: {e:#}");
                                    launch.status = msg.clone();
                                    launch.failed = Some(msg);
                                }
                            }
                        }
                        // A finished backup or restore changes the Worlds tab.
                        self.worlds.dir.clear();
                        if is_import {
                            self.import_open = false;
                            self.import_path.clear();
                        }
                        self.instances = scan_instances();
                        if (is_launched || is_pack || is_cancelled || is_mods) && matches!(self.page, Page::Mods | Page::Instance) {
                            // refresh_mods clears update notices; keep the pending ones.
                            let pending = std::mem::take(&mut self.updates);
                            self.refresh_mods();
                            self.updates = pending;
                        }
                        if is_mods {
                            // Drop update notices that are now installed.
                            let installed = &self.installed_mods;
                            self.updates.retain(|(project, info)| {
                                !installed.iter().any(|m| &m.project_id == project && m.version_id == info.version_id)
                            });
                            if self.updates.is_empty() {
                                self.status = "All mods are up to date.".to_string();
                            }
                        }
                    }
                }
            }
        }
    }
}
