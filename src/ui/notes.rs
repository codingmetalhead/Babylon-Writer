//! Notas adhesivas ancladas a la hoja: papelitos fuera del papel, unidos con
//! un hilo a la posición del texto original, y su panel de listado.

use super::editor::{
    configure_undoer, is_undo_redo_frame, push_undo_point, structural_edit, typed_word_boundary,
};
use crate::{
    settings::{StickyNote, ViewSettings},
    theme::color,
};
use eframe::egui::{
    self, pos2, vec2, Color32, Context, FontId, Galley, Id, Pos2, Rect, Sense, Shape, Stroke, Ui,
};

/// Color del papel de la nota: grises cálidos con un leve tinte.
pub fn note_color(idx: u8) -> Color32 {
    match idx % 6 {
        0 => Color32::from_rgb(228, 224, 214),
        1 => Color32::from_rgb(230, 220, 222),
        2 => Color32::from_rgb(217, 224, 231),
        3 => Color32::from_rgb(220, 227, 218),
        4 => Color32::from_rgb(231, 223, 211),
        _ => Color32::from_rgb(224, 219, 229),
    }
}

const INK: Color32 = Color32::from_rgb(54, 52, 50);
const INK_SOFT: Color32 = Color32::from_rgb(104, 100, 94);
const INK_QUOTE: Color32 = Color32::from_rgb(88, 85, 80);
const INK_TIME: Color32 = Color32::from_rgb(126, 121, 114);
const SHADOW: Color32 = Color32::from_black_alpha(60);
const SELECT: Color32 = Color32::from_rgb(92, 116, 138);

fn selected_id() -> Id {
    Id::new("sticky_note_selected")
}

/// Marca una nota como seleccionada (resaltada) desde fuera del módulo.
pub fn set_selected(ctx: &egui::Context, id: u64) {
    ctx.data_mut(|d| d.insert_temp(selected_id(), id));
}

fn truncate(s: &str, max_chars: usize) -> String {
    let mut out: String = s.chars().take(max_chars).collect();
    if s.chars().count() > max_chars {
        out.push('…');
    }
    out
}

fn max_depth(view: &ViewSettings) -> f32 {
    view.sticky_notes
        .iter()
        .map(|n| n.depth)
        .fold(0.0_f32, f32::max)
}

fn min_depth(view: &ViewSettings) -> f32 {
    view.sticky_notes
        .iter()
        .map(|n| n.depth)
        .fold(0.0_f32, f32::min)
}

fn now_unix() -> i64 {
    // `SystemTime::now` entra en pánico en wasm; en el navegador se usa Date.
    #[cfg(target_arch = "wasm32")]
    {
        (js_sys::Date::now() / 1000.0) as i64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0)
    }
}

/// Convierte días desde la época a (año, mes, día). Algoritmo de H. Hinnant.
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn format_timestamp(secs: i64) -> String {
    if secs <= 0 {
        return String::new();
    }
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400);
    let (y, m, d) = civil_from_days(days);
    format!(
        "{:02}/{:02}/{} {:02}:{:02}",
        d,
        m,
        y,
        rem / 3_600,
        (rem % 3_600) / 60
    )
}

fn timestamp_label(secs: i64) -> String {
    let s = format_timestamp(secs);
    if s.is_empty() {
        "—".to_owned()
    } else {
        s
    }
}

fn next_id(view: &ViewSettings) -> u64 {    view.sticky_notes.iter().map(|n| n.id).max().unwrap_or(0) + 1
}


const JUMP_NOTE_ID: &str = "babylon_note_jump_id";
const HIGHLIGHT_ID: &str = "babylon_note_highlight";

#[derive(Clone, Default)]
pub struct NoteHighlight {
    pub start: usize,
    pub end: usize,
    pub until: f64,
}

/// Pide al editor que abra el panel, seleccione esta nota y salte a su ancla.
pub fn request_jump_note(ctx: &Context, id: u64) {
    ctx.data_mut(|d| d.insert_temp(Id::new(JUMP_NOTE_ID), id));
    ctx.request_repaint();
}

