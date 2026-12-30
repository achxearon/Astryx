//! Logs tab of the instance view.

use crate::DetailTab;
use super::*;
use crate::logs::{self, Filter, Level};
use std::path::Path;

const AMBER: Color32 = Color32::from_rgb(230, 180, 70);
const RED: Color32 = Color32::from_rgb(220, 95, 95);

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Log,
    Crash,
    Jvm,
}

pub(crate) struct LogState {
    /// Instance the contents belong to; cleared to reload them.
    pub(crate) dir: String,
    lines: Vec<logs::Line>,
    has_log: bool,
    cut: bool,
    crash: Option<(String, Vec<logs::Line>)>,
    jvm: Option<(String, Vec<logs::Line>)>,
    findings: Vec<logs::Finding>,
    view: View,
    filter: Filter,
    query: String,
}

impl Default for LogState {
    fn default() -> Self {
        LogState {
            dir: String::new(),
            lines: Vec::new(),
            has_log: false,
            cut: false,
            crash: None,
            jvm: None,
            findings: Vec::new(),
            view: View::Log,
            filter: Filter::All,
            query: String::new(),
        }
    }
}

fn load(instance: &Path, key: String, previous: &LogState) -> LogState {
    let log = logs::load_log(instance);
    let crash = logs::load_crash(instance);
    let jvm = logs::load_jvm_crash(instance);
    let log_text = log.as_ref().map(|(lines, _)| join(lines)).unwrap_or_default();
    let crash_text = crash.as_ref().map(|c| c.text.clone()).unwrap_or_default();
    let mut findings = logs::diagnose(&log_text, &crash_text);
    if let Some(report) = &jvm {
        findings.insert(0, logs::diagnose_jvm(&report.text));
    }
    LogState {
        dir: key,
        has_log: log.is_some(),
        cut: log.as_ref().is_some_and(|(_, cut)| *cut),
        lines: log.map(|(lines, _)| lines).unwrap_or_default(),
        findings,
        jvm: jvm.map(|c| (c.name, logs::parse(&c.text))),
        crash: crash.map(|c| (c.name, logs::parse(&c.text))),
        view: previous.view,
        filter: previous.filter,
        query: previous.query.clone(),
    }
}

fn join(lines: &[logs::Line]) -> String {
    lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")
}

impl NebulaApp {
    pub(crate) fn detail_logs(&mut self, ui: &mut egui::Ui, ctx: &egui::Context, path: Option<&Path>) {
        let Some(path) = path else { return };
        let key = path.to_string_lossy().into_owned();
        if self.logs.dir != key {
            self.logs = load(path, key, &self.logs);
        }
        let state = &mut self.logs;
        if state.view == View::Crash && state.crash.is_none() {
            state.view = View::Log;
        }
        if state.view == View::Jvm && state.jvm.is_none() {
            state.view = View::Log;
        }

        ui.horizontal(|ui| {
            if pill(ui, "Log", state.view == View::Log).clicked() {
                state.view = View::Log;
            }
            if state.crash.is_some() && pill(ui, "Crash report", state.view == View::Crash).clicked() {
                state.view = View::Crash;
            }
            if state.jvm.is_some() && pill(ui, "Java crash", state.view == View::Jvm).clicked() {
                state.view = View::Jvm;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add(ghost_button("Reload")).clicked() {
                    state.dir.clear();
                }
                if ui.add(ghost_button("Open folder")).clicked() {
                    let target = match state.view {
                        View::Log => path.join("logs"),
                        View::Crash => path.join("crash-reports"),
                        View::Jvm => path.to_path_buf(),
                    };
                    let _ = std::fs::create_dir_all(&target);
                    open_path(&target);
                }
            });
        });
        ui.add_space(6.0);

