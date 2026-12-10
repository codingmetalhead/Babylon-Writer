//! Rejilla con todas las páginas del documento, en orden de lectura:
//! de izquierda a derecha y de arriba abajo.
//!
//! Rendimiento: el maquetado completo del documento y el recorte por página
//! se calculan una sola vez (caché invalidada al editar o cambiar el formato).
//! Solo se dibujan las cartas visibles, con una vista previa corta y galleys
//! reutilizados. El hover no relayoutea ni pide repintado continuo.

use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use super::layout::{self, PAGE_GAP};
use crate::{
    document::{
        heading_level, heading_size, split_marker, Document, PAGE_BREAK, TEXT_SIZE,
    },
    i18n::Language,
    settings::{PageFormat, ViewMode, ViewSettings},
    theme::color,
};
use eframe::egui::{
    self,
    epaint::text::{LayoutJob, LayoutSection, TextFormat},
    Color32, FontFamily, FontId, Frame, Galley, Margin, RichText, Sense, Stroke, StrokeKind, Vec2,
};

const GALLEY_CACHE_MAX: usize = 96;

struct CachedPage {
    text: String,
    content_hash: u64,
    heading_sig: u32,
}

struct GridCache {
    text_hash: u64,
    format: Option<PageFormat>,
    font: Option<FontId>,
    bold: Option<FontId>,
    pages: Vec<CachedPage>,
    /// (page, content_hash, width_bits, height_bits, ink, heading_sig)
    galleys: HashMap<(usize, u64, u32, u32, u32, u32), Arc<Galley>>,
}

impl GridCache {
    fn empty() -> Self {
        Self {
            text_hash: 0,
            format: None,
            font: None,
            bold: None,
            pages: Vec::new(),
            galleys: HashMap::new(),
        }
    }
}

thread_local! {
    static CACHE: RefCell<GridCache> = RefCell::new(GridCache::empty());
}

pub fn show(ctx: &egui::Context, doc: &mut Document, view: &mut ViewSettings) {
    let lang = view.language;
    let theme = view.theme;
    let bg = crate::theme::color_a(
        theme.editor,
        view.surface_alpha(crate::settings::Surface::Editor),
    );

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
    let (sheet, ink) = view.paper_colors();
    let paper = crate::theme::color_a(
        [sheet.r(), sheet.g(), sheet.b()],
        view.surface_alpha(crate::settings::Surface::Paper),
    );
    let font = format.font_id(&view.font_names, TEXT_SIZE);
    let bold = format.bold_font_id(&view.font_names, TEXT_SIZE);
    let heading_family = bold.family.clone();

    let count = ensure_pages(ui, doc, &format, metrics, font, bold, ink);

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
    let gap_x = 14.0;
    let gap_y = 16.0;
    let card_w = ((ui.available_width() - 24.0) / 4.5).clamp(110.0, 185.0);
    let card_h = card_w * aspect;
    let row_h = card_h + 20.0;
    let cols = ((ui.available_width() + gap_x) / (card_w + gap_x))
        .floor()
        .max(1.0) as usize;
    let rows = count.div_ceil(cols).max(1);

    ui.spacing_mut().item_spacing = Vec2::new(gap_x, gap_y);
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show_rows(ui, row_h, rows, |ui, row_range| {
            for row in row_range {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(gap_x, gap_y);
                    for col in 0..cols {
                        let index = row * cols + col;
                        if index >= count {
                            break;
                        }
                        page_card(ui, index, card_w, card_h, view, paper, ink, heading_family.clone());
                    }
                });
            }
        });
}

/// Recalcula el recorte por página solo si cambió el texto o el formato.
fn ensure_pages(
    ui: &mut egui::Ui,
    doc: &Document,
    format: &PageFormat,
    metrics: layout::Metrics,
    font: FontId,
    bold: FontId,
    ink: Color32,
) -> usize {
    let text_hash = hash_text(&doc.text);
    let hit = CACHE.with(|c| {
        let c = c.borrow();
        c.text_hash == text_hash
            && c.format.as_ref() == Some(format)
            && c.font.as_ref() == Some(&font)
            && c.bold.as_ref() == Some(&bold)
    });
    if hit {
        return CACHE.with(|c| c.borrow().pages.len().max(1));
    }

    let res_dir = doc.resources_dir();
    layout::set_active_chars(None);
    let (galley, count, _, _) = layout::layout(
        ui,
        &doc.text,
        format,
        metrics,
        font.clone(),
        bold.clone(),
        ink,
        Some(&res_dir),
        0,
        None,
        None,
    );
    let stride = metrics.page_h + PAGE_GAP;
    let raw = split_pages(&galley, &doc.text, count, stride);
    let pages: Vec<CachedPage> = raw
        .into_iter()
        .map(|text| CachedPage {
            content_hash: hash_text(&text),
            heading_sig: preview_heading_sig(&text),
            text,
        })
        .collect();
    let n = pages.len().max(1);
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        c.text_hash = text_hash;
        c.format = Some(format.clone());
        c.font = Some(font);
        c.bold = Some(bold);
        c.pages = pages;
        c.galleys.clear();
    });
    n
}