pub fn take_jump_note(ctx: &Context) -> Option<u64> {
    let id = ctx.data(|d| d.get_temp::<u64>(Id::new(JUMP_NOTE_ID)));
    if id.is_some() {
        ctx.data_mut(|d| d.remove_temp::<u64>(Id::new(JUMP_NOTE_ID)));
    }
    id
}

pub fn set_highlight(ctx: &Context, start: usize, end: usize, seconds: f32) {
    let until = ctx.input(|i| i.time) + f64::from(seconds);
    ctx.data_mut(|d| {
        d.insert_temp(
            Id::new(HIGHLIGHT_ID),
            NoteHighlight {
                start,
                end,
                until,
            },
        )
    });
    ctx.request_repaint();
}

pub fn current_highlight(ctx: &Context) -> Option<(usize, usize)> {
    let h = ctx.data(|d| d.get_temp::<NoteHighlight>(Id::new(HIGHLIGHT_ID)))?;
    let now = ctx.input(|i| i.time);
    if now > h.until {
        ctx.data_mut(|d| d.remove_temp::<NoteHighlight>(Id::new(HIGHLIGHT_ID)));
        None
    } else {
        ctx.request_repaint();
        Some((h.start, h.end))
    }
}

fn normalize_ws(s: &str) -> String {
    s.chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Busca un pasaje en el texto (índices de carácter). Exacto, luego ignorando
/// mayúsculas y espacios repetidos, luego un prefijo único.
pub fn locate_quote(haystack: &str, quote: &str) -> Option<(usize, usize)> {
    let q = quote.trim();
    if q.is_empty() {
        return None;
    }
    if let Some(byte) = haystack.find(q) {
        let start = haystack[..byte].chars().count();
        return Some((start, start + q.chars().count()));
    }
    let q_norm = normalize_ws(q);
    if q_norm.is_empty() {
        return None;
    }
    let chars: Vec<char> = haystack.chars().collect();
    if let Some((s, e)) = find_normalized(&chars, &q_norm) {
        return Some((s, e));
    }
    let prefix: String = q.chars().take(80).collect();
    let p = prefix.trim();
    if p.chars().count() >= 12 {
        if let Some(byte) = haystack.find(p) {
            let start = haystack[..byte].chars().count();
            return Some((start, start + p.chars().count()));
        }
    }
    None
}

fn find_normalized(chars: &[char], needle: &str) -> Option<(usize, usize)> {
    let nlen = needle.chars().count();
    if nlen == 0 || chars.is_empty() {
        return None;
    }
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let mut j = i;
        let mut built = String::new();
        let mut last_space = false;
        while j < chars.len() && built.chars().count() < nlen {
            let c = chars[j].to_lowercase().next().unwrap_or(chars[j]);
            if c.is_whitespace() {
                if !built.is_empty() && !last_space {
                    built.push(' ');
                    last_space = true;
                }
            } else {
                built.push(c);
                last_space = false;
            }
            j += 1;
            if built == needle {
                return Some((i, j));
            }
        }
        i += 1;
    }
    None
}

/// Rango anclado de una nota. Si el texto se movió, se relocaliza por la cita.
pub fn resolve_anchor(text: &str, note: &StickyNote) -> Option<(usize, usize)> {
    let len = text.chars().count();
    if note.sel_end > note.sel_start && note.sel_end <= len {
        let a = crate::ui::editor::byte_at(text, note.sel_start);
        let b = crate::ui::editor::byte_at(text, note.sel_end);
        if text[a..b].trim() == note.quote.trim() {
            return Some((note.sel_start, note.sel_end));
        }
    }
    locate_quote(text, &note.quote)
}

fn anchor_screen_y(galley: &Galley, text_origin: Pos2, char_index: usize) -> f32 {
    let mut idx = 0usize;
    for row in &galley.rows {
        let row_end = idx + row.glyphs.len();
        if char_index < row_end || (char_index == idx && !row.glyphs.is_empty()) {
            return text_origin.y + row.rect.center().y;
        }
        if char_index <= row_end {
            return text_origin.y + row.rect.center().y;
        }
        idx = row_end + usize::from(row.ends_with_newline);
    }
    text_origin.y
}

