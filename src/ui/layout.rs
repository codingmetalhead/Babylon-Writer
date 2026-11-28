//! Maquetación: convierte el texto en filas repartidas en páginas.
//! egui solo alinea un bloque entero, así que aquí se mueven las filas a mano.

use crate::{
    document::{inline_spans, parse_resource_line, split_marker, Flags, PAGE_BREAK},
    settings::{Alignment, PageFormat, VAlign, PX_PER_MM},
};
use eframe::egui::{
    self,
    epaint::text::{LayoutJob, LayoutSection, Row, TextFormat},
    pos2, vec2, Color32, FontId, Galley, Id, Pos2, Rect, Stroke, Ui,
};
use std::{collections::HashMap, ops::Range, path::Path, sync::Arc};

/// Espacio entre hojas en pantalla.
pub const PAGE_GAP: f32 = 24.0;

/// Imagen de recurso ubicada dentro de una página.
#[derive(Clone)]
pub struct ResourcePlacement {
    pub page: usize,
    pub y_in_page: f32,
    pub height: f32,
    pub align: Alignment,
    pub file_name: String,
    pub alt: String,
}

/// Medidas de la hoja en píxeles de pantalla.
#[derive(Clone, Copy)]
pub struct Metrics {
    pub scale: f32, // píxeles por mm
    pub page_w: f32,
    pub page_h: f32,
    pub top: f32,
    pub left: f32,
    pub text_w: f32,
    pub text_h: f32,
}

impl Metrics {
    pub fn new(f: &PageFormat, zoom: f32) -> Self {
        let scale = PX_PER_MM * zoom;
        Self {
            scale,
            page_w: f.width * scale,
            page_h: f.height * scale,
            top: f.margin_top * scale,
            left: f.margin_left * scale,
            text_w: (f.width - f.margin_left - f.margin_right) * scale,
            text_h: (f.height - f.margin_top - f.margin_bottom) * scale,
        }
    }
}

struct Paragraph {
    align: Alignment,
    page_break: bool,
    resource: Option<(String, String)>, // (alt, file_name)
}

fn shift_row(row: &mut Row, dx: f32, dy: f32) {
    let d = vec2(dx, dy);
    for g in &mut row.glyphs {
        g.pos += d;
    }
    for v in &mut row.visuals.mesh.vertices {
        v.pos += d;
    }
    row.rect = row.rect.translate(d);
    row.visuals.mesh_bounds = row.visuals.mesh_bounds.translate(d);
}

/// Reparte el espacio sobrante entre las palabras de una fila.
fn justify_row(row: &mut Row, width: f32) {
    let Some(last) = row.glyphs.iter().rposition(|g| !g.chr.is_whitespace()) else {
        return;
    };
    let Some(first) = row.glyphs.iter().position(|g| !g.chr.is_whitespace()) else {
        return;
    };
    let spaces: Vec<f32> = row.glyphs[first..last]
        .iter()
        .filter(|g| g.chr == ' ')
        .map(|g| g.pos.x)
        .collect();
    let extra = width - row.glyphs[last].max_x();
    if spaces.is_empty() || extra <= 0.0 {
        return;
    }
    let step = extra / spaces.len() as f32;
    let offset = |x: f32| spaces.iter().filter(|&&s| s < x).count() as f32 * step;

    let range = row.visuals.glyph_vertex_range.clone();
    for quad in row.visuals.mesh.vertices[range].chunks_mut(4) {
        let center = quad.iter().map(|v| v.pos.x).sum::<f32>() / quad.len() as f32;
        let dx = offset(center);
        for v in quad {
            v.pos.x += dx;
        }
    }
    for g in &mut row.glyphs {
        g.pos.x += offset(g.pos.x);
    }
    row.rect.max.x += extra;
    row.visuals.mesh_bounds.max.x += extra;
}

fn measure_resource_height(
    ui: &Ui,
    file_name: &str,
    res_dir: Option<&Path>,
    m: Metrics,
) -> f32 {
    let fallback_h = (120.0 * m.scale / PX_PER_MM).clamp(48.0, m.text_h * 0.5);
    let Some(dir) = res_dir else {
        return fallback_h;
    };
    let full_path = dir.join(file_name);
    let key = format!("res_dim_{}", full_path.display());
    let dims: Option<(u32, u32)> = ui.ctx().data(|d| d.get_temp(Id::new(&key)));
    let (w, h) = match dims {
        Some(d) => d,
        None => {
            if let Ok(size) = image::image_dimensions(&full_path) {
                ui.ctx().data_mut(|d| d.insert_temp(Id::new(&key), size));
                size
            } else {
                return fallback_h;
            }
        }
    };
    if w == 0 || h == 0 {
        return fallback_h;
    }
    let max_w = m.text_w.max(32.0);
    let max_h = (m.text_h * 0.55).max(48.0);
    let scale = (max_w / w as f32).min(max_h / h as f32).min(1.0);
    (h as f32 * scale + 12.0 * (m.scale / PX_PER_MM)).clamp(36.0, max_h)
}

