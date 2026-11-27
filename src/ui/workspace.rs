use super::Actions;
use crate::{
    document::Document,
    settings::{OpenTab, ViewSettings, WorkbenchSection},
};
use eframe::egui::{self, Color32, Frame, Id, Pos2, Sense, Stroke, TextEdit};

const WORKSPACE_PANEL_BG: Color32 = Color32::from_rgb(24, 22, 26);
const HEADER_TEXT: Color32 = Color32::from_rgb(175, 170, 182);
const SECTION_TEXT: Color32 = Color32::from_rgb(155, 150, 164);
const SUBTLE_TEXT: Color32 = Color32::from_rgb(125, 120, 134);
const ACTIVE_ITEM_BG: Color32 = Color32::from_rgb(44, 41, 49);
const TREE_LINE_COLOR: Color32 = Color32::from_rgb(95, 90, 106);

#[derive(Default, Clone)]
struct WorkspaceState {
    renaming_target: Option<(WorkbenchSection, usize)>,
    focus_rename_input: bool,
    rename_buf: String,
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
    }
}

pub fn open_and_focus_tab(
    section: WorkbenchSection,
    idx: usize,
    doc: &mut Document,
    view: &mut ViewSettings,
) {
    let tab = OpenTab { section, index: idx };
    if !view.open_tabs.contains(&tab) {
        view.open_tabs.push(tab);
    }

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

pub fn show(
    ctx: &egui::Context,
    doc: &mut Document,
    view: &mut ViewSettings,
    actions: &mut Actions,
) {
    let state_id = Id::new("workspace_explorer_state");
    let input_id = Id::new("workspace_rename_input");
    let mut state = ctx
        .data(|d| d.get_temp::<WorkspaceState>(state_id))
        .unwrap_or_default();

    let mut switch_to: Option<(WorkbenchSection, usize)> = None;

    egui::SidePanel::left("workspace")
        .default_width(245.0)
        .min_width(185.0)
        .max_width(360.0)
        .frame(Frame::new().fill(WORKSPACE_PANEL_BG).inner_margin(8.0))
        .show(ctx, |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, WORKSPACE_PANEL_BG);

            let header_resp = ui.label(
                egui::RichText::new("WORKBENCH")
                    .size(11.0)
                    .strong()
                    .color(HEADER_TEXT),
            );

            ui.add_space(10.0);

            let spine_x = header_resp.rect.left() + 5.0;
            let spine_top_y = header_resp.rect.bottom() + 2.0;
            let line_stroke = Stroke::new(1.0_f32, TREE_LINE_COLOR);

            // --- 1. STORY ---
            let mut story_row_center_y = 0.0;
            ui.horizontal(|ui| {
                ui.add_space(18.0);
                let lbl = ui.label(
                    egui::RichText::new("story")
                        .size(12.0)
                        .strong()
                        .color(SECTION_TEXT),
                );
                story_row_center_y = lbl.rect.center().y;

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let btn = ui.add_sized(
                        [18.0, 18.0],
                        egui::Button::new(egui::RichText::new("+").size(13.0).strong())
                            .frame(false),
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
                                    ui.painter().rect_filled(rect, 4.0, ACTIVE_ITEM_BG);
                                }
                                let label = view.chapters[idx].display_name();
                                ui.painter().text(
                                    egui::pos2(rect.left() + 8.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    format!("📄 {label}"),
                                    egui::FontId::proportional(12.5),
                                    if is_selected {
                                        Color32::WHITE
                                    } else {
                                        SUBTLE_TEXT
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
                    egui::RichText::new("characters")
                        .size(12.0)
                        .strong()
                        .color(SECTION_TEXT),
                );
                characters_row_center_y = lbl.rect.center().y;

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let btn = ui.add_sized(
                        [18.0, 18.0],
                        egui::Button::new(egui::RichText::new("+").size(13.0).strong())
                            .frame(false),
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
                                    ui.painter().rect_filled(rect, 4.0, ACTIVE_ITEM_BG);
                                }
                                let label = view.characters[idx].display_name();
                                ui.painter().text(
                                    egui::pos2(rect.left() + 8.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    format!("🪪 {label}"),
                                    egui::FontId::proportional(12.5),
                                    if is_selected {
                                        Color32::WHITE
                                    } else {
                                        SUBTLE_TEXT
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
                    egui::RichText::new("worldbuilding")
                        .size(12.0)
                        .strong()
                        .color(SECTION_TEXT),
                );
                world_row_center_y = lbl.rect.center().y;

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let btn = ui.add_sized(
                        [18.0, 18.0],
                        egui::Button::new(egui::RichText::new("+").size(13.0).strong())
                            .frame(false),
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
                            let is_selected =
                                view.active_section == Some(WorkbenchSection::Worldbuilding)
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
                                    ui.painter().rect_filled(rect, 4.0, ACTIVE_ITEM_BG);
                                }
                                let label = view.worldbuilding[idx].display_name();
                                ui.painter().text(
                                    egui::pos2(rect.left() + 8.0, rect.center().y),
                                    egui::Align2::LEFT_CENTER,
                                    format!("🌍 {label}"),
                                    egui::FontId::proportional(12.5),
                                    if is_selected {
                                        Color32::WHITE
                                    } else {
                                        SUBTLE_TEXT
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
                            }
                        }
                    });
                });
            }

            let last_branch_y = world_row_center_y;
            if last_branch_y > spine_top_y {
                ui.painter().line_segment(
                    [
                        Pos2::new(spine_x, spine_top_y),
                        Pos2::new(spine_x, last_branch_y),
                    ],
                    line_stroke,
                );
            }

            if let Some((target_sec, target_idx)) = switch_to {
                save_current_into_view(doc, view);
                open_and_focus_tab(target_sec, target_idx, doc, view);
            }
        });

    ctx.data_mut(|d| d.insert_temp(state_id, state));
}