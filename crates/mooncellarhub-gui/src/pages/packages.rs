//! Package manager: Git builds and GitHub releases (DXVK, VKD3D, GE-Proton…).

use crate::app::{App, Task};
use crate::theme::*;
use crate::widgets;
use egui::{RichText, Ui};

pub fn show(app: &mut App, ui: &mut Ui) {
    widgets::title(ui, "Packages");
    widgets::subtitle(
        ui,
        "Build compatibility tools from source or install published GitHub releases.",
    );
    ui.add_space(12.0);

    widgets::page(ui, |ui| {
        widgets::card(ui, |ui| {
            widgets::section(ui, "Git packages");
            if app.packages.git.is_empty() {
                widgets::empty_state(ui, "No git packages", "packages.json is empty.");
            }
            for (name, package) in app.packages.git.clone() {
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&name).size(14.0).color(TEXT).strong());
                        ui.label(RichText::new(&package.url).size(11.0).color(TEXT_MUTED));
                        if let Some(build) = &package.build_command {
                            ui.label(
                                RichText::new(build)
                                    .size(11.0)
                                    .color(TEXT_SECONDARY)
                                    .monospace(),
                            );
                        }
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::secondary(ui, "Install / rebuild").clicked() {
                            app.execute(Task::InstallGit(name.clone()));
                        }
                    });
                });
                ui.separator();
            }
        });

        ui.add_space(10.0);
        widgets::card(ui, |ui| {
            widgets::section(ui, "Release packages");
            for (name, package) in app.packages.release.clone() {
                let assets = app.releases.get(&name).cloned().unwrap_or_default();
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&name).size(14.0).color(TEXT).strong());
                        ui.label(
                            RichText::new(format!(
                                "{}/{} · .{}",
                                package.author, package.git_name, package.extension
                            ))
                            .size(11.0)
                            .color(TEXT_MUTED),
                        );
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if widgets::secondary(ui, "Install latest").clicked() {
                            app.execute(Task::InstallLatest(name.clone()));
                        }
                        if widgets::secondary(ui, "List releases").clicked() {
                            app.execute(Task::FetchReleases(name.clone()));
                        }
                        if !assets.is_empty() {
                            ui.menu_button(
                                RichText::new(format!("{} releases", assets.len()))
                                    .size(13.0)
                                    .color(TEXT_SECONDARY),
                                |ui| {
                                    for asset in assets.iter().take(12) {
                                        if ui
                                            .button(&asset.name)
                                            .on_hover_text(&asset.url)
                                            .clicked()
                                        {
                                            app.execute(Task::InstallRelease {
                                                name: name.clone(),
                                                asset: asset.clone(),
                                            });
                                            ui.close();
                                        }
                                    }
                                },
                            );
                        }
                    });
                });
                ui.separator();
            }
        });

        ui.add_space(10.0);
        widgets::card(ui, |ui| {
            widgets::section(ui, "Maintenance");
            ui.label(
                RichText::new(
                    "Update settings.json and packages.json from the upstream MoonCellarHub repository.",
                )
                .size(12.0)
                .color(TEXT_SECONDARY),
            );
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if widgets::secondary(ui, "Update settings and packages").clicked() {
                    app.execute(Task::UpdateSettings);
                }
                if widgets::ghost(ui, "Reveal Packages folder").clicked() {
                    app.open_launcher_file(&app.paths.packages());
                }
                if widgets::ghost(ui, "Reveal Releases folder").clicked() {
                    app.open_launcher_file(&app.paths.releases());
                }
            });
        });
    });
}
