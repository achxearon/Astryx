use super::*;
use crate::project::{self, Block, ProjectPage};

const SIDE_W: f32 = 290.0;
const BODY_TEXT: Color32 = Color32::from_rgb(205, 205, 214);

/// A Browse result opened as a full page (details, gallery, versions).
pub(crate) struct ProjectView {
    hit: modrinth::ProjectHit,
    page: Option<ProjectPage>,
    blocks: Vec<Block>,
    error: Option<String>,
    rx: Option<Receiver<Result<ProjectPage>>>,
    tab: usize,
    fresh: bool,
}

fn chips(ui: &mut egui::Ui, items: &[String]) {
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
        ui.spacing_mut().button_padding = Vec2::new(8.0, 3.0);
        for item in items {
            ui.add(
                egui::Button::new(RichText::new(item).size(12.0).color(TEXT))
                    .fill(CARD_HI)
                    .stroke(Stroke::new(1.0_f32, BORDER))
                    .rounding(Rounding::ZERO)
                    .wrap_mode(egui::TextWrapMode::Extend)
                    .sense(Sense::hover()),
            );
        }
    });
}

fn side_card(ui: &mut egui::Ui, title: &str, body: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::none()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .inner_margin(egui::Margin::same(14.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            field_label(ui, title);
            ui.add_space(8.0);
            body(ui);
        });
    ui.add_space(10.0);
}

fn muted(ui: &mut egui::Ui, text: &str) {
    ui.label(RichText::new(text).color(MUTED).size(12.5));
}

impl NebulaApp {
    pub(crate) fn open_project(&mut self, hit: modrinth::ProjectHit, ctx: &egui::Context) {
        let (tx, rx) = mpsc::channel();
        let id = hit.project_id.clone();
        let key = self.config.cf_key();
        let ctx = ctx.clone();
        thread::spawn(move || {
            let res = match id.strip_prefix(curseforge::ID_PREFIX) {
                Some(cf) => curseforge::page(&key, cf),
                None => project::modrinth_page(&id),
            };
            let _ = tx.send(res);
            ctx.request_repaint();
        });
        self.project_view = Some(ProjectView {
            hit,
            page: None,
            blocks: Vec::new(),
            error: None,
            rx: Some(rx),
            tab: 0,
            fresh: true,
        });
    }