fn new_note(
    view: &ViewSettings,
    id: u64,
    page: usize,
    x: f32,
    y: f32,
    quote: String,
    sel_start: usize,
    sel_end: usize,
) -> StickyNote {
    StickyNote {
        id,
        text: String::new(),
        quote,
        sel_start,
        sel_end,
        created_at: now_unix(),
        color: (view.sticky_notes.len() % 6) as u8,
        page,
        section: view.active_section,
        index: view.active_index,
        x: x.clamp(0.05, 0.95),
        y: y.clamp(0.05, 0.95),
        note_pos: false,
        note_x: 0.0,
        note_y: 0.0,
        depth: max_depth(view) + 1.0,
        general: false,
    }
}

/// Añade una nota nueva anclada al ítem activo.
pub fn add_note(view: &mut ViewSettings) {
    if view.active_section.is_none() || view.active_index.is_none() {
        return;
    }
    let id = next_id(view);
    let offset = (view.sticky_notes.len() % 4) as f32;
    let mut note = new_note(
        view,
        id,
        0,
        0.5,
        (0.24 + offset * 0.05).min(0.85),
        String::new(),
        0,
        0,
    );
    // Posición fija en el margen izquierdo (sin regla automática de lado).
    note.note_pos = true;
    note.note_x = -0.30;
    note.note_y = (0.26 + offset * 0.05).min(0.85);
    view.sticky_notes.push(note);
    view.show_notes_on_page = true;
}

/// Nota general del archivo: una por ítem; si ya existe, el texto se agrega al final.
/// Devuelve la nota y si se creó (true) o se amplió una existente (false).
pub fn add_general_note(view: &mut ViewSettings, text: &str) -> Option<(StickyNote, bool)> {
    let (sec, idx) = (view.active_section, view.active_index);
    if let Some(n) = view
        .sticky_notes
        .iter_mut()
        .find(|n| n.general && n.belongs_to(sec, idx))
    {
        if !n.text.trim().is_empty() {
            n.text.push_str("\n\n");
        }
        n.text.push_str(text);
        return Some((n.clone(), false));
    }
    let before = view.sticky_notes.len();
    add_note(view);
    if view.sticky_notes.len() == before {
        return None;
    }
    let n = view.sticky_notes.last_mut()?;
    n.general = true;
    n.text = text.to_owned();
    Some((n.clone(), true))
}

/// Añade una nota en una página y posición concretas (clic sobre la hoja).
pub fn add_note_at(view: &mut ViewSettings, page: usize, x: f32, y: f32) {
    if view.active_section.is_none() || view.active_index.is_none() {
        return;
    }
    let id = next_id(view);
    let mut note = new_note(view, id, page, x, y, String::new(), 0, 0);
    note.note_pos = true;
    note.note_x = if x < 0.5 { -0.30 } else { 1.30 };
    note.note_y = y;
    view.sticky_notes.push(note);
    view.show_notes_on_page = true;
}

/// Crea un comentario anclado a un punto de la hoja, citando el texto elegido.
pub fn add_comment(
    view: &mut ViewSettings,
    page: usize,
    x: f32,
    y: f32,
    quote: String,
    sel_start: usize,
    sel_end: usize,
) {
    if view.active_section.is_none() || view.active_index.is_none() {
        return;
    }
    let id = next_id(view);
    let mut note = new_note(view, id, page, x, y, quote, sel_start, sel_end);
    note.note_pos = true;
    note.note_x = if x < 0.5 { -0.30 } else { 1.30 };
    note.note_y = y;
    view.sticky_notes.push(note);
    view.show_notes_on_page = true;
}

struct PlacedNote {
    index: usize,
    id: u64,
    color_idx: u8,
    created_at: i64,
    quote: String,
    text: String,
    page: usize,
    rect: Rect,
    page_top: f32,
    range: Option<(usize, usize)>,
}

