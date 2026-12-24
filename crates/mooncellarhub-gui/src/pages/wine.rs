//! Wine and Proton: prefixes, runners and compatibility tweaks.

use crate::app::{App, Dialog, DialogAction, Task};
use crate::theme::*;
use crate::widgets::{self, ButtonKind};
use egui::{RichText, Ui};
use mooncellarhub_core::model::{NamedPath, PrefixLists};

const TOOLS: [(&str, &str); 9] = [
    ("winecfg", "winecfg"),
    ("control panel", "control"),
    ("task manager", "taskmgr"),
    ("explorer", "explorer"),
    ("uninstaller", "uninstaller"),
    ("regedit", "regedit"),
    ("stop wineserver", "wineserver -k"),
    ("kill wineserver", "wineserver -k9"),
    ("custom command…", ""),
];

pub fn show(app: &mut App, ui: &mut Ui) {
    widgets::title(ui, "Wine & Proton");
    widgets::subtitle(
        ui,
        "Manage prefixes, runners and install DXVK, VKD3D or media foundation fixes.",
    );
    ui.add_space(12.0);

    widgets::page(ui, |ui| {
        prefix_section(app, ui, "wine", "Wine prefixes");
        ui.add_space(10.0);
        prefix_section(app, ui, "proton", "Proton prefixes");
        ui.add_space(10.0);
        runner_section(app, ui, "wine", "Wine runners");
        ui.add_space(10.0);
        runner_section(app, ui, "proton", "Proton runners");
    });
}

fn prefix_section(app: &mut App, ui: &mut Ui, kind: &str, title: &str) {
    let items = app.prefixes.clone();
    let list: Vec<NamedPath> = if kind == "proton" {
        items.proton.clone()
    } else {
        items.wine.clone()
    };
    let runners: Vec<NamedPath> = if kind == "proton" {
        app.runners.proton.clone()
    } else {
        app.runners.wine.clone()
    };
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::section(ui, title);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if widgets::secondary(ui, "Add prefix").clicked() {
                    app.dialog = Some(Dialog {
                        title: format!("Add {} prefix", kind),
                        description:
                            "A new WINEPREFIX folder is created and added to prefixes.json."
                                .to_string(),
                        fields: vec![
                            crate::app::DialogField {
                                label: "Name".to_string(),
                                value: String::new(),
                                hint: "My prefix".to_string(),
                            },
                            crate::app::DialogField {
                                label: "Path".to_string(),
                                value: format!("{}/prefixes/", app.paths.root().display()),
                                hint: "/home/deck/.local/share/MoonCellarHub/prefixes/my".to_string(),
                            },
                        ],
                        check: None,
                        confirm: "Add prefix".to_string(),
                        danger: false,
                        action: DialogAction::PrefixAdd {
                            kind: kind.to_string(),
                        },
                    });
                }
            });
        });
        if list.is_empty() {
            widgets::empty_state(ui, "No prefixes", "Add a prefix to manage its tools.");
            return;
        }
        for (index, prefix) in list.iter().enumerate() {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(&prefix.name).size(13.5).color(TEXT).strong());
                    ui.label(RichText::new(&prefix.path).size(11.0).color(TEXT_MUTED));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::danger_quiet(ui, "Delete").clicked() {
                        app.dialog = Some(Dialog {
                            title: "Remove prefix".to_string(),
                            description: format!(
                                "„{}“ is removed from prefixes.json. Optionally delete the folder.",
                                prefix.name
                            ),
                            fields: Vec::new(),
                            check: Some(("Delete the prefix folder from disk".to_string(), false)),
                            confirm: "Remove".to_string(),
                            danger: true,
                            action: DialogAction::PrefixDelete {
                                kind: kind.to_string(),
                                index,
                                path: prefix.path.clone(),
                            },
                        });
                    }
                    ui.menu_button(
                        RichText::new("DXVK").size(13.0).color(TEXT_SECONDARY),
                        |ui| {
                            if ui.button("Install from Git").clicked() {
                                app.execute(Task::Dxvk {
                                    prefix: prefix.path.clone(),
                                    runner: first_runner(&runners),
                                    git: true,
                                });
                                ui.close();
                            }
                            if ui.button("Install latest release").clicked() {
                                app.execute(Task::Dxvk {
                                    prefix: prefix.path.clone(),
                                    runner: first_runner(&runners),
                                    git: false,
                                });
                                ui.close();
                            }
                        },
                    );
                    ui.menu_button(
                        RichText::new("VKD3D").size(13.0).color(TEXT_SECONDARY),
                        |ui| {
                            if ui.button("Install from Git").clicked() {
                                app.execute(Task::Vkd3d {
                                    prefix: prefix.path.clone(),
                                    runner: first_runner(&runners),
                                    git: true,
                                });
                                ui.close();
                            }
                            if ui.button("Install latest release").clicked() {
                                app.execute(Task::Vkd3d {
                                    prefix: prefix.path.clone(),
                                    runner: first_runner(&runners),
                                    git: false,
                                });
                                ui.close();
                            }
                        },
                    );
                    ui.menu_button(
                        RichText::new("Media Foundation").size(13.0).color(TEXT_SECONDARY),
                        |ui| {
                            if ui.button("mf-install").clicked() {
                                app.execute(Task::Mf { cab: false });
                                ui.close();
                            }
                            if ui.button("mf-installcab").clicked() {
                                app.execute(Task::Mf { cab: true });
                                ui.close();
                            }
                        },
                    );
                    if widgets::secondary(ui, "Winetricks").clicked() {
                        if !app.system.tools.winetricks {
                            app.flash_error("winetricks is not installed");
                        } else {
                            app.dialog = Some(Dialog {
                                title: "Winetricks".to_string(),
                                description: "Arguments are passed to winetricks. Leave empty to open the GUI."
                                    .to_string(),
                                fields: vec![crate::app::DialogField {
                                    label: "Arguments".to_string(),
                                    value: String::new(),
                                    hint: "-q dxvk".to_string(),
                                }],
                                check: None,
                                confirm: "Run".to_string(),
                                danger: false,
                                action: DialogAction::Winetricks {
                                    kind: kind.to_string(),
                                    prefix: prefix.path.clone(),
                                    runner: first_runner(&runners),
                                },
                            });
                        }
                    }
                    ui.menu_button(
                        RichText::new("Tools").size(13.0).color(TEXT_SECONDARY),
                        |ui| {
                            for (label, command) in TOOLS {
                                if ui.button(label).clicked() {
                                    ui.close();
                                    if command.is_empty() {
                                        app.dialog = Some(Dialog {
                                            title: "Custom command".to_string(),
                                            description: "Runs inside the prefix with the selected runner."
                                                .to_string(),
                                            fields: vec![crate::app::DialogField {
                                                label: "Command".to_string(),
                                                value: String::new(),
                                                hint: "dir C:\\".to_string(),
                                            }],
                                            check: None,
                                            confirm: "Run".to_string(),
                                            danger: false,
                                            action: DialogAction::PrefixCommand {
                                                kind: kind.to_string(),
                                                prefix: prefix.path.clone(),
                                                runner: first_runner(&runners),
                                                command: String::new(),
                                            },
                                        });
                                    } else {
                                        app.execute(Task::PrefixRun {
                                            kind: kind.to_string(),
                                            prefix: prefix.path.clone(),
                                            runner: first_runner(&runners),
                                            command: command.to_string(),
                                        });
                                    }
                                }
                            }
                        },
                    );
                    if widgets::secondary(ui, "Create").clicked() {
                        let runner = first_runner(&runners);
                        if runner.is_empty() {
                            app.flash_error("add a runner first");
                        } else {
                            app.dialog = Some(Dialog {
                                title: "Create prefix".to_string(),
                                description: "Runs wineboot inside the prefix.".to_string(),
                                fields: Vec::new(),
                                check: Some(("32-bit prefix (WINEARCH=win32)".to_string(), false)),
                                confirm: "Create".to_string(),
                                danger: false,
                                action: DialogAction::Custom(format!(
                                    "create-prefix|{kind}|{}|{}",
                                    prefix.path, runner
                                )),
                            });
                        }
                    }
                });
            });
            ui.separator();
        }
    });
}