/// Devuelve el texto maquetado, el número de páginas y las imágenes de recursos colocadas.
pub fn layout(
    ui: &Ui,
    text: &str,
    f: &PageFormat,
    m: Metrics,
    font: FontId,
    bold: FontId,
    ink: Color32,
    res_dir: Option<&Path>,
) -> (Arc<Galley>, usize, Vec<ResourcePlacement>) {
    let zoom = m.scale / PX_PER_MM;
    let style = TextFormat {
        line_height: Some(font.size * f.line_spacing),
        extra_letter_spacing: f.letter_spacing * zoom,
        font_id: font.clone(),
        color: ink,
        ..Default::default()
    };
    let faded = TextFormat {
        color: ink.gamma_multiply(0.3),
        ..style.clone()
    };
    let hidden_line = TextFormat {
        font_id: FontId::proportional(1.0),
        line_height: Some(0.0),
        color: Color32::TRANSPARENT,
        ..Default::default()
    };
    let line_w = zoom.max(0.5);
    let styled = |fl: Flags| {
        let mut t = style.clone();
        if fl.bold {
            t.font_id = bold.clone();
        }
        t.italics = fl.italic;
        if fl.underline {
            t.underline = Stroke::new(line_w, ink);
        }
        if fl.strike {
            t.strikethrough = Stroke::new(line_w, ink);
        }
        t
    };

    let mut job = LayoutJob {
        text: text.to_owned(),
        ..Default::default()
    };
    job.wrap.max_width = m.text_w;

    let mut paragraphs = Vec::new();
    let mut start = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches('\n');
        let (marker, rest) = split_marker(body);
        let page_break = body.trim() == PAGE_BREAK;
        let resource =
            parse_resource_line(body).map(|(alt, file)| (alt.to_owned(), file.to_owned()));
        let is_special = page_break || resource.is_some();
        let align = marker.unwrap_or(f.alignment);
        let indent = f.auto_indent
            && !is_special
            && matches!(align, Alignment::Left | Alignment::Justify)
            && !rest.is_empty()
            && !rest.starts_with(char::is_whitespace);
        let mut leading = if indent {
            f.paragraph_indent * m.scale
        } else {
            0.0
        };

        let rest_start = start + (body.len() - rest.len());
        let rest_end = start + body.len();
        let end = start + line.len();

        let mut push = |range: Range<usize>, format: TextFormat| {
            if range.is_empty() {
                return;
            }
            job.sections.push(LayoutSection {
                leading_space: std::mem::take(&mut leading),
                byte_range: range,
                format,
            });
        };

        if is_special {
            push(start..rest_end, hidden_line.clone());
        } else {
            push(start..rest_start, faded.clone());
            for sp in inline_spans(rest) {
                let r = rest_start + sp.range.start..rest_start + sp.range.end;
                let format = if sp.marker {
                    faded.clone()
                } else {
                    styled(sp.flags)
                };
                push(r, format);
            }
        }
        push(
            rest_end..end,
            if is_special {
                hidden_line.clone()
            } else {
                style.clone()
            },
        );

        paragraphs.push(Paragraph {
            align,
            page_break,
            resource,
        });
        start = end;
    }
    if job.sections.is_empty() {
        job.sections.push(LayoutSection {
            leading_space: 0.0,
            byte_range: 0..0,
            format: style.clone(),
        });
    }

    let mut galley = ui.fonts(|fonts| fonts.layout_job(job));
    let g = Arc::make_mut(&mut galley);

    let stride = m.page_h + PAGE_GAP;
    let (mut page, mut used, mut para) = (0usize, 0.0f32, 0usize);
    let count = g.rows.len();
    let mut row_page = Vec::with_capacity(count);
    let mut page_used: Vec<f32> = vec![0.0];
    let mut placements = Vec::new();
    let mut emitted_para_res = vec![false; paragraphs.len()];

    for (i, row) in g.rows.iter_mut().enumerate() {
        let p_info = paragraphs.get(para);
        let align = p_info.map_or(f.alignment, |p| p.align);
        let page_break = p_info.is_some_and(|p| p.page_break);
        let res_opt = p_info.and_then(|p| p.resource.as_ref());

        let h = if page_break {
            0.0
        } else if let Some((_, file_name)) = res_opt {
            if !emitted_para_res[para] {
                measure_resource_height(ui, file_name, res_dir, m)
            } else {
                0.0
            }
        } else {
            row.rect.height()
        };

        if !page_break && used > 0.0 && used + h > m.text_h + 0.5 {
            page += 1;
            used = 0.0;
        }

        if let Some((alt, file_name)) = res_opt {
            if !emitted_para_res[para] {
                emitted_para_res[para] = true;
                placements.push(ResourcePlacement {
                    page,
                    y_in_page: used,
                    height: h,
                    align,
                    file_name: file_name.clone(),
                    alt: alt.clone(),
                });
            }
        }

        let last_of_paragraph = row.ends_with_newline || i + 1 == count;
        let right = row
            .glyphs
            .iter()
            .rev()
            .find(|g| !g.chr.is_whitespace())
            .map_or(row.rect.min.x, |g| g.max_x());
        let free = (m.text_w - right).max(0.0);
        let dx = match align {
            Alignment::Center => free / 2.0,
            Alignment::Right => free,
            Alignment::Justify => {
                if !last_of_paragraph {
                    justify_row(row, m.text_w);
                }
                0.0
            }
            Alignment::Left => 0.0,
        };
        let dy = page as f32 * stride + used - row.rect.min.y;
        shift_row(row, dx, dy);
        if !page_break {
            used += h;
        }

        row_page.push(page);
        if page_used.len() <= page {
            page_used.resize(page + 1, 0.0);
        }
        page_used[page] = used;

        if row.ends_with_newline {
            para += 1;
            if page_break {
                page += 1;
                used = 0.0;
            }
        }
    }

    if f.valign != VAlign::Top {
        for (row, &p) in g.rows.iter_mut().zip(&row_page) {
            let free = (m.text_h - page_used[p]).max(0.0);
            let dy = match f.valign {
                VAlign::Middle => free / 2.0,
                VAlign::Bottom => free,
                VAlign::Top => 0.0,
            };
            shift_row(row, 0.0, dy);
            for pl in &mut placements {
                if pl.page == p {
                    pl.y_in_page += dy;
                }
            }
        }
    }

    let pages = page + 1;
    let height = page as f32 * stride + m.text_h;
    g.rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(m.text_w, height));
    g.mesh_bounds = g
        .rows
        .iter()
        .fold(Rect::NOTHING, |r, row| r.union(row.visuals.mesh_bounds));

    (galley, pages, placements)
}