        if !state.findings.is_empty() {
            card_frame().inner_margin(egui::Margin::same(14.0)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("Likely causes").color(MUTED).size(11.0).strong());
                for finding in &state.findings {
                    ui.add_space(4.0);
                    ui.label(RichText::new(finding.title).color(AMBER).size(14.0));
                    ui.label(RichText::new(&finding.explanation).size(13.0));
                    if let Some(line) = &finding.evidence {
                        ui.label(RichText::new(line).monospace().size(11.0).color(MUTED));
                    }
                }
            });
            ui.add_space(8.0);
        }

        let report = match state.view {
            View::Log => None,
            View::Crash => state.crash.as_ref(),
            View::Jvm => state.jvm.as_ref(),
        };
        let lines: &[logs::Line] = report.map_or(&state.lines, |(_, lines)| lines);
        if state.view == View::Log && !state.has_log {
            ui.label(RichText::new("No log yet. Launch the game to create one.").color(MUTED));
            return;
        }

        let crash_view = state.view != View::Log;
        ui.horizontal(|ui| {
            if !crash_view {
                for (label, filter) in [("All", Filter::All), ("Warnings", Filter::Warnings), ("Errors", Filter::Errors)] {
                    if pill(ui, label, state.filter == filter).clicked() {
                        state.filter = filter;
                    }
                }
            }
            ui.add(egui::TextEdit::singleline(&mut state.query).hint_text("Search").desired_width(180.0));
        });
        ui.add_space(6.0);

        let query = state.query.trim().to_lowercase();
        let filter = if crash_view { Filter::All } else { state.filter };
        let shown: Vec<&logs::Line> = lines
            .iter()
            .filter(|l| filter.allows(l.level) && (query.is_empty() || l.text.to_lowercase().contains(&query)))
            .collect();

        ui.horizontal(|ui| {
            let mut note = format!("{} of {} lines", shown.len(), lines.len());
            if state.cut && !crash_view {
                note.push_str(" (end of a long log)");
            }
            ui.label(RichText::new(note).color(MUTED).size(12.0));
            if ui.add(ghost_button("Copy").small()).clicked() {
                let text = shown.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n");
                ctx.copy_text(text);
                self.status = "Copied to the clipboard.".to_string();
            }
        });

        card_frame().inner_margin(egui::Margin::same(14.0)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            let row = ui.text_style_height(&egui::TextStyle::Monospace).max(14.0);
            egui::ScrollArea::both()
                .max_height(380.0)
                .auto_shrink([false, true])
                .stick_to_bottom(!crash_view)
                .show_rows(ui, row, shown.len(), |ui, range| {
                    for line in &shown[range] {
                        let color = match line.level {
                            Level::Error => RED,
                            Level::Warn => AMBER,
                            Level::Debug => Color32::from_gray(110),
                            Level::Info => Color32::from_gray(190),
                        };
                        ui.label(RichText::new(&line.text).monospace().size(12.0).color(color));
                    }
                });
        });
    }
}

impl NebulaApp {
    /// Shown when a game closes with an error.
    pub(crate) fn crash_window(&mut self, ctx: &egui::Context) {
        if let Some(path) = crate::playtime::take_crash() {
            let state = load(&path, String::new(), &LogState::default());
            let dir = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let (title, text) = state.findings.first().map_or_else(
                || ("The game crashed", "No known cause was found. The log has the details.".to_string()),
                |f| (f.title, f.explanation.clone()),
            );
            self.crash = Some((dir, title, text));
        }
        let Some((dir, title, text)) = self.crash.clone() else { return };
        let name = self.instances.iter().find(|i| i.dir == dir).map_or(dir.clone(), |i| i.name.clone());
        let (mut view, mut close) = (false, false);
        egui::Window::new("Game crashed")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.small(name);
                ui.strong(title);
                ui.label(text);
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    view = ui.button("View logs").clicked();
                    close = ui.button("Dismiss").clicked();
                });
            });
        if view {
            self.open_detail(dir);
            self.detail_tab = DetailTab::Logs;
            self.logs.dir.clear();
        }
        if view || close {
            self.crash = None;
        }
    }
}
