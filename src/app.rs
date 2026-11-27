use crate::{
    document::{load_recent_projects, save_recent_projects, Document},
    fonts,
    novel_format::{is_novel_path, NovelProjectData, NOVEL_FORMAT_VERSION},
    settings::{
        character_sheet_template, worldbuilding_template, ChapterItem, OpenTab, StartScreen,
        ViewSettings, WorkbenchEntry, WorkbenchSection,
    },
    ui::{self, workspace::open_and_focus_tab, Actions},
};
use eframe::egui::{self, Align2, Color32, Frame, Margin, Stroke, TextEdit, Vec2, Window};
use std::path::PathBuf;

const CLEAR_BG: Color32 = Color32::from_rgb(28, 26, 30);
const TAB_BAR_BG: Color32 = Color32::from_rgb(22, 20, 24);
const TAB_ACTIVE_BG: Color32 = Color32::from_rgb(44, 41, 49);
const CARD_BG: Color32 = Color32::from_rgb(38, 36, 40);
const MUTED_TEXT: Color32 = Color32::from_rgb(165, 160, 172);

pub struct NovelEditor {
    doc: Document,
    view: ViewSettings,
    pages: usize,
}

impl NovelEditor {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let names = fonts::setup_fonts(&cc.egui_ctx);
        // Ctrl +/- controla el zoom de la hoja, no el de toda la interfaz.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);
        cc.egui_ctx.set_visuals(egui::Visuals::dark());

        let mut doc = Document::new();
        doc.format.font = names.first().cloned();
        doc.format.sanitize();

        let mut view = ViewSettings::new(names);
        view.recent_files = load_recent_projects();