fn collect_notes(
    view: &ViewSettings,
    page_x: f32,
    top_y: f32,
    page_w: f32,
    page_h: f32,
    gap: f32,
    count: usize,
    text: &str,
    galley: &Galley,
    text_origin: Pos2,
) -> Vec<PlacedNote> {
    let section = view.active_section;
    let index = view.active_index;

    let mut items: Vec<(usize, Option<(usize, usize)>, f32)> = Vec::new();
    for i in 0..view.sticky_notes.len() {
        let n = &view.sticky_notes[i];
        if !n.belongs_to(section, index) {
            continue;
        }
        let range = resolve_anchor(text, n);
        let y = if let Some((s, _)) = range {
            anchor_screen_y(galley, text_origin, s)
        } else {
            // Notas de capítulo (sin cita): arriba de la hoja.
            top_y + gap + 24.0
        };
        items.push((i, range, y));
    }
    // De arriba hacia abajo para apilar solapamientos hacia abajo.
    items.sort_by(|a, b| a.2.partial_cmp(&b.2).unwrap_or(std::cmp::Ordering::Equal));

    let stride = page_h + gap;
    let card_w = (page_w * 0.27).clamp(148.0, 210.0);
    let card_h = card_w * 0.82;
    let mut placed: Vec<PlacedNote> = Vec::new();

    for (i, range, anchor_y) in items {
        let n = &view.sticky_notes[i];
        let page = if count == 0 {
            0
        } else {
            let rel = (anchor_y - (top_y + gap)).max(0.0);
            ((rel / stride).floor() as usize).min(count.saturating_sub(1))
        };
        let page_top = top_y + gap + page as f32 * stride;
        let to_right = if n.note_pos {
            n.note_x >= 0.5
        } else {
            n.x >= 0.5
        };
        let cx = if n.note_pos {
            page_x + n.note_x * page_w
        } else if to_right {
            page_x + page_w + card_w * 0.5 + 14.0
        } else {
            page_x - card_w * 0.5 - 14.0
        };
        let lo = page_top + card_h * 0.5 + 6.0;
        let hi = page_top + page_h - card_h * 0.5 - 6.0;
        let mut cy = if hi > lo {
            anchor_y.clamp(lo, hi)
        } else {
            page_top + page_h * 0.5
        };
        let mut rect = Rect::from_center_size(pos2(cx, cy), vec2(card_w, card_h));
        for _ in 0..placed.len().saturating_add(2) {
            let hit = placed.iter().any(|p: &PlacedNote| p.rect.intersects(rect));
            if !hit {
                break;
            }
            cy += card_h + 10.0;
            rect = Rect::from_center_size(pos2(cx, cy), vec2(card_w, card_h));
        }
        placed.push(PlacedNote {
            index: i,
            id: n.id,
            color_idx: n.color,
            created_at: n.created_at,
            quote: n.quote.clone(),
            text: n.text.clone(),
            page,
            rect,
            page_top,
            range,
        });
    }
    placed
}

fn icon_button(ui: &mut Ui, glyph: &str) -> egui::Response {
    ui.add(
        egui::Button::new(
            egui::RichText::new(glyph)
                .color(Color32::WHITE)
                .size(12.0)
                .strong(),
        )
        .fill(Color32::from_rgb(78, 82, 88))
        .corner_radius(3)
        .min_size(vec2(20.0, 18.0)),
    )
}

fn text_block(ui: &Ui, rect: Rect, text: &str, font: FontId, ink: Color32) {
    if text.trim().is_empty() || rect.width() <= 2.0 {
        return;
    }
    let painter = ui.painter();
    let galley = painter.layout(text.to_owned(), font, ink, rect.width().max(8.0));
    painter
        .with_clip_rect(rect)
        .galley(rect.left_top(), galley, ink);
}

