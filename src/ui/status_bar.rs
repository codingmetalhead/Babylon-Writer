use crate::{
    document::Document,
    settings::{SplitLayout, ViewSettings},
};
use eframe::egui::{self, Context, Frame, Slider};

/// Cuánto tiempo se muestra un mensaje de estado antes de vaciarse.
const STATUS_TTL: f64 = 6.0;

/// Estado del resumen en segundo plano del asistente (vacío si no hay trabajo o sin la feature).
#[cfg(all(feature = "ai-assistant", not(target_arch = "wasm32")))]
fn ai_status() -> Option<String> {
    crate::ai::status_text()
}

#[cfg(not(all(feature = "ai-assistant", not(target_arch = "wasm32"))))]
fn ai_status() -> Option<String> {
    None
}

pub fn show(ctx: &Context, doc: &mut Document, view: &mut ViewSettings, pages: usize) {
    // El estado es efímero: si no cambia, se borra solo pasado un rato.
    let now = ctx.input(|i| i.time);
    let status_id = egui::Id::new("status_bar_message_since");
    let mut status_changed = false;
    if let Some((last, since)) = ctx.data(|d| d.get_temp::<(String, f64)>(status_id)) {
        if last != doc.status {
            status_changed = true;
        } else if !doc.status.is_empty() && now - since > STATUS_TTL {
            doc.status.clear();
            status_changed = true;
        }
    } else {
        status_changed = true;
    }
    if status_changed {
        ctx.data_mut(|d| d.insert_temp(status_id, (doc.status.clone(), now)));
    }

    let lang = view.language;
    let tr = lang.tr();
    let hovered_pane = ctx
        .data(|d| d.get_temp::<Option<usize>>(egui::Id::new("hovered_pane")))
        .flatten();
    let target_pane = hovered_pane.unwrap_or(view.focused_pane).min(3);
    let mut pane_zoom_val = view.pane_zoom[target_pane];

    let status_bg = crate::theme::color_a(view.theme.panel, view.chrome_alpha());
    egui::TopBottomPanel::bottom("status")
        .frame(Frame::new().fill(status_bg).inner_margin(6.0))
        .show(ctx, |ui| {
            egui::ScrollArea::horizontal()
                .id_salt("status_bar_scroll")
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let s = doc.stats();
                        let compact_stats = ui.available_width() < 780.0;
                        if compact_stats {
                            ui.label(format!(
                                "C: {}  W: {}  P: {}  Pg: {pages}",
                                s.chars, s.words, s.paragraphs
                            ));
                        } else {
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
                        }

                        if !doc.status.is_empty() && ui.available_width() > 540.0 {
                            ui.separator();
                            ui.label(doc.status.as_str());
                        }
                        if let Some(t) = ai_status() {
                            if ui.available_width() > 540.0 {
                                ui.separator();
                                ui.label(t);
                            }
                        }
                        if view.show_fps {
                            let (fps, layout_ms) = ctx
                                .data(|d| d.get_temp::<(f32, f32)>(egui::Id::new("perf_stats")))
                                .unwrap_or((0.0, 0.0));
                            ui.separator();
                            if layout_ms > 0.05 {
                                ui.label(format!("FPS {fps:.0}  layout {layout_ms:.1} ms"));
                            } else {
                                ui.label(format!("FPS {fps:.0}"));
                            }
                        }

                        let combo_w = if ui.available_width() < 640.0 {
                            125.0
                        } else {
                            170.0
                        };
                        let slider_w = if ui.available_width() < 580.0 {
                            70.0
                        } else if ui.available_width() < 740.0 {
                            100.0
                        } else {
                            130.0
                        };

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.spacing_mut().slider_width = slider_w;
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
                                .width(combo_w)
                                .show_ui(ui, |ui| {
                                    for layout in SplitLayout::ALL {
                                        ui.selectable_value(
                                            &mut view.split,
                                            layout,
                                            layout.name(lang),
                                        );
                                    }
                                });
                            ui.label("Distribución");
                        });
                    });
                });
        });
}