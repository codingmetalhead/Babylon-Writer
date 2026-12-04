use crate::{
    document::{load_recent_projects, save_recent_projects, Document},
    fonts,
    novel_format::{NovelProjectData, NOVEL_FORMAT_VERSION},
    settings::{
        character_sheet_template, worldbuilding_template, ChapterItem, ChapterKind, OpenTab,
        SplitLayout, StartScreen, ViewMode, ViewSettings, WorkbenchEntry, WorkbenchSection,
    },
    ui::{self, splash::Splash, workspace::open_and_focus_tab, Actions},
    update::{self, ReleaseNotice},
};
#[cfg(not(target_arch = "wasm32"))]
use crate::NORMAL_SIZE;
use eframe::egui;
use std::{path::PathBuf, sync::mpsc::Receiver};

pub struct NovelEditor {
    pub(crate) doc: Document,
    pub(crate) view: ViewSettings,
    pages: usize,
    /// `Some` mientras se muestra la pantalla de carga (solo escritorio).
    splash: Option<Splash>,
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    last_monitor_size: Option<egui::Vec2>,
    update_rx: Receiver<ReleaseNotice>,
    pending_update: Option<ReleaseNotice>,
    #[cfg(target_arch = "wasm32")]
    pub(crate) web_open_rx: Option<Receiver<Result<(String, NovelProjectData), String>>>,
    /// Última vez que se hizo un guardado automático (solo escritorio:
    /// `std::time::Instant` no existe en wasm).
    #[cfg(not(target_arch = "wasm32"))]
    last_autosave: std::time::Instant,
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

        // Los textos de la interfaz (Label) no se seleccionan ni muestran cursor de texto.
        // Va después de `theme.apply` para que el tema no lo sobrescriba.
        // Los TextEdit (hoja, renombrado) siguen siendo editables.
        cc.egui_ctx
            .style_mut(|s| s.interaction.selectable_labels = false);

        // En web no hay pantalla de inicio ni splash: se entra directo al editor.
        #[cfg(target_arch = "wasm32")]
        {
            view.start_screen = StartScreen::Editor;
            view.workspace_empty = true;
            view.has_pages = false;
        }

