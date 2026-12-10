use super::{
    layout::{self, Metrics, PAGE_GAP},
    Insert,
};
use crate::{
    document::{
        parse_resource_line, split_marker, Document, Inline, PAGE_BREAK, PAGE_DESC_SIZE,
        PAGE_TITLE_SIZE, TEXT_SIZE,
    },
    settings::{Alignment, ImagePlacement, StickyNote, ViewSettings, WorkbenchSection, PX_PER_MM},
};
use eframe::egui::{
    self,
    text::{CCursor, CCursorRange},
    Color32, Context, FontId, Galley, Id, Margin, Painter, Rect, Sense, Stroke, StrokeKind,
    TextEdit, UiBuilder,
};
use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
    ops::Range,
    sync::Arc,
    time::Instant,
};

/// Holgura alrededor del texto para que el editor no recorte las letras
/// que sobresalen un poco del margen (cursivas, comillas, espaciado entre letras).
const PAD: i8 = 12;

/// Margen vertical máximo de respiro arriba y abajo para que la hoja no toque los bordes.
const VERTICAL_BREATHING_MARGIN: f32 = 72.0;

/// Margen horizontal máximo de respiro a los lados de la hoja.
const HORIZONTAL_BREATHING_MARGIN: f32 = 64.0;

#[derive(Default, Clone)]
struct ChapterMeta {
    title: String,
    subtitle: String,
}

struct PageZones {
    title_rect: Rect,    // 1. Parte más alta: título
    subtitle_rect: Rect, // 2. Debajo del título: subtítulo / descripción
    canvas_rect: Rect,   // 3. Canvas principal del texto
    footer_rect: Rect,   // 4. Pie de página
}

fn is_page_break_line(s: &str) -> bool {
    s.trim() == PAGE_BREAK
}

fn chapter_indices_by_page(text: &str, total_pages: usize) -> HashMap<usize, usize> {
    let lines: Vec<&str> = text.split('\n').collect();
    let total_lines = lines.len().max(1);
    let pages_f = total_pages.max(1) as f32;
    let mut map = HashMap::new();
    let mut chapter_num = 0usize;

    for (line_idx, line) in lines.iter().enumerate() {
        let body = split_marker(line).1.trim_start();
        if body.starts_with("# ") && !body.starts_with("## ") {
            let approx_page =
                (((line_idx as f32) / (total_lines as f32)) * pages_f).floor() as usize;
            let page = approx_page.min(total_pages.saturating_sub(1));
            map.entry(page).or_insert(chapter_num);
            chapter_num += 1;
        }
    }

    map
}

fn compute_zones(
    rect: Rect,
    m: Metrics,
    has_chapter_header: bool,
    show_subtitle: bool,
    show_footer: bool,
) -> PageZones {
    let inner_left = rect.min.x + m.left;
    let inner_right = (rect.min.x + m.left + m.text_w).min(rect.right());
    let inner_w = (inner_right - inner_left).max(1.0);

    let text_top = rect.min.y + m.top;
    let text_bottom = (rect.min.y + m.top + m.text_h).min(rect.bottom());
    let bottom_space = (rect.bottom() - text_bottom).max(0.0);

    let band_h = (m.top * 0.42).max(20.0);
    let gap = (m.top * 0.08).max(4.0);
    let title_top = rect.top() + (m.top * 0.12).max(6.0);

    let title_rect = Rect::from_min_size(
        egui::pos2(inner_left, title_top),
        egui::vec2(inner_w, band_h),
    );
    let subtitle_rect = Rect::from_min_size(
        egui::pos2(inner_left, title_rect.bottom() + gap),
        egui::vec2(inner_w, band_h),
    );

    let footer_h = (bottom_space * 0.55).max(18.0);
    let footer_rect = Rect::from_min_size(
        egui::pos2(
            inner_left,
            rect.bottom() - footer_h - (bottom_space * 0.1).max(4.0),
        ),
        egui::vec2(inner_w, footer_h),
    );

    let canvas_top = if has_chapter_header {
        if show_subtitle {
            (subtitle_rect.bottom() + gap * 1.5).max(text_top)
        } else {
            (title_rect.bottom() + gap * 1.5).max(text_top)
        }
    } else {
        text_top
    };
    let canvas_bottom = if show_footer {
        (footer_rect.top() - gap).min(text_bottom)
    } else {
        text_bottom.max(canvas_top + 1.0)
    };
    let canvas_h = (canvas_bottom - canvas_top).max(1.0);

    let canvas_rect = Rect::from_min_size(
        egui::pos2(inner_left, canvas_top),
        egui::vec2(inner_w, canvas_h),
    );

    PageZones {
        title_rect,
        subtitle_rect,
        canvas_rect,
        footer_rect,
    }
}

fn first_letter_char(text: &str) -> Option<char> {
    let cleaned = split_marker(text.lines().next().unwrap_or("")).1;
    cleaned
        .chars()
        .find(|c| c.is_alphabetic() || c.is_numeric())
}

fn first_letter_byte_range(text: &str) -> Option<Range<usize>> {
    let first_line = text.split('\n').next().unwrap_or("");
    let (_, rest) = split_marker(first_line);
    let marker_len = first_line.len() - rest.len();
    for (idx, ch) in rest.char_indices() {
        if ch.is_alphabetic() || ch.is_numeric() {
            let start = marker_len + idx;
            let end = start + ch.len_utf8();
            return Some(start..end);
        }
    }
    None
}

fn editor_id(pane: usize) -> Id {
    Id::new(("editor_principal", pane))
}

/// ¿El usuario acaba de escribir un separador de palabra o de línea?
pub(crate) fn typed_word_boundary(ui: &egui::Ui) -> bool {
    ui.input(|i| {
        i.events.iter().any(|ev| match ev {
            egui::Event::Key {
                key,
                pressed: true,
                ..
            } => matches!(key, egui::Key::Enter | egui::Key::Space),
            egui::Event::Text(t) | egui::Event::Paste(t) => {
                t.chars().any(char::is_whitespace)
            }
            _ => false,
        })
    })
}

/// ¿El frame actual borra, corta o pega? Estos cambios no tienen un separador
/// de palabra que los marque, así que necesitan su propio punto de deshacer
/// inmediato para que Ctrl+Z no salte varias acciones atrás.
pub(crate) fn structural_edit(ui: &egui::Ui) -> bool {
    ui.input(|i| {
        i.events.iter().any(|ev| match ev {
            egui::Event::Key {
                key,
                pressed: true,
                ..
            } => matches!(key, egui::Key::Backspace | egui::Key::Delete),
            egui::Event::Cut | egui::Event::Paste(_) => true,
            _ => false,
        })
    })
}

/// ¿El frame actual es un Ctrl+Z / Ctrl+Y? En ese caso el texto cambió por el
/// propio deshacer y no hay que registrar otro punto encima.
pub(crate) fn is_undo_redo_frame(ui: &egui::Ui) -> bool {
    ui.input(|i| {
        i.events.iter().any(|ev| match ev {
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                let cmd = modifiers.command || modifiers.ctrl || modifiers.mac_cmd;
                cmd && matches!(key, egui::Key::Z | egui::Key::Y)
            }
            _ => false,
        })
    })
}

/// Ajusta el historial de un campo de texto: más pasos y una pausa mucho más
/// corta, para que Ctrl+Z funcione enseguida en lugar de esperar ~1 segundo.
pub(crate) fn configure_undoer(ctx: &Context, id: Id) {
    let flag = id.with("custom_undoer");
    if ctx.data(|d| d.get_temp::<bool>(flag)).unwrap_or(false) {
        return;
    }
    let Some(mut state) = TextEdit::load_state(ctx, id) else {
        return;
    };
    state.set_undoer(egui::util::undoer::Undoer::with_settings(
        egui::util::undoer::Settings {
            max_undos: 300,
            stable_time: 0.12,
            auto_save_interval: 4.0,
        },
    ));
    state.store(ctx, id);
    ctx.data_mut(|d| d.insert_temp(flag, true));
}

/// Crea un punto de deshacer en el estado actual. egui agrupa todo el texto
/// escrito sin pausas en un único paso; al marcar cada palabra/línea, Ctrl+Z
/// retrocede de a poco en lugar de borrar la frase completa.
pub(crate) fn push_undo_point(ctx: &Context, id: Id, text: &str) {
    let Some(mut state) = TextEdit::load_state(ctx, id) else {
        return;
    };
    let Some(range) = state.cursor.char_range() else {
        return;
    };
    let mut undoer = state.undoer();
    undoer.add_undo(&(range, text.to_owned()));
    state.set_undoer(undoer);
    state.store(ctx, id);
}

pub(crate) fn push_editor_undo_point(ctx: &Context, text: &str, pane: usize) {
    push_undo_point(ctx, editor_id(pane), text);
}