        Self {
            doc,
            view,
            pages: 1,
        }
    }

    fn push_recent(&mut self, path: PathBuf) {
        self.view.recent_files.retain(|p| p != &path);
        self.view.recent_files.insert(0, path);
        self.view.recent_files.truncate(8);
        save_recent_projects(&self.view.recent_files);
    }

    fn build_project_data(&self) -> NovelProjectData {
        NovelProjectData {
            version: NOVEL_FORMAT_VERSION,
            project_name: self.doc.title(),
            format: self.doc.format.clone(),
            chapters: self.view.chapters.clone(),
            characters: self.view.characters.clone(),
            worldbuilding: self.view.worldbuilding.clone(),
            open_tabs: self.view.open_tabs.clone(),
            active_section: self.view.active_section,
            active_index: self.view.active_index,
        }
    }

    fn apply_project_data(&mut self, data: NovelProjectData) {
        self.view.chapters = data.chapters;
        self.view.characters = data.characters;
        self.view.worldbuilding = data.worldbuilding;
        self.view.open_tabs = data.open_tabs;
        self.view.active_section = data.active_section;
        self.view.active_index = data.active_index;
        self.view.workspace_empty = self.view.chapters.is_empty()
            && self.view.characters.is_empty()
            && self.view.worldbuilding.is_empty();

        if let (Some(sec), Some(idx)) = (self.view.active_section, self.view.active_index) {
            open_and_focus_tab(sec, idx, &mut self.doc, &mut self.view);
            self.view.has_pages = true;
        } else if let Some(first_tab) = self.view.open_tabs.first().copied() {
            open_and_focus_tab(first_tab.section, first_tab.index, &mut self.doc, &mut self.view);
            self.view.has_pages = true;
        } else {
            self.view.has_pages = false;
            self.doc.text.clear();
            self.doc.format.header.clear();
        }
    }

    fn tab_label(&self, tab: OpenTab) -> String {
        match tab.section {
            WorkbenchSection::Story => self
                .view
                .chapters
                .get(tab.index)
                .map(|c| format!("📄 {}", c.display_name()))
                .unwrap_or_else(|| format!("📄 Chapter {}", tab.index + 1)),
            WorkbenchSection::Characters => self
                .view
                .characters
                .get(tab.index)
                .map(|c| format!("🪪 {}", c.display_name()))
                .unwrap_or_else(|| format!("🪪 Character {}", tab.index + 1)),
            WorkbenchSection::Worldbuilding => self
                .view
                .worldbuilding
                .get(tab.index)
                .map(|c| format!("🌍 {}", c.display_name()))
                .unwrap_or_else(|| format!("🌍 World {}", tab.index + 1)),
        }
    }

    fn show_tabs_bar(&mut self, ctx: &egui::Context) {
        if self.view.open_tabs.is_empty() {
            return;
        }

        let mut select_tab: Option<OpenTab> = None;
        let mut close_tab_pos: Option<usize> = None;

        egui::TopBottomPanel::top("editor_tabs_bar")
            .exact_height(30.0)
            .frame(Frame::new().fill(TAB_BAR_BG).inner_margin(Margin::symmetric(6, 3)))
            .show(ctx, |ui| {
                ui.painter().rect_filled(ui.max_rect(), 0.0, TAB_BAR_BG);
                egui::ScrollArea::horizontal()
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (pos, tab) in self.view.open_tabs.iter().copied().enumerate() {
                                let is_active = self.view.active_section == Some(tab.section)
                                    && self.view.active_index == Some(tab.index);

                                let label_txt = self.tab_label(tab);
                                let galley = ui.painter().layout_no_wrap(
                                    label_txt.clone(),
                                    egui::FontId::proportional(12.0),
                                    Color32::WHITE,
                                );
                                let tab_w = (galley.size().x + 34.0).clamp(90.0, 210.0);
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(tab_w, 24.0),
                                    egui::Sense::click(),
                                );

                                let fill = if is_active {
                                    TAB_ACTIVE_BG
                                } else if resp.hovered() {
                                    Color32::from_rgb(34, 31, 38)
                                } else {
                                    Color32::TRANSPARENT
                                };
                                ui.painter().rect_filled(rect, 4.0, fill);
                                if is_active {
                                    ui.painter().line_segment(
                                        [
                                            egui::pos2(rect.left() + 4.0, rect.bottom() - 1.0),
                                            egui::pos2(rect.right() - 4.0, rect.bottom() - 1.0),
                                        ],
                                        Stroke::new(2.0_f32, Color32::from_rgb(175, 170, 182)),
                                    );
                                }

                                ui.painter().text(
                                    egui::pos2(rect.left() + 8.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    label_txt,
                                    egui::FontId::proportional(12.0),
                                    if is_active {
                                        Color32::WHITE
                                    } else {
                                        MUTED_TEXT
                                    },
                                );

                                let close_rect = egui::Rect::from_center_size(
                                    egui::pos2(rect.right() - 12.0, rect.center().y),
                                    egui::vec2(14.0, 14.0),
                                );
                                let close_hovered = ui
                                    .input(|i| i.pointer.hover_pos())
                                    .is_some_and(|p| close_rect.contains(p));
                                ui.painter().text(
                                    close_rect.center(),
                                    Align2::CENTER_CENTER,
                                    "×",
                                    egui::FontId::proportional(12.5),
                                    if close_hovered {
                                        Color32::WHITE
                                    } else {
                                        MUTED_TEXT
                                    },
                                );

                                if resp.clicked() {
                                    if close_hovered {
                                        close_tab_pos = Some(pos);
                                    } else if !is_active {
                                        select_tab = Some(tab);
                                    }
                                }
                            }
                        });
                    });
            });

        if let Some(tab) = select_tab {
            self.save_active_item();
            open_and_focus_tab(tab.section, tab.index, &mut self.doc, &mut self.view);
        }

        if let Some(pos) = close_tab_pos {
            self.save_active_item();
            let closed = self.view.open_tabs.remove(pos);
            let was_active = self.view.active_section == Some(closed.section)
                && self.view.active_index == Some(closed.index);

            if was_active {
                if let Some(next_tab) = self
                    .view
                    .open_tabs
                    .get(pos.min(self.view.open_tabs.len().saturating_sub(1)))
                    .copied()
                {
                    open_and_focus_tab(
                        next_tab.section,
                        next_tab.index,
                        &mut self.doc,
                        &mut self.view,
                    );
                } else {
                    self.view.active_section = None;
                    self.view.active_index = None;
                    self.view.has_pages = false;
                    self.doc.text.clear();
                    self.doc.format.header.clear();
                }
            }
        }
    }

    fn save_active_item(&mut self) {
        let Some(section) = self.view.active_section else {
            return;
        };
        let Some(idx) = self.view.active_index else {
            return;
        };
        match section {
            WorkbenchSection::Story => {
                if let Some(item) = self.view.chapters.get_mut(idx) {
                    item.text = self.doc.text.clone();
                    if !self.doc.format.header.is_empty() || !item.title.is_empty() {
                        item.title = self.doc.format.header.clone();
                    }
                }
            }
            WorkbenchSection::Characters => {
                if let Some(item) = self.view.characters.get_mut(idx) {
                    item.text = self.doc.text.clone();
                    if !self.doc.format.header.is_empty() || !item.title.is_empty() {
                        item.title = self.doc.format.header.clone();
                    }
                }
            }
            WorkbenchSection::Worldbuilding => {
                if let Some(item) = self.view.worldbuilding.get_mut(idx) {
                    item.text = self.doc.text.clone();
                    if !self.doc.format.header.is_empty() || !item.title.is_empty() {
                        item.title = self.doc.format.header.clone();
                    }
                }
            }
        }
    }

    fn create_new_chapter(&mut self) {
        self.save_active_item();

        let num = self.view.chapters.len() + 1;
        self.view
            .chapters
            .push(ChapterItem::new(num, String::new(), String::new()));
        let new_idx = self.view.chapters.len() - 1;

        self.view.workspace_empty = false;
        self.doc.dirty = true;
        open_and_focus_tab(
            WorkbenchSection::Story,
            new_idx,
            &mut self.doc,
            &mut self.view,
        );
    }

    fn create_new_character_sheet(&mut self) {
        self.save_active_item();

        let num = self.view.characters.len() + 1;
        let template = character_sheet_template(num);
        self.view.characters.push(WorkbenchEntry::new(
            num,
            "Character",
            String::new(),
            template,
        ));
        let new_idx = self.view.characters.len() - 1;

        self.view.workspace_empty = false;
        self.doc.dirty = true;
        open_and_focus_tab(
            WorkbenchSection::Characters,
            new_idx,
            &mut self.doc,
            &mut self.view,
        );
    }

    fn create_new_world_entry(&mut self) {
        self.save_active_item();

        let num = self.view.worldbuilding.len() + 1;
        let template = worldbuilding_template(num);
        self.view.worldbuilding.push(WorkbenchEntry::new(
            num,
            "World",
            String::new(),
            template,
        ));
        let new_idx = self.view.worldbuilding.len() - 1;

        self.view.workspace_empty = false;
        self.doc.dirty = true;
        open_and_focus_tab(
            WorkbenchSection::Worldbuilding,
            new_idx,
            &mut self.doc,
            &mut self.view,
        );
    }

    fn reset_project_sections(&mut self) {
        self.view.chapters.clear();
        self.view.characters.clear();
        self.view.worldbuilding.clear();
        self.view.open_tabs.clear();
        self.view.active_section = None;
        self.view.active_index = None;
    }

    fn show_start_window(&mut self, ctx: &egui::Context) {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(CLEAR_BG))
            .show(ctx, |ui| {
                ui.painter().rect_filled(ui.max_rect(), 0.0, CLEAR_BG);
            });

        let window_title = match self.view.start_screen {
            StartScreen::Home => "Inicio",
            StartScreen::NewTemplate => "Nuevo proyecto",
            StartScreen::NameProject => "Nombre del proyecto",
            StartScreen::Editor => return,
        };

        let mut open = true;
        Window::new(window_title)
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .fixed_size(Vec2::new(340.0, 0.0))
            .frame(
                Frame::new()
                    .fill(CARD_BG)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(75, 70, 84)))
                    .corner_radius(8.0)
                    .inner_margin(Margin::symmetric(20, 16)),
            )
            .show(ctx, |ui| {
                ui.set_width(300.0);

                match self.view.start_screen {
                    StartScreen::Home => {
                        ui.label(
                            egui::RichText::new("Selecciona una opción")
                                .size(13.0)
                                .color(MUTED_TEXT),
                        );
                        ui.add_space(12.0);

                        if ui
                            .add_sized([300.0, 32.0], egui::Button::new("Nuevo"))
                            .clicked()
                        {
                            self.view.start_screen = StartScreen::NewTemplate;
                        }

                        ui.add_space(6.0);

                        if ui
                            .add_sized([300.0, 32.0], egui::Button::new("Cargar"))
                            .clicked()
                        {
                            if let Some((path, data)) = self.doc.open_novel_dialog() {
                                self.push_recent(path);
                                self.apply_project_data(data);
                                self.view.start_screen = StartScreen::Editor;
                            }
                        }

                        ui.add_space(10.0);
                        ui.separator();
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Recientes")
                                .size(12.0)
                                .strong()
                                .color(MUTED_TEXT),
                        );
                        ui.add_space(4.0);

                        if self.view.recent_files.is_empty() {
                            ui.label(
                                egui::RichText::new("Sin proyectos recientes")
                                    .size(12.0)
                                    .color(MUTED_TEXT),
                            );
                        } else {
                            let recents = self.view.recent_files.clone();
                            for path in recents {
                                let label = path
                                    .file_stem()
                                    .and_then(|s| s.to_str())
                                    .unwrap_or("Proyecto")
                                    .to_owned();
                                if ui
                                    .add_sized(
                                        [300.0, 24.0],
                                        egui::Button::new(format!("📄 {label}")).frame(false),
                                    )
                                    .clicked()
                                {
                                    self.push_recent(path.clone());
                                    if is_novel_path(&path) {
                                        if let Ok(data) = self.doc.load_novel_project(path) {
                                            self.apply_project_data(data);
                                            self.view.start_screen = StartScreen::Editor;
                                        }
                                    } else {
                                        self.doc.open_path(path);
                                        self.reset_project_sections();
                                        let title = self.doc.format.header.clone();
                                        self.view
                                            .chapters
                                            .push(ChapterItem::new(1, title, self.doc.text.clone()));
                                        self.view.open_tabs.push(OpenTab {
                                            section: WorkbenchSection::Story,
                                            index: 0,
                                        });
                                        self.view.active_section = Some(WorkbenchSection::Story);
                                        self.view.active_index = Some(0);
                                        self.view.workspace_empty = false;
                                        self.view.has_pages = true;
                                        self.view.start_screen = StartScreen::Editor;
                                    }
                                }
                            }
                        }
                    }

                    StartScreen::NewTemplate => {
                        ui.label(
                            egui::RichText::new("Elige una plantilla")
                                .size(13.0)
                                .color(MUTED_TEXT),
                        );
                        ui.add_space(12.0);

                        if ui
                            .add_sized([300.0, 34.0], egui::Button::new("Blank"))
                            .clicked()
                        {
                            self.view.new_project_name.clear();
                            self.view.start_screen = StartScreen::NameProject;
                        }

                        ui.add_space(12.0);

                        if ui.button("← Volver").clicked() {
                            self.view.start_screen = StartScreen::Home;
                        }
                    }

                    StartScreen::NameProject => {
                        ui.label(
                            egui::RichText::new("Escribe el nombre del proyecto")
                                .size(13.0)
                                .color(MUTED_TEXT),
                        );
                        ui.add_space(8.0);

                        let resp = ui.add(
                            TextEdit::singleline(&mut self.view.new_project_name)
                                .hint_text("Ej. Mi novela")
                                .desired_width(300.0),
                        );
                        resp.request_focus();

                        ui.add_space(10.0);

                        let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let confirm = ui
                            .add_sized([300.0, 32.0], egui::Button::new("Crear"))
                            .clicked()
                            || (resp.lost_focus() && enter_pressed);

                        if confirm && !self.view.new_project_name.trim().is_empty() {
                            let font_backup = self.doc.format.font.clone();
                            self.doc = Document::new();
                            self.doc.format.font = font_backup;
                            self.doc.format.sanitize();
                            let name = self.view.new_project_name.trim().to_owned();
                            self.doc.set_project_name(&name);
                            self.doc.dirty = false;
                            self.reset_project_sections();
                            self.view.workspace_empty = true;
                            self.view.has_pages = false;
                            self.view.start_screen = StartScreen::Editor;
                        }

                        ui.add_space(8.0);

                        if ui.button("← Volver").clicked() {
                            self.view.start_screen = StartScreen::NewTemplate;
                        }
                    }

                    StartScreen::Editor => {}
                }
            });

        if !open {
            if self.view.start_screen == StartScreen::Home {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.view.start_screen = StartScreen::Home;
            }
        }
    }
}

