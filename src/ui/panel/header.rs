//! Sección "Cabecera y pie".

use super::widgets::align_combo;
use crate::{
    i18n::Language,
    settings::{Alignment, PageFormat},
};
use eframe::egui::Ui;

pub(super) fn header_section(ui: &mut Ui, f: &mut PageFormat, lang: Language) -> bool {
    let tr = lang.tr();
    let sides = [Alignment::Left, Alignment::Center, Alignment::Right];
    let mut changed = false;
    ui.label(tr.hf_header);
    changed |= ui.text_edit_singleline(&mut f.header).changed();
    changed |= align_combo(ui, "header_align", &mut f.header_align, &sides, lang);
    ui.label(tr.hf_subtitle);
    changed |= ui.text_edit_singleline(&mut f.subtitle).changed();
    changed |= align_combo(ui, "subtitle_align", &mut f.subtitle_align, &sides, lang);
    ui.label(tr.hf_footer);
    changed |= ui.text_edit_singleline(&mut f.footer).changed();
    changed |= align_combo(ui, "footer_align", &mut f.footer_align, &sides, lang);
    changed |= ui
        .checkbox(&mut f.header_on_first, tr.hf_first_page)
        .changed();
    ui.small(tr.hf_placeholders);
    changed
}