/// Rehace un paso del historial del editor (Ctrl+Y / Ctrl+Shift+Z).
pub(crate) fn try_editor_redo(ctx: &Context, doc: &mut Document, pane: usize) -> bool {
    let id = editor_id(pane);
    let Some(mut state) = TextEdit::load_state(ctx, id) else {
        return false;
    };
    let range = state
        .cursor
        .char_range()
        .unwrap_or_else(|| CCursorRange::two(CCursor::new(0), CCursor::new(0)));
    let current = (range, doc.text.clone());
    let mut undoer = state.undoer();
    let Some((new_range, new_text)) = undoer.redo(&current).cloned() else {
        state.set_undoer(undoer);
        state.store(ctx, id);
        return false;
    };
    state.set_undoer(undoer);
    state.cursor.set_char_range(Some(new_range));
    state.store(ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
    doc.text = new_text;
    doc.dirty = true;
    true
}

/// Carga (y cachea) la imagen destacada de la hoja.
#[cfg(not(target_arch = "wasm32"))]
fn illustration_texture(ctx: &Context, path: &std::path::Path) -> Option<egui::TextureHandle> {
    let id = egui::Id::new(("page_illustration", path.to_string_lossy().to_string()));
    if let Some(tex) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(tex);
    }
    let dyn_img = image::open(path).ok()?;
    let img = dyn_img.thumbnail(1024, 1024).to_rgba8();
    let (w, h) = img.dimensions();
    let color_img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &img);
    let tex = ctx.load_texture(
        format!("page_illustration_{}", path.display()),
        color_img,
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

/// Geometría de la imagen destacada. La posición exacta la decide el maquetador
/// a partir del párrafo anclado; aquí solo se calculan el tamaño y la textura.
struct IllustrationGeom {
    full_page: bool,
    texture: Option<egui::TextureHandle>,
    spec: Option<layout::IllustrationSpec>,
}

impl IllustrationGeom {
    fn none() -> Self {
        Self {
            full_page: false,
            texture: None,
            spec: None,
        }
    }
}

fn illustration_geometry(
    ctx: &Context,
    format: &crate::settings::PageFormat,
    anchor: Option<crate::settings::ImageAnchor>,
    m: Metrics,
    res_dir: &std::path::Path,
) -> IllustrationGeom {
    let Some(file) = format.illustration.as_deref() else {
        return IllustrationGeom::none();
    };
    let full_page = format.image_placement.is_full_page();
    let anchor = match anchor {
        Some(a) => Some(a),
        None if !full_page && format.image_placement != ImagePlacement::None => {
            Some(crate::settings::ImageAnchor {
                paragraph: 0,
                line: 0,
                right: true,
            })
        }
        None => None,
    };
    if !full_page && anchor.is_none() {
        return IllustrationGeom::none();
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (ctx, res_dir, file);

    #[cfg(not(target_arch = "wasm32"))]
    let texture = illustration_texture(ctx, &res_dir.join(file));
    #[cfg(target_arch = "wasm32")]
    let texture: Option<egui::TextureHandle> = None;

    let Some(texture) = texture else {
        return IllustrationGeom::none();
    };
    let size = texture.size_vec2();
    if size.x <= 0.0 || size.y <= 0.0 {
        return IllustrationGeom::none();
    }
    let aspect = size.y / size.x;

    if full_page {
        return IllustrationGeom {
            full_page: true,
            texture: Some(texture),
            spec: None,
        };
    }

    let pct = (format.image_scale / 100.0).clamp(0.15, 0.7);
    let max_h = (m.text_h * 0.75).max(24.0);
    let mut w = (m.text_w * pct).max(40.0);
    let mut h = w * aspect;
    if h > max_h {
        h = max_h;
        w = h / aspect;
    }
    w = w.min((m.text_w * 0.7).max(40.0));

    let anchor = anchor.expect("ancla comprobada arriba");
    let gap = 5.0 * m.scale / PX_PER_MM;
    IllustrationGeom {
        full_page: false,
        texture: Some(texture),
        spec: Some(layout::IllustrationSpec {
            paragraph: anchor.paragraph,
            line: anchor.line,
            right: anchor.right,
            w,
            h,
            gap,
        }),
    }
}

/// Mapa estable de filas: párrafo, línea visual y rectángulo.
fn row_map(galley: &eframe::egui::Galley) -> Vec<(usize, usize, Rect)> {
    let mut out = Vec::with_capacity(galley.rows.len());
    let mut paragraph = 0usize;
    let mut line = 0usize;
    for row in &galley.rows {
        out.push((paragraph, line, row.rect));
        if row.ends_with_newline {
            paragraph += 1;
            line = 0;
        } else {
            line += 1;
        }
    }
    out
}

/// Párrafo y fila más cercanos a una altura, usando un mapa fijo para que el
/// ancla no oscile mientras el texto se reacomoda.
fn anchor_from_rows(rows: &[(usize, usize, Rect)], y: f32) -> (usize, usize) {
    let mut best = (f32::MAX, 0usize, 0usize);
    for &(paragraph, line, rect) in rows {
        let d = if y < rect.top() {
            rect.top() - y
        } else if y > rect.bottom() {
            y - rect.bottom()
        } else {
            0.0
        };
        if d < best.0 {
            best = (d, paragraph, line);
        }
    }
    (best.1, best.2)
}

/// Rectángulos (en coordenadas de la galley) del subrayado de un rango de
/// caracteres. Los saltos de línea no generan subrayado.
fn underline_segments(galley: &eframe::egui::Galley, start: usize, end: usize) -> Vec<Rect> {
    let mut out = Vec::new();
    if end <= start {
        return out;
    }
    let mut idx = 0usize;
    for row in &galley.rows {
        let row_len = row.glyphs.len();
        let row_start = idx;
        let row_end = idx + row_len;
        let s = start.max(row_start);
        let e = end.min(row_end);
        if e > s && !row.glyphs.is_empty() {
            let x0 = row.glyphs[s - row_start].pos.x;
            let x1 = row.glyphs[e - row_start - 1].max_x();
            let y = row.rect.bottom() - 1.0;
            out.push(Rect::from_min_max(
                egui::pos2(x0, y - 2.0),
                egui::pos2(x1.max(x0), y + 1.5),
            ));
        }
        idx = row_end + usize::from(row.ends_with_newline);
        if idx >= end {
            break;
        }
    }
    out
}

/// Rango de caracteres que cubre el comentario. Si el texto cambió y el rango
/// guardado ya no coincide, se busca la cita dentro del documento.
fn note_char_range(text: &str, note: &StickyNote) -> Option<(usize, usize)> {
    crate::ui::notes::resolve_anchor(text, note)
}

/// Dibuja la textura cubriendo por completo `rect` (recorta lo que sobra).
fn paint_cover(painter: &Painter, texture: &egui::TextureHandle, rect: Rect) {
    let size = texture.size_vec2();
    if size.x <= 0.0 || size.y <= 0.0 || rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let scale = (rect.width() / size.x).max(rect.height() / size.y);
    let draw = size * scale;
    let dx = (draw.x - rect.width()) / (2.0 * draw.x);
    let dy = (draw.y - rect.height()) / (2.0 * draw.y);
    let uv = Rect::from_min_max(egui::pos2(dx, dy), egui::pos2(1.0 - dx, 1.0 - dy));
    painter.image(texture.id(), rect, uv, Color32::WHITE);
}

/// Selección actual en posiciones de carácter (inicio, fin).
pub(crate) fn selection(ctx: &Context, text: &str, pane: usize) -> (usize, usize) {
    let len = text.chars().count();
    TextEdit::load_state(ctx, editor_id(pane))
        .and_then(|s| s.cursor.char_range())
        .map(|r| {
            let (a, b) = (r.primary.index.min(len), r.secondary.index.min(len));
            (a.min(b), a.max(b))
        })
        .unwrap_or((len, len))
}

/// Última selección no vacía del panel. El clic derecho colapsa la selección
/// del `TextEdit`; la guardamos para no perderla al abrir el menú.
fn last_selection(ctx: &Context, pane: usize) -> Option<(usize, usize)> {
    ctx.data(|d| d.get_temp::<(usize, usize)>(Id::new(("last_selection", pane))))
}

fn store_last_selection(ctx: &Context, pane: usize, sel: (usize, usize)) {
    ctx.data_mut(|d| d.insert_temp(Id::new(("last_selection", pane)), sel));
}

fn clear_last_selection(ctx: &Context, pane: usize) {
    ctx.data_mut(|d| d.remove_temp::<(usize, usize)>(Id::new(("last_selection", pane))));
}

/// Si el puntero está sobre un papelito, el menú contextual de la hoja no debe
/// abrirse (deja el clic derecho para la nota).
fn notes_hovered(ctx: &Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(Id::new("sticky_note_hover")).unwrap_or(false))
}

/// Selección efectiva: la actual o, si el clic derecho la colapsó, la última
/// que hubo en el panel.
fn effective_selection(ctx: &Context, text: &str, pane: usize) -> (usize, usize) {
    let sel = selection(ctx, text, pane);
    if sel.0 != sel.1 {
        sel
    } else {
        let len = text.chars().count();
        last_selection(ctx, pane)
            .map(|(a, b)| (a.min(len), b.min(len)))
            .unwrap_or(sel)
    }
}

pub(crate) fn set_selection(ctx: &Context, start: usize, end: usize, pane: usize) {
    let id = editor_id(pane);
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(start),
        CCursor::new(end),
    )));
    state.store(ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
}

pub(crate) fn byte_at(text: &str, char_index: usize) -> usize {
    text.char_indices()
        .nth(char_index)
        .map_or(text.len(), |(b, _)| b)
}

/// Inserta un recurso en la posición seleccionada, dejando líneas libres antes y después
/// para seguir escribiendo o insertando más recursos con Enter.
fn insert_resource_at_selection(ctx: &Context, doc: &mut Document, snippet: &str, pane: usize) {
    let (start, end) = selection(ctx, &doc.text, pane);
    let (a, b) = (byte_at(&doc.text, start), byte_at(&doc.text, end));

    let before_nl = a == 0 || doc.text[..a].ends_with('\n');
    let after_nl = b == doc.text.len() || doc.text[b..].starts_with('\n');

    let prefix = if before_nl { "" } else { "\n" };
    let suffix = if after_nl { "\n" } else { "" };
    let full = format!("{prefix}{snippet}{suffix}");
    let new_cursor = start + full.chars().count();

    doc.text.replace_range(a..b, &full);
    doc.dirty = true;
    set_selection(ctx, new_cursor, new_cursor, pane);
}

