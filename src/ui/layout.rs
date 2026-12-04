//! Maquetación: convierte el texto en filas repartidas en páginas.
//! egui solo alinea un bloque entero, así que aquí se mueven las filas a mano.
//!
//! Cada párrafo se maqueta por separado para poder darle un ancho distinto
//! cuando una imagen o letra capital flota a su lado; después las filas se unen en una sola
//! `Galley`, que es lo que consume el `TextEdit`.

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

/// Especificación de letra capital en la primera página.
#[derive(Clone)]
pub struct DropCapSpec {
    /// Ancho del bloque de la letra capital.
    pub w: f32,
    /// Alto del bloque de la letra capital (cuántas líneas rodea).
    pub h: f32,
    /// Separación horizontal entre la letra capital y el texto.
    pub gap: f32,
    /// Rango de bytes del carácter inicial que ya se dibuja como capital.
    pub char_byte_range: Option<Range<usize>>,
}

impl DropCapSpec {
    fn widths(&self, m: Metrics) -> (f32, f32) {
        let offset = (self.w + self.gap).min(m.text_w - 1.0);
        ((m.text_w - offset).max(1.0), offset)
    }
}

/// Imagen flotante anclada al inicio de un párrafo. Los párrafos que tocan su
/// franja vertical se angostan para dejarle sitio y el texto la rodea.
#[derive(Clone, Copy)]
pub struct IllustrationSpec {
    /// Índice de párrafo donde empieza la imagen.
    pub paragraph: usize,
    /// Fila visual dentro del párrafo (0 = primer renglón).
    pub line: usize,
    /// `true`: imagen a la derecha (texto a la izquierda).
    pub right: bool,
    /// Ancho y alto de la imagen.
    pub w: f32,
    pub h: f32,
    /// Separación entre la imagen y el texto.
    pub gap: f32,
}

impl IllustrationSpec {
    /// Ancho disponible y desplazamiento horizontal del texto.
    fn widths(self, m: Metrics) -> (f32, f32) {
        if self.right {
            ((m.text_w - self.w - self.gap).max(1.0), 0.0)
        } else {
            let offset = (self.w + self.gap).min(m.text_w - 1.0);
            ((m.text_w - offset).max(1.0), offset)
        }
    }
}

