//! Sección "Cabecera y pie".

use super::widgets::align_combo;
use crate::settings::{Alignment, PageFormat};
use eframe::egui::Ui;

pub(super) fn header_section(ui: &mut Ui, f: &mut PageFormat) -> bool {
    let sides = [Alignment::Left, Alignment::Center, Alignment::Right];
    let mut changed = false;
    ui.label("Cabecera");
    changed |= ui.text_edit_singleline(&mut f.header).changed();
    changed |= align_combo(ui, "header_align", &mut f.header_align, &sides);
    ui.label("Subtítulo / descripción");
    changed |= ui.text_edit_singleline(&mut f.subtitle).changed();
    changed |= align_combo(ui, "subtitle_align", &mut f.subtitle_align, &sides);
    ui.label("Pie de página");
    changed |= ui.text_edit_singleline(&mut f.footer).changed();
    changed |= align_combo(ui, "footer_align", &mut f.footer_align, &sides);
    changed |= ui
        .checkbox(&mut f.header_on_first, "Mostrar en la primera página")
        .changed();
    ui.small("Comodines: {pagina} {total} {titulo}");
    changed
}