/// Si el cursor está sobre una línea de recurso y se pulsa Backspace o Delete,
/// elimina la línea completa del recurso sin mostrar su ruta.
fn handle_resource_line_deletion(ctx: &Context, doc: &mut Document, pane: usize) -> bool {
    let backspace = ctx.input(|i| i.key_pressed(egui::Key::Backspace));
    let delete = ctx.input(|i| i.key_pressed(egui::Key::Delete));
    if !backspace && !delete {
        return false;
    }

    let (start, end) = selection(ctx, &doc.text, pane);
    let (a, b) = (byte_at(&doc.text, start), byte_at(&doc.text, end));

    let mut line_start = doc.text[..a].rfind('\n').map_or(0, |idx| idx + 1);
    let mut line_end = doc.text[b..]
        .find('\n')
        .map_or(doc.text.len(), |idx| b + idx);

    if backspace && a == b && a == line_start && line_start > 0 {
        let prev_end = line_start - 1;
        let prev_start = doc.text[..prev_end].rfind('\n').map_or(0, |idx| idx + 1);
        if parse_resource_line(&doc.text[prev_start..prev_end]).is_some() {
            line_start = prev_start;
            line_end = prev_end;
        }
    }

    if parse_resource_line(&doc.text[line_start..line_end]).is_none() {
        return false;
    }

    let remove_start = if line_start > 0 {
        line_start - 1
    } else {
        line_start
    };
    let remove_end = if line_end < doc.text.len() && doc.text[line_end..].starts_with('\n') {
        if line_start == 0 {
            line_end + 1
        } else {
            line_end
        }
    } else {
        line_end
    };

    let new_cursor = doc.text[..remove_start].chars().count();
    doc.text.replace_range(remove_start..remove_end, "");
    doc.dirty = true;
    ctx.input_mut(|i| {
        i.events.retain(|ev| {
            !matches!(
                ev,
                egui::Event::Key {
                    key: egui::Key::Backspace | egui::Key::Delete,
                    ..
                }
            )
        });
    });
    set_selection(ctx, new_cursor, new_cursor, pane);
    true
}

/// Inserta un símbolo en el cursor. Las comillas envuelven la selección.
pub fn insert(ctx: &Context, doc: &mut Document, what: Insert, pane: usize) {
    let (start, end) = selection(ctx, &doc.text, pane);
    let (a, b) = (byte_at(&doc.text, start), byte_at(&doc.text, end));
    let selected = doc.text[a..b].to_owned();
    let at_line_start = a == 0 || doc.text[..a].ends_with('\n');
    let nl = if at_line_start { "" } else { "\n" };

    let wrap = |open: &str, close: &str| {
        (
            format!("{open}{selected}{close}"),
            open.chars().count() + selected.chars().count(),
        )
    };
    let plain = |s: String| {
        let n = s.chars().count();
        (s, n)
    };
    let (new, cursor) = match what {
        Insert::Dash => plain("—".into()),
        Insert::Ellipsis => plain("…".into()),
        Insert::Quotes => wrap("「", "」"),
        Insert::DoubleQuotes => wrap("『", "』"),
        Insert::Angles => wrap("«", "»"),
        Insert::SceneBreak => plain(format!("{nl}\n:c:◇ ◇ ◇\n\n")),
        Insert::PageBreak => plain(format!("{nl}{PAGE_BREAK}\n")),
    };
    doc.text.replace_range(a..b, &new);
    doc.dirty = true;
    set_selection(ctx, start + cursor, start + cursor, pane);
    if matches!(what, Insert::PageBreak) {
        // El TextEdit no se entera de los cambios hechos por código, así que no
        // desplaza la vista por su cuenta: pedimos bajar a la hoja nueva.
        ctx.data_mut(|d| d.insert_temp(scroll_to_caret_id(pane), true));
    }
}

