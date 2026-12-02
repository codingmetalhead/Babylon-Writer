//! Sección "Hoja": tamaño y márgenes.

use super::widgets::mm;
use crate::{
    i18n::Language,
    settings::{PageFormat, PAGE_PRESETS},
};
use eframe::egui::Ui;

pub(super) fn page_section(ui: &mut Ui, f: &mut PageFormat, lang: Language) -> bool {
    let tr = lang.tr();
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
    changed |= mm(ui, tr.page_width, &mut f.width);
    changed |= mm(ui, tr.page_height, &mut f.height);
    ui.separator();
    ui.label(tr.page_margins_hint);
    changed |= mm(ui, tr.margin_top, &mut f.margin_top);
    changed |= mm(ui, tr.margin_bottom, &mut f.margin_bottom);
    changed |= mm(ui, tr.margin_left, &mut f.margin_left);
    changed |= mm(ui, tr.margin_right, &mut f.margin_right);
    changed
}
