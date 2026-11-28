//! Sección "Hoja": tamaño y márgenes.

use super::widgets::mm;
use crate::settings::{PageFormat, PAGE_PRESETS};
use eframe::egui::Ui;

pub(super) fn page_section(ui: &mut Ui, f: &mut PageFormat) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for &(name, w, h) in PAGE_PRESETS {
            if ui
                .selectable_label(f.width == w && f.height == h, name)
                .clicked()
            {
                f.width = w;
                f.height = h;
                changed = true;
            }
        }
    });
    changed |= mm(ui, "Ancho", &mut f.width);
    changed |= mm(ui, "Alto", &mut f.height);
    ui.separator();
    ui.label("Márgenes (separación del texto al borde)");
    changed |= mm(ui, "Superior", &mut f.margin_top);
    changed |= mm(ui, "Inferior", &mut f.margin_bottom);
    changed |= mm(ui, "Izquierdo", &mut f.margin_left);
    changed |= mm(ui, "Derecho", &mut f.margin_right);
    changed
}