/// Pone o quita un estilo (negrita, cursiva, subrayado, tachado) en la selección.
/// Sin selección, deja el cursor entre dos marcas para escribir ya con ese estilo.
/// Cada línea se envuelve por separado porque los estilos se reinician al saltar de línea.
pub fn toggle_style(ctx: &Context, doc: &mut Document, style: Inline, pane: usize) {
    let tok = style.token();
    let tl = tok.chars().count();
    let (start, end) = selection(ctx, &doc.text, pane);
    let (a, b) = (byte_at(&doc.text, start), byte_at(&doc.text, end));

    if start == end {
        doc.text.insert_str(a, &format!("{tok}{tok}"));
        doc.dirty = true;
        set_selection(ctx, start + tl, start + tl, pane);
        return;
    }

    let selected = doc.text[a..b].to_owned();
    if !selected.contains('\n') && doc.text[..a].ends_with(tok) && doc.text[b..].starts_with(tok) {
        doc.text.replace_range(b..b + tok.len(), "");
        doc.text.replace_range(a - tok.len()..a, "");
        doc.dirty = true;
        set_selection(ctx, start - tl, end - tl, pane);
        return;
    }

    let wrapped = |s: &str| s.len() >= 2 * tok.len() && s.starts_with(tok) && s.ends_with(tok);
    let segs: Vec<&str> = selected.split('\n').collect();
    let non_empty = || segs.iter().filter(|s| !s.is_empty());
    let unwrap = non_empty().count() > 0 && non_empty().all(|s| wrapped(s));
    let new = segs
        .iter()
        .map(|s| {
            if s.is_empty() {
                String::new()
            } else if unwrap {
                s[tok.len()..s.len() - tok.len()].to_owned()
            } else {
                format!("{tok}{s}{tok}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    let len = new.chars().count();
    doc.text.replace_range(a..b, &new);
    doc.dirty = true;
    set_selection(ctx, start, start + len, pane);
}

/// Cambia la alineación de los párrafos tocados por la selección.
/// Si ya tenían esa alineación, vuelven a la general.
pub fn align_paragraphs(ctx: &Context, doc: &mut Document, align: Alignment, pane: usize) {
    let (start, end) = selection(ctx, &doc.text, pane);
    let mut lines: Vec<String> = doc.text.split('\n').map(str::to_owned).collect();

    let mut pos = 0;
    let mut touched = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let line_end = pos + line.chars().count();
        if line_end >= start && pos <= end {
            touched.push(i);
        }
        pos = line_end + 1;
    }
    let all_same = touched
        .iter()
        .all(|&i| split_marker(&lines[i]).0 == Some(align));

    for &i in &touched {
        let body = split_marker(&lines[i]).1;
        if is_page_break_line(body) {
            continue;
        }
        let marker = if all_same || align == doc.format.alignment {
            ""
        } else {
            align.marker()
        };
        lines[i] = format!("{marker}{body}");
    }

    let last = touched.last().copied().unwrap_or(0);
    let cursor = lines[..=last]
        .iter()
        .map(|l| l.chars().count() + 1)
        .sum::<usize>()
        - 1;
    doc.text = lines.join("\n");
    doc.dirty = true;
    set_selection(ctx, cursor, cursor, pane);
}

fn draw_page_chrome(
    painter: &Painter,
    rect: Rect,
    zones: &PageZones,
    page: usize,
    total: usize,
    doc: &Document,
    view: &ViewSettings,
    has_chapter_header: bool,
    show_subtitle: bool,
    show_footer: bool,
) {
    let (paper, ink) = view.paper_colors();
    let sheet = crate::theme::color_a(
        [paper.r(), paper.g(), paper.b()],
        view.surface_alpha(crate::settings::Surface::Paper),
    );
    painter.rect_filled(rect, 2.0, sheet);

    let f = &doc.format;

    if view.show_margins {
        let guide = Stroke::new(1.0_f32, Color32::from_rgb(220, 20, 60).gamma_multiply(0.45));
        if has_chapter_header {
            painter.rect_stroke(zones.title_rect, 0.0, guide, StrokeKind::Inside);
            if show_subtitle {
                painter.rect_stroke(zones.subtitle_rect, 0.0, guide, StrokeKind::Inside);
            }
        }
        painter.rect_stroke(zones.canvas_rect, 0.0, guide, StrokeKind::Inside);
        if show_footer {
            painter.rect_stroke(zones.footer_rect, 0.0, guide, StrokeKind::Inside);
        }
    }

    let band_size = (TEXT_SIZE * 0.7 * view.zoom).max(9.0);
    let band_font = f.font_id(&view.font_names, band_size);
    let title = doc.title();

    if f.drop_cap && page == 0 {
        if let Some(ch) = first_letter_char(&doc.text) {
            let cap_size = (TEXT_SIZE * 2.8 * view.zoom).clamp(24.0, 140.0);
            let cap_font = f.bold_font_id(&view.font_names, cap_size);
            let cap_pos = zones.canvas_rect.min + egui::vec2(2.0 * view.zoom, 0.0);
            painter.text(
                cap_pos,
                egui::Align2::LEFT_TOP,
                ch.to_string(),
                cap_font,
                ink,
            );
        }
    }

    if show_footer {
        let footer_text = f
            .footer
            .replace("{pagina}", &(page + 1).to_string())
            .replace("{total}", &total.to_string())
            .replace("{titulo}", &title);
        if !footer_text.is_empty() {
            let (x, anchor) = match f.footer_align {
                Alignment::Left => (zones.footer_rect.left(), egui::Align2::LEFT_CENTER),
                Alignment::Right => (zones.footer_rect.right(), egui::Align2::RIGHT_CENTER),
                _ => (zones.footer_rect.center().x, egui::Align2::CENTER_CENTER),
            };
            painter.text(
                egui::pos2(x, zones.footer_rect.center().y),
                anchor,
                footer_text,
                band_font,
                ink.gamma_multiply(0.7),
            );
        }
    }
}

fn draw_editable_band(
    ui: &mut egui::Ui,
    rect: Rect,
    id: Id,
    text: &mut String,
    align: Alignment,
    font: egui::FontId,
    color: Color32,
    hint: &str,
    dirty: &mut bool,
) {
    let egui_align = match align {
        Alignment::Left => egui::Align::LEFT,
        Alignment::Right => egui::Align::RIGHT,
        Alignment::Center | Alignment::Justify => egui::Align::Center,
    };

    let resp = ui
        .allocate_new_ui(
            UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::centered_and_justified(
                    egui::Direction::LeftToRight,
                )),
            |ui| {
                ui.visuals_mut().text_cursor.stroke = Stroke::new(1.5_f32, color);
                let mut te = TextEdit::singleline(text)
                    .id(id)
                    .frame(false)
                    .font(font)
                    .text_color(color)
                    .horizontal_align(egui_align)
                    .desired_width(rect.width());
                if !hint.is_empty() {
                    te = te.hint_text(egui::RichText::new(hint).color(color.gamma_multiply(0.35)));
                }
                ui.add(te)
            },
        )
        .inner;

    configure_undoer(ui.ctx(), id);
    if resp.changed() {
        *dirty = true;
        if !is_undo_redo_frame(ui)
            && (typed_word_boundary(ui) || structural_edit(ui))
        {
            push_undo_point(ui.ctx(), id, text);
        }
    }
}

fn selected_resource_markdown(view: &ViewSettings) -> Option<String> {
    let idx = view.selected_resource?;
    view.resources.get(idx).map(|r| r.markdown_link())
}

fn draw_page_context_menu(
    ui: &mut egui::Ui,
    ctx: &Context,
    doc: &mut Document,
    pane: usize,
    resource_md: Option<&str>,
) {
    let (start, end) = effective_selection(ctx, &doc.text, pane);
    let has_sel = start != end;

    if ui.button("Copiar").clicked() {
        if has_sel {
            let (a, b) = (byte_at(&doc.text, start), byte_at(&doc.text, end));
            ctx.copy_text(doc.text[a..b].to_owned());
        }
        ui.close_menu();
    }

    if ui.button("Pegar").clicked() {
        if let Some(clip) = ctx.input(|i| {
            i.events.iter().find_map(|ev| match ev {
                egui::Event::Paste(s) => Some(s.clone()),
                _ => None,
            })
        }) {
            let (a, b) = (byte_at(&doc.text, start), byte_at(&doc.text, end));
            let added = clip.chars().count();
            doc.text.replace_range(a..b, &clip);
            doc.dirty = true;
            set_selection(ctx, start + added, start + added, pane);
        } else {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        ui.close_menu();
    }

    if ui.button("Seleccionar todo").clicked() {
        let total = doc.text.chars().count();
        set_selection(ctx, 0, total, pane);
        store_last_selection(ctx, pane, (0, total));
        ui.close_menu();
    }

    ui.separator();

    let can_insert_res = resource_md.is_some();
    let insert_btn = ui.add_enabled(can_insert_res, egui::Button::new("Insertar recurso"));
    if insert_btn.clicked() {
        if let Some(md) = resource_md {
            insert_resource_at_selection(ctx, doc, md, pane);
        }
        ui.close_menu();
    }
}

const PERF_LAYOUT_MS_ID: &str = "perf_layout_ms";

#[derive(Clone, Debug, PartialEq, Eq)]
struct EditorGalleyKey {
    text_hash: u64,
    format_hash: u64,
    zoom_bits: u32,
    font_hash: u64,
    /// Líneas con el cursor o la selección. Si falta, los marcadores markdown
    /// (`**`, `#`) y el caret quedan desfasados.
    active_lines: Option<(usize, usize)>,
    start_page: usize,
    ink: u32,
    illust_hash: u64,
    drop_hash: u64,
    res_dir_hash: u64,
}

#[derive(Clone)]
struct EditorGalleyCache {
    key: EditorGalleyKey,
    galley: Arc<Galley>,
    count: usize,
    resource_placements: Vec<layout::ResourcePlacement>,
    placed_image: Option<layout::PlacedImage>,
    decos: Vec<layout::Deco>,
}

fn hash_text(s: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

fn line_of_char(text: &str, ch: usize) -> usize {
    text.chars().take(ch).filter(|&c| c == '\n').count()
}

fn active_markdown_lines(text: &str, sel: Option<(usize, usize)>) -> Option<(usize, usize)> {
    let (a, b) = sel?;
    Some((line_of_char(text, a.min(b)), line_of_char(text, a.max(b))))
}

fn hash_font(font: &FontId) -> u64 {
    use eframe::egui::FontFamily;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    match &font.family {
        FontFamily::Name(n) => {
            0u8.hash(&mut h);
            n.hash(&mut h);
        }
        FontFamily::Proportional => 1u8.hash(&mut h),
        FontFamily::Monospace => 2u8.hash(&mut h),
    }
    font.size.to_bits().hash(&mut h);
    h.finish()
}

fn hash_format(f: &crate::settings::PageFormat) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    f.illustration.hash(&mut h);
    std::mem::discriminant(&f.image_placement).hash(&mut h);
    if let Some(a) = &f.image_anchor {
        a.paragraph.hash(&mut h);
        a.line.hash(&mut h);
        a.right.hash(&mut h);
    } else {
        u8::MAX.hash(&mut h);
    }
    f.image_scale.to_bits().hash(&mut h);
    f.width.to_bits().hash(&mut h);
    f.height.to_bits().hash(&mut h);
    f.margin_top.to_bits().hash(&mut h);
    f.margin_bottom.to_bits().hash(&mut h);
    f.margin_left.to_bits().hash(&mut h);
    f.margin_right.to_bits().hash(&mut h);
    f.font.hash(&mut h);
    f.line_spacing.to_bits().hash(&mut h);
    f.letter_spacing.to_bits().hash(&mut h);
    f.paragraph_indent.to_bits().hash(&mut h);
    f.auto_indent.hash(&mut h);
    f.drop_cap.hash(&mut h);
    std::mem::discriminant(&f.alignment).hash(&mut h);
    std::mem::discriminant(&f.valign).hash(&mut h);
    f.header.hash(&mut h);
    std::mem::discriminant(&f.header_align).hash(&mut h);
    f.subtitle.hash(&mut h);
    std::mem::discriminant(&f.subtitle_align).hash(&mut h);
    f.footer.hash(&mut h);
    std::mem::discriminant(&f.footer_align).hash(&mut h);
    f.header_on_first.hash(&mut h);
    h.finish()
}

fn hash_illustration(spec: Option<layout::IllustrationSpec>) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    if let Some(s) = spec {
        s.paragraph.hash(&mut h);
        s.line.hash(&mut h);
        s.right.hash(&mut h);
        s.w.to_bits().hash(&mut h);
        s.h.to_bits().hash(&mut h);
        s.gap.to_bits().hash(&mut h);
    }
    h.finish()
}

fn hash_drop_cap(spec: Option<&layout::DropCapSpec>) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    if let Some(s) = spec {
        s.w.to_bits().hash(&mut h);
        s.h.to_bits().hash(&mut h);
        s.gap.to_bits().hash(&mut h);
        s.char_byte_range.hash(&mut h);
    }
    h.finish()
}

fn ink_key(ink: Color32) -> u32 {
    u32::from_be_bytes([ink.r(), ink.g(), ink.b(), ink.a()])
}

fn add_layout_ms(ctx: &Context, ms: f32) {
    let id = Id::new(PERF_LAYOUT_MS_ID);
    ctx.data_mut(|d| {
        let prev = d.get_temp::<f32>(id).unwrap_or(0.0);
        d.insert_temp(id, prev + ms);
    });
}


#[derive(Clone, Copy)]
struct ZoomCaretAnchor {
    zoom_bits: u32,
    relative_y: f32,
    visible: bool,
}

fn zoom_anchor_id(pane: usize) -> Id {
    Id::new(("editor_zoom_anchor", pane))
}

fn zoom_pending_scroll_id(pane: usize) -> Id {
    Id::new(("editor_zoom_pending_scroll", pane))
}

fn page_stride_id(pane: usize) -> Id {
    Id::new(("editor_page_stride", pane))
}

fn page_nav_target_id(pane: usize) -> Id {
    Id::new(("editor_page_nav_target", pane))
}

fn scroll_to_caret_id(pane: usize) -> Id {
    Id::new(("editor_scroll_to_caret", pane))
}

/// Colapsa dos o más saltos de línea (con espacios o tabulaciones entre ellos)
/// en un solo salto. Devuelve el texto nuevo y, para cada límite de carácter
/// del original, su nuevo índice, para poder recolocar el caret.
pub(crate) fn collapse_blank_lines(text: &str) -> (String, Vec<usize>) {
    collapse_blank_lines_protected(text, None)
}

/// Igual que [`collapse_blank_lines`], pero deja intacto el hueco de líneas
/// vacías donde está el caret (y la línea que ese hueco introduce), para no
/// borrar el párrafo que el usuario acaba de abrir. Cuando el caret se va, el
/// hueco vuelve a colapsar en el siguiente chequeo.
pub(crate) fn collapse_blank_lines_protected(
    text: &str,
    protect: Option<usize>,
) -> (String, Vec<usize>) {
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    let mut map = vec![0usize; n + 1];
    let mut out = String::with_capacity(text.len());
    let mut out_len = 0usize;
    let mut i = 0usize;
    while i < n {
        if chars[i] == '\n' {
            let mut newlines = 1usize;
            let mut j = i + 1;
            loop {
                let mut k = j;
                while k < n && matches!(chars[k], ' ' | '\t' | '\r') {
                    k += 1;
                }
                if k < n && chars[k] == '\n' {
                    newlines += 1;
                    j = k + 1;
                } else {
                    break;
                }
            }
            // Línea siguiente al hueco: si el caret cae dentro o en ella, no
            // se colapsa todavía.
            let line_end = chars[j..]
                .iter()
                .position(|&c| c == '\n')
                .map(|k| j + k)
                .unwrap_or(n);
            let protected = protect.is_some_and(|p| p >= i && p <= line_end);
            if newlines >= 2 && !protected {
                map[i] = out_len;
                for slot in map.iter_mut().take(j + 1).skip(i + 1) {
                    *slot = out_len + 1;
                }
                out.push('\n');
                out_len += 1;
                i = j;
                continue;
            }
        }
        map[i] = out_len;
        out.push(chars[i]);
        out_len += 1;
        i += 1;
    }
    map[n] = out_len;
    (out, map)
}

/// Scroll vertical para dejar el caret a `relative_y` del viewport
/// (o centrado si no era visible). Queda clampado al rango válido.
fn zoom_anchor_scroll_offset(
    caret_content_y: f32,
    caret_h: f32,
    relative_y: f32,
    caret_was_visible: bool,
    viewport_h: f32,
    content_h: f32,
) -> f32 {
    let desired = if caret_was_visible {
        let rel = relative_y.clamp(0.0, (viewport_h - caret_h).max(0.0));
        caret_content_y - rel
    } else {
        caret_content_y + caret_h * 0.5 - viewport_h * 0.5
    };
    let max_off = (content_h - viewport_h).max(0.0);
    desired.clamp(0.0, max_off)
}

/// Dibuja las hojas del documento dentro de un `Ui` (un panel de la vista
/// dividida). Devuelve el número de páginas.
pub fn show_in(
    ui: &mut egui::Ui,
    doc: &mut Document,
    view: &mut ViewSettings,
    pane: usize,
) -> usize {
    let mut pages = 1;
    let ctx = ui.ctx().clone();
    // En modo concentración, Ctrl + Flecha arriba/abajo pasa a la hoja
    // anterior o siguiente. Solo actúa en el panel enfocado y consume la
    // tecla para que el editor de texto no la use para mover el cursor.
    let page_step = if view.focus_mode
        && pane
            == ctx
                .data(|d| d.get_temp::<usize>(Id::new("focused_pane")))
                .unwrap_or(0)
    {
        let down = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::ArrowDown));
        let up = ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::ArrowUp));
        if down {
            Some(1)
        } else if up {
            Some(-1)
        } else {
            None
        }
    } else {
        None
    };
    let show_subtitle = view.shows_subtitle();
    let show_footer = view.shows_footer();
    let res_dir = doc.resources_dir();
    let resource_md = selected_resource_markdown(view);

    let chapters_id = Id::new(("chapters_meta_store", pane));
    let mut chapters_store = ctx
        .data(|d| d.get_temp::<HashMap<usize, ChapterMeta>>(chapters_id))
        .unwrap_or_default();

    let pane_rect = ui.max_rect();
    ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));

    if ui.ui_contains_pointer() {
        let delta = ui.input(|i| i.zoom_delta());
        if (delta - 1.0).abs() > f32::EPSILON {
            view.zoom = (view.zoom * delta).clamp(0.2, 3.0);
            view.fit = false;
        }
    }

    let panel_h = ui.available_height().max(1.0);
    let panel_w = ui.available_width().max(1.0);

    let notes_rail = if view.show_notes_on_page && !view.sticky_notes.is_empty() {
        240.0
    } else {
        0.0
    };

    if view.fit {
        let natural_h = (doc.format.height * PX_PER_MM).max(1.0);
        let natural_w = (doc.format.width * PX_PER_MM).max(1.0);
        let v_margin = (panel_h * 0.08).clamp(16.0, VERTICAL_BREATHING_MARGIN);
        let h_margin = (panel_w * 0.14).clamp(28.0, HORIZONTAL_BREATHING_MARGIN);
        let avail_h = (panel_h - v_margin).max(60.0);
        let avail_w = (panel_w - h_margin - notes_rail).max(60.0);
        let zoom_h = avail_h / natural_h;
        let zoom_w = avail_w / natural_w;
        view.zoom = zoom_h.min(zoom_w).clamp(0.2, 3.0);
    }

    let pending_scroll = ctx
        .data_mut(|d| d.remove_temp::<f32>(zoom_pending_scroll_id(pane)));
    let mut scroll = egui::ScrollArea::both()
        .id_salt(("editor_scroll", pane))
        .auto_shrink([false, false])
        .max_width(panel_w)
        .max_height(panel_h);
    if let Some(offset) = pending_scroll {
        scroll = scroll.vertical_scroll_offset(offset);
    }
    let scroll_out = scroll.show(ui, |ui| {
            ui.set_min_size(egui::vec2(panel_w, panel_h));

            let format = view.effective_format(&doc.format);
            let m = Metrics::new(&format, view.zoom);
            ctx.data_mut(|d| d.insert_temp(page_stride_id(pane), m.page_h + PAGE_GAP));
            let (_, ink) = view.paper_colors();
            let size = TEXT_SIZE * view.zoom;
            let font = format.font_id(&view.font_names, size);
            let bold = format.bold_font_id(&view.font_names, size);
            let title_font = format.bold_font_id(
                &view.font_names,
                (PAGE_TITLE_SIZE * view.zoom).max(10.0),
            );
            let subtitle_font = format.font_id(
                &view.font_names,
                (PAGE_DESC_SIZE * view.zoom).max(9.0),
            );

            let _ = handle_resource_line_deletion(&ctx, doc, pane);

            let preview_id = Id::new(("illustration_preview", pane));
            let preview = ctx.data(|d| d.get_temp::<crate::settings::ImageAnchor>(preview_id));
            let anchor = preview.or(doc.format.image_anchor);
            let illustration = illustration_geometry(&ctx, &format, anchor, m, &res_dir);
            let start_page = usize::from(illustration.full_page);

            let drop_cap_spec = if format.drop_cap {
                first_letter_byte_range(&doc.text).map(|range| {
                    let cap_size = (TEXT_SIZE * 2.8 * view.zoom).clamp(24.0, 140.0);
                    let cap_h = cap_size * 1.15;
                    let cap_w = (cap_size * 0.72).max(16.0);
                    let gap = 6.0 * view.zoom;
                    layout::DropCapSpec {
                        w: cap_w,
                        h: cap_h,
                        gap,
                        char_byte_range: Some(range),
                    }
                })
            } else {
                None
            };

            let md_focus = ctx.memory(|mem| mem.has_focus(editor_id(pane)));
            let md_sel = md_focus.then(|| selection(&ctx, &doc.text, pane));
            layout::set_active_chars(md_sel);
            let cache_id = Id::new(("editor_galley_cache", pane));
            let key = EditorGalleyKey {
                text_hash: hash_text(&doc.text),
                format_hash: hash_format(&format),
                zoom_bits: view.zoom.to_bits(),
                font_hash: hash_font(&font) ^ hash_font(&bold),
                active_lines: active_markdown_lines(&doc.text, md_sel),
                start_page,
                ink: ink_key(ink),
                illust_hash: hash_illustration(illustration.spec),
                drop_hash: hash_drop_cap(drop_cap_spec.as_ref()),
                res_dir_hash: hash_text(&res_dir.to_string_lossy()),
            };
            let cached = ctx.data(|d| d.get_temp::<EditorGalleyCache>(cache_id));
            let (galley, count, resource_placements, placed_image, md_decos) =
                if let Some(hit) = cached.filter(|c| c.key == key) {
                    (
                        hit.galley,
                        hit.count,
                        hit.resource_placements,
                        hit.placed_image,
                        hit.decos,
                    )
                } else {
                    let t0 = Instant::now();
                    let (galley, count, resource_placements, placed_image) = layout::layout(
                        ui,
                        &doc.text,
                        &format,
                        m,
                        font.clone(),
                        bold.clone(),
                        ink,
                        Some(&res_dir),
                        start_page,
                        illustration.spec,
                        drop_cap_spec.clone(),
                    );
                    let md_decos = layout::take_decos();
                    add_layout_ms(&ctx, t0.elapsed().as_secs_f32() * 1000.0);
                    ctx.data_mut(|d| {
                        d.insert_temp(
                            cache_id,
                            EditorGalleyCache {
                                key: key.clone(),
                                galley: galley.clone(),
                                count,
                                resource_placements: resource_placements.clone(),
                                placed_image,
                                decos: md_decos.clone(),
                            },
                        );
                    });
                    (galley, count, resource_placements, placed_image, md_decos)
                };
            pages = count;

            // Si venimos de navegar de hoja con Ctrl+flecha, colapsamos la
            // selección y llevamos el cursor al inicio de la hoja nueva para
            // que las flechas normales continúen en la hoja visible.
            if let Some(target_page) =
                ctx.data_mut(|d| d.remove_temp::<usize>(page_nav_target_id(pane)))
            {
                let stride = m.page_h + PAGE_GAP;
                let pos = egui::vec2(0.0, target_page as f32 * stride + 1.0);
                let char_index = galley.cursor_from_pos(pos).ccursor.index;
                let total = doc.text.chars().count();
                let idx = char_index.min(total);
                clear_last_selection(&ctx, pane);
                set_selection(&ctx, idx, idx, pane);
                ctx.request_repaint();
            }

            // Los encabezados "# " del texto solo son capítulos en Historia. En las
            // demás secciones la banda de título edita el título del documento.
            let chapter_map = if view.active_section == Some(WorkbenchSection::Story) {
                chapter_indices_by_page(&doc.text, count)
            } else {
                Default::default()
            };
            let show_default_first = chapter_map.is_empty() && doc.format.header_on_first;

            let content_h = count as f32 * (m.page_h + PAGE_GAP) + PAGE_GAP;
            let y_offset = if content_h < panel_h {
                (panel_h - content_h) * 0.5
            } else {
                0.0
            };

            let area_size = egui::vec2(
                ui.available_width()
                    .max(m.page_w + 2.0 * PAGE_GAP + notes_rail),
                content_h.max(panel_h),
            );
            let (area, background) = ui.allocate_exact_size(area_size, Sense::click());
            let x = area.center().x - m.page_w / 2.0;
            let top_y = area.top() + y_offset;

            let first_rect =
                Rect::from_min_size(egui::pos2(x, top_y + PAGE_GAP), egui::vec2(m.page_w, m.page_h));
            let first_has_header = chapter_map.contains_key(&0) || show_default_first;
            let first_zones = compute_zones(
                first_rect,
                m,
                first_has_header,
                show_subtitle,
                show_footer,
            );
            let canvas_top_offset = (first_zones.canvas_rect.top() - first_rect.top()).max(0.0);
            let text_origin = egui::pos2(x + m.left, top_y + PAGE_GAP + canvas_top_offset);

            if !notes_hovered(&ctx) {
                background.context_menu(|ui| {
                    draw_page_context_menu(ui, &ctx, doc, pane, resource_md.as_deref());
                });
            }

            for page in 0..count {
                let y = top_y + PAGE_GAP + page as f32 * (m.page_h + PAGE_GAP);
                let rect = Rect::from_min_size(egui::pos2(x, y), egui::vec2(m.page_w, m.page_h));
                let has_chapter_header =
                    chapter_map.contains_key(&page) || (page == 0 && show_default_first);
                let zones =
                    compute_zones(rect, m, has_chapter_header, show_subtitle, show_footer);

                if ui.is_rect_visible(rect) {
                    draw_page_chrome(
                        ui.painter(),
                        rect,
                        &zones,
                        page,
                        count,
                        doc,
                        view,
                        has_chapter_header,
                        show_subtitle,
                        show_footer,
                    );

                    if has_chapter_header && !(illustration.full_page && page == 0) {
                        let dirty = &mut doc.dirty;
                        let tr = view.language.tr();
                        let title_hint = if page == 0 {
                            match view.active_section {
                                Some(WorkbenchSection::Characters) => tr.editor_character_title_hint,
                                Some(WorkbenchSection::Worldbuilding) => {
                                    tr.editor_world_title_hint
                                }
                                _ => tr.editor_title_hint,
                            }
                        } else {
                            ""
                        };
                        let sub_hint = if page == 0 {
                            tr.editor_subtitle_hint
                        } else {
                            ""
                        };

                        if let Some(&chap_idx) = chapter_map.get(&page) {
                            let entry = chapters_store.entry(chap_idx).or_default();

                            draw_editable_band(
                                ui,
                                zones.title_rect,
                                Id::new(("zone_title", pane, chap_idx)),
                                &mut entry.title,
                                doc.format.header_align,
                                title_font.clone(),
                                ink.gamma_multiply(0.85),
                                title_hint,
                                dirty,
                            );

                            if show_subtitle {
                                draw_editable_band(
                                    ui,
                                    zones.subtitle_rect,
                                    Id::new(("zone_subtitle", pane, chap_idx)),
                                    &mut entry.subtitle,
                                    doc.format.subtitle_align,
                                    subtitle_font.clone(),
                                    ink.gamma_multiply(0.68),
                                    sub_hint,
                                    dirty,
                                );
                            }
                        } else {
                            draw_editable_band(
                                ui,
                                zones.title_rect,
                                Id::new(("zone_title", pane, page)),
                                &mut doc.format.header,
                                doc.format.header_align,
                                title_font.clone(),
                                ink.gamma_multiply(0.85),
                                title_hint,
                                dirty,
                            );

                            // El nombre del elemento en el workbench sigue al título
                            // del documento mientras se escribe.
                            if let (Some(section), Some(idx)) =
                                (view.active_section, view.active_index)
                            {
                                match section {
                                    WorkbenchSection::Story => {
                                        if let Some(ch) = view.chapters.get_mut(idx) {
                                            if ch.title != doc.format.header {
                                                ch.title = doc.format.header.clone();
                                            }
                                        }
                                    }
                                    WorkbenchSection::Resources => {}
                                    _ => {
                                        if let Some(item) = view.entry_mut(section, idx) {
                                            if item.title != doc.format.header {
                                                item.title = doc.format.header.clone();
                                            }
                                        }
                                    }
                                }
                            }

                            if show_subtitle {
                                draw_editable_band(
                                    ui,
                                    zones.subtitle_rect,
                                    Id::new(("zone_subtitle", pane, page)),
                                    &mut doc.format.subtitle,
                                    doc.format.subtitle_align,
                                    subtitle_font.clone(),
                                    ink.gamma_multiply(0.68),
                                    sub_hint,
                                    dirty,
                                );
                            }
                        }
                    }
                }
            }

            // 3. Canvas principal donde va el texto del documento.
            let pad = PAD as f32;
            let page_canvas_h = first_zones.canvas_rect.height().max(1.0);
            let stride = m.page_h + PAGE_GAP;
            let total_canvas_h = (count.saturating_sub(1) as f32) * stride + page_canvas_h;
            let text_rect = Rect::from_min_size(
                egui::pos2(x + m.left - pad, top_y + PAGE_GAP + canvas_top_offset - pad),
                egui::vec2(m.text_w + 2.0 * pad, total_canvas_h + 2.0 * pad),
            );

            if ctx.memory(|m| m.has_focus(editor_id(pane)))
                && ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::A))
            {
                let total = doc.text.chars().count();
                set_selection(&ctx, 0, total, pane);
                store_last_selection(&ctx, pane, (0, total));
                ctx.input_mut(|i| {
                    i.events.retain(|ev| {
                        !matches!(
                            ev,
                            egui::Event::Key {
                                key: egui::Key::A,
                                pressed: true,
                                ..
                            }
                        )
                    });
                });
            }

            let layout_galley = galley.clone();
            let mut layouter = |ui: &egui::Ui, text: &str, _wrap: f32| {
                if hash_text(text) == key.text_hash {
                    layout_galley.clone()
                } else {
                    layout::set_active_chars(md_sel);
                    let t0 = Instant::now();
                    let g = layout::layout(
                        ui,
                        text,
                        &format,
                        m,
                        font.clone(),
                        bold.clone(),
                        ink,
                        Some(&res_dir),
                        start_page,
                        illustration.spec,
                        drop_cap_spec.clone(),
                    )
                    .0;
                    add_layout_ms(ui.ctx(), t0.elapsed().as_secs_f32() * 1000.0);
                    g
                }
            };
            let (response, caret_sample) = ui
                .allocate_new_ui(UiBuilder::new().max_rect(text_rect), |ui| {
                    ui.visuals_mut().text_cursor.stroke = Stroke::new(2.0_f32, ink);
                    let sel_before = selection(&ctx, &doc.text, pane);
                    if sel_before.0 != sel_before.1 {
                        store_last_selection(&ctx, pane, sel_before);
                    }
                    let te_out = TextEdit::multiline(&mut doc.text)
                        .id(editor_id(pane))
                        .frame(false)
                        .margin(Margin::symmetric(PAD, PAD))
                        .desired_width(m.text_w)
                        .lock_focus(!super::find::is_open(ui.ctx()))
                        .layouter(&mut layouter)
                        .show(ui);
                    // Colapsa las líneas vacías solo cuando el caret ya no está
                    // en ese hueco (ni en la línea que abre). Así, si el usuario
                    // pulsa Enter para escribir un párrafo nuevo, se respeta;
                    // al salir de ahí y quedar vacío, se limpia.
                    if view.collapse_blank_lines {
                        let (caret_a, _) = selection(&ctx, &doc.text, pane);
                        let sig = (doc.text.chars().count(), caret_a);
                        let sig_id = Id::new(("editor_collapse_sig", pane));
                        if ctx.data(|d| d.get_temp::<(usize, usize)>(sig_id)) != Some(sig) {
                            let (clean, map) =
                                collapse_blank_lines_protected(&doc.text, Some(caret_a));
                            if clean != doc.text {
                                let new_len = clean.chars().count();
                                let caret_new = map
                                    .get(caret_a)
                                    .copied()
                                    .unwrap_or(caret_a)
                                    .min(new_len);
                                doc.text = clean;
                                doc.dirty = true;
                                set_selection(&ctx, caret_new, caret_new, pane);
                                let sig = (new_len, caret_new);
                                ctx.data_mut(|d| d.insert_temp(sig_id, sig));
                            } else {
                                ctx.data_mut(|d| d.insert_temp(sig_id, sig));
                            }
                        }
                    }
                    let caret_sample = te_out.cursor_range.map(|range| {
                        let start = range.sorted_cursors()[0];
                        let rect = te_out.galley.pos_from_cursor(&start);
                        (te_out.galley_pos.y + rect.top(), rect.height())
                    });
                    let te_resp = te_out.response;
                    if ctx
                        .data_mut(|d| d.remove_temp::<bool>(scroll_to_caret_id(pane)))
                        .is_some()
                    {
                        if let Some(range) = te_out.cursor_range {
                            let start = range.sorted_cursors()[0];
                            let r = te_out.galley.pos_from_cursor(&start);
                            let rect = Rect::from_min_size(
                                te_out.galley_pos + r.min.to_vec2(),
                                r.size(),
                            );
                            ui.scroll_to_rect(rect.expand(12.0), Some(egui::Align::Center));
                        }
                    }
                    te_resp.context_menu(|ui| {
                        if notes_hovered(&ctx) {
                            return;
                        }
                        draw_page_context_menu(ui, &ctx, doc, pane, resource_md.as_deref());
                        let (start, end) = effective_selection(&ctx, &doc.text, pane);
                        if start != end && ui.button(view.language.tr().editor_comment).clicked() {
                            let (a, b) = (byte_at(&doc.text, start), byte_at(&doc.text, end));
                            let quote = doc.text[a..b].trim().to_owned();
                            if !quote.is_empty() {
                                let r = galley.pos_from_ccursor(CCursor::new(start));
                                let stride = m.page_h + PAGE_GAP;
                                let page = if stride > 1.0 {
                                    (r.center().y / stride).floor().max(0.0) as usize
                                } else {
                                    0
                                };
                                let page = page.min(count.saturating_sub(1));
                                let page_rel = r.center().y - page as f32 * stride;
                                let nx = (m.left + r.center().x) / m.page_w.max(1.0);
                                let ny = (m.top + page_rel) / m.page_h.max(1.0);
                                crate::ui::notes::add_comment(
                                    view, page, nx, ny, quote, start, end,
                                );
                                view.show_notes = true;
                            }
                            ui.close_menu();
                        }
                    });
                    (te_resp, caret_sample)
                })
                .inner;

            let sel_after = selection(&ctx, &doc.text, pane);
            if sel_after.0 == sel_after.1 {
                let secondary = ctx.input(|i| {
                    i.pointer.secondary_pressed() || i.pointer.secondary_clicked()
                });
                let primary =
                    ctx.input(|i| i.pointer.primary_pressed() || i.pointer.primary_clicked());
                if secondary {
                    if let Some((s, e)) = last_selection(&ctx, pane) {
                        let len = doc.text.chars().count();
                        set_selection(&ctx, s.min(len), e.min(len), pane);
                        ctx.request_repaint();
                    }
                } else if primary {
                    clear_last_selection(&ctx, pane);
                }
            }

            layout::paint_resource_images(ui, text_origin, m, &resource_placements, &res_dir);

            if let Some(texture) = &illustration.texture {
                if illustration.full_page {
                    let cover = Rect::from_min_size(
                        egui::pos2(x, top_y + PAGE_GAP),
                        egui::vec2(m.page_w, m.page_h),
                    );
                    paint_cover(ui.painter(), texture, cover);
                }
            }

            if let (Some(texture), Some(placed)) = (&illustration.texture, placed_image) {
                let stride = m.page_h + PAGE_GAP;
                let target = placed.rect.translate(egui::vec2(
                    text_origin.x,
                    text_origin.y + placed.page as f32 * stride,
                ));
                let resp = ui.interact(
                    target,
                    Id::new(("illustration_drag", pane)),
                    Sense::click_and_drag(),
                );

                let smooth_id = Id::new(("illustration_smooth", pane));
                let previous: Rect =
                    ctx.data(|d| d.get_temp::<Rect>(smooth_id)).unwrap_or(target);
                let draw_rect = if resp.dragged() {
                    let dt = ui.input(|i| i.stable_dt).clamp(0.001, 0.1);
                    let k = 1.0 - (-dt * 24.0).exp();
                    let lerp = |a: f32, b: f32| a + (b - a) * k;
                    let r = Rect::from_min_max(
                        egui::pos2(
                            lerp(previous.min.x, target.min.x),
                            lerp(previous.min.y, target.min.y),
                        ),
                        egui::pos2(
                            lerp(previous.max.x, target.max.x),
                            lerp(previous.max.y, target.max.y),
                        ),
                    );
                    let done = (r.min - target.min).length() < 0.3
                        && (r.max - target.max).length() < 0.3;
                    if !done {
                        ui.ctx().request_repaint();
                    }
                    r
                } else {
                    target
                };
                ctx.data_mut(|d| d.insert_temp(smooth_id, draw_rect));

                ui.painter().image(
                    texture.id(),
                    draw_rect,
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    Color32::WHITE,
                );

                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                if resp.hovered() || resp.dragged() {
                    let color = ui.visuals().selection.stroke.color;
                    let width = if resp.dragged() { 2.0 } else { 1.0 };
                    ui.painter().rect_stroke(
                        draw_rect,
                        3.0,
                        Stroke::new(width, color),
                        StrokeKind::Inside,
                    );
                }

                resp.context_menu(|ui| {
                    if ui
                        .button(view.language.tr().page_image_delete)
                        .clicked()
                    {
                        doc.format.illustration = None;
                        doc.format.image_anchor = None;
                        doc.format.image_placement = ImagePlacement::None;
                        doc.dirty = true;
                        ctx.data_mut(|d| {
                            d.remove::<crate::settings::ImageAnchor>(preview_id);
                        });
                        ui.close_menu();
                    }
                });

                let rows_id = Id::new(("illustration_rows", pane));
                let grab_id = Id::new(("illustration_grab", pane));
                if resp.drag_started() {
                    if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
                        ctx.data_mut(|d| d.insert_temp(grab_id, p - target.min));
                    }
                    ctx.data_mut(|d| d.insert_temp(rows_id, row_map(&galley)));
                }

                if resp.dragged() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                    if let Some(rows) =
                        ctx.data(|d| d.get_temp::<Vec<(usize, usize, Rect)>>(rows_id))
                    {
                        let offset = ctx
                            .data(|d| d.get_temp::<egui::Vec2>(grab_id))
                            .unwrap_or_default();
                        if let Some(p) = ui.input(|i| i.pointer.interact_pos()) {
                            let desired = p - offset;
                            let local_y = desired.y - text_origin.y;
                            let (paragraph, line) = anchor_from_rows(&rows, local_y);
                            let center_x =
                                (desired.x - text_origin.x) + placed.rect.width() * 0.5;
                            let right = center_x >= m.text_w * 0.5;
                            ctx.data_mut(|d| {
                                d.insert_temp(
                                    preview_id,
                                    crate::settings::ImageAnchor {
                                        paragraph,
                                        line,
                                        right,
                                    },
                                )
                            });
                        }
                    }
                }

                if resp.drag_stopped() {
                    if let Some(a) =
                        ctx.data(|d| d.get_temp::<crate::settings::ImageAnchor>(preview_id))
                    {
                        doc.format.image_anchor = Some(a);
                        doc.format.image_placement = ImagePlacement::Center;
                        doc.dirty = true;
                    }
                    ctx.data_mut(|d| {
                        d.remove::<crate::settings::ImageAnchor>(preview_id);
                        d.remove::<Vec<(usize, usize, Rect)>>(rows_id);
                        d.remove::<egui::Vec2>(grab_id);
                    });
                }
            }

            if view.show_notes_on_page {
                let section = view.active_section;
                let index = view.active_index;
                let notes: Vec<(u64, usize, usize)> = view
                    .sticky_notes
                    .iter()
                    .filter(|n| n.belongs_to(section, index) && !n.quote.trim().is_empty())
                    .filter_map(|n| {
                        note_char_range(&doc.text, n)
                            .map(|(s, e)| (n.id, s, e))
                            .filter(|&(_, s, e)| e > s)
                    })
                    .collect();

                let mut clicked_note: Option<u64> = None;
                for (id, start, end) in notes {
                    for (seg_i, seg) in underline_segments(&galley, start, end)
                        .into_iter()
                        .enumerate()
                    {
                        let full = seg.translate(text_origin.to_vec2());
                        let hit = Rect::from_min_max(
                            egui::pos2(full.left() - 2.0, full.top() - 2.0),
                            egui::pos2(full.right() + 2.0, full.bottom() + 4.0),
                        );
                        let resp = ui.interact(
                            hit,
                            Id::new(("note_underline", id, seg_i)),
                            Sense::click(),
                        );
                        let hovered = resp.hovered();
                        let ink = if hovered {
                            Color32::from_rgb(64, 88, 112)
                        } else {
                            Color32::from_rgb(108, 122, 138)
                        };
                        ui.painter().line_segment(
                            [
                                egui::pos2(full.left(), full.bottom() - 1.0),
                                egui::pos2(full.right(), full.bottom() - 1.0),
                            ],
                            Stroke::new(if hovered { 2.0_f32 } else { 1.3_f32 }, ink),
                        );
                        if hovered {
                            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                        }
                        if resp.clicked() {
                            clicked_note = Some(id);
                        }
                    }
                }

                if let Some(id) = clicked_note {
                    if let Some(pos) = view.sticky_notes.iter().position(|n| n.id == id) {
                        let d = view
                            .sticky_notes
                            .iter()
                            .map(|n| n.depth)
                            .fold(0.0_f32, f32::max)
                            + 1.0;
                        view.sticky_notes[pos].depth = d;
                        crate::ui::notes::set_selected(&ctx, id);
                        view.show_notes = true;
                        crate::ui::notes::request_jump_note(&ctx, id);
                        ctx.request_repaint();
                    }
                }
            }

            if view.show_notes_on_page {
                crate::ui::notes::paint_page_notes(
                    ui,
                    view,
                    x,
                    top_y,
                    m.page_w,
                    m.page_h,
                    PAGE_GAP,
                    count,
                    &doc.text,
                    &galley,
                    text_origin,
                );
            } else {
                ctx.data_mut(|d| d.insert_temp(Id::new("sticky_note_hover"), false));
            }

            if view.notes_placing {
                let resp = ui.interact(area, Id::new(("notes_place", pane)), Sense::click());
                if resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
                }
                if resp.clicked() {
                    if let Some(p) = resp.interact_pointer_pos() {
                        let stride_p = m.page_h + PAGE_GAP;
                        let rel = p.y - (top_y + PAGE_GAP);
                        if rel >= 0.0 {
                            let page = (rel / stride_p) as usize;
                            if page < count {
                                let page_top =
                                    top_y + PAGE_GAP + page as f32 * stride_p;
                                let nx = (p.x - x) / m.page_w;
                                let ny = (p.y - page_top) / m.page_h;
                                crate::ui::notes::add_note_at(view, page, nx, ny);
                                view.notes_placing = false;
                                ui.ctx().request_repaint();
                            }
                        }
                    }
                }
                let hint = view.language.tr().notes_placing_hint;
                ui.painter().text(
                    area.center_top() + egui::vec2(0.0, 18.0),
                    egui::Align2::CENTER_TOP,
                    hint,
                    egui::FontId::proportional(13.0),
                    Color32::from_rgb(40, 34, 28),
                );
            }

            handle_note_jump(ui, view, doc, pane, &galley, text_origin);
            layout::paint_md_decos(ui, &galley, text_origin, &md_decos, ink, m.text_w);
            paint_note_highlight(ui, &galley, text_origin, view.theme.accent);
            super::find::paint_highlights(ui, &galley, text_origin, view.theme.accent);
            super::find::scroll_current_into_view(ui, &galley, text_origin);

            configure_undoer(&ctx, editor_id(pane));
            if response.changed() {
                doc.dirty = true;
                // Punto inmediato al terminar una palabra o al borrar/pegar:
                // Ctrl+Z responde sin esperas y no fusiona dos acciones.
                if !is_undo_redo_frame(ui)
                    && (typed_word_boundary(ui) || structural_edit(ui))
                {
                    push_editor_undo_point(&ctx, &doc.text, pane);
                }
            }
            if background.clicked() {
                response.request_focus();
            }
            caret_sample
        });

    if let Some(dir) = page_step {
        let stride = ctx
            .data(|d| d.get_temp::<f32>(page_stride_id(pane)))
            .unwrap_or(0.0);
        if stride > 1.0 {
            let max_off = (scroll_out.content_size.y - scroll_out.inner_rect.height()).max(0.0);
            let last = pages.saturating_sub(1) as i32;
            let cur = ((scroll_out.state.offset.y - PAGE_GAP) / stride)
                .round()
                .max(0.0) as i32;
            let page = (cur + dir as i32).clamp(0, last) as usize;
            let target = (PAGE_GAP + page as f32 * stride).clamp(0.0, max_off);
            if (target - scroll_out.state.offset.y).abs() > 0.5 {
                ctx.data_mut(|d| d.insert_temp(page_nav_target_id(pane), page));
                ctx.data_mut(|d| d.insert_temp(zoom_pending_scroll_id(pane), target));
                ctx.request_repaint();
            }
        }
    }

    if !view.fit {
        if let Some((caret_screen_y, caret_h)) = scroll_out.inner {
            let viewport = scroll_out.inner_rect;
            let caret_content_y = caret_screen_y - viewport.top() + scroll_out.state.offset.y;
            let zoom_bits = view.zoom.to_bits();
            let prev = ctx.data(|d| d.get_temp::<ZoomCaretAnchor>(zoom_anchor_id(pane)));
            let zoom_changed = prev.is_some_and(|p| p.zoom_bits != zoom_bits);
            if zoom_changed {
                let prev = prev.unwrap();
                let next_off = zoom_anchor_scroll_offset(
                    caret_content_y,
                    caret_h,
                    prev.relative_y,
                    prev.visible,
                    viewport.height(),
                    scroll_out.content_size.y,
                );
                ctx.data_mut(|d| d.insert_temp(zoom_pending_scroll_id(pane), next_off));
                // Guardar también el ancla con el zoom nuevo. Antes no se
                // actualizaba y, al seguir viendo el zoom viejo, cada frame se
                // volvía a imponer este scroll: la cámara quedaba pegada al
                // caret y la rueda no movía la vista.
                let relative_y = caret_content_y - next_off;
                let visible = relative_y >= 0.0 && relative_y + caret_h <= viewport.height();
                ctx.data_mut(|d| {
                    d.insert_temp(
                        zoom_anchor_id(pane),
                        ZoomCaretAnchor {
                            zoom_bits,
                            relative_y,
                            visible,
                        },
                    );
                });
                ctx.request_repaint();
            } else {
                let relative_y = caret_screen_y - viewport.top();
                let visible = caret_screen_y < viewport.bottom()
                    && (caret_screen_y + caret_h) > viewport.top();
                ctx.data_mut(|d| {
                    d.insert_temp(
                        zoom_anchor_id(pane),
                        ZoomCaretAnchor {
                            zoom_bits,
                            relative_y,
                            visible,
                        },
                    );
                });
            }
        }
    }

    super::find::show_icon_and_panel(ui, view, doc, pane, pane_rect);

    ctx.data_mut(|d| d.insert_temp(chapters_id, chapters_store));
    pages
}


