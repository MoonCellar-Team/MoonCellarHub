//! Launcher editor: identity, type-specific paths and the launch settings.

use crate::app::{App, Dialog, DialogAction, Editor, Page, Task};
use crate::theme::*;
use crate::widgets::{self, ButtonKind};
use egui::{RichText, Ui};
use mooncellarhub_core::model::{Launcher, LauncherInfo, NamedPath};
use mooncellarhub_core::settings;

pub fn show(app: &mut App, ui: &mut Ui) {
    let Some(mut editor) = app.editor.take() else {
        app.page = Page::Launchers;
        return;
    };
    let gpu = app.system.gpu.clone();
    let prefixes = app.prefixes.clone();
    let runners = app.runners.clone();
    let cores = app.system.cores.clone();
    let games = app.games.clone();
    let tools = app.system.tools.clone();
    let info_cache = app.info_cache.clone();

    let mut pending: Vec<Task> = Vec::new();
    let mut dialog: Option<Dialog> = None;
    let mut finished = false;
    let mut cancelled = false;
    let mut rescan = false;

    ui.horizontal(|ui| {
        if widgets::ghost(ui, "Back").clicked() {
            cancelled = true;
        }
        ui.add_space(6.0);
        let heading = if editor.is_new {
            "New launcher"
        } else if editor.launcher.name.is_empty() {
            "Edit launcher"
        } else {
            editor.launcher.name.as_str()
        };
        ui.label(RichText::new(heading).size(24.0).strong().color(TEXT));
        widgets::pill(ui, &editor.launcher.info.kind, ACCENT_SOFT);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::primary(
                ui,
                if editor.is_new {
                    "Create launcher"
                } else {
                    "Save changes"
                },
            )
            .clicked()
            {
                save(app, &mut editor, &mut pending, &mut finished);
            }
        });
    });
    widgets::subtitle(
        ui,
        "Pick paths, then switch on the launch options. Everything ends up in the generated bash command.",
    );
    ui.add_space(12.0);

    widgets::page(ui, |ui| {
        widgets::card(ui, |ui| {
            widgets::section(ui, "Identity");
            widgets::field(
                ui,
                "Name",
                &mut editor.launcher.name,
                "Game or application name",
            );
            let mut category = editor
                .launcher
                .info
                .category
                .clone()
                .unwrap_or_else(|| default_category(&editor.launcher));
            ui.label(RichText::new("Category").size(12.5).color(TEXT_MUTED));
            if widgets::input(ui, &mut category, "General").changed() {
                editor.launcher.info.category = Some(category);
            }
        });
        ui.add_space(10.0);

        widgets::card(ui, |ui| match editor.launcher.info.kind.as_str() {
            "wine" | "proton" | "umu" => wine_fields(&mut editor, ui, &prefixes, &runners, &mut rescan),
            "linux" => linux_fields(&mut editor, ui, &mut rescan),
            "legendary" => legendary_fields(
                &mut editor,
                ui,
                &prefixes,
                &runners,
                &games,
                info_cache.as_ref(),
                &mut pending,
                &mut dialog,
            ),
            "retroarch" => retroarch_fields(&mut editor, ui, &cores, &tools),
            _ => {
                widgets::field(ui, "Type", &mut editor.launcher.info.kind, "wine");
            }
        });

        if rescan {
            let wine_like = !matches!(editor.launcher.info.kind.as_str(), "linux" | "retroarch");
            let exe = editor
                .launcher
                .info
                .exec
                .clone()
                .or_else(|| editor.launcher.info.executable.clone())
                .unwrap_or_default();
            let folder = if editor.scan_folder.trim().is_empty() {
                std::path::Path::new(&exe)
                    .parent()
                    .map(|p| p.to_string_lossy().into_owned())
                    .unwrap_or_default()
            } else {
                editor.scan_folder.clone()
            };
            editor.scan_folder = folder.clone();
            editor.scan_hits = scan_folder(&folder, wine_like);
            if editor.scan_hits.is_empty() {
                editor.message = Some(format!("no executables found in {}", folder));
            }
        }
        if !editor.scan_hits.is_empty() {
            ui.add_space(8.0);
            widgets::card(ui, |ui| {
                widgets::section(ui, "Found executables");
                for hit in editor.scan_hits.clone() {
                    let label = std::path::Path::new(&hit)
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| hit.clone());
                    if widgets::ghost(ui, &label).on_hover_text(&hit).clicked() {
                        if matches!(editor.launcher.info.kind.as_str(), "retroarch") {
                            editor.launcher.info.executable = Some(hit.clone());
                            editor.launcher.info.rom = Some(hit.clone());
                        } else {
                            editor.launcher.info.exec = Some(hit.clone());
                        }
                        if editor.launcher.name.trim().is_empty() {
                            editor.launcher.name = std::path::Path::new(&hit)
                                .file_name()
                                .map(|n| n.to_string_lossy().trim_end_matches(".exe").to_string())
                                .unwrap_or_default();
                        }
                        editor.message = Some(format!("selected {}", hit));
                    }
                }
            });
        }

        ui.add_space(10.0);
        settings_card(&mut editor, ui, &gpu);

        if let Some(message) = editor.message.clone() {
            ui.add_space(8.0);
            ui.label(RichText::new(message).size(12.0).color(ATTENTION));
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if widgets::primary(
                ui,
                if editor.is_new {
                    "Create launcher"
                } else {
                    "Save changes"
                },
            )
            .clicked()
            {
                save(app, &mut editor, &mut pending, &mut finished);
            }
            if widgets::secondary(ui, "Cancel").clicked() {
                cancelled = true;
            }
        });
    });

    if finished || cancelled {
        app.editor = None;
        app.page = Page::Launchers;
    } else {
        app.editor = Some(editor);
    }
    if let Some(dialog) = dialog {
        app.dialog = Some(dialog);
    }
    for task in pending {
        app.execute(task);
    }
}

