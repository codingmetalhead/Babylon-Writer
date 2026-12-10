//! Interfaz del chat lateral.

use super::{
    diffview, lock, poll, prompt, propose_last_reply, refresh_models, send, stop, apply_all_clicked,
    apply_clicked, redo_last, undo_last, AiState, ChangeKind, ModelsState, Role, Scope, NEED_FILE,
    REQUEST_TIMEOUT_SECS,
};
use crate::{
    document::Document,
    settings::{ViewSettings, WorkbenchSection},
    theme::color,
    ui::editor,
};
use eframe::egui::{
    self,
    text::{LayoutJob, TextFormat},
    Align, Color32, Context, FontId, Frame, Id, Key, Layout, Margin, RichText, ScrollArea, Stroke,
};

#[derive(Default)]
struct Act {
    close: bool,
    refresh: bool,
    send: bool,
    review: bool,
    stop: bool,
    clear: bool,
    apply_all: bool,
    apply_one: Option<usize>,
    discard_one: Option<usize>,
    revise: Option<String>,
    revise_undo: Option<String>,
    discard_all: bool,
    propose: bool,
    undo: bool,
    redo: bool,
    jump_note: Option<u64>,
    view_diff: Option<usize>,
    save: bool,
    summary_toggle: bool,
    summary_save: bool,
    summary_regen: bool,
    bg_pause: bool,
    bg_stop: bool,
    bg_start: bool,
    bg_regen: bool,
}

