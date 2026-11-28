#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
mod document;
mod fonts;
mod novel_format;
mod settings;
mod theme;
mod ui;
mod update;
mod i18n;

use eframe::egui;

pub const SPLASH_SIZE: [f32; 2] = [520.0, 320.0];
pub const NORMAL_SIZE: [f32; 2] = [1100.0, 760.0];

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("Editor de Novelas Ligeras")
        .with_inner_size(SPLASH_SIZE)
        .with_min_inner_size([640.0, 420.0])
        .with_transparent(true)
        .with_decorations(false);
    if let Some(icon) = assets::window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "Editor de Novelas Ligeras",
        options,
        Box::new(|cc| Ok(Box::new(app::NovelEditor::new(cc)))),
    )
}