fn save(app: &App, editor: &mut Editor, pending: &mut Vec<Task>, finished: &mut bool) {
    let mut launcher = editor.launcher.clone();
    if launcher.name.trim().is_empty() {
        editor.message = Some("A name is required.".to_string());
        return;
    }
    launcher.name = launcher.name.trim().to_string();
    launcher.settings = settings::collect(&editor.groups);
    let kind = launcher.info.kind.clone();
    let problem = match kind.as_str() {
        "wine" | "proton" | "umu" => launcher
            .info
            .exec
            .as_deref()
            .unwrap_or("")
            .trim()
            .is_empty(),
        "linux" => launcher
            .info
            .exec
            .as_deref()
            .unwrap_or("")
            .trim()
            .is_empty(),
        "legendary" => launcher.info.id.as_deref().unwrap_or("").trim().is_empty(),
        "retroarch" => {
            launcher.info.rom.as_deref().unwrap_or("").trim().is_empty()
                || launcher
                    .info
                    .core
                    .as_deref()
                    .unwrap_or("")
                    .trim()
                    .is_empty()
        }
        _ => true,
    };
    if problem {
        editor.message = Some(match kind.as_str() {
            "legendary" => "Choose an Epic game first.".to_string(),
            "retroarch" => "Choose a core and a ROM first.".to_string(),
            _ => "Pick an executable first.".to_string(),
        });
        return;
    }
    let _ = app;
    pending.push(Task::SaveLauncher {
        launcher,
        previous_name: editor.previous_name.clone(),
    });
    *finished = true;
}

fn default_category(launcher: &Launcher) -> String {
    mooncellarhub_core::launcher_ops::category(launcher)
}

