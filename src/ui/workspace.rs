use super::Actions;
use super::cartography::art::{self as art, Icon};
use crate::{
    document::Document,
    i18n::Language,
    settings::{
        OpenTab, SelItem, SelectionCategory, ViewMode, ViewSettings, WorkbenchSection,
    },
    theme::color,
};
use eframe::egui::{self, Frame, Id, Pos2, Sense, Stroke, TextEdit, ViewportBuilder, ViewportId};

/// Lo que se está arrastrando en el workbench.
#[derive(Clone)]
enum DragSource {
    Items {
        section: WorkbenchSection,
        entries: Vec<usize>,
        maps: Vec<usize>,
    },
}

/// Opción del menú "+" de una categoría.
#[derive(Clone, Copy, PartialEq, Eq)]
enum AddChoice {
    File,
    Shelf,
    Map,
    Resource,
}

impl AddChoice {
    fn icon(self) -> &'static str {
        match self {
            Self::File => egui_remixicon::icons::FILE_TEXT_LINE,
            Self::Shelf => egui_remixicon::icons::ARCHIVE_DRAWER_LINE,
            Self::Map => egui_remixicon::icons::MAP_2_LINE,
            Self::Resource => egui_remixicon::icons::FILE_ADD_LINE,
        }
    }
}

/// Caja de selección que se está arrastrando desde un espacio vacío.
#[derive(Clone)]
struct Marquee {
    section: WorkbenchSection,
    start: Pos2,
    additive: bool,
}

/// Una fila dibujada este frame: se usa para la caja de selección.
#[derive(Clone, Copy)]
struct FrameRow {
    section: WorkbenchSection,
    item: SelItem,
    rect: egui::Rect,
}

#[derive(Default, Clone)]
struct WorkspaceState {
    renaming_target: Option<(WorkbenchSection, usize)>,
    /// Mapa de cartografia que se esta renombrando en la categoria Mundo.
    renaming_map: Option<usize>,
    focus_rename_input: bool,
    rename_buf: String,
    /// Secciones plegadas por índice de `WorkbenchSection::idx`; el 7 es la papelera.
    collapsed: [bool; 8],
    /// Estanterías plegadas, por categoría y nombre.
    collapsed_shelves: Vec<(WorkbenchSection, String)>,
    /// Categoría donde se está escribiendo el nombre de una estantería nueva.
    new_shelf: Option<WorkbenchSection>,
    /// Estantería que se está renombrando.
    renaming_shelf: Option<(WorkbenchSection, String)>,
    shelf_buf: String,
    focus_shelf_input: bool,
    /// Archivos que se están arrastrando hacia una estantería.
    drag_source: Option<DragSource>,
    /// Filas dibujadas en el frame actual (para la caja de selección).
    frame_rows: Vec<FrameRow>,
    /// Zonas que no deben iniciar una caja de selección (filas, cabeceras, botones).
    frame_blocks: Vec<egui::Rect>,
    marquee: Option<Marquee>,
}

pub(crate) fn save_current_into_view(doc: &Document, view: &mut ViewSettings) {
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
                item.format = Some(doc.format.clone());
                if !doc.format.header.is_empty() || !item.title.is_empty() {
                    item.title = doc.format.header.clone();
                }
            }
        }
        WorkbenchSection::Resources => {}
        _ => {
            if let Some(item) = view.entry_mut(section, idx) {
                item.text = doc.text.clone();
                item.format = Some(doc.format.clone());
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
    view.preview_map = None;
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

    let mut opened = false;
    match section {
        WorkbenchSection::Story => {
            if let Some(item) = view.chapters.get(idx) {
                opened = true;
                view.active_section = Some(section);
                view.active_index = Some(idx);
                doc.text = item.text.clone();
                // Cada archivo conserva su propia configuración de página.
                if let Some(format) = item.format.clone() {
                    doc.format = format;
                }
                doc.format.header = item.title.clone();
                view.has_pages = true;
            }
        }
        WorkbenchSection::Resources => {}
        _ => {
            if let Some(item) = view.entry_ref(section, idx) {
                opened = true;
                let text = item.text.clone();
                let title = item.title.clone();
                let format = item.format.clone();
                view.active_section = Some(section);
                view.active_index = Some(idx);
                doc.text = text;
                if let Some(format) = format {
                    doc.format = format;
                }
                doc.format.header = title;
                view.has_pages = true;
            }
        }
    }

    // Normaliza las líneas vacías al abrir, si el ajuste está activo. Se marca
    // el documento como modificado para que el cambio llegue a disco.
    if opened && view.collapse_blank_lines && doc.text.contains("\n\n") {
        let (clean, _) = crate::ui::editor::collapse_blank_lines(&doc.text);
        if clean != doc.text {
            doc.text = clean;
            doc.dirty = true;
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
                    switch_to = egui::ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .show(ui, |ui| content(ui, doc, view, actions, &mut state))
                        .inner;
                });
        });
    } else {
        let panel_bg = crate::theme::color_a(
            theme.panel,
            view.surface_alpha(crate::settings::Surface::Panels),
        );
        egui::SidePanel::left("workspace")
            .default_width(245.0)
            .min_width(185.0)
            .max_width(360.0)
            .frame(Frame::new().fill(panel_bg).inner_margin(8.0))
            .show(ctx, |ui| {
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
                switch_to = egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| content(ui, doc, view, actions, &mut state))
                    .inner;
            });
    }

    if let Some((target_sec, target_idx)) = switch_to {
        save_current_into_view(doc, view);
        open_and_focus_tab(target_sec, target_idx, doc, view);
    }

    ctx.data_mut(|d| d.insert_temp(state_id, state));
}

// ---------------------------------------------------------------------------
// Helpers de los ítems (Story / Characters / Worldbuilding)
// ---------------------------------------------------------------------------

fn item_count(view: &ViewSettings, sec: WorkbenchSection) -> usize {
    view.section_len(sec)
}

fn item_label(view: &ViewSettings, sec: WorkbenchSection, idx: usize) -> String {
    match sec {
        WorkbenchSection::Story => view.chapters[idx].display_name(view.language),
        WorkbenchSection::Characters => view.characters[idx].display_name(view.language),
        WorkbenchSection::Worldbuilding => view.worldbuilding[idx].display_name(view.language),
        WorkbenchSection::Drafts => view.drafts[idx].display_name(view.language),
        WorkbenchSection::Outline => view.outline[idx].display_name(view.language),
        WorkbenchSection::Notes => view.notes[idx].display_name(view.language),
        WorkbenchSection::Resources => view.resources[idx].display_name(),
    }
}