/// Dibuja las imágenes de recursos colocadas en las páginas, centradas en XY dentro de su bloque.
pub fn paint_resource_images(
    ui: &Ui,
    text_origin: Pos2,
    m: Metrics,
    placements: &[ResourcePlacement],
    res_dir: &Path,
) {
    if placements.is_empty() {
        return;
    }
    let ctx = ui.ctx();
    let painter = ui.painter();
    let stride = m.page_h + PAGE_GAP;
    let mut textures: HashMap<String, egui::TextureHandle> = HashMap::new();

    for pl in placements {
        if !textures.contains_key(&pl.file_name) {
            let full_path = res_dir.join(&pl.file_name);
            let tex_key = format!("page_res_tex_{}", full_path.display());
            let cached: Option<egui::TextureHandle> = ctx.data(|d| d.get_temp(Id::new(&tex_key)));
            if let Some(handle) = cached {
                textures.insert(pl.file_name.clone(), handle);
            } else if let Ok(dyn_img) = image::open(&full_path) {
                let rgba = dyn_img.to_rgba8();
                let (w, h) = rgba.dimensions();
                let color_img =
                    egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                let handle = ctx.load_texture(
                    format!("page_res_{}", pl.file_name),
                    color_img,
                    egui::TextureOptions::LINEAR,
                );
                ctx.data_mut(|d| d.insert_temp(Id::new(&tex_key), handle.clone()));
                textures.insert(pl.file_name.clone(), handle);
            }
        }

        let slot_top = text_origin.y + pl.page as f32 * stride + pl.y_in_page;
        let slot_h = pl.height.max(24.0);

        if let Some(handle) = textures.get(&pl.file_name) {
            let orig = handle.size_vec2();
            let aspect = if orig.x > 0.0 { orig.y / orig.x } else { 1.0 };
            let max_h = (slot_h - 6.0).max(16.0);
            let max_w = m.text_w.max(24.0);
            let mut draw_h = max_h;
            let mut draw_w = draw_h / aspect.max(0.01);
            if draw_w > max_w {
                draw_w = max_w;
                draw_h = draw_w * aspect;
            }
            // Centrado horizontal en el ancho útil de la hoja y centrado vertical en el bloque.
            let x = text_origin.x + (m.text_w - draw_w) * 0.5;
            let y = slot_top + (slot_h - draw_h) * 0.5;
            let rect = Rect::from_min_size(pos2(x, y), vec2(draw_w, draw_h));
            painter.image(
                handle.id(),
                rect,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        } else {
            let rect = Rect::from_min_size(pos2(text_origin.x, slot_top), vec2(m.text_w, slot_h));
            painter.rect_stroke(
                rect,
                4.0,
                Stroke::new(1.0_f32, Color32::GRAY),
                egui::StrokeKind::Inside,
            );
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("[{} ({})]", pl.alt, pl.file_name),
                FontId::proportional(11.0),
                Color32::GRAY,
            );
        }
    }
}