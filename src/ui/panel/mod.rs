//! Panel derecho de formato. Cada sección está en su propio archivo.

mod header;
mod page;
mod stats;
mod text;
mod widgets;

use crate::{document::Document, settings::ViewSettings, theme::color};
use eframe::egui::{self, Context, Frame};
use header::header_section;
use page::page_section;
use stats::stats_section;
use text::text_section;

pub fn show(ctx: &Context, doc: &mut Document, view: &ViewSettings, pages: usize) {
    let bg = color(view.theme.panel);
    egui::SidePanel::right("format")
        .default_width(270.0)
        .frame(Frame::new().fill(bg).inner_margin(10.0))
        .show(ctx, |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, bg);

            egui::ScrollArea::vertical().show(ui, |ui| {
                let f = &mut doc.format;
                let mut changed = false;
                ui.collapsing("Hoja", |ui| changed |= page_section(ui, f));
                egui::CollapsingHeader::new("Texto")
                    .default_open(true)
                    .show(ui, |ui| changed |= text_section(ui, f, &view.font_names));
                ui.collapsing("Cabecera y pie", |ui| changed |= header_section(ui, f));
                if changed {
                    f.sanitize();
                    doc.dirty = true;
                }

                ui.separator();
                egui::CollapsingHeader::new("Estadísticas")
                    .default_open(true)
                    .show(ui, |ui| stats_section(ui, doc, pages));
            });
        });
}