        let update_rx = update::spawn_check(
            view.check_updates
                && crate::platform::DESKTOP_UPDATES
                && !crate::channel::IS_DEV,
            cc.egui_ctx.clone(),
        );
        Self {
            doc,
            view,
            pages: 1,
            #[cfg(target_arch = "wasm32")]
            splash: None,
            #[cfg(not(target_arch = "wasm32"))]
            splash: Some(Splash::new(&cc.egui_ctx)),
            last_monitor_size: None,
            update_rx,
            pending_update: None,
            #[cfg(target_arch = "wasm32")]
            web_open_rx: None,
            #[cfg(not(target_arch = "wasm32"))]
            last_autosave: std::time::Instant::now(),
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn poll_web_open(&mut self) {
        let Some(rx) = &self.web_open_rx else {
            return;
        };
        match rx.try_recv() {
            Ok(Ok((filename, mut data))) => {
                self.web_open_rx = None;
                let stem = PathBuf::from(&filename)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("Sin título")
                    .to_owned();
                if data.project_name.trim().is_empty() {
                    data.project_name = stem.clone();
                }
                self.doc.project_name = Some(data.project_name.clone());
                self.doc.format = data.format.clone();
                self.doc.format.sanitize();
                self.doc.path = None;
                self.doc.dirty = false;
                self.doc.status = format!("Cargado: {filename}");
                self.view.start_screen = StartScreen::Editor;
                self.apply_project_data(data);
            }
            Ok(Err(err)) => {
                self.web_open_rx = None;
                self.doc.status = format!("Error al cargar: {err}");
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {}
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.web_open_rx = None;
            }
        }
    }

    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    fn center_normal_window(&self, ctx: &egui::Context) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(mon) = ctx.input(|i| i.viewport().monitor_size) {
                let x = ((mon.x - NORMAL_SIZE[0]) * 0.5).max(0.0);
                let y = ((mon.y - NORMAL_SIZE[1]) * 0.5).max(0.0);
                ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(x, y)));
            }
        }

        #[cfg(target_arch = "wasm32")]
        {
            let _ = ctx;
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

    /// Guardado automático: cada pocos segundos y también al cerrar la ventana.
    /// Nunca abre diálogos: escribe en el archivo actual o en la ruta por
    /// defecto de Documentos/Babylon.
    #[cfg(not(target_arch = "wasm32"))]
    fn maybe_autosave(&mut self, closing: bool) {
        if self.view.start_screen != StartScreen::Editor || self.view.workspace_empty {
            return;
        }
        let due = self.last_autosave.elapsed() >= std::time::Duration::from_secs(5);
        if !closing && (!self.doc.dirty || !due) {
            return;
        }
        let had_path = self.doc.path.is_some();
        self.save_active_item();
        let mut data = self.build_project_data();
        if self.doc.autosave_project(&mut data) {
            self.doc.status = if closing {
                "Guardado al cerrar".into()
            } else {
                "Guardado automático".into()
            };
            if !had_path {
                if let Some(path) = self.doc.path.clone() {
                    self.push_recent(path);
                }
            }
        }
        self.last_autosave = std::time::Instant::now();
    }

    fn build_project_data(&self) -> NovelProjectData {
        NovelProjectData {
            version: NOVEL_FORMAT_VERSION,
            project_name: self.doc.title(),
            format: self.doc.format.clone(),
            chapters: self.view.chapters.clone(),
            characters: self.view.characters.clone(),
            worldbuilding: self.view.worldbuilding.clone(),
            drafts: self.view.drafts.clone(),
            outline: self.view.outline.clone(),
            notes: self.view.notes.clone(),
            categories: self.view.categories.clone(),
            sticky_notes: self.view.sticky_notes.clone(),
            resources: self.view.resources.clone(),
            book_author: self.view.book_author.clone(),
            book_synopsis: self.view.book_synopsis.clone(),
            book_tagline: self.view.book_tagline.clone(),
            book_publisher: self.view.book_publisher.clone(),
            book_year: self.view.book_year.clone(),
            book_cover: self.view.book_cover.clone(),
            book_back_cover: self.view.book_back_cover.clone(),
            trash: self.view.trash.clone(),
            open_tabs: self.view.open_tabs.clone(),
            active_section: self.view.active_section,
            active_index: self.view.active_index,
        }
    }

    pub(crate) fn apply_project_data(&mut self, data: NovelProjectData) {
        self.view.chapters = data.chapters;
        self.view.characters = data.characters;
        self.view.worldbuilding = data.worldbuilding;
        self.view.drafts = data.drafts;
        self.view.outline = data.outline;
        self.view.notes = data.notes;
        self.view.categories = data.categories;
        self.view.sticky_notes = data.sticky_notes;
        self.view.resources = data.resources;
        self.view.book_author = data.book_author;
        self.view.book_synopsis = data.book_synopsis;
        self.view.book_tagline = data.book_tagline;
        self.view.book_publisher = data.book_publisher;
        self.view.book_year = data.book_year;
        self.view.book_cover = data.book_cover;
        self.view.book_back_cover = data.book_back_cover;
        self.view.trash = data.trash;
        self.view.selection.clear();
        self.view.selected_resource = if self.view.resources.is_empty() {
            None
        } else {
            Some(0)
        };
        self.view.open_tabs = data.open_tabs;
        self.view.active_section = data.active_section;
        self.view.active_index = data.active_index;
        self.view.clear_undo_history();
        self.view.workspace_empty = self.view.chapters.is_empty()
            && self.view.characters.is_empty()
            && self.view.worldbuilding.is_empty()
            && self.view.drafts.is_empty()
            && self.view.outline.is_empty()
            && self.view.notes.is_empty()
            && self.view.resources.is_empty()
            && self.view.trash.is_empty();

        if let (Some(sec), Some(idx)) = (self.view.active_section, self.view.active_index) {
            if sec != WorkbenchSection::Resources {
                open_and_focus_tab(sec, idx, &mut self.doc, &mut self.view);
                self.view.has_pages = true;
            }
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
                    item.format = Some(self.doc.format.clone());
                    if !self.doc.format.header.is_empty() || !item.title.is_empty() {
                        item.title = self.doc.format.header.clone();
                    }
                }
            }
            WorkbenchSection::Resources => {}
            _ => {
                if let Some(item) = self.view.entry_mut(section, idx) {
                    item.text = self.doc.text.clone();
                    item.format = Some(self.doc.format.clone());
                    if !self.doc.format.header.is_empty() || !item.title.is_empty() {
                        item.title = self.doc.format.header.clone();
                    }
                }
            }
        }
    }

    /// Título visible de una pestaña.
    pub(crate) fn tab_title(&self, tab: OpenTab) -> String {
        let icon = match tab.section {
            WorkbenchSection::Resources => self
                .view
                .resources
                .get(tab.index)
                .map(|r| r.icon())
                .unwrap_or_else(|| WorkbenchSection::Resources.item_icon()),
            section => section.item_icon(),
        };
        match tab.section {
            WorkbenchSection::Story => self
                .view
                .chapters
                .get(tab.index)
                .map(|c| format!("{icon} {}", c.display_name(self.view.language)))
                .unwrap_or_else(|| {
                    format!(
                        "{icon} {} {}",
                        self.view.language.chapter_label(),
                        tab.index + 1
                    )
                }),
            WorkbenchSection::Characters
            | WorkbenchSection::Worldbuilding
            | WorkbenchSection::Drafts
            | WorkbenchSection::Outline
            | WorkbenchSection::Notes => self
                .view
                .entry_ref(tab.section, tab.index)
                .map(|c| format!("{icon} {}", c.display_name(self.view.language)))
                .unwrap_or_else(|| {
                    format!(
                        "{icon} {} {}",
                        self.view.language.section_item_label(tab.section),
                        tab.index + 1
                    )
                }),
            WorkbenchSection::Resources => self
                .view
                .resources
                .get(tab.index)
                .map(|r| format!("{icon} {}", r.display_name()))
                .unwrap_or_else(|| {
                    format!(
                        "{icon} {} {}",
                        self.view.language.resource_label(),
                        tab.index + 1
                    )
                }),
        }
    }

    /// Texto, título y formato guardados en el proyecto para una pestaña.
    fn item_parts(&self, tab: OpenTab) -> Option<(String, String, Option<crate::settings::PageFormat>)> {
        match tab.section {
            WorkbenchSection::Story => self.view.chapters.get(tab.index).map(|i| {
                (i.text.clone(), i.title.clone(), i.format.clone())
            }),
            WorkbenchSection::Characters
            | WorkbenchSection::Worldbuilding
            | WorkbenchSection::Drafts
            | WorkbenchSection::Outline
            | WorkbenchSection::Notes => self.view.entry_ref(tab.section, tab.index).map(|i| {
                (i.text.clone(), i.title.clone(), i.format.clone())
            }),
            WorkbenchSection::Resources => None,
        }
    }

    /// Vuelca al proyecto el texto y el formato editados en un panel no enfocado.
    fn store_item(
        &mut self,
        tab: OpenTab,
        text: String,
        title: String,
        format: crate::settings::PageFormat,
    ) {
        let mut changed = false;
        match tab.section {
            WorkbenchSection::Story => {
                if let Some(item) = self.view.chapters.get_mut(tab.index) {
                    if item.text != text {
                        item.text = text;
                        changed = true;
                    }
                    if item.title != title {
                        item.title = title;
                        changed = true;
                    }
                    if item.format.as_ref() != Some(&format) {
                        item.format = Some(format);
                        changed = true;
                    }
                }
            }
            WorkbenchSection::Characters
            | WorkbenchSection::Worldbuilding
            | WorkbenchSection::Drafts
            | WorkbenchSection::Outline
            | WorkbenchSection::Notes => {
                if let Some(item) = self.view.entry_mut(tab.section, tab.index) {
                    if item.text != text {
                        item.text = text;
                        changed = true;
                    }
                    if item.title != title {
                        item.title = title;
                        changed = true;
                    }
                    if item.format.as_ref() != Some(&format) {
                        item.format = Some(format);
                        changed = true;
                    }
                }
            }
            WorkbenchSection::Resources => {}
        }
        if changed {
            self.doc.dirty = true;
        }
    }

    /// Lleva el foco a un panel y carga su pestaña en el documento activo.
    fn focus_pane(&mut self, pane: usize) {
        if pane == self.view.focused_pane || pane >= 4 {
            return;
        }
        let Some(tab) = self.view.pane_tabs[pane] else {
            return;
        };
        self.save_active_item();
        self.view.focused_pane = pane;
        self.view.zoom = self.view.pane_zoom[pane];
        self.view.fit = self.view.pane_fit[pane];
        open_and_focus_tab(tab.section, tab.index, &mut self.doc, &mut self.view);
    }

    /// Cierra la pestaña de un panel (y la quita de la lista de abiertas).
    fn close_pane_tab(&mut self, pane: usize, tab: OpenTab) {
        self.view.pane_tabs[pane] = None;
        for slot in self.view.pane_tabs.iter_mut() {
            if *slot == Some(tab) {
                *slot = None;
            }
        }
        self.view.open_tabs.retain(|t| *t != tab);

        if self.view.focused_pane == pane {
            self.save_active_item();
            let next = self
                .view
                .pane_tabs
                .iter()
                .enumerate()
                .find_map(|(i, t)| t.map(|t| (i, t)));
            if let Some((idx, t)) = next {
                self.view.focused_pane = idx;
                self.view.zoom = self.view.pane_zoom[idx];
                self.view.fit = self.view.pane_fit[idx];
                open_and_focus_tab(t.section, t.index, &mut self.doc, &mut self.view);
            } else {
                self.view.active_section = None;
                self.view.active_index = None;
                self.view.has_pages = false;
                self.doc.text.clear();
                self.doc.format.header.clear();
            }
        }
    }

    /// Dibuja la zona central: uno o varios paneles con su propia página.
    fn show_editor_panes(&mut self, ctx: &egui::Context) {
        self.view.sync_panes();
        let bg = crate::theme::color(self.view.theme.editor);
        let tr = self.view.language.tr();
        let mut focused_pages = self.pages;
        let mut hovered_pane: Option<usize> = None;

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(bg))
            .show(ctx, |ui| {
                let rect = ui.max_rect();
                let rects = ui::split_rects(self.view.split, rect, 5.0);

                if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                    hovered_pane = rects.iter().position(|r| r.contains(pos));
                }

                // Clic en cualquier punto de un panel: ese panel pasa a tener el foco.
                if ctx.input(|i| i.pointer.any_pressed()) {
                    if let Some(pos) = ctx.input(|i| i.pointer.interact_pos()) {
                        if let Some(pane) = rects.iter().position(|r| r.contains(pos)) {
                            self.focus_pane(pane);
                        }
                    }
                }

                let mut assign: Option<(usize, Option<OpenTab>)> = None;
                let mut swap: Option<(usize, usize)> = None;
                let mut close: Option<(usize, OpenTab)> = None;
                let mut focus_after: Option<usize> = None;

                let dragged_tab =
                    ctx.data(|d| d.get_temp::<OpenTab>(egui::Id::new("dragged_tab")));
                let pointer_pos = ctx.input(|i| i.pointer.interact_pos());
                let released = ctx.input(|i| i.pointer.any_released());

                let mut drop_single: Option<(SplitLayout, usize)> = None;
                let mut drop_pane: Option<usize> = None;
                if dragged_tab.is_some() {
                    if let Some(pos) = pointer_pos.filter(|p| rect.contains(*p)) {
                        if self.view.split == SplitLayout::Single {
                            let dx = (pos.x - rect.center().x).abs() / rect.width().max(1.0);
                            let dy = (pos.y - rect.center().y).abs() / rect.height().max(1.0);
                            let (layout, first) = if dy > dx {
                                (SplitLayout::TwoHorizontal, pos.y < rect.center().y)
                            } else {
                                (SplitLayout::TwoVertical, pos.x < rect.center().x)
                            };
                            drop_single = Some((layout, if first { 0 } else { 1 }));
                        } else if let Some(pane) = rects.iter().position(|r| r.contains(pos)) {
                            drop_pane = Some(pane);
                        }
                    }
                }

                for (pane, pane_rect) in rects.iter().copied().enumerate() {
                    let theme = self.view.theme;
                    let focused = pane == self.view.focused_pane;
                    let accent = crate::theme::color(theme.accent);
                    let header_h = 20.0;
                    let header = egui::Rect::from_min_size(
                        pane_rect.min,
                        egui::vec2(pane_rect.width(), header_h),
                    );
                    let body = egui::Rect::from_min_max(
                        egui::pos2(pane_rect.left(), header.bottom()),
                        pane_rect.max,
                    )
                    .shrink(1.0);

                    let tab = self.view.pane_tabs[pane];
                    let title = tab
                        .map(|t| self.tab_title(t))
                        .unwrap_or_else(|| tr.start_recent_fallback.to_owned());

                    ui.painter()
                        .rect_filled(pane_rect, 5.0, crate::theme::color(theme.editor));
                    ui.painter().rect_filled(
                        header,
                        5.0,
                        if focused {
                            crate::theme::color(theme.active)
                        } else {
                            crate::theme::color(theme.tab_bar)
                        },
                    );

                    let header_resp = ui.interact(
                        header,
                        egui::Id::new(("pane_header", pane)),
                        egui::Sense::click_and_drag(),
                    );
                    if header_resp.clicked() {
                        focus_after = Some(pane);
                    }
                    if header_resp.drag_started() {
                        ui.ctx()
                            .data_mut(|d| d.insert_temp(egui::Id::new("pane_drag"), pane));
                    }
                    let dragging =
                        ui.ctx().data(|d| d.get_temp::<usize>(egui::Id::new("pane_drag")));
                    if header_resp.drag_stopped() {
                        if let Some(src) = dragging {
                            if let Some(pos) = ui.ctx().input(|i| i.pointer.interact_pos()) {
                                if let Some(dst) = rects.iter().position(|r| r.contains(pos)) {
                                    if src != dst {
                                        swap = Some((src, dst));
                                    }
                                }
                            }
                        }
                        ui.ctx()
                            .data_mut(|d| d.remove::<usize>(egui::Id::new("pane_drag")));
                    }
                    if let Some(src) = dragging {
                        if src != pane && header_resp.hovered() {
                            ui.painter().rect_stroke(
                                pane_rect.shrink(1.0),
                                5.0,
                                egui::Stroke::new(2.0_f32, accent),
                                egui::StrokeKind::Inside,
                            );
                        }
                    }

                    ui.painter().text(
                        egui::pos2(header.left() + 8.0, header.center().y),
                        egui::Align2::LEFT_CENTER,
                        &title,
                        egui::FontId::proportional(11.5),
                        if focused {
                            crate::theme::color(theme.text)
                        } else {
                            crate::theme::color(theme.muted)
                        },
                    );

                    if let Some(tab) = tab {
                        let close_rect = egui::Rect::from_center_size(
                            egui::pos2(header.right() - 13.0, header.center().y),
                            egui::vec2(16.0, 16.0),
                        );
                        let close_resp = ui.interact(
                            close_rect,
                            egui::Id::new(("pane_close", pane)),
                            egui::Sense::click(),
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
                                crate::theme::color(theme.text)
                            } else {
                                crate::theme::color(theme.muted)
                            },
                        );
                        if close_resp.clicked() {
                            close = Some((pane, tab));
                        }
                    }

                    let menu_rect = egui::Rect::from_center_size(
                        egui::pos2(header.right() - 32.0, header.center().y),
                        egui::vec2(16.0, 16.0),
                    );
                    ui.scope_builder(egui::UiBuilder::new().max_rect(menu_rect), |ui| {
                        ui.spacing_mut().button_padding = egui::vec2(2.0, 0.0);
                        ui.menu_button("⋮", |ui| {
                            ui.set_min_width(180.0);
                            for t in self.view.open_tabs.clone() {
                                let selected = self.view.pane_tabs[pane] == Some(t);
                                if ui.selectable_label(selected, self.tab_title(t)).clicked() {
                                    assign = Some((pane, Some(t)));
                                    ui.close_menu();
                                }
                            }
                        });
                    });

                    if let Some(tab) = tab {
                        let mut pane_view = self.view.clone();
                        pane_view.active_section = Some(tab.section);
                        pane_view.active_index = Some(tab.index);
                        pane_view.zoom = self.view.pane_zoom[pane];
                        pane_view.fit = self.view.pane_fit[pane];

                        let run_editor =
                            |ui: &mut egui::Ui, doc: &mut Document, pview: &mut ViewSettings| {
                                ui.set_clip_rect(body);
                                ui.set_min_size(body.size());
                                ui.set_max_size(body.size());
                                ui::editor::show_in(ui, doc, pview, pane)
                            };

                        let pages = if focused {
                            // Panel enfocado: se edita la vista real para que las
                            // notas/comentarios y demás cambios persistan (antes
                            // se hacían sobre un clon y se descartaban).
                            self.view.active_section = Some(tab.section);
                            self.view.active_index = Some(tab.index);
                            self.view.zoom = self.view.pane_zoom[pane];
                            self.view.fit = self.view.pane_fit[pane];
                            ui.scope_builder(
                                egui::UiBuilder::new()
                                    .max_rect(body)
                                    .id_salt(("pane_body", pane)),
                                |ui| run_editor(ui, &mut self.doc, &mut self.view),
                            )
                            .inner
                        } else {
                            let (text, title, item_format) =
                                self.item_parts(tab).unwrap_or_default();
                            let mut temp = Document::new();
                            temp.text = text;
                            // El panel no enfocado usa el formato de su propio archivo.
                            temp.format = item_format.unwrap_or_else(|| self.doc.format.clone());
                            temp.format.header = title;
                            temp.path = self.doc.path.clone();
                            temp.project_name = self.doc.project_name.clone();
                            let pages = ui
                                .scope_builder(
                                    egui::UiBuilder::new()
                                        .max_rect(body)
                                        .id_salt(("pane_body", pane)),
                                    |ui| run_editor(ui, &mut temp, &mut pane_view),
                                )
                                .inner;
                            self.store_item(
                                tab,
                                temp.text.clone(),
                                temp.format.header.clone(),
                                temp.format.clone(),
                            );
                            pages
                        };

                        // Preservar zoom y fit por panel sin que un autoajuste global pise el zoom manual.
                        if focused {
                            self.view.pane_zoom[pane] = self.view.zoom;
                            self.view.pane_fit[pane] = self.view.fit;
                            focused_pages = pages;
                        } else {
                            self.view.pane_zoom[pane] = pane_view.zoom;
                            self.view.pane_fit[pane] = pane_view.fit;
                        }
                    } else {
                        ui.painter().text(
                            body.center(),
                            egui::Align2::CENTER_CENTER,
                            tr.empty_project_hint,
                            egui::FontId::proportional(12.0),
                            crate::theme::color(theme.muted),
                        );
                    }

                    if focused {
                        ui.painter().rect_stroke(
                            pane_rect.shrink(1.0),
                            5.0,
                            egui::Stroke::new(2.0_f32, accent),
                            egui::StrokeKind::Inside,
                        );
                    }
                }

                let drop_accent = crate::theme::color(self.view.theme.accent);
                if let Some((layout, dragged_pane)) = drop_single {
                    let preview = ui::split_rects(layout, rect, 5.0)[dragged_pane].shrink(1.0);
                    ui.painter()
                        .rect_filled(preview, 5.0, drop_accent.gamma_multiply(0.16));
                    ui.painter().rect_stroke(
                        preview,
                        5.0,
                        egui::Stroke::new(2.0_f32, drop_accent),
                        egui::StrokeKind::Inside,
                    );
                } else if let Some(pane) = drop_pane {
                    let preview = rects[pane].shrink(1.0);
                    ui.painter()
                        .rect_filled(preview, 5.0, drop_accent.gamma_multiply(0.12));
                    ui.painter().rect_stroke(
                        preview,
                        5.0,
                        egui::Stroke::new(2.0_f32, drop_accent),
                        egui::StrokeKind::Inside,
                    );
                }

                if released {
                    if let Some(tab) = dragged_tab {
                        self.save_active_item();
                        if let Some((layout, dragged_pane)) = drop_single {
                            let active = match (self.view.active_section, self.view.active_index) {
                                (Some(section), Some(index)) => Some(OpenTab { section, index }),
                                _ => None,
                            };
                            let other = if active != Some(tab) {
                                active
                            } else {
                                self.view.open_tabs.iter().copied().find(|t| *t != tab)
                            };
                            if let Some(other) = other {
                                self.view.split = layout;
                                self.view.pane_tabs = [None; 4];
                                self.view.pane_tabs[1 - dragged_pane] = Some(other);
                                self.view.pane_tabs[dragged_pane] = Some(tab);
                                self.view.focused_pane = dragged_pane;
                                self.view.zoom = self.view.pane_zoom[dragged_pane];
                                self.view.fit = self.view.pane_fit[dragged_pane];
                                open_and_focus_tab(
                                    tab.section,
                                    tab.index,
                                    &mut self.doc,
                                    &mut self.view,
                                );
                            }
                        } else if let Some(pane) = drop_pane {
                            let src = (0..4).find(|&p| self.view.pane_tabs[p] == Some(tab));
                            match src {
                                Some(src) if src == pane => {}
                                Some(src) => {
                                    self.view.pane_tabs.swap(src, pane);
                                    self.view.focused_pane = pane;
                                    self.view.zoom = self.view.pane_zoom[pane];
                                    self.view.fit = self.view.pane_fit[pane];
                                    if let Some(t) = self.view.pane_tabs[pane] {
                                        open_and_focus_tab(
                                            t.section,
                                            t.index,
                                            &mut self.doc,
                                            &mut self.view,
                                        );
                                    }
                                }
                                None => {
                                    self.view.set_pane_tab(pane, Some(tab));
                                    self.view.focused_pane = pane;
                                    self.view.zoom = self.view.pane_zoom[pane];
                                    self.view.fit = self.view.pane_fit[pane];
                                    open_and_focus_tab(
                                        tab.section,
                                        tab.index,
                                        &mut self.doc,
                                        &mut self.view,
                                    );
                                }
                            }
                        }
                        ui.ctx()
                            .data_mut(|d| d.remove::<OpenTab>(egui::Id::new("dragged_tab")));
                    }
                }

                if let Some((pane, tab)) = assign {
                    if let Some(t) = tab {
                        let active = match (self.view.active_section, self.view.active_index) {
                            (Some(section), Some(index)) => Some(OpenTab { section, index }),
                            _ => None,
                        };
                        self.view.set_pane_tab(pane, Some(t));
                        if active == Some(t) && pane != self.view.focused_pane {
                            self.focus_pane(pane);
                        } else if pane == self.view.focused_pane {
                            self.save_active_item();
                            open_and_focus_tab(t.section, t.index, &mut self.doc, &mut self.view);
                        }
                    } else {
                        self.view.set_pane_tab(pane, None);
                    }
                }
                if let Some((a, b)) = swap {
                    self.view.swap_pane_tabs(a, b);
                    let focused = self.view.focused_pane;
                    if a == focused || b == focused {
                        if let Some(t) = self.view.pane_tabs[focused] {
                            self.save_active_item();
                            open_and_focus_tab(t.section, t.index, &mut self.doc, &mut self.view);
                        }
                    }
                }
                if let Some((pane, tab)) = close {
                    self.close_pane_tab(pane, tab);
                }
                if let Some(pane) = focus_after {
                    self.focus_pane(pane);
                }
            });

        ctx.data_mut(|d| d.insert_temp(egui::Id::new("hovered_pane"), hovered_pane));
        self.pages = focused_pages;
    }

    /// Crea un ítem en Historia. El primero que se crea es un Prólogo; el resto
    /// son capítulos (el tipo se puede cambiar después con clic derecho).
    fn create_new_chapter(&mut self) {
        self.save_active_item();

        let kind = if self.view.chapters.is_empty() {
            ChapterKind::Prologue
        } else {
            ChapterKind::Chapter
        };
        let num = self
            .view
            .chapters
            .iter()
            .filter(|c| c.kind == ChapterKind::Chapter)
            .count()
            + 1;
        self.view.chapters.push(ChapterItem::new_with_kind(
            num,
            kind,
            String::new(),
            String::new(),
        ));
        self.view.renumber_all();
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
        let template = character_sheet_template(num, self.view.language);
        self.view.characters.push(WorkbenchEntry::new(
            num,
            self.view.language.character_label(),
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
        let template = worldbuilding_template(num, self.view.language);
        self.view
            .worldbuilding
            .push(WorkbenchEntry::new(
                num,
                self.view.language.entry_label(),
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

    /// Crea una entrada vacía en una categoría de texto y la abre.
    fn create_new_entry(&mut self, section: WorkbenchSection) {
        if !section.is_entry() {
            return;
        }
        self.save_active_item();

        let label = self.view.language.section_item_label(section);
        let num = self.view.section_len(section) + 1;
        let entry = WorkbenchEntry::new(num, label, String::new(), String::new());
        match section {
            WorkbenchSection::Characters => self.view.characters.push(entry),
            WorkbenchSection::Worldbuilding => self.view.worldbuilding.push(entry),
            WorkbenchSection::Drafts => self.view.drafts.push(entry),
            WorkbenchSection::Outline => self.view.outline.push(entry),
            WorkbenchSection::Notes => self.view.notes.push(entry),
            WorkbenchSection::Story | WorkbenchSection::Resources => return,
        }
        let new_idx = self.view.section_len(section) - 1;
        if !self.view.categories.contains(&section) {
            self.view.categories.push(section);
        }

        self.view.workspace_empty = false;
        self.doc.dirty = true;
        open_and_focus_tab(section, new_idx, &mut self.doc, &mut self.view);
    }

    pub(crate) fn reset_project_sections(&mut self) {
        self.view.chapters.clear();
        self.view.characters.clear();
        self.view.worldbuilding.clear();
        self.view.drafts.clear();
        self.view.outline.clear();
        self.view.notes.clear();
        self.view.categories = crate::settings::default_categories();
        self.view.sticky_notes.clear();
        self.view.resources.clear();
        self.view.selected_resource = None;
        self.view.trash.clear();
        self.view.selection.clear();
        self.view.open_tabs.clear();
        self.view.active_section = None;
        self.view.active_index = None;
        self.view.clear_undo_history();
    }
}

impl eframe::App for NovelEditor {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        if self.splash.is_some() {
            [0.0, 0.0, 0.0, 0.0]
        } else {
            let [r, g, b] = self.view.theme.background;
            [r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0, 1.0]
        }
    }

    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(target_arch = "wasm32")]
        self.poll_web_open();

        // Splash: solo escritorio.
        #[cfg(not(target_arch = "wasm32"))]
        {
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
        }

        // Re-centrado al cambiar de monitor: solo escritorio.
        #[cfg(not(target_arch = "wasm32"))]
        {
            let monitor_size = ctx.input(|i| i.viewport().monitor_size);
            if monitor_size.is_some() && monitor_size != self.last_monitor_size {
                self.last_monitor_size = monitor_size;
                self.center_normal_window(ctx);
            }
        }

        // Autoguardado periódico y al cerrar la ventana (solo escritorio).
        #[cfg(not(target_arch = "wasm32"))]
        {
            let closing = ctx.input(|i| i.viewport().close_requested());
            self.maybe_autosave(closing);
            if self.doc.dirty {
                ctx.request_repaint_after(std::time::Duration::from_secs(5));
            }
        }

        self.poll_update();
        let app_title = self.view.language.tr().app_title;

        // Pantalla de inicio: solo escritorio (en web se entra directo al editor).
        #[cfg(not(target_arch = "wasm32"))]
        {
            if self.view.start_screen != StartScreen::Editor {
                self.show_start_window(ctx);
                ctx.send_viewport_cmd(egui::ViewportCommand::Title(app_title.to_owned()));
                ui::overlays::update_banner(ctx, &mut self.view, &mut self.pending_update);
                return;
            }
        }

        if ctx.input(|i| i.viewport().close_requested()) && !self.doc.confirm_discard() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }

        let escape_pressed = ctx.input(|i| i.key_pressed(egui::Key::Escape));

        let mut actions = Actions::default();
        ui::shortcuts::handle(ctx, &mut actions);

        if escape_pressed && self.view.focus_mode {
            self.view.focus_mode = false;
            actions.toggle_focus = false;
        }
        if escape_pressed && self.view.view_mode.is_reader() {
            self.view.view_mode = ViewMode::Workspace;
        }

        if !self.view.focus_mode {
            ui::toolbar::show(ctx, &mut self.view);
            match self.view.view_mode {
                ViewMode::Workspace => {
                    ui::menu::show(ctx, &self.doc, &mut self.view, &mut actions);
                    ui::workspace::show(ctx, &mut self.doc, &mut self.view, &mut actions);
                    ui::status_bar::show(ctx, &mut self.doc, &mut self.view, self.pages);
                    if self.view.show_panel {
                        ui::panel::show(ctx, &mut self.doc, &mut self.view, self.pages);
                    }
                    ui::notes::show_panel(ctx, &mut self.view);
                    self.show_tabs_bar(ctx);
                }
                ViewMode::Board => {}
                ViewMode::Preview => ui::publication::show(ctx, &mut self.doc, &mut self.view),
                ViewMode::Pages => ui::pages::show(ctx, &mut self.doc, &mut self.view),
            }
        }

        self.apply(ctx, actions);

        if self.view.view_mode == ViewMode::Board {
            let format = self.view.effective_format(&self.doc.format);
            if let Some((section, index)) = ui::board::show(ctx, &mut self.view, &format) {
                self.save_active_item();
                open_and_focus_tab(section, index, &mut self.doc, &mut self.view);
                self.view.view_mode = ViewMode::Workspace;
            }
        } else if self.view.view_mode.is_reader() {
            // La lectura / vista previa ya se dibujó arriba, sin paneles de edición.
        } else if self.view.has_pages {
            self.show_editor_panes(ctx);
            self.save_active_item();
        } else {
            self.pages = 0;
            ui::overlays::empty_project(ctx, &self.view.theme, &self.view);
        }

        if self.view.focus_mode {
            ui::overlays::exit_focus(ctx, &mut self.view);
        }

        ui::preferences::show(ctx, &mut self.view);
        ui::overlays::update_banner(ctx, &mut self.view, &mut self.pending_update);

        let doc_title = self.doc.title();
        let window_title = if doc_title.trim().is_empty() {
            app_title.to_owned()
        } else {
            format!("{app_title} — {doc_title}")
        };
        ctx.send_viewport_cmd(egui::ViewportCommand::Title(window_title));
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
        if let Some(section) = a.new_entry {
            self.create_new_entry(section);
        }
        if a.open {
            #[cfg(target_arch = "wasm32")]
            {
                if self.doc.confirm_discard() {
                    match crate::document::open_novel_web_dialog(ctx, &self.doc.format) {
                        Ok(rx) => {
                            self.web_open_rx = Some(rx);
                            self.doc.status = "Seleccioná un archivo .novel...".into();
                        }
                        Err(e) => {
                            self.doc.status = format!("No se pudo abrir el selector: {e}");
                        }
                    }
                }
            }

            #[cfg(not(target_arch = "wasm32"))]
            {
                if let Some((path, data)) = self.doc.open_novel_dialog() {
                    self.push_recent(path);
                    self.apply_project_data(data);
                }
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
        if a.toggle_pages {
            self.view.view_mode = if self.view.view_mode == ViewMode::Pages {
                ViewMode::Workspace
            } else {
                ViewMode::Pages
            };
        }
        if a.undo {
            self.save_active_item();
            if self
                .view
                .undo_workbench(&mut self.doc.text, &mut self.doc.format.header)
            {
                self.doc.status.clear();
                self.doc.dirty = true;
            }
        }
        if a.redo {
            self.save_active_item();
            if self
                .view
                .redo_workbench(&mut self.doc.text, &mut self.doc.format.header)
            {
                self.doc.status.clear();
                self.doc.dirty = true;
            }
        }
        if a.zoom_step != 0 {
            let hovered = ctx
                .data(|d| d.get_temp::<Option<usize>>(egui::Id::new("hovered_pane")))
                .flatten();
            let target_pane = hovered.unwrap_or(self.view.focused_pane);
            let current_zoom = self.view.pane_zoom[target_pane];
            self.view
                .set_pane_zoom(target_pane, current_zoom + 0.1 * a.zoom_step as f32);
        }
        if let Some(align) = a.align {
            ui::editor::align_paragraphs(ctx, &mut self.doc, align, self.view.focused_pane);
        }
        if let Some(insert) = a.insert {
            self.view.workspace_empty = false;
            self.view.has_pages = true;
            ui::editor::insert(ctx, &mut self.doc, insert, self.view.focused_pane);
        }
    }
}