    pub(crate) fn project_ui(&mut self, ui: &mut egui::Ui, ctx: &egui::Context) {
        let Some(mut view) = self.project_view.take() else {
            return;
        };
        if view.fresh {
            ui.scroll_to_cursor(Some(egui::Align::TOP));
            view.fresh = false;
        }
        let got = view.rx.as_ref().and_then(|rx| rx.try_recv().ok());
        if let Some(res) = got {
            view.rx = None;
            match res {
                Ok(page) => {
                    view.blocks = project::parse_body(&page.body);
                    view.page = Some(page);
                }
                Err(e) => view.error = Some(format!("{e:#}")),
            }
        }

        let close = ui.add(ghost_button("Back")).clicked()
            || ui.input(|i| i.key_pressed(egui::Key::Escape));
        ui.add_space(14.0);

        let page = view.page.take();
        let modpacks = self.browse_modpacks;
        let packs = self.browse_packs;
        let target = self.mods_target();
        let is_vanilla = packs.is_none()
            && !modpacks
            && target.as_ref().is_some_and(|(_, _, loader)| loader == "Vanilla");
        let can_install = modpacks || (target.is_some() && !is_vanilla);
        let installed = !modpacks && {
            let known = match packs {
                Some(modrinth::PackKind::Resource) => &self.installed_packs,
                Some(modrinth::PackKind::Shader) => &self.installed_shaders,
                None => &self.installed_mods,
            };
            known
                .iter()
                .any(|m| !m.project_id.is_empty() && m.project_id == view.hit.project_id)
        };
        let hint = match &target {
            _ if modpacks => "Creates a new instance.".to_string(),
            None => "Create an instance first.".to_string(),
            Some(_) if is_vanilla => "Vanilla instances can't load mods.".to_string(),
            Some((dir, version, loader)) => {
                let name = self
                    .instances
                    .iter()
                    .find(|i| &i.dir == dir)
                    .map(|i| i.name.clone())
                    .unwrap_or_else(|| version.clone());
                format!("{loader} · {version} · {name}")
            }
        };

        // Header
        let title = page.as_ref().map_or(view.hit.title.as_str(), |p| p.title.as_str());
        let summary = page.as_ref().map_or(view.hit.description.as_str(), |p| p.summary.as_str());
        let icon_url = page
            .as_ref()
            .and_then(|p| p.icon_url.clone())
            .or_else(|| view.hit.icon_url.clone());
        let mut stats: Vec<String> = Vec::new();
        if let Some(p) = &page {
            if !p.author.is_empty() {
                stats.push(format!("by {}", p.author));
            }
            stats.push(format!("{} downloads", project::compact(p.downloads)));
            if let Some(f) = p.follows {
                stats.push(format!("{} followers", project::compact(f)));
            }
        }
        let mut install = false;
        let mut open_web: Option<String> = None;
        ui.horizontal_top(|ui| {
            let (icon_rect, _) = ui.allocate_exact_size(Vec2::splat(84.0), Sense::hover());
            match icon_url.as_deref().and_then(|u| self.mod_icons.get_url(u, ctx)) {
                Some(t) => egui::Image::new(egui::load::SizedTexture::new(t.id(), t.size_vec2()))
                    .rounding(Rounding::ZERO)
                    .paint_at(ui, icon_rect),
                None => {
                    ui.painter()
                        .rect_filled(icon_rect, Rounding::ZERO, Color32::from_rgb(34, 30, 52));
                    ui.painter().text(
                        icon_rect.center(),
                        Align2::CENTER_CENTER,
                        title.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default(),
                        FontId::proportional(30.0),
                        accent(),
                    );
                }
            }
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.add(egui::Label::new(RichText::new(title).size(28.0).strong()).wrap());
                ui.add(egui::Label::new(RichText::new(summary).size(14.0).color(BODY_TEXT)).wrap());
                if !stats.is_empty() {
                    muted(ui, &stats.join("  ·  "));
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    let label = if installed {
                        "Installed"
                    } else if modpacks {
                        "Install as new instance"
                    } else {
                        "Install"
                    };
                    ui.add_enabled_ui(can_install && !installed, |ui| {
                        if ui.add(primary_button(label)).clicked() {
                            install = true;
                        }
                    });
                    if let Some(p) = &page {
                        if !p.web_url.is_empty()
                            && ui.add(ghost_button(&format!("Open on {}", p.source))).clicked()
                        {
                            open_web = Some(p.web_url.clone());
                        }
                    }
                    muted(ui, &hint);
                });
            });
        });
        ui.add_space(16.0);

        match (&page, &view.error) {
            (Some(page), _) => {
                let full = ui.available_width() - 12.0;
                if full >= 860.0 {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(full - SIDE_W - 30.0);
                            self.project_main(ui, ctx, &mut view.tab, &view.blocks, page);
                        });
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.set_width(SIDE_W);
                            self.project_side(ui, ctx, page);
                        });
                    });
                } else {
                    self.project_side(ui, ctx, page);
                    self.project_main(ui, ctx, &mut view.tab, &view.blocks, page);
                }
            }
            (None, Some(err)) => {
                ui.label(RichText::new(format!("Could not load this page: {err}")).color(MUTED).size(13.0));
            }
            (None, None) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    muted(ui, "Loading...");
                });
            }
        }

        if let Some(url) = open_web {
            ctx.open_url(egui::OpenUrl::new_tab(url));
        }
        if install {
            let (id, title) = (view.hit.project_id.clone(), view.hit.title.clone());
            if modpacks {
                self.start_modpack_download(id, title, ctx.clone());
            } else {
                self.start_mod_install(id, title, ctx.clone());
            }
        }
        view.page = page;
        if !close {
            self.project_view = Some(view);
        }
    }

    fn project_main(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &egui::Context,
        tab: &mut usize,
        blocks: &[Block],
        page: &ProjectPage,
    ) {
        let mut labels = vec!["Description"];
        if !page.gallery.is_empty() {
            labels.push("Gallery");
        }
        labels.push("Versions");
        *tab = (*tab).min(labels.len() - 1);
        if let Some(i) = motion::tab_row(ui, "project-tabs", &labels, *tab) {
            *tab = i;
        }
        ui.add_space(12.0);
        match labels[*tab] {
            "Gallery" => self.project_gallery(ui, ctx, page),
            "Versions" => project_versions(ui, page),
            _ => {
                if blocks.is_empty() {
                    muted(ui, "No description.");
                } else {
                    self.render_blocks(ui, ctx, blocks);
                }
            }
        }
        ui.add_space(24.0);
    }

    fn render_blocks(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, blocks: &[Block]) {
        let width = ui.available_width();
        for block in blocks {
            match block {
                Block::Heading(level, t) => {
                    ui.add_space(8.0);
                    let size = match level {
                        1 => 24.0,
                        2 => 20.0,
                        3 => 17.0,
                        _ => 15.0,
                    };
                    ui.add(egui::Label::new(RichText::new(t).size(size).strong().color(TEXT)).wrap());
                    ui.add_space(4.0);
                }
                Block::Para(t) => {
                    ui.add(egui::Label::new(RichText::new(t).size(14.0).color(BODY_TEXT)).wrap());
                    ui.add_space(8.0);
                }
                Block::Bullet(t) => {
                    ui.horizontal_top(|ui| {
                        ui.add_space(8.0);
                        if t.chars().next().is_some_and(|c| c.is_ascii_digit()) {
                            ui.add(egui::Label::new(RichText::new(t).size(14.0).color(BODY_TEXT)).wrap());
                        } else {
                            ui.label(RichText::new("•").size(14.0).color(accent()));
                            ui.add(egui::Label::new(RichText::new(t).size(14.0).color(BODY_TEXT)).wrap());
                        }
                    });
                    ui.add_space(3.0);
                }
                Block::Code(code) => {
                    egui::Frame::none()
                        .fill(PANEL)
                        .stroke(Stroke::new(1.0_f32, BORDER))
                        .inner_margin(egui::Margin::same(10.0))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.add(
                                egui::Label::new(RichText::new(code).monospace().size(12.5).color(BODY_TEXT))
                                    .wrap(),
                            );
                        });
                    ui.add_space(8.0);
                }
                Block::Image(url) => {
                    if let Some(tex) = self.project_images.get(url, ctx) {
                        let size = tex.size_vec2();
                        let w = size.x.min(width);
                        let h = w * size.y / size.x.max(1.0);
                        ui.add(
                            egui::Image::new(egui::load::SizedTexture::new(tex.id(), Vec2::new(w, h)))
                                .rounding(Rounding::ZERO),
                        );
                        ui.add_space(8.0);
                    }
                }
                Block::Rule => {
                    ui.add_space(4.0);
                    ui.separator();
                    ui.add_space(4.0);
                }
            }
        }
    }

    fn project_gallery(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, page: &ProjectPage) {
        const GAP: f32 = 12.0;
        let width = ui.available_width();
        let cols = if width >= 640.0 { 2 } else { 1 };
        let cell = ((width - GAP * (cols as f32 - 1.0)) / cols as f32).floor();
        for row in page.gallery.chunks(cols) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = GAP;
                for shot in row {
                    ui.vertical(|ui| {
                        ui.set_width(cell);
                        match self.project_images.get(&shot.url, ctx) {
                            Some(tex) => {
                                let size = tex.size_vec2();
                                let h = cell * size.y / size.x.max(1.0);
                                let resp = ui.add(
                                    egui::Image::new(egui::load::SizedTexture::new(tex.id(), Vec2::new(cell, h)))
                                        .rounding(Rounding::ZERO)
                                        .sense(Sense::click()),
                                );
                                if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                                    ctx.open_url(egui::OpenUrl::new_tab(shot.url.clone()));
                                }
                            }
                            None => {
                                let (rect, _) = ui
                                    .allocate_exact_size(Vec2::new(cell, cell * 0.5625), Sense::hover());
                                ui.painter().rect_filled(rect, Rounding::ZERO, CARD);
                                ui.painter().rect_stroke(rect, Rounding::ZERO, Stroke::new(1.0_f32, BORDER));
                            }
                        }
                        if !shot.title.is_empty() {
                            ui.add(egui::Label::new(RichText::new(&shot.title).size(12.5).color(MUTED)).wrap());
                        }
                    });
                }
            });
            ui.add_space(GAP);
        }
    }

    fn project_side(&self, ui: &mut egui::Ui, ctx: &egui::Context, page: &ProjectPage) {
        if !page.game_versions.is_empty() || !page.loaders.is_empty() {
            side_card(ui, "Compatibility", |ui| {
                if !page.game_versions.is_empty() {
                    muted(ui, "Minecraft");
                    let mut shown: Vec<String> = page.game_versions.iter().take(14).cloned().collect();
                    if page.game_versions.len() > shown.len() {
                        shown.push(format!("+{} more", page.game_versions.len() - shown.len()));
                    }
                    chips(ui, &shown);
                    ui.add_space(8.0);
                }
                if !page.loaders.is_empty() {
                    muted(ui, "Loaders");
                    chips(ui, &page.loaders);
                }
            });
        }
        if !page.categories.is_empty() {
            side_card(ui, "Categories", |ui| chips(ui, &page.categories));
        }
        let mut links = page.links.clone();
        if !page.web_url.is_empty() {
            links.insert(0, (format!("{} page", page.source), page.web_url.clone()));
        }
        if !links.is_empty() {
            side_card(ui, "Links", |ui| {
                for (label, url) in &links {
                    let resp = ui.link(RichText::new(label).size(13.5).color(accent()));
                    if resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        ctx.open_url(egui::OpenUrl::new_tab(url.clone()));
                    }
                }
            });
        }
        side_card(ui, "Details", |ui| {
            muted(ui, &format!("Downloads: {}", project::compact(page.downloads)));
            if let Some(f) = page.follows {
                muted(ui, &format!("Followers: {}", project::compact(f)));
            }
            if let Some(license) = &page.license {
                muted(ui, &format!("License: {license}"));
            }
        });
    }
}

