//! Pantalla de inicio: proyectos recientes, plantillas y creación de proyecto.

use crate::{
    app::NovelEditor,
    document::Document,
    i18n::Translations,
    novel_format::is_novel_path,
    settings::{
        character_sheet_template, default_categories, worldbuilding_template, ChapterItem,
        ChapterKind, OpenTab, StartScreen, WorkbenchEntry, WorkbenchSection,
    },
    theme::color,
};
use eframe::egui::{self, Align2, Frame, Margin, Stroke, TextEdit, Vec2, Window};
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Eq)]
enum ProjectTemplate {
    Blank,
    LightNovel,
    Worldbuilding,
}

impl ProjectTemplate {
    const ALL: [ProjectTemplate; 3] = [Self::Blank, Self::LightNovel, Self::Worldbuilding];

    fn title(self, tr: &Translations) -> &'static str {
        match self {
            Self::Blank => tr.tpl_blank_title,
            Self::LightNovel => tr.tpl_ln_title,
            Self::Worldbuilding => tr.tpl_wb_title,
        }
    }

    fn tag(self, tr: &Translations) -> &'static str {
        match self {
            Self::Blank => tr.tpl_blank_tag,
            Self::LightNovel => tr.tpl_ln_tag,
            Self::Worldbuilding => tr.tpl_wb_tag,
        }
    }

    fn summary(self, tr: &Translations) -> &'static str {
        match self {
            Self::Blank => tr.tpl_blank_summary,
            Self::LightNovel => tr.tpl_ln_summary,
            Self::Worldbuilding => tr.tpl_wb_summary,
        }
    }

    fn structure_hint(self, tr: &Translations) -> &'static str {
        match self {
            Self::Blank => tr.tpl_blank_hint,
            Self::LightNovel => tr.tpl_ln_hint,
            Self::Worldbuilding => tr.tpl_wb_hint,
        }
    }
}

fn short_path_label(path: &PathBuf) -> String {
    let parent = path
        .parent()
        .and_then(|p| p.file_name())
        .and_then(|n| n.to_str())
        .filter(|s| !s.is_empty());
    match parent {
        Some(dir) => format!("{dir}/"),
        None => String::new(),
    }
}

