use crate::{document::Document, settings::ViewSettings, theme::color};
use eframe::egui::{self, Context, Frame, Slider};

pub fn show(ctx: &Context, doc: &Document, view: &mut ViewSettings, pages: usize) {
    egui::TopBottomPanel::bottom("status")
        .frame(Frame::new().fill(color(view.theme.panel)).inner_margin(6.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let s = doc.stats();
                ui.label(format!(
                    "Caracteres: {}   Palabras: {}   Párrafos: {}   Páginas: {pages}",
                    s.chars, s.words, s.paragraphs
                ));
                ui.separator();
                ui.label(doc.status.as_str());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add(
                        Slider::new(&mut view.zoom, 0.5..=3.0)
                            .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
                            .custom_parser(|s| {
                                s.trim_end_matches([' ', '%'])
                                    .parse::<f64>()
                                    .ok()
                                    .map(|v| v / 100.0)
                            }),
                    );
                    ui.label("Zoom");
                });
            });
        });
}
