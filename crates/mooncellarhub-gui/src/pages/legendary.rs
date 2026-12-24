//! Legendary / Epic Games integration.

use crate::app::{App, Task};
use crate::theme::*;
use crate::widgets;
use egui::{RichText, Ui};
use mooncellarhub_core::legendary::{self, Action};

pub fn show(app: &mut App, ui: &mut Ui) {
    widgets::title(ui, "Legendary");
    widgets::subtitle(
        ui,
        "Epic Games through legendary: install, verify, move games and sync cloud saves.",
    );
    ui.add_space(12.0);

    widgets::page(ui, |ui| {
        widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::section(ui, "Status");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    widgets::pill(
                        ui,
                        if legendary::signed_in(&app.paths) {
                            "signed in"
                        } else {
                            "not signed in"
                        },
                        if legendary::signed_in(&app.paths) {
                            POSITIVE
                        } else {
                            ATTENTION
                        },
                    );
                    widgets::pill(
                        ui,
                        if legendary::available() {
                            "legendary found"
                        } else {
                            "missing"
                        },
                        if legendary::available() {
                            POSITIVE
                        } else {
                            NEGATIVE
                        },
                    );
                });
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if widgets::secondary(ui, "Sign in").clicked() {
                    app.execute(Task::Legendary(Action::SignIn));
                }
                if widgets::secondary(ui, "Sign out").clicked() {
                    app.execute(Task::Legendary(Action::SignOut));
                }
                if widgets::secondary(ui, "Load installed games").clicked() {
                    app.execute(Task::FetchGames { installed: true });
                }
                if widgets::secondary(ui, "Load all games").clicked() {
                    app.execute(Task::FetchGames { installed: false });
                }
            });
            if let Some(account) = legendary::account_id(&app.paths) {
                ui.label(
                    RichText::new(format!("account id: {account}"))
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
            }
        });

        ui.add_space(10.0);
        widgets::card(ui, |ui| {
            widgets::section(ui, "Game");
            let games = app.games.clone();
            let current = games
                .iter()
                .find(|game| game.app_name == app.legendary.app)
                .map(|game| game.app_title.clone())
                .unwrap_or_else(|| {
                    if app.legendary.app.is_empty() {
                        "Select a game".to_string()
                    } else {
                        app.legendary.app.clone()
                    }
                });
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("legendary-page-game")
                    .width(320.0)
                    .selected_text(current)
                    .show_ui(ui, |ui| {
                        if games.is_empty() {
                            ui.label(
                                RichText::new("Press „Load installed games“ first")
                                    .size(12.0)
                                    .color(TEXT_MUTED),
                            );
                        }
                        for game in &games {
                            if ui
                                .selectable_label(
                                    game.app_name == app.legendary.app,
                                    &game.app_title,
                                )
                                .clicked()
                            {
                                app.legendary.app = game.app_name.clone();
                            }
                        }
                    });
                let mut app_name = app.legendary.app.clone();
                let width = (ui.available_width() - 8.0).max(140.0);
                if widgets::input_width(ui, &mut app_name, "app name, e.g. Sugar", width).changed()
                {
                    app.legendary.app = app_name;
                }
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                let mut path = app.legendary.path.clone();
                let width = (ui.available_width() - 130.0).max(140.0);
                if widgets::input_width(ui, &mut path, "Install / import path", width).changed() {
                    app.legendary.path = path;
                }
                if widgets::ghost(ui, "Default base").clicked() {
                    app.legendary.path = legendary::default_install_base(&app.paths);
                }
            });
            let game_name = app.legendary.app.clone();
            let game = || game_name.clone();
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if widgets::secondary(ui, "Install").clicked() {
                    app.execute(Task::Legendary(Action::Install {
                        app: game(),
                        base_path: app.legendary.path.clone(),
                    }));
                }
                if widgets::secondary(ui, "Import").clicked() {
                    app.execute(Task::Legendary(Action::Import {
                        app: game(),
                        path: app.legendary.path.clone(),
                    }));
                }
                if widgets::secondary(ui, "Move").clicked() {
                    app.execute(Task::Legendary(Action::Move {
                        app: game(),
                        path: app.legendary.path.clone(),
                    }));
                }
                if widgets::secondary(ui, "Update").clicked() {
                    app.execute(Task::Legendary(Action::Update { app: game() }));
                }
                if widgets::secondary(ui, "Verify").clicked() {
                    app.execute(Task::Legendary(Action::Verify { app: game() }));
                }
                if widgets::secondary(ui, "Repair").clicked() {
                    app.execute(Task::Legendary(Action::Repair { app: game() }));
                }
                if widgets::danger_quiet(ui, "Uninstall").clicked() {
                    app.dialog = Some(crate::app::Dialog {
                        title: "Uninstall game".to_string(),
                        description: format!(
                            "legendary uninstall {} removes the installed files.",
                            app.legendary.app
                        ),
                        fields: Vec::new(),
                        check: None,
                        confirm: "Uninstall".to_string(),
                        danger: true,
                        action: crate::app::DialogAction::LegendaryUninstall {
                            app: app.legendary.app.clone(),
                        },
                    });
                }
            });
        });

        ui.add_space(10.0);
        widgets::card(ui, |ui| {
            widgets::section(ui, "Saves and diagnostics");
            ui.horizontal_wrapped(|ui| {
                if widgets::secondary(ui, "Check updates").clicked() {
                    app.execute(Task::Legendary(Action::CheckUpdates));
                }
                if widgets::secondary(ui, "Upload saves").clicked() {
                    app.execute(Task::Legendary(Action::UploadSaves));
                }
                if widgets::secondary(ui, "Fix saves").clicked() {
                    app.execute(Task::Legendary(Action::FixSaves));
                }
                if widgets::secondary(ui, "Game info").clicked() {
                    app.execute(Task::Legendary(Action::Info {
                        app: app.legendary.app.clone(),
                    }));
                }
            });
            if let Some((app_name, info)) = &app.info_cache {
                ui.add_space(6.0);
                let title = info["game"]["title"].as_str().unwrap_or(app_name);
                widgets::kv(ui, "Title", title);
                widgets::kv(ui, "App", app_name);
                if let Some(install) = info["install"]["install_path"].as_str() {
                    widgets::kv(ui, "Install path", install);
                }
                let cloud = info["game"]["cloud_saves_supported"]
                    .as_bool()
                    .unwrap_or(false);
                widgets::kv(ui, "Cloud saves", if cloud { "yes" } else { "no" });
            }
        });

        ui.add_space(10.0);
        widgets::card(ui, |ui| {
            widgets::section(ui, "Easy Anti-Cheat overlay");
            ui.label(
                RichText::new("The Epic overlay is installed next to the prefix (.overlay).")
                    .size(12.0)
                    .color(TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if widgets::secondary(ui, "Install overlay").clicked() {
                    let prefix = app.legendary_prefix();
                    app.execute(Task::Legendary(Action::EosInstall {
                        path: format!("{prefix}/.overlay"),
                    }));
                }
                if widgets::secondary(ui, "Update overlay").clicked() {
                    app.execute(Task::Legendary(Action::EosUpdate));
                }
                if widgets::secondary(ui, "Remove overlay").clicked() {
                    app.execute(Task::Legendary(Action::EosRemove));
                }
            });
        });
    });
}
