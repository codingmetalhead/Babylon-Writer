//! Panel derecho de formato. Cada sección está en su propio archivo.

mod header;
mod page;
mod stats;
mod text;
mod widgets;

use crate::{document::Document, settings::ViewSettings, theme::color};
use eframe::egui::{self, Context, Frame, Sense, ViewportBuilder, ViewportId};
use header::header_section;
use page::page_section;
use stats::stats_section;
use text::text_section;

fn draw_panel_bar_controls(
    ui: &mut egui::Ui,
    header: egui::Rect,
    title: &str,
    view: &mut ViewSettings,
    floating: bool,
    allow_float: bool,
    on_toggle_float: impl FnOnce(&mut ViewSettings),
    on_close: impl FnOnce(&mut ViewSettings),
) {
    let theme = view.theme;
    ui.painter().text(
        egui::pos2(header.left() + 4.0, header.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(11.0),
        color(theme.muted),
    );

    let close_rect = egui::Rect::from_center_size(
        egui::pos2(header.right() - 10.0, header.center().y),
        egui::vec2(16.0, 16.0),
    );
    let close_resp = ui.interact(
        close_rect,
        ui.id().with(("panel_close", title, floating)),
        Sense::click(),
    );
    if close_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().text(
        close_rect.center(),
        egui::Align2::CENTER_CENTER,
        "×",
        egui::FontId::proportional(13.0),
        if close_resp.hovered() {
            color(theme.text)
        } else {
            color(theme.muted)
        },
    );
    if close_resp.clicked() {
        on_close(view);
    }

    let dock_rect = egui::Rect::from_center_size(
        egui::pos2(header.right() - 28.0, header.center().y),
        egui::vec2(16.0, 16.0),
    );
    if allow_float {
        let dock_resp = ui.interact(
            dock_rect,
            ui.id().with(("panel_dock", title, floating)),
            Sense::click(),
        );
        if dock_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let dock_glyph = if floating { "⤢" } else { "⧉" };
        ui.painter().text(
            dock_rect.center(),
            egui::Align2::CENTER_CENTER,
            dock_glyph,
            egui::FontId::proportional(11.5),
            if dock_resp.hovered() {
                color(theme.text)
            } else {
                color(theme.muted)
            },
        );
        if dock_resp.clicked() {
            on_toggle_float(view);
        }
    }
}

pub fn show(ctx: &Context, doc: &mut Document, view: &mut ViewSettings, pages: usize) {
    if !view.show_panel {
        return;
    }
    let theme = view.theme;
    let bg = color(theme.panel);
    let tr = view.language.tr();
    let allow_float = crate::platform::FLOATING_PANELS;

    if allow_float && view.panel_floating {
        let vp_id = ViewportId::from_hash_of("format_viewport");
        let builder = ViewportBuilder::default()
            .with_title(tr.panel_window_title)
            .with_inner_size([290.0, 560.0])
            .with_min_inner_size([220.0, 220.0])
            .with_position(view.panel_pos);

        ctx.show_viewport_immediate(vp_id, builder, |vctx, _class| {
            if vctx.input(|i| i.viewport().close_requested()) {
                view.panel_floating = false;
                return;
            }
            egui::CentralPanel::default()
                .frame(Frame::new().fill(bg).inner_margin(10.0))
                .show(vctx, |ui| {
                    let (header, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 20.0),
                        Sense::click(),
                    );
                    draw_panel_bar_controls(
                        ui,
                        header,
                        tr.panel_title,
                        view,
                        true,
                        allow_float,
                        |v| {
                            if let Some(outer) = vctx.input(|i| i.viewport().outer_rect) {
                                v.panel_pos = outer.min;
                            }
                            v.panel_floating = false;
                        },
                        |v| {
                            if let Some(outer) = vctx.input(|i| i.viewport().outer_rect) {
                                v.panel_pos = outer.min;
                            }
                            v.show_panel = false;
                            v.panel_floating = false;
                        },
                    );
                    content(ui, doc, view, pages);
                });
        });
    } else {
        egui::SidePanel::right("format")
            .default_width(270.0)
            .frame(Frame::new().fill(bg).inner_margin(10.0))
            .show(ctx, |ui| {
                ui.painter().rect_filled(ui.max_rect(), 0.0, bg);
                let total_w = ui.available_width();
                let bar_w = (total_w - 48.0).max(40.0);
                let (header, header_resp) =
                    ui.allocate_exact_size(egui::vec2(bar_w, 20.0), Sense::click_and_drag());
                let full_bar =
                    egui::Rect::from_min_size(header.min, egui::vec2(total_w, 20.0));
                let pointer_pos = ui.input(|i| i.pointer.interact_pos());

                draw_panel_bar_controls(
                    ui,
                    full_bar,
                    tr.panel_title,
                    view,
                    false,
                    allow_float,
                    |v| {
                        v.panel_floating = true;
                        if let Some(p) = pointer_pos {
                            v.panel_pos = p - egui::vec2(80.0, 11.0);
                        }
                    },
                    |v| {
                        v.show_panel = false;
                        v.panel_floating = false;
                    },
                );
                if allow_float && header_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                if allow_float && header_resp.drag_started() {
                    view.panel_floating = true;
                    if let Some(p) = pointer_pos {
                        view.panel_pos = p - egui::vec2(80.0, 11.0);
                    }
                }
                content(ui, doc, view, pages);
            });
    }
}

fn content(ui: &mut egui::Ui, doc: &mut Document, view: &ViewSettings, pages: usize) {
    let lang = view.language;
    let tr = lang.tr();
    egui::ScrollArea::vertical().show(ui, |ui| {
        let f = &mut doc.format;
        let mut changed = false;
        ui.collapsing(tr.panel_page, |ui| changed |= page_section(ui, f, lang));
        egui::CollapsingHeader::new(tr.panel_text)
            .default_open(true)
            .show(ui, |ui| changed |= text_section(ui, f, &view.font_names, lang));
        ui.collapsing(tr.panel_header_footer, |ui| changed |= header_section(ui, f, lang));
        if changed {
            f.sanitize();
            doc.dirty = true;
        }

        ui.separator();
        egui::CollapsingHeader::new(tr.panel_stats)
            .default_open(true)
            .show(ui, |ui| stats_section(ui, doc, pages, lang));
    });
}