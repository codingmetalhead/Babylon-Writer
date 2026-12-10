//! Buscar y reemplazar: Ctrl+H o el icono de lupa a la derecha del editor.

use super::editor;
use crate::{document::Document, i18n::Language, settings::ViewSettings, theme::color};
use eframe::egui::{
    self, Align2, Color32, Context, FontId, Frame, Id, Order, Pos2, Rect, Sense, Stroke, TextEdit,
    Vec2,
};

const STATE_ID: &str = "babylon_find_replace";
const ICON: f32 = 30.0;

#[derive(Clone, Default)]
pub struct FindState {
    pub open: bool,
    pub find: String,
    pub replace: String,
    pub whole_word: bool,
    pub current: usize,
    pub matches: Vec<(usize, usize)>,
    pub focus_find: bool,
    pub pending_scroll: bool,
}

impl FindState {
    fn load(ctx: &Context) -> Self {
        ctx.data(|d| d.get_temp::<Self>(Id::new(STATE_ID)))
            .unwrap_or_default()
    }

    fn store(self, ctx: &Context) {
        ctx.data_mut(|d| d.insert_temp(Id::new(STATE_ID), self));
    }
}

pub fn is_open(ctx: &Context) -> bool {
    FindState::load(ctx).open
}

pub fn close(ctx: &Context) {
    let mut s = FindState::load(ctx);
    s.open = false;
    s.pending_scroll = false;
    s.store(ctx);
}

/// Abre el panel y, si hay texto seleccionado de una sola línea, lo usa como búsqueda.
pub fn open(ctx: &Context, prefill: Option<String>) {
    let mut s = FindState::load(ctx);
    s.open = true;
    s.focus_find = true;
    if let Some(text) = prefill {
        let trimmed = text.trim();
        if !trimmed.is_empty() && !trimmed.contains('\n') {
            s.find = trimmed.to_owned();
        }
    }
    s.store(ctx);
}

