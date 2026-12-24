use super::*;
use crate::export;

const PROBLEM: Color32 = Color32::from_rgb(224, 92, 92);

impl NebulaApp {
    // ----- Instance detail --------------------------------------------

    pub(crate) fn instance_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(dir) = self.detail_dir.clone() else {
            self.page = Page::Home;
            return;
        };
        let Some(inst) = self.instances.iter().find(|i| i.dir == dir).cloned() else {
            self.page = Page::Home;
            return;
        };
        if self.mods_instance.as_deref() != Some(dir.as_str()) {
            self.mods_instance = Some(dir.clone());
            self.refresh_mods();
        }

        let (back_rect, back) = ui.allocate_exact_size(Vec2::new(90.0, 22.0), Sense::click());
        let back_color = if back.hovered() { TEXT } else { MUTED };
        {
            let c = egui::pos2(back_rect.left() + 7.0, back_rect.center().y);
            let stroke = Stroke::new(1.4_f32, back_color);
            let painter = ui.painter();
            painter.line_segment([egui::pos2(c.x - 6.0, c.y), egui::pos2(c.x + 6.0, c.y)], stroke);
            painter.line_segment([egui::pos2(c.x - 6.0, c.y), egui::pos2(c.x - 2.0, c.y - 4.0)], stroke);
            painter.line_segment([egui::pos2(c.x - 6.0, c.y), egui::pos2(c.x - 2.0, c.y + 4.0)], stroke);
            painter.text(
                egui::pos2(back_rect.left() + 22.0, back_rect.center().y),
                Align2::LEFT_CENTER,
                "Back",
                FontId::proportional(14.0),
                back_color,
            );
        }
        if back.clicked() {
            self.page = Page::Home;
            return;
        }
        back.on_hover_cursor(egui::CursorIcon::PointingHand);
        ui.add_space(8.0);

        self.art.request(&inst.mc_version, ctx);
        if let Some(tex) = self.art.get(&inst.mc_version) {
            let (banner, _) = ui.allocate_exact_size(
                Vec2::new(ui.available_width(), 120.0),
                Sense::hover(),
            );
            crate::art::paint_cover(ui, tex, banner);
            scrim(ui, banner, 30);
            ui.painter()
                .rect_stroke(banner, Rounding::ZERO, Stroke::new(1.0_f32, BORDER));
            ui.add_space(14.0);
        }

