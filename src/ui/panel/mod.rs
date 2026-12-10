//! Panel derecho de formato. Cada sección está en su propio archivo.

mod header;
mod illustration;
mod page;
mod stats;
mod text;
mod widgets;

use crate::{
    document::Document,
    settings::{ViewMode, ViewSettings},
    theme::color,
};
use eframe::egui::{self, Context, Frame, Sense, ViewportBuilder, ViewportId};
use header::header_section;
use illustration::image_section;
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
    let format_bg = crate::theme::color_a(theme.panel, view.chrome_alpha());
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
            .frame(Frame::new().fill(format_bg).inner_margin(10.0))
            .show(ctx, |ui| {
                ui.painter().rect_filled(ui.max_rect(), 0.0, format_bg);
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

fn content(ui: &mut egui::Ui, doc: &mut Document, view: &mut ViewSettings, pages: usize) {
    let lang = view.language;
    let tr = lang.tr();
    egui::ScrollArea::vertical().show(ui, |ui| {
        // Accesos directos a la rejilla de páginas, a la previsualización y al
        // modo concentración (solo la hoja, en pantalla completa), sin pasar
        // por el menú Ver.
        let theme = view.theme;
        let pages_label = match lang {
            crate::i18n::Language::Spanish => "Páginas",
            crate::i18n::Language::English => "Pages",
            crate::i18n::Language::Portuguese => "Páginas",
        };
        let preview_label = match lang {
            crate::i18n::Language::Spanish => "Previsualizar",
            crate::i18n::Language::English => "Preview",
            crate::i18n::Language::Portuguese => "Prévia",
        };
        let focus_label = match lang {
            crate::i18n::Language::Spanish => "Concentración",
            crate::i18n::Language::English => "Focus",
            crate::i18n::Language::Portuguese => "Concentração",
        };
        let button = |label: &str| {
            egui::Button::new(egui::RichText::new(label).size(10.0).color(color(theme.text)))
                .fill(color(theme.card))
                .stroke(egui::Stroke::new(1.0_f32, color(theme.border)))
        };
        // Columnas exactas: evita que el contenido sea más ancho que el
        // panel y lo haga crecer frame a frame.
        let mut go_pages = false;
        let mut go_preview = false;
        let mut go_focus = false;
        ui.columns(3, |cols| {
            let pages_resp = cols[0]
                .add_sized(
                    [cols[0].available_width(), 26.0],
                    button(pages_label),
                )
                .on_hover_text(match lang {
                    crate::i18n::Language::Spanish => {
                        "Todas las hojas en orden (Ctrl+Shift+P)"
                    }
                    crate::i18n::Language::English => {
                        "All pages in order (Ctrl+Shift+P)"
                    }
                    crate::i18n::Language::Portuguese => {
                        "Todas as páginas em ordem (Ctrl+Shift+P)"
                    }
                });
            if pages_resp.hovered() {
                cols[0].ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            go_pages = pages_resp.clicked();

            let preview_resp = cols[1]
                .add_sized(
                    [cols[1].available_width(), 26.0],
                    button(preview_label),
                )
                .on_hover_text(match lang {
                    crate::i18n::Language::Spanish => "Previsualizar la publicación",
                    crate::i18n::Language::English => "Preview the publication",
                    crate::i18n::Language::Portuguese => "Pré-visualizar a publicação",
                });
            if preview_resp.hovered() {
                cols[1].ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            go_preview = preview_resp.clicked();

            let focus_resp = cols[2]
                .add_sized(
                    [cols[2].available_width(), 26.0],
                    button(focus_label),
                )
                .on_hover_text(match lang {
                    crate::i18n::Language::Spanish => {
                        "Solo la hoja, en pantalla completa (Esc para salir)"
                    }
                    crate::i18n::Language::English => {
                        "Just the page, fullscreen (Esc to exit)"
                    }
                    crate::i18n::Language::Portuguese => {
                        "Só a folha, em tela cheia (Esc para sair)"
                    }
                });
            if focus_resp.hovered() {
                cols[2].ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            go_focus = focus_resp.clicked();
        });
        if go_pages {
            view.view_mode = ViewMode::Pages;
        }
        if go_preview {
            view.view_mode = ViewMode::Preview;
        }
        if go_focus {
            view.focus_mode = true;
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        }
        ui.add_space(8.0);

        let f = &mut doc.format;
        let mut changed = false;
        ui.collapsing(tr.panel_page, |ui| changed |= page_section(ui, f, lang));
        egui::CollapsingHeader::new(tr.page_image_section)
            .default_open(true)
            .show(ui, |ui| {
                changed |= image_section(ui, f, &view.resources, lang)
            });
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

        resource_preview(ui, doc, view);
    });
}

/// Carga (y cachea) la miniatura de un recurso. Solo en escritorio: en web no hay
/// acceso al disco, así que el preview cae en el icono grande.
#[cfg(not(target_arch = "wasm32"))]
fn preview_texture(
    ctx: &egui::Context,
    path: &std::path::Path,
) -> Option<egui::TextureHandle> {
    let id = egui::Id::new(("resource_preview", path.to_string_lossy().to_string()));
    if let Some(tex) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(tex);
    }

    let dyn_img = image::open(path).ok()?;
    let thumb = dyn_img.thumbnail(320, 320).to_rgba8();
    let (w, h) = thumb.dimensions();
    let color_img =
        egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &thumb);
    let tex = ctx.load_texture(
        format!("resource_preview_{}", path.display()),
        color_img,
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

/// Tarjeta cuadrada con la vista previa del recurso seleccionado. Se dibuja al
/// final del panel derecho, aprovechando el espacio libre bajo las secciones.
fn resource_preview(ui: &mut egui::Ui, doc: &Document, view: &mut ViewSettings) {
    // En web no hay disco: `doc` solo se usa para resolver `resources_dir()`.
    #[cfg(target_arch = "wasm32")]
    let _ = doc;

    let Some(idx) = view.selected_resource else {
        return;
    };
    let Some(item) = view.resources.get(idx).cloned() else {
        view.selected_resource = None;
        return;
    };

    let tr = view.language.tr();
    let theme = view.theme;
    let text = color(theme.text);
    let muted = color(theme.muted);

    ui.add_space(8.0);
    ui.separator();

    let mut close = false;
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(tr.panel_preview).size(11.5).color(muted));
        ui.with_layout(
            egui::Layout::right_to_left(egui::Align::Center),
            |ui| {
                let resp = ui.add(
                    egui::Button::new(egui::RichText::new("×").size(13.0))
                        .frame(false),
                );
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if resp.clicked() {
                    close = true;
                }
            },
        );
    });

    ui.add_space(4.0);
    let side = ui.available_width().clamp(72.0, 190.0);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(side, side), Sense::hover());
    ui.painter().rect_filled(
        rect,
        6.0,
        crate::theme::color_a(
            theme.editor,
            view.surface_alpha(crate::settings::Surface::Editor),
        ),
    );
    ui.painter().rect_stroke(
        rect,
        6.0,
        egui::Stroke::new(1.0_f32, color(theme.border)),
        egui::StrokeKind::Inside,
    );

    let inner = rect.shrink(8.0);

    #[cfg(not(target_arch = "wasm32"))]
    let texture = if item.is_image {
        let res_dir = doc.resources_dir();
        preview_texture(ui.ctx(), &res_dir.join(&item.file_name))
    } else {
        None
    };
    #[cfg(target_arch = "wasm32")]
    let texture: Option<egui::TextureHandle> = None;

    if let Some(tex) = texture {
        let tex_size = tex.size_vec2();
        if tex_size.x > 0.0 && tex_size.y > 0.0 {
            let scale = (inner.width() / tex_size.x).min(inner.height() / tex_size.y);
            let draw_rect =
                egui::Rect::from_center_size(inner.center(), tex_size * scale);
            ui.painter().image(
                tex.id(),
                draw_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }
    } else {
        ui.painter().text(
            inner.center() - egui::vec2(0.0, 8.0),
            egui::Align2::CENTER_CENTER,
            item.icon(),
            egui::FontId::proportional(44.0),
            muted,
        );
        ui.painter().text(
            egui::pos2(inner.center().x, inner.bottom() - 8.0),
            egui::Align2::CENTER_CENTER,
            tr.panel_preview_empty,
            egui::FontId::proportional(10.5),
            muted,
        );
    }

    ui.add_space(4.0);
    ui.label(egui::RichText::new(item.display_name()).size(11.0).color(text));

    if close {
        view.selected_resource = None;
        view.selection.clear();
    }
}