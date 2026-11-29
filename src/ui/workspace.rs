use super::Actions;
use crate::{
    document::Document,
    settings::{OpenTab, ViewSettings, WorkbenchSection},
    theme::color,
};
use eframe::egui::{self, Frame, Id, Pos2, Sense, Stroke, TextEdit, ViewportBuilder, ViewportId};
#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;

#[derive(Default, Clone)]
struct WorkspaceState {
    renaming_target: Option<(WorkbenchSection, usize)>,
    focus_rename_input: bool,
    rename_buf: String,
    #[cfg(not(target_arch = "wasm32"))]
    thumb_textures: HashMap<String, egui::TextureHandle>,
}

fn save_current_into_view(doc: &Document, view: &mut ViewSettings) {
    let Some(section) = view.active_section else {
        return;
    };
    let Some(idx) = view.active_index else {
        return;
    };
    match section {
        WorkbenchSection::Story => {
            if let Some(item) = view.chapters.get_mut(idx) {
                item.text = doc.text.clone();
                if !doc.format.header.is_empty() || !item.title.is_empty() {
                    item.title = doc.format.header.clone();
                }
            }
        }
        WorkbenchSection::Characters => {
            if let Some(item) = view.characters.get_mut(idx) {
                item.text = doc.text.clone();
                if !doc.format.header.is_empty() || !item.title.is_empty() {
                    item.title = doc.format.header.clone();
                }
            }
        }
        WorkbenchSection::Worldbuilding => {
            if let Some(item) = view.worldbuilding.get_mut(idx) {
                item.text = doc.text.clone();
                if !doc.format.header.is_empty() || !item.title.is_empty() {
                    item.title = doc.format.header.clone();
                }
            }
        }
        WorkbenchSection::Resources => {}
    }
}

pub fn open_and_focus_tab(
    section: WorkbenchSection,
    idx: usize,
    doc: &mut Document,
    view: &mut ViewSettings,
) {
    if section == WorkbenchSection::Resources {
        if idx < view.resources.len() {
            view.selected_resource = Some(idx);
        }
        return;
    }

    let tab = OpenTab {
        section,
        index: idx,
    };
    if !view.open_tabs.contains(&tab) {
        view.open_tabs.push(tab);
    }
    let pane = if let Some(existing) = (0..4).find(|&p| view.pane_tabs[p] == Some(tab)) {
        existing
    } else {
        let count = view.split.count().max(1);
        (0..count)
            .find(|&p| view.pane_tabs[p].is_none())
            .unwrap_or_else(|| view.focused_pane.min(3))
    };
    view.focused_pane = pane;
    view.zoom = view.pane_zoom[pane];
    view.fit = view.pane_fit[pane];
    view.set_pane_tab(pane, Some(tab));

    match section {
        WorkbenchSection::Story => {
            if let Some(item) = view.chapters.get(idx) {
                view.active_section = Some(section);
                view.active_index = Some(idx);
                doc.text = item.text.clone();
                doc.format.header = item.title.clone();
                view.has_pages = true;
            }
        }
        WorkbenchSection::Characters => {
            if let Some(item) = view.characters.get(idx) {
                view.active_section = Some(section);
                view.active_index = Some(idx);
                doc.text = item.text.clone();
                doc.format.header = item.title.clone();
                view.has_pages = true;
            }
        }
        WorkbenchSection::Worldbuilding => {
            if let Some(item) = view.worldbuilding.get(idx) {
                view.active_section = Some(section);
                view.active_index = Some(idx);
                doc.text = item.text.clone();
                doc.format.header = item.title.clone();
                view.has_pages = true;
            }
        }
        WorkbenchSection::Resources => {}
    }
}

