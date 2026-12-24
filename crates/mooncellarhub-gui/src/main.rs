#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use mooncellarhub_gui::App;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 780.0])
            .with_min_inner_size([920.0, 620.0])
            .with_title("MoonCellarHub")
            .with_app_id("mooncellarhub"),
        ..Default::default()
    };
    eframe::run_native(
        "MoonCellarHub",
        options,
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}
