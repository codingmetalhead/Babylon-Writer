//! Maquetación: convierte el texto en filas repartidas en páginas.
//! egui solo alinea un bloque entero, así que aquí se mueven las filas a mano.

use crate::{
    document::{inline_spans, split_marker, Flags, PAGE_BREAK},
    settings::{Alignment, PageFormat, VAlign, PX_PER_MM},
};
use eframe::egui::{
    epaint::text::{LayoutJob, LayoutSection, Row, TextFormat},
    pos2, vec2, Color32, FontId, Galley, Rect, Stroke, Ui,
};
use std::{ops::Range, sync::Arc};

/// Espacio entre hojas en pantalla.
pub const PAGE_GAP: f32 = 24.0;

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
    // Solo los espacios entre palabras; la sangría no se estira.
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

    // Cada letra visible son 4 vértices.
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

/// Devuelve el texto maquetado y el número de páginas.
/// `bold` es la fuente que se usa en los tramos en negrita.
pub fn layout(
    ui: &Ui,
    text: &str,
    f: &PageFormat,
    m: Metrics,
    font: FontId,
    bold: FontId,
    ink: Color32,
) -> (Arc<Galley>, usize) {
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
    let hidden_break = TextFormat {
        font_id: FontId::proportional(1.0),
        line_height: Some(0.0),
        color: Color32::TRANSPARENT,
        ..Default::default()
    };
    let line_w = zoom.max(0.5);
    // Formato de un tramo según sus estilos (negrita, cursiva, subrayado, tachado).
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
        let align = marker.unwrap_or(f.alignment);
        // Sangría automática (opcional): no se aplica en líneas centradas,
        // a la derecha, vacías o que ya empiezan con Tab o espacios.
        let indent = f.auto_indent
            && !page_break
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

        // La sangría se aplica solo a la primera sección no vacía de la línea.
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

        if page_break {
            push(start..rest_end, hidden_break.clone());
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
            if page_break {
                hidden_break.clone()
            } else {
                style.clone()
            },
        );

        paragraphs.push(Paragraph { align, page_break });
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
    // Para la alineación vertical: página de cada fila y altura usada por página.
    let mut row_page = Vec::with_capacity(count);
    let mut page_used: Vec<f32> = vec![0.0];
    for (i, row) in g.rows.iter_mut().enumerate() {
        let (align, page_break) = paragraphs
            .get(para)
            .map_or((f.alignment, false), |p| (p.align, p.page_break));

        let h = if page_break { 0.0 } else { row.rect.height() };
        if !page_break && used > 0.0 && used + h > m.text_h + 0.5 {
            page += 1;
            used = 0.0;
        }

        let last_of_paragraph = row.ends_with_newline || i + 1 == count;
        // Ancho visible: sin los espacios del final.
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

    // Alineación vertical: se reparte el espacio libre de cada hoja.
    if f.valign != VAlign::Top {
        for (row, &p) in g.rows.iter_mut().zip(&row_page) {
            let free = (m.text_h - page_used[p]).max(0.0);
            let dy = match f.valign {
                VAlign::Middle => free / 2.0,
                VAlign::Bottom => free,
                VAlign::Top => 0.0,
            };
            shift_row(row, 0.0, dy);
        }
    }

    // Si un salto de página es lo último, la fila vacía final ya abrió la hoja nueva.
    let pages = page + 1;
    let height = page as f32 * stride + m.text_h;
    g.rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(m.text_w, height));
    g.mesh_bounds = g
        .rows
        .iter()
        .fold(Rect::NOTHING, |r, row| r.union(row.visuals.mesh_bounds));

    (galley, pages)
}