fn draw_branch_arrow(
    painter: &egui::Painter,
    spine_x: f32,
    branch_end_x: f32,
    target_y: f32,
    stroke: Stroke,
) {
    let tip_x = branch_end_x;
    let elbow_x = (spine_x + (tip_x - spine_x) * 0.65).max(spine_x + 4.0);

    painter.line_segment(
        [Pos2::new(spine_x, target_y), Pos2::new(elbow_x, target_y)],
        stroke,
    );
    painter.line_segment(
        [Pos2::new(elbow_x, target_y), Pos2::new(tip_x, target_y)],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(tip_x - 4.0, target_y - 3.5),
            Pos2::new(tip_x, target_y),
        ],
        stroke,
    );
    painter.line_segment(
        [
            Pos2::new(tip_x - 4.0, target_y + 3.5),
            Pos2::new(tip_x, target_y),
        ],
        stroke,
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn get_or_load_thumbnail<'a>(
    ctx: &egui::Context,
    state: &'a mut WorkspaceState,
    res_dir: &std::path::Path,
    file_name: &str,
) -> Option<&'a egui::TextureHandle> {
    if !state.thumb_textures.contains_key(file_name) {
        let full_path = res_dir.join(file_name);
        let dyn_img = image::open(&full_path).ok()?;
        let thumb = dyn_img.thumbnail(96, 96).to_rgba8();
        let (w, h) = thumb.dimensions();
        let color_img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &thumb);
        let tex = ctx.load_texture(
            format!("wb_thumb_{file_name}"),
            color_img,
            egui::TextureOptions::LINEAR,
        );
        state.thumb_textures.insert(file_name.to_owned(), tex);
    }
    state.thumb_textures.get(file_name)
}

fn draw_bar_controls(
    ui: &mut egui::Ui,
    header: egui::Rect,
    title: &str,
    view: &mut ViewSettings,
    floating: bool,
    allow_float: bool,
    on_toggle_float: impl FnOnce(&mut ViewSettings),
    on_close: impl FnOnce(&mut ViewSettings),
) {
    let theme = view.theme;
    ui.painter().text(
        egui::pos2(header.left() + 6.0, header.center().y),
        egui::Align2::LEFT_CENTER,
        title,
        egui::FontId::proportional(11.0),
        color(theme.muted),
    );

    let close_rect = egui::Rect::from_center_size(
        egui::pos2(header.right() - 10.0, header.center().y),
        egui::vec2(16.0, 16.0),
    );
    let close_resp = ui.interact(
        close_rect,
        ui.id().with(("bar_close", title, floating)),
        Sense::click(),
    );
    if close_resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().text(
        close_rect.center(),
        egui::Align2::CENTER_CENTER,
        "×",
        egui::FontId::proportional(13.0),
        if close_resp.hovered() {
            color(theme.text)
        } else {
            color(theme.muted)
        },
    );
    if close_resp.clicked() {
        on_close(view);
    }

    let dock_rect = egui::Rect::from_center_size(
        egui::pos2(header.right() - 28.0, header.center().y),
        egui::vec2(16.0, 16.0),
    );
    if allow_float {
        let dock_resp = ui.interact(
            dock_rect,
            ui.id().with(("bar_dock", title, floating)),
            Sense::click(),
        );
        if dock_resp.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        let dock_glyph = if floating { "⤢" } else { "⧉" };
        ui.painter().text(
            dock_rect.center(),
            egui::Align2::CENTER_CENTER,
            dock_glyph,
            egui::FontId::proportional(11.5),
            if dock_resp.hovered() {
                color(theme.text)
            } else {
                color(theme.muted)
            },
        );
        if dock_resp.clicked() {
            on_toggle_float(view);
        }
    }
}

