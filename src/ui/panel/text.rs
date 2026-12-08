//! Sección "Texto": fuente y espaciado.

use super::widgets::align_combo;
use crate::{
    i18n::Language,
    settings::{Alignment, PageFormat},
};
use eframe::egui::{ComboBox, Slider, Ui};

pub(super) fn text_section(
    ui: &mut Ui,
    f: &mut PageFormat,
    fonts: &[String],
    lang: Language,
) -> bool {
    let tr = lang.tr();
    let mut changed = false;
    let before = f.font.clone();
    ComboBox::from_id_salt("font")
        .selected_text(f.font.as_deref().unwrap_or(tr.font_default))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut f.font, None, tr.font_default);
            for name in fonts {
                ui.selectable_value(&mut f.font, Some(name.clone()), name.as_str());
            }
        });
    changed |= before != f.font;
    changed |= ui
        .add(Slider::new(&mut f.font_size, 8.0..=72.0).text(tr.text_size))
        .changed();
    changed |= ui
        .add(
            Slider::new(&mut f.line_spacing, 0.9..=4.0)
                .fixed_decimals(2)
                .text(tr.text_line_spacing),
        )
        .changed();
    changed |= ui
        .add(Slider::new(&mut f.letter_spacing, 0.0..=8.0).text(tr.text_letter_spacing))
        .changed();
    changed |= ui
        .add(Slider::new(&mut f.paragraph_indent, 0.0..=25.0).text(tr.text_indent))
        .changed();
    // La letra capital pertenece al formato de este archivo.
    changed |= ui.checkbox(&mut f.drop_cap, tr.menu_drop_cap).changed();
    ui.horizontal(|ui| {
        ui.label(tr.text_alignment);
        changed |= align_combo(ui, "align", &mut f.alignment, &Alignment::ALL, lang);
    });
    changed
}