impl eframe::App for NovelEditor {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let [r, g, b, _] = CLEAR_BG.to_srgba_unmultiplied();
        [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if self.view.start_screen != StartScreen::Editor {
            self.show_start_window(ctx);
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                "Editor de Novelas Ligeras".to_owned(),
            ));
            return;
        }

        // Confirmar antes de cerrar con cambios sin guardar.
        if ctx.input(|i| i.viewport().close_requested()) && !self.doc.confirm_discard() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }

        // Salir del modo concentración con Escape antes de que otros widgets consuman la tecla.
        let escape_pressed = ctx.input(|i| i.key_pressed(egui::Key::Escape));

        let mut actions = Actions::default();
        // Los atajos van antes del editor para que este no se quede con las teclas.
        ui::shortcuts::handle(ctx, &mut actions);

        if escape_pressed && self.view.focus_mode {
            self.view.focus_mode = false;
            actions.toggle_focus = false;
        }

        if !self.view.focus_mode {
            ui::menu::show(ctx, &self.doc, &mut self.view, &mut actions);
            ui::workspace::show(ctx, &mut self.doc, &mut self.view, &mut actions);
            ui::status_bar::show(ctx, &self.doc, &mut self.view, self.pages);
            if self.view.show_panel {
                ui::panel::show(ctx, &mut self.doc, &mut self.view, self.pages);
            }
            self.show_tabs_bar(ctx);
        }

        self.apply(ctx, actions);

        if self.view.has_pages {
            self.pages = ui::editor::show(ctx, &mut self.doc, &mut self.view);
            self.save_active_item();
        } else {
            self.pages = 0;
            egui::CentralPanel::default()
                .frame(Frame::new().fill(CLEAR_BG))
                .show(ctx, |ui| {
                    ui.painter().rect_filled(ui.max_rect(), 0.0, CLEAR_BG);
                    ui.centered_and_justified(|ui| {
                        ui.label(
                            egui::RichText::new(
                                "Proyecto en blanco — usa '+' en story, characters o worldbuilding",
                            )
                            .size(14.0)
                            .color(MUTED_TEXT),
                        );
                    });
                });
        }

        if self.view.focus_mode {
            Window::new("salir_concentracion")
                .title_bar(false)
                .resizable(false)
                .collapsible(false)
                .anchor(Align2::RIGHT_TOP, egui::vec2(-16.0, 16.0))
                .frame(
                    Frame::new()
                        .fill(CLEAR_BG)
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(95, 90, 102)))
                        .inner_margin(Margin::symmetric(10, 6)),
                )
                .show(ctx, |ui| {
                    if ui.button("Salir de concentración (Esc)").clicked() {
                        self.view.focus_mode = false;
                    }
                });
        }

        ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.doc.window_title()));
    }
}

