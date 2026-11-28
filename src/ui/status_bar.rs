use crate::{
    document::Document,
    settings::{SplitLayout, ViewSettings},
    theme::color,
};
use eframe::egui::{self, Context, Frame, Slider};

pub fn show(ctx: &Context, doc: &Document, view: &mut ViewSettings, pages: usize) {
    let lang = view.language;
    let tr = lang.tr();
    let hovered_pane = ctx
        .data(|d| d.get_temp::<Option<usize>>(egui::Id::new("hovered_pane")))
        .flatten();
    let target_pane = hovered_pane.unwrap_or(view.focused_pane).min(3);
    let mut pane_zoom_val = view.pane_zoom[target_pane];

    egui::TopBottomPanel::bottom("status")
        .frame(Frame::new().fill(color(view.theme.panel)).inner_margin(6.0))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let s = doc.stats();
                ui.label(format!(
                    "{} {}   {} {}   {}: {}   {} {pages}",
                    tr.stats_chars,
                    s.chars,
                    tr.stats_words,
                    s.words,
                    tr.menu_paragraph,
                    s.paragraphs,
                    tr.stats_pages
                ));
                ui.separator();
                ui.label(doc.status.as_str());
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let zoom_resp = ui.add(
                        Slider::new(&mut pane_zoom_val, 0.5..=3.0)
                            .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
                            .custom_parser(|s| {
                                s.trim_end_matches([' ', '%'])
                                    .parse::<f64>()
                                    .ok()
                                    .map(|v| v / 100.0)
                            }),
                    );
                    if zoom_resp.changed() {
                        view.set_pane_zoom(target_pane, pane_zoom_val);
                    }
                    ui.label("Zoom");
                    ui.separator();
                    egui::ComboBox::from_id_salt("split_layout")
                        .selected_text(view.split.name(lang))
                        .width(170.0)
                        .show_ui(ui, |ui| {
                            for layout in SplitLayout::ALL {
                                ui.selectable_value(&mut view.split, layout, layout.name(lang));
                            }
                        });
                    ui.label("Distribución");
                });
            });
        });
}