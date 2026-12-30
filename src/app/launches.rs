use crate::*;

impl NebulaApp {
    pub(crate) fn start_install(&mut self, launch_after: bool, ctx: egui::Context) {
        let Some(idx) = self.selected_version else {
            return;
        };
        let Some(entry) = self.versions.get(idx).cloned() else {
            return;
        };
        let custom_name = self.new_name.trim().to_string();
        let display_name = if custom_name.is_empty() {
            entry.id.clone()
        } else {
            custom_name.clone()
        };
        let id = self.next_launch_id;
        self.next_launch_id += 1;
        let launch_name = display_name.clone();
        let launch_kind = if launch_after {
            LaunchKind::Launch
        } else {
            LaunchKind::Install
        };
        let progress = Arc::new(Mutex::new(String::new()));
        self.active_launches.push(ActiveLaunch {
            id,
            name: launch_name.clone(),
            mc_version: entry.id.clone(),
            kind: launch_kind,
            status: if launch_after { "Launching..." } else { "Installing..." }.to_string(),
            progress: String::new(),
            failed: None,
            cancelled: false,
            done: false,
            cancel: Arc::new(AtomicBool::new(false)),
            child: Arc::new(Mutex::new(None)),
            live: progress.clone(),
        });
        let launch_idx = self.active_launches.len() - 1;
        let tx = self.launch_sender();
        let (win_w, win_h) = (self.config.window_width, self.config.window_height);
        let java = self.config.java_path.clone();
        let memory_mb = self.config.memory_mb;
        let loader_name = self.loader_label();
        let session = self.session.clone();
        let entry = entry.clone();
        let display_name_for_meta = display_name.clone();
        let progress_clone = progress.clone();
        ctx.request_repaint();

        let launch_id = id;
        let tx = tx.clone();
        let cancel = self.active_launches[launch_idx].cancel.clone();
        let child_slot = self.active_launches[launch_idx].child.clone();
        let share = self.config.share_settings;
        thread::spawn(move || {
            modrinth::watch_cancel(cancel.clone());
            let _ = (|| -> Result<()> {
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Cancelled.".to_string()))));
                    return Ok(());
                }
                let _ = tx.send((
                    launch_id,
                    LaunchEvent::Progress("Fetching version...".to_string()),
                ));
                let base_json = launch::fetch_version_json(&entry)?;
                let base_meta = launch::version_meta_from_json(&base_json)?;
                let (meta, loader_version) = loader::install_exact(
                    loader::Loader::from_label(&loader_name),
                    &base_json,
                    &base_meta,
                    None,
                    &progress_clone,
                )?;
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Cancelled.".to_string()))));
                    return Ok(());
                }
                // Each instance gets its own folder so two instances can share a
                // Minecraft version and loader without colliding.
                let dir_name = instance::unique_dir(&display_name_for_meta)?;
                let mut plan = launch::install_into(
                    &meta,
                    &dir_name,
                    progress_clone.clone(),
                    cancel.clone(),
                )?;
                let is_modpack = instance::load(&plan.game_dir)
                    .map(|m| m.modpack.is_some())
                    .unwrap_or(false);
                if !is_modpack {
                    let instance_meta = instance::InstanceMeta {
                        name: display_name_for_meta.clone(),
                        mc_version: entry.id.clone(),
                        loader: loader_name.clone(),
                        loader_version,
                        modpack: None,
                        version_url: entry.url.clone(),
                        java_path: if java::is_auto(&java) { None } else { Some(java.clone()) },
                        memory_mb: Some(memory_mb),
                        notes: String::new(),
                        jvm_args: String::new(),
                        width: None,
                        height: None,
                        fullscreen: None,
                    };
                    instance::save(&plan.game_dir, &instance_meta)?;
                }
                plan.java = java::resolve(
                    &java,
                    meta.java_version.as_ref().map(|j| j.major_version),
                    &progress_clone,
                )?;
                plan.memory_mb = memory_mb;
                plan.width = win_w;
                plan.height = win_h;
                if let Some(session) = session {
                    let session = auth::ensure_valid(&session)?;
                    plan.user_type = auth::user_type(&session).to_string();
                    plan.username = session.name;
                    plan.uuid = session.uuid;
                    plan.access_token = session.access_token;
                }
                if launch_after {
                    if cancel.load(Ordering::Relaxed) {
                        let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Cancelled.".to_string()))));
                        return Ok(());
                    }
                    let _ = tx.send((
                        launch_id,
                        LaunchEvent::Progress("Starting game...".to_string()),
                    ));
                // A failed sync must not stop the game from starting.
                if share {
                    if let Err(e) = crate::shared::sync(&plan.game_dir) {
                        eprintln!("shared settings: {e:#}");
                    }
                }
                    let child = launch::launch(&plan)?;
                    *child_slot.lock().unwrap() = Some(child);
                    playtime::track(plan.game_dir.clone(), child_slot.clone(), {
                        let ctx = ctx.clone();
                        move || ctx.request_repaint()
                    });
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Launched.".to_string()))));
                } else {
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Install complete.".to_string()))));
                }
                Ok(())
            })();
            ctx.request_repaint();
        });
    }

    pub(crate) fn start_instance(&mut self, dir: String, ctx: egui::Context) {
        self.start_instance_joining(dir, None, ctx);
    }

    /// Starts an instance and, when given, goes to `join` once loaded.
    pub(crate) fn start_instance_joining(&mut self, dir: String, join: Option<launch::Join>, ctx: egui::Context) {
        let Some(inst) = self
            .instances
            .iter()
            .find(|candidate| candidate.dir == dir)
            .cloned()
        else {
            self.status = format!("Instance {dir} was not found.");
            return;
        };

        let id = self.next_launch_id;
        self.next_launch_id += 1;
        let progress = Arc::new(Mutex::new(String::new()));
        self.active_launches.push(ActiveLaunch {
            id,
            name: inst.name.clone(),
            mc_version: inst.mc_version.clone(),
            kind: LaunchKind::Launch,
            status: "Launching...".to_string(),
            progress: String::new(),
            failed: None,
            cancelled: false,
            done: false,
            cancel: Arc::new(AtomicBool::new(false)),
            child: Arc::new(Mutex::new(None)),
            live: progress.clone(),
        });
        if self.config.launch_animation {
            let game_dir = launch::instance_dir(&dir).unwrap_or_default();
            self.blackhole = Some(ui::BlackHole::new(id, ctx.input(|i| i.time), game_dir));
        }
        let launch_idx = self.active_launches.len() - 1;
        let tx = self.launch_sender();
        let (win_w, win_h) = (
            inst.width.unwrap_or(self.config.window_width),
            inst.height.unwrap_or(self.config.window_height),
        );
        let session = self.session.clone();
        let java = inst
            .java_path
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&self.config.java_path)
            .to_string();
        let memory_mb = inst.memory_mb.unwrap_or(self.config.memory_mb);
        let fullscreen = inst.fullscreen.unwrap_or(false);
        let jvm_extra = inst.jvm_args.clone();
        let loader_label = inst.loader.clone();
        let mc_version = inst.mc_version.clone();
        let version_url = inst.version_url.clone();
        let loader_version = inst.loader_version.clone();
        let progress_clone = progress.clone();
        ctx.request_repaint();

        self.config.last_played = dir.clone();
        let _ = self.config.save();

        let launch_id = id;
        let tx = tx.clone();
        let cancel = self.active_launches[launch_idx].cancel.clone();
        let child_slot = self.active_launches[launch_idx].child.clone();
        let share = self.config.share_settings;
        thread::spawn(move || {
            modrinth::watch_cancel(cancel.clone());
            let _ = (|| -> Result<()> {
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Cancelled.".to_string()))));
                    return Ok(());
                }
                let _ = tx.send((
                    launch_id,
                    LaunchEvent::Progress("Fetching version...".to_string()),
                ));
                let base_json = if version_url.is_empty() {
                    let manifest = mojang::VersionManifest::fetch()?;
                    let entry = manifest
                        .versions
                        .iter()
                        .find(|version| version.id == mc_version)
                        .with_context(|| {
                            format!(
                                "Minecraft {} is not in the version manifest",
                                mc_version
                            )
                        })?;
                    launch::fetch_version_json(entry)?
                } else {
                    launch::fetch_json_url(&version_url)?
                };
                let base_meta = launch::version_meta_from_json(&base_json)?;
                let exact = if loader_version.is_empty() {
                    None
                } else {
                    Some(loader_version.as_str())
                };
                let (meta, _) = loader::install_exact(
                    loader::Loader::from_label(&loader_label),
                    &base_json,
                    &base_meta,
                    exact,
                    &progress_clone,
                )?;
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Cancelled.".to_string()))));
                    return Ok(());
                }
                let mut plan =
                    launch::install_into(&meta, &dir, progress_clone.clone(), cancel.clone())?;
                plan.java = java::resolve(
                    &java,
                    meta.java_version.as_ref().map(|j| j.major_version),
                    &progress_clone,
                )?;
                plan.memory_mb = memory_mb;
                plan.jvm_extra = jvm_extra.clone();
                plan.fullscreen = fullscreen;
                plan.width = win_w;
                plan.height = win_h;
                plan.join = join;
                if let Some(session) = session {
                    let session = auth::ensure_valid(&session)?;
                    plan.user_type = auth::user_type(&session).to_string();
                    plan.username = session.name;
                    plan.uuid = session.uuid;
                    plan.access_token = session.access_token;
                }
                if cancel.load(Ordering::Relaxed) {
                    let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Cancelled.".to_string()))));
                    return Ok(());
                }
                let _ = tx.send((
                    launch_id,
                    LaunchEvent::Progress("Starting game...".to_string()),
                ));
                // A failed sync must not stop the game from starting.
                if share {
                    if let Err(e) = crate::shared::sync(&plan.game_dir) {
                        eprintln!("shared settings: {e:#}");
                    }
                }
                let child = launch::launch(&plan)?;
                *child_slot.lock().unwrap() = Some(child);
                playtime::track(plan.game_dir.clone(), child_slot.clone(), {
                    let ctx = ctx.clone();
                    move || ctx.request_repaint()
                });
                let _ = tx.send((launch_id, LaunchEvent::Done(Ok("Launched.".to_string()))));
                Ok(())
            })();
            ctx.request_repaint();
        });
    }

    /// Cancel a specific in-flight launch by id, killing its game process if
    /// already spawned.
    pub(crate) fn cancel_launch(&mut self, id: u64) {
        if let Some(launch) = self.active_launches.iter_mut().find(|l| l.id == id && !l.done) {
            launch.cancelled = true;
            launch.done = true;
            launch.cancel.store(true, Ordering::Relaxed);
            if let Ok(mut guard) = launch.child.lock() {
                if let Some(mut child) = guard.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
    }

    /// Asks a running game to quit (so it can save); see `playtime::stop`.
    pub(crate) fn stop_game(&mut self, id: u64) {
        if let Some(launch) = self.active_launches.iter().find(|l| l.id == id && l.done) {
            playtime::stop(launch.child.clone());
        }
    }

    pub(crate) fn start_modpack_import(&mut self, source: String, ctx: egui::Context) {
        let source = source.trim().to_string();
        if source.is_empty() {
            return;
        }
        self.start_modpack_task("Modpack import".to_string(), move || Ok(source), ctx);
    }

    /// Downloads the newest `.mrpack` of a Modrinth modpack and imports it.
    pub(crate) fn start_modpack_download(&mut self, project_id: String, title: String, pick: Option<String>, ctx: egui::Context) {
        let name = format!("Install {title}");
        if self.active_launches.iter().any(|l| !l.done && l.name == name) {
            self.status = format!("{title} is already installing.");
            return;
        }
        self.start_modpack_task(name, move || modrinth::modpack_download(&project_id, pick.as_deref()), ctx);
    }

    /// Runs `source` to get a modpack file or link, then imports it as a new instance.
    fn start_modpack_task(
        &mut self,
        name: String,
        source: impl FnOnce() -> Result<String> + Send + 'static,
        ctx: egui::Context,
    ) {
        let id = self.next_launch_id;
        self.next_launch_id += 1;
        let progress = Arc::new(Mutex::new(String::new()));
        let cancel = Arc::new(AtomicBool::new(false));
        self.active_launches.push(ActiveLaunch {
            id,
            name,
            mc_version: String::new(),
            kind: LaunchKind::Install,
            status: "Importing modpack...".to_string(),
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

        let cf_key = self.config.cf_key();
        thread::spawn(move || {
            let result = (|| -> Result<String> {
                if cancel.load(Ordering::Relaxed) {
                    return Ok("Cancelled.".to_string());
                }
                let _ = tx.send((id, LaunchEvent::Progress("Reading modpack...".to_string())));
                let source = source()?;
                let pack = modpack::import(&source, &cf_key, &progress, cancel.clone())?;
                let manual = match pack.manual {
                    0 => String::new(),
                    n => format!(" {n} files need a manual download: see the instance notes."),
                };
                Ok(format!(
                    "Imported modpack: {} ({} / {} {}).{manual}",
                    pack.name, pack.mc_version, pack.loader, pack.loader_version
                ))
            })();
            let _ = tx.send((id, LaunchEvent::Done(result)));
            ctx.request_repaint();
        });
    }
}