pub fn show(ctx: &Context, view: &mut ViewSettings, doc: &mut Document) {
    let shared = super::state(ctx);
    let mut guard = lock(&shared);
    let st: &mut AiState = &mut guard;
    if st.open && !st.was_open {
        refresh_models(ctx, st);
        if !st.settings.bg_summary {
            super::prepare_summary_if_needed(ctx, st, view, doc, false);
        }
    }
    st.was_open = st.open;
    poll(ctx, st, view, doc);
    if !st.settings.enabled || !st.open {
        return;
    }

    let theme = view.theme;
    let text_c = color(theme.text);
    let muted = color(theme.muted);
    let accent = color(theme.accent);
    let card = crate::theme::color_a(
        theme.card,
        view.surface_alpha(crate::settings::Surface::Cards),
    );
    let red = Color32::from_rgb(230, 100, 100);
    let has_file = doc.path.is_some();
    let (sel_a, sel_b) = if has_file {
        editor::selection(ctx, &doc.text, view.focused_pane)
    } else {
        (0, 0)
    };
    let has_sel = sel_a < sel_b;
    let streaming = st.stream.is_some();
    let thinking_secs = st
        .stream
        .as_ref()
        .map(|s| s.started.elapsed().as_secs())
        .unwrap_or(0);
    let mut act = Act::default();

    let panel_width = st.settings.panel_width.clamp(260.0, 560.0);
    let panel = egui::SidePanel::right("ai_assistant_panel")
        .resizable(false)
        .exact_width(panel_width)
        .frame(
            Frame::new()
                .fill(crate::theme::color_a(theme.panel, view.chrome_alpha()))
                .stroke(Stroke::new(1.0_f32, color(theme.border)))
                .inner_margin(Margin::same(10)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{} Asistente de escritura",
                        egui_remixicon::icons::SPARKLING_LINE
                    ))
                    .strong()
                    .color(text_c),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .button(egui_remixicon::icons::CLOSE_LINE)
                        .on_hover_text("Cerrar")
                        .clicked()
                    {
                        act.close = true;
                    }
                });
            });
            ui.add_space(4.0);

            if !has_file {
                ui.add_space(24.0);
                ui.vertical_centered(|ui| {
                    ui.label(RichText::new(NEED_FILE).size(15.0).color(muted));
                });
                return;
            }

            // La configuración puede crecer (MCP desplegado). La limitamos y le
            // damos scroll propio para que nunca empuje a cero el chat ni los
            // controles de abajo.
            let cfg_max = (ui.available_height() * 0.55).max(120.0);
            ScrollArea::vertical()
                .id_salt("ai_config")
                .max_height(cfg_max)
                .auto_shrink([false, true])
                .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Modelo");
                let before = st.settings.model.clone();
                let shown = if before.is_empty() {
                    "(sin modelo)".to_owned()
                } else {
                    before.clone()
                };
                egui::ComboBox::from_id_salt("ai_model_combo")
                    .width((ui.available_width() - 40.0).max(80.0))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for m in &st.models {
                            ui.selectable_value(&mut st.settings.model, m.clone(), m);
                        }
                    });
                if ui
                    .button(egui_remixicon::icons::REFRESH_LINE)
                    .on_hover_text("Actualizar lista de modelos")
                    .clicked()
                {
                    act.refresh = true;
                }
                if st.settings.model != before {
                    act.save = true;
                }
            });
            match &st.models_state {
                ModelsState::Failed(e) => {
                    ui.label(RichText::new(e).color(red));
                    if ui.button("Reintentar").clicked() {
                        act.refresh = true;
                    }
                }
                ModelsState::Loading | ModelsState::Unknown => {
                    ui.label(
                        RichText::new("Buscando modelos en Ollama…")
                            .color(muted)
                            .small(),
                    );
                }
                ModelsState::Ready => {}
            }
            ui.horizontal(|ui| {
                if ui
                    .small_button("Resumen")
                    .on_hover_text("Ver y editar el resumen del capítulo que usa el asistente")
                    .clicked()
                {
                    act.summary_toggle = true;
                }
                if st.summary.as_ref().is_some_and(|c| c.edited) {
                    ui.label(RichText::new("editado por vos").small().color(muted));
                }
            });
            bg_section(ui, st, &mut act, muted);
            mcp_section(ui, st, &mut act, muted, red);
            ui.add_space(4.0);
                });

            egui::TopBottomPanel::bottom("ai_bottom")
                .resizable(false)
                .frame(Frame::new())
                .show_inside(ui, |ui| {
                    ui.add_space(6.0);
                    if streaming {
                        ui.horizontal(|ui| {
                            ui.spinner();
                            let phase = if st.chunk_job.is_some() {
                                "Procesando"
                            } else if st.stream.as_ref().map_or(true, |s| s.buf.is_empty()) {
                                "Pensando"
                            } else {
                                "Escribiendo"
                            };
                            ui.label(
                                RichText::new(format!("{phase}… {thinking_secs}s")).color(text_c),
                            );
                            if ui.button("Cancelar").clicked() {
                                act.stop = true;
                            }
                        });
                        ui.label(
                            RichText::new(format!(
                                "Se corta si Ollama pasa {REQUEST_TIMEOUT_SECS} s sin enviar datos. La primera carga del modelo puede tardar."
                            ))
                            .small()
                            .color(muted),
                        );
                        ui.add_space(6.0);
                    }

                    if !st.changes.is_empty() {
                        let n_act = st
                            .changes
                            .iter()
                            .filter(|c| c.is_applyable())
                            .count();
                        Frame::new()
                            .fill(card)
                            .stroke(Stroke::new(1.0_f32, accent))
                            .corner_radius(8.0)
                            .inner_margin(Margin::same(8))
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                if n_act > 0 {
                                    ui.label(
                                        RichText::new(if n_act == 1 {
                                            "¿Aplico esta propuesta?".to_owned()
                                        } else {
                                            format!("¿Aplico estas {n_act} propuestas?")
                                        })
                                        .strong()
                                        .color(text_c),
                                    );
                                    ui.label(
                                        RichText::new("Nada se modifica hasta que lo confirmes.")
                                            .small()
                                            .color(muted),
                                    );
                                } else {
                                    ui.label(RichText::new("Comentario del asistente").strong().color(text_c));
                                    ui.label(RichText::new("No modifica el texto.").small().color(muted));
                                }
                                ScrollArea::vertical()
                                    .id_salt("ai_changes")
                                    .max_height(260.0)
                                    .auto_shrink([false, true])
                                    .show(ui, |ui| {
                                        for (i, change) in st.changes.iter().enumerate() {
                                            ui.add_space(4.0);
                                            Frame::new()
                                                .stroke(Stroke::new(1.0_f32, color(theme.border)))
                                                .corner_radius(6.0)
                                                .inner_margin(Margin::same(6))
                                                .show(ui, |ui| {
                                                    ui.set_width(ui.available_width());
                                                    match change {
                                                        ChangeKind::Text { target, replacement, blocked } => {
                                                            let title = match super::revise::meta_for(&st.card_meta, &target.original) {
                                                                Some(m) => format!("Propuesta {}/{} · Modificación directa", m.index, m.total),
                                                                None => "Propuesta · Modificación directa".to_owned(),
                                                            };
                                                            ui.label(RichText::new(title).strong().color(text_c));
                                                            if let Some(m) = super::revise::meta_for(&st.card_meta, &target.original) {
                                                                if !m.reason.is_empty() {
                                                                    ui.label(RichText::new(format!("Motivo: {}", m.reason)).small().color(muted));
                                                                }
                                                            }
                                                            ui.label(
                                                                RichText::new(prompt::change_summary(&target.original, replacement))
                                                                    .color(text_c),
                                                            );
                                                            let info = if target.start == target.end {
                                                                "Se insertará en el cursor.".to_owned()
                                                            } else {
                                                                format!(
                                                                    "Reemplaza {} caracteres del documento activo.",
                                                                    target.end - target.start
                                                                )
                                                            };
                                                            ui.label(RichText::new(info).small().color(muted));
                                                            if let Some(w) = blocked {
                                                                ui.label(RichText::new(w).color(Color32::from_rgb(200, 80, 70)));
                                                                ui.label(RichText::new("Aplicar está desactivado para no borrar de más.").small().color(muted));
                                                            }
                                                            ui.label(super::diffview::inline_diff_job(
                                                                &target.original,
                                                                replacement,
                                                                muted,
                                                                ui.available_width(),
                                                            ));
                                                        }
                                                        ChangeKind::Note { draft } => {
                                                            ui.label(RichText::new("Propuesta · Notas").strong().color(text_c));
                                                            ui.label(RichText::new("No modifica el texto · comentario").small().color(muted));
                                                            if !draft.quote.is_empty() {
                                                                if draft.range.is_some() {
                                                                    ui.label(
                                                                        RichText::new(format!("«{}»", clip(&draft.quote, 140)))
                                                                            .italics()
                                                                            .small()
                                                                            .color(muted),
                                                                    );
                                                                } else {
                                                                    ui.label(
                                                                        RichText::new(format!(
                                                                            "No ubiqué la cita «{}»; se guardará como nota general.",
                                                                            clip(&draft.quote, 80)
                                                                        ))
                                                                        .small()
                                                                        .color(muted),
                                                                    );
                                                                }
                                                            }
                                                            if let Some(s) = draft.score {
                                                                ui.label(RichText::new(format!("Puntaje: {s}/10")).small().color(muted));
                                                            }
                                                            ui.label(RichText::new(&draft.note).color(text_c));
                                                        }
                                                        ChangeKind::Comment { draft } => {
                                                            ui.label(RichText::new("Comentario · valoración general").strong().color(text_c));
                                                            ui.label(RichText::new("No modifica el texto · comentario").small().color(muted));
                                                            if let Some(s) = draft.score {
                                                                ui.label(RichText::new(format!("Puntaje: {s}/10")).small().color(muted));
                                                            }
                                                            ui.label(RichText::new(&draft.note).color(text_c));
                                                        }
                                                    }
                                                    ui.horizontal(|ui| {
                                                        let is_comment = matches!(change, ChangeKind::Comment { .. });
                                                        let applyable = change.is_applyable();
                                                        if matches!(change, ChangeKind::Text { .. })
                                                            && ui.button("Ver cambios").clicked()
                                                        {
                                                            act.view_diff = Some(i);
                                                        }
                                                        if ui.add_enabled(applyable, egui::Button::new(if is_comment || matches!(change, ChangeKind::Note { draft } if draft.range.is_none()) { "Aplicar como nota general" } else { "Aplicar propuesta" })).clicked() {
                                                            act.apply_one = Some(i);
                                                        }
                                                        if ui
                                                            .button(if is_comment { "Descartar comentario" } else { "Descartar" })
                                                            .clicked()
                                                        {
                                                            act.discard_one = Some(i);
                                                        }
                                                    });
                                                    if let ChangeKind::Text { target, .. } = change {
                                                        ui.add_space(2.0);
                                                        let key = target.original.clone();
                                                        let busy = st.revise.is_some() || streaming;
                                                        let id = Id::new(("ai_revise_input", &key));
                                                        let focused = ui.memory(|m| m.has_focus(id));
                                                        // Enter envía; Shift+Enter hace un salto de línea.
                                                        let enter = focused
                                                            && ui.input_mut(|inp| !inp.modifiers.shift && inp.consume_key(egui::Modifiers::NONE, Key::Enter));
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
                                                                act.revise = Some(key.clone());
                                                            }
                                                        });
                                                        if has_hist && ui.small_button("Deshacer cambio de propuesta").clicked() {
                                                            act.revise_undo = Some(key.clone());
                                                        }
                                                    }
                                                });
                                        }
                                    });
                                if n_act > 1 {
                                    ui.add_space(4.0);
                                    ui.horizontal(|ui| {
                                        if ui.button("Aplicar todas").clicked() {
                                            act.apply_all = true;
                                        }
                                        if ui.button("Descartar todas").clicked() {
                                            act.discard_all = true;
                                        }
                                    });
                                }
                            });
                        ui.add_space(6.0);
                    } else if !streaming
                        && st.last_target.is_some()
                        && st
                            .messages
                            .last()
                            .map_or(false, |m| m.role == Role::Assistant)
                        && ui
                            .small_button("Usar esta respuesta como propuesta")
                            .on_hover_text("Si el modelo no marcó el texto, propone la respuesta completa")
                            .clicked()
                    {
                        act.propose = true;
                    }
                    if let Some(e) = &st.error {
                        ui.label(RichText::new(e).color(red));
                    }
                    if let Some(n) = &st.notice {
                        ui.label(RichText::new(n).small().color(muted));
                    }
                    if !st.undo_stack.is_empty() || !st.redo_stack.is_empty() {
                        ui.horizontal(|ui| {
                            if ui
                                .add_enabled(!st.undo_stack.is_empty(), egui::Button::new("Deshacer"))
                                .clicked()
                            {
                                act.undo = true;
                            }
                            if ui
                                .add_enabled(!st.redo_stack.is_empty(), egui::Button::new("Rehacer"))
                                .clicked()
                            {
                                act.redo = true;
                            }
                        });
                    }
                    // Filtrar cada frame contra las notas que siguen existiendo.
                    // Si se borra una (panel, editor o Deshacer) el chip desaparece;
                    // si Rehacer la restaura, el chip vuelve. Números 1..n visibles.
                    let chips = super::live_applied_note_chips(
                        &st.applied_note_ids,
                        &view.sticky_notes,
                    );
                    if !chips.is_empty() {
                        ui.label(RichText::new("Propuesta · Notas aplicadas (clic para ir al ancla):").small().color(muted));
                        ui.horizontal_wrapped(|ui| {
                            for chip in chips {
                                if ui.small_button(chip.label).clicked() {
                                    act.jump_note = Some(chip.id);
                                }
                            }
                        });
                    }

                    let before = (st.settings.scope, st.settings.insert_at_cursor);
                    ui.horizontal_wrapped(|ui| {
                        ui.selectable_value(&mut st.settings.scope, Scope::Selection, "Selección");
                        ui.selectable_value(&mut st.settings.scope, Scope::Chapter, "Capítulo actual");
                        ui.selectable_value(&mut st.settings.scope, Scope::Novel, "Toda la novela");
                    });
                    ui.checkbox(
                        &mut st.settings.insert_at_cursor,
                        "Insertar en el cursor (no reemplazar)",
                    );
                    if before != (st.settings.scope, st.settings.insert_at_cursor) {
                        act.save = true;
                    }
                    if has_sel {
                        ui.label(
                            RichText::new(format!(
                                "Ámbito: selección ({} caracteres)",
                                sel_b - sel_a
                            ))
                            .strong()
                            .color(accent),
                        );
                    } else {
                        let info = match st.settings.scope {
                            Scope::Selection => "Seleccioná texto en el editor.".to_owned(),
                            Scope::Chapter => "Se usa el texto de la pestaña activa.".to_owned(),
                            Scope::Novel => {
                                "Se envían los capítulos (se recorta si es largo).".to_owned()
                            }
                        };
                        ui.label(RichText::new(info).small().color(muted));
                    }
                    ui.add_space(4.0);

                    let input_id = Id::new("ai_chat_input");
                    let can_send = !streaming && !st.settings.model.is_empty();
                    let can_send_text = can_send && !st.input.trim().is_empty();
                    let enter = ctx.memory(|m| m.has_focus(input_id))
                        && ctx.input_mut(|i| {
                            let m = i.modifiers;
                            if !m.shift && !m.command && !m.alt && i.key_pressed(Key::Enter) {
                                i.consume_key(m, Key::Enter);
                                true
                            } else {
                                false
                            }
                        });
                    ui.add(
                        egui::TextEdit::multiline(&mut st.input)
                            .id(input_id)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY)
                            .hint_text("Pedí ayuda con la selección, el capítulo o un borrador… (Enter envía, Shift+Enter salto de línea)"),
                    );
                    if enter && can_send_text {
                        act.send = true;
                    }
                    ui.horizontal(|ui| {
                        if streaming {
                            if ui.button("Cancelar").clicked() {
                                act.stop = true;
                            }
                            ui.spinner();
                        } else if ui
                            .add_enabled(can_send_text, egui::Button::new("Enviar"))
                            .clicked()
                        {
                            act.send = true;
                        }
                        if ui
                            .add_enabled(can_send, egui::Button::new("Revisar y dejar notas"))
                            .on_hover_text("Pide una revisión y propone notas, sin editar el texto")
                            .clicked()
                        {
                            act.review = true;
                        }
                        if ui.button("Limpiar chat").clicked() {
                            act.clear = true;
                        }
                    });
                });

            egui::CentralPanel::default()
                .frame(Frame::new())
                .show_inside(ui, |ui| {
                    ScrollArea::vertical()
                        .id_salt("ai_chat_scroll")
                        .stick_to_bottom(true)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            if st.messages.is_empty() && !streaming {
                                ui.label(
                                    RichText::new(
                                        "Pedime ayuda con una parte, un borrador o un capítulo. Si hay una selección, trabajo solo sobre ese fragmento. Los cambios y las notas se proponen y vos decidís si se aplican.",
                                    )
                                    .color(muted),
                                );
                            }
                            for m in &st.messages {
                                let (who, fill) = if m.role == Role::User {
                                    ("Vos", color(theme.active))
                                } else {
                                    ("Asistente", card)
                                };
                                bubble(ui, fill, who, &m.text, text_c, muted);
                                ui.add_space(4.0);
                            }
                            if !st.steps.is_empty() {
                                let n = st.steps.len();
                                let title = if streaming {
                                    "Procesando…".to_owned()
                                } else {
                                    format!("Procesando ({n} pasos)")
                                };
                                egui::CollapsingHeader::new(RichText::new(title).color(muted))
                                    .id_salt(if streaming { "ai_steps_live" } else { "ai_steps_done" })
                                    .default_open(streaming)
                                    .show(ui, |ui| {
                                        ui.label(
                                            RichText::new("Lo que se cita acá es texto del documento, no pensamiento del asistente.")
                                                .small()
                                                .italics()
                                                .color(muted),
                                        );
                                        for line in &st.steps {
                                            ui.label(
                                                RichText::new(format!("• {line}"))
                                                    .small()
                                                    .color(muted),
                                            );
                                        }
                                    });
                            }
                            if !st.thinking.trim().is_empty() {
                                egui::CollapsingHeader::new(RichText::new("Pensamiento del modelo").color(muted))
                                    .id_salt(if streaming { "ai_think_live" } else { "ai_think_done" })
                                    .default_open(false)
                                    .show(ui, |ui| {
                                        ScrollArea::vertical()
                                            .id_salt("ai_think_scroll")
                                            .max_height(160.0)
                                            .stick_to_bottom(true)
                                            .show(ui, |ui| {
                                                ui.label(
                                                    RichText::new(st.thinking.trim())
                                                        .small()
                                                        .italics()
                                                        .color(muted),
                                                );
                                            });
                                    });
                            }
                            if let Some(s) = &st.stream {
                                let live = if st.chunk_job.is_some() {
                                    format!("Procesando… {}s", thinking_secs)
                                } else if s.buf.is_empty() {
                                    format!("Pensando… {}s", thinking_secs)
                                } else {
                                    format!("{}…", s.buf)
                                };
                                bubble(ui, card, "Asistente", &live, text_c, muted);
                            }
                        });
                });
        });
    st.panel_rect = Some(panel.response.rect);

    let summary_doc = view.active_section.zip(view.active_index);
    if act.summary_toggle {
        st.summary_open = !st.summary_open;
        if st.summary_open {
            load_summary_edits(st, summary_doc);
            st.summary_regen_confirm = false;
        }
    }
    if st.summary_open {
        sync_summary_edits(st, summary_doc);
    }
    summary_window(ctx, st, &mut act, streaming, muted);
    if act.summary_save {
        super::save_user_summary(st);
        // Lo guardado pasa a ser la referencia: los avances del worker no pisan la ventana.
        st.summary_edit_src = (st.summary_edit.clone(), st.summary_edit_deep.clone());
    }
    if act.bg_pause {
        super::background::toggle_pause();
    }
    if act.bg_stop {
        super::background::stop(st);
    }
    if act.bg_start {
        super::background::start(st);
    }
    if act.bg_regen {
        if let Some(p) = doc.path.as_ref() {
            super::background::regenerate(st, p);
        }
    }
    if act.summary_regen {
        super::regenerate_summary(ctx, st, view, doc);
        st.summary_edit.clear();
        st.summary_edit_deep.clear();
        st.summary_edit_src = (String::new(), String::new());
    }
    if let Some(i) = act.view_diff {
        st.diff_open = Some(i);
        st.diff_center = true;
    }
    if has_file {
        // Hoja lateral con el texto actual y el propuesto. Solo lee; Aplicar sale por apply_clicked.
        let out = diffview::show(ctx, view, doc, st);
        if out.close {
            st.diff_open = None;
        }
        if let Some(i) = out.apply {
            act.apply_one = Some(i);
        }
        if let Some(i) = out.discard {
            act.discard_one = Some(i);
        }
        if out.revise.is_some() {
            act.revise = out.revise;
        }
        if out.revise_undo.is_some() {
            act.revise_undo = out.revise_undo;
        }
    }
    super::revise::prune(st);
    if let Some(key) = act.revise.take() {
        super::revise::start_revision(ctx, st, doc, &key);
    }
    if let Some(key) = act.revise_undo.take() {
        super::revise::undo_revision(st, &key);
    }
    if act.stop {
        stop(ctx, st, &doc.text);
    }
    if act.clear {
        st.messages.clear();
        st.changes.clear();
        st.steps.clear();
        st.thinking.clear();
        st.error = None;
        st.notice = None;
    }
    if act.refresh {
        refresh_models(ctx, st);
    }
    if act.discard_all {
        st.changes.clear();
    }
    if let Some(i) = act.discard_one {
        if i < st.changes.len() {
            st.changes.remove(i);
        }
    }
    if act.propose {
        propose_last_reply(ctx, st, view, doc);
    }
    if let Some(i) = act.apply_one {
        apply_clicked(ctx, st, view, doc, i);
    }
    if act.apply_all {
        apply_all_clicked(ctx, st, view, doc);
    }
    if act.undo {
        undo_last(ctx, st, view, doc);
    }
    if act.redo {
        redo_last(ctx, st, view, doc);
    }
    if let Some(id) = act.jump_note {
        view.show_notes = true;
        crate::ui::notes::set_selected(ctx, id);
        crate::ui::notes::request_jump_note(ctx, id);
    }
    if act.review {
        send(ctx, st, view, doc, true);
    }
    if act.send {
        send(ctx, st, view, doc, false);
    }
    if act.save {
        st.settings.save();
    }
    if act.close {
        st.open = false;
    }
}