/// Imagen flotante ya colocada: página y rectángulo relativo a su área de texto.
#[derive(Clone, Copy)]
pub struct PlacedImage {
    pub page: usize,
    pub rect: Rect,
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
    job: LayoutJob,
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

/// Maqueta un párrafo con un ancho de columna concreto.
fn lay_out(p: &Paragraph, width: f32, ui: &Ui) -> Arc<Galley> {
    let mut job = p.job.clone();
    job.wrap.max_width = width;
    ui.fonts(|fonts| fonts.layout_job(job))
}

/// Cantidad de filas reales del párrafo, descartando la fila vacía artificial
/// que agrega el `\n` final (el párrafo siguiente ya la representa).
fn trimmed_rows(galley: &Galley, pi: usize, total: usize) -> usize {
    let mut n = galley.rows.len();
    if pi + 1 < total {
        if let Some(last) = galley.rows.last() {
            if last.glyphs.is_empty() && !last.ends_with_newline {
                n = n.saturating_sub(1);
            }
        }
    }
    n
}

/// Toma las primeras `n` filas de una galería como filas propias.
fn take_rows(mut galley: Arc<Galley>, n: usize) -> Vec<Row> {
    let g = Arc::make_mut(&mut galley);
    let n = n.min(g.rows.len());
    g.rows.drain(..n).collect()
}

/// Índice de byte del carácter `chars` del texto.
fn char_to_byte(text: &str, chars: usize) -> usize {
    text.char_indices()
        .nth(chars)
        .map_or(text.len(), |(b, _)| b)
}

/// Recorta un `LayoutJob` a un rango de bytes conservando sus estilos.
fn slice_job(job: &LayoutJob, start: usize, end: usize) -> LayoutJob {
    let mut out = job.clone();
    out.text = job.text[start..end].to_owned();
    out.sections = job
        .sections
        .iter()
        .filter_map(|s| {
            let a = s.byte_range.start.max(start);
            let b = s.byte_range.end.min(end);
            if a >= b {
                return None;
            }
            let mut clipped = s.clone();
            clipped.byte_range = a - start..b - start;
            Some(clipped)
        })
        .collect();
    if start > 0 {
        if let Some(first) = out.sections.first_mut() {
            first.leading_space = 0.0;
        }
    }
    out
}

/// Alinea una fila dentro del ancho de su tramo.
fn align_row(row: &mut Row, width: f32, x_off: f32, align: Alignment, last: bool) {
    let right = row
        .glyphs
        .iter()
        .rev()
        .find(|g| !g.chr.is_whitespace())
        .map_or(row.rect.min.x, |g| g.max_x());
    let free = (width - right).max(0.0);
    let dx = x_off
        + match align {
            Alignment::Center => free / 2.0,
            Alignment::Right => free,
            Alignment::Justify => {
                if !last {
                    justify_row(row, width);
                }
                0.0
            }
            Alignment::Left => 0.0,
        };
    shift_row(row, dx, 0.0);
}

/// Maqueta un párrafo que rodea una banda vertical `[band_top, band_bottom)`
/// con columna angosta (`narrow_w`, `x_off`) y luego vuelve a ancho completo.
fn sliced_paragraph(
    ui: &Ui,
    p: &Paragraph,
    m: Metrics,
    band_top: f32,
    band_bottom: f32,
    narrow_w: f32,
    x_off: f32,
) -> Vec<Row> {
    let text = &p.job.text;
    let total = text.chars().count();
    let mut out: Vec<Row> = Vec::new();
    let mut start_chars = 0usize;
    let mut base_y = 0.0f32;

    if band_top > 0.5 {
        let mut g = lay_out(p, m.text_w, ui);
        let g = Arc::make_mut(&mut g);
        let mut n = 0usize;
        for row in &g.rows {
            if row.rect.bottom() > band_top + 0.5 {
                break;
            }
            n += 1;
        }
        let mut consumed = 0usize;
        for row in g.rows[..n].iter_mut() {
            consumed += row.glyphs.len() + row.ends_with_newline as usize;
            let last = row.ends_with_newline;
            align_row(row, m.text_w, 0.0, p.align, last);
        }
        base_y = g.rows[..n].last().map_or(0.0, |r| r.rect.bottom());
        out.extend(g.rows.drain(..n));
        start_chars = consumed.min(total);
        if start_chars >= total {
            return out;
        }
    }

    if start_chars < total && base_y < band_bottom - 0.5 {
        let b0 = char_to_byte(text, start_chars);
        let mut job = slice_job(&p.job, b0, text.len());
        job.wrap.max_width = narrow_w;
        let mut g = ui.fonts(|f| f.layout_job(job));
        let g = Arc::make_mut(&mut g);
        let mut n = 0usize;
        for row in &g.rows {
            if base_y + row.rect.top() >= band_bottom - 0.5 {
                break;
            }
            n += 1;
        }
        if n == 0 && !g.rows.is_empty() {
            n = 1;
        }
        let mid_h = g.rows[..n].last().map_or(0.0, |r| r.rect.bottom());
        let mut consumed = 0usize;
        for row in g.rows[..n].iter_mut() {
            consumed += row.glyphs.len() + row.ends_with_newline as usize;
            let last = row.ends_with_newline;
            align_row(row, narrow_w, x_off, p.align, last);
            shift_row(row, 0.0, base_y);
        }
        out.extend(g.rows.drain(..n));
        start_chars += consumed;
        base_y += mid_h;
        if start_chars >= total {
            return out;
        }
    }

    if start_chars < total {
        let b0 = char_to_byte(text, start_chars);
        let mut job = slice_job(&p.job, b0, text.len());
        job.wrap.max_width = m.text_w;
        let mut g = ui.fonts(|f| f.layout_job(job));
        let g = Arc::make_mut(&mut g);
        let n = g.rows.len();
        for (ri, row) in g.rows.iter_mut().enumerate() {
            let last = row.ends_with_newline || ri + 1 == n;
            align_row(row, m.text_w, 0.0, p.align, last);
            shift_row(row, 0.0, base_y);
        }
        out.extend(g.rows.drain(..n));
    }

    out
}

/// Devuelve el texto maquetado, el número de páginas, las imágenes de recursos
/// colocadas y la imagen flotante si hay una.
pub fn layout(
    ui: &Ui,
    text: &str,
    f: &PageFormat,
    m: Metrics,
    font: FontId,
    bold: FontId,
    ink: Color32,
    res_dir: Option<&Path>,
    start_page: usize,
    illustration: Option<IllustrationSpec>,
    drop_cap: Option<DropCapSpec>,
) -> (
    Arc<Galley>,
    usize,
    Vec<ResourcePlacement>,
    Option<PlacedImage>,
) {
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

    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut byte_cursor = 0usize;
    let mut cap_hidden = false;

    for (pi_line, line) in text.split_inclusive('\n').enumerate() {
        let line_start_byte = byte_cursor;
        byte_cursor += line.len();

        let body = line.trim_end_matches('\n');
        let (marker, rest) = split_marker(body);
        let page_break = body.trim() == PAGE_BREAK;
        let resource =
            parse_resource_line(body).map(|(alt, file)| (alt.to_owned(), file.to_owned()));
        let is_special = page_break || resource.is_some();
        let align = marker.unwrap_or(f.alignment);

        let has_dc_here = !cap_hidden
            && pi_line == 0
            && drop_cap
                .as_ref()
                .and_then(|dc| dc.char_byte_range.as_ref())
                .is_some_and(|r| r.start >= line_start_byte && r.end <= line_start_byte + line.len());

        let indent = f.auto_indent
            && !is_special
            && !has_dc_here
            && matches!(align, Alignment::Left | Alignment::Justify)
            && !rest.is_empty()
            && !rest.starts_with(char::is_whitespace);
        let mut leading = if indent {
            f.paragraph_indent * m.scale
        } else {
            0.0
        };

        let rest_start = body.len() - rest.len();
        let rest_end = body.len();
        let end = line.len();

        let mut job = LayoutJob {
            text: line.to_owned(),
            ..Default::default()
        };
        job.wrap.max_width = m.text_w;

        let mut push_sec = |range: Range<usize>, format: TextFormat| {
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
            push_sec(0..rest_end, hidden_line.clone());
        } else {
            push_sec(0..rest_start, faded.clone());
            let dc_local_range = if !cap_hidden {
                drop_cap
                    .as_ref()
                    .and_then(|dc| dc.char_byte_range.as_ref())
                    .and_then(|r| {
                        if r.start >= line_start_byte + rest_start
                            && r.end <= line_start_byte + rest_end
                        {
                            Some((r.start - line_start_byte)..(r.end - line_start_byte))
                        } else {
                            None
                        }
                    })
            } else {
                None
            };

            for sp in inline_spans(rest) {
                let r = rest_start + sp.range.start..rest_start + sp.range.end;
                if sp.marker {
                    push_sec(r, faded.clone());
                } else if let Some(ref dc_r) = dc_local_range {
                    if r.start <= dc_r.start && dc_r.end <= r.end {
                        cap_hidden = true;
                        let mut ghost = styled(sp.flags);
                        ghost.color = Color32::TRANSPARENT;
                        push_sec(r.start..dc_r.start, styled(sp.flags));
                        push_sec(dc_r.clone(), ghost);
                        push_sec(dc_r.end..r.end, styled(sp.flags));
                    } else {
                        push_sec(r, styled(sp.flags));
                    }
                } else {
                    push_sec(r, styled(sp.flags));
                }
            }
        }
        push_sec(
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
            job,
        });
    }

