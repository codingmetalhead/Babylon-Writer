//! Ventana de preferencias: colores de la interfaz y actualizaciones.

use crate::{settings::ViewSettings, theme::Palette};
use eframe::egui::{self, Context, Window};

pub fn show(ctx: &Context, view: &mut ViewSettings) {
    if !view.show_preferences {
        return;
    }
    let mut open = true;
    let before = view.theme;
    let before_updates = view.check_updates;

    Window::new("Preferencias")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label("Temas");
            ui.horizontal(|ui| {
                for (name, preset) in Palette::PRESETS {
                    if ui.selectable_label(view.theme == preset, name).clicked() {
                        view.theme = preset;
                    }
                }
            });
            ui.separator();
            ui.label("Colores personalizados");
            egui::Grid::new("preferences_colors")
                .num_columns(2)
                .spacing([24.0, 6.0])
                .show(ui, |ui| {
                    for (name, value) in [
                        ("Fondo", &mut view.theme.background),
                        ("Paneles y barras", &mut view.theme.panel),
                        ("Barra de pestañas", &mut view.theme.tab_bar),
                        ("Fondo del editor", &mut view.theme.editor),
                        ("Ventanas", &mut view.theme.card),
                        ("Elemento activo", &mut view.theme.active),
                        ("Bordes y líneas", &mut view.theme.border),
                        ("Acento", &mut view.theme.accent),
                        ("Texto", &mut view.theme.text),
                        ("Texto secundario", &mut view.theme.muted),
                    ] {
                        ui.label(name);
                        ui.color_edit_button_srgb(value);
                        ui.end_row();
                    }
                });
            ui.separator();
            ui.label("Actualizaciones");
            ui.checkbox(
                &mut view.check_updates,
                "Avisarme si hay una nueva versión",
            );
        });

    if view.theme != before {
        view.theme.apply(ctx);
        view.theme_dirty = true;
    }
    if view.check_updates != before_updates {
        view.theme_dirty = true;
    }
    // Se guarda al soltar el ratón o al cerrar, no en cada paso del selector.
    if view.theme_dirty && (!open || !ctx.input(|i| i.pointer.any_down())) {
        if let Err(e) = view.save_preferences() {
            eprintln!("No se pudieron guardar las preferencias: {e}");
        }
        view.theme_dirty = false;
    }
    view.show_preferences = open;
}