fn handle_note_jump(
    ui: &mut egui::Ui,
    view: &mut ViewSettings,
    doc: &mut Document,
    pane: usize,
    galley: &egui::Galley,
    text_origin: egui::Pos2,
) {
    let ctx = ui.ctx().clone();
    let Some(id) = crate::ui::notes::take_jump_note(&ctx) else {
        return;
    };
    view.show_notes = true;
    crate::ui::notes::set_selected(&ctx, id);
    let Some(note) = view.sticky_notes.iter().find(|n| n.id == id) else {
        return;
    };
    let Some((start, end)) = crate::ui::notes::resolve_anchor(&doc.text, note) else {
        return;
    };
    set_selection(&ctx, start, end, pane);
    crate::ui::notes::set_highlight(&ctx, start, end, 1.8);
    let origin = text_origin.to_vec2();
    let mut union: Option<Rect> = None;
    for seg in underline_segments(galley, start, end.max(start + 1)) {
        let r = seg.translate(origin);
        union = Some(match union {
            Some(prev) => prev.union(r),
            None => r,
        });
    }
    if let Some(rect) = union {
        ui.scroll_to_rect(rect.expand(28.0), Some(egui::Align::Center));
    }
}

fn paint_note_highlight(
    ui: &mut egui::Ui,
    galley: &egui::Galley,
    text_origin: egui::Pos2,
    accent: [u8; 3],
) {
    let Some((start, end)) = crate::ui::notes::current_highlight(ui.ctx()) else {
        return;
    };
    let fill = Color32::from_rgba_unmultiplied(accent[0], accent[1], accent[2], 110);
    let origin = text_origin.to_vec2();
    for seg in underline_segments(galley, start, end.max(start + 1)) {
        ui.painter()
            .rect_filled(seg.translate(origin).expand2(egui::vec2(2.0, 3.0)), 2.0, fill);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cache_key_includes_active_line() {
        let base = EditorGalleyKey {
            text_hash: 1,
            format_hash: 2,
            zoom_bits: 3,
            font_hash: 4,
            active_lines: Some((0, 0)),
            start_page: 0,
            ink: 0,
            illust_hash: 0,
            drop_hash: 0,
            res_dir_hash: 0,
        };
        let other = EditorGalleyKey {
            active_lines: Some((1, 1)),
            ..base.clone()
        };
        assert_ne!(base, other);
        assert_eq!(
            active_markdown_lines("hola\nmundo", Some((0, 1))),
            Some((0, 0))
        );
        assert_eq!(
            active_markdown_lines("hola\nmundo", Some((5, 6))),
            Some((1, 1))
        );
        assert_eq!(line_of_char("a\nb\nc", 4), 2);
    }

    #[test]
    fn zoom_anchor_keeps_relative_y() {
        let off = zoom_anchor_scroll_offset(400.0, 20.0, 100.0, true, 300.0, 2000.0);
        assert!((off - 300.0).abs() < f32::EPSILON);
    }

    #[test]
    fn zoom_anchor_centers_when_hidden() {
        let off = zoom_anchor_scroll_offset(800.0, 20.0, 0.0, false, 300.0, 2000.0);
        assert!((off - 660.0).abs() < 1e-4);
    }

    #[test]
    fn zoom_anchor_clamps_to_content() {
        assert_eq!(
            zoom_anchor_scroll_offset(50.0, 20.0, 200.0, true, 300.0, 400.0),
            0.0
        );
        assert_eq!(
            zoom_anchor_scroll_offset(2000.0, 20.0, 10.0, true, 300.0, 500.0),
            200.0
        );
    }

    #[test]
    fn collapse_removes_single_blank_line() {
        let (out, _) = collapse_blank_lines("párrafo uno\n\npárrafo dos");
        assert_eq!(out, "párrafo uno\npárrafo dos");
    }

    #[test]
    fn collapse_handles_extra_and_indented_blank_lines() {
        let (out, _) = collapse_blank_lines("a\n\n\nb\n   \n\t\nc");
        assert_eq!(out, "a\nb\nc");
    }

    #[test]
    fn collapse_keeps_text_without_blank_lines() {
        let src = "uno\ndos\ntres\n";
        let (out, map) = collapse_blank_lines(src);
        assert_eq!(out, src);
        assert_eq!(map.len(), src.chars().count() + 1);
        assert_eq!(map[0], 0);
    }

    #[test]
    fn collapse_map_points_to_joined_break() {
        let src = "ab\n\ncd";
        let (out, map) = collapse_blank_lines(src);
        assert_eq!(out, "ab\ncd");
        // El caret tras el primer salto queda justo después del salto colapsado.
        assert_eq!(map[2], 2);
        assert_eq!(map[3], 3);
        assert_eq!(map[4], 3);
        assert_eq!(map[5], 4);
        assert_eq!(map[6], 5);
    }

    #[test]
    fn collapse_protected_keeps_open_paragraph() {
        let src = "uno\n\ndos";
        // El caret dentro del hueco o en la línea que abre: no se colapsa.
        for caret in 3..=8 {
            let (out, _) = collapse_blank_lines_protected(src, Some(caret));
            assert_eq!(out, src, "caret {caret}");
        }
        // El caret en el párrafo anterior: sí se colapsa.
        let (out, _) = collapse_blank_lines_protected(src, Some(1));
        assert_eq!(out, "uno\ndos");
    }

    #[test]
    fn collapse_protected_trailing_blank_line() {
        let src = "uno\n\n";
        let (out, _) = collapse_blank_lines_protected(src, Some(5));
        assert_eq!(out, src);
        let (out, _) = collapse_blank_lines_protected(src, Some(1));
        assert_eq!(out, "uno\n");
    }
}
