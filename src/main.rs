#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod document;
mod fonts;
mod novel_format;
mod settings;
mod ui;

use eframe::egui;

fn main() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Editor de Novelas Ligeras")
            .with_inner_size([1100.0, 760.0])
            .with_min_inner_size([640.0, 420.0])
            .with_transparent(true),
        ..Default::default()
    };

    eframe::run_native(
        "Editor de Novelas Ligeras",
        options,
        Box::new(|cc| Ok(Box::new(app::NovelEditor::new(cc)))),
    )
}