impl NovelEditor {
    fn open_recent_entry(&mut self, path: PathBuf) {
        if is_novel_path(&path) {
            // `load_novel_project` fija la ruta y el nombre del proyecto, así
            // "Guardar" escribe en este mismo archivo y no en otro.
            #[cfg(not(target_arch = "wasm32"))]
            match self.doc.load_novel_project(path.clone()) {
                Ok(data) => {
                    self.push_recent(path);
                    self.apply_project_data(data);
                    self.view.start_screen = StartScreen::Editor;
                }
                Err(e) => {
                    self.doc.status = format!("No se pudo abrir .novel: {e}");
                }
            }
            #[cfg(target_arch = "wasm32")]
            let _ = path;
        } else {
            self.push_recent(path.clone());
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

    fn create_project_from_template(&mut self, template: ProjectTemplate, raw_name: &str) {
        let name = raw_name.trim().to_owned();
        if name.is_empty() {
            return;
        }

        let lang = self.view.language;
        let tr = lang.tr();
        let font_backup = self.doc.format.font.clone();
        self.doc = Document::new();
        self.doc.format.font = font_backup;
        self.doc.format.sanitize();
        self.doc.set_project_name(&name);
        self.doc.dirty = false;
        self.reset_project_sections();

        match template {
            ProjectTemplate::Blank => {
                // Plantilla en blanco: workbench totalmente vacío (solo la papelera).
                self.view.categories.clear();
                self.view.workspace_empty = true;
                self.view.has_pages = false;
            }
            ProjectTemplate::LightNovel => {
                self.view.categories = default_categories();
                self.view.chapters.push(ChapterItem::new_with_kind(
                    0,
                    ChapterKind::Prologue,
                    ChapterKind::Prologue.label(lang).to_owned(),
                    String::new(),
                ));
                self.view.characters.push(WorkbenchEntry::new(
                    1,
                    lang.character_label(),
                    tr.default_protagonist.to_owned(),
                    character_sheet_template(1, lang),
                ));
                self.view.worldbuilding.push(WorkbenchEntry::new(
                    1,
                    lang.entry_label(),
                    tr.default_setting.to_owned(),
                    worldbuilding_template(1, lang),
                ));
                self.view.workspace_empty = false;
                self.view.has_pages = true;
                self.view.open_tabs.push(OpenTab {
                    section: WorkbenchSection::Story,
                    index: 0,
                });
                self.view.active_section = Some(WorkbenchSection::Story);
                self.view.active_index = Some(0);
                self.doc.format.header = ChapterKind::Prologue.label(lang).to_owned();
                self.doc.text.clear();
            }
            ProjectTemplate::Worldbuilding => {
                self.view.categories = default_categories();
                self.view.characters.push(WorkbenchEntry::new(
                    1,
                    lang.character_label(),
                    tr.default_key_char.to_owned(),
                    character_sheet_template(1, lang),
                ));
                self.view.worldbuilding.push(WorkbenchEntry::new(
                    1,
                    lang.entry_label(),
                    tr.default_region.to_owned(),
                    worldbuilding_template(1, lang),
                ));
                self.view.workspace_empty = false;
                self.view.has_pages = true;
                self.view.open_tabs.push(OpenTab {
                    section: WorkbenchSection::Worldbuilding,
                    index: 0,
                });
                self.view.active_section = Some(WorkbenchSection::Worldbuilding);
                self.view.active_index = Some(0);
                let first_world = &self.view.worldbuilding[0];
                self.doc.format.header = first_world.title.clone();
                self.doc.text = first_world.text.clone();
            }
        }

        self.view.start_screen = StartScreen::Editor;
    }

    pub(crate) fn show_start_window(&mut self, ctx: &egui::Context) {
        let tr = self.view.language.tr();
        let theme = self.view.theme;
        let bg = color(theme.background);
        let card = color(theme.card);
        let panel = color(theme.panel);
        let border = color(theme.border);
        let text = color(theme.text);
        let muted = color(theme.muted);
        let accent = color(theme.accent);
        let active = color(theme.active);

        egui::CentralPanel::default()
            .frame(Frame::new().fill(bg))
            .show(ctx, |ui| {
                ui.painter().rect_filled(ui.max_rect(), 0.0, bg);
            });

        let selected_template_id = egui::Id::new("start_selected_template");
        let mut selected_template = ctx
            .data(|d| d.get_temp::<ProjectTemplate>(selected_template_id))
            .unwrap_or(ProjectTemplate::LightNovel);

        let (window_title, default_w) = match self.view.start_screen {
            StartScreen::Home => (tr.start_win_home, 680.0_f32),
            StartScreen::NewTemplate => (tr.start_win_template, 580.0_f32),
            StartScreen::NameProject => (tr.start_win_name, 420.0_f32),
            StartScreen::Editor => return,
        };

        let mut open = true;
        Window::new(window_title)
            .id(egui::Id::new("start_screen_window"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .anchor(Align2::CENTER_CENTER, Vec2::ZERO)
            .default_width(default_w)
            .frame(
                Frame::new()
                    .fill(card)
                    .stroke(Stroke::new(1.0_f32, border))
                    .corner_radius(10.0)
                    .inner_margin(Margin::symmetric(20, 16)),
            )
            .show(ctx, |ui| {
                ui.set_width(default_w - 40.0);

                match self.view.start_screen {
                    StartScreen::Home => {
                        ui.label(
                            egui::RichText::new(format!(
                                "{}{}",
                                tr.start_kicker,
                                crate::channel::BADGE
                            ))
                                .size(10.5)
                                .strong()
                                .color(accent),
                        );
                        ui.label(
                            egui::RichText::new(tr.start_heading)
                                .size(19.0)
                                .strong()
                                .color(text),
                        );

                        ui.add_space(12.0);
                        ui.separator();
                        ui.add_space(10.0);

                        let inner_w = ui.available_width();
                        let col_gap = 12.0;
                        let left_w = ((inner_w - col_gap) * 0.54).max(200.0);
                        let right_w = (inner_w - col_gap - left_w).max(180.0);

                        ui.horizontal_top(|ui| {
                            // Columna izquierda: Proyectos recientes
                            ui.vertical(|ui| {
                                Frame::new()
                                    .fill(panel)
                                    .stroke(Stroke::new(1.0_f32, border))
                                    .corner_radius(8.0)
                                    .inner_margin(Margin::symmetric(12, 10))
                                    .show(ui, |ui| {
                                        ui.set_width(left_w - 24.0);
                                        ui.set_min_height(270.0);

                                        ui.horizontal(|ui| {
                                            ui.label(
                                                egui::RichText::new(tr.start_recents_title)
                                                    .size(11.0)
                                                    .strong()
                                                    .color(muted),
                                            );
                                            ui.with_layout(
                                                egui::Layout::right_to_left(egui::Align::Center),
                                                |ui| {
                                                    if ui
                                                        .add(
                                                            egui::Button::new(
                                                                egui::RichText::new(
                                                                    tr.start_open_file,
                                                                )
                                                                .size(11.5),
                                                            )
                                                            .corner_radius(5.0),
                                                        )
                                                        .clicked()
                                                    {
                                                        #[cfg(target_arch = "wasm32")]
                                                        {
                                                            if self.doc.confirm_discard() {
                                                                match crate::document::open_novel_web_dialog(
                                                                    ctx,
                                                                    &self.doc.format,
                                                                ) {
                                                                    Ok(rx) => {
                                                                        self.web_open_rx = Some(rx);
                                                                        self.doc.status =
                                                                            "Seleccioná un archivo .novel..."
                                                                                .into();
                                                                    }
                                                                    Err(e) => {
                                                                        self.doc.status = format!(
                                                                            "No se pudo abrir el selector: {e}"
                                                                        );
                                                                    }
                                                                }
                                                            }
                                                        }

                                                        #[cfg(not(target_arch = "wasm32"))]
                                                        {
                                                            if let Some((path, data)) =
                                                                self.doc.open_novel_dialog()
                                                            {
                                                                self.push_recent(path);
                                                                self.apply_project_data(data);
                                                                self.view.start_screen =
                                                                    StartScreen::Editor;
                                                            }
                                                        }
                                                    }
                                                },
                                            );
                                        });

                                        ui.add_space(6.0);
                                        ui.separator();
                                        ui.add_space(6.0);

                                        if self.view.recent_files.is_empty() {
                                            ui.add_space(32.0);
                                            ui.label(
                                                egui::RichText::new(tr.start_no_recents)
                                                    .size(12.5)
                                                    .color(muted),
                                            );
                                            ui.add_space(4.0);
                                            ui.label(
                                                egui::RichText::new(tr.start_no_recents_hint)
                                                    .size(11.5)
                                                    .color(muted),
                                            );
                                        } else {
                                            let mut remove_recent: Option<PathBuf> = None;
                                            egui::ScrollArea::vertical()
                                                .max_height(210.0)
                                                .show(ui, |ui| {
                                                    let recents = self.view.recent_files.clone();
                                                    for path in recents {
                                                        let name = path
                                                            .file_stem()
                                                            .and_then(|s| s.to_str())
                                                            .unwrap_or(tr.start_recent_fallback)
                                                            .to_owned();
                                                        let folder = short_path_label(&path);
                                                        let row_w = ui.available_width();
                                                        let (row_rect, resp) = ui.allocate_exact_size(
                                                            Vec2::new(row_w, 38.0),
                                                            egui::Sense::click(),
                                                        );
                                                        if resp.hovered() {
                                                            ui.painter().rect_filled(
                                                                row_rect,
                                                                6.0,
                                                                active,
                                                            );
                                                            ui.ctx().set_cursor_icon(
                                                                egui::CursorIcon::PointingHand,
                                                            );
                                                        }
                                                        let clip_p = ui.painter().with_clip_rect(
                                                            egui::Rect::from_min_max(
                                                                row_rect.min + Vec2::new(8.0, 2.0),
                                                                egui::pos2(
                                                                    row_rect.right() - 30.0,
                                                                    row_rect.bottom() - 2.0,
                                                                ),
                                                            ),
                                                        );
                                                        clip_p.text(
                                                            egui::pos2(
                                                                row_rect.left() + 10.0,
                                                                row_rect.top() + 7.0,
                                                            ),
                                                            Align2::LEFT_TOP,
                                                            format!(
                                                                "{} {name}",
                                                                egui_remixicon::icons::BOOK_LINE
                                                            ),
                                                            egui::FontId::proportional(13.0),
                                                            text,
                                                        );
                                                        if !folder.is_empty() {
                                                            clip_p.text(
                                                                egui::pos2(
                                                                    row_rect.left() + 26.0,
                                                                    row_rect.bottom() - 6.0,
                                                                ),
                                                                Align2::LEFT_BOTTOM,
                                                                folder,
                                                                egui::FontId::proportional(10.5),
                                                                muted,
                                                            );
                                                        }

                                                        // Quitar de la lista (no borra el archivo del disco).
                                                        let remove_rect =
                                                            egui::Rect::from_center_size(
                                                                egui::pos2(
                                                                    row_rect.right() - 14.0,
                                                                    row_rect.center().y,
                                                                ),
                                                                Vec2::splat(20.0),
                                                            );
                                                        let remove_resp = ui.interact(
                                                            remove_rect,
                                                            egui::Id::new((
                                                                "recent_remove",
                                                                &path,
                                                            )),
                                                            egui::Sense::click(),
                                                        );
                                                        let remove_color = if remove_resp.hovered()
                                                        {
                                                            ui.ctx().set_cursor_icon(
                                                                egui::CursorIcon::PointingHand,
                                                            );
                                                            accent
                                                        } else {
                                                            muted
                                                        };
                                                        ui.painter().text(
                                                            remove_rect.center(),
                                                            Align2::CENTER_CENTER,
                                                            "×",
                                                            egui::FontId::proportional(14.0),
                                                            remove_color,
                                                        );
                                                        let remove_tip = match self.view.language
                                                        {
                                                            crate::i18n::Language::Spanish => {
                                                                "Quitar de la lista"
                                                            }
                                                            crate::i18n::Language::English => {
                                                                "Remove from list"
                                                            }
                                                            crate::i18n::Language::Portuguese => {
                                                                "Remover da lista"
                                                            }
                                                        };
                                                        let _ = remove_resp
                                                            .clone()
                                                            .on_hover_text(remove_tip);

                                                        if remove_resp.clicked() {
                                                            remove_recent = Some(path.clone());
                                                        } else if resp.clicked() {
                                                            self.open_recent_entry(path);
                                                        }
                                                    }
                                                });
                                            if let Some(path) = remove_recent {
                                                self.view.recent_files.retain(|p| p != &path);
                                                crate::document::save_recent_projects(
                                                    &self.view.recent_files,
                                                );
                                            }
                                        }
                                    });
                            });

                            ui.add_space(col_gap);

                            // Columna derecha: Nuevo proyecto / Plantillas
                            ui.vertical(|ui| {
                                Frame::new()
                                    .fill(panel)
                                    .stroke(Stroke::new(1.0_f32, border))
                                    .corner_radius(8.0)
                                    .inner_margin(Margin::symmetric(12, 10))
                                    .show(ui, |ui| {
                                        ui.set_width(right_w - 24.0);
                                        ui.set_min_height(270.0);

                                        ui.label(
                                            egui::RichText::new(tr.start_new_project_title)
                                                .size(11.0)
                                                .strong()
                                                .color(muted),
                                        );
                                        ui.add_space(6.0);
                                        ui.label(
                                            egui::RichText::new(tr.start_new_project_desc)
                                                .size(12.0)
                                                .color(text),
                                        );

                                        ui.add_space(12.0);

                                        let btn_w = ui.available_width();
                                        let primary_btn = egui::Button::new(
                                            egui::RichText::new(tr.start_from_template)
                                                .size(13.0)
                                                .strong()
                                                .color(Color32OrWhite::contrast_on(accent)),
                                        )
                                        .fill(accent)
                                        .corner_radius(6.0);

                                        if ui
                                            .add_sized([btn_w, 34.0], primary_btn)
                                            .clicked()
                                        {
                                            self.view.start_screen = StartScreen::NewTemplate;
                                        }

                                        ui.add_space(8.0);

                                        if ui
                                            .add_sized(
                                                [btn_w, 30.0],
                                                egui::Button::new(tr.start_quick_blank)
                                                    .corner_radius(6.0),
                                            )
                                            .clicked()
                                        {
                                            selected_template = ProjectTemplate::Blank;
                                            self.view.new_project_name.clear();
                                            self.view.start_screen = StartScreen::NameProject;
                                        }

                                        ui.add_space(12.0);
                                        ui.separator();
                                        ui.add_space(8.0);

                                        ui.label(
                                            egui::RichText::new(tr.start_templates_avail)
                                                .size(10.5)
                                                .strong()
                                                .color(muted),
                                        );
                                        ui.add_space(4.0);
                                        for tpl in ProjectTemplate::ALL {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "• {} ({})",
                                                    tpl.title(&tr),
                                                    tpl.tag(&tr)
                                                ))
                                                .size(11.5)
                                                .color(muted),
                                            );
                                        }
                                    });
                            });
                        });
                    }

                    StartScreen::NewTemplate => {
                        ui.label(
                            egui::RichText::new(tr.start_select_tpl_hint)
                                .size(12.5)
                                .color(muted),
                        );
                        ui.add_space(10.0);

                        for tpl in ProjectTemplate::ALL {
                            let is_sel = selected_template == tpl;
                            let card_bg = if is_sel { active } else { panel };
                            let card_stroke = if is_sel {
                                Stroke::new(1.5_f32, accent)
                            } else {
                                Stroke::new(1.0_f32, border)
                            };

                            let resp = Frame::new()
                                .fill(card_bg)
                                .stroke(card_stroke)
                                .corner_radius(8.0)
                                .inner_margin(Margin::symmetric(12, 9))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            egui::RichText::new(tpl.title(&tr))
                                                .size(13.5)
                                                .strong()
                                                .color(text),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    egui::RichText::new(tpl.tag(&tr))
                                                        .size(10.0)
                                                        .strong()
                                                        .color(accent),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(3.0);
                                    ui.label(
                                        egui::RichText::new(tpl.summary(&tr))
                                            .size(11.5)
                                            .color(text),
                                    );
                                    ui.add_space(2.0);
                                    ui.label(
                                        egui::RichText::new(tpl.structure_hint(&tr))
                                            .size(10.5)
                                            .color(muted),
                                    );
                                })
                                .response
                                .interact(egui::Sense::click());

                            if resp.hovered() {
                                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                            }
                            if resp.clicked() {
                                selected_template = tpl;
                            }
                            if resp.double_clicked() {
                                selected_template = tpl;
                                self.view.new_project_name.clear();
                                self.view.start_screen = StartScreen::NameProject;
                            }
                            ui.add_space(6.0);
                        }

                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            if ui.button(tr.start_back).clicked() {
                                self.view.start_screen = StartScreen::Home;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let next_btn = egui::Button::new(
                                        egui::RichText::new(tr.start_continue)
                                            .size(12.5)
                                            .strong()
                                            .color(Color32OrWhite::contrast_on(accent)),
                                    )
                                    .fill(accent)
                                    .corner_radius(6.0);
                                    if ui.add_sized([120.0, 32.0], next_btn).clicked() {
                                        self.view.new_project_name.clear();
                                        self.view.start_screen = StartScreen::NameProject;
                                    }
                                },
                            );
                        });
                    }

