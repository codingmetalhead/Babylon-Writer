//! Vista doble (estilo diff de editor de código) de una propuesta de Modificación directa.
//!
//! SOLO LEE: recibe `&Document` y nunca modifica el texto. Aplicar y Descartar salen como
//! intención (`Outcome`); el panel las ejecuta por `apply_clicked` (clic explícito del usuario).

use super::{prompt, AiState, ChangeKind, Target};
use crate::{document::Document, settings::ViewSettings, theme::color, ui::editor};
use eframe::egui::{
    self,
    text::{CCursor, LayoutJob, TextFormat},
    vec2, Align, Color32, Context, FontId, Frame, Margin, Rect, RichText, ScrollArea, Sense, Stroke,
};
use std::{
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

/// Caracteres de contexto sin cambios que se muestran antes y después del tramo modificado.
const CONTEXT_CHARS: usize = 2_500;
/// Tope de celdas de la tabla LCS; por encima se marca todo el tramo como reemplazado.
const MAX_LCS_CELLS: usize = 4_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Same,
    Del,
    Ins,
}

/// Tramo del diff por palabras. `left` es el texto actual y `right` el propuesto.
#[derive(Clone, Debug)]
pub struct Seg {
    pub op: Op,
    pub left: String,
    pub right: String,
}

/// Palabras con los espacios que las siguen (el primer trozo puede traer espacios iniciales).
fn words(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let mut in_ws = false;
    let mut seen_word = false;
    for (i, c) in s.char_indices() {
        if c.is_whitespace() {
            in_ws = true;
        } else {
            if in_ws && seen_word {
                out.push(&s[start..i]);
                start = i;
            }
            in_ws = false;
            seen_word = true;
        }
    }
    if start < s.len() {
        out.push(&s[start..]);
    }
    out
}

