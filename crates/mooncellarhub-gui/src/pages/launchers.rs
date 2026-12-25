//! Launcher list: the home screen.

use crate::app::{App, Dialog, DialogAction, Page, Task};
use crate::theme::*;
use crate::widgets::{self, ButtonKind};
use egui::{Color32, CornerRadius, RichText, Sense, Stroke, StrokeKind, Ui, Vec2};
use mooncellarhub_core::launcher_ops::{self, GenerateKind};

pub fn show(app: &mut App, ui: &mut Ui) {
    widgets::title(ui, "Launchers");
    widgets::subtitle(
        ui,
        "Every launcher becomes a shell script and a desktop entry under the MoonCellarHub menu.",
    );
    ui.add_space(12.0);

    widgets::page(ui, |ui| {
        toolbar(app, ui);
        ui.add_space(12.0);

        let launchers = app.launchers.clone();
        let filter = app.search.to_lowercase();
        let visible: Vec<usize> = launchers
            .iter()
            .enumerate()
            .filter(|(_, launcher)| {
                filter.is_empty()
                    || launcher.name.to_lowercase().contains(&filter)
                    || launcher.info.kind.contains(&filter)
            })
            .map(|(index, _)| index)
            .collect();

        if launchers.is_empty() {
            widgets::card(ui, |ui| {
                widgets::empty_state(
                    ui,
                    "No launchers yet",
                    "Add your first game or application to build its launch script.",
                );
                ui.horizontal(|ui| {
                    ui.add_space(4.0);
                    if widgets::primary(ui, "Add launcher").clicked() {
                        app.start_new_launcher("wine");
                    }
                });
            });
            return;
        }
        if visible.is_empty() {
            widgets::card(ui, |ui| {
                widgets::empty_state(ui, "Nothing matches", "Try another search term.");
            });
            return;
        }

        for index in visible {
            let Some(launcher) = launchers.get(index) else {
                continue;
            };
            let scripts = launcher_ops::script_path(&app.paths, launcher).exists();
            let desktop = launcher_ops::desktop_path(&app.paths, launcher).exists();
            row(app, ui, index, scripts, desktop);
            ui.add_space(8.0);
        }
    });
}

fn toolbar(app: &mut App, ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.menu_button(
            RichText::new("+  Add launcher").size(14.0).color(TEXT),
            |ui| {
                for (kind, label) in [
                    ("wine", "Wine game"),
                    ("proton", "Proton game"),
                    ("umu", "UMU game"),
                    ("linux", "Native application"),
                    ("legendary", "Legendary / Epic game"),
                    ("retroarch", "RetroArch game"),
                ] {
                    if ui.button(label).clicked() {
                        app.start_new_launcher(kind);
                        ui.close();
                    }
                }
            },
        );

        ui.menu_button(RichText::new("Generate").size(14.0).color(TEXT), |ui| {
            if ui.button("Scripts + desktop entries").clicked() {
                app.execute(Task::Generate {
                    kind: GenerateKind::All,
                    only: None,
                });
                ui.close();
            }
            if ui.button("Scripts only").clicked() {
                app.execute(Task::Generate {
                    kind: GenerateKind::Scripts,
                    only: None,
                });
                ui.close();
            }
            if ui.button("Desktop entries only").clicked() {
                app.execute(Task::Generate {
                    kind: GenerateKind::Desktop,
                    only: None,
                });
                ui.close();
            }
        });

        if widgets::secondary(ui, "Open MoonCellarHub folder").clicked() {
            let root = app.paths.root().to_path_buf();
            app.open_launcher_file(&root);
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            widgets::search(ui, &mut app.search, "Search by name or type…");
        });
    });
}

