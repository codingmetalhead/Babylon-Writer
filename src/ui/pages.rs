//! Rejilla con todas las páginas del documento, en orden de lectura:
//! de izquierda a derecha y de arriba abajo.

use super::layout::{self, PAGE_GAP};
use crate::{
    document::Document,
    i18n::Language,
    settings::{ViewMode, ViewSettings},
    theme::color,
};
use eframe::egui::{
    self, Color32, FontId, Frame, Margin, RichText, Sense, Stroke, StrokeKind, Vec2,
};

pub fn show(ctx: &egui::Context, doc: &mut Document, view: &mut ViewSettings) {
    let lang = view.language;
    let theme = view.theme;
    let bg = color(theme.editor);

    egui::CentralPanel::default()
        .frame(Frame::new().fill(bg).inner_margin(Margin::symmetric(20, 14)))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(match lang {
                        Language::Spanish => "Todas las páginas",
                        Language::English => "All pages",
                        Language::Portuguese => "Todas as páginas",
                    })
                    .size(15.0)
                    .strong()
                    .color(color(theme.text)),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(match lang {
                                    Language::Spanish => "Cerrar",
                                    Language::English => "Close",
                                    Language::Portuguese => "Fechar",
                                })
                                .size(11.5),
                            )
                            .fill(color(theme.card)),
                        )
                        .clicked()
                    {
                        view.view_mode = ViewMode::Workspace;
                    }
                });
            });
            ui.add_space(4.0);
            ui.separator();
            ui.add_space(8.0);

            pages_grid(ui, doc, view);
        });
}

fn pages_grid(ui: &mut egui::Ui, doc: &mut Document, view: &mut ViewSettings) {
    let theme = view.theme;
    let lang = view.language;
    let format = view.effective_format(&doc.format);
    let metrics = layout::Metrics::new(&format, 1.0);
    let (paper, ink) = view.paper.colors();
    let font = format.font_id(&view.font_names, format.font_size);
    let bold = format.bold_font_id(&view.font_names, format.font_size);
    let res_dir = doc.resources_dir();

    // Se usa el mismo maquetador que el editor para respetar la paginación real.
    let (galley, count, _, _) = layout::layout(
        ui,
        &doc.text,
        &format,
        metrics,
        font,
        bold,
        ink,
        Some(&res_dir),
        0,
        None,
        None,
    );

    let stride = metrics.page_h + PAGE_GAP;
    let pages = split_pages(&galley, &doc.text, count, stride);

    ui.label(
        RichText::new(format!(
            "{} {}",
            count,
            match lang {
                Language::Spanish => "páginas · clic en una para volver",
                Language::English => "pages · click one to go back",
                Language::Portuguese => "páginas · clique em uma para voltar",
            }
        ))
        .size(10.5)
        .color(color(theme.muted)),
    );
    ui.add_space(8.0);

    let aspect = (format.height / format.width.max(1.0)).clamp(1.0, 2.2);
    let card_w = ((ui.available_width() - 24.0) / 4.5).clamp(110.0, 185.0);
    let card_h = card_w * aspect;

    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            // horizontal_wrapped coloca de izquierda a derecha y salta de fila
            // al llegar al ancho disponible: exactamente el orden pedido.
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(14.0, 16.0);
                for (index, text) in pages.iter().enumerate() {
                    page_card(ui, index, text, card_w, card_h, view, paper, ink);
                }
            });
        });
}

/// Divide el texto por páginas usando la posición real de cada carácter en el
/// galley. Así se respetan los saltos automáticos y los `===` del documento.
fn split_pages(galley: &egui::Galley, text: &str, count: usize, stride: f32) -> Vec<String> {
    let mut pages = vec![String::new(); count.max(1)];
    if stride <= 1.0 {
        pages[0].push_str(text);
        return pages;
    }
    for (index, ch) in text.chars().enumerate() {
        let y = galley
            .pos_from_ccursor(egui::text::CCursor::new(index))
            .center()
            .y;
        let page = ((y / stride).floor().max(0.0) as usize).min(pages.len() - 1);
        pages[page].push(ch);
    }
    pages
}

fn page_card(
    ui: &mut egui::Ui,
    index: usize,
    text: &str,
    w: f32,
    h: f32,
    view: &mut ViewSettings,
    paper: Color32,
    ink: Color32,
) {
    let theme = view.theme;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h + 20.0), Sense::click());
    let card = egui::Rect::from_min_size(rect.min, Vec2::new(w, h));
    let painter = ui.painter();

    // Sombra suave y hoja.
    painter.rect_filled(card.translate(Vec2::new(1.5, 3.0)), 3.0, Color32::from_black_alpha(26));
    painter.rect_filled(card, 3.0, paper);
    let border = if resp.hovered() {
        color(theme.accent)
    } else {
        color(theme.border).gamma_multiply(0.7)
    };
    painter.rect_stroke(
        card,
        3.0,
        Stroke::new(if resp.hovered() { 1.6_f32 } else { 1.0_f32 }, border),
        StrokeKind::Inside,
    );

    // Vista previa del texto de esa página, recortada a la hoja.
    let pad = (w * 0.075).clamp(5.0, 10.0);
    let inner = card.shrink(pad);
    let body: String = text
        .lines()
        .filter(|line| line.trim() != crate::document::PAGE_BREAK)
        .collect::<Vec<_>>()
        .join("\n");
    let preview: String = body.chars().take(700).collect();
    if !preview.trim().is_empty() {
        let galley = ui.painter().layout(
            preview,
            FontId::proportional((w * 0.055).clamp(5.5, 8.0)),
            ink.gamma_multiply(0.85),
            inner.width().max(1.0),
        );
        let clipped = painter.with_clip_rect(inner);
        clipped.galley(inner.min, galley, ink);
    } else {
        painter.text(
            card.center(),
            egui::Align2::CENTER_CENTER,
            "—",
            FontId::proportional(12.0),
            color(theme.muted),
        );
    }

    // Número de página debajo de la hoja.
    let label = format!(
        "{} {}",
        match view.language {
            Language::Spanish => "Página",
            Language::English => "Page",
            Language::Portuguese => "Página",
        },
        index + 1
    );
    painter.text(
        egui::pos2(rect.center().x, card.bottom() + 10.0),
        egui::Align2::CENTER_CENTER,
        label,
        FontId::proportional(10.5),
        if resp.hovered() {
            color(theme.text)
        } else {
            color(theme.muted)
        },
    );

    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        // Volver al editor; el número de página queda a la vista en la rejilla.
        view.view_mode = ViewMode::Workspace;
    }
}
