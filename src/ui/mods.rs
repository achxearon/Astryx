use super::*;

impl NebulaApp {
    // ----- Browse mods -------------------------------------------------

    pub(crate) fn mods_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        if self.project_view.is_some() {
            self.project_ui(ui, ctx);
            return;
        }
        let modpacks = self.browse_modpacks;
        let noun = if modpacks { "modpacks" } else { self.browse_packs.map_or("mods", |k| k.plural()) };
        page_title(ui, &format!("Browse {noun}"));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            // (label, pack type, modpacks)
            let tabs = [
                ("Mods", None, false),
                ("Modpacks", None, true),
                ("Resource packs", Some(modrinth::PackKind::Resource), false),
                ("Shader packs", Some(modrinth::PackKind::Shader), false),
            ];
            let selected = tabs
                .iter()
                .position(|(_, packs, packs_mode)| {
                    self.browse_modpacks == *packs_mode && (*packs_mode || self.browse_packs == *packs)
                })
                .unwrap_or(0);
            let labels = tabs.map(|t| t.0);
            if let Some(i) = motion::tab_row(ui, "browse-kind", &labels, selected) {
                if i != selected {
                    self.browse_packs = tabs[i].1;
                    self.browse_modpacks = tabs[i].2;
                    self.mod_results.clear();
                    self.mod_query.clear();
                    self.mod_rec_key.clear();
                }
            }
        });
        ui.add_space(8.0);

        let target = self.mods_target();
        let mut search = false;
        ui.horizontal(|ui| {
            let right = 250.0;
            let response = ui.add(
                egui::TextEdit::singleline(&mut self.mod_query)
                    .hint_text(format!("Search {noun}"))
                    .margin(Vec2::new(14.0, 12.0))
                    .desired_width((ui.available_width() - right).max(160.0)),
            );
            // Search while typing: wait for a short pause, and for any search
            // already running to finish, so the newest text always wins.
            let pending = egui::Id::new("browse-search-edited");
            if response.changed() {
                // Read the time first: `ctx.input` inside `ctx.data_mut` locks twice and deadlocks.
                let now = ctx.input(|i| i.time);
                ctx.data_mut(|d| d.insert_temp(pending, now));
            }
            if response.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                search = true;
                ctx.data_mut(|d| d.remove::<f64>(pending));
            }
            if let Some(edited) = ctx.data(|d| d.get_temp::<f64>(pending)) {
                let wait = edited + 0.3 - ctx.input(|i| i.time);
                if wait > 0.0 {
                    ctx.request_repaint_after(std::time::Duration::from_secs_f64(wait));
                } else if self.mod_searching {
                    ctx.request_repaint_after(std::time::Duration::from_millis(100));
                } else {
                    search = true;
                    ctx.data_mut(|d| d.remove::<f64>(pending));
                }
            }
            // Modpacks come from Modrinth only.
            if !modpacks {
                let source = self.mod_curseforge as usize;
                if let Some(i) = motion::tab_row(ui, "browse-source", &["Modrinth", "CurseForge"], source) {
                    if i != source {
                        self.mod_curseforge = i == 1;
                        self.mod_results.clear();
                    }
                }
            }
            // Painted inside the search box: a widget after the tabs would widen
            // the page, resizing every card and jumping the scroll position.
            if self.mod_searching {
                let right = response.rect.right_center() - Vec2::new(18.0, 0.0);
                egui::Spinner::new().paint_at(ui, Rect::from_center_size(right, Vec2::splat(18.0)));
            }
        });
        if search && (target.is_some() || modpacks) {
            self.start_mod_search(ctx.clone());
        }

        ui.add_space(10.0);
        if modpacks {
            ui.label(RichText::new("Installing a modpack creates a new instance.").color(MUTED).size(13.0));
            ui.add_space(12.0);
        }
        let mut choices: Vec<(String, String)> = self
            .instances
            .iter()
            .map(|inst| (inst.dir.clone(), inst.name.clone()))
            .collect();
        if let Some((dir, version, _)) = &target {
            if !choices.iter().any(|(choice, _)| choice == dir) {
                choices.insert(0, (dir.clone(), version.clone()));
            }
        }
        let mut target_changed = false;
        ui.horizontal(|ui| {
            if modpacks {
                return;
            }
            let profile = match &target {
                Some((dir, version, loader)) => {
                    let name = choices
                        .iter()
                        .find(|(choice, _)| choice == dir)
                        .map(|(_, name)| name.clone())
                        .unwrap_or_default();
                    format!("{} · {} · {}", loader, version, name)
                }
                None => "Create an instance first".to_string(),
            };
            ui.label(RichText::new(profile).color(MUTED).size(13.0));
            if choices.len() > 1 {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("mods-instance")
                        .selected_text("Change instance")
                        .show_ui(ui, |ui| {
                            for (dir, name) in &choices {
                                let selected = target
                                    .as_ref()
                                    .map(|(current, _, _)| current == dir)
                                    .unwrap_or(false);
                                if ui.selectable_label(selected, name).clicked() {
                                    self.mods_instance = Some(dir.clone());
                                    target_changed = true;
                                }
                            }
                        });
                });
            }
        });
        if target_changed {
            self.refresh_mods();
            self.mod_results.clear();
        }
        ui.add_space(12.0);

        // Packs work on any instance; only mods need a loader.
        let is_vanilla = self.browse_packs.is_none()
            && !modpacks
            && target
                .as_ref()
                .map(|(_, _, loader)| loader == "Vanilla")
                .unwrap_or(false);
        if is_vanilla {
            egui::Frame::none()
                .fill(CARD)
                .stroke(Stroke::new(1.0_f32, accent_dim()))
                .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new(
                            "This instance is Vanilla, so mods can't be installed. Create a Fabric, \
                             Quilt, NeoForge or Forge instance in New instance, or switch with Change instance.",
                        )
                        .color(TEXT)
                        .size(13.0),
                    );
                });
            ui.add_space(10.0);
        }

        // Nothing searched yet: load the most popular modpacks.
        if modpacks && self.mod_query.trim().is_empty() && !self.mod_searching && self.mod_rec_key != "modpacks" {
            self.mod_rec_key = "modpacks".to_string();
            self.start_mod_search(ctx.clone());
        }
        // Nothing searched yet: load the most popular mods for this instance.
        if !modpacks && self.mod_query.trim().is_empty() && !self.mod_searching {
            if let Some((dir, _, loader)) = &target {
                let key = format!(
                    "{dir}|{}|{}|{}",
                    self.mod_curseforge,
                    self.config.cf_key().is_empty(),
                    if modpacks { "modpacks" } else { self.browse_packs.map_or("mods", |k| k.dir()) }
                );
                if self.mod_rec_key != key && (modpacks || self.browse_packs.is_some() || loader != "Vanilla") {
                    self.mod_rec_key = key;
                    if !(self.mod_curseforge && self.config.cf_key().is_empty()) {
                        self.start_mod_search(ctx.clone());
                    }
                }
            }
        }
        if self.mod_results.is_empty() {
            ui.label(
                RichText::new(if self.mod_searching {
                    "Loading mods..."
                } else if !modpacks && self.mod_curseforge && self.config.cf_key().is_empty() {
                    "Add your CurseForge API key in Settings to browse CurseForge."
                } else if modpacks {
                    "No modpacks found."
                } else {
                    match self.browse_packs {
                        Some(modrinth::PackKind::Resource) => "No resource packs found.",
                        Some(modrinth::PackKind::Shader) => "No shader packs found.",
                        None => "No mods found.",
                    }
                })
                .color(MUTED)
                .size(13.0),
            );
            return;
        }
        ui.label(
            RichText::new(if self.mod_query.trim().is_empty() {
                "Recommended"
            } else {
                "Results"
            })
            .size(18.0)
            .strong(),
        );
        ui.add_space(8.0);

        let can_install = modpacks || (target.is_some() && !is_vanilla);
        let disabled_reason = if target.is_none() {
            "Create an instance first."
        } else if is_vanilla {
            "Vanilla instances can't load mods. Use a Fabric, Quilt, NeoForge or Forge instance."
        } else {
            ""
        };
        let mut install: Option<(String, String)> = None;
        let mut open: Option<modrinth::ProjectHit> = None;
        let results = self.mod_results.clone();
        let none: Vec<modrinth::ModEntry> = Vec::new();

        const GAP: f32 = 12.0;
        const PAD: f32 = 12.0;
        let min_w = self.config.mod_card_min_width();
        const BTN: f32 = 22.0;
        // As many square cards per row as fit; they stretch to fill the width.
        let avail = ui.available_width() - 12.0;
        let cols = (((avail + GAP) / (min_w + GAP)).floor() as usize).clamp(1, 8);
        let side = ((avail - GAP * (cols as f32 - 1.0)) / cols as f32).floor();
        ui.spacing_mut().item_spacing = Vec2::new(GAP, GAP);

        let group = format!(
            "{}-{}",
            modpacks,
            results.first().map(|h| h.project_id.as_str()).unwrap_or("")
        );
        for (row_i, row) in results.chunks(cols).enumerate() {
            ui.horizontal(|ui| {
                for (c, hit) in row.iter().enumerate() {
                    let known = if modpacks { &none } else { match self.browse_packs {
                        Some(modrinth::PackKind::Resource) => &self.installed_packs,
                        Some(modrinth::PackKind::Shader) => &self.installed_shaders,
                        None => &self.installed_mods,
                    } };
                    let installed = known
                        .iter()
                        .any(|m| !m.project_id.is_empty() && m.project_id == hit.project_id);
                    let (rect, card) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
                    // Only the first page slides in. It is tracked off screen too,
                    // so scrolling back does not replay it.
                    let (alpha, dy) = if row_i * cols + c < crate::app::mod_ops::PAGE_SIZE as usize {
                        motion::enter(ctx, "mods", &group, &hit.project_id, row_i + c)
                    } else {
                        (1.0, 0.0)
                    };
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let rect = rect.translate(Vec2::new(0.0, dy));
                    let base_opacity = ui.opacity();
                    ui.set_opacity(base_opacity * alpha);
                    let lift = motion::hover_t(ctx, card.id, ui.rect_contains_pointer(rect));
                    let lift_mark = motion::mark(ui);
                    let active = can_install && !installed;
                    let btn_rect = Rect::from_min_size(
                        egui::pos2(rect.right() - PAD - BTN, rect.top() + PAD),
                        Vec2::splat(BTN),
                    );
                    let btn = ui.interact(
                        btn_rect,
                        ui.id().with(("mod-dl", row_i, &hit.project_id)),
                        if active { Sense::click() } else { Sense::hover() },
                    );

                    let painter = ui.painter();
                    painter.rect_filled(
                        rect,
                        Rounding::ZERO,
                        hover_fill(ui, card.id.with("hv"), card.hovered()),
                    );
                    painter.rect_stroke(
                        rect,
                        Rounding::ZERO,
                        Stroke::new(1.0_f32, lerp_color(BORDER, accent_dim(), lift)),
                    );

                    // Icon (or letter placeholder)
                    let icon_rect = Rect::from_min_size(rect.min + Vec2::splat(PAD), Vec2::splat(40.0));
                    let icon_tex = hit
                        .icon_url
                        .as_deref()
                        .and_then(|u| self.mod_icons.get_url(u, ctx));
                    match icon_tex {
                        Some(t) => egui::Image::new(egui::load::SizedTexture::new(
                            t.id(),
                            t.size_vec2(),
                        ))
                        .rounding(Rounding::ZERO)
                        .paint_at(ui, icon_rect),
                        None => {
                            painter.rect_filled(icon_rect, Rounding::ZERO, Color32::from_rgb(34, 30, 52));
                            painter.text(
                                icon_rect.center(),
                                Align2::CENTER_CENTER,
                                hit.title
                                    .chars()
                                    .next()
                                    .map(|c| c.to_uppercase().to_string())
                                    .unwrap_or_default(),
                                FontId::proportional(18.0),
                                accent(),
                            );
                        }
                    }

                    // Title + description
                    let text_w = side - PAD * 2.0;
                    let title = wrapped_galley(ui, &hit.title, 14.5, TEXT, text_w, 2);
                    let title_pos = egui::pos2(rect.left() + PAD, icon_rect.bottom() + 8.0);
                    let title_h = title.size().y;
                    painter.galley(title_pos, title, TEXT);
                    let desc_y = title_pos.y + title_h + 4.0;
                    let rows = ((rect.bottom() - PAD + 2.0 - desc_y) / 15.5).floor().max(0.0) as usize;
                    if rows > 0 {
                        let desc = wrapped_galley(ui, &hit.description, 12.0, MUTED, text_w, rows.min(5));
                        painter.galley(egui::pos2(title_pos.x, desc_y), desc, MUTED);
                    }

                    // Small download button
                    let (fill, ink) = if installed {
                        (Color32::from_rgb(34, 30, 52), accent())
                    } else if !can_install {
                        (Color32::from_rgb(34, 34, 40), Color32::from_rgb(92, 92, 100))
                    } else if btn.hovered() {
                        (lighten(accent_dim(), 18), Color32::WHITE)
                    } else {
                        (accent_dim(), Color32::WHITE)
                    };
                    painter.rect_filled(btn_rect, Rounding::ZERO, fill);
                    let c = btn_rect.center();
                    let stroke = Stroke::new(1.5_f32, ink);
                    if installed {
                        painter.line_segment([c + Vec2::new(-4.2, 0.0), c + Vec2::new(-1.4, 3.5)], stroke);
                        painter.line_segment([c + Vec2::new(-1.4, 3.5), c + Vec2::new(4.9, -3.5)], stroke);
                    } else {
                        painter.line_segment([c + Vec2::new(0.0, -5.6), c + Vec2::new(0.0, 2.1)], stroke);
                        painter.line_segment([c + Vec2::new(0.0, 2.8), c + Vec2::new(-3.5, -0.7)], stroke);
                        painter.line_segment([c + Vec2::new(0.0, 2.8), c + Vec2::new(3.5, -0.7)], stroke);
                        painter.line_segment([c + Vec2::new(-4.9, 5.6), c + Vec2::new(4.9, 5.6)], stroke);
                    }
                    let tip = if installed {
                        "Installed"
                    } else if !can_install {
                        disabled_reason
                    } else {
                        "Install"
                    };
                    let btn = btn.on_hover_text(tip);
                    if active {
                        btn.clone().on_hover_cursor(egui::CursorIcon::PointingHand);
                    }
                    if active && btn.clicked() {
                        install = Some((hit.project_id.clone(), hit.title.clone()));
                    }
                    if card.hovered() && !btn.hovered() {
                        ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
                    }
                    if card.clicked() {
                        open = Some(hit.clone());
                    }
                    motion::shift(ui, lift_mark, -motion::LIFT * lift);
                    ui.set_opacity(base_opacity);
                }
            });
        }
        // Load the next page shortly before the end scrolls into view.
        if self.mod_more {
            if self.mod_searching {
                ui.vertical_centered(|ui| ui.spinner());
            } else if self.mod_failed {
                if ui.add(ghost_button("Load more")).clicked() {
                    self.start_mod_more(ctx.clone());
                }
            } else if ui.cursor().top() < ui.clip_rect().bottom() + side * 2.0 {
                self.start_mod_more(ctx.clone());
            }
        }
        if let Some(hit) = open {
            self.open_project(hit, ctx);
            return;
        }
        if let Some((project_id, title)) = install {
            if modpacks {
                self.start_modpack_download(project_id, title, None, ctx.clone());
            } else {
                self.start_mod_install(project_id, title, None, ctx.clone());
            }
        }
    }
}