pub fn show(
    ctx: &egui::Context,
    doc: &mut Document,
    view: &mut ViewSettings,
    actions: &mut Actions,
) {
    if !view.show_workbench {
        return;
    }
    let state_id = Id::new("workspace_explorer_state");
    let mut state = ctx
        .data(|d| d.get_temp::<WorkspaceState>(state_id))
        .unwrap_or_default();

    let theme = view.theme;
    let tr = view.language.tr();
    let allow_float = crate::platform::FLOATING_PANELS;
    let mut switch_to = None;

    if allow_float && view.workbench_floating {
        let vp_id = ViewportId::from_hash_of("workbench_viewport");
        let builder = ViewportBuilder::default()
            .with_title(tr.wb_window_title)
            .with_inner_size([265.0, 520.0])
            .with_min_inner_size([200.0, 200.0])
            .with_position(view.workbench_pos);

        ctx.show_viewport_immediate(vp_id, builder, |vctx, _class| {
            if vctx.input(|i| i.viewport().close_requested()) {
                view.workbench_floating = false;
                return;
            }
            egui::CentralPanel::default()
                .frame(Frame::new().fill(color(theme.panel)).inner_margin(8.0))
                .show(vctx, |ui| {
                    let (header, _) = ui.allocate_exact_size(
                        egui::vec2(ui.available_width(), 20.0),
                        Sense::click(),
                    );
                    draw_bar_controls(
                        ui,
                        header,
                        tr.wb_title,
                        view,
                        true,
                        allow_float,
                        |v| {
                            if let Some(outer) = vctx.input(|i| i.viewport().outer_rect) {
                                v.workbench_pos = outer.min;
                            }
                            v.workbench_floating = false;
                        },
                        |v| {
                            if let Some(outer) = vctx.input(|i| i.viewport().outer_rect) {
                                v.workbench_pos = outer.min;
                            }
                            v.show_workbench = false;
                            v.workbench_floating = false;
                        },
                    );
                    switch_to = content(ui, doc, view, actions, &mut state);
                });
        });
    } else {
        egui::SidePanel::left("workspace")
            .default_width(245.0)
            .min_width(185.0)
            .max_width(360.0)
            .frame(Frame::new().fill(color(theme.panel)).inner_margin(8.0))
            .show(ctx, |ui| {
                ui.painter()
                    .rect_filled(ui.max_rect(), 0.0, color(theme.panel));
                let total_w = ui.available_width();
                let bar_w = (total_w - 48.0).max(40.0);
                let (header, header_resp) =
                    ui.allocate_exact_size(egui::vec2(bar_w, 20.0), Sense::click_and_drag());
                let full_bar =
                    egui::Rect::from_min_size(header.min, egui::vec2(total_w, 20.0));
                let pointer_pos = ui.input(|i| i.pointer.interact_pos());

                draw_bar_controls(
                    ui,
                    full_bar,
                    tr.wb_title,
                    view,
                    false,
                    allow_float,
                    |view| {
                        view.workbench_floating = true;
                        if let Some(p) = pointer_pos {
                            view.workbench_pos = p - egui::vec2(70.0, 11.0);
                        }
                    },
                    |view| {
                        view.show_workbench = false;
                        view.workbench_floating = false;
                    },
                );
                if allow_float && header_resp.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                }
                if allow_float && header_resp.drag_started() {
                    view.workbench_floating = true;
                    if let Some(p) = pointer_pos {
                        view.workbench_pos = p - egui::vec2(70.0, 11.0);
                    }
                }
                switch_to = content(ui, doc, view, actions, &mut state);
            });
    }

    if let Some((target_sec, target_idx)) = switch_to {
        save_current_into_view(doc, view);
        open_and_focus_tab(target_sec, target_idx, doc, view);
    }

    ctx.data_mut(|d| d.insert_temp(state_id, state));
}

fn renumber_chapters(view: &mut ViewSettings) {
    for (i, ch) in view.chapters.iter_mut().enumerate() {
        ch.index = i + 1;
    }
}

fn renumber_entries(entries: &mut [crate::settings::WorkbenchEntry]) {
    for (i, entry) in entries.iter_mut().enumerate() {
        entry.index = i + 1;
    }
}

