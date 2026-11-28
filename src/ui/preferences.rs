//! Ventana de preferencias: colores de la interfaz.

use crate::{settings::ViewSettings, theme::Palette};
use eframe::egui::{self, Context, Window};

pub fn show(ctx: &Context, view: &mut ViewSettings) {
    if !view.show_preferences {
        return;
    }
    let mut open = true;
    let before = view.theme;
    let theme = &mut view.theme;

    Window::new("Preferencias")
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label("Temas");
            ui.horizontal(|ui| {
                for (name, preset) in Palette::PRESETS {
                    if ui.selectable_label(*theme == preset, name).clicked() {
                        *theme = preset;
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
                        ("Fondo", &mut theme.background),
                        ("Paneles y barras", &mut theme.panel),
                        ("Barra de pestañas", &mut theme.tab_bar),
                        ("Fondo del editor", &mut theme.editor),
                        ("Ventanas", &mut theme.card),
                        ("Elemento activo", &mut theme.active),
                        ("Bordes y líneas", &mut theme.border),
                        ("Acento", &mut theme.accent),
                        ("Texto", &mut theme.text),
                        ("Texto secundario", &mut theme.muted),
                    ] {
                        ui.label(name);
                        ui.color_edit_button_srgb(value);
                        ui.end_row();
                    }
                });
        });

    if view.theme != before {
        view.theme.apply(ctx);
        view.theme_dirty = true;
    }
    // Se guarda al soltar el ratón o al cerrar, no en cada paso del selector.
    if view.theme_dirty && (!open || !ctx.input(|i| i.pointer.any_down())) {
        if let Err(e) = view.theme.save() {
            eprintln!("No se pudieron guardar las preferencias: {e}");
        }
        view.theme_dirty = false;
    }
    view.show_preferences = open;
}