fn char_eq_ci(a: char, b: char) -> bool {
    a == b
        || a.eq_ignore_ascii_case(&b)
        || a.to_lowercase().to_string() == b.to_lowercase().to_string()
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn is_whole_word(chars: &[char], start: usize, end: usize) -> bool {
    let left = start == 0 || !is_word_char(chars[start - 1]);
    let right = end >= chars.len() || !is_word_char(chars[end]);
    left && right
}

/// Coincidencias no solapadas en índices de caracter (letra, palabra o frase).
pub fn find_matches(text: &str, query: &str, whole_word: bool) -> Vec<(usize, usize)> {
    if query.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let q: Vec<char> = query.chars().collect();
    let n = chars.len();
    let m = q.len();
    if m == 0 || m > n {
        return Vec::new();
    }
    let mut out = Vec::new();
    let mut i = 0;
    while i + m <= n {
        if chars[i..i + m]
            .iter()
            .zip(q.iter())
            .all(|(a, b)| char_eq_ci(*a, *b))
            && (!whole_word || is_whole_word(&chars, i, i + m))
        {
            out.push((i, i + m));
            i += m;
        } else {
            i += 1;
        }
    }
    out
}

pub fn replace_all(text: &str, query: &str, replacement: &str, whole_word: bool) -> String {
    let hits = find_matches(text, query, whole_word);
    if hits.is_empty() {
        return text.to_owned();
    }
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut last = 0usize;
    for (s, e) in hits {
        out.extend(chars[last..s].iter());
        out.push_str(replacement);
        last = e;
    }
    out.extend(chars[last..].iter());
    out
}

fn refresh_matches(s: &mut FindState, text: &str) {
    s.matches = find_matches(text, &s.find, s.whole_word);
    if s.matches.is_empty() {
        s.current = 0;
    } else if s.current >= s.matches.len() {
        s.current = s.matches.len() - 1;
    }
}

fn select_current(ctx: &Context, s: &mut FindState, pane: usize) {
    if let Some(&(start, end)) = s.matches.get(s.current) {
        editor::set_selection(ctx, start, end, pane);
        s.pending_scroll = true;
    }
}

fn do_search(ctx: &Context, s: &mut FindState, text: &str, pane: usize, next: bool) {
    refresh_matches(s, text);
    if s.matches.is_empty() {
        return;
    }
    if next && s.matches.len() > 1 {
        s.current = (s.current + 1) % s.matches.len();
    }
    select_current(ctx, s, pane);
}

fn do_prev(ctx: &Context, s: &mut FindState, text: &str, pane: usize) {
    refresh_matches(s, text);
    if s.matches.is_empty() {
        return;
    }
    s.current = if s.current == 0 {
        s.matches.len() - 1
    } else {
        s.current - 1
    };
    select_current(ctx, s, pane);
}

fn do_replace(ctx: &Context, s: &mut FindState, doc: &mut Document, pane: usize) {
    if s.find.is_empty() {
        return;
    }
    refresh_matches(s, &doc.text);
    if s.matches.is_empty() {
        return;
    }
    let (start, end) = s.matches[s.current];
    let a = editor::byte_at(&doc.text, start);
    let b = editor::byte_at(&doc.text, end);
    editor::push_editor_undo_point(ctx, &doc.text, pane);
    doc.text.replace_range(a..b, &s.replace);
    doc.dirty = true;
    let after = start + s.replace.chars().count();
    refresh_matches(s, &doc.text);
    if s.matches.is_empty() {
        editor::set_selection(ctx, after, after, pane);
        s.pending_scroll = true;
    } else {
        if s.current >= s.matches.len() {
            s.current = 0;
        }
        select_current(ctx, s, pane);
    }
}

fn do_replace_all(ctx: &Context, s: &mut FindState, doc: &mut Document, pane: usize) {
    if s.find.is_empty() {
        return;
    }
    refresh_matches(s, &doc.text);
    if s.matches.is_empty() {
        return;
    }
    editor::push_editor_undo_point(ctx, &doc.text, pane);
    doc.text = replace_all(&doc.text, &s.find, &s.replace, s.whole_word);
    doc.dirty = true;
    refresh_matches(s, &doc.text);
    s.current = 0;
    let end = doc.text.chars().count();
    editor::set_selection(ctx, end, end, pane);
}

pub fn current_matches(ctx: &Context) -> (Vec<(usize, usize)>, usize, bool) {
    let s = FindState::load(ctx);
    (s.matches, s.current, s.open && !s.find.is_empty())
}

pub fn take_pending_scroll(ctx: &Context) -> bool {
    let mut s = FindState::load(ctx);
    let pending = s.pending_scroll;
    if pending {
        s.pending_scroll = false;
        s.store(ctx);
    }
    pending
}

/// Rectángulos de una coincidencia, en coordenadas de la galley (mismo criterio que el subrayado).
pub fn match_rects(galley: &eframe::egui::Galley, start: usize, end: usize) -> Vec<Rect> {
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
            out.push(Rect::from_min_max(
                egui::pos2(x0, row.rect.top()),
                egui::pos2(x1.max(x0), row.rect.bottom()),
            ));
        }
        idx = row_end + usize::from(row.ends_with_newline);
        if idx >= end {
            break;
        }
    }
    out
}

pub fn paint_highlights(
    ui: &mut egui::Ui,
    galley: &eframe::egui::Galley,
    text_origin: Pos2,
    accent: [u8; 3],
) {
    let (matches, current, visible) = current_matches(ui.ctx());
    if !visible {
        return;
    }
    let origin = text_origin.to_vec2();
    for (i, &(start, end)) in matches.iter().enumerate() {
        let fill = if i == current {
            Color32::from_rgba_unmultiplied(accent[0], accent[1], accent[2], 120)
        } else {
            Color32::from_rgba_unmultiplied(accent[0], accent[1], accent[2], 55)
        };
        for seg in match_rects(galley, start, end) {
            ui.painter()
                .rect_filled(seg.translate(origin), 2.0, fill);
        }
    }
}