    if paragraphs.is_empty() {
        let mut job = LayoutJob::default();
        job.wrap.max_width = m.text_w;
        job.sections.push(LayoutSection {
            leading_space: 0.0,
            byte_range: 0..0,
            format: style.clone(),
        });
        paragraphs.push(Paragraph {
            align: f.alignment,
            page_break: false,
            resource: None,
            job,
        });
    }

    let stride = m.page_h + PAGE_GAP;
    let mut page = start_page;
    let mut used = 0.0f32;
    let mut nominal_page = start_page;
    let mut nominal_used = 0.0f32;
    let mut row_page: Vec<usize> = Vec::new();
    let mut page_used: Vec<f32> = vec![0.0];
    let mut placements = Vec::new();
    let mut rows: Vec<Row> = Vec::new();

    let mut img: Option<(usize, f32, f32)> = None;

    for (pi, p) in paragraphs.iter().enumerate() {
        let is_anchor =
            matches!(illustration, Some(spec) if pi == spec.paragraph && img.is_none());
        if is_anchor {
            if let Some(spec) = illustration {
                if used > 0.0 && used + spec.h > m.text_h + 0.5 {
                    page += 1;
                    used = 0.0;
                }
            }
        }

        let mut avail_w = m.text_w;
        let mut x_offset = 0.0f32;

        let narrow = illustration.map(|spec| spec.widths(m));

        if is_anchor {
            if let (Some(spec), Some((nw, _))) = (illustration, narrow) {
                let g = lay_out(p, nw, ui);
                let n = trimmed_rows(&g, pi, paragraphs.len()).min(spec.line);
                let off: f32 = g.rows[..n].iter().map(|r| r.rect.height()).sum();
                let y = (used + off).min((m.text_h - spec.h).max(0.0));
                img = Some((page, y, spec.h));
            }
        }

        let overlaps = if is_anchor {
            true
        } else {
            match (illustration, img) {
                (Some(_), Some((ipage, iy, ih))) => {
                    nominal_page == ipage && page == ipage && nominal_used + 0.5 < iy + ih
                }
                _ => false,
            }
        };

        let galley = lay_out(p, m.text_w, ui);
        let mut row_count = trimmed_rows(&galley, pi, paragraphs.len());
        let full_galley = galley.clone();
        let full_rows = row_count;

        let mut pre_aligned = false;
        let mut work: Vec<Row>;

        let dc_active = drop_cap
            .as_ref()
            .filter(|_| page == 0 && pi == 0 && !p.page_break && p.resource.is_none());

        if let Some(dc) = dc_active {
            let (dc_nw, dc_xo) = dc.widths(m);
            pre_aligned = true;
            work = sliced_paragraph(ui, p, m, 0.0, dc.h, dc_nw, dc_xo);
        } else if overlaps && !p.page_break && p.resource.is_none() {
            if let (Some((nw, xo)), Some((ipage, iy, ih))) = (narrow, img) {
                if ipage == page {
                    let para_top = page as f32 * stride + used;
                    let band_top = (ipage as f32 * stride + iy) - para_top;
                    pre_aligned = true;
                    work = sliced_paragraph(ui, p, m, band_top, band_top + ih, nw, xo);
                } else {
                    work = take_rows(galley, row_count);
                }
            } else {
                work = take_rows(galley, row_count);
            }
        } else if overlaps {
            let (aw, xo) = narrow.unwrap_or((m.text_w, 0.0));
            avail_w = aw;
            x_offset = xo;
            let g = lay_out(p, aw, ui);
            row_count = trimmed_rows(&g, pi, paragraphs.len());
            work = take_rows(g, row_count);
        } else {
            work = take_rows(galley, row_count);
        }

        row_count = work.len();
        let mut emitted_res = false;

        for (ri, row) in work.iter_mut().enumerate() {
            let h = if p.page_break {
                0.0
            } else if let Some((_, file_name)) = &p.resource {
                if !emitted_res {
                    measure_resource_height(ui, file_name, res_dir, m)
                } else {
                    0.0
                }
            } else {
                row.rect.height()
            };

            if !p.page_break && used > 0.0 && used + h > m.text_h + 0.5 {
                page += 1;
                used = 0.0;
            }

            if let Some((alt, file_name)) = &p.resource {
                if !emitted_res {
                    emitted_res = true;
                    placements.push(ResourcePlacement {
                        page,
                        y_in_page: used,
                        height: h,
                        align: p.align,
                        file_name: file_name.clone(),
                        alt: alt.clone(),
                    });
                }
            }

            let dy = page as f32 * stride + used - row.rect.min.y;
            if pre_aligned {
                shift_row(row, 0.0, dy);
            } else {
                let last_of_paragraph = row.ends_with_newline || ri + 1 == row_count;
                let right = row
                    .glyphs
                    .iter()
                    .rev()
                    .find(|g| !g.chr.is_whitespace())
                    .map_or(row.rect.min.x, |g| g.max_x());
                let free = (avail_w - right).max(0.0);
                let dx = x_offset
                    + match p.align {
                        Alignment::Center => free / 2.0,
                        Alignment::Right => free,
                        Alignment::Justify => {
                            if !last_of_paragraph {
                                justify_row(row, avail_w);
                            }
                            0.0
                        }
                        Alignment::Left => 0.0,
                    };
                shift_row(row, dx, dy);
            }
            if !p.page_break {
                used += h;
            }

            row_page.push(page);
            if page_used.len() <= page {
                page_used.resize(page + 1, 0.0);
            }
            page_used[page] = used;
        }

        if p.page_break {
            page += 1;
            used = 0.0;
        }

        rows.extend(work);

        if p.page_break {
            nominal_page += 1;
            nominal_used = 0.0;
        } else {
            let mut emitted = false;
            for row in &full_galley.rows[..full_rows] {
                let h = if let Some((_, file_name)) = &p.resource {
                    if !emitted {
                        emitted = true;
                        measure_resource_height(ui, file_name, res_dir, m)
                    } else {
                        0.0
                    }
                } else {
                    row.rect.height()
                };
                if nominal_used > 0.0 && nominal_used + h > m.text_h + 0.5 {
                    nominal_page += 1;
                    nominal_used = 0.0;
                }
                nominal_used += h;
            }
        }
    }