fn runner_section(app: &mut App, ui: &mut Ui, kind: &str, title: &str) {
    let lists: PrefixLists = app.runners.clone();
    let list: Vec<NamedPath> = if kind == "proton" {
        lists.proton.clone()
    } else {
        lists.wine.clone()
    };
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::section(ui, title);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if kind == "wine" {
                    if widgets::secondary(ui, "Install GE-Wine").clicked() {
                        app.execute(Task::InstallLatest("GE-Wine".to_string()));
                    }
                } else {
                    if widgets::secondary(ui, "Install Luxtorpeda").clicked() {
                        app.execute(Task::InstallLatest("Luxtorpeda".to_string()));
                    }
                    if widgets::secondary(ui, "Install GE-Proton").clicked() {
                        app.execute(Task::InstallLatest("GE-Proton".to_string()));
                    }
                }
                if widgets::secondary(ui, "Add runner").clicked() {
                    app.dialog = Some(Dialog {
                        title: format!("Add {} runner", kind),
                        description: "Point at the wine binary or Proton directory.".to_string(),
                        fields: vec![
                            crate::app::DialogField {
                                label: "Name".to_string(),
                                value: String::new(),
                                hint: "GE-Proton".to_string(),
                            },
                            crate::app::DialogField {
                                label: "Path".to_string(),
                                value: String::new(),
                                hint: "/usr/bin/wine".to_string(),
                            },
                        ],
                        check: None,
                        confirm: "Add runner".to_string(),
                        danger: false,
                        action: DialogAction::RunnerAdd {
                            kind: kind.to_string(),
                        },
                    });
                }
            });
        });
        if list.is_empty() {
            widgets::empty_state(ui, "No runners", "Add a runner or install a custom build.");
            return;
        }
        for (index, runner) in list.iter().enumerate() {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(&runner.name).size(13.5).color(TEXT).strong());
                    ui.label(RichText::new(&runner.path).size(11.0).color(TEXT_MUTED));
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if widgets::danger_quiet(ui, "Delete").clicked() {
                        app.dialog = Some(Dialog {
                            title: "Remove runner".to_string(),
                            description: format!("„{}“ is removed from runners.json.", runner.name),
                            fields: Vec::new(),
                            check: Some((
                                "Also delete the runner folder from disk".to_string(),
                                false,
                            )),
                            confirm: "Remove".to_string(),
                            danger: true,
                            action: DialogAction::RunnerDelete {
                                kind: kind.to_string(),
                                index,
                                path: runner.path.clone(),
                            },
                        });
                    }
                    if widgets::secondary(ui, "Winecfg").clicked() {
                        app.execute(Task::PrefixRun {
                            kind: kind.to_string(),
                            prefix: app
                                .prefixes
                                .proton
                                .first()
                                .map(|p| p.path.clone())
                                .unwrap_or_default(),
                            runner: runner.path.clone(),
                            command: "winecfg".to_string(),
                        });
                    }
                });
            });
            ui.separator();
        }
    });
}

fn first_runner(runners: &[NamedPath]) -> String {
    runners
        .first()
        .map(|runner| runner.path.clone())
        .unwrap_or_default()
}

pub fn _unused(_: ButtonKind) {}
