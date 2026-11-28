//! Panel derecho de formato. Cada sección está en su propio archivo.

mod header;
mod page;
mod stats;
mod text;
mod widgets;

use crate::{document::Document, settings::ViewSettings, theme::color};
use eframe::egui::{self, Context, Frame, Id, Sense, Stroke};
use header::header_section;
use page::page_section;
use stats::stats_section;
use text::text_section;

pub fn show(ctx: &Context, doc: &mut Document, view: &mut ViewSettings, pages: usize) {
    if !view.show_panel {
        return;
    }
    let theme = view.theme;
    let bg = color(theme.panel);

    if view.panel_floating {
        let pos = view.panel_pos;
        egui::Window::new("Formato")
            .id(Id::new("format_window"))
            .title_bar(false)
            .resizable(false)
            .movable(false)
            .current_pos(pos)
            .frame(
                Frame::new()
                    .fill(bg)
                    .stroke(Stroke::new(1.0_f32, color(theme.border)))
                    .corner_radius(6.0)
                    .inner_margin(0.0),
            )
            .show(ctx, |ui| {
                ui.set_width(270.0);
                let (header, header_resp) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 22.0),
                    Sense::click_and_drag(),
                );
                ui.painter().text(
                    egui::pos2(header.left() + 8.0, header.center().y),
                    egui::Align2::LEFT_CENTER,
                    "FORMATO",
                    egui::FontId::proportional(11.0),
                    color(theme.muted),
                );
                if header_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                if header_resp.drag_started() {
                    view.panel_dragging = true;
                    if let Some(p) = ui.ctx().input(|i| i.pointer.interact_pos()) {
                        view.panel_grab = p - pos;
                    }
                }
                if view.panel_dragging {
                    let (pointer, released) = ui
                        .ctx()
                        .input(|i| (i.pointer.interact_pos(), i.pointer.any_released()));
                    if let Some(p) = pointer {
                        view.panel_pos = p - view.panel_grab;
                    }
                    if released {
                        view.panel_dragging = false;
                        let screen = ui.ctx().screen_rect();
                        if view.panel_pos.x + 270.0 > screen.right() - 90.0 {
                            view.panel_floating = false;
                        }
                    }
                }
                Frame::new().inner_margin(10.0).show(ui, |ui| {
                    content(ui, doc, view, pages);
                });
            });
    } else {
        egui::SidePanel::right("format")
            .default_width(270.0)
            .frame(Frame::new().fill(bg).inner_margin(10.0))
            .show(ctx, |ui| {
                ui.painter().rect_filled(ui.max_rect(), 0.0, bg);
                // Barra superior transparente: al arrastrarla el panel se
                // desacopla y flota como ventana independiente.
                let (header, header_resp) = ui.allocate_exact_size(
                    egui::vec2(ui.available_width(), 20.0),
                    Sense::click_and_drag(),
                );
                ui.painter().text(
                    egui::pos2(header.left() + 2.0, header.center().y),
                    egui::Align2::LEFT_CENTER,
                    "FORMATO",
                    egui::FontId::proportional(11.0),
                    color(theme.muted),
                );
                if header_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                if header_resp.drag_started() {
                    view.panel_floating = true;
                    view.panel_dragging = true;
                    if let Some(p) = ui.ctx().input(|i| i.pointer.interact_pos()) {
                        view.panel_grab = egui::vec2(80.0, 11.0);
                        view.panel_pos = p - view.panel_grab;
                    }
                }
                content(ui, doc, view, pages);
            });
    }
}

fn content(ui: &mut egui::Ui, doc: &mut Document, view: &ViewSettings, pages: usize) {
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
}