/// Recorta original y reemplazo al tramo mínimo que cambia, en límites de palabra.
/// Devuelve (caracteres de prefijo en el original, caracteres de sufijo en el original,
/// original recortado, reemplazo recortado).
pub fn tighten_edit(original: &str, replacement: &str) -> (usize, usize, String, String) {
    let a = words(original);
    let b = words(replacement);
    if a.is_empty() && b.is_empty() {
        return (0, 0, original.to_owned(), replacement.to_owned());
    }
    let ka: Vec<&str> = a.iter().map(|w| w.trim()).collect();
    let kb: Vec<&str> = b.iter().map(|w| w.trim()).collect();
    let mut pre = 0;
    while pre < a.len() && pre < b.len() && ka[pre] == kb[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < a.len().saturating_sub(pre) && suf < b.len().saturating_sub(pre) && ka[a.len() - 1 - suf] == kb[b.len() - 1 - suf]
    {
        suf += 1;
    }
    if pre == 0 && suf == 0 {
        return (0, 0, original.to_owned(), replacement.to_owned());
    }
    let pre_a: usize = a[..pre].iter().map(|w| w.chars().count()).sum();
    let suf_a: usize = if suf == 0 {
        0
    } else {
        a[a.len() - suf..].iter().map(|w| w.chars().count()).sum()
    };
    let pre_b: usize = b[..pre].iter().map(|w| w.chars().count()).sum();
    let suf_b: usize = if suf == 0 {
        0
    } else {
        b[b.len() - suf..].iter().map(|w| w.chars().count()).sum()
    };
    let o_len = original.chars().count();
    let r_len = replacement.chars().count();
    let o_end = o_len.saturating_sub(suf_a).max(pre_a);
    let r_end = r_len.saturating_sub(suf_b).max(pre_b);
    let orig_t = prompt::char_slice(original, pre_a, o_end);
    let repl_t = prompt::char_slice(replacement, pre_b, r_end);
    if orig_t.trim().is_empty() && repl_t.trim().is_empty() {
        return (0, 0, original.to_owned(), replacement.to_owned());
    }
    (pre_a, suf_a, orig_t, repl_t)
}

/// Diff por palabras entre el texto actual y el propuesto.
pub fn word_diff(old: &str, new: &str) -> Vec<Seg> {
    let a = words(old);
    let b = words(new);
    let ka: Vec<&str> = a.iter().map(|w| w.trim()).collect();
    let kb: Vec<&str> = b.iter().map(|w| w.trim()).collect();
    let mut pre = 0;
    while pre < a.len() && pre < b.len() && ka[pre] == kb[pre] {
        pre += 1;
    }
    let mut suf = 0;
    while suf < a.len() - pre && suf < b.len() - pre && ka[a.len() - 1 - suf] == kb[b.len() - 1 - suf] {
        suf += 1;
    }
    let n = a.len() - pre - suf;
    let m = b.len() - pre - suf;
    let mut raw: Vec<(Op, &str, &str)> = Vec::new();
    for i in 0..pre {
        raw.push((Op::Same, a[i], b[i]));
    }
    let (am, bm) = (&a[pre..pre + n], &b[pre..pre + m]);
    let (kam, kbm) = (&ka[pre..pre + n], &kb[pre..pre + m]);
    if n == 0 || m == 0 || n * m > MAX_LCS_CELLS {
        for w in am {
            raw.push((Op::Del, w, ""));
        }
        for w in bm {
            raw.push((Op::Ins, "", w));
        }
    } else {
        let w = m + 1;
        let mut t = vec![0u32; (n + 1) * (m + 1)];
        for i in (0..n).rev() {
            for j in (0..m).rev() {
                t[i * w + j] = if kam[i] == kbm[j] {
                    t[(i + 1) * w + j + 1] + 1
                } else {
                    t[(i + 1) * w + j].max(t[i * w + j + 1])
                };
            }
        }
        let (mut i, mut j) = (0, 0);
        while i < n && j < m {
            if kam[i] == kbm[j] {
                raw.push((Op::Same, am[i], bm[j]));
                i += 1;
                j += 1;
            } else if t[(i + 1) * w + j] >= t[i * w + j + 1] {
                raw.push((Op::Del, am[i], ""));
                i += 1;
            } else {
                raw.push((Op::Ins, "", bm[j]));
                j += 1;
            }
        }
        while i < n {
            raw.push((Op::Del, am[i], ""));
            i += 1;
        }
        while j < m {
            raw.push((Op::Ins, "", bm[j]));
            j += 1;
        }
    }
    for i in 0..suf {
        raw.push((Op::Same, a[a.len() - suf + i], b[b.len() - suf + i]));
    }

    // Une tramos contiguos; en cada bloque de cambios van primero las bajas y luego las altas.
    let mut out: Vec<Seg> = Vec::new();
    let (mut del, mut ins) = (String::new(), String::new());
    let flush = |out: &mut Vec<Seg>, del: &mut String, ins: &mut String| {
        if !del.is_empty() {
            out.push(Seg {
                op: Op::Del,
                left: std::mem::take(del),
                right: String::new(),
            });
        }
        if !ins.is_empty() {
            out.push(Seg {
                op: Op::Ins,
                left: String::new(),
                right: std::mem::take(ins),
            });
        }
    };
    for (op, l, r) in raw {
        match op {
            Op::Del => del.push_str(l),
            Op::Ins => ins.push_str(r),
            Op::Same => {
                flush(&mut out, &mut del, &mut ins);
                match out.last_mut() {
                    Some(last) if last.op == Op::Same => {
                        last.left.push_str(l);
                        last.right.push_str(r);
                    }
                    _ => out.push(Seg {
                        op: Op::Same,
                        left: l.to_owned(),
                        right: r.to_owned(),
                    }),
                }
            }
        }
    }
    flush(&mut out, &mut del, &mut ins);
    out
}

/// Misma paleta y mismos tramos que la vista doble, en una sola línea (tarjeta).
pub fn inline_diff_job(old: &str, new: &str, muted: Color32, width: f32) -> LayoutJob {
    let segs = word_diff(old, new);
    let red = Color32::from_rgb(235, 110, 110);
    let green = Color32::from_rgb(110, 205, 130);
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let font = FontId::proportional(13.0);
    let plain = |col: Color32| TextFormat {
        font_id: font.clone(),
        color: col,
        ..Default::default()
    };
    for seg in &segs {
        match seg.op {
            Op::Same => {
                // El texto igual se muestra apagado a ambos lados de lo que cambia.
                if !seg.left.is_empty() {
                    job.append(&seg.left, 0.0, plain(muted));
                }
            }
            Op::Del => {
                if !seg.left.is_empty() {
                    job.append(
                        &seg.left,
                        0.0,
                        TextFormat {
                            background: Color32::from_rgba_unmultiplied(220, 80, 80, 45),
                            strikethrough: Stroke::new(1.0_f32, red),
                            ..plain(red)
                        },
                    );
                }
            }
            Op::Ins => {
                if !seg.right.is_empty() {
                    job.append(
                        &seg.right,
                        0.0,
                        TextFormat {
                            background: Color32::from_rgba_unmultiplied(80, 200, 120, 45),
                            ..plain(green)
                        },
                    );
                }
            }
        }
    }
    job
}

/// Bajas y altas de un diff por palabras (para que tarjeta y vista doble coincidan).
pub fn del_ins_spans(segs: &[Seg]) -> (Vec<String>, Vec<String>) {
    let dels = segs
        .iter()
        .filter(|s| s.op == Op::Del)
        .map(|s| s.left.clone())
        .collect();
    let ins = segs
        .iter()
        .filter(|s| s.op == Op::Ins)
        .map(|s| s.right.clone())
        .collect();
    (dels, ins)
}

/// Lo que muestran las dos hojas: contexto, tramo reemplazado y contexto.
#[derive(Clone)]
#[allow(dead_code)]
pub struct Preview {
    pub before: String,
    pub after: String,
    pub before_cut: usize,
    pub after_cut: usize,
    pub segs: Vec<Seg>,
    pub start: usize,
    pub end: usize,
}

/// Arma la vista previa con EL MISMO rango que usará `apply_text` (misma resolución).
pub fn build_preview(text: &str, target: &Target, replacement: &str, sel: (usize, usize)) -> Preview {
    let (s, e, original) =
        prompt::resolve_text_target(text, target.start, target.end, &target.original, sel, sel.1);
    let len = text.chars().count();
    let b0 = s.saturating_sub(CONTEXT_CHARS);
    let a1 = (e + CONTEXT_CHARS).min(len);
    Preview {
        before: prompt::char_slice(text, b0, s),
        after: prompt::char_slice(text, e, a1),
        before_cut: b0,
        after_cut: len - a1,
        segs: word_diff(&original, replacement),
        start: s,
        end: e,
    }
}

pub(super) struct Cache {
    key: u64,
    preview: Preview,
}

fn key_of(cur: usize, text: &str, t: &Target, replacement: &str, sel: (usize, usize)) -> u64 {
    let mut h = DefaultHasher::new();
    (cur, text, t.start, t.end, &t.original, replacement, sel).hash(&mut h);
    h.finish()
}

/// Intención del usuario en la vista doble. El panel la ejecuta.
#[derive(Default)]
pub struct Outcome {
    pub apply: Option<usize>,
    pub discard: Option<usize>,
    /// «Pedir cambio» sobre la propuesta abierta (clave: el original anclado).
    pub revise: Option<String>,
    pub revise_undo: Option<String>,
    pub close: bool,
}

struct Palette {
    text: Color32,
    muted: Color32,
    red: Color32,
    green: Color32,
}

/// Devuelve el trabajo de maquetado y el índice de carácter donde empieza el cambio.
fn build_job(p: &Preview, right: bool, width: f32, c: &Palette) -> (LayoutJob, usize) {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let font = FontId::proportional(14.0);
    let plain = |col: Color32| TextFormat {
        font_id: font.clone(),
        color: col,
        ..Default::default()
    };
    let chars = std::cell::Cell::new(0usize);
    let add = |job: &mut LayoutJob, s: &str, f: TextFormat| {
        if !s.is_empty() {
            chars.set(chars.get() + s.chars().count());
            job.append(s, 0.0, f);
        }
    };
    if p.before_cut > 0 {
        add(
            &mut job,
            &format!("… ({} caracteres anteriores sin cambios)\n", p.before_cut),
            plain(c.muted),
        );
    }
    add(&mut job, &p.before, plain(c.muted));
    let change_at = chars.get();
    for seg in p.segs.iter() {
        match (seg.op, right) {
            (Op::Same, false) => add(&mut job, &seg.left, plain(c.text)),
            (Op::Same, true) => add(&mut job, &seg.right, plain(c.text)),
            (Op::Del, false) => add(
                &mut job,
                &seg.left,
                TextFormat {
                    background: Color32::from_rgba_unmultiplied(220, 80, 80, 60),
                    strikethrough: Stroke::new(1.0_f32, c.red),
                    ..plain(c.red)
                },
            ),
            (Op::Ins, true) => add(
                &mut job,
                &seg.right,
                TextFormat {
                    background: Color32::from_rgba_unmultiplied(80, 200, 120, 60),
                    ..plain(c.green)
                },
            ),
            _ => {}
        }
    }
    add(&mut job, &p.after, plain(c.muted));
    if p.after_cut > 0 {
        add(
            &mut job,
            &format!("\n… ({} caracteres posteriores sin cambios)", p.after_cut),
            plain(c.muted),
        );
    }
    (job, change_at)
}

/// Hoja lateral con el texto actual (izquierda) y el propuesto (derecha).
pub fn show(ctx: &Context, view: &ViewSettings, doc: &Document, st: &mut AiState) -> Outcome {
    let mut out = Outcome::default();
    let text_idx: Vec<usize> = st
        .changes
        .iter()
        .enumerate()
        .filter(|(_, c)| matches!(c, ChangeKind::Text { .. }))
        .map(|(i, _)| i)
        .collect();
    let Some(mut cur) = st.diff_open else {
        return out;
    };
    if !text_idx.contains(&cur) {
        match text_idx.first() {
            Some(&i) => {
                cur = i;
                st.diff_open = Some(i);
                st.diff_center = true;
            }
            None => {
                st.diff_open = None;
                return out;
            }
        }
    }
    let ChangeKind::Text { target, replacement, blocked } = st.changes[cur].clone() else {
        return out;
    };

    let sel = editor::selection(ctx, &doc.text, target.pane);
    let key = key_of(cur, &doc.text, &target, &replacement, sel);
    if st.diff_cache.as_ref().map_or(true, |c| c.key != key) {
        st.diff_cache = Some(Cache {
            key,
            preview: build_preview(&doc.text, &target, &replacement, sel),
        });
    }
    let preview = st.diff_cache.as_ref().map(|c| c.preview.clone()).unwrap();

    let theme = view.theme;
    let pal = Palette {
        text: color(theme.text),
        muted: color(theme.muted),
        red: Color32::from_rgb(235, 110, 110),
        green: Color32::from_rgb(110, 205, 130),
    };
    // Recorte grande permitido (el autor pidió recortar): Aplicar pide una segunda confirmación.
    let cut_warn = if blocked.is_none() {
        prompt::massive_shrink(&target.original, &replacement)
    } else {
        None
    };
    let confirming = cut_warn.is_some() && st.cut_confirm == Some(super::cut_key(&target, &replacement));
    let pos = text_idx.iter().position(|&i| i == cur).unwrap_or(0);
    let total = text_idx.len();
    let mut go: Option<usize> = None;
    let center = st.diff_center;

    let screen = ctx.screen_rect();
    let win_w = 760.0_f32.min((screen.width() - 80.0).max(420.0));
    let win_h = 620.0_f32.min((screen.height() - 80.0).max(320.0));
    let win_pos = screen.center() - vec2(win_w, win_h) / 2.0;
    egui::Window::new("Cambios propuestos")
        .id(egui::Id::new("ai_diff_window"))
        .resizable(true)
        .collapsible(false)
        .default_pos(win_pos)
        .default_size(vec2(win_w, win_h))
        .min_width(420.0)
        .max_width((screen.width() - 40.0).max(420.0))
        .max_height((screen.height() - 40.0).max(320.0))
        .frame(
            Frame::new()
                .fill(crate::theme::color_a(
                    theme.panel,
                    view.surface_alpha(crate::settings::Surface::Cards),
                ))
                .stroke(Stroke::new(1.0_f32, color(theme.border)))
                .inner_margin(Margin::same(10)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Modificación directa ({}/{total})", pos + 1))
                        .strong()
                        .color(pal.text),
                );
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(egui_remixicon::icons::CLOSE_LINE).on_hover_text("Cerrar vista de cambios").clicked() {
                        out.close = true;
                    }
                    if total > 1 {
                        if ui.button("Siguiente ▶").clicked() {
                            go = Some(text_idx[(pos + 1) % total]);
                        }
                        if ui.button("◀ Anterior").clicked() {
                            go = Some(text_idx[(pos + total - 1) % total]);
                        }
                    }
                });
            });
            ui.label(
                RichText::new(prompt::change_summary(&target.original, &replacement))
                    .small()
                    .color(pal.muted),
            );
            if let Some(w) = blocked.as_ref() {
                ui.label(RichText::new(w).color(Color32::from_rgb(200, 80, 70)));
                ui.label(
                    RichText::new("Aplicar está desactivado para no borrar de más.")
                        .small()
                        .color(pal.muted),
                );
            } else {
                ui.label(
                    RichText::new("Nada se modifica hasta que pulses Aplicar. Podés deshacer y rehacer desde el chat.")
                        .small()
                        .color(pal.muted),
                );
            }
            if let Some(w) = cut_warn.as_ref() {
                ui.label(RichText::new(format!("\u{26a0} {w}")).color(Color32::from_rgb(200, 80, 70)));
                ui.label(
                    RichText::new("Pediste recortar: Aplicar pide una confirmación (pulsalo dos veces).")
                        .small()
                        .color(pal.muted),
                );
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("\u{25a0}").color(Color32::from_rgb(235, 200, 60)));
                ui.label(RichText::new("modificado / movido").small().color(pal.muted));
                ui.label(RichText::new("\u{25a0}").color(pal.red));
                ui.label(RichText::new("eliminado").small().color(pal.muted));
                ui.label(RichText::new("\u{25a0}").color(pal.green));
                ui.label(RichText::new("nuevo").small().color(pal.muted));
            });
            ui.add_space(4.0);

            egui::TopBottomPanel::bottom("ai_diff_bottom")
                .resizable(false)
                .frame(Frame::new())
                .show_inside(ui, |ui| {
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        let apply_label = if confirming { "Confirmar y aplicar" } else { "Aplicar" };
                        if ui.add_enabled(blocked.is_none(), egui::Button::new(apply_label)).clicked() {
                            out.apply = Some(cur);
                        }
                        if ui.button("Descartar").clicked() {
                            out.discard = Some(cur);
                        }
                    });
                    ui.add_space(4.0);
                    {
                        ui.add_space(2.0);
                        let key = target.original.clone();
                        let busy = st.revise.is_some() || st.stream.is_some();
                        let id = egui::Id::new(("ai_diff_revise_input", &key));
                        let focused = ui.memory(|m| m.has_focus(id));
                        // Enter envía; Shift+Enter hace un salto de línea.
                        let enter = focused
                            && ui.input_mut(|inp| !inp.modifiers.shift && inp.consume_key(egui::Modifiers::NONE, egui::Key::Enter));
                        let has_hist = super::revise::history_len(&st.revise_hist, &key) > 0;
                        let buf = super::revise::input_for(&mut st.revise_inputs, &key);
                        ui.horizontal(|ui| {
                            ui.add(
                                egui::TextEdit::multiline(buf)
                                    .id(id)
                                    .desired_rows(1)
                                    .desired_width((ui.available_width() - 110.0).max(80.0))
                                    .hint_text("Pedir cambio: p. ej. en vez de cuchillo, espada"),
                            );
                            let can = !busy && !buf.trim().is_empty();
                            if ui.add_enabled(can, egui::Button::new("Pedir cambio")).clicked() || (enter && can) {
                                out.revise = Some(key.clone());
                            }
                        });
                        if has_hist && ui.small_button("Deshacer cambio de propuesta").clicked() {
                            out.revise_undo = Some(key.clone());
                        }
                    }
                });

            egui::CentralPanel::default()
                .frame(Frame::new())
                .show_inside(ui, |ui| {
                    ui.columns(2, |cols| {
                        cols[0].label(RichText::new("Texto actual").strong().small().color(pal.muted));
                        cols[1].label(RichText::new("Texto propuesto").strong().small().color(pal.muted));
                    });
                    ui.separator();
                    // Un solo scroll para las dos hojas: el desplazamiento queda sincronizado.
                    ScrollArea::vertical()
                        .id_salt(("ai_diff_scroll", cur))
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            ui.columns(2, |cols| {
                                for (k, col) in cols.iter_mut().enumerate() {
                                    let width = col.available_width();
                                    let (job, change_at) = build_job(&preview, k == 1, width, &pal);
                                    let galley = col.fonts(|f| f.layout_job(job));
                                    let (rect, _) = col.allocate_exact_size(galley.size(), Sense::hover());
                                    let y = galley.pos_from_ccursor(CCursor::new(change_at)).min.y;
                                    col.painter().galley(rect.min, galley, pal.text);
                                    if k == 0 && center {
                                        let focus = Rect::from_min_size(
                                            rect.min + vec2(0.0, (y - 30.0).max(0.0)),
                                            vec2(width, 80.0),
                                        );
                                        col.scroll_to_rect(focus, Some(Align::Center));
                                    }
                                }
                            });
                        });
                });
        });

    if center {
        st.diff_center = false;
        ctx.request_repaint();
    }
    if let Some(i) = go {
        st.diff_open = Some(i);
        st.diff_center = true;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target(start: usize, end: usize, original: &str) -> Target {
        Target {
            tab: None,
            pane: 0,
            start,
            end,
            original: original.to_owned(),
            from_selection: false,
        }
    }

    #[test]
    fn word_diff_marks_only_changed_words() {
        let segs = word_diff("el gato gris duerme", "el gato blanco duerme");
        let dels: Vec<&str> = segs.iter().filter(|s| s.op == Op::Del).map(|s| s.left.as_str()).collect();
        let ins: Vec<&str> = segs.iter().filter(|s| s.op == Op::Ins).map(|s| s.right.as_str()).collect();
        assert_eq!(dels, vec!["gris "]);
        assert_eq!(ins, vec!["blanco "]);
        let left: String = segs.iter().map(|s| s.left.as_str()).collect();
        let right: String = segs.iter().map(|s| s.right.as_str()).collect();
        assert_eq!(left, "el gato gris duerme");
        assert_eq!(right, "el gato blanco duerme");
    }

    #[test]
    fn word_diff_handles_insert_delete_and_rewrite() {
        let ins = word_diff("", "texto nuevo");
        assert_eq!(ins.len(), 1);
        assert_eq!(ins[0].op, Op::Ins);
        let del = word_diff("viejo", "");
        assert_eq!(del[0].op, Op::Del);
        let a = "Se adelanta y entra el cuchillo bajo la barbilla.";
        let b = "El muchacho no espera el tajo. Se adelanta medio paso y la punta entra bajo la barbilla.";
        let segs = word_diff(a, b);
        let left: String = segs.iter().map(|s| s.left.as_str()).collect();
        let right: String = segs.iter().map(|s| s.right.as_str()).collect();
        assert_eq!(left, a);
        assert_eq!(right, b);
        assert!(segs.iter().any(|s| s.op == Op::Same));
    }

    #[test]
    fn preview_uses_the_exact_range_that_apply_would_use() {
        let text = "AAA SEL BBB";
        let t = target(4, 7, "SEL");
        let p = build_preview(text, &t, "NUEVO", (4, 7));
        assert_eq!((p.start, p.end), (4, 7));
        assert_eq!(p.before, "AAA ");
        assert_eq!(p.after, " BBB");
        // El texto se movió: se relocaliza igual que en apply_text.
        let moved = "XX AAA SEL BBB";
        let p = build_preview(moved, &t, "NUEVO", (0, 0));
        assert_eq!((p.start, p.end), (7, 10));
        // La vista previa solo lee: el texto original no cambia.
        assert_eq!(text, "AAA SEL BBB");
    }

    #[test]
    fn tighten_strips_common_prefix_and_suffix_at_word_boundaries() {
        let old = "El cuarto salta sobre el desorden. La espada sube y corta. El muchacho ya está agachado.";
        let new = "El cuarto salta sobre el desorden. Con un rápido movimiento, la espada corta. El muchacho ya está agachado.";
        let (pre, suf, o, r) = tighten_edit(old, new);
        assert!(pre > 0 && suf > 0, "pre={pre} suf={suf}");
        assert!(!o.contains("El cuarto salta"), "{o}");
        assert!(!r.contains("El muchacho ya está agachado"), "{r}");
        assert!(o.contains("La espada sube y corta") || o.contains("espada sube y"), "{o}");
        assert!(r.contains("rápido movimiento") || r.contains("rapido movimiento") || r.contains("la espada corta") || r.contains("Con un"), "{r}");
        // El recorte + los afijos reconstruyen el original.
        let head: String = old.chars().take(pre).collect();
        let tail: String = old.chars().skip(old.chars().count() - suf).collect();
        assert_eq!(format!("{head}{o}{tail}"), old);
    }

    #[test]
    fn card_and_two_column_share_the_same_word_diff_deletions() {
        let old = "El cuarto salta sobre el desorden. La espada sube y corta.";
        let new = "El cuarto salta sobre el desorden. Con un rápido movimiento, la espada corta.";
        let (_, _, o, r) = tighten_edit(old, new);
        let segs = word_diff(&o, &r);
        let (dels, ins) = del_ins_spans(&segs);
        assert!(!dels.is_empty(), "tiene que haber bajas");
        assert!(!ins.is_empty(), "tiene que haber altas");
        // Lo que se borra en la tarjeta es exactamente lo que se borra a la izquierda.
        let left_deleted: String = dels.concat();
        assert!(left_deleted.contains("sube") || left_deleted.contains("La") || left_deleted.contains("espada"), "{left_deleted}");
        // Nada de las frases iguales queda como baja o alta.
        assert!(!dels.iter().any(|d| d.contains("cuarto salta")), "{dels:?}");
        assert!(!ins.iter().any(|i| i.contains("cuarto salta")), "{ins:?}");
        let left: String = segs.iter().map(|s| s.left.as_str()).collect();
        let right: String = segs.iter().map(|s| s.right.as_str()).collect();
        assert_eq!(left, o);
        assert_eq!(right, r);
    }
}