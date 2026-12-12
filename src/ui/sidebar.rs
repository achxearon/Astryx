use super::*;

impl NebulaApp {
    // ----- sidebar -----------------------------------------------------

    pub(crate) fn sidebar(&mut self, ctx: &egui::Context) {
        self.update_head(ctx);
        let head = self.head.clone();
        let name = self.session.as_ref().map(|s| s.name.clone());
        let initial = name
            .as_ref()
            .and_then(|n| n.chars().next())
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_else(|| "?".to_string());
        let label = name.clone().unwrap_or_else(|| "Sign in".to_string());
        let accounts = self.accounts.clone();
        let active_uuid = self.session.as_ref().map(|s| s.uuid.clone());
        let mut go_settings = false;
        let mut switch_to: Option<String> = None;
        let mut add_microsoft = false;
        let mut add_offline = false;
        let mut remove_active = false;

        egui::SidePanel::left("sidebar")
            .exact_width(214.0)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(PANEL)
                    .inner_margin(egui::Margin::symmetric(12.0, 22.0)),
            )
            .show(ctx, |ui| {
                let panel = ui.clip_rect();
                ui.painter().vline(
                    panel.right() - 0.5,
                    panel.y_range(),
                    Stroke::new(1.0_f32, BORDER),
                );
                ui.horizontal(|ui| {
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        brand_icon(ui, 2.0);
                        ui.label(RichText::new("Nebula").color(accent()).font(egui::FontId::new(18.0, egui::FontFamily::Name("nebula_retro".into()))));
                    });
                });
                ui.add_space(22.0);

                let items = [
                    (Page::Home, "Home"),
                    (Page::Mods, "Browse mods"),
                    (Page::Settings, "Settings"),
                ];
                for (target, text) in items {
                    let selected = self.page == target
                        || (target == Page::Home && self.page == Page::Instance);
                    if nav_item(ui, text, selected) {
                        self.page = target;
                    }
                }

                ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
                    let width = ui.available_width();
                    let (rect, response) =
                        ui.allocate_exact_size(Vec2::new(width, 44.0), Sense::click());
                    if response.hovered() {
                        ui.painter().rect_filled(rect, Rounding::ZERO, CARD);
                    }
                    let head_rect = Rect::from_center_size(
                        egui::pos2(rect.left() + 24.0, rect.center().y),
                        Vec2::splat(30.0),
                    );
                    paint_head(ui, &head, head_rect, &initial);
                    ui.painter().text(
                        egui::pos2(rect.left() + 48.0, rect.center().y),
                        Align2::LEFT_CENTER,
                        &label,
                        FontId::proportional(14.0),
                        MUTED,
                    );
                    if response.clicked() {
                        go_settings = true;
                    }
                    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                    response.context_menu(|ui| {
                        ui.set_min_width(230.0);
                        if !accounts.is_empty() {
                            ui.label(RichText::new("Accounts").color(MUTED).size(12.0));
                            for acc in &accounts {
                                let active = active_uuid.as_deref() == Some(acc.uuid.as_str());
                                let kind = if acc.offline { "Offline" } else { "Microsoft" };
                                if ui
                                    .selectable_label(active, format!("{}  ·  {}", acc.name, kind))
                                    .clicked()
                                {
                                    switch_to = Some(acc.uuid.clone());
                                    ui.close_menu();
                                }
                            }
                            ui.separator();
                        }
                        if ui.button("Add Microsoft account").clicked() {
                            add_microsoft = true;
                            ui.close_menu();
                        }
                        if ui.button("Add offline account").clicked() {
                            add_offline = true;
                            ui.close_menu();
                        }
                        if active_uuid.is_some() {
                            ui.separator();
                            if ui
                                .button(
                                    RichText::new("Remove current account")
                                        .color(Color32::from_rgb(240, 120, 120)),
                                )
                                .clicked()
                            {
                                remove_active = true;
                                ui.close_menu();
                            }
                        }
                    });
                });
            });

        if let Some(uuid) = switch_to {
            self.switch_account(&uuid);
        }
        if add_microsoft {
            self.start_sign_in();
        }
        if add_offline {
            self.open_offline_dialog();
        }
        if remove_active {
            self.sign_out();
        }

        if go_settings {
            self.page = Page::Settings;
        }
    }
}