/// Divide el texto por páginas usando las filas reales del maquetado: cada
/// fila ya está colocada en su página (`page * stride + usado`), así que los
/// saltos automáticos, los `===`, las imágenes y el espacio entre páginas se
/// respetan sin buscar posiciones intermedias. Solo corre al invalidar.
fn split_pages(galley: &Galley, text: &str, count: usize, stride: f32) -> Vec<String> {
    let total = text.chars().count();
    let n = count.max(1);
    let mut pages = vec![String::new(); n];
    if total == 0 {
        return pages;
    }
    let mut starts: Vec<Option<usize>> = vec![None; n];
    let mut pos = 0usize;
    for row in &galley.rows {
        let page = if stride > 1.0 {
            (row.rect.min.y / stride).floor().max(0.0) as usize
        } else {
            0
        };
        if page < n && starts[page].is_none() {
            starts[page] = Some(pos);
        }
        pos += row.char_count_including_newline();
    }
    let starts = page_starts(&starts, total.min(pos));
    let mut byte_at: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    byte_at.push(text.len());
    for p in 0..n {
        let a = starts[p];
        let b = starts.get(p + 1).copied().unwrap_or(total).max(a);
        pages[p] = text[byte_at[a]..byte_at[b]].to_owned();
    }
    pages
}

/// Completa las páginas sin filas (por ejemplo entre dos `===`) con el inicio
/// de la próxima página con texto, para que queden vacías y no roben contenido.
fn page_starts(observed: &[Option<usize>], total: usize) -> Vec<usize> {
    let mut starts = observed.to_vec();
    let mut next = total;
    for slot in starts.iter_mut().rev() {
        match *slot {
            Some(s) => {
                let s = s.min(next);
                *slot = Some(s);
                next = s;
            }
            None => *slot = Some(next),
        }
    }
    starts.into_iter().map(|s| s.unwrap_or(total)).collect()
}