fn wine_fields(
    editor: &mut Editor,
    ui: &mut Ui,
    prefixes: &mooncellarhub_core::model::PrefixLists,
    runners: &mooncellarhub_core::model::PrefixLists,
    rescan: &mut bool,
) {
    let kind = editor.launcher.info.kind.clone();
    let is_proton = matches!(kind.as_str(), "proton" | "umu");
    let prefix_items = if is_proton {
        &prefixes.proton
    } else {
        &prefixes.wine
    };
    let runner_items = if is_proton {
        &runners.proton
    } else {
        &runners.wine
    };
    widgets::section(ui, "Paths");
    path_picker(
        ui,
        "prefix",
        "Wine prefix",
        &mut editor.launcher.info.prefix,
        prefix_items,
        "/home/deck/.wine",
    );
    path_picker(
        ui,
        "runner",
        if is_proton {
            "Proton build"
        } else {
            "Wine runner"
        },
        &mut editor.launcher.info.runner,
        runner_items,
        "/usr/bin/wine",
    );
    if kind == "umu" {
        let mut game_id = editor.launcher.info.game_id.clone().unwrap_or_default();
        ui.label(RichText::new("GAMEID (optional)").size(12.5).color(TEXT_MUTED));
        if widgets::input(ui, &mut game_id, "umu-default").changed() {
            editor.launcher.info.game_id = (!game_id.trim().is_empty()).then_some(game_id);
        }
        let mut store = editor.launcher.info.store.clone().unwrap_or_default();
        ui.label(RichText::new("STORE (optional)").size(12.5).color(TEXT_MUTED));
        if widgets::input(ui, &mut store, "none / egs / gog / ea / battlenet").changed() {
            editor.launcher.info.store = (!store.trim().is_empty()).then_some(store);
        }
    }
    executable_row(editor, ui, rescan, "Executable");
}

fn linux_fields(editor: &mut Editor, ui: &mut Ui, rescan: &mut bool) {
    widgets::section(ui, "Paths");
    executable_row(editor, ui, rescan, "Executable");
}

