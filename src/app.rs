use crate::{
    document::{load_recent_projects, save_recent_projects, Document},
    fonts,
    novel_format::{NovelProjectData, NOVEL_FORMAT_VERSION},
    settings::{
        character_sheet_template, worldbuilding_template, ChapterItem, StartScreen, ViewMode,
        ViewSettings, WorkbenchEntry, WorkbenchSection,
    },
    ui::{self, splash::Splash, workspace::open_and_focus_tab, Actions},
    update::{self, ReleaseNotice},
    NORMAL_SIZE,
};
use eframe::egui;
use std::{path::PathBuf, sync::mpsc::Receiver};

pub struct NovelEditor {
    pub(crate) doc: Document,
    pub(crate) view: ViewSettings,
    pages: usize,
    /// `Some` mientras se muestra la pantalla de carga.
    splash: Option<Splash>,
    last_monitor_size: Option<egui::Vec2>,
    update_rx: Receiver<ReleaseNotice>,
    pending_update: Option<ReleaseNotice>,
}

impl NovelEditor {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let names = fonts::setup_fonts(&cc.egui_ctx);
        // Ctrl +/- controla el zoom de la hoja, no el de toda la interfaz.
        cc.egui_ctx.options_mut(|o| o.zoom_with_keyboard = false);

        let mut doc = Document::new();
        doc.format.font = names.first().cloned();
        doc.format.sanitize();

        let mut view = ViewSettings::new(names);
        view.recent_files = load_recent_projects();
        view.theme.apply(&cc.egui_ctx);

        let update_rx = update::spawn_check(view.check_updates, cc.egui_ctx.clone());
        Self {
            doc,
            view,
            pages: 1,
            splash: Some(Splash::new(&cc.egui_ctx)),
            last_monitor_size: None,
            update_rx,
            pending_update: None,
        }
    }

    fn center_normal_window(&self, ctx: &egui::Context) {
        if let Some(mon) = ctx.input(|i| i.viewport().monitor_size) {
            let x = ((mon.x - NORMAL_SIZE[0]) * 0.5).max(0.0);
            let y = ((mon.y - NORMAL_SIZE[1]) * 0.5).max(0.0);
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
        }
    }


    fn poll_update(&mut self) {
        if let Ok(notice) = self.update_rx.try_recv() {
            if self.view.check_updates
                && !update::is_ignored(&notice.version, self.view.ignored_update.as_deref())
            {
                self.pending_update = Some(notice);
            }
        }
        if !self.view.check_updates {
            self.pending_update = None;
        }
    }

    pub(crate) fn push_recent(&mut self, path: PathBuf) {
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

    pub(crate) fn apply_project_data(&mut self, data: NovelProjectData) {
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
            open_and_focus_tab(
                first_tab.section,
                first_tab.index,
                &mut self.doc,
                &mut self.view,
            );
            self.view.has_pages = true;
        } else {
            self.view.has_pages = false;
            self.doc.text.clear();
            self.doc.format.header.clear();
        }
    }

    pub(crate) fn save_active_item(&mut self) {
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
        self.view
            .worldbuilding
            .push(WorkbenchEntry::new(num, "World", String::new(), template));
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

    pub(crate) fn reset_project_sections(&mut self) {
        self.view.chapters.clear();
        self.view.characters.clear();
        self.view.worldbuilding.clear();
        self.view.open_tabs.clear();
        self.view.active_section = None;
        self.view.active_index = None;
    }
}

impl eframe::App for NovelEditor {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.splash.is_some() {
            // Fondo completamente transparente durante la pantalla de carga.
            [0.0, 0.0, 0.0, 0.0]
        } else {
            let [r, g, b] = self.view.theme.background;
            [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(splash) = &mut self.splash {
            if splash.show(ctx, &self.view.theme) {
                self.splash = None;
                ctx.send_viewport_cmd(egui::ViewportCommand::Decorations(true));
                ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(egui::vec2(
                    NORMAL_SIZE[0],
                    NORMAL_SIZE[1],
                )));
                self.center_normal_window(ctx);
                self.last_monitor_size = ctx.input(|i| i.viewport().monitor_size);
            }
            return;
        }

        let monitor_size = ctx.input(|i| i.viewport().monitor_size);
        if monitor_size.is_some() && monitor_size != self.last_monitor_size {
            self.last_monitor_size = monitor_size;
            self.center_normal_window(ctx);
        }

        self.poll_update();

        if self.view.start_screen != StartScreen::Editor {
            self.show_start_window(ctx);
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(
                "Editor de Novelas Ligeras".to_owned(),
            ));
            ui::overlays::update_banner(ctx, &mut self.view, &mut self.pending_update);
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
            ui::toolbar::show(ctx, &mut self.view);
            if self.view.view_mode == ViewMode::Workspace {
                ui::menu::show(ctx, &self.doc, &mut self.view, &mut actions);
                ui::workspace::show(ctx, &mut self.doc, &mut self.view, &mut actions);
                ui::status_bar::show(ctx, &self.doc, &mut self.view, self.pages);
                if self.view.show_panel {
                    ui::panel::show(ctx, &mut self.doc, &mut self.view, self.pages);
                }
                self.show_tabs_bar(ctx);
            }
        }

        self.apply(ctx, actions);

        if self.view.view_mode == ViewMode::Tower {
            if let Some((section, index)) = ui::tower::show(ctx, &mut self.view) {
                self.save_active_item();
                open_and_focus_tab(section, index, &mut self.doc, &mut self.view);
                self.view.view_mode = ViewMode::Workspace;
            }
        } else if self.view.has_pages {
            self.pages = ui::editor::show(ctx, &mut self.doc, &mut self.view);
            self.save_active_item();
        } else {
            self.pages = 0;
            ui::overlays::empty_project(ctx, &self.view.theme);
        }

        if self.view.focus_mode {
            ui::overlays::exit_focus(ctx, &mut self.view);
        }

        ui::preferences::show(ctx, &mut self.view);
        ui::overlays::update_banner(ctx, &mut self.view, &mut self.pending_update);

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