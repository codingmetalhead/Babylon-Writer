//! Sección "Estadísticas".

use crate::{document::Document, i18n::Language};
use eframe::egui::{self, Ui};

pub(super) fn stats_section(ui: &mut Ui, doc: &Document, pages: usize, lang: Language) {
    let tr = lang.tr();
    let words = doc.text.split_whitespace().count();
    let chars_all = doc.text.chars().count();
    let chars_no_spaces = doc.text.chars().filter(|c| !c.is_whitespace()).count();

    egui::Grid::new("stats_grid")
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            ui.label(tr.stats_pages);
            ui.label(pages.to_string());
            ui.end_row();

            ui.label(tr.stats_words);
            ui.label(words.to_string());
            ui.end_row();

            ui.label(tr.stats_chars);
            ui.label(chars_all.to_string());
            ui.end_row();

            ui.label(tr.stats_no_spaces);
            ui.label(chars_no_spaces.to_string());
            ui.end_row();
        });
}