fn executable_row(editor: &mut Editor, ui: &mut Ui, rescan: &mut bool, label: &str) {
    widgets::section(ui, label);
    let mut value = editor.launcher.info.exec.clone().unwrap_or_default();
    if widgets::input(ui, &mut value, "/path/to/executable").changed() {
        editor.launcher.info.exec = if value.trim().is_empty() {
            None
        } else {
            Some(value.clone())
        };
    }
    ui.horizontal(|ui| {
        let mut folder = editor.scan_folder.clone();
        let width = (ui.available_width() - 130.0).max(120.0);
        if widgets::input_width(ui, &mut folder, "Folder to scan", width).changed() {
            editor.scan_folder = folder;
        }
        if widgets::secondary(ui, "Scan folder").clicked() {
            *rescan = true;
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn legendary_fields(
    editor: &mut Editor,
    ui: &mut Ui,
    prefixes: &mooncellarhub_core::model::PrefixLists,
    runners: &mooncellarhub_core::model::PrefixLists,
    games: &[mooncellarhub_core::legendary::LegendGame],
    info_cache: Option<&(String, serde_json::Value)>,
    pending: &mut Vec<Task>,
    dialog: &mut Option<Dialog>,
) {
    widgets::section(ui, "Epic game");
    let runner_type = editor
        .launcher
        .info
        .runner_type
        .clone()
        .unwrap_or_else(|| "wine".to_string());
    ui.horizontal(|ui| {
        ui.label(RichText::new("Runner type").size(12.5).color(TEXT_MUTED));
        for candidate in ["wine", "proton"] {
            if widgets::button(
                ui,
                candidate,
                if runner_type == candidate {
                    ButtonKind::Primary
                } else {
                    ButtonKind::Secondary
                },
            )
            .clicked()
            {
                editor.launcher.info.runner_type = Some(candidate.to_string());
                editor.launcher.info.user_path = Some(if candidate == "proton" {
                    "/drive_c/users".to_string()
                } else {
                    "/pfx/drive_c/users".to_string()
                });
            }
        }
    });

    ui.horizontal(|ui| {
        if widgets::secondary(ui, "Load installed games").clicked() {
            pending.push(Task::FetchGames { installed: true });
        }
        if widgets::secondary(ui, "Load owned games").clicked() {
            pending.push(Task::FetchGames { installed: false });
        }
    });

    let current = games
        .iter()
        .find(|game| Some(&game.app_name) == editor.launcher.info.id.as_ref())
        .map(|game| game.app_title.clone())
        .unwrap_or_else(|| {
            editor
                .launcher
                .info
                .id
                .clone()
                .unwrap_or_else(|| "No game selected".to_string())
        });
    egui::ComboBox::from_id_salt("legendary-game")
        .width(ui.available_width() * 0.6)
        .selected_text(current)
        .show_ui(ui, |ui| {
            if games.is_empty() {
                ui.label(
                    RichText::new("Load the game list first")
                        .size(12.0)
                        .color(TEXT_MUTED),
                );
            }
            for game in games {
                if ui
                    .selectable_label(
                        Some(&game.app_name) == editor.launcher.info.id.as_ref(),
                        format!("{}  ·  {}", game.app_title, game.app_name),
                    )
                    .clicked()
                {
                    editor.launcher.info.id = Some(game.app_name.clone());
                    if editor.launcher.name.trim().is_empty() {
                        editor.launcher.name = game.app_title.clone();
                    }
                }
            }
        });

    let is_proton = runner_type == "proton";
    path_picker(
        ui,
        "legendary-prefix",
        "Prefix",
        &mut editor.launcher.info.prefix,
        if is_proton {
            &prefixes.proton
        } else {
            &prefixes.wine
        },
        "/home/deck/.wine",
    );
    path_picker(
        ui,
        "legendary-runner",
        if is_proton {
            "Proton build"
        } else {
            "Wine runner"
        },
        &mut editor.launcher.info.runner,
        if is_proton {
            &runners.proton
        } else {
            &runners.wine
        },
        "/usr/bin/wine",
    );
    let mut user_path = editor.launcher.info.user_path.clone().unwrap_or_default();
    if widgets::input(ui, &mut user_path, "/drive_c/users/deck").changed() {
        editor.launcher.info.user_path = if user_path.is_empty() {
            None
        } else {
            Some(user_path)
        };
    }
    let mut save_path = editor.launcher.info.save_path.clone().unwrap_or_default();
    if widgets::input(ui, &mut save_path, "Cloud save folder").changed() {
        editor.launcher.info.save_path = if save_path.is_empty() {
            None
        } else {
            Some(save_path)
        };
    }
    ui.horizontal(|ui| {
        if widgets::secondary(ui, "Read cloud save path").clicked() {
            if let Some(id) = editor.launcher.info.id.clone() {
                pending.push(Task::LegendaryInfo(id));
            }
        }
        if let Some((app, info)) = info_cache {
            if Some(app) == editor.launcher.info.id.as_ref() {
                let account =
                    mooncellarhub_core::legendary::account_id(&mooncellarhub_core::paths::HubPaths::detect())
                        .unwrap_or_default();
                if let Some(suggested) = mooncellarhub_core::legendary::save_path(
                    info,
                    editor.launcher.info.prefix.as_deref().unwrap_or_default(),
                    editor
                        .launcher
                        .info
                        .user_path
                        .as_deref()
                        .unwrap_or_default(),
                    &account,
                ) {
                    if widgets::secondary(ui, "Use detected path").clicked() {
                        editor.launcher.info.save_path = Some(suggested);
                    }
                }
            }
        }
        if widgets::danger(ui, "Sign out of Epic").clicked() {
            *dialog = Some(Dialog {
                title: "Sign out of Epic".to_string(),
                description: "legendary auth --delete removes the stored Epic session.".to_string(),
                fields: Vec::new(),
                check: None,
                confirm: "Sign out".to_string(),
                danger: true,
                action: DialogAction::Custom("legendary signout".to_string()),
            });
        }
    });
}

fn retroarch_fields(
    editor: &mut Editor,
    ui: &mut Ui,
    cores: &[mooncellarhub_core::detect::RetroCore],
    tools: &mooncellarhub_core::detect::Tools,
) {
    widgets::section(ui, "RetroArch");
    let mut executable = editor.launcher.info.executable.clone().unwrap_or_default();
    if widgets::input(ui, &mut executable, "/usr/bin/retroarch").changed() {
        editor.launcher.info.executable = if executable.is_empty() {
            None
        } else {
            Some(executable)
        };
    }
    if !tools.retroarch && !tools.flatpak {
        ui.label(
            RichText::new("RetroArch was not found on this system.")
                .size(12.0)
                .color(ATTENTION),
        );
    }
    let current_core = editor
        .launcher
        .info
        .core
        .as_deref()
        .and_then(|path| {
            cores
                .iter()
                .find(|core| core.path == path)
                .map(|core| core.name.clone())
        })
        .or_else(|| editor.launcher.info.core.clone())
        .unwrap_or_else(|| "Choose a core".to_string());
    egui::ComboBox::from_id_salt("retroarch-core")
        .width(ui.available_width() * 0.6)
        .selected_text(current_core)
        .show_ui(ui, |ui| {
            if cores.is_empty() {
                ui.label(
                    RichText::new("No cores detected")
                        .size(12.0)
                        .color(TEXT_MUTED),
                );
            }
            for core in cores {
                if ui
                    .selectable_label(
                        editor.launcher.info.core.as_deref() == Some(core.path.as_str()),
                        &core.name,
                    )
                    .clicked()
                {
                    editor.launcher.info.core = Some(core.path.clone());
                }
            }
        });
    let mut rom = editor.launcher.info.rom.clone().unwrap_or_default();
    if widgets::input(ui, &mut rom, "/path/to/game.iso").changed() {
        editor.launcher.info.rom = if rom.is_empty() { None } else { Some(rom) };
    }
    if editor.launcher.name.trim().is_empty() {
        if let Some(rom) = editor.launcher.info.rom.clone() {
            editor.launcher.name = std::path::Path::new(&rom)
                .file_stem()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
        }
    }
}

fn settings_card(editor: &mut Editor, ui: &mut Ui, gpu: &str) {
    let ctx_like = (
        editor.launcher.info.kind.clone(),
        editor.launcher.info.runner_type.clone(),
        gpu.to_string(),
    );
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::section(ui, "Launch settings");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut show = editor.show_unavailable;
                if widgets::toggle(ui, &mut show).changed() {
                    editor.show_unavailable = show;
                }
                ui.label(
                    RichText::new("show unavailable")
                        .size(11.5)
                        .color(TEXT_MUTED),
                );
                let enabled = settings::count_enabled(&editor.groups);
                widgets::pill(ui, &format!("{} on", enabled), POSITIVE);
            });
        });
        let runner_type = ctx_like.1.clone().unwrap_or_default();
        let ctx = settings::AvailabilityCtx {
            launcher_type: Some(ctx_like.0.as_str()),
            runner_type: Some(runner_type.as_str()),
            runtime: editor.launcher.info.runtime.as_deref(),
            runner: editor.launcher.info.runner.as_deref(),
            gpu: &ctx_like.2,
        };
        let launcher_name = editor.launcher.name.clone();
        let kind = editor.launcher.info.kind.clone();
        let mut enabled_any = false;
        for group in editor.groups.iter_mut() {
            let mut has_visible = false;
            for def in group.settings.iter() {
                if settings::available(def, &ctx) || editor.show_unavailable {
                    has_visible = true;
                    break;
                }
            }
            if !has_visible {
                continue;
            }
            ui.add_space(8.0);
            ui.label(
                RichText::new(&group.name)
                    .size(13.0)
                    .color(TEXT_SECONDARY)
                    .strong(),
            );
            for def in group.settings.iter_mut() {
                let available = settings::available(def, &ctx);
                if !available && !editor.show_unavailable {
                    continue;
                }
                enabled_any = true;
                let enabled = def.value.as_deref().is_some_and(|value| !value.is_empty());
                let input_key = def.name.clone();
                let mut on = enabled;
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if widgets::toggle(ui, &mut on).changed() {
                        let input = editor.inputs.get(&input_key).cloned().unwrap_or_default();
                        let value = settings::toggle(def, enabled, &input, &launcher_name);
                        def.value = if value.is_empty() { None } else { Some(value) };
                    }
                    ui.vertical(|ui| {
                        let mut label = RichText::new(&def.name).size(13.5).color(TEXT);
                        if !available {
                            label = label.color(TEXT_MUTED);
                        }
                        ui.label(label);
                        widgets::markup(ui, &def.text, 11.5);
                        if let Some(extra) = &def.additional_text {
                            widgets::markup(ui, extra, 11.5);
                        }
                        if !available {
                            let reasons = settings::unavailable_reasons(def, &ctx);
                            ui.label(
                                RichText::new(reasons.join("  ·  "))
                                    .size(11.0)
                                    .color(ATTENTION),
                            );
                        }
                    });
                });
                if available && settings::is_input_based(def) {
                    let mut input = editor
                        .inputs
                        .get(&input_key)
                        .cloned()
                        .unwrap_or_else(|| settings::default_input(def));
                    let hint = def
                        .default_value
                        .clone()
                        .unwrap_or_else(|| "value".to_string());
                    ui.horizontal(|ui| {
                        ui.add_space(46.0);
                        if widgets::input(ui, &mut input, &hint).changed() {
                            editor.inputs.insert(input_key.clone(), input.clone());
                            if enabled {
                                let value = settings::toggle(def, false, &input, &launcher_name);
                                def.value = if value.is_empty() { None } else { Some(value) };
                            }
                        }
                    });
                }
                if let Some(value) = &def.value {
                    if !value.is_empty() {
                        ui.horizontal(|ui| {
                            ui.add_space(46.0);
                            ui.label(
                                RichText::new(format!("= {}", value))
                                    .size(11.0)
                                    .color(ACCENT_SOFT)
                                    .monospace(),
                            );
                        });
                    }
                }
            }
        }
        if !enabled_any {
            widgets::markup(ui, "No settings apply to this launcher type.", 12.0);
        }
        let _ = kind;
    });
}