/// Contenido del explorador, compartido entre el panel acoplado y el viewport flotante.
fn content(
    ui: &mut egui::Ui,
    doc: &mut Document,
    view: &mut ViewSettings,
    actions: &mut Actions,
    state: &mut WorkspaceState,
) -> Option<(WorkbenchSection, usize)> {
    let input_id = Id::new("workspace_rename_input");
    let mut switch_to: Option<(WorkbenchSection, usize)> = None;
    let mut delete_target: Option<(WorkbenchSection, usize)> = None;
    let theme = view.theme;
    let tr = view.language.tr();

    let spine_x = ui.max_rect().left() + 5.0;
    let spine_top_y = ui.cursor().top() + 2.0;
    let line_stroke = Stroke::new(1.0_f32, color(theme.border));
    ui.add_space(4.0);

    // --- 1. STORY ---
    let mut story_row_center_y = 0.0;
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        let lbl = ui.label(
            egui::RichText::new(tr.wb_story)
                .size(12.0)
                .strong()
                .color(color(theme.muted)),
        );
        story_row_center_y = lbl.rect.center().y;

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let btn = ui.add_sized(
                [18.0, 18.0],
                egui::Button::new(egui::RichText::new("+").size(13.0).strong()).frame(false),
            );
            if btn.clicked() {
                actions.new_chapter = true;
            }
            if btn.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        });
    });
    draw_branch_arrow(
        ui.painter(),
        spine_x,
        spine_x + 11.0,
        story_row_center_y,
        line_stroke,
    );

    if !view.chapters.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(26.0);
            ui.vertical(|ui| {
                for idx in 0..view.chapters.len() {
                    let target = (WorkbenchSection::Story, idx);
                    let is_renaming = state.renaming_target == Some(target);
                    let is_selected = view.active_section == Some(WorkbenchSection::Story)
                        && view.active_index == Some(idx);

                    if is_renaming {
                        let resp = ui.add(
                            TextEdit::singleline(&mut state.rename_buf)
                                .id(input_id)
                                .desired_width(ui.available_width().max(60.0)),
                        );
                        if state.focus_rename_input {
                            resp.request_focus();
                            state.focus_rename_input = false;
                        }
                        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        if enter || resp.lost_focus() {
                            view.chapters[idx].set_from_input(&state.rename_buf);
                            if is_selected {
                                doc.format.header = view.chapters[idx].title.clone();
                            }
                            doc.dirty = true;
                            state.renaming_target = None;
                        } else if esc {
                            state.renaming_target = None;
                        }
                    } else {
                        let row_w = ui.available_width().max(60.0);
                        let (rect, resp) =
                            ui.allocate_exact_size(egui::vec2(row_w, 22.0), Sense::click());
                        if is_selected || resp.hovered() {
                            ui.painter().rect_filled(rect, 4.0, color(theme.active));
                        }
                        let label = view.chapters[idx].display_name(view.language);
                        ui.painter().text(
                            egui::pos2(rect.left() + 8.0, rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            format!("📄 {label}"),
                            egui::FontId::proportional(12.5),
                            if is_selected {
                                color(theme.text)
                            } else {
                                color(theme.muted)
                            },
                        );
                        if resp.clicked() {
                            switch_to = Some(target);
                        }
                        if resp.double_clicked() {
                            switch_to = Some(target);
                            state.renaming_target = Some(target);
                            state.focus_rename_input = true;
                            state.rename_buf = view.chapters[idx].title.clone();
                        }
                        resp.context_menu(|ui| {
                            if ui.button(tr.wb_rename).clicked() {
                                switch_to = Some(target);
                                state.renaming_target = Some(target);
                                state.focus_rename_input = true;
                                state.rename_buf = view.chapters[idx].title.clone();
                                ui.close_menu();
                            }
                            if ui.button(tr.wb_delete).clicked() {
                                delete_target = Some(target);
                                ui.close_menu();
                            }
                        });
                    }
                }
            });
        });
    }

    ui.add_space(10.0);

    // --- 2. CHARACTERS ---
    let mut characters_row_center_y = 0.0;
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        let lbl = ui.label(
            egui::RichText::new(tr.wb_characters)
                .size(12.0)
                .strong()
                .color(color(theme.muted)),
        );
        characters_row_center_y = lbl.rect.center().y;

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let btn = ui.add_sized(
                [18.0, 18.0],
                egui::Button::new(egui::RichText::new("+").size(13.0).strong()).frame(false),
            );
            if btn.clicked() {
                actions.new_character_sheet = true;
            }
            if btn.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        });
    });
    draw_branch_arrow(
        ui.painter(),
        spine_x,
        spine_x + 11.0,
        characters_row_center_y,
        line_stroke,
    );

    if !view.characters.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(26.0);
            ui.vertical(|ui| {
                for idx in 0..view.characters.len() {
                    let target = (WorkbenchSection::Characters, idx);
                    let is_renaming = state.renaming_target == Some(target);
                    let is_selected = view.active_section == Some(WorkbenchSection::Characters)
                        && view.active_index == Some(idx);

                    if is_renaming {
                        let resp = ui.add(
                            TextEdit::singleline(&mut state.rename_buf)
                                .id(input_id)
                                .desired_width(ui.available_width().max(60.0)),
                        );
                        if state.focus_rename_input {
                            resp.request_focus();
                            state.focus_rename_input = false;
                        }
                        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        if enter || resp.lost_focus() {
                            view.characters[idx].set_from_input(&state.rename_buf);
                            if is_selected {
                                doc.format.header = view.characters[idx].title.clone();
                            }
                            doc.dirty = true;
                            state.renaming_target = None;
                        } else if esc {
                            state.renaming_target = None;
                        }
                    } else {
                        let row_w = ui.available_width().max(60.0);
                        let (rect, resp) =
                            ui.allocate_exact_size(egui::vec2(row_w, 22.0), Sense::click());
                        if is_selected || resp.hovered() {
                            ui.painter().rect_filled(rect, 4.0, color(theme.active));
                        }
                        let label = view.characters[idx].display_name(view.language);
                        ui.painter().text(
                            egui::pos2(rect.left() + 8.0, rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            format!("🪪 {label}"),
                            egui::FontId::proportional(12.5),
                            if is_selected {
                                color(theme.text)
                            } else {
                                color(theme.muted)
                            },
                        );
                        if resp.clicked() {
                            switch_to = Some(target);
                        }
                        if resp.double_clicked() {
                            switch_to = Some(target);
                            state.renaming_target = Some(target);
                            state.focus_rename_input = true;
                            state.rename_buf = view.characters[idx].title.clone();
                        }
                        resp.context_menu(|ui| {
                            if ui.button(tr.wb_rename).clicked() {
                                switch_to = Some(target);
                                state.renaming_target = Some(target);
                                state.focus_rename_input = true;
                                state.rename_buf = view.characters[idx].title.clone();
                                ui.close_menu();
                            }
                            if ui.button(tr.wb_delete).clicked() {
                                delete_target = Some(target);
                                ui.close_menu();
                            }
                        });
                    }
                }
            });
        });
    }

    ui.add_space(10.0);

    // --- 3. WORLDBUILDING ---
    let mut world_row_center_y = 0.0;
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        let lbl = ui.label(
            egui::RichText::new(tr.wb_worldbuilding)
                .size(12.0)
                .strong()
                .color(color(theme.muted)),
        );
        world_row_center_y = lbl.rect.center().y;

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let btn = ui.add_sized(
                [18.0, 18.0],
                egui::Button::new(egui::RichText::new("+").size(13.0).strong()).frame(false),
            );
            if btn.clicked() {
                actions.new_world_entry = true;
            }
            if btn.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        });
    });
    draw_branch_arrow(
        ui.painter(),
        spine_x,
        spine_x + 11.0,
        world_row_center_y,
        line_stroke,
    );

    if !view.worldbuilding.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(26.0);
            ui.vertical(|ui| {
                for idx in 0..view.worldbuilding.len() {
                    let target = (WorkbenchSection::Worldbuilding, idx);
                    let is_renaming = state.renaming_target == Some(target);
                    let is_selected = view.active_section == Some(WorkbenchSection::Worldbuilding)
                        && view.active_index == Some(idx);

                    if is_renaming {
                        let resp = ui.add(
                            TextEdit::singleline(&mut state.rename_buf)
                                .id(input_id)
                                .desired_width(ui.available_width().max(60.0)),
                        );
                        if state.focus_rename_input {
                            resp.request_focus();
                            state.focus_rename_input = false;
                        }
                        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                        if enter || resp.lost_focus() {
                            view.worldbuilding[idx].set_from_input(&state.rename_buf);
                            if is_selected {
                                doc.format.header = view.worldbuilding[idx].title.clone();
                            }
                            doc.dirty = true;
                            state.renaming_target = None;
                        } else if esc {
                            state.renaming_target = None;
                        }
                    } else {
                        let row_w = ui.available_width().max(60.0);
                        let (rect, resp) =
                            ui.allocate_exact_size(egui::vec2(row_w, 22.0), Sense::click());
                        if is_selected || resp.hovered() {
                            ui.painter().rect_filled(rect, 4.0, color(theme.active));
                        }
                        let label = view.worldbuilding[idx].display_name(view.language);
                        ui.painter().text(
                            egui::pos2(rect.left() + 8.0, rect.center().y),
                            egui::Align2::LEFT_CENTER,
                            format!("🌍 {label}"),
                            egui::FontId::proportional(12.5),
                            if is_selected {
                                color(theme.text)
                            } else {
                                color(theme.muted)
                            },
                        );
                        if resp.clicked() {
                            switch_to = Some(target);
                        }
                        if resp.double_clicked() {
                            switch_to = Some(target);
                            state.renaming_target = Some(target);
                            state.focus_rename_input = true;
                            state.rename_buf = view.worldbuilding[idx].title.clone();
                        }
                        resp.context_menu(|ui| {
                            if ui.button(tr.wb_rename).clicked() {
                                switch_to = Some(target);
                                state.renaming_target = Some(target);
                                state.focus_rename_input = true;
                                state.rename_buf = view.worldbuilding[idx].title.clone();
                                ui.close_menu();
                            }
                            if ui.button(tr.wb_delete).clicked() {
                                delete_target = Some(target);
                                ui.close_menu();
                            }
                        });
                    }
                }
            });
        });
    }

    ui.add_space(10.0);

    // --- 4. RESOURCES ---
    let mut resources_row_center_y = 0.0;
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        let lbl = ui.label(
            egui::RichText::new(tr.wb_resources)
                .size(12.0)
                .strong()
                .color(color(theme.muted)),
        );
        resources_row_center_y = lbl.rect.center().y;

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let btn = ui.add_sized(
                [18.0, 18.0],
                egui::Button::new(egui::RichText::new("+").size(13.0).strong()).frame(false),
            );
            if btn.clicked() {
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(files) = rfd::FileDialog::new().pick_files() {
                    for file in files {
                        if let Ok(item) = doc.import_resource_file(&file) {
                            view.resources.push(item);
                            view.selected_resource = Some(view.resources.len() - 1);
                            view.workspace_empty = false;
                        }
                    }
                }
                #[cfg(target_arch = "wasm32")]
                {
                    doc.status =
                        "Importar recursos desde disco está disponible en la versión de escritorio."
                            .into();
                }
            }
            if btn.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        });
    });
    draw_branch_arrow(
        ui.painter(),
        spine_x,
        spine_x + 11.0,
        resources_row_center_y,
        line_stroke,
    );

    if !view.resources.is_empty() {
        #[cfg(not(target_arch = "wasm32"))]
        let res_dir = doc.resources_dir();
        ui.horizontal(|ui| {
            ui.add_space(26.0);
            ui.vertical(|ui| {
                for idx in 0..view.resources.len() {
                    let is_selected = view.selected_resource == Some(idx);
                    let row_w = ui.available_width().max(60.0);
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(row_w, 22.0), Sense::click());
                    if is_selected || resp.hovered() {
                        ui.painter().rect_filled(rect, 4.0, color(theme.active));
                    }
                    let label = view.resources[idx].display_name();
                    let icon = if view.resources[idx].is_image {
                        "🖼️"
                    } else {
                        "📎"
                    };
                    ui.painter().text(
                        egui::pos2(rect.left() + 8.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        format!("{icon} {label}"),
                        egui::FontId::proportional(12.5),
                        if is_selected {
                            color(theme.text)
                        } else {
                            color(theme.muted)
                        },
                    );
                    if resp.clicked() {
                        view.selected_resource = Some(idx);
                    }
                }

                #[cfg(not(target_arch = "wasm32"))]
                if let Some(sel) = view.selected_resource {
                    if let Some(item) = view.resources.get(sel).cloned() {
                        if item.is_image {
                            if let Some(tex) =
                                get_or_load_thumbnail(ui.ctx(), state, &res_dir, &item.file_name)
                            {
                                ui.add_space(6.0);
                                let max_w = ui.available_width().min(160.0).max(48.0);
                                let tex_size = tex.size_vec2();
                                let aspect = if tex_size.x > 0.0 {
                                    tex_size.y / tex_size.x
                                } else {
                                    1.0
                                };
                                let thumb_size =
                                    egui::vec2(max_w, (max_w * aspect).clamp(32.0, 120.0));
                                ui.image(egui::load::SizedTexture::new(tex.id(), thumb_size));
                            }
                        }
                    }
                }
            });
        });
    }

    let last_branch_y = resources_row_center_y;
    if last_branch_y > spine_top_y {
        ui.painter().line_segment(
            [
                Pos2::new(spine_x, spine_top_y),
                Pos2::new(spine_x, last_branch_y),
            ],
            line_stroke,
        );
    }

    if let Some((sec, idx)) = delete_target {
        let label = match sec {
            WorkbenchSection::Story => view.chapters.get(idx).map(|c| c.display_name(view.language)),
            WorkbenchSection::Characters => view
                .characters
                .get(idx)
                .map(|c| c.display_name(view.language)),
            WorkbenchSection::Worldbuilding => view
                .worldbuilding
                .get(idx)
                .map(|c| c.display_name(view.language)),
            WorkbenchSection::Resources => None,
        }
        .unwrap_or_else(|| "Elemento".to_owned());

        if doc.confirm_delete(&label) {
            match sec {
                WorkbenchSection::Story => {
                    if idx < view.chapters.len() {
                        view.chapters.remove(idx);
                        renumber_chapters(view);
                    }
                }
                WorkbenchSection::Characters => {
                    if idx < view.characters.len() {
                        view.characters.remove(idx);
                        renumber_entries(&mut view.characters);
                    }
                }
                WorkbenchSection::Worldbuilding => {
                    if idx < view.worldbuilding.len() {
                        view.worldbuilding.remove(idx);
                        renumber_entries(&mut view.worldbuilding);
                    }
                }
                WorkbenchSection::Resources => {}
            }
            if state.renaming_target == Some((sec, idx)) {
                state.renaming_target = None;
            }
            view.adjust_tabs_on_remove(sec, idx);
            doc.dirty = true;

            if let (Some(cur_sec), Some(cur_idx)) = (view.active_section, view.active_index) {
                switch_to = Some((cur_sec, cur_idx));
            } else if let Some(first) = view.open_tabs.first().copied() {
                switch_to = Some((first.section, first.index));
            } else {
                view.has_pages = false;
                doc.text.clear();
                doc.format.header.clear();
            }
        }
    }

    switch_to
}