fn item_title(view: &ViewSettings, sec: WorkbenchSection, idx: usize) -> String {
    match sec {
        WorkbenchSection::Story => view.chapters[idx].title.clone(),
        WorkbenchSection::Characters => view.characters[idx].title.clone(),
        WorkbenchSection::Worldbuilding => view.worldbuilding[idx].title.clone(),
        WorkbenchSection::Drafts => view.drafts[idx].title.clone(),
        WorkbenchSection::Outline => view.outline[idx].title.clone(),
        WorkbenchSection::Notes => view.notes[idx].title.clone(),
        WorkbenchSection::Resources => view.resources[idx].title.clone(),
    }
}

fn rename_item(
    doc: &mut Document,
    view: &mut ViewSettings,
    sec: WorkbenchSection,
    idx: usize,
    raw: &str,
    is_active: bool,
) {
    let title = match sec {
        WorkbenchSection::Story => {
            view.chapters[idx].set_from_input(raw);
            view.chapters[idx].title.clone()
        }
        WorkbenchSection::Characters => {
            view.characters[idx].set_from_input(raw);
            view.characters[idx].title.clone()
        }
        WorkbenchSection::Worldbuilding => {
            view.worldbuilding[idx].set_from_input(raw);
            view.worldbuilding[idx].title.clone()
        }
        WorkbenchSection::Drafts => {
            view.drafts[idx].set_from_input(raw);
            view.drafts[idx].title.clone()
        }
        WorkbenchSection::Outline => {
            view.outline[idx].set_from_input(raw);
            view.outline[idx].title.clone()
        }
        WorkbenchSection::Notes => {
            view.notes[idx].set_from_input(raw);
            view.notes[idx].title.clone()
        }
        WorkbenchSection::Resources => {
            view.resources[idx].title = raw.trim().to_owned();
            view.resources[idx].title.clone()
        }
    };
    if is_active {
        doc.format.header = title;
    }
    doc.dirty = true;
}