fn hash_text(s: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// Firma de los niveles de título en la vista previa, para la clave de caché (MET-47).
fn preview_heading_sig(text: &str) -> u32 {
    let mut sig = 0u32;
    for (i, line) in text.split('\n').take(16).enumerate() {
        let rest = split_marker(line).1;
        if let Some(level) = heading_level(rest) {
            sig |= (u32::from(level) & 0b11) << (i * 2);
        }
    }
    sig
}

/// Maqueta el texto completo de la página y reduce el tamaño de letra hasta
/// que entra entero en la miniatura. Así la tarjeta muestra todas las líneas
/// de la página, no solo las primeras.
fn fit_preview_galley(
    ui: &egui::Ui,
    text: &str,
    max_font: f32,
    ink: Color32,
    width: f32,
    height: f32,
    heading_family: FontFamily,
) -> Arc<Galley> {
    let target = height.max(1.0);
    let layout = |size: f32| {
        ui.fonts(|f| {
            f.layout_job(preview_job(
                text,
                size,
                ink,
                width,
                heading_family.clone(),
            ))
        })
    };
    let top = layout(max_font);
    if top.rect.height() <= target {
        return top;
    }
    let mut lo = 1.5_f32;
    let mut best = layout(lo);
    if best.rect.height() > target {
        return best;
    }
    let mut hi = max_font;
    for _ in 0..8 {
        let mid = (lo + hi) * 0.5;
        let galley = layout(mid);
        if galley.rect.height() <= target {
            lo = mid;
            best = galley;
        } else {
            hi = mid;
        }
    }
    best
}

fn preview_job(text: &str, font_sz: f32, ink: Color32, width: f32, heading_family: FontFamily) -> LayoutJob {
    use super::md;
    let mut job = LayoutJob {
        text: text.to_owned(),
        ..Default::default()
    };
    job.wrap.max_width = width;
    let body = TextFormat {
        font_id: FontId::proportional(font_sz),
        color: ink,
        ..Default::default()
    };
    let hide = TextFormat {
        font_id: FontId::proportional(0.5),
        color: Color32::TRANSPARENT,
        ..Default::default()
    };
    let push = |job: &mut LayoutJob, r: std::ops::Range<usize>, format: TextFormat| {
        if !r.is_empty() {
            job.sections.push(LayoutSection { leading_space: 0.0, byte_range: r, format });
        }
    };
    let mut byte = 0usize;
    for line in text.split_inclusive('\n') {
        let start = byte;
        byte += line.len();
        let end = start + line.len();
        let body_line = line.trim_end_matches('\n');
        if body_line.trim() == PAGE_BREAK {
            push(&mut job, start..end, hide.clone());
            continue;
        }
        let rest = split_marker(body_line).1;
        let rs = start + (body_line.len() - rest.len());
        let re = start + body_line.len();
        let info = md::prefix(rest);
        let base = match info.block {
            md::Block::Heading(l) => TextFormat {
                font_id: FontId::new(
                    font_sz * (heading_size(l) / TEXT_SIZE),
                    heading_family.clone(),
                ),
                ..body.clone()
            },
            _ => body.clone(),
        };
        push(&mut job, start..rs, hide.clone());
        let from = match info.block {
            md::Block::Rule | md::Block::TableSep => {
                push(&mut job, rs..re, hide.clone());
                re
            }
            md::Block::Heading(_) | md::Block::Quote(_) => {
                let mk = (rs + info.marker).min(re);
                push(&mut job, rs..mk, hide.clone());
                mk
            }
            _ => rs,
        };
        for p in md::inline(&text[from..re]) {
            let r = from + p.range.start..from + p.range.end;
            if p.marker {
                push(&mut job, r, hide.clone());
            } else {
                let mut f = base.clone();
                f.italics = p.style.italic;
                if p.style.bold {
                    f.font_id = FontId::new(f.font_id.size, heading_family.clone());
                }
                push(&mut job, r, f);
            }
        }
        push(&mut job, re..end, base);
    }
    if job.sections.is_empty() {
        job.sections.push(LayoutSection {
            leading_space: 0.0,
            byte_range: 0..text.len(),
            format: body,
        });
    }
    job
}

fn page_card(
    ui: &mut egui::Ui,
    index: usize,
    w: f32,
    h: f32,
    view: &mut ViewSettings,
    paper: Color32,
    ink: Color32,
    heading_family: FontFamily,
) {
    let theme = view.theme;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h + 20.0), Sense::click());
    let card = egui::Rect::from_min_size(rect.min, Vec2::new(w, h));
    let painter = ui.painter();

    painter.rect_filled(
        card.translate(Vec2::new(1.5, 3.0)),
        3.0,
        Color32::from_black_alpha(26),
    );
    painter.rect_filled(card, 3.0, paper);
    let hovered = resp.hovered();
    let border = if hovered {
        color(theme.accent)
    } else {
        color(theme.border).gamma_multiply(0.7)
    };
    painter.rect_stroke(
        card,
        3.0,
        Stroke::new(if hovered { 1.6_f32 } else { 1.0_f32 }, border),
        StrokeKind::Inside,
    );

    let pad = (w * 0.075).clamp(5.0, 10.0);
    let inner = card.shrink(pad);
    let base_sz = (w * 0.055).clamp(5.5, 8.0);
    let width = inner.width().max(1.0);
    let height = inner.height().max(1.0);
    let preview_ink = ink.gamma_multiply(0.85);

    let (content_hash, is_empty, heading_sig) = CACHE.with(|c| {
        let c = c.borrow();
        c.pages
            .get(index)
            .map(|p| (p.content_hash, p.text.trim().is_empty(), p.heading_sig))
            .unwrap_or((0, true, 0))
    });

    if !is_empty {
        let width_bits = width.to_bits();
        let height_bits = height.to_bits();
        let ink_key = u32::from_le_bytes(preview_ink.to_array());
        let key = (
            index,
            content_hash,
            width_bits,
            height_bits,
            ink_key,
            heading_sig,
        );
        let cached = CACHE.with(|c| c.borrow().galleys.get(&key).cloned());
        let galley = if let Some(g) = cached {
            g
        } else {
            let text = CACHE.with(|c| {
                c.borrow()
                    .pages
                    .get(index)
                    .map(|p| p.text.clone())
                    .unwrap_or_default()
            });
            let g = fit_preview_galley(
                ui,
                &text,
                base_sz,
                preview_ink,
                width,
                height,
                heading_family,
            );
            CACHE.with(|c| {
                let mut c = c.borrow_mut();
                if c.galleys.len() >= GALLEY_CACHE_MAX {
                    c.galleys.clear();
                }
                c.galleys.insert(key, g.clone());
            });
            g
        };
        let clipped = painter.with_clip_rect(inner);
        clipped.galley(inner.min, galley, ink);
    }

    let word = match view.language {
        Language::Spanish | Language::Portuguese => "Página",
        Language::English => "Page",
    };
    painter.text(
        egui::pos2(rect.center().x, card.bottom() + 10.0),
        egui::Align2::CENTER_CENTER,
        format!("{word} {}", index + 1),
        FontId::proportional(10.5),
        if hovered {
            color(theme.text)
        } else {
            color(theme.muted)
        },
    );

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        view.view_mode = ViewMode::Workspace;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blank_pages_do_not_steal_text() {
        // Página 1 en blanco entre la 0 y la 2; la 3 también queda en blanco.
        let starts = page_starts(&[Some(0), None, Some(500), None], 1000);
        assert_eq!(starts, vec![0, 500, 500, 1000]);
        let ranges: Vec<(usize, usize)> = (0..starts.len())
            .map(|p| (starts[p], starts.get(p + 1).copied().unwrap_or(1000)))
            .collect();
        assert_eq!(ranges, vec![(0, 500), (500, 500), (500, 1000), (1000, 1000)]);
    }
}
