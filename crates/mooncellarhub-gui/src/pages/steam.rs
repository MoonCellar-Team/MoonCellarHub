//! Steam launch options builder.

use crate::app::{App, Task};
use crate::theme::*;
use crate::widgets;
use egui::{RichText, Ui};
use mooncellarhub_core::command;
use mooncellarhub_core::settings;

pub fn show(app: &mut App, ui: &mut Ui) {
    widgets::title(ui, "Steam");
    widgets::subtitle(
        ui,
        "Build a launch-options string (%command%) with the same option catalog.",
    );
    ui.add_space(12.0);

    widgets::page(ui, |ui| {
        widgets::card(ui, |ui| {
            ui.horizontal(|ui| {
                widgets::section(ui, "Detected library");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    widgets::pill(
                        ui,
                        &format!("{} wine", app.system.steam.wine.len()),
                        ACCENT_SOFT,
                    );
                    widgets::pill(
                        ui,
                        &format!("{} native", app.system.steam.native.len()),
                        POSITIVE,
                    );
                    widgets::pill(
                        ui,
                        &format!("{} proton", app.system.steam.proton_builds.len()),
                        ATTENTION,
                    );
                });
            });
            if app.system.steam.wine.is_empty() && app.system.steam.native.is_empty() {
                ui.label(
                    RichText::new("No Steam library was found.")
                        .size(12.0)
                        .color(TEXT_MUTED),
                );
                return;
            }
            let mut entries: Vec<(String, Option<String>)> = Vec::new();
            for game in &app.system.steam.wine {
                entries.push((format!("{}  (wine)", game.name), Some(game.prefix.clone())));
            }
            for game in &app.system.steam.native {
                entries.push((format!("{}  (native)", game.name), None));
            }
            let selected = app
                .steam
                .selected
                .clone()
                .unwrap_or_else(|| "Choose a game".to_string());
            egui::ComboBox::from_id_salt("steam-game")
                .width(ui.available_width() * 0.7)
                .selected_text(selected)
                .show_ui(ui, |ui| {
                    for (name, _) in &entries {
                        if ui
                            .selectable_label(app.steam.selected.as_deref() == Some(name), name)
                            .clicked()
                        {
                            app.steam.selected = Some(name.clone());
                        }
                    }
                });
            if let Some(prefix) = app
                .steam
                .selected
                .as_ref()
                .and_then(|selected| entries.iter().find(|(name, _)| name == selected))
                .and_then(|(_, prefix)| prefix.clone())
            {
                widgets::kv(ui, "Prefix", &prefix);
            }
        });

        ui.add_space(10.0);
        settings_card(app, ui);

        ui.add_space(10.0);
        widgets::card(ui, |ui| {
            widgets::section(ui, "Launch options");
            let launcher = mooncellarhub_core::model::Launcher {
                name: "Steam Game".to_string(),
                info: mooncellarhub_core::model::LauncherInfo::new("steam"),
                settings: settings::collect(&app.steam.groups),
            };
            let text = command::build(&launcher, &app.paths);
            let mut display = text.clone();
            ui.add(
                egui::TextEdit::multiline(&mut display)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY)
                    .font(egui::TextStyle::Monospace)
                    .interactive(false),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if widgets::primary(ui, "Copy to clipboard").clicked() {
                    ui.ctx().copy_text(text.clone());
                    app.flash_success("launch options copied");
                }
                if widgets::secondary(ui, "Install Luxtorpeda").clicked() {
                    app.execute(Task::InstallLatest("Luxtorpeda".to_string()));
                }
                ui.label(
                    RichText::new("Paste it into Properties > Launch Options.")
                        .size(11.0)
                        .color(TEXT_MUTED),
                );
            });
        });
    });
}

fn settings_card(app: &mut App, ui: &mut Ui) {
    widgets::card(ui, |ui| {
        ui.horizontal(|ui| {
            widgets::section(ui, "Options");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let enabled = settings::count_enabled(&app.steam.groups);
                widgets::pill(
                    ui,
                    &format!("{} on", enabled),
                    if enabled > 0 { POSITIVE } else { TEXT_MUTED },
                );
            });
        });
        let ctx = settings::AvailabilityCtx {
            launcher_type: Some("steam"),
            runner_type: None,
            gpu: &app.system.gpu,
        };
        let mut enabled_any = false;
        for group in app.steam.groups.iter_mut() {
            ui.add_space(6.0);
            ui.label(
                RichText::new(&group.name)
                    .size(13.0)
                    .color(TEXT_SECONDARY)
                    .strong(),
            );
            for def in group.settings.iter_mut() {
                if !settings::available(def, &ctx) {
                    continue;
                }
                enabled_any = true;
                let enabled = def.value.as_deref().is_some_and(|value| !value.is_empty());
                let key = def.name.clone();
                let mut on = enabled;
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if widgets::toggle(ui, &mut on).changed() {
                        let input = app.steam.inputs.get(&key).cloned().unwrap_or_default();
                        let value = settings::toggle(def, enabled, &input, "Steam_Game");
                        def.value = if value.is_empty() { None } else { Some(value) };
                    }
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&def.name).size(13.0).color(TEXT));
                        widgets::markup(ui, &def.text, 11.0);
                    });
                });
                if settings::is_input_based(def) {
                    let mut input = app
                        .steam
                        .inputs
                        .get(&key)
                        .cloned()
                        .unwrap_or_else(|| settings::default_input(def));
                    ui.horizontal(|ui| {
                        ui.add_space(46.0);
                        if widgets::input(ui, &mut input, "value").changed() {
                            app.steam.inputs.insert(key.clone(), input.clone());
                            if enabled {
                                let value = settings::toggle(def, false, &input, "Steam_Game");
                                def.value = if value.is_empty() { None } else { Some(value) };
                            }
                        }
                    });
                }
            }
        }
        if !enabled_any {
            widgets::markup(ui, "No options apply here.", 12.0);
        }
    });
}
