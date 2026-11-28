//! Sección "Texto": fuente y espaciado.

use super::widgets::align_combo;
use crate::settings::{Alignment, PageFormat};
use eframe::egui::{ComboBox, Slider, Ui};

pub(super) fn text_section(ui: &mut Ui, f: &mut PageFormat, fonts: &[String]) -> bool {
    let mut changed = false;
    let before = f.font.clone();
    ComboBox::from_id_salt("font")
        .selected_text(f.font.as_deref().unwrap_or("Predeterminada"))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut f.font, None, "Predeterminada");
            for name in fonts {
                ui.selectable_value(&mut f.font, Some(name.clone()), name.as_str());
            }
        });
    changed |= before != f.font;
    changed |= ui
        .add(Slider::new(&mut f.font_size, 8.0..=72.0).text("Tamaño"))
        .changed();
    changed |= ui
        .add(Slider::new(&mut f.line_spacing, 1.0..=3.0).text("Interlineado"))
        .changed();
    changed |= ui
        .add(Slider::new(&mut f.letter_spacing, 0.0..=8.0).text("Entre letras"))
        .changed();
    changed |= ui
        .add(Slider::new(&mut f.paragraph_indent, 0.0..=25.0).text("Sangría (mm)"))
        .changed();
    ui.horizontal(|ui| {
        ui.label("Alineación general");
        changed |= align_combo(ui, "align", &mut f.alignment, &Alignment::ALL);
    });
    changed
}