fn paint_note(ui: &Ui, p: &PlacedNote, selected: bool, hovered: bool) {
    let rect = p.rect;
    let painter = ui.painter();
    let fill = note_color(p.color_idx);
    let lift = rect.width() * 0.05;

    // Sombra para despegar el papelito del fondo.
    let shadow = Rect::from_min_size(
        rect.min + vec2(rect.width() * 0.04, rect.width() * 0.05),
        rect.size(),
    );
    painter.rect_filled(shadow, 3.0, SHADOW);

    // Cuerpo del papel, con una esquina ligeramente doblada.
    painter.rect_filled(rect, 3.0, fill);
    let fold = vec![
        pos2(rect.right() - lift * 1.6, rect.top()),
        pos2(rect.right(), rect.top() + lift * 1.6),
        pos2(rect.right() - lift * 1.6, rect.top() + lift * 1.6),
    ];
    painter.add(Shape::convex_polygon(
        fold,
        fill.gamma_multiply(0.86),
        Stroke::NONE,
    ));

    let stroke = if selected {
        Stroke::new(2.0_f32, SELECT)
    } else if hovered {
        Stroke::new(1.4_f32, fill.gamma_multiply(0.55))
    } else {
        Stroke::new(1.0_f32, Color32::from_black_alpha(45))
    };
    painter.rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);

    let pad = 10.0;
    let inner_left = rect.left() + pad;
    let inner_right = rect.right() - pad;

    // 1) Fecha, no editable.
    let time_text = timestamp_label(p.created_at);
    painter.text(
        pos2(inner_left, rect.top() + 8.0),
        egui::Align2::LEFT_TOP,
        time_text,
        FontId::proportional(9.5),
        INK_TIME,
    );
    painter.text(
        pos2(inner_right, rect.top() + 8.0),
        egui::Align2::RIGHT_TOP,
        format!("P{}", p.page + 1),
        FontId::proportional(9.5),
        INK_TIME,
    );
    let sep1 = rect.top() + 23.0;
    painter.line_segment(
        [pos2(inner_left, sep1), pos2(inner_right, sep1)],
        Stroke::new(1.0_f32, Color32::from_black_alpha(28)),
    );

    // 2) Texto citado, no editable.
    let quote_top = sep1 + 6.0;
    let quote_bottom = rect.top() + rect.height() * 0.44;
    let quote_rect = Rect::from_min_max(
        pos2(inner_left, quote_top),
        pos2(inner_right, quote_bottom),
    );
    if p.quote.trim().is_empty() {
        text_block(
            ui,
            quote_rect,
            "…",
            FontId::proportional(10.0),
            INK_TIME,
        );
    } else {
        text_block(
            ui,
            quote_rect,
            &format!("\u{201c}{}\u{201d}", p.quote.trim()),
            FontId::proportional(10.5),
            INK_QUOTE,
        );
    }
    let sep2 = quote_bottom + 4.0;
    painter.line_segment(
        [pos2(inner_left, sep2), pos2(inner_right, sep2)],
        Stroke::new(1.0_f32, Color32::from_black_alpha(28)),
    );

    // 3) Comentario, editable desde el panel.
    let comment_rect = Rect::from_min_max(
        pos2(inner_left, sep2 + 6.0),
        pos2(inner_right, rect.bottom() - 8.0),
    );
    let shown = if p.text.trim().is_empty() {
        "Escribí el comentario…"
    } else {
        p.text.trim()
    };
    text_block(
        ui,
        comment_rect,
        shown,
        FontId::proportional(11.0),
        if p.text.trim().is_empty() { INK_TIME } else { INK },
    );
}