        let mut play = false;
        let mut folder = false;
        let running = playtime::running_instance(&dir);
        let loader = if inst.loader.is_empty() { "Vanilla".to_string() } else { inst.loader.clone() };
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(&inst.name).size(28.0).strong());
                ui.label(
                    RichText::new(format!(
                        "{} · {} · {} mods{}",
                        loader,
                        inst.mc_version,
                        self.installed_mods.len(),
                        if inst.playtime_secs > 0 {
                            format!(" · {} played", playtime::format_duration(inst.playtime_secs))
                        } else {
                            String::new()
                        }
                    ))
                    .color(MUTED)
                    .size(14.0),
                );
                if let Some(started) = running {
                    ui.label(
                        RichText::new(format!("● Running · {}", playtime::since_label(started)))
                            .color(Color32::from_rgb(104, 217, 150))
                            .size(13.0),
                    );
                }
            });
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(
                        !self.is_any_launch_active(),
                        primary_button("Play").min_size(Vec2::new(84.0, 42.0)),
                    )
                    .clicked()
                {
                    play = true;
                }
                if ui
                    .add(ghost_button("Folder").min_size(Vec2::new(0.0, 42.0)))
                    .clicked()
                {
                    folder = true;
                }
            });
        });
        ui.add_space(10.0);

        let mut tab_fade = 1.0_f32;
        let mut tab_idx = 0usize;
        ui.horizontal(|ui| {
            let slot = ui.painter().add(egui::Shape::Noop);
            let mut rects: Vec<(DetailTab, Rect)> = Vec::new();
            for (i, (tab, label)) in [
                (DetailTab::Mods, "Mods"),
                (DetailTab::Packs, "Packs"),
                (DetailTab::Worlds, "Worlds"),
                (DetailTab::Servers, "Servers"),
                (DetailTab::Screenshots, "Screenshots"),
                (DetailTab::Logs, "Logs"),
                (DetailTab::Settings, "Settings"),
            ]
            .into_iter()
            .enumerate()
            {
                let fade = ctx.animate_bool_with_time(
                    egui::Id::new(("detail-tab", label)),
                    self.detail_tab == tab,
                    0.18,
                );
                if self.detail_tab == tab {
                    tab_fade = fade;
                    tab_idx = i;
                }
                let tab_response = motion::tab_button(ui, label, self.detail_tab == tab);
                rects.push((tab, tab_response.rect));
                if tab_response.clicked() {
                    self.detail_tab = tab;
                    if tab == DetailTab::Worlds {
                        self.worlds.dir.clear();
                    }
                    if tab == DetailTab::Logs {
                        self.logs.dir.clear();
                    }
                    if tab == DetailTab::Screenshots {
                        self.shots.dir.clear();
                    }
                    if tab == DetailTab::Servers {
                        self.servers.dir.clear();
                    }
                    if tab == DetailTab::Packs {
                        self.refresh_packs();
                    }
                }
            }
            let current = rects.iter().find(|(t, _)| *t == self.detail_tab).map(|(_, r)| *r);
            let origin = rects.first().map_or(0.0, |(_, r)| r.left());
            if let Some(cur) = current {
                if let Some((a, b, alpha)) = motion::glide(
                    ctx,
                    egui::Id::new("detail-tab-pill"),
                    Some((cur.left() - origin, cur.right() - origin)),
                ) {
                    let rect = Rect::from_x_y_ranges(origin + a..=origin + b, cur.top()..=cur.bottom());
                    ui.painter().set(
                        slot,
                        egui::epaint::RectShape::new(
                            rect,
                            Rounding::same(motion::INDICATOR_RADIUS),
                            CARD_HI.gamma_multiply(alpha),
                            Stroke::new(1.0_f32, accent_dim().gamma_multiply(alpha)),
                        ),
                    );
                }
            }
        });
        ui.add_space(10.0);

        let instance_path = launch::instance_dir(&dir).ok();
        let base_opacity = ui.opacity();
        ui.set_opacity(base_opacity * tab_fade);
        let dir_key = egui::Id::new("detail-tab-dir");
        let (prev_idx, mut tab_dir): (usize, f32) =
            ctx.data(|d| d.get_temp(dir_key)).unwrap_or((tab_idx, 1.0));
        if tab_idx != prev_idx {
            tab_dir = if tab_idx > prev_idx { 1.0 } else { -1.0 };
        }
        ctx.data_mut(|d| d.insert_temp(dir_key, (tab_idx, tab_dir)));
        let tab_dx = tab_dir * (1.0 - tab_fade) * 28.0;
        slide_in(ui, tab_dx, |ui| match self.detail_tab {
            DetailTab::Mods => self.detail_mods(ui, ctx, instance_path.as_deref()),
            DetailTab::Packs => self.detail_packs(ui, instance_path.as_deref()),
            DetailTab::Worlds => self.detail_worlds(ui, ctx, instance_path.as_deref()),
            DetailTab::Servers => self.detail_servers(ui, ctx, instance_path.as_deref()),
            DetailTab::Screenshots => self.detail_screenshots(ui, ctx, instance_path.as_deref()),
            DetailTab::Logs => self.detail_logs(ui, ctx, instance_path.as_deref()),
            DetailTab::Settings => {
                // Load this instance's metadata once; used by the Rename and
                // Apply overrides buttons below.
                let meta_path = instance_path
                    .as_ref()
                    .map(|p| p.join("nebula-instance.json"));
                let meta = meta_path
                    .as_ref()
                    .and_then(|p| std::fs::read_to_string(p).ok())
                    .and_then(|t| serde_json::from_str::<instance::InstanceMeta>(&t).ok());

                // Populate the override editor from this instance's metadata once,
                // when the detail page opens for a (new) instance.
                if self.rename_dir.as_deref() != Some(dir.as_str()) {
                    self.rename_dir = Some(dir.clone());
                    self.rename_text = inst.name.clone();
                    self.inst_mc = inst.mc_version.clone();
                    self.inst_loader = inst.loader.clone();
                    self.inst_java = meta
                        .as_ref()
                        .and_then(|m| m.java_path.as_deref())
                        .unwrap_or(&self.config.java_path)
                        .to_string();
                    self.inst_memory = meta
                        .as_ref()
                        .and_then(|m| m.memory_mb)
                        .unwrap_or(self.config.memory_mb);
                    self.inst_notes = meta.as_ref().map(|m| m.notes.clone()).unwrap_or_default();
                    self.inst_jvm_args = meta.as_ref().map(|m| m.jvm_args.clone()).unwrap_or_default();
                    self.inst_width = meta.as_ref().and_then(|m| m.width).unwrap_or(0);
                    self.inst_height = meta.as_ref().and_then(|m| m.height).unwrap_or(0);
                    self.inst_fullscreen = meta.as_ref().and_then(|m| m.fullscreen).unwrap_or(false);
                }

                card_frame()
                    .inner_margin(egui::Margin::same(20.0))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new("Identity").color(MUTED).size(11.0).strong());
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Name").color(MUTED).size(13.0));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.rename_text)
                                    .desired_width(220.0),
                            );
                            if ui
                                .add_enabled(
                                    !self.is_any_launch_active() && self.rename_text.trim() != inst.name,
                                    primary_button("Rename").small(),
                                )
                                .clicked()
                            {
                                let mut m = meta
                                    .as_ref()
                                    .cloned()
                                    .unwrap_or_else(|| instance::InstanceMeta {
                                        name: inst.name.clone(),
                                        mc_version: inst.mc_version.clone(),
                                        loader: inst.loader.clone(),
                                        loader_version: inst.loader_version.clone(),
                                        modpack: inst.modpack.clone(),
                                        version_url: inst.version_url.clone(),
                                        java_path: None,
                                        memory_mb: None,
                                        notes: String::new(),
                                        jvm_args: String::new(),
                                        width: None,
                                        height: None,
                                        fullscreen: None,
                                    });
                                m.name = self.rename_text.trim().to_string();
                                if let Some(path) = &instance_path {
                                    let _ = instance::save(path, &m);
                                }
                                self.instances = scan_instances();
                                self.status = "Instance renamed.".to_string();
                            }
                        });
                        ui.add_space(10.0);

                        self.version_editor(ui, ctx, &inst);
                        ui.add_space(10.0);

                        ui.label(RichText::new("Launch overrides").color(MUTED).size(11.0).strong());
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Java executable").color(MUTED).size(13.0));
                            ui.add(
                                egui::TextEdit::singleline(&mut self.inst_java)
                                    .desired_width(260.0)
                                    .hint_text("e.g. /usr/lib/jvm/java-21/bin/java"),
                            );
                            ui.label(
                                RichText::new("Leave empty to use the global setting.")
                                    .color(MUTED)
                                    .size(10.5),
                            );
                        });
                        ui.add_space(6.0);
                        ui.label(RichText::new("Memory").color(MUTED).size(13.0));
                        let mut changed = memory_bar(ui, &mut self.inst_memory, true);
                        ui.add_space(2.0);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!(
                                "{} ({} GB)",
                                self.inst_memory,
                                self.inst_memory / 1024
                            ))
                            .size(12.0));
                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                if ui
                                    .add(
                                        ghost_button("Reset").small(),
                                    )
                                    .clicked()
                                {
                                    self.inst_java = self.config.java_path.clone();
                                    self.inst_memory = self.config.memory_mb;
                                    changed = true;
                                }
                            });
                        });
                        ui.add_space(6.0);
                        ui.label(RichText::new("Window").color(MUTED).size(13.0));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("Width").color(MUTED).size(12.0));
                            ui.add(egui::DragValue::new(&mut self.inst_width).range(0..=4096).speed(1.0));
                            ui.label(RichText::new("Height").color(MUTED).size(12.0));
                            ui.add(egui::DragValue::new(&mut self.inst_height).range(0..=4096).speed(1.0));
                            ui.checkbox(&mut self.inst_fullscreen, "Fullscreen");
                        });
                        ui.small("0 = use the global setting.");
                        ui.add_space(6.0);
                        ui.label(RichText::new("JVM arguments").color(MUTED).size(13.0));
                        ui.add(
                            egui::TextEdit::multiline(&mut self.inst_jvm_args)
                                .desired_width(f32::INFINITY)
                                .desired_rows(3)
                                .hint_text("e.g. -Dfoo=bar -javaagent:..."),
                        );
                        ui.add_space(6.0);
                        ui.label(RichText::new("Notes").color(MUTED).size(13.0));
                        ui.add(
                            egui::TextEdit::multiline(&mut self.inst_notes)
                                .desired_width(f32::INFINITY)
                                .desired_rows(3),
                        );
                        ui.add_space(8.0);
                        if ui
                            .add_enabled(
                                !self.is_any_launch_active(),
                                primary_button("Apply overrides"),
                            )
                            .clicked()
                        {
                                let mut m = meta
                                    .as_ref()
                                    .cloned()
                                    .unwrap_or_else(|| instance::InstanceMeta {
                                        name: inst.name.clone(),
                                        mc_version: inst.mc_version.clone(),
                                        loader: inst.loader.clone(),
                                        loader_version: inst.loader_version.clone(),
                                        modpack: inst.modpack.clone(),
                                        version_url: inst.version_url.clone(),
                                        java_path: None,
                                        memory_mb: None,
                                        notes: String::new(),
                                        jvm_args: String::new(),
                                        width: None,
                                        height: None,
                                        fullscreen: None,
                                    });
                                m.java_path = if self.inst_java.trim().is_empty() {
                                    None
                                } else {
                                    Some(self.inst_java.trim().to_string())
                                };
                                m.memory_mb = Some(self.inst_memory);
                                m.notes = self.inst_notes.clone();
                                m.jvm_args = self.inst_jvm_args.clone();
                                m.width = if self.inst_width == 0 { None } else { Some(self.inst_width) };
                                m.height = if self.inst_height == 0 { None } else { Some(self.inst_height) };
                                m.fullscreen = Some(self.inst_fullscreen);
                                if let Some(path) = &instance_path {
                                    if let Err(e) = instance::save(path, &m) {
                                        self.status = format!("Failed to save overrides: {e:#}");
                                    } else {
                                        self.instances = scan_instances();
                                        self.status = "Instance overrides saved.".to_string();
                                    }
                                }
                            }
                        ui.add_space(10.0);
                        ui.label(RichText::new("Instance").color(MUTED).size(11.0).strong());
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(!self.is_any_launch_active(), ghost_button("Duplicate"))
                                .clicked()
                            {
                                let source = dir.clone();
                                self.world_task(format!("Duplicate {}", inst.name), ctx, move |progress| {
                                    instance::duplicate(&source, progress).map(|_| "Instance duplicated.".to_string())
                                });
                            }
                            ui.small("Copies mods, worlds and settings. Playtime and logs start empty.");
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(!self.is_any_launch_active(), ghost_button("Export .mrpack"))
                                .clicked()
                            {
                                let file = format!("{}.mrpack", instance::slugify(&inst.name));
                                if let Some(mut out) = rfd::FileDialog::new()
                                    .set_title("Export modpack")
                                    .add_filter("Modrinth pack", &["mrpack"])
                                    .set_file_name(file)
                                    .save_file()
                                {
                                    if !out.extension().is_some_and(|x| x.eq_ignore_ascii_case("mrpack")) {
                                        out.as_mut_os_string().push(".mrpack");
                                    }
                                    let source = dir.clone();
                                    self.world_task(format!("Export {}", inst.name), ctx, move |progress| {
                                        export::export(&source, &out, progress)
                                    });
                                }
                            }
                            ui.small("Mods, packs and configs. Worlds are not included.");
                        });
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui
                                .add(ghost_button("Open mods folder"))
                                .clicked()
                            {
                                if let Some(path) = &instance_path {
                                    open_path(&path.join("mods"));
                                }
                            }
                            if ui
                                .add(ghost_button("Open config folder"))
                                .clicked()
                            {
                                if let Some(path) = &instance_path {
                                    open_path(&path.join("config"));
                                }
                            }
                            if ui
                                .add(ghost_button("Open instance folder"))
                                .clicked()
                            {
                                if let Some(path) = &instance_path {
                                    open_path(path);
                                }
                            }
                        });
                        ui.add_space(10.0);
                        ui.label(RichText::new("Danger zone").color(MUTED).size(11.0).strong());
                        ui.add_space(4.0);
                        if ui
                            .add(
                                egui::Button::new(RichText::new("Delete instance").color(Color32::from_rgb(240, 120, 120)))
                                    .fill(Color32::from_rgba_unmultiplied(240, 120, 120, 25))
                                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(240, 120, 120)))
                                    .rounding(Rounding::ZERO)
                                    .min_size(Vec2::new(0.0, 34.0)),
                            )
                            .clicked()
                        {
                            self.delete_dir = Some(dir.clone());
                        }
                        ui.small(
                            "Deleting removes the instance folder and all of its worlds, mods, and configs.",
                        );
                    });
            }
        });

        ui.set_opacity(base_opacity);
        if play {
            self.start_instance(dir.clone(), ctx.clone());
        }
        if folder {
            if let Some(path) = &instance_path {
                open_path(path);
            }
        }
    }

    /// Changes the Minecraft version and loader of an existing instance. The
    /// new files are downloaded on the next launch.
    fn version_editor(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, inst: &instance::InstanceSummary) {
        ui.label(RichText::new("Version and loader").color(MUTED).size(11.0).strong());
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new("Minecraft").color(MUTED).size(13.0));
            egui::ComboBox::from_id_salt("inst-mc")
                .selected_text(self.inst_mc.clone())
                .width(140.0)
                .show_ui(ui, |ui| {
                    for entry in &self.versions {
                        ui.selectable_value(&mut self.inst_mc, entry.id.clone(), &entry.id);
                    }
                });
            if self.versions.is_empty()
                && !self.loading_versions
                && ui.add(ghost_button("Load versions").small()).clicked()
            {
                self.start_refresh(ctx.clone());
            }
            ui.label(RichText::new("Loader").color(MUTED).size(13.0));
            egui::ComboBox::from_id_salt("inst-loader")
                .selected_text(self.inst_loader.clone())
                .width(120.0)
                .show_ui(ui, |ui| {
                    for name in &self.loaders {
                        ui.selectable_value(&mut self.inst_loader, name.clone(), name);
                    }
                });
            let changed = self.inst_mc != inst.mc_version || self.inst_loader != inst.loader;
            let idle = !self.is_any_launch_active() && playtime::running_instance(&inst.dir).is_none();
            if ui
                .add_enabled(changed && idle, primary_button("Change").small())
                .clicked()
            {
                self.change_version(ctx, inst);
            }
        });
        ui.small("Duplicate the instance first: worlds opened in another version may not load again.");
    }

    fn change_version(&mut self, ctx: &egui::Context, inst: &instance::InstanceSummary) {
        let Ok(path) = launch::instance_dir(&inst.dir) else {
            return;
        };
        let mut meta = instance::load(&path).unwrap_or(instance::InstanceMeta {
            name: inst.name.clone(),
            mc_version: inst.mc_version.clone(),
            loader: inst.loader.clone(),
            loader_version: inst.loader_version.clone(),
            modpack: inst.modpack.clone(),
            version_url: inst.version_url.clone(),
            java_path: inst.java_path.clone(),
            memory_mb: inst.memory_mb,
            notes: inst.notes.clone(),
            jvm_args: inst.jvm_args.clone(),
            width: inst.width,
            height: inst.height,
            fullscreen: inst.fullscreen,
        });
        if meta.mc_version != self.inst_mc {
            // An empty address makes the launch look the version up again.
            meta.version_url = self
                .versions
                .iter()
                .find(|v| v.id == self.inst_mc)
                .map(|v| v.url.clone())
                .unwrap_or_default();
        }
        meta.mc_version = self.inst_mc.clone();
        meta.loader = self.inst_loader.clone();
        // Picks the current stable loader build on the next launch.
        meta.loader_version = String::new();
        if let Err(e) = instance::save(&path, &meta) {
            self.status = format!("Could not change the version: {e:#}");
            return;
        }
        self.instances = scan_instances();
        self.refresh_mods();
        self.status = format!("Changed to {} {}.", meta.loader, meta.mc_version);
        if meta.loader != "Vanilla" && !self.installed_mods.is_empty() {
            self.detail_tab = DetailTab::Mods;
            self.start_update_check(ctx.clone());
        }
    }

    pub(crate) fn detail_mods(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, path: Option<&std::path::Path>) {
        if self.installed_mods.is_empty() {
            ui.label(
                RichText::new("No mods installed. Use Browse mods to add some.")
                    .color(MUTED)
                    .size(13.0),
            );
            return;
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{} mods", self.installed_mods.len()))
                    .color(MUTED)
                    .size(13.0),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add_enabled(!self.checking_updates, ghost_button("Check updates").min_size(Vec2::new(0.0, 30.0)))
                    .clicked()
                {
                    self.start_update_check(ctx.clone());
                }
                if !self.updates.is_empty() {
                    let label = format!("Update all ({})", self.updates.len());
                    if ui.add(ghost_button(&label).min_size(Vec2::new(0.0, 30.0))).clicked() {
                        self.start_update_all(ctx.clone());
                    }
                }
                if self.checking_updates {
                    ui.spinner();
                }
            });
        });
        if !self.mod_problems.is_empty() {
            let mut files: Vec<&str> = self.mod_problems.iter().map(|p| p.file.as_str()).collect();
            files.sort_unstable();
            files.dedup();
            ui.label(
                RichText::new(format!("{} mod(s) need fixing before launching", files.len()))
                    .color(PROBLEM)
                    .size(13.0),
            );
        }
        ui.add_space(6.0);

        let mods = self.installed_mods.clone();
        let mut toggle_req: Option<(String, bool)> = None;
        let mut remove: Option<String> = None;
        let mut update: Option<(String, String)> = None;
        let mut versions: Option<(String, String)> = None;
        let gap = 14.0;
        let card_h = 132.0;
        let min_w = 250.0;
        let avail = ui.available_width();
        let cols = (((avail + gap) / (min_w + gap)).floor() as usize).max(1);
        let card_w = (avail - gap * (cols as f32 - 1.0)) / cols as f32;
        let instance_dir_path = path.map(|p| p.to_path_buf());

        let group = path.map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        for (row_i, chunk) in mods.chunks(cols).enumerate() {
            let (_, row_rect) = ui.allocate_space(Vec2::new(avail, card_h));
            for (c, entry) in chunk.iter().enumerate() {
                let (alpha, dy) = motion::enter(ctx, "inst-mods", &group, &entry.file, row_i + c);
                let rect = Rect::from_min_size(
                    egui::pos2(row_rect.left() + c as f32 * (card_w + gap), row_rect.top() + dy),
                    Vec2::new(card_w, card_h),
                );
                let base_opacity = ui.opacity();
                ui.set_opacity(base_opacity * alpha);
                let mut enabled = !entry.file.ends_with(".disabled");
                let (tex, jar_name, jar_version) = match &instance_dir_path {
                    Some(p) => self.mod_icons.get(p, &entry.file, &entry.project_id, ctx),
                    None => (None, None, None),
                };
                let local = entry.project_id.is_empty();
                let title = if !local && !entry.name.is_empty() {
                    entry.name.clone()
                } else {
                    jar_name.clone().unwrap_or_else(|| {
                        entry
                            .name
                            .trim_end_matches(".disabled")
                            .trim_end_matches(".jar")
                            .to_string()
                    })
                };
                let version = if !entry.version_number.is_empty() {
                    entry.version_number.clone()
                } else {
                    jar_version.unwrap_or_default()
                };
                let source = if local {
                    "Local"
                } else if entry.project_id.starts_with(crate::curseforge::ID_PREFIX) {
                    "CurseForge"
                } else {
                    "Modrinth"
                };
                let update_number = self
                    .updates
                    .iter()
                    .find(|(project, _)| project == &entry.project_id)
                    .map(|(_, info)| info.version_number.clone());

                let problem = self
                    .mod_problems
                    .iter()
                    .filter(|p| p.file == entry.file)
                    .max_by_key(|p| p.fatal)
                    .cloned();
                let highlight = match &problem {
                    Some(p) if p.fatal => Some(PROBLEM),
                    _ => update_number.as_ref().map(|_| accent()),
                };

                let hovered = ui.rect_contains_pointer(rect);
                let lift = motion::hover_t(ctx, ui.id().with(("mod-card", &entry.file)), hovered);
                let lift_mark = motion::mark(ui);
                ui.painter().add(egui::epaint::Shadow {
                    offset: Vec2::new(0.0, 6.0),
                    blur: 16.0,
                    spread: 0.0,
                    color: Color32::from_black_alpha(60),
                }.as_shape(rect, Rounding::ZERO));
                ui.painter().rect_filled(
                    rect,
                    Rounding::ZERO,
                    if hovered { CARD_HI } else { CARD },
                );
                ui.painter().rect_stroke(
                    rect,
                    Rounding::ZERO,
                    Stroke::new(1.0_f32, lerp_color(BORDER, accent_dim(), lift)),
                );

                if let Some(color) = highlight {
                    ui.painter().rect_filled(rect, Rounding::ZERO, color.gamma_multiply(0.12));
                    ui.painter().rect_stroke(rect, Rounding::ZERO, Stroke::new(2.0_f32, color));
                }

                // Icon
                let icon_rect = Rect::from_min_size(
                    rect.min + Vec2::new(16.0, 16.0),
                    Vec2::splat(52.0),
                );
                match &tex {
                    Some(t) => {
                        let tint = if enabled { Color32::WHITE } else { Color32::from_white_alpha(90) };
                        egui::Image::new(egui::load::SizedTexture::new(t.id(), t.size_vec2()))
                            .rounding(Rounding::ZERO)
                            .tint(tint)
                            .paint_at(ui, icon_rect);
                    }
                    None => {
                        ui.painter()
                            .rect_filled(icon_rect, Rounding::ZERO, Color32::from_rgb(34, 30, 52));
                        ui.painter().rect_stroke(
                            icon_rect,
                            Rounding::ZERO,
                            Stroke::new(1.0_f32, BORDER),
                        );
                        let letter = title
                            .chars()
                            .find(|ch| ch.is_alphanumeric())
                            .map(|ch| ch.to_uppercase().to_string())
                            .unwrap_or_else(|| "?".to_string());
                        ui.painter().text(
                            icon_rect.center(),
                            Align2::CENTER_CENTER,
                            letter,
                            FontId::proportional(22.0),
                            if enabled { accent() } else { MUTED },
                        );
                    }
                }

                // Texts
                let text_x = icon_rect.right() + 12.0;
                let text_w = (rect.right() - 16.0 - text_x).max(40.0);
                let name_color = if enabled { TEXT } else { MUTED };
                let name_galley = fit_text(ui, &title, 15.0, name_color, text_w);
                ui.painter()
                    .galley(egui::pos2(text_x, rect.top() + 18.0), name_galley, name_color);
                let sub = if version.is_empty() {
                    source.to_string()
                } else {
                    format!("{source} · {version}")
                };
                let sub_galley = fit_text(ui, &sub, 12.5, MUTED, text_w);
                ui.painter()
                    .galley(egui::pos2(text_x, rect.top() + 42.0), sub_galley, MUTED);
                let mut notes = Vec::new();
                if let Some(p) = &problem {
                    let text = match p.text.strip_prefix("Needs minecraft ") {
                        Some(rest) => format!("For Minecraft {}", rest.split(" (have").next().unwrap_or(rest)),
                        None => p.text.clone(),
                    };
                    notes.push((text, if p.fatal { PROBLEM } else { MUTED }));
                }
                if let Some(number) = &update_number {
                    notes.push((format!("Update: {number}"), accent()));
                }
                for (i, (text, color)) in notes.into_iter().enumerate() {
                    let g = fit_text(ui, &text, 12.0, color, text_w);
                    let y = rect.top() + 60.0 + 16.0 * i as f32;
                    ui.painter().galley(egui::pos2(text_x, y), g, color);
                }
                if problem.is_some() {
                    let all: Vec<&str> = self
                        .mod_problems
                        .iter()
                        .filter(|p| p.file == entry.file)
                        .map(|p| p.text.as_str())
                        .collect();
                    let area = Rect::from_min_max(rect.min, egui::pos2(rect.right(), rect.top() + 90.0));
                    ui.interact(area, ui.id().with(("mod-problem", &entry.file)), Sense::hover())
                        .on_hover_text(all.join("\n"));
                }

                // Bottom row: Remove (left), Update + toggle (right)
                let bottom = rect.bottom() - 16.0;
                let toggle_rect = Rect::from_min_size(
                    egui::pos2(rect.right() - 16.0 - 40.0, bottom - 22.0),
                    Vec2::new(40.0, 22.0),
                );
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(toggle_rect), |ui| {
                    if toggle(ui, &mut enabled).changed() {
                        toggle_req = Some((entry.file.clone(), enabled));
                    }
                });
                let remove_rect = Rect::from_min_size(
                    egui::pos2(rect.left() + 16.0, bottom - 22.0),
                    Vec2::new(70.0, 22.0),
                );
                ui.allocate_new_ui(egui::UiBuilder::new().max_rect(remove_rect), |ui| {
                    if trash_button(ui, "Remove").clicked() {
                        remove = Some(entry.file.clone());
                    }
                });
                if !local {
                    let change_rect = Rect::from_min_size(
                        egui::pos2(remove_rect.left() + 34.0, bottom - 22.0),
                        Vec2::new(80.0, 22.0),
                    );
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(change_rect), |ui| {
                        let text = RichText::new("Versions").color(accent()).size(12.5);
                        if ui
                            .add(egui::Label::new(text).sense(Sense::click()))
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .clicked()
                        {
                            versions = Some((entry.project_id.clone(), title.clone()));
                        }
                    });
                }
                if update_number.is_some() {
                    let update_rect = Rect::from_min_size(
                        egui::pos2(toggle_rect.left() - 10.0 - 24.0, bottom - 22.0),
                        Vec2::new(24.0, 22.0),
                    );
                    ui.allocate_new_ui(egui::UiBuilder::new().max_rect(update_rect), |ui| {
                        if update_button(ui, "Update").clicked() {
                            update = Some((entry.project_id.clone(), entry.name.clone()));
                        }
                    });
                }
                motion::shift(ui, lift_mark, -motion::LIFT * lift);
                ui.set_opacity(base_opacity);
            }
            ui.add_space(gap);
        }

        if let Some((file, enabled)) = toggle_req {
            if let Some(path) = path {
                match modrinth::set_mod_enabled(path, &file, enabled) {
                    Ok(_) => self.refresh_mods(),
                    Err(e) => self.status = format!("Could not change {file}: {e:#}"),
                }
            }
        }
        if let Some(file) = remove {
            self.remove_mod(&file);
        }
        if let Some((project_id, name)) = versions {
            self.open_mod_versions(project_id, name, ctx);
        }
        if let Some((project_id, name)) = update {
            // An installed mod is never a pack, whatever Browse last showed.
            self.browse_packs = None;
            self.start_mod_install(project_id, name, None, ctx.clone());
        }
    }
}