fn clip(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        s.to_owned()
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

fn bubble(ui: &mut egui::Ui, fill: Color32, who: &str, text: &str, text_c: Color32, muted: Color32) {
    Frame::new()
        .fill(fill)
        .corner_radius(8.0)
        .inner_margin(Margin::same(8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(who).small().color(muted));
            ui.label(RichText::new(text).color(text_c));
        });
}

fn diff_job(d: &prompt::Diff, muted: Color32, width: f32) -> LayoutJob {
    let red = Color32::from_rgb(235, 110, 110);
    let green = Color32::from_rgb(110, 205, 130);
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let font = FontId::proportional(13.0);
    let plain = |c: Color32| TextFormat {
        font_id: font.clone(),
        color: c,
        ..Default::default()
    };
    if !d.before.is_empty() {
        job.append(&d.before, 0.0, plain(muted));
    }
    if !d.removed.is_empty() {
        job.append(
            &d.removed,
            0.0,
            TextFormat {
                background: Color32::from_rgba_unmultiplied(220, 80, 80, 45),
                strikethrough: Stroke::new(1.0_f32, red),
                ..plain(red)
            },
        );
    }
    if !d.added.is_empty() {
        job.append(
            &d.added,
            0.0,
            TextFormat {
                background: Color32::from_rgba_unmultiplied(80, 200, 120, 45),
                ..plain(green)
            },
        );
    }
    if !d.after.is_empty() {
        job.append(&d.after, 0.0, plain(muted));
    }
    job
}