                    StartScreen::NameProject => {
                        ui.label(
                            egui::RichText::new(format!(
                                "{}: {} ({})",
                                tr.start_tpl_prefix,
                                selected_template.title(&tr),
                                selected_template.tag(&tr)
                            ))
                            .size(11.5)
                            .strong()
                            .color(accent),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(tr.start_project_name_lbl)
                                .size(13.0)
                                .color(text),
                        );
                        ui.add_space(8.0);

                        let resp = ui.add(
                            TextEdit::singleline(&mut self.view.new_project_name)
                                .hint_text(tr.start_project_name_hint)
                                .desired_width(ui.available_width()),
                        );
                        resp.request_focus();

                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(selected_template.structure_hint(&tr))
                                .size(11.0)
                                .color(muted),
                        );

                        ui.add_space(14.0);

                        let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let can_create = !self.view.new_project_name.trim().is_empty();

                        ui.horizontal(|ui| {
                            if ui.button(tr.start_back).clicked() {
                                self.view.start_screen = StartScreen::NewTemplate;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let create_btn = egui::Button::new(
                                        egui::RichText::new(tr.start_create_project)
                                            .size(12.5)
                                            .strong()
                                            .color(Color32OrWhite::contrast_on(accent)),
                                    )
                                    .fill(accent)
                                    .corner_radius(6.0);

                                    let clicked = ui
                                        .add_enabled(can_create, create_btn)
                                        .clicked()
                                        || (resp.lost_focus() && enter_pressed && can_create);

                                    if clicked {
                                        let name = self.view.new_project_name.clone();
                                        self.create_project_from_template(selected_template, &name);
                                    }
                                },
                            );
                        });
                    }

                    StartScreen::Editor => {}
                }
            });

        ctx.data_mut(|d| d.insert_temp(selected_template_id, selected_template));

        if !open {
            if self.view.start_screen == StartScreen::Home {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            } else {
                self.view.start_screen = StartScreen::Home;
            }
        }
    }
}

struct Color32OrWhite;

impl Color32OrWhite {
    fn contrast_on(bg: egui::Color32) -> egui::Color32 {
        let lum = 0.299 * bg.r() as f32 + 0.587 * bg.g() as f32 + 0.114 * bg.b() as f32;
        if lum > 150.0 {
            egui::Color32::from_rgb(20, 20, 24)
        } else {
            egui::Color32::WHITE
        }
    }
}