impl NovelEditor {
    fn apply(&mut self, ctx: &egui::Context, a: Actions) {
        if a.new_doc {
            self.doc.new_doc();
            self.reset_project_sections();
            self.view.workspace_empty = true;
            self.view.has_pages = false;
        }
        if a.new_chapter {
            self.create_new_chapter();
        }
        if a.new_character_sheet {
            self.create_new_character_sheet();
        }
        if a.new_world_entry {
            self.create_new_world_entry();
        }
        if a.open {
            if let Some((path, data)) = self.doc.open_novel_dialog() {
                self.push_recent(path);
                self.apply_project_data(data);
            }
        }
        if a.save {
            self.save_active_item();
            let mut data = self.build_project_data();
            self.doc.save_novel_project(&mut data);
            if let Some(p) = self.doc.path.clone() {
                self.push_recent(p);
            }
        }
        if a.save_as {
            self.save_active_item();
            let mut data = self.build_project_data();
            self.doc.save_novel_as(&mut data);
            if let Some(p) = self.doc.path.clone() {
                self.push_recent(p);
            }
        }
        if a.export {
            self.save_active_item();
            self.doc.export_clean();
        }
        if a.toggle_focus {
            self.view.focus_mode = !self.view.focus_mode;
        }
        if a.zoom_step != 0 {
            self.view.zoom = (self.view.zoom + 0.1 * a.zoom_step as f32).clamp(0.5, 3.0);
        }
        if let Some(align) = a.align {
            ui::editor::align_paragraphs(ctx, &mut self.doc, align);
        }
        if let Some(insert) = a.insert {
            self.view.workspace_empty = false;
            self.view.has_pages = true;
            ui::editor::insert(ctx, &mut self.doc, insert);
        }
    }
}