/// Cabecera de sección con texto no seleccionable, una flecha a la derecha
/// para plegar o desplegar (solo si la sección tiene objetos) y, opcionalmente,
/// botón "+". Devuelve (y del centro de la fila, si se pulsó "+").
fn t3(lang: Language, es: &'static str, en: &'static str, pt: &'static str) -> &'static str {
    match lang {
        Language::Spanish => es,
        Language::English => en,
        Language::Portuguese => pt,
    }
}

fn section_header(
    ui: &mut egui::Ui,
    text: &str,
    muted: egui::Color32,
    add_items: Option<&[(AddChoice, &'static str)]>,
    collapsible: bool,
    collapsed: &mut bool,
) -> (f32, Option<AddChoice>, egui::Response) {
    let mut center_y = 0.0;
    let mut choice = None;
    let mut label_resp = None;
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        let lbl = ui.add(
            egui::Label::new(egui::RichText::new(text).size(12.0).strong().color(muted))
                .selectable(false)
                .sense(Sense::click()),
        );
        center_y = lbl.rect.center().y;
        label_resp = Some(lbl);

        if collapsible {
            let (rect, arrow) =
                ui.allocate_exact_size(egui::vec2(18.0, 18.0), Sense::click());
            let c = rect.center();
            let pts = if *collapsed {
                vec![
                    egui::pos2(c.x - 2.5, c.y - 4.5),
                    egui::pos2(c.x - 2.5, c.y + 4.5),
                    egui::pos2(c.x + 4.0, c.y),
                ]
            } else {
                vec![
                    egui::pos2(c.x - 4.5, c.y - 2.5),
                    egui::pos2(c.x + 4.5, c.y - 2.5),
                    egui::pos2(c.x, c.y + 4.0),
                ]
            };
            ui.painter()
                .add(egui::Shape::convex_polygon(pts, muted, Stroke::NONE));
            if arrow.clicked() {
                *collapsed = !*collapsed;
            }
            if arrow.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
        if let Some(items) = add_items {
            let btn = ui.menu_button(
                egui::RichText::new("+").size(13.0).strong(),
                |ui| {
                    for (item, label) in items {
                        if ui.button(format!("{} {}", item.icon(), label)).clicked() {
                            choice = Some(*item);
                            ui.close_menu();
                        }
                    }
                },
            );
            if btn.response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
        }
    });
    (center_y, choice, label_resp.expect("cabecera"))
}

/// Opciones del menú "+" según la categoría.
fn add_choices_for(section: WorkbenchSection, lang: Language) -> Vec<(AddChoice, &'static str)> {
    let tr = lang.tr();
    let mut items = Vec::new();
    match section {
        WorkbenchSection::Worldbuilding => {
            items.push((AddChoice::File, t3(lang, "Entrada", "Entry", "Entrada")));
            items.push((AddChoice::Map, tr.wb_add_map));
        }
        WorkbenchSection::Resources => {
            items.push((AddChoice::Resource, tr.wb_add_resource));
        }
        _ => {
            items.push((AddChoice::File, tr.wb_add_file));
        }
    }
    items.push((AddChoice::Shelf, tr.wb_add_shelf));
    items
}

fn shelf_is_collapsed(state: &WorkspaceState, section: WorkbenchSection, name: &str) -> bool {
    state
        .collapsed_shelves
        .iter()
        .any(|(s, n)| *s == section && n == name)
}

fn toggle_shelf_collapsed(state: &mut WorkspaceState, section: WorkbenchSection, name: &str) {
    if let Some(pos) = state
        .collapsed_shelves
        .iter()
        .position(|(s, n)| *s == section && n == name)
    {
        state.collapsed_shelves.remove(pos);
    } else {
        state.collapsed_shelves.push((section, name.to_owned()));
    }
}

/// Fila de un objeto del workbench. Devuelve el rectángulo dibujado (o `None`
/// si se está renombrando en línea).
#[allow(clippy::too_many_arguments)]
fn item_row(
    ui: &mut egui::Ui,
    section: WorkbenchSection,
    idx: usize,
    icon: &str,
    doc: &mut Document,
    view: &mut ViewSettings,
    state: &mut WorkspaceState,
    switch_to: &mut Option<(WorkbenchSection, usize)>,
    delete_batch: &mut Option<(WorkbenchSection, Vec<usize>)>,
    delete_maps: &mut Option<Vec<usize>>,
    ordered: &[SelItem],
    is_active: bool,
    indent: f32,
) -> Option<egui::Rect> {
    let theme = view.theme;
    let tr = view.language.tr();
    let cat = SelectionCategory::from_section(section);
    let input_id = Id::new("workspace_rename_input");
    let target = (section, idx);
    let highlighted = if view.selection.owns(cat) {
        view.selection.contains(cat, idx)
    } else if section == WorkbenchSection::Resources {
        view.selected_resource == Some(idx)
    } else {
        is_active
    };

    ui.horizontal(|ui| {
        if indent > 0.0 {
            ui.add_space(indent);
        }
        if state.renaming_target == Some(target) {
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
                let raw = state.rename_buf.clone();
                rename_item(doc, view, section, idx, &raw, is_active);
                state.renaming_target = None;
            } else if esc {
                state.renaming_target = None;
            }
            return None;
        }

        let row_w = ui.available_width().max(60.0);
        let (rect, resp) =
            ui.allocate_exact_size(egui::vec2(row_w, 22.0), Sense::click_and_drag());
        if highlighted || resp.hovered() {
            ui.painter().rect_filled(rect, 4.0, color(theme.active));
        }
        let label = item_label(view, section, idx);
        let row_icon = if section == WorkbenchSection::Resources {
            view.resources[idx].icon()
        } else {
            icon
        };
        ui.painter().text(
            egui::pos2(rect.left() + 8.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            format!("{row_icon} {label}"),
            egui::FontId::proportional(12.5),
            if highlighted {
                color(theme.text)
            } else {
                color(theme.muted)
            },
        );

        if resp.clicked() {
            let mods = ui.input(|i| i.modifiers);
            let baseline = active_sel(view, section);
            if mods.shift || mods.command {
                view.selection
                    .click_item(cat, SelItem::Entry(idx), mods, ordered, baseline);
                if section == WorkbenchSection::Resources {
                    view.selected_resource = Some(idx);
                }
            } else {
                view.selection
                    .click_item(cat, SelItem::Entry(idx), mods, ordered, None);
                if section == WorkbenchSection::Resources {
                    view.selected_resource = Some(idx);
                }
                *switch_to = Some(target);
            }
        }
        if resp.double_clicked() {
            *switch_to = Some(target);
            state.renaming_target = Some(target);
            state.focus_rename_input = true;
            state.rename_buf = item_title(view, section, idx);
        }
        if resp.drag_started() {
            // Arrastrar un archivo (o toda la selección) hacia una estantería.
            if !view.selection.contains(cat, idx) {
                view.selection
                    .click_item(cat, SelItem::Entry(idx), egui::Modifiers::NONE, ordered, None);
                if section == WorkbenchSection::Resources {
                    view.selected_resource = Some(idx);
                }
            }
            state.drag_source = Some(DragSource::Items {
                section,
                entries: view.selection.indices(cat),
                maps: view.selection.map_indices(cat),
            });
        }
        if resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        resp.context_menu(|ui| {
            // Clic derecho sobre un ítem fuera de la selección: pasa a ser la selección.
            if !view.selection.contains(cat, idx) {
                view.selection
                    .click_item(cat, SelItem::Entry(idx), egui::Modifiers::NONE, ordered, None);
                if section == WorkbenchSection::Resources {
                    view.selected_resource = Some(idx);
                }
            }
            let single = view.selection.len() <= 1;
            if single && ui.button(tr.wb_rename).clicked() {
                *switch_to = Some(target);
                state.renaming_target = Some(target);
                state.focus_rename_input = true;
                state.rename_buf = item_title(view, section, idx);
                ui.close_menu();
            }
            if single {
                ui.menu_button(tr.wb_move_to_shelf, |ui| {
                    let names = view.shelf_names(section).to_vec();
                    if ui.button(tr.wb_no_shelf).clicked() {
                        view.set_item_shelf(section, idx, None);
                        doc.dirty = true;
                        ui.close_menu();
                    }
                    for name in names {
                        if ui.button(&name).clicked() {
                            view.set_item_shelf(section, idx, Some(name.clone()));
                            doc.dirty = true;
                            ui.close_menu();
                        }
                    }
                });
            }
            if ui.button(tr.wb_delete).clicked() {
                *delete_batch = Some((section, view.selection.indices(cat)));
                *delete_maps = Some(view.selection.map_indices(cat));
                ui.close_menu();
            }
        });
        Some(rect)
    })
    .inner
}

/// Fila de un mapa en la categoría Mundo.
fn map_row(
    ui: &mut egui::Ui,
    idx: usize,
    doc: &mut Document,
    view: &mut ViewSettings,
    state: &mut WorkspaceState,
    delete_batch: &mut Option<(WorkbenchSection, Vec<usize>)>,
    delete_maps: &mut Option<Vec<usize>>,
    ordered: &[SelItem],
    indent: f32,
) -> Option<egui::Rect> {
    let theme = view.theme;
    let tr = view.language.tr();
    let input_id = Id::new("workspace_rename_map");
    let cat = SelectionCategory::Worldbuilding;

    ui.horizontal(|ui| {
        if indent > 0.0 {
            ui.add_space(indent);
        }
        if state.renaming_map == Some(idx) {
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
                let raw = state.rename_buf.clone();
                view.cartography.rename_map(idx, &raw);
                state.renaming_map = None;
                doc.dirty = true;
            } else if esc {
                state.renaming_map = None;
            }
            return None;
        }
        let title = view
            .cartography
            .maps
            .get(idx)
            .map(|e| e.title.clone())
            .unwrap_or_default();
        let selected = view.selection.owns(cat) && view.selection.contains_map(cat, idx);
        let highlighted = selected || (!view.selection.owns(cat) && view.preview_map == Some(idx));
        let (rect, resp) = ui.allocate_exact_size(
            egui::vec2(ui.available_width().max(60.0), 22.0),
            Sense::click_and_drag(),
        );
        if highlighted || resp.hovered() {
            ui.painter().rect_filled(rect, 4.0, color(theme.active));
        }
        let icon_c = egui::pos2(rect.left() + 10.0, rect.center().y);
        art::paint_icon(
            ui.painter(),
            Icon::Map,
            icon_c,
            14.0,
            if highlighted {
                color(theme.text)
            } else {
                color(theme.muted)
            },
        );
        ui.painter().text(
            egui::pos2(rect.left() + 22.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(12.5),
            if highlighted {
                color(theme.text)
            } else {
                color(theme.muted)
            },
        );
        if resp.clicked() {
            let mods = ui.input(|i| i.modifiers);
            let baseline = active_sel(view, WorkbenchSection::Worldbuilding);
            view.selection
                .click_item(cat, SelItem::Map(idx), mods, ordered, baseline);
            if !mods.shift && !mods.command {
                view.preview_map = Some(idx);
            }
        }
        if resp.double_clicked() {
            state.renaming_map = Some(idx);
            state.focus_rename_input = true;
            state.rename_buf = view
                .cartography
                .maps
                .get(idx)
                .map(|e| e.title.clone())
                .unwrap_or_default();
        }
        if resp.drag_started() {
            if !view.selection.contains_map(cat, idx) {
                view.selection.click_item(
                    cat,
                    SelItem::Map(idx),
                    egui::Modifiers::NONE,
                    ordered,
                    None,
                );
            }
            state.drag_source = Some(DragSource::Items {
                section: WorkbenchSection::Worldbuilding,
                entries: view.selection.indices(cat),
                maps: view.selection.map_indices(cat),
            });
        }
        if resp.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
        resp.context_menu(|ui| {
            if !view.selection.contains_map(cat, idx) {
                view.selection.click_item(
                    cat,
                    SelItem::Map(idx),
                    egui::Modifiers::NONE,
                    ordered,
                    None,
                );
            }
            let single = view.selection.len() <= 1;
            if single && ui.button(tr.wb_rename).clicked() {
                state.renaming_map = Some(idx);
                state.focus_rename_input = true;
                state.rename_buf = view
                    .cartography
                    .maps
                    .get(idx)
                    .map(|e| e.title.clone())
                    .unwrap_or_default();
                ui.close_menu();
            }
            if single {
                ui.menu_button(tr.wb_move_to_shelf, |ui| {
                    let names = view.shelf_names(WorkbenchSection::Worldbuilding).to_vec();
                    if ui.button(tr.wb_no_shelf).clicked() {
                        view.cartography.set_map_shelf(idx, None);
                        doc.dirty = true;
                        ui.close_menu();
                    }
                    for name in names {
                        if ui.button(&name).clicked() {
                            view.cartography.set_map_shelf(idx, Some(name.clone()));
                            doc.dirty = true;
                            ui.close_menu();
                        }
                    }
                });
            }
            if ui.button(tr.wb_delete).clicked() {
                *delete_batch = Some((WorkbenchSection::Worldbuilding, view.selection.indices(cat)));
                *delete_maps = Some(view.selection.map_indices(cat));
                ui.close_menu();
            }
        });
        Some(rect)
    })
    .inner
}

/// Ítem abierto de una categoría, para usarlo como ancla de la selección.
fn active_sel(view: &ViewSettings, section: WorkbenchSection) -> Option<SelItem> {
    if section == WorkbenchSection::Worldbuilding {
        if let Some(mi) = view.preview_map {
            return Some(SelItem::Map(mi));
        }
    }
    if view.active_section == Some(section) {
        view.active_index.map(SelItem::Entry)
    } else {
        None
    }
}

/// Cabecera de una estantería dentro de una categoría. Devuelve su rectángulo
/// (o `None` mientras se renombra en línea).
fn shelf_row(
    ui: &mut egui::Ui,
    section: WorkbenchSection,
    name: &str,
    count: usize,
    doc: &mut Document,
    view: &mut ViewSettings,
    state: &mut WorkspaceState,
) -> Option<egui::Rect> {
    let theme = view.theme;
    let tr = view.language.tr();
    let muted = color(theme.muted);
    let target = (section, name.to_owned());
    let input_id = Id::new("workspace_shelf_input");

    if state.renaming_shelf.as_ref() == Some(&target) {
        let resp = ui.add(
            TextEdit::singleline(&mut state.shelf_buf)
                .id(input_id)
                .desired_width(ui.available_width().max(60.0)),
        );
        if state.focus_shelf_input {
            resp.request_focus();
            state.focus_shelf_input = false;
        }
        let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
        let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
        if enter || resp.lost_focus() {
            let raw = state.shelf_buf.clone();
            view.rename_shelf(section, name, &raw);
            doc.dirty = true;
            state.renaming_shelf = None;
        } else if esc {
            state.renaming_shelf = None;
        }
        return None;
    }

    let collapsed = shelf_is_collapsed(state, section, name);
    let (rect, resp) = ui.allocate_exact_size(
        egui::vec2(ui.available_width().max(60.0), 20.0),
        Sense::click(),
    );
    let drag_over = state.drag_source.as_ref().is_some_and(|src| match src {
        DragSource::Items { section: s, .. } => *s == section,
    }) && ui
        .input(|i| i.pointer.interact_pos())
        .is_some_and(|p| rect.contains(p));
    if resp.hovered() || drag_over {
        ui.painter().rect_filled(rect, 4.0, color(theme.active));
    }
    if drag_over {
        ui.painter().rect_stroke(
            rect,
            4.0,
            Stroke::new(1.0_f32, color(theme.accent)),
            egui::StrokeKind::Inside,
        );
    }
    let c = egui::pos2(rect.left() + 9.0, rect.center().y);
    let pts = if collapsed {
        vec![
            egui::pos2(c.x - 2.5, c.y - 4.5),
            egui::pos2(c.x - 2.5, c.y + 4.5),
            egui::pos2(c.x + 4.0, c.y),
        ]
    } else {
        vec![
            egui::pos2(c.x - 4.5, c.y - 2.5),
            egui::pos2(c.x + 4.5, c.y - 2.5),
            egui::pos2(c.x, c.y + 4.0),
        ]
    };
    ui.painter()
        .add(egui::Shape::convex_polygon(pts, muted, Stroke::NONE));
    ui.painter().text(
        egui::pos2(rect.left() + 22.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        format!("{} {}", egui_remixicon::icons::ARCHIVE_DRAWER_LINE, name),
        egui::FontId::proportional(12.0),
        muted,
    );
    ui.painter().text(
        egui::pos2(rect.right() - 8.0, rect.center().y),
        egui::Align2::RIGHT_CENTER,
        count.to_string(),
        egui::FontId::proportional(10.5),
        muted.gamma_multiply(0.8),
    );
    if resp.clicked() && state.drag_source.is_none() {
        toggle_shelf_collapsed(state, section, name);
    }
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    resp.context_menu(|ui| {
        if ui.button(tr.wb_rename).clicked() {
            state.renaming_shelf = Some(target.clone());
            state.shelf_buf = name.to_owned();
            state.focus_shelf_input = true;
            ui.close_menu();
        }
        if ui.button(tr.wb_shelf_delete).clicked() {
            view.remove_shelf(section, name);
            doc.dirty = true;
            ui.close_menu();
        }
    });
    Some(rect)
}

/// Lista de ítems de una sección con selección múltiple (solo dentro de la misma categoría).
///
/// - Clic: selecciona solo ese y lo abre.
/// - Ctrl/Cmd+clic: añade o quita de la selección (no abre).
/// - Shift+clic: selecciona el rango desde el último clic (no abre).
/// - Clic derecho: menú con renombrar (si hay uno solo) y eliminar (todos los seleccionados).
#[allow(clippy::too_many_arguments)]
fn item_list(
    ui: &mut egui::Ui,
    section: WorkbenchSection,
    icon: &str,
    doc: &mut Document,
    view: &mut ViewSettings,
    state: &mut WorkspaceState,
    switch_to: &mut Option<(WorkbenchSection, usize)>,
    delete_batch: &mut Option<(WorkbenchSection, Vec<usize>)>,
    delete_maps: &mut Option<Vec<usize>>,
    header_y: f32,
    guide_x: f32,
) {
    let count = item_count(view, section);
    // Los mapas viven en Mundo y también pueden ir en estanterías.
    let maps: Vec<(usize, String)> = if section == WorkbenchSection::Worldbuilding {
        view.cartography.world_map_titles()
    } else {
        Vec::new()
    };
    // Estanterías declaradas + las que aparezcan en los ítems (proyectos viejos).
    let mut shelves = view.shelf_names(section).to_vec();
    for idx in 0..count {
        if let Some(sh) = view.item_shelf(section, idx) {
            if !shelves.contains(&sh) {
                shelves.push(sh);
            }
        }
    }
    for (mi, _) in &maps {
        if let Some(sh) = view.cartography.map_shelf(*mi) {
            if !shelves.contains(&sh) {
                shelves.push(sh);
            }
        }
    }
    if count == 0 && shelves.is_empty() && maps.is_empty() {
        return;
    }
    // Orden visible de las filas (para Shift+clic y la caja de selección).
    let mut ordered: Vec<SelItem> = Vec::new();
    for idx in 0..count {
        if view.item_shelf(section, idx).is_none() {
            ordered.push(SelItem::Entry(idx));
        }
    }
    for (mi, _) in &maps {
        if view.cartography.map_shelf(*mi).is_none() {
            ordered.push(SelItem::Map(*mi));
        }
    }
    for name in &shelves {
        if shelf_is_collapsed(state, section, name) {
            continue;
        }
        for idx in 0..count {
            if view.item_shelf(section, idx).as_deref() == Some(name.as_str()) {
                ordered.push(SelItem::Entry(idx));
            }
        }
        for (mi, _) in &maps {
            if view.cartography.map_shelf(*mi).as_deref() == Some(name.as_str()) {
                ordered.push(SelItem::Map(*mi));
            }
        }
    }
    let theme = view.theme;
    let tr = view.language.tr();
    let cat = SelectionCategory::from_section(section);
    let muted = color(theme.muted);
    let mut root_rects: Vec<egui::Rect> = Vec::new();
    let mut shelf_groups: Vec<(egui::Rect, Vec<egui::Rect>)> = Vec::new();

    ui.horizontal(|ui| {
        ui.add_space(26.0);
        ui.vertical(|ui| {
            // Ítems sin estantería: a la vista, como siempre.
            for idx in 0..count {
                if view.item_shelf(section, idx).is_some() {
                    continue;
                }
                let is_active = view.preview_map.is_none()
                    && view.active_section == Some(section)
                    && view.active_index == Some(idx);
                if let Some(rect) = item_row(
                    ui,
                    section,
                    idx,
                    icon,
                    doc,
                    view,
                    state,
                    switch_to,
                    delete_batch,
                    delete_maps,
                    &ordered,
                    is_active,
                    0.0,
                ) {
                    root_rects.push(rect);
                    state.frame_rows.push(FrameRow {
                        section,
                        item: SelItem::Entry(idx),
                        rect,
                    });
                }
            }
            for (mi, _) in &maps {
                if view.cartography.map_shelf(*mi).is_some() {
                    continue;
                }
                if let Some(rect) =
                    map_row(ui, *mi, doc, view, state, delete_batch, delete_maps, &ordered, 0.0)
                {
                    root_rects.push(rect);
                    state.frame_rows.push(FrameRow {
                        section,
                        item: SelItem::Map(*mi),
                        rect,
                    });
                }
            }

            // Estanterías: cada una con su cabecera plegable.
            for name in shelves.clone() {
                let indices: Vec<usize> = (0..count)
                    .filter(|&i| {
                        view.item_shelf(section, i).as_deref() == Some(name.as_str())
                    })
                    .collect();
                let map_indices: Vec<usize> = maps
                    .iter()
                    .filter(|(mi, _)| {
                        view.cartography.map_shelf(*mi).as_deref() == Some(name.as_str())
                    })
                    .map(|(mi, _)| *mi)
                    .collect();
                let collapsed = shelf_is_collapsed(state, section, &name);
                let header = shelf_row(
                    ui,
                    section,
                    &name,
                    indices.len() + map_indices.len(),
                    doc,
                    view,
                    state,
                );
                let mut rows = Vec::new();
                if !collapsed {
                    for idx in indices {
                        let is_active = view.preview_map.is_none()
                            && view.active_section == Some(section)
                            && view.active_index == Some(idx);
                        if let Some(rect) = item_row(
                            ui,
                            section,
                            idx,
                            icon,
                            doc,
                            view,
                            state,
                            switch_to,
                            delete_batch,
                            delete_maps,
                            &ordered,
                            is_active,
                            14.0,
                        ) {
                            rows.push(rect);
                            state.frame_rows.push(FrameRow {
                                section,
                                item: SelItem::Entry(idx),
                                rect,
                            });
                        }
                    }
                    for mi in map_indices {
                        if let Some(rect) = map_row(
                            ui,
                            mi,
                            doc,
                            view,
                            state,
                            delete_batch,
                            delete_maps,
                            &ordered,
                            14.0,
                        ) {
                            rows.push(rect);
                            state.frame_rows.push(FrameRow {
                                section,
                                item: SelItem::Map(mi),
                                rect,
                            });
                        }
                    }
                }
                if let Some(h) = header {
                    // Soltar un archivo arrastrado sobre la estantería.
                    let pointer_over = ui
                        .input(|i| i.pointer.interact_pos())
                        .is_some_and(|p| h.contains(p));
                    let released = ui.input(|i| i.pointer.any_released());
                    if pointer_over && released {
                        if let Some(DragSource::Items {
                            section: from_section,
                            entries,
                            maps,
                        }) = state.drag_source.take()
                        {
                            let mut moved = false;
                            if from_section == section {
                                for i in entries {
                                    view.set_item_shelf(section, i, Some(name.clone()));
                                    moved = true;
                                }
                            }
                            if section == WorkbenchSection::Worldbuilding {
                                for mi in maps {
                                    view.cartography.set_map_shelf(mi, Some(name.clone()));
                                    moved = true;
                                }
                            }
                            if moved {
                                doc.dirty = true;
                                if shelf_is_collapsed(state, section, &name) {
                                    toggle_shelf_collapsed(state, section, &name);
                                }
                            }
                        }
                    }
                    state.frame_blocks.push(h);
                    shelf_groups.push((h, rows));
                }
            }

            // Crear una estantería nueva.
            if state.new_shelf == Some(section) {
                ui.horizontal(|ui| {
                    ui.add_space(14.0);
                    let resp = ui.add(
                        TextEdit::singleline(&mut state.shelf_buf)
                            .hint_text(tr.wb_new_shelf)
                            .desired_width(ui.available_width().max(60.0)),
                    );
                    if state.focus_shelf_input {
                        resp.request_focus();
                        state.focus_shelf_input = false;
                    }
                    let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                    let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
                    if enter || resp.lost_focus() {
                        let raw = state.shelf_buf.clone();
                        if !raw.trim().is_empty() {
                            let final_name = view.add_shelf(section, &raw);
                            if !final_name.is_empty() {
                                // Si hay algo seleccionado, entra directo a la estantería.
                                for i in view.selection.indices(cat) {
                                    view.set_item_shelf(section, i, Some(final_name.clone()));
                                }
                                for mi in view.selection.map_indices(cat) {
                                    view.cartography
                                        .set_map_shelf(mi, Some(final_name.clone()));
                                }
                                doc.dirty = true;
                            }
                        }
                        state.new_shelf = None;
                    } else if esc {
                        state.new_shelf = None;
                    }
                });
            } else if count > 0 || !maps.is_empty() {
                let btn = ui.add(
                    egui::Label::new(
                        egui::RichText::new(format!("＋ {}", tr.wb_new_shelf))
                            .size(11.5)
                            .color(muted),
                    )
                    .sense(Sense::click()),
                );
                if btn.clicked() {
                    state.new_shelf = Some(section);
                    state.shelf_buf.clear();
                    state.focus_shelf_input = true;
                }
                state.frame_blocks.push(btn.rect);
                if btn.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
            }
        });
    });

    // Líneas del árbol: de la categoría a cada objeto y a cada estantería.
    let stroke = Stroke::new(1.0_f32, color(theme.border));
    let mut bottom = header_y;
    for rect in &root_rects {
        bottom = bottom.max(rect.bottom());
    }
    for (header, rows) in &shelf_groups {
        bottom = bottom.max(header.bottom());
        if let Some(last) = rows.last() {
            bottom = bottom.max(last.bottom());
        }
    }
    if bottom > header_y {
        ui.painter().line_segment(
            [egui::pos2(guide_x, header_y), egui::pos2(guide_x, bottom)],
            stroke,
        );
    }
    for rect in &root_rects {
        ui.painter().line_segment(
            [
                egui::pos2(guide_x, rect.center().y),
                egui::pos2((guide_x + 11.0).min(rect.left() - 1.0), rect.center().y),
            ],
            stroke,
        );
    }
    for (header, rows) in &shelf_groups {
        ui.painter().line_segment(
            [
                egui::pos2(guide_x, header.center().y),
                egui::pos2((guide_x + 11.0).min(header.left() - 1.0), header.center().y),
            ],
            stroke,
        );
        let sx = guide_x + 14.0;
        if let (Some(first), Some(last)) = (rows.first(), rows.last()) {
            ui.painter().line_segment(
                [
                    egui::pos2(sx, header.bottom()),
                    egui::pos2(sx, last.bottom().max(first.bottom())),
                ],
                stroke,
            );
            for rect in rows {
                ui.painter().line_segment(
                    [
                        egui::pos2(sx, rect.center().y),
                        egui::pos2((sx + 9.0).min(rect.left() - 1.0), rect.center().y),
                    ],
                    stroke,
                );
            }
        }
    }

    // Fantasma junto al puntero mientras se arrastra un archivo.
    if let Some(DragSource::Items {
        section: drag_section,
        entries,
        maps,
    }) = &state.drag_source
    {
        let mut label = None;
        if *drag_section == section {
            if let Some(&first) = entries.first() {
                label = Some(format!("{} {}", icon, item_label(view, section, first)));
            }
        }
        if label.is_none() && section == WorkbenchSection::Worldbuilding {
            if let Some(&mi) = maps.first() {
                let title = view
                    .cartography
                    .maps
                    .get(mi)
                    .map(|e| e.title.clone())
                    .unwrap_or_default();
                label = Some(format!("🗺 {title}"));
            }
        }
        if let Some(mut text) = label {
            let total = entries.len() + maps.len();
            if total > 1 {
                text = format!("{text}  +{}", total - 1);
            }
            if let Some(pos) = ui.input(|i| i.pointer.interact_pos()) {
                let galley = ui.painter().layout_no_wrap(
                    text,
                    egui::FontId::proportional(12.5),
                    color(theme.text),
                );
                let pad = egui::vec2(6.0, 3.0);
                let rect = egui::Rect::from_min_size(
                    pos + egui::vec2(4.0, 4.0),
                    galley.size() + pad * 2.0,
                );
                let painter = ui.ctx().layer_painter(egui::LayerId::new(
                    egui::Order::Tooltip,
                    Id::new("wb_drag_ghost"),
                ));
                painter.rect_filled(rect, 5.0, color(theme.panel));
                painter.rect_stroke(
                    rect,
                    5.0,
                    Stroke::new(1.0_f32, color(theme.accent)),
                    egui::StrokeKind::Inside,
                );
                painter.galley(rect.min + pad, galley, color(theme.text));
            }
        }
    }
}


/// Caja de selección: se inicia al pulsar en una zona vacía y selecciona las filas
/// que quedan dentro del rectángulo mientras se arrastra.
fn handle_marquee(ui: &egui::Ui, view: &mut ViewSettings, state: &mut WorkspaceState) {
    let (pressed, released, pointer, mods) = ui.input(|i| {
        (
            i.pointer.primary_pressed(),
            i.pointer.any_released(),
            i.pointer.interact_pos(),
            i.modifiers,
        )
    });

    if state.marquee.is_none() && pressed {
        if let Some(p) = pointer {
            if ui.clip_rect().contains(p)
                && !state.frame_blocks.iter().any(|r| r.contains(p))
                && !state.frame_rows.iter().any(|r| r.rect.contains(p))
                && !state.frame_rows.is_empty()
            {
                let mut best: Option<(f32, WorkbenchSection)> = None;
                for row in &state.frame_rows {
                    let d = if row.rect.y_range().contains(p.y) {
                        0.0
                    } else {
                        (row.rect.center().y - p.y).abs()
                    };
                    if best.map_or(true, |(bd, _)| d < bd) {
                        best = Some((d, row.section));
                    }
                }
                if let Some((_, section)) = best {
                    state.marquee = Some(Marquee {
                        section,
                        start: p,
                        additive: mods.shift || mods.command,
                    });
                }
            }
        }
    }

    let Some(m) = state.marquee.clone() else {
        return;
    };
    let Some(cur) = pointer else {
        if released {
            state.marquee = None;
        }
        return;
    };
    let rect = egui::Rect::from_two_pos(m.start, cur);
    let dragged = (cur - m.start).length() > 4.0;
    let cat = SelectionCategory::from_section(m.section);

    if dragged {
        let hits: Vec<SelItem> = state
            .frame_rows
            .iter()
            .filter(|r| r.section == m.section && rect.intersects(r.rect))
            .map(|r| r.item)
            .collect();
        view.selection.select_many(cat, &hits, m.additive);
    }

    if dragged {
        let theme = view.theme;
        let painter = ui.painter();
        painter.rect_filled(rect, 2.0, color(theme.accent).gamma_multiply(0.10));
        painter.rect_stroke(
            rect,
            2.0,
            Stroke::new(1.0_f32, color(theme.accent)),
            egui::StrokeKind::Inside,
        );
    }

    if released {
        if !dragged && !m.additive {
            view.selection.clear();
        }
        state.marquee = None;
    }
}

/// Contenido del explorador, compartido entre el panel acoplado y el viewport flotante.
/// Contenido del explorador, compartido entre el panel acoplado y el viewport flotante.
fn content(
    ui: &mut egui::Ui,
    doc: &mut Document,
    view: &mut ViewSettings,
    actions: &mut Actions,
    state: &mut WorkspaceState,
) -> Option<(WorkbenchSection, usize)> {
    let mut switch_to: Option<(WorkbenchSection, usize)> = None;
    let mut delete_batch: Option<(WorkbenchSection, Vec<usize>)> = None;
    let mut delete_maps: Option<Vec<usize>> = None;
    let theme = view.theme;
    let muted = color(theme.muted);
    let tr = view.language.tr();

    let spine_x = ui.max_rect().left() + 5.0;
    let spine_top_y = ui.cursor().top() + 2.0;
    let line_stroke = Stroke::new(1.0_f32, color(theme.border));
    state.frame_rows.clear();
    state.frame_blocks.clear();
    ui.add_space(4.0);

    // --- CATEGORÍAS VISIBLES ---
    // Todas las categorías están siempre presentes; el contenido de cada una
    // depende de la plantilla o de lo que el usuario agregue.
    for (pos, section) in crate::settings::CREATABLE_SECTIONS
        .iter()
        .copied()
        .enumerate()
    {
        if pos > 0 {
            ui.add_space(10.0);
        }
        let name = view.language.tower_section_name(section);
        let has_items = item_count(view, section) > 0
            || (section == WorkbenchSection::Worldbuilding && !view.cartography.maps.is_empty());
        let add_items = add_choices_for(section, view.language);
        let (header_y, add_choice, header) = section_header(
            ui,
            &format!("{} {}", section.icon(), name),
            muted,
            Some(&add_items),
            has_items,
            &mut state.collapsed[section.idx()],
        );
        // Soltar sobre la cabecera de la categoría = sacarlo de la estantería.
        let header_bar = egui::Rect::from_min_max(
            egui::pos2(ui.max_rect().left(), header.rect.top() - 2.0),
            egui::pos2(ui.max_rect().right(), header.rect.bottom() + 2.0),
        );
        state.frame_blocks.push(header_bar);
        let drag_from_section = state.drag_source.as_ref().is_some_and(|src| match src {
            DragSource::Items { section: s, .. } => *s == section,
        });
        if drag_from_section
            && ui
                .input(|i| i.pointer.interact_pos())
                .is_some_and(|p| header_bar.contains(p))
            && ui.input(|i| i.pointer.any_released())
        {
            if let Some(DragSource::Items {
                section: from_section,
                entries,
                maps,
            }) = state.drag_source.take()
            {
                if from_section == section {
                    for i in entries {
                        view.set_item_shelf(section, i, None);
                    }
                    doc.dirty = true;
                }
                if section == WorkbenchSection::Worldbuilding {
                    for mi in maps {
                        view.cartography.set_map_shelf(mi, None);
                    }
                    doc.dirty = true;
                }
            }
        }
        if section == WorkbenchSection::Worldbuilding {
            header.context_menu(|ui| {
                if ui
                    .button(t3(view.language, "Nueva entrada", "New entry", "Nova entrada"))
                    .clicked()
                {
                    actions.new_world_entry = true;
                    ui.close_menu();
                }
                if ui
                    .button(t3(view.language, "Nuevo mapa", "New map", "Novo mapa"))
                    .clicked()
                {
                    view.view_mode = ViewMode::Cartography;
                    view.cartography
                        .open_new_map_dialog(t3(view.language, "Mapa", "Map", "Mapa"));
                    ui.close_menu();
                }
            });
        }
        if let Some(choice) = add_choice {
            match choice {
                AddChoice::File => match section {
                    WorkbenchSection::Story => actions.new_chapter = true,
                    WorkbenchSection::Characters => actions.new_character_sheet = true,
                    WorkbenchSection::Worldbuilding => actions.new_world_entry = true,
                    WorkbenchSection::Drafts
                    | WorkbenchSection::Outline
                    | WorkbenchSection::Notes => actions.new_entry = Some(section),
                    WorkbenchSection::Resources => {}
                },
                AddChoice::Shelf => {
                    state.new_shelf = Some(section);
                    state.shelf_buf.clear();
                    state.focus_shelf_input = true;
                }
                AddChoice::Map => {
                    view.view_mode = ViewMode::Cartography;
                    view.cartography
                        .open_new_map_dialog(t3(view.language, "Mapa", "Map", "Mapa"));
                }
                AddChoice::Resource => {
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
                        doc.status = tr.wb_import_unavailable.into();
                    }
                }
            }
        }
        draw_branch_arrow(ui.painter(), spine_x, spine_x + 11.0, header_y, line_stroke);
        if !state.collapsed[section.idx()] {
            item_list(
                ui,
                section,
                section.item_icon(),
                doc,
                view,
                state,
                &mut switch_to,
                &mut delete_batch,
                &mut delete_maps,
                header_y,
                spine_x + 11.0,
            );
        }
    }

    // Al soltar en cualquier lado se termina el arrastre (las estanterías ya
    // tuvieron su oportunidad de recibirlo mientras se dibujaban).
    if ui.input(|i| i.pointer.any_released()) {
        state.drag_source = None;
    }

    // --- 5. TRASH ---
    ui.add_space(10.0);
    let (trash_y, _, _) = section_header(
        ui,
        &format!("{} {}", egui_remixicon::icons::DELETE_BIN_LINE, tr.wb_trash),
        muted,
        None,
        !view.trash.is_empty(),
        &mut state.collapsed[7],
    );
    draw_branch_arrow(ui.painter(), spine_x, spine_x + 11.0, trash_y, line_stroke);

    let mut restore_sel = false;
    let mut purge_sel = false;
    let mut empty_all = false;
    let trash_cat = SelectionCategory::Trash;

    if state.collapsed[7] {
        // Plegada: no se dibuja la lista de la papelera.
    } else if !view.trash.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(26.0);
            ui.vertical(|ui| {
                for idx in 0..view.trash.len() {
                    let is_sel = view.selection.contains(trash_cat, idx);
                    let row_w = ui.available_width().max(60.0);
                    let (rect, resp) =
                        ui.allocate_exact_size(egui::vec2(row_w, 22.0), Sense::click());
                    // Línea del árbol desde la categoría hasta este objeto.
                    let gx = spine_x + 11.0;
                    let stroke = Stroke::new(1.0_f32, color(theme.border));
                    if idx == 0 {
                        ui.painter().line_segment(
                            [egui::pos2(gx, trash_y), egui::pos2(gx, rect.top())],
                            stroke,
                        );
                    }
                    ui.painter().line_segment(
                        [egui::pos2(gx, rect.top()), egui::pos2(gx, rect.bottom())],
                        stroke,
                    );
                    ui.painter().line_segment(
                        [
                            egui::pos2(gx, rect.center().y),
                            egui::pos2((gx + 11.0).min(rect.left() - 1.0), rect.center().y),
                        ],
                        stroke,
                    );
                    if is_sel || resp.hovered() {
                        ui.painter().rect_filled(rect, 4.0, color(theme.active));
                    }
                    let label = view.trash[idx].display_name(view.language);
                    ui.painter().text(
                        egui::pos2(rect.left() + 8.0, rect.center().y),
                        egui::Align2::LEFT_CENTER,
                        label,
                        egui::FontId::proportional(12.5),
                        if is_sel {
                            color(theme.text)
                        } else {
                            color(theme.muted)
                        },
                    );
                    if resp.clicked() {
                        let mods = ui.input(|i| i.modifiers);
                        view.selection.click(trash_cat, idx, mods, None);
                    }
                    state.frame_blocks.push(rect);
                    resp.context_menu(|ui| {
                        // Clic derecho sobre un ítem fuera de la selección: pasa a ser la selección.
                        if !view.selection.contains(trash_cat, idx) {
                            view.selection
                                .click(trash_cat, idx, egui::Modifiers::NONE, None);
                        }
                        if ui.button(tr.wb_restore).clicked() {
                            restore_sel = true;
                            ui.close_menu();
                        }
                        if ui.button(tr.wb_delete_forever).clicked() {
                            purge_sel = true;
                            ui.close_menu();
                        }
                    });
                }

                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let has_sel = view.selection.owns(trash_cat);
                    let restore_btn = ui.add_enabled(has_sel, egui::Button::new(tr.wb_restore));
                    if restore_btn.clicked() {
                        restore_sel = true;
                    }
                    let delete_btn = ui.add_enabled(has_sel, egui::Button::new(tr.wb_delete));
                    if delete_btn.clicked() {
                        purge_sel = true;
                    }
                    let empty_btn = ui.button(tr.wb_empty_trash);
                    if empty_btn.clicked() {
                        empty_all = true;
                    }
                    state.frame_blocks.push(restore_btn.rect);
                    state.frame_blocks.push(delete_btn.rect);
                    state.frame_blocks.push(empty_btn.rect);
                });
            });
        });
    }

    let last_branch_y = trash_y;
    if last_branch_y > spine_top_y {
        ui.painter().line_segment(
            [
                Pos2::new(spine_x, spine_top_y),
                Pos2::new(spine_x, last_branch_y),
            ],
            line_stroke,
        );
    }

    // Tecla Supr: solo con el ratón sobre el workbench y sin un campo de texto con foco.
    let del_pressed = ui.ctx().input(|i| i.key_pressed(egui::Key::Delete))
        && !ui.ctx().wants_keyboard_input()
        && ui.rect_contains_pointer(ui.max_rect());
    if del_pressed {
        match view.selection.category() {
            Some(SelectionCategory::Trash) => purge_sel = true,
            Some(cat) => {
                if let Some(sec) = cat.section() {
                    let idxs = view.selection.indices(cat);
                    if !idxs.is_empty() {
                        delete_batch = Some((sec, idxs));
                    }
                    let maps = view.selection.map_indices(cat);
                    if !maps.is_empty() {
                        delete_maps = Some(maps);
                    }
                }
            }
            None => {}
        }
    }

    // Acciones de la papelera (después de dibujar, para no mutar a media iteración).
    if restore_sel {
        let idxs = view.selection.indices(trash_cat);
        view.restore_from_trash(&idxs);
        doc.status.clear();
        doc.dirty = true;
    }
    if purge_sel {
        let idxs = view.selection.indices(trash_cat);
        let msg = format!("{} {}", idxs.len(), tr.wb_selected_suffix);
        if !idxs.is_empty() && doc.confirm_delete(&msg) {
            view.purge_trash(&idxs);
            // Lo borrado para siempre ya no se puede deshacer.
            view.clear_undo_history();
            doc.status.clear();
            doc.dirty = true;
        }
    }
    if empty_all && !view.trash.is_empty() && doc.confirm_delete(tr.wb_all_trash) {
        let all: Vec<usize> = (0..view.trash.len()).collect();
        view.purge_trash(&all);
        view.clear_undo_history();
        doc.status.clear();
        doc.dirty = true;
    }

    // Mover mapas seleccionados a la papelera (igual que el resto de archivos).
    if let Some(mut maps) = delete_maps {
        maps.sort_unstable();
        maps.dedup();
        if view.move_maps_to_trash(&maps) > 0 {
            doc.status.clear();
            doc.dirty = true;
        }
    }

    // Borrar desde el workbench = mover a la papelera (sin confirmación, es recuperable).
    if let Some((sec, idxs)) = delete_batch {
        if idxs.is_empty() {
            // Puede ser un borrado solo de mapas, ya atendido arriba.
        } else {
            // Guarda lo editado antes de que los ítems salgan de la lista.
            save_current_into_view(doc, view);
            let snapshot = view.snapshot_workbench(&doc.text, &doc.format.header);

            if view.move_many_to_trash(sec, &idxs) > 0 {
                view.push_undo(snapshot);
                state.renaming_target = None;
                doc.status.clear();
                doc.dirty = true;

                if sec != WorkbenchSection::Resources {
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
        }
    }

    // Caja de selección: al final, cuando ya se conocen todas las filas y botones
    // del explorador (incluida la papelera).
    handle_marquee(ui, view, state);

    switch_to
}