fn path_picker(
    ui: &mut Ui,
    id: &str,
    label: &str,
    value: &mut Option<String>,
    items: &[NamedPath],
    hint: &str,
) {
    ui.label(RichText::new(label).size(12.5).color(TEXT_MUTED));
    ui.horizontal(|ui| {
        let current = value.clone().unwrap_or_default();
        let selected = items
            .iter()
            .find(|item| item.path == current)
            .map(|item| item.name.clone())
            .unwrap_or_else(|| {
                if current.is_empty() {
                    "Choose…".to_string()
                } else {
                    current.clone()
                }
            });
        egui::ComboBox::from_id_salt(id)
            .width(220.0)
            .selected_text(selected)
            .show_ui(ui, |ui| {
                for item in items {
                    if ui
                        .selectable_label(item.path == current, &item.name)
                        .clicked()
                    {
                        *value = Some(item.path.clone());
                    }
                }
                if items.is_empty() {
                    ui.label(RichText::new("List is empty").size(12.0).color(TEXT_MUTED));
                }
            });
        let mut text = value.clone().unwrap_or_default();
        if widgets::input(ui, &mut text, hint).changed() {
            *value = if text.trim().is_empty() {
                None
            } else {
                Some(text)
            };
        }
    });
}

fn scan_folder(folder: &str, wine_like: bool) -> Vec<String> {
    let mut hits = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder) else {
        return hits;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if wine_like {
            let is_exe = path
                .extension()
                .map(|ext| ext.eq_ignore_ascii_case("exe"))
                .unwrap_or(false);
            if is_exe {
                hits.push(path.to_string_lossy().into_owned());
            }
        } else {
            use std::os::unix::fs::PermissionsExt;
            let executable = path
                .metadata()
                .map(|meta| meta.permissions().mode() & 0o111 != 0)
                .unwrap_or(false);
            if executable {
                hits.push(path.to_string_lossy().into_owned());
            }
        }
    }
    hits.sort();
    hits.truncate(40);
    hits
}

pub fn placeholder_launcher(kind: &str) -> Launcher {
    Launcher {
        name: String::new(),
        info: LauncherInfo::new(kind),
        settings: Vec::new(),
    }
}