pub fn scroll_current_into_view(
    ui: &mut egui::Ui,
    galley: &eframe::egui::Galley,
    text_origin: Pos2,
) {
    if !take_pending_scroll(ui.ctx()) {
        return;
    }
    let (matches, current, _) = current_matches(ui.ctx());
    let Some(&(start, end)) = matches.get(current) else {
        return;
    };
    let origin = text_origin.to_vec2();
    let mut union: Option<Rect> = None;
    for seg in match_rects(galley, start, end) {
        let r = seg.translate(origin);
        union = Some(match union {
            Some(prev) => prev.union(r),
            None => r,
        });
    }
    if let Some(rect) = union {
        ui.scroll_to_rect(rect.expand(24.0), Some(egui::Align::Center));
    }
}

fn status_text(lang: Language, s: &FindState) -> String {
    let tr = lang.tr();
    if s.find.is_empty() {
        return String::new();
    }
    if s.matches.is_empty() {
        tr.find_none.to_owned()
    } else {
        format!(
            "{} / {} {}",
            s.current + 1,
            s.matches.len(),
            tr.find_matches_label
        )
    }
}

/// Lupa fija a la derecha del editor y, si está abierto, el mini panel.
pub fn show_icon_and_panel(
    ui: &mut egui::Ui,
    view: &ViewSettings,
    doc: &mut Document,
    pane: usize,
    pane_rect: Rect,
) {
    if pane != view.focused_pane {
        return;
    }
    let ctx = ui.ctx().clone();
    let mut s = FindState::load(&ctx);
    if s.open {
        refresh_matches(&mut s, &doc.text);
    }

    let icon_center = Pos2::new(pane_rect.right() - 20.0, pane_rect.top() + 44.0);
    let icon_rect = Rect::from_center_size(icon_center, Vec2::splat(ICON));

    egui::Area::new(Id::new(("find_icon", pane)))
        .order(Order::Foreground)
        .fixed_pos(icon_rect.min)
        .movable(false)
        .interactable(true)
        .show(&ctx, |ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::splat(ICON), Sense::click());
            let theme = view.theme;
            let hovered = resp.hovered() || s.open;
            let fill = if hovered {
                color(theme.active)
            } else {
                crate::theme::color_a(
                    theme.card,
                    view.surface_alpha(crate::settings::Surface::Cards),
                )
            };
            ui.painter().rect_filled(rect, 8.0, fill);
            ui.painter().rect_stroke(
                rect,
                8.0,
                Stroke::new(1.0_f32, color(theme.border)),
                egui::StrokeKind::Outside,
            );
            ui.painter().text(
                rect.center(),
                Align2::CENTER_CENTER,
                egui_remixicon::icons::SEARCH_LINE,
                FontId::proportional(16.0),
                color(if s.open { theme.accent } else { theme.text }),
            );
            if hovered {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            let resp = resp.on_hover_text(view.language.tr().find_tip);
            if resp.clicked() {
                if s.open {
                    s.open = false;
                    s.pending_scroll = false;
                } else {
                    s.open = true;
                    s.focus_find = true;
                    let (a, b) = editor::selection(&ctx, &doc.text, pane);
                    if a < b {
                        let start = editor::byte_at(&doc.text, a);
                        let end = editor::byte_at(&doc.text, b);
                        let sel = doc.text[start..end].trim();
                        if !sel.is_empty() && !sel.contains('\n') {
                            s.find = sel.to_owned();
                        }
                    }
                }
            }
        });

    if s.open {
        let tr = view.language.tr();
        let panel_w = 248.0;
        let mut pos = Pos2::new(
            (icon_rect.left() - 8.0 - panel_w).max(pane_rect.left() + 8.0),
            icon_rect.top(),
        );
        if pos.y + 210.0 > pane_rect.bottom() {
            pos.y = (pane_rect.bottom() - 210.0).max(pane_rect.top() + 8.0);
        }

        let mut search = false;
        let mut prev = false;
        let mut replace = false;
        let mut replace_all = false;
        let mut close_panel = false;

        egui::Area::new(Id::new(("find_panel", pane)))
            .order(Order::Foreground)
            .fixed_pos(pos)
            .movable(false)
            .interactable(true)
            .show(&ctx, |ui| {
                Frame::popup(ui.style())
                    .fill(color(view.theme.card))
                    .stroke(Stroke::new(1.0_f32, color(view.theme.border)))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::same(10))
                    .shadow(egui::Shadow {
                        offset: [0, 4],
                        blur: 12,
                        spread: 0,
                        color: Color32::from_black_alpha(40),
                    })
                    .show(ui, |ui| {
                        ui.set_width(panel_w - 20.0);
                        ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);

                        if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                            close_panel = true;
                            ui.ctx().input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
                        }

                        let find_id = Id::new(("find_query", pane));
                        let find_edit = TextEdit::singleline(&mut s.find)
                            .id(find_id)
                            .hint_text(tr.find_placeholder)
                            .desired_width(f32::INFINITY);
                        let find_resp = ui.add(find_edit);
                        if s.focus_find {
                            find_resp.request_focus();
                            s.focus_find = false;
                        }
                        if find_resp.lost_focus()
                            && ui.input(|i| i.key_pressed(egui::Key::Enter))
                        {
                            search = true;
                        }

                        ui.add(
                            TextEdit::singleline(&mut s.replace)
                                .hint_text(tr.find_replace_placeholder)
                                .desired_width(f32::INFINITY),
                        );

                        ui.horizontal(|ui| {
                            ui.checkbox(&mut s.whole_word, tr.find_whole_word);
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_sized(
                                            Vec2::new(26.0, 22.0),
                                            egui::Button::new("›"),
                                        )
                                        .on_hover_text(tr.find_next)
                                        .clicked()
                                    {
                                        search = true;
                                    }
                                    if ui
                                        .add_sized(
                                            Vec2::new(26.0, 22.0),
                                            egui::Button::new("‹"),
                                        )
                                        .on_hover_text(tr.find_prev)
                                        .clicked()
                                    {
                                        prev = true;
                                    }
                                },
                            );
                        });

                        let status = status_text(view.language, &s);
                        if !status.is_empty() {
                            ui.label(
                                egui::RichText::new(status)
                                    .size(11.0)
                                    .color(color(view.theme.muted)),
                            );
                        }

                        ui.horizontal(|ui| {
                            if ui
                                .add_sized(
                                    Vec2::new(104.0, 26.0),
                                    egui::Button::new(tr.find_search),
                                )
                                .clicked()
                            {
                                search = true;
                            }
                            if ui
                                .add_sized(
                                    Vec2::new(104.0, 26.0),
                                    egui::Button::new(tr.find_replace),
                                )
                                .clicked()
                            {
                                replace = true;
                            }
                        });
                        if ui
                            .add_sized(
                                Vec2::new(214.0, 24.0),
                                egui::Button::new(tr.find_replace_all),
                            )
                            .clicked()
                        {
                            replace_all = true;
                        }
                    });
            });

        if close_panel {
            s.open = false;
            s.pending_scroll = false;
        } else if search {
            do_search(&ctx, &mut s, &doc.text, pane, true);
        } else if prev {
            do_prev(&ctx, &mut s, &doc.text, pane);
        } else if replace {
            do_replace(&ctx, &mut s, doc, pane);
        } else if replace_all {
            do_replace_all(&ctx, &mut s, doc, pane);
        }
    }

    s.store(&ctx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_letter_word_and_sentence() {
        let t = "Hola mundo. Hola otra vez, mundo.";
        assert_eq!(find_matches(t, "o", false).len(), 5);
        assert_eq!(find_matches(t, "Hola", false), vec![(0, 4), (12, 16)]);
        assert_eq!(
            find_matches(t, "Hola mundo.", false),
            vec![(0, 11)]
        );
    }

    #[test]
    fn whole_word_skips_partials() {
        let t = "sol solo sol";
        assert_eq!(find_matches(t, "sol", false), vec![(0, 3), (4, 7), (9, 12)]);
        assert_eq!(find_matches(t, "sol", true), vec![(0, 3), (9, 12)]);
    }

    #[test]
    fn case_insensitive() {
        assert_eq!(find_matches("Árbol árbol", "árbol", false), vec![(0, 5), (6, 11)]);
    }

    #[test]
    fn replace_all_keeps_surroundings() {
        let out = replace_all("uno dos uno", "uno", "tres", true);
        assert_eq!(out, "tres dos tres");
    }
}