//! Aviso de proyecto vacío y botón para salir del modo concentración.

use crate::{
    settings::ViewSettings,
    theme::{color, Palette},
};
use eframe::egui::{self, Align2, Context, Frame, Margin, Stroke, Window};

pub fn empty_project(ctx: &Context, theme: &Palette) {
    egui::CentralPanel::default()
        .frame(Frame::new().fill(color(theme.background)))
        .show(ctx, |ui| {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new(
                        "Proyecto en blanco — usa '+' en story, characters o worldbuilding",
                    )
                    .size(14.0)
                    .color(color(theme.muted)),
                );
            });
        });
}

pub fn exit_focus(ctx: &Context, view: &mut ViewSettings) {
    let theme = view.theme;
    Window::new("salir_concentracion")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::RIGHT_TOP, egui::vec2(-16.0, 16.0))
        .frame(
            Frame::new()
                .fill(color(theme.background))
                .stroke(Stroke::new(1.0_f32, color(theme.border)))
                .inner_margin(Margin::symmetric(10, 6)),
        )
        .show(ctx, |ui| {
            if ui.button("Salir de concentración (Esc)").clicked() {
                view.focus_mode = false;
            }
        });
}