/// Carga en los textos editables el resumen del documento abierto.
fn load_summary_edits(st: &mut AiState, doc: Option<(WorkbenchSection, usize)>) {
    let (short, deep) = st
        .summary
        .as_ref()
        .map(|c| (c.chapter_summary.clone(), c.deep.clone()))
        .unwrap_or_default();
    st.summary_edit = short.clone();
    st.summary_edit_deep = deep.clone();
    st.summary_edit_src = (short, deep);
    st.summary_edit_doc = doc;
}

/// Con la ventana abierta: si cambió el documento (o el worker terminó/actualizó
/// el resumen) se recargan los textos, salvo que el autor los haya modificado
/// a mano y todavía no los haya guardado.
fn sync_summary_edits(st: &mut AiState, doc: Option<(WorkbenchSection, usize)>) {
    let current = st
        .summary
        .as_ref()
        .map(|c| (c.chapter_summary.clone(), c.deep.clone()))
        .unwrap_or_default();
    let untouched =
        st.summary_edit == st.summary_edit_src.0 && st.summary_edit_deep == st.summary_edit_src.1;
    if st.summary_edit_doc != doc || (untouched && current != st.summary_edit_src) {
        load_summary_edits(st, doc);
    }
}

/// Ventana del resumen: texto editable + evidencia (cada punto con su cita). No toca el documento.
fn summary_window(ctx: &Context, st: &mut AiState, act: &mut Act, streaming: bool, muted: Color32) {
    if !st.summary_open {
        return;
    }
    let edited = st.summary.as_ref().is_some_and(|c| c.edited || c.edited_deep);
    let has = st.summary.is_some();
    let evidence: Vec<(String, String)> = st
        .summary
        .as_ref()
        .map(|c| {
            c.chunks
                .iter()
                .flat_map(|ch| super::summary_store::points_with_quotes(&ch.extract))
                .collect()
        })
        .unwrap_or_default();
    let mut open = true;
    egui::Window::new("Resumen del capítulo")
        .open(&mut open)
        .default_width(440.0)
        .show(ctx, |ui| {
            let bg_line = super::background::status_line().map(|l| l.text);
            if !has {
                if st.settings.bg_summary {
                    ui.label("Todavía no hay escenas listas: el resumen se arma en segundo plano.");
                    if let Some(t) = &bg_line {
                        ui.label(RichText::new(t).small().color(muted));
                    }
                } else {
                    ui.label("Todavía no hay resumen. Se arma al abrir el asistente o con tu primer pedido.");
                }
                return;
            }
            if st.settings.bg_summary {
                if let Some(t) = &bg_line {
                    ui.label(RichText::new(t).small().color(muted));
                }
            }
            ui.label(
                RichText::new("El asistente usa este texto tal cual. Guardado dentro del proyecto (.novel), en una sección oculta que solo lee el asistente.")
                    .small()
                    .color(muted),
            );
            ui.horizontal(|ui| {
                ui.selectable_value(&mut st.summary_tab_deep, false, "Corto");
                ui.selectable_value(&mut st.summary_tab_deep, true, "Profundo");
            });
            let deep_tab = st.summary_tab_deep;
            ScrollArea::vertical().id_salt(("ai_summary_edit", deep_tab)).max_height(320.0).show(ui, |ui| {
                let buf = if deep_tab { &mut st.summary_edit_deep } else { &mut st.summary_edit };
                ui.add(
                    egui::TextEdit::multiline(buf)
                        .desired_width(f32::INFINITY)
                        .desired_rows(if deep_tab { 14 } else { 6 }),
                );
            });
            ui.horizontal(|ui| {
                if ui.button("Guardar").clicked() {
                    act.summary_save = true;
                }
                if st.summary_regen_confirm {
                    ui.label("¿Pisar tu versión editada?");
                    if ui.add_enabled(!streaming, egui::Button::new("Sí, regenerar")).clicked() {
                        act.summary_regen = true;
                    }
                    if ui.button("No").clicked() {
                        st.summary_regen_confirm = false;
                    }
                } else if ui.add_enabled(!streaming, egui::Button::new("Regenerar")).clicked() {
                    if edited {
                        st.summary_regen_confirm = true;
                    } else {
                        act.summary_regen = true;
                    }
                }
            });
            if !evidence.is_empty() {
                egui::CollapsingHeader::new(format!("Evidencia ({} puntos con cita)", evidence.len()))
                    .id_salt("ai_summary_evidence")
                    .show(ui, |ui| {
                        ScrollArea::vertical().id_salt("ai_summary_ev_scroll").max_height(200.0).show(ui, |ui| {
                            for (point, quote) in &evidence {
                                ui.label(format!("• {point}"));
                                ui.label(RichText::new(format!("«{quote}»")).small().italics().color(muted));
                            }
                        });
                    });
            }
        });
    if !open {
        st.summary_open = false;
    }
}

