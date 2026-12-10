//! Maquetación: convierte el texto en filas repartidas en páginas.
//! egui solo alinea un bloque entero, así que aquí se mueven las filas a mano.
//!
//! Cada párrafo se maqueta por separado para poder darle un ancho distinto
//! cuando una imagen o letra capital flota a su lado; después las filas se unen en una sola
//! `Galley`, que es lo que consume el `TextEdit`.

use super::md;
use crate::{
    document::{parse_resource_line, split_marker, PAGE_BREAK},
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

thread_local! {
    static ACTIVE: std::cell::Cell<Option<(usize, usize)>> = const { std::cell::Cell::new(None) };
    static DECOS: std::cell::RefCell<Vec<Deco>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Rango (chars) del cursor/selección: esas líneas muestran las marcas markdown
/// atenuadas; el resto se ve renderizado. `None` = todo renderizado.
pub fn set_active_chars(r: Option<(usize, usize)>) {
    ACTIVE.with(|a| a.set(r));
}

/// Decoraciones markdown de la última maquetación (líneas, viñetas, barras).
pub fn take_decos() -> Vec<Deco> {
    DECOS.with(|d| std::mem::take(&mut *d.borrow_mut()))
}

#[derive(Clone, Copy, Debug)]
pub enum Deco {
    Rule { ch: usize },
    Quote { start: usize, end: usize, depth: u8, step: f32 },
    Bullet { ch: usize, radius: f32 },
    HLine { ch: usize, below: bool, x0: f32, x1: f32 },
}

fn push(job: &mut LayoutJob, r: Range<usize>, format: TextFormat, lead: f32) {
    if r.is_empty() {
        return;
    }
    job.sections.push(LayoutSection {
        leading_space: lead,
        byte_range: r,
        format,
    });
}

/// Secciones de texto con marcas en línea. `ghost` = rango de la letra capital
/// (se dibuja aparte). Devuelve si consumió la capital.
#[allow(clippy::too_many_arguments)]
fn push_inline(
    job: &mut LayoutJob,
    off: usize,
    s: &str,
    base: &TextFormat,
    mark: &TextFormat,
    apply: &dyn Fn(&TextFormat, md::Style) -> TextFormat,
    mut lead: f32,
    ghost: Option<Range<usize>>,
) -> bool {
    let mut used = false;
    let mut sec = |job: &mut LayoutJob, r: Range<usize>, f: TextFormat| {
        if !r.is_empty() {
            push(job, r, f, std::mem::take(&mut lead));
        }
    };
    for p in md::inline(s) {
        let r = off + p.range.start..off + p.range.end;
        if p.marker {
            sec(job, r, mark.clone());
            continue;
        }
        let fmt = apply(base, p.style);
        match &ghost {
            Some(g) if !used && r.start <= g.start && g.end <= r.end => {
                used = true;
                let mut gf = fmt.clone();
                gf.color = Color32::TRANSPARENT;
                sec(job, r.start..g.start, fmt.clone());
                sec(job, g.clone(), gf);
                sec(job, g.end..r.end, fmt);
            }
            _ => sec(job, r, fmt),
        }
    }
    used
}

/// Negrita sintética: duplica, corrida `dx`, los triángulos con el color marca.
fn embolden(rows: &mut [Row], tag: Color32, ink: Color32, dx: f32) {
    for row in rows {
        let mesh = &mut row.visuals.mesh;
        let base = mesh.vertices.len() as u32;
        let mut extra_v = Vec::new();
        let mut extra_i = Vec::new();
        for tri in mesh.indices.chunks_exact(3) {
            if tri.iter().all(|&i| mesh.vertices[i as usize].color == tag) {
                for &i in tri {
                    let mut v = mesh.vertices[i as usize];
                    v.pos.x += dx;
                    v.color = ink;
                    extra_i.push(base + extra_v.len() as u32);
                    extra_v.push(v);
                }
            }
        }
        if extra_v.is_empty() {
            continue;
        }
        for v in &mut mesh.vertices {
            if v.color == tag {
                v.color = ink;
            }
        }
        mesh.vertices.extend(extra_v);
        mesh.indices.extend(extra_i);
    }
}

/// Pinta las decoraciones markdown sobre la galley ya dibujada.
pub fn paint_md_decos(
    ui: &Ui,
    galley: &Galley,
    origin: Pos2,
    decos: &[Deco],
    ink: Color32,
    text_w: f32,
) {
    if decos.is_empty() {
        return;
    }
    let p = ui.painter();
    let faint = ink.gamma_multiply(0.35);
    let r = |c: usize| {
        galley
            .pos_from_ccursor(egui::text::CCursor::new(c))
            .translate(origin.to_vec2())
    };
    for d in decos {
        match *d {
            Deco::Rule { ch } => {
                let y = r(ch).center().y;
                p.hline(origin.x..=origin.x + text_w, y, Stroke::new(1.2_f32, faint));
            }
            Deco::Quote { start, end, depth, step } => {
                let (top, bot) = (r(start).top(), r(end).bottom());
                for k in 0..depth {
                    let x = origin.x + k as f32 * step + step * 0.2;
                    p.rect_filled(
                        Rect::from_min_max(pos2(x, top), pos2(x + 3.0, bot)),
                        1.0,
                        ink.gamma_multiply(0.3),
                    );
                }
            }
            Deco::Bullet { ch, radius } => {
                let (a, b) = (r(ch), r(ch + 1));
                let c = pos2((a.left() + b.left()) * 0.5, a.center().y);
                p.circle_filled(c, radius, ink);
            }
            Deco::HLine { ch, below, x0, x1 } => {
                let rr = r(ch);
                let y = if below { rr.bottom() } else { rr.top() };
                p.hline(origin.x + x0..=origin.x + x1, y, Stroke::new(1.0_f32, faint));
            }
        }
    }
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
    let fake_bold = bold == font;
    let bold_tag = Color32::from_rgba_premultiplied(ink.r() ^ 1, ink.g(), ink.b(), ink.a());
    let hide = TextFormat {
        font_id: FontId::new(0.5, font.family.clone()),
        color: Color32::TRANSPARENT,
        ..Default::default()
    };
    let dim = |base: &TextFormat| TextFormat {
        color: ink.gamma_multiply(0.3),
        background: Color32::TRANSPARENT,
        ..base.clone()
    };
    let apply = |base: &TextFormat, st: md::Style| {
        let mut t = base.clone();
        if st.bold {
            t.font_id = FontId::new(base.font_id.size, bold.family.clone());
            if fake_bold && t.color == ink {
                t.color = bold_tag;
            }
        }
        if st.italic {
            t.italics = true;
        }
        if st.underline {
            t.underline = Stroke::new(line_w, ink);
        }
        if st.strike {
            t.strikethrough = Stroke::new(line_w, ink);
        }
        if st.code {
            t.font_id = FontId::monospace(base.font_id.size * 0.9);
            t.background = ink.gamma_multiply(0.08);
            if t.color == bold_tag {
                t.color = ink;
            }
        }
        t
    };
    let heading_base = |level: u8| {
        // El tamaño de cada título es fijo; solo lo escala el zoom de la vista.
        let zoom = font.size / crate::document::TEXT_SIZE;
        let size = crate::document::heading_size(level) * zoom;
        TextFormat {
            line_height: Some(size * f.line_spacing),
            extra_letter_spacing: f.letter_spacing * zoom,
            font_id: FontId::new(size, bold.family.clone()),
            color: if fake_bold { bold_tag } else { ink },
            ..Default::default()
        }
    };
    let quote_base = TextFormat {
        color: ink.gamma_multiply(0.8),
        ..style.clone()
    };
    let header_base = apply(&style, md::Style { bold: true, ..Default::default() });
    let step = font.size * 1.1;
    let pad = font.size * 0.5;
    let measure =
        |s: &str, fid: FontId| ui.fonts(|fo| fo.layout_no_wrap(s.to_owned(), fid, ink).size().x);
    let pipe_w = measure("|", font.clone());
    let pipe_fmt = TextFormat {
        color: ink.gamma_multiply(0.35),
        ..style.clone()
    };

    let active = ACTIVE.with(|a| a.get());
    let mut decos: Vec<Deco> = Vec::new();

    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let infos: Vec<md::Prefix> = lines
        .iter()
        .map(|l| md::prefix(split_marker(l.trim_end_matches('\n')).1))
        .collect();
    let mut char_starts = Vec::with_capacity(lines.len());
    let mut line_active = Vec::with_capacity(lines.len());
    {
        let mut c = 0usize;
        for l in &lines {
            let body_chars = l.trim_end_matches('\n').chars().count();
            char_starts.push(c);
            line_active.push(active.is_some_and(|(a, b)| a <= c + body_chars && b >= c));
            c += l.chars().count();
        }
    }

    struct TableInfo {
        col_x: Vec<f32>,
        width: f32,
        cells_w: Vec<Vec<f32>>,
        first: usize,
        header: bool,
    }
    let is_table = |b: md::Block| matches!(b, md::Block::Table | md::Block::TableSep);
    let mut table_of: Vec<Option<usize>> = vec![None; lines.len()];
    let mut tables: Vec<TableInfo> = Vec::new();
    let mut li = 0usize;
    while li < lines.len() {
        if !is_table(infos[li].block) {
            li += 1;
            continue;
        }
        let j0 = li;
        while li < lines.len() && is_table(infos[li].block) {
            li += 1;
        }
        let any_active = (j0..li).any(|k| line_active[k]);
        for k in j0..li {
            line_active[k] = any_active;
        }
        if any_active {
            continue;
        }
        let header = li - j0 >= 2 && infos[j0 + 1].block == md::Block::TableSep;
        let mut maxw: Vec<f32> = Vec::new();
        let mut cells_w = Vec::new();
        for k in j0..li {
            let rest = split_marker(lines[k].trim_end_matches('\n')).1;
            let mut ws = Vec::new();
            if infos[k].block == md::Block::Table {
                let fid = if header && k == j0 {
                    header_base.font_id.clone()
                } else {
                    font.clone()
                };
                for (ci, c) in md::table_cells(rest).into_iter().enumerate() {
                    let w = measure(&md::plain(&rest[c]), fid.clone());
                    if maxw.len() <= ci {
                        maxw.push(0.0);
                    }
                    maxw[ci] = maxw[ci].max(w);
                    ws.push(w);
                }
            }
            cells_w.push(ws);
        }
        let mut col_x = vec![0.0f32];
        for w in &maxw {
            let last = *col_x.last().unwrap_or(&0.0);
            col_x.push(last + pipe_w + 2.0 * pad + w);
        }
        let width = col_x.last().copied().unwrap_or(0.0) + pipe_w;
        for k in j0..li {
            table_of[k] = Some(tables.len());
        }
        tables.push(TableInfo { col_x, width, cells_w, first: j0, header });
    }

    let mut paragraphs: Vec<Paragraph> = Vec::new();
    let mut byte_cursor = 0usize;
    let mut cap_hidden = false;

    for (pi_line, line) in lines.iter().copied().enumerate() {
        let line_start_byte = byte_cursor;
        byte_cursor += line.len();

        let body = line.trim_end_matches('\n');
        let (marker, rest) = split_marker(body);
        let page_break = body.trim() == PAGE_BREAK;
        let resource =
            parse_resource_line(body).map(|(alt, file)| (alt.to_owned(), file.to_owned()));
        let is_special = page_break || resource.is_some();
        let info = infos[pi_line];
        let block = if is_special { md::Block::Plain } else { info.block };
        let act = line_active[pi_line];
        let cs = char_starts[pi_line];
        let char_at = |b: usize| cs + body[..b.min(body.len())].chars().count();
        let mut align = marker.unwrap_or(f.alignment);
        if matches!(block, md::Block::Table | md::Block::TableSep | md::Block::Rule) {
            align = Alignment::Left;
        }

        let has_dc_here = !cap_hidden
            && pi_line == 0
            && drop_cap
                .as_ref()
                .and_then(|dc| dc.char_byte_range.as_ref())
                .is_some_and(|r| r.start >= line_start_byte && r.end <= line_start_byte + line.len());

        let indent = f.auto_indent
            && !is_special
            && block == md::Block::Plain
            && !has_dc_here
            && matches!(align, Alignment::Left | Alignment::Justify)
            && !rest.is_empty()
            && !rest.starts_with(char::is_whitespace);
        let leading = if indent {
            f.paragraph_indent * m.scale
        } else {
            0.0
        };

        let rest_start = body.len() - rest.len();
        let rest_end = body.len();
        let end = line.len();
        let r0 = rest_start;

        let mut job = LayoutJob {
            text: line.to_owned(),
            ..Default::default()
        };
        job.wrap.max_width = m.text_w;

        let base: TextFormat = match block {
            md::Block::Heading(l) => heading_base(l),
            md::Block::Quote(_) => quote_base.clone(),
            _ => style.clone(),
        };
        let mark = if act { dim(&base) } else { hide.clone() };
        let mut newline_fmt = style.clone();
        if let md::Block::Heading(_) = block {
            newline_fmt = dim(&base);
        }

        if is_special {
            push(&mut job, 0..rest_end, hidden_line.clone(), 0.0);
            newline_fmt = hidden_line.clone();
        } else {
            push(
                &mut job,
                0..rest_start,
                if act { faded.clone() } else { hide.clone() },
                0.0,
            );
            match block {
                md::Block::Heading(_) | md::Block::Quote(_) => {
                    let mk = (r0 + info.marker).min(rest_end);
                    push(&mut job, r0..mk, mark.clone(), 0.0);
                    let lead = match block {
                        md::Block::Quote(d) if !act => d as f32 * step,
                        _ => 0.0,
                    };
                    push_inline(&mut job, mk, &body[mk..rest_end], &base, &mark, &apply, lead, None);
                    if let md::Block::Quote(d) = block {
                        if !act {
                            decos.push(Deco::Quote {
                                start: char_at(r0),
                                end: char_at(rest_end),
                                depth: d,
                                step,
                            });
                        }
                    }
                }
                md::Block::Rule => {
                    if act {
                        push(&mut job, r0..rest_end, dim(&base), 0.0);
                    } else {
                        push(&mut job, r0..rest_end, hide.clone(), 0.0);
                        decos.push(Deco::Rule { ch: char_at(r0) });
                    }
                }
                md::Block::Bullet { indent: lvl } | md::Block::Ordered { indent: lvl } => {
                    let sp = r0 + info.lead;
                    let mk = (r0 + info.marker).min(rest_end);
                    let lead_px = (lvl as f32 + 0.6) * step;
                    if act {
                        push(&mut job, r0..mk, mark.clone(), 0.0);
                    } else {
                        push(&mut job, r0..sp, hide.clone(), 0.0);
                        if matches!(block, md::Block::Bullet { .. }) {
                            let mut ghost = base.clone();
                            ghost.color = Color32::TRANSPARENT;
                            push(&mut job, sp..mk, ghost, lead_px);
                            decos.push(Deco::Bullet {
                                ch: char_at(sp),
                                radius: font.size * 0.13,
                            });
                        } else {
                            push(&mut job, sp..mk, base.clone(), lead_px);
                        }
                    }
                    push_inline(&mut job, mk, &body[mk..rest_end], &base, &mark, &apply, 0.0, None);
                }
                md::Block::Table | md::Block::TableSep => match table_of[pi_line] {
                    None => {
                        push_inline(&mut job, r0, rest, &base, &mark, &apply, 0.0, None);
                    }
                    Some(ti) => {
                        let tb = &tables[ti];
                        let row_i = pi_line - tb.first;
                        if block == md::Block::TableSep {
                            push(&mut job, r0..rest_end, hidden_line.clone(), 0.0);
                            newline_fmt = hidden_line.clone();
                            decos.push(Deco::HLine {
                                ch: char_at(r0),
                                below: false,
                                x0: 0.0,
                                x1: tb.width,
                            });
                        } else {
                            let cbase = if tb.header && row_i == 0 {
                                header_base.clone()
                            } else {
                                base.clone()
                            };
                            let ws = &tb.cells_w[row_i];
                            let ps = md::pipes(rest);
                            let mut cur = 0.0f32;
                            let emit_cell =
                                |job: &mut LayoutJob, cur: &mut f32, a: usize, b: usize, ci: usize| {
                                    let seg = &rest[a..b];
                                    let ts = seg.len() - seg.trim_start().len();
                                    let te = seg.trim_end().len();
                                    if te <= ts {
                                        push(job, r0 + a..r0 + b, hide.clone(), 0.0);
                                        return;
                                    }
                                    push(job, r0 + a..r0 + a + ts, hide.clone(), 0.0);
                                    push_inline(
                                        job,
                                        r0 + a + ts,
                                        &seg[ts..te],
                                        &cbase,
                                        &hide,
                                        &apply,
                                        pad,
                                        None,
                                    );
                                    *cur += pad + ws.get(ci).copied().unwrap_or(0.0);
                                    push(job, r0 + a + te..r0 + b, hide.clone(), 0.0);
                                };
                            let mut last = 0usize;
                            for (j, &p) in ps.iter().enumerate() {
                                if j == 0 {
                                    push(&mut job, r0..r0 + p, hide.clone(), 0.0);
                                } else {
                                    emit_cell(&mut job, &mut cur, last, p, j - 1);
                                }
                                let x = tb.col_x.get(j).copied().unwrap_or(cur).max(cur);
                                push(&mut job, r0 + p..r0 + p + 1, pipe_fmt.clone(), x - cur);
                                cur = x + pipe_w;
                                last = p + 1;
                            }
                            if last < rest.len() {
                                emit_cell(&mut job, &mut cur, last, rest.len(), ps.len().saturating_sub(1));
                            }
                            if row_i == 0 {
                                decos.push(Deco::HLine { ch: char_at(r0), below: false, x0: 0.0, x1: tb.width });
                            }
                            decos.push(Deco::HLine { ch: char_at(r0), below: true, x0: 0.0, x1: tb.width });
                        }
                    }
                },
                md::Block::Plain => {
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
                    if push_inline(&mut job, r0, rest, &base, &mark, &apply, 0.0, dc_local_range) {
                        cap_hidden = true;
                    }
                }
            }
        }
        push(&mut job, rest_end..end, newline_fmt, 0.0);
        if leading > 0.0 {
            if let Some(s0) = job.sections.first_mut() {
                s0.leading_space += leading;
            }
        }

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
    if fake_bold {
        embolden(&mut rows, bold_tag, ink, (font.size * 0.045).max(0.35));
    }
    DECOS.with(|d| *d.borrow_mut() = decos);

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
                let font = f.font_id(&[], crate::document::TEXT_SIZE);
                let bold = f.bold_font_id(&[], crate::document::TEXT_SIZE);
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
                let font = f.font_id(&[], crate::document::TEXT_SIZE);
                let bold = f.bold_font_id(&[], crate::document::TEXT_SIZE);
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