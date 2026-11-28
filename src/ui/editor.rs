use super::{
    layout::{self, Metrics, PAGE_GAP},
    Insert,
};
use crate::{
    document::{parse_resource_line, split_marker, Document, Inline, PAGE_BREAK},
    settings::{Alignment, ViewSettings, WorkbenchSection, PX_PER_MM},
    theme::color,
};
use eframe::egui::{
    self,
    text::{CCursor, CCursorRange},
    Color32, Context, Id, Margin, Painter, Rect, Sense, Stroke, StrokeKind, TextEdit, UiBuilder,
};
use std::collections::HashMap;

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

fn editor_id(pane: usize) -> Id {
    Id::new(("editor_principal", pane))
}

/// Selección actual en posiciones de carácter (inicio, fin).
fn selection(ctx: &Context, text: &str, pane: usize) -> (usize, usize) {
    let len = text.chars().count();
    TextEdit::load_state(ctx, editor_id(pane))
        .and_then(|s| s.cursor.char_range())
        .map(|r| {
            let (a, b) = (r.primary.index.min(len), r.secondary.index.min(len));
            (a.min(b), a.max(b))
        })
        .unwrap_or((len, len))
}

fn set_selection(ctx: &Context, start: usize, end: usize, pane: usize) {
    let id = editor_id(pane);
    let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(CCursorRange::two(
        CCursor::new(start),
        CCursor::new(end),
    )));
    state.store(ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
}

fn byte_at(text: &str, char_index: usize) -> usize {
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

    // Si el cursor está justo al comienzo de una línea vacía/siguiente tras Backspace,
    // revisar la línea anterior si es una línea de recurso.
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
    let (paper, ink) = view.paper.colors();
    painter.rect_filled(rect, 2.0, paper);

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

    let band_size = (f.font_size * 0.7 * view.zoom).max(9.0);
    let band_font = f.font_id(&view.font_names, band_size);
    let title = doc.title();

    if view.drop_cap && page == 0 {
        if let Some(ch) = first_letter_char(&doc.text) {
            let cap_size = (f.font_size * 2.8 * view.zoom).clamp(24.0, 140.0);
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

    if resp.changed() {
        *dirty = true;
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
    let (start, end) = selection(ctx, &doc.text, pane);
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
    let show_subtitle = view.shows_subtitle();
    let show_footer = view.shows_footer();
    let res_dir = doc.resources_dir();
    let resource_md = selected_resource_markdown(view);

    let chapters_id = Id::new(("chapters_meta_store", pane));
    let mut chapters_store = ctx
        .data(|d| d.get_temp::<HashMap<usize, ChapterMeta>>(chapters_id))
        .unwrap_or_default();

    let workspace_bg = color(view.theme.editor);
    ui.painter().rect_filled(ui.max_rect(), 0.0, workspace_bg);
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

    if view.fit {
        let natural_h = (doc.format.height * PX_PER_MM).max(1.0);
        let natural_w = (doc.format.width * PX_PER_MM).max(1.0);
        let v_margin = (panel_h * 0.08).clamp(16.0, VERTICAL_BREATHING_MARGIN);
        let h_margin = (panel_w * 0.14).clamp(28.0, HORIZONTAL_BREATHING_MARGIN);
        let avail_h = (panel_h - v_margin).max(60.0);
        let avail_w = (panel_w - h_margin).max(60.0);
        let zoom_h = avail_h / natural_h;
        let zoom_w = avail_w / natural_w;
        view.zoom = zoom_h.min(zoom_w).clamp(0.2, 3.0);
    }

    egui::ScrollArea::both()
        .id_salt(("editor_scroll", pane))
        .auto_shrink([false, false])
        .max_width(panel_w)
        .max_height(panel_h)
        .show(ui, |ui| {
            ui.set_min_size(egui::vec2(panel_w, panel_h));

            let format = view.effective_format(&doc.format);
            let m = Metrics::new(&format, view.zoom);
            let (_, ink) = view.paper.colors();
            let size = format.font_size * view.zoom;
            let font = format.font_id(&view.font_names, size);
            let bold = format.bold_font_id(&view.font_names, size);
            let title_font = format.bold_font_id(
                &view.font_names,
                (format.title_font_size * view.zoom).max(10.0),
            );
            let subtitle_font = format.font_id(
                &view.font_names,
                (format.subtitle_font_size * view.zoom).max(9.0),
            );

            let _ = handle_resource_line_deletion(&ctx, doc, pane);

            let (galley, count, resource_placements) = layout::layout(
                ui,
                &doc.text,
                &format,
                m,
                font.clone(),
                bold.clone(),
                ink,
                Some(&res_dir),
            );
            let _ = &galley;
            pages = count;

            let chapter_map = chapter_indices_by_page(&doc.text, count);
            let show_default_first = chapter_map.is_empty() && doc.format.header_on_first;

            let content_h = count as f32 * (m.page_h + PAGE_GAP) + PAGE_GAP;
            let y_offset = if content_h < panel_h {
                (panel_h - content_h) * 0.5
            } else {
                0.0
            };

            let area_size = egui::vec2(
                ui.available_width().max(m.page_w + 2.0 * PAGE_GAP),
                content_h.max(panel_h),
            );
            let (area, background) = ui.allocate_exact_size(area_size, Sense::click());
            ui.painter().rect_filled(area, 0.0, workspace_bg);
            let x = area.center().x - m.page_w / 2.0;
            let top_y = area.top() + y_offset;
            let text_origin = egui::pos2(x + m.left, top_y + PAGE_GAP + m.top);

            background.context_menu(|ui| {
                draw_page_context_menu(ui, &ctx, doc, pane, resource_md.as_deref());
            });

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

                    if has_chapter_header {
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
            let height = (count - 1) as f32 * (m.page_h + PAGE_GAP) + m.text_h;
            let text_rect = Rect::from_min_size(
                egui::pos2(x + m.left - pad, top_y + PAGE_GAP + m.top - pad),
                egui::vec2(m.text_w + 4.0 * pad, height + 2.0 * pad),
            );
            let mut layouter = |ui: &egui::Ui, text: &str, _wrap: f32| {
                layout::layout(
                    ui,
                    text,
                    &format,
                    m,
                    font.clone(),
                    bold.clone(),
                    ink,
                    Some(&res_dir),
                )
                .0
            };
            let response = ui
                .allocate_new_ui(UiBuilder::new().max_rect(text_rect), |ui| {
                    ui.visuals_mut().text_cursor.stroke = Stroke::new(2.0_f32, ink);
                    let te_resp = ui.add(
                        TextEdit::multiline(&mut doc.text)
                            .id(editor_id(pane))
                            .frame(false)
                            .margin(Margin::symmetric(PAD, PAD))
                            .desired_width(m.text_w + 2.0 * pad)
                            .lock_focus(true)
                            .layouter(&mut layouter),
                    );
                    te_resp.context_menu(|ui| {
                        draw_page_context_menu(ui, &ctx, doc, pane, resource_md.as_deref());
                    });
                    te_resp
                })
                .inner;

            layout::paint_resource_images(ui, text_origin, m, &resource_placements, &res_dir);

            if response.changed() {
                doc.dirty = true;
            }
            if background.clicked() {
                response.request_focus();
            }
        });

    ctx.data_mut(|d| d.insert_temp(chapters_id, chapters_store));
    pages
}