fn project_versions(ui: &mut egui::Ui, page: &ProjectPage) {
    const MAX: usize = 60;
    if page.versions.is_empty() {
        muted(ui, "No versions listed.");
        return;
    }
    for v in page.versions.iter().take(MAX) {
        egui::Frame::none()
            .fill(CARD)
            .stroke(Stroke::new(1.0_f32, BORDER))
            .inner_margin(egui::Margin::symmetric(12.0, 8.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let name = if v.name.is_empty() { &v.number } else { &v.name };
                    ui.label(RichText::new(name).size(14.0).strong());
                    let (kind, color) = match v.kind.as_str() {
                        "beta" => ("Beta", Color32::from_rgb(230, 170, 70)),
                        "alpha" => ("Alpha", Color32::from_rgb(220, 90, 90)),
                        _ => ("Release", Color32::from_rgb(90, 200, 120)),
                    };
                    ui.label(RichText::new(kind).size(12.0).color(color));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        muted(ui, &format!("{}  ·  {} downloads", v.date, project::compact(v.downloads)));
                    });
                });
                let mut meta: Vec<String> = Vec::new();
                if !v.game_versions.is_empty() {
                    let mut g: Vec<&str> = v.game_versions.iter().take(4).map(String::as_str).collect();
                    let extra = v.game_versions.len().saturating_sub(g.len());
                    if extra > 0 {
                        g.push("…");
                    }
                    meta.push(g.join(", "));
                }
                if !v.loaders.is_empty() {
                    meta.push(v.loaders.join(", "));
                }
                if !v.number.is_empty() && v.number != v.name {
                    meta.push(v.number.clone());
                }
                if !meta.is_empty() {
                    ui.add(egui::Label::new(RichText::new(meta.join("  ·  ")).size(12.5).color(MUTED)).wrap());
                }
            });
        ui.add_space(6.0);
    }
    if page.versions.len() > MAX {
        muted(ui, &format!("Showing {MAX} of {} versions.", page.versions.len()));
    }
}