/// Dibuja las notas del ítem activo fuera de la hoja, unidas por un hilo al
/// punto del texto que comentan. Permite seleccionarlas y borrarlas con clic
/// derecho.
pub fn paint_page_notes(
    ui: &mut Ui,
    view: &mut ViewSettings,
    page_x: f32,
    top_y: f32,
    page_w: f32,
    page_h: f32,
    gap: f32,
    count: usize,
    text: &str,
    galley: &Galley,
    text_origin: Pos2,
) {
    if view.active_section.is_none() || view.active_index.is_none() {
        return;
    }

    let placed = collect_notes(view, page_x, top_y, page_w, page_h, gap, count, text, galley, text_origin);
    let ctx = ui.ctx().clone();
    let selected = ctx.data(|d| d.get_temp::<u64>(selected_id()));

    let mut delete_ids: Vec<u64> = Vec::new();
    let mut any_hover = false;
    for p in &placed {
        let resp = ui.interact(
            p.rect,
            Id::new(("sticky_note", p.id)),
            Sense::click_and_drag(),
        );

        if resp.dragged() {
            let d = resp.drag_delta();
            let n = &mut view.sticky_notes[p.index];
            n.note_pos = true;
            n.note_x = (p.rect.center().x + d.x - page_x) / page_w.max(1.0);
            n.note_y = (p.rect.center().y + d.y - p.page_top) / page_h.max(1.0);
        }
        if resp.clicked() {
            ctx.data_mut(|d| d.insert_temp(selected_id(), p.id));
            let d = max_depth(view) + 1.0;
            view.sticky_notes[p.index].depth = d;
            view.show_notes = true;
            request_jump_note(&ctx, p.id);
        }

        if resp.secondary_clicked() {
            ctx.data_mut(|d| d.insert_temp(selected_id(), p.id));
        }

        let tr = view.language.tr();
        resp.context_menu(|ui| {
            if ui.button(tr.notes_delete).clicked() {
                delete_ids.push(p.id);
                ui.close_menu();
            }
            if ui.button(tr.notes_front).clicked() {
                let d = max_depth(view) + 1.0;
                view.sticky_notes[p.index].depth = d;
                ui.close_menu();
            }
            if ui.button(tr.notes_back).clicked() {
                let d = min_depth(view) - 1.0;
                view.sticky_notes[p.index].depth = d;
                ui.close_menu();
            }
        });

        if resp.hovered() {
            any_hover = true;
            ui.ctx().set_cursor_icon(if resp.dragged() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::PointingHand
            });
        }

        paint_note(ui, p, selected == Some(p.id), resp.hovered());
    }

    if !delete_ids.is_empty() {
        view.sticky_notes.retain(|n| !delete_ids.contains(&n.id));
        if let Some(sel) = selected {
            if delete_ids.contains(&sel) {
                ctx.data_mut(|d| d.remove::<u64>(selected_id()));
            }
        }
    }
    ctx.data_mut(|d| d.insert_temp(Id::new("sticky_note_hover"), any_hover));
}