    if f.valign != VAlign::Top {
        for (row, &p) in rows.iter_mut().zip(&row_page) {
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

    let mut placed_image = None;
    if let (Some(spec), Some((ipage, iy, ih))) = (illustration, img) {
        let dy = if f.valign == VAlign::Top {
            0.0
        } else {
            let used = page_used.get(ipage).copied().unwrap_or(0.0);
            let free = (m.text_h - used).max(0.0);
            match f.valign {
                VAlign::Middle => free / 2.0,
                VAlign::Bottom => free,
                VAlign::Top => 0.0,
            }
        };
        let x = if spec.right {
            (m.text_w - spec.w).max(0.0)
        } else {
            0.0
        };
        placed_image = Some(PlacedImage {
            page: ipage,
            rect: Rect::from_min_size(pos2(x, iy + dy), vec2(spec.w, ih)),
        });
    }

    let pages = page + 1;
    let height = page as f32 * stride + m.text_h;
    let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(m.text_w, height));
    let mesh_bounds = rows
        .iter()
        .fold(Rect::NOTHING, |r, row| r.union(row.visuals.mesh_bounds));
    let num_vertices = rows.iter().map(|r| r.visuals.mesh.vertices.len()).sum();
    let num_indices = rows.iter().map(|r| r.visuals.mesh.indices.len()).sum();

    let mut full_job = LayoutJob::default();
    full_job.text = text.to_owned();
    full_job.wrap.max_width = m.text_w;
    full_job.sections.push(LayoutSection {
        leading_space: 0.0,
        byte_range: 0..text.len(),
        format: style.clone(),
    });

    let galley = Galley {
        job: Arc::new(full_job),
        rows,
        elided: false,
        rect,
        mesh_bounds,
        num_vertices,
        num_indices,
        pixels_per_point: ui.ctx().pixels_per_point(),
    };

    (Arc::new(galley), pages, placements, placed_image)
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::PageFormat;

    fn run_layout(text: &str, illustration: Option<IllustrationSpec>) {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let f = PageFormat::default();
                let m = Metrics::new(&f, 1.0);
                let font = f.font_id(&[], f.font_size);
                let bold = f.bold_font_id(&[], f.font_size);
                let (g, _pages, _, _) = layout(
                    ui,
                    text,
                    &f,
                    m,
                    font,
                    bold,
                    Color32::BLACK,
                    None,
                    0,
                    illustration,
                    None,
                );
                let chars: usize = g
                    .rows
                    .iter()
                    .map(|r| r.glyphs.len() + r.ends_with_newline as usize)
                    .sum();
                assert_eq!(
                    chars,
                    text.chars().count(),
                    "las filas deben conservar todos los caracteres"
                );
                let mut ys: Vec<f32> = g.rows.iter().map(|r| r.rect.top()).collect();
                let before = ys.clone();
                ys.sort_by(|a, b| a.partial_cmp(b).unwrap());
                assert_eq!(before, ys, "las filas deben ir de arriba a abajo");
            });
        });
    }

    #[test]
    fn rows_keep_all_characters() {
        run_layout("hola mundo\nsegunda linea\n", None);
        run_layout("sin salto final", None);
        run_layout("\n\n", None);
        run_layout("", None);
    }

    #[test]
    fn float_does_not_break_rows() {
        run_layout(
            "Primer parrafo con bastante texto para envolver.\nSegundo parrafo.\n",
            Some(IllustrationSpec {
                paragraph: 0,
                line: 0,
                right: true,
                w: 60.0,
                h: 80.0,
                gap: 5.0,
            }),
        );
    }

    #[test]
    fn text_after_image_returns_full_width() {
        let ctx = egui::Context::default();
        let _ = ctx.run(Default::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let f = PageFormat::default();
                let m = Metrics::new(&f, 1.0);
                let font = f.font_id(&[], f.font_size);
                let bold = f.bold_font_id(&[], f.font_size);
                let text = "palabra ".repeat(200);
                let (g, _pages, _, _) = layout(
                    ui,
                    &text,
                    &f,
                    m,
                    font,
                    bold,
                    Color32::BLACK,
                    None,
                    0,
                    Some(IllustrationSpec {
                        paragraph: 0,
                        line: 0,
                        right: true,
                        w: m.text_w * 0.45,
                        h: 60.0,
                        gap: 5.0,
                    }),
                    None,
                );
                let mut chars = 0usize;
                let mut narrow = 0.0_f32;
                let mut wide = 0.0_f32;
                let mut wide_rows = 0usize;
                for row in &g.rows {
                    chars += row.glyphs.len() + row.ends_with_newline as usize;
                    let w = row
                        .glyphs
                        .iter()
                        .map(|glyph| glyph.max_x())
                        .fold(0.0_f32, f32::max);
                    if row.rect.bottom() <= 55.0 {
                        narrow = narrow.max(w);
                    } else if row.rect.top() >= 60.0 {
                        wide = wide.max(w);
                        wide_rows += 1;
                    }
                }
                assert_eq!(chars, text.chars().count());
                assert!(
                    narrow < m.text_w * 0.75,
                    "las filas junto a la imagen deben angostarse"
                );
                assert!(wide_rows > 0, "debe haber filas debajo de la imagen");
                assert!(
                    wide > m.text_w * 0.75,
                    "las filas debajo de la imagen deben usar el ancho completo"
                );
            });
        });
    }
}