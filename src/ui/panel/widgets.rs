//! Controles compartidos por las secciones del panel.

use crate::{i18n::Language, settings::Alignment};
use eframe::egui::{ComboBox, DragValue, Ui};

pub(super) fn mm(ui: &mut Ui, label: &str, value: &mut f32) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(DragValue::new(value).speed(0.5).suffix(" mm"))
            .changed()
    })
    .inner
}

pub(super) fn align_combo(
    ui: &mut Ui,
    id: &str,
    value: &mut Alignment,
    options: &[Alignment],
    lang: Language,
) -> bool {
    let before = *value;
    ComboBox::from_id_salt(id)
        .selected_text(value.name(lang))
        .show_ui(ui, |ui| {
            for &a in options {
                ui.selectable_value(value, a, a.name(lang));
            }
        });
    before != *value
}