/// Resumen en segundo plano: estado, pausa/detener, modelo del resumen y límite de RAM.
fn bg_section(ui: &mut egui::Ui, st: &mut AiState, act: &mut Act, muted: Color32) {
    use super::background as bg;
    if st.settings.bg_summary {
        if let Some(l) = bg::status_line() {
            ui.label(RichText::new(l.text).small().color(muted));
        }
    }
    egui::CollapsingHeader::new(RichText::new("Resumen en segundo plano").small().color(muted))
        .id_salt("ai_bg_section")
        .default_open(false)
        .show(ui, |ui| {
            if ui
                .checkbox(&mut st.settings.bg_summary, "Resumir al abrir un archivo")
                .changed()
            {
                act.save = true;
            }
            if !st.settings.bg_summary {
                return;
            }
            let stopped = matches!(bg::state(), bg::WState::Stopped);
            ui.horizontal(|ui| {
                if stopped {
                    if ui.button("Iniciar").clicked() {
                        act.bg_start = true;
                    }
                } else {
                    let label = if bg::is_paused() { "Reanudar" } else { "Pausar" };
                    if ui.button(label).clicked() {
                        act.bg_pause = true;
                    }
                    if ui
                        .button("Detener")
                        .on_hover_text("Corta el resumen y descarga el modelo de la memoria")
                        .clicked()
                    {
                        act.bg_stop = true;
                    }
                }
                if ui
                    .button("Regenerar resúmenes")
                    .on_hover_text(
                        "Vuelve a generar los resúmenes con el modelo y el pipeline actuales. No pisa lo que editaste a mano.",
                    )
                    .clicked()
                {
                    act.bg_regen = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label("Modelo");
                let before = st.settings.summary_model.clone();
                let shown = if before.is_empty() {
                    "(automático)".to_owned()
                } else {
                    before.clone()
                };
                egui::ComboBox::from_id_salt("ai_summary_model_combo")
                    .width((ui.available_width() - 10.0).max(80.0))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut st.settings.summary_model,
                            String::new(),
                            "(automático: qwen3:8b si está instalado, luego qwen2.5:14b)",
                        );
                        for m in &st.models {
                            ui.selectable_value(&mut st.settings.summary_model, m.clone(), m);
                        }
                    });
                if st.settings.summary_model != before {
                    act.save = true;
                }
            });
            ui.horizontal(|ui| {
                ui.label("Límite de RAM del sistema");
                let before = st.settings.ram_limit_pct;
                ui.add(
                    egui::DragValue::new(&mut st.settings.ram_limit_pct)
                        .range(0..=99)
                        .suffix(" %"),
                )
                .on_hover_text(
                    "Si la RAM en uso pasa este valor (o quedan menos de 3 GB libres), el resumen se corta, descarga el modelo y queda en pausa hasta que lo reanudes. 0 = sin límite.",
                );
                if st.settings.ram_limit_pct != before {
                    act.save = true;
                }
            });
        });
}

/// Opción para conectar un agente externo por MCP local (solo escritorio).
fn mcp_section(ui: &mut egui::Ui, st: &mut AiState, act: &mut Act, muted: Color32, red: Color32) {
    egui::CollapsingHeader::new(RichText::new("Agente externo (MCP)").color(muted))
        .id_salt("ai_mcp_section")
        .show(ui, |ui| {
            let mut enabled = st.settings.mcp_enabled;
            if ui.checkbox(&mut enabled, "Servidor MCP local").changed() {
                st.settings.mcp_enabled = enabled;
                act.save = true;
                super::mcp::retry();
            }
            if !enabled {
                ui.label(
                    RichText::new(
                        "Conectá un agente externo (Cursor, Cline, Claude Code…) para que lea este proyecto.",
                    )
                    .small()
                    .color(muted),
                );
                return;
            }
            if st.settings.mcp_token.trim().is_empty() {
                st.settings.mcp_token = super::new_mcp_token();
                act.save = true;
                super::mcp::retry();
            }

            let mut allow_write = st.settings.mcp_allow_write;
            if ui
                .checkbox(
                    &mut allow_write,
                    "Permitir que el agente proponga cambios (los aprobás vos)",
                )
                .changed()
            {
                st.settings.mcp_allow_write = allow_write;
                act.save = true;
            }

            ui.horizontal(|ui| {
                ui.label("Puerto");
                let before = st.settings.mcp_port;
                ui.add(
                    egui::DragValue::new(&mut st.settings.mcp_port)
                        .range(1024..=65535)
                        .speed(1.0),
                );
                if st.settings.mcp_port != before {
                    act.save = true;
                    super::mcp::retry();
                }
            });

            let url = format!(
                "http://127.0.0.1:{}/mcp?token={}",
                st.settings.mcp_port, st.settings.mcp_token
            );
            match super::mcp::status() {
                super::mcp::Status::Running { .. } => {
                    ui.label(
                        RichText::new(format!(
                            "{} Escuchando en 127.0.0.1:{}",
                            egui_remixicon::icons::CHECKBOX_CIRCLE_LINE,
                            st.settings.mcp_port
                        ))
                        .small()
                        .color(Color32::from_rgb(110, 190, 110)),
                    );
                }
                super::mcp::Status::Stopped => {
                    ui.label(RichText::new("Detenido").small().color(muted));
                }
                super::mcp::Status::Error(e) => {
                    ui.label(RichText::new(e).small().color(red));
                    if ui.small_button("Reintentar").clicked() {
                        super::mcp::retry();
                    }
                }
            }

            ui.horizontal(|ui| {
                ui.label(RichText::new("Token").small().color(muted));
                ui.add(
                    egui::Label::new(RichText::new(&st.settings.mcp_token).monospace())
                        .truncate(),
                )
                .on_hover_text(&st.settings.mcp_token);
                if ui.small_button("Regenerar").clicked() {
                    st.settings.mcp_token = super::new_mcp_token();
                    act.save = true;
                    super::mcp::retry();
                }
            });
            ui.label(
                RichText::new(
                    "El token es obligatorio. Cualquier proceso que no lo tenga recibe 401. No compartas la URL con token.",
                )
                .small()
                .color(muted),
            );

            ui.horizontal(|ui| {
                ui.label(RichText::new("URL").small().color(muted));
                ui.add(
                    egui::Label::new(RichText::new(&url).monospace()).truncate(),
                )
                .on_hover_text(&url);
                if ui.small_button("Copiar").clicked() {
                    ui.ctx().copy_text(url.clone());
                }
            });
            let note = if st.settings.mcp_allow_write {
                "Escritura habilitada: el agente puede proponer cambios en documentos del proyecto abierto en memoria. Nada se aplica hasta que vos uses Aplicar, y nunca accede a archivos de tu PC."
            } else {
                "Solo lectura: el agente puede consultar el proyecto, no modificarlo."
            };
            ui.label(RichText::new(note).small().color(muted));
            if ui.small_button("Copiar configuración JSON").clicked() {
                let config =
                    format!("{{\"mcpServers\":{{\"babylon\":{{\"url\":\"{url}\"}}}}}}");
                ui.ctx().copy_text(config);
            }
            let claude_cmd = format!("Claude Desktop (stdio): npx -y mcp-remote {url}");
            ui.add(
                egui::Label::new(RichText::new(&claude_cmd).small().color(muted)).truncate(),
            )
            .on_hover_text(&claude_cmd);
        });
}