fn row(app: &mut App, ui: &mut Ui, index: usize, scripts: bool, desktop: bool) {
    let Some(launcher) = app.launchers.get(index).cloned() else {
        return;
    };
    let name = launcher.name.clone();

    egui::Frame::NONE
        .fill(BG_SOFT)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(egui::Margin::symmetric(16, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                badge(ui, &name);
                ui.add_space(4.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(&name).size(15.5).color(TEXT).strong());
                    let detail = match launcher.info.kind.as_str() {
                        "wine" | "proton" | "umu" => format!(
                            "{} · {}",
                            launcher.info.kind,
                            launcher.info.exec.clone().unwrap_or_default()
                        ),
                        "linux" => {
                            format!("linux · {}", launcher.info.exec.clone().unwrap_or_default())
                        }
                        "legendary" => format!(
                            "legendary · {}",
                            launcher.info.id.clone().unwrap_or_default()
                        ),
                        "retroarch" => format!(
                            "retroarch · {}",
                            launcher
                                .info
                                .core
                                .as_deref()
                                .and_then(|c| std::path::Path::new(c).file_name())
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default()
                        ),
                        other => other.to_string(),
                    };
                    ui.label(RichText::new(detail).size(11.5).color(TEXT_MUTED));
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::danger_quiet(ui, "Remove").clicked() {
                        app.dialog = Some(Dialog {
                            title: "Remove launcher".to_string(),
                            description: format!(
                                "Delete „{}“ from launchers.json and its generated files.",
                                name
                            ),
                            fields: Vec::new(),
                            check: Some((
                                "Also delete the script and desktop entry".to_string(),
                                true,
                            )),
                            confirm: "Remove".to_string(),
                            danger: true,
                            action: DialogAction::DeleteLauncher {
                                launcher: Box::new(launcher.clone()),
                            },
                        });
                    }
                    ui.menu_button(
                        RichText::new("Generate").size(13.0).color(TEXT_SECONDARY),
                        |ui| {
                            if ui.button("Script + desktop").clicked() {
                                app.execute(Task::Generate {
                                    kind: GenerateKind::All,
                                    only: Some(name.clone()),
                                });
                                ui.close();
                            }
                            if ui.button("Script only").clicked() {
                                app.execute(Task::Generate {
                                    kind: GenerateKind::Scripts,
                                    only: Some(name.clone()),
                                });
                                ui.close();
                            }
                            if ui.button("Desktop entry only").clicked() {
                                app.execute(Task::Generate {
                                    kind: GenerateKind::Desktop,
                                    only: Some(name.clone()),
                                });
                                ui.close();
                            }
                        },
                    );
                    if widgets::secondary(ui, "Edit").clicked() {
                        app.edit_launcher(index);
                    }
                    if widgets::primary(ui, "Run").clicked() {
                        app.run_launcher(&launcher);
                    }
                    ui.add_space(6.0);
                    if desktop {
                        widgets::pill(ui, "desktop", POSITIVE);
                    }
                    if scripts {
                        widgets::pill(ui, "script", ACCENT_SOFT);
                    }
                });
            });
        });
}

/// Deterministic coloured badge with the first letter of the launcher.
pub fn badge(ui: &mut Ui, name: &str) {
    const TINTS: [Color32; 6] = [
        ACCENT,
        POSITIVE,
        ATTENTION,
        Color32::from_rgb(0x4c, 0x9a, 0xff),
        Color32::from_rgb(0xff, 0x7a, 0x59),
        Color32::from_rgb(0xc0, 0x7a, 0xff),
    ];
    let tint = TINTS[name.bytes().map(|b| b as usize).sum::<usize>() % TINTS.len()];
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(38.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(11), tint.gamma_multiply(0.22));
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(11),
        Stroke::new(1.0, tint.gamma_multiply(0.5)),
        StrokeKind::Inside,
    );
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        name.chars().next().unwrap_or('?').to_string(),
        egui::FontId::new(17.0, egui::FontFamily::Proportional),
        tint,
    );
}

/// Shared "no data yet" block with an action.
pub fn hint_card(ui: &mut Ui, title: &str, hint: &str) {
    widgets::card(ui, |ui| {
        ui.label(RichText::new(title).size(14.0).color(TEXT_SECONDARY));
        ui.label(RichText::new(hint).size(12.0).color(TEXT_MUTED));
    });
}

pub fn back_to_list(app: &mut App) {
    app.page = Page::Launchers;
    app.editor = None;
}

pub fn _unused(_: ButtonKind) {}