/// Panel con la lista de notas. Cada una muestra fecha, cita y comentario.
pub fn show_panel(ctx: &egui::Context, view: &mut ViewSettings) {
    if !view.show_notes {
        return;
    }
    let theme = view.theme;
    let tr = view.language.tr();
    let mut open = true;
    egui::Window::new(tr.notes_title)
        .id(egui::Id::new("sticky_notes_panel"))
        .open(&mut open)
        .default_width(300.0)
        .default_pos(egui::pos2(340.0, 120.0))
        .resizable(true)
        .show(ctx, |ui| {
            let anchor_ok = view.active_section.is_some() && view.active_index.is_some();
            let mut add = false;
            let mut place = false;
            ui.horizontal_wrapped(|ui| {
                add = ui
                    .add_enabled(anchor_ok, egui::Button::new(format!("+ {}", tr.notes_add)))
                    .clicked();
                place = ui
                    .add_enabled(
                        anchor_ok,
                        egui::Button::new(if view.notes_placing {
                            tr.notes_cancel_place
                        } else {
                            tr.notes_place
                        }),
                    )
                    .clicked();
            });
            ui.label(
                egui::RichText::new(if view.notes_placing {
                    tr.notes_placing_hint
                } else {
                    tr.notes_hint
                })
                .size(10.0)
                .color(color(theme.muted)),
            );
            ui.separator();

            let mut ids: Vec<usize> = (0..view.sticky_notes.len()).collect();
            ids.sort_by(|&a, &b| {
                let (ga, gb) = (view.sticky_notes[a].general, view.sticky_notes[b].general);
                if ga != gb {
                    return gb.cmp(&ga);
                }
                view.sticky_notes[b]
                    .depth
                    .partial_cmp(&view.sticky_notes[a].depth)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });

            if ids.is_empty() {
                ui.label(
                    egui::RichText::new(tr.notes_empty)
                        .size(11.0)
                        .color(color(theme.muted)),
                );
            }

            let selected = ctx.data(|d| d.get_temp::<u64>(selected_id()));
            let mut delete: Option<usize> = None;
            let mut select: Option<u64> = None;
            egui::ScrollArea::vertical()
                .max_height(420.0)
                .show(ui, |ui| {
                    for &i in &ids {
                        let (color_idx, page, created_at, quote, mut text, id) = {
                            let n = &view.sticky_notes[i];
                            (
                                n.color,
                                n.page,
                                n.created_at,
                                n.quote.clone(),
                                n.text.clone(),
                                n.id,
                            )
                        };
                        let is_sel = selected == Some(id);
                        let is_general = view.sticky_notes[i].general;
                        egui::Frame::new()
                            .fill(note_color(color_idx))
                            .stroke(if is_sel {
                                Stroke::new(2.0_f32, SELECT)
                            } else {
                                Stroke::NONE
                            })
                            .corner_radius(5.0)
                            .inner_margin(8.0)
                            .show(ui, |ui| {
                                // Texto oscuro sobre el papel claro.
                                ui.visuals_mut().override_text_color = Some(INK_SOFT);
                                // 1) Fecha (no editable).
                                ui.horizontal(|ui| {
                                    ui.label(
                                        egui::RichText::new(timestamp_label(created_at))
                                            .size(9.5)
                                            .color(INK_TIME),
                                    );
                                    ui.with_layout(
                                        egui::Layout::right_to_left(egui::Align::Center),
                                        |ui| {
                                            if icon_button(ui, "x")
                                                .on_hover_text(tr.notes_delete)
                                                .clicked()
                                            {
                                                delete = Some(i);
                                            }
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "{} {}",
                                                    tr.notes_page,
                                                    page + 1
                                                ))
                                                .size(9.5)
                                                .color(INK_TIME),
                                            );
                                        },
                                    );
                                });

                                // 2) Texto citado (no editable).
                                let quote_text = if is_general {
                                    "NOTA GENERAL DEL ARCHIVO".to_owned()
                                } else if quote.trim().is_empty() {
                                    tr.notes_no_quote.to_owned()
                                } else {
                                    format!(
                                        "\u{201c}{}\u{201d}",
                                        truncate(quote.trim(), 160)
                                    )
                                };
                                if ui
                                    .add(
                                        egui::Label::new(
                                            egui::RichText::new(quote_text)
                                                .size(10.5)
                                                .italics()
                                                .color(INK_QUOTE),
                                        )
                                        .wrap()
                                        .sense(egui::Sense::click()),
                                    )
                                    .clicked()
                                {
                                    select = Some(id);
                                }
                                ui.add_space(3.0);
                                ui.separator();

                                // 3) Comentario (editable).
                                let resp = ui.add(
                                    egui::TextEdit::multiline(&mut text)
                                        .desired_rows(2)
                                        .desired_width(f32::INFINITY)
                                        .frame(false)
                                        .text_color(INK)
                                        .hint_text(tr.notes_placeholder),
                                );
                                configure_undoer(ui.ctx(), resp.id);
                                if resp.changed() {
                                    if !is_undo_redo_frame(ui)
                                        && (typed_word_boundary(ui) || structural_edit(ui))
                                    {
                                        push_undo_point(ui.ctx(), resp.id, &text);
                                    }
                                    view.sticky_notes[i].text = text;
                                }
                                if resp.clicked() {
                                    select = Some(id);
                                }
                            });
                        ui.add_space(6.0);
                    }
                });

            if let Some(i) = delete {
                view.sticky_notes.remove(i);
            }
            if let Some(id) = select {
                ctx.data_mut(|d| d.insert_temp(selected_id(), id));
                request_jump_note(ctx, id);
            }
            if add {
                add_note(view);
            }
            if place {
                view.notes_placing = !view.notes_placing;
            }
        });
    // Solo se cierra con la × (o desmarcando el panel en Ver). Antes se
    // cerraba al hacer clic fuera, y ese mismo clic servía para cerrar un
    // menú abierto, así que el panel desaparecía recién abierto.
    if !open {
        view.show_notes = false;
    }
}
