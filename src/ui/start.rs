//! Pantalla de inicio: proyectos recientes, plantillas y creación de proyecto.

use crate::{
    app::NovelEditor,
    document::Document,
    novel_format::is_novel_path,
    settings::{
        character_sheet_template, worldbuilding_template, ChapterItem, OpenTab, StartScreen,
        WorkbenchEntry, WorkbenchSection,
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

    fn title(self) -> &'static str {
        match self {
            Self::Blank => "Proyecto en blanco",
            Self::LightNovel => "Novela ligera",
            Self::Worldbuilding => "Biblia de mundo",
        }
    }

    fn tag(self) -> &'static str {
        match self {
            Self::Blank => "VACÍO",
            Self::LightNovel => "FICCIÓN",
            Self::Worldbuilding => "WORLDBUILDING",
        }
    }

    fn summary(self) -> &'static str {
        match self {
            Self::Blank => "Empieza desde cero y arma tu propia estructura de capítulos, personajes y mundo.",
            Self::LightNovel => "Incluye un primer capítulo listo para escribir, ficha de protagonista y entrada de mundo.",
            Self::Worldbuilding => "Enfocado en construir el universo primero: fichas de personajes y entradas de mundo.",
        }
    }

    fn structure_hint(self) -> &'static str {
        match self {
            Self::Blank => "Estructura: limpia · Lista para añadir secciones",
            Self::LightNovel => "Estructura: Story (Cap. 1) · Characters (1) · Worldbuilding (1)",
            Self::Worldbuilding => "Estructura: Characters (1) · Worldbuilding (1)",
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

    fn create_project_from_template(&mut self, template: ProjectTemplate, raw_name: &str) {
        let name = raw_name.trim().to_owned();
        if name.is_empty() {
            return;
        }

        let font_backup = self.doc.format.font.clone();
        self.doc = Document::new();
        self.doc.format.font = font_backup;
        self.doc.format.sanitize();
        self.doc.set_project_name(&name);
        self.doc.dirty = false;
        self.reset_project_sections();

        match template {
            ProjectTemplate::Blank => {
                self.view.workspace_empty = true;
                self.view.has_pages = false;
            }
            ProjectTemplate::LightNovel => {
                self.view.chapters.push(ChapterItem::new(
                    1,
                    "Capítulo 1".to_owned(),
                    String::new(),
                ));
                self.view.characters.push(WorkbenchEntry::new(
                    1,
                    "Character",
                    "Protagonista".to_owned(),
                    character_sheet_template(1),
                ));
                self.view.worldbuilding.push(WorkbenchEntry::new(
                    1,
                    "World",
                    "Escenario principal".to_owned(),
                    worldbuilding_template(1),
                ));
                self.view.workspace_empty = false;
                self.view.has_pages = true;
                self.view.open_tabs.push(OpenTab {
                    section: WorkbenchSection::Story,
                    index: 0,
                });
                self.view.active_section = Some(WorkbenchSection::Story);
                self.view.active_index = Some(0);
                self.doc.format.header = "Capítulo 1".to_owned();
                self.doc.text.clear();
            }
            ProjectTemplate::Worldbuilding => {
                self.view.characters.push(WorkbenchEntry::new(
                    1,
                    "Character",
                    "Personaje clave".to_owned(),
                    character_sheet_template(1),
                ));
                self.view.worldbuilding.push(WorkbenchEntry::new(
                    1,
                    "World",
                    "Región / Facción".to_owned(),
                    worldbuilding_template(1),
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
            StartScreen::Home => ("Estudio de Proyectos", 680.0_f32),
            StartScreen::NewTemplate => ("Elegir Plantilla", 580.0_f32),
            StartScreen::NameProject => ("Nuevo Proyecto", 420.0_f32),
            StartScreen::Editor => return,
        };

        let mut open = true;
        Window::new(window_title)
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
                            egui::RichText::new("BABYLON · SCRIVENER WORKSPACE")
                                .size(10.5)
                                .strong()
                                .color(accent),
                        );
                        ui.label(
                            egui::RichText::new("Proyectos y Manuscritos")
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
                                                egui::RichText::new("PROYECTOS RECIENTES")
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
                                                                egui::RichText::new("Abrir archivo…")
                                                                    .size(11.5),
                                                            )
                                                            .corner_radius(5.0),
                                                        )
                                                        .clicked()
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
                                                },
                                            );
                                        });

                                        ui.add_space(6.0);
                                        ui.separator();
                                        ui.add_space(6.0);

                                        if self.view.recent_files.is_empty() {
                                            ui.add_space(32.0);
                                            ui.label(
                                                egui::RichText::new("Aún no hay proyectos recientes")
                                                    .size(12.5)
                                                    .color(muted),
                                            );
                                            ui.add_space(4.0);
                                            ui.label(
                                                egui::RichText::new(
                                                    "Crea un proyecto nuevo o abre un archivo .novel existente.",
                                                )
                                                .size(11.5)
                                                .color(muted),
                                            );
                                        } else {
                                            egui::ScrollArea::vertical()
                                                .max_height(210.0)
                                                .show(ui, |ui| {
                                                    let recents = self.view.recent_files.clone();
                                                    for path in recents {
                                                        let name = path
                                                            .file_stem()
                                                            .and_then(|s| s.to_str())
                                                            .unwrap_or("Proyecto")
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
                                                            row_rect.shrink2(Vec2::new(8.0, 2.0)),
                                                        );
                                                        clip_p.text(
                                                            egui::pos2(
                                                                row_rect.left() + 10.0,
                                                                row_rect.top() + 7.0,
                                                            ),
                                                            Align2::LEFT_TOP,
                                                            format!("📖 {name}"),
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
                                                        if resp.clicked() {
                                                            self.open_recent_entry(path);
                                                        }
                                                    }
                                                });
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
                                            egui::RichText::new("NUEVO PROYECTO")
                                                .size(11.0)
                                                .strong()
                                                .color(muted),
                                        );
                                        ui.add_space(6.0);
                                        ui.label(
                                            egui::RichText::new(
                                                "Inicia una obra con carpetas, plantillas de fichas y formato listos.",
                                            )
                                            .size(12.0)
                                            .color(text),
                                        );

                                        ui.add_space(12.0);

                                        let btn_w = ui.available_width();
                                        let primary_btn = egui::Button::new(
                                            egui::RichText::new("Crear desde plantilla…")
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
                                                egui::Button::new("Proyecto en blanco rápido")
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
                                            egui::RichText::new("PLANTILLAS DISPONIBLES")
                                                .size(10.5)
                                                .strong()
                                                .color(muted),
                                        );
                                        ui.add_space(4.0);
                                        for tpl in ProjectTemplate::ALL {
                                            ui.label(
                                                egui::RichText::new(format!(
                                                    "• {} ({})",
                                                    tpl.title(),
                                                    tpl.tag()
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
                            egui::RichText::new("Selecciona el punto de partida de tu proyecto")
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
                                            egui::RichText::new(tpl.title())
                                                .size(13.5)
                                                .strong()
                                                .color(text),
                                        );
                                        ui.with_layout(
                                            egui::Layout::right_to_left(egui::Align::Center),
                                            |ui| {
                                                ui.label(
                                                    egui::RichText::new(tpl.tag())
                                                        .size(10.0)
                                                        .strong()
                                                        .color(accent),
                                                );
                                            },
                                        );
                                    });
                                    ui.add_space(3.0);
                                    ui.label(
                                        egui::RichText::new(tpl.summary())
                                            .size(11.5)
                                            .color(text),
                                    );
                                    ui.add_space(2.0);
                                    ui.label(
                                        egui::RichText::new(tpl.structure_hint())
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
                            if ui.button("← Volver").clicked() {
                                self.view.start_screen = StartScreen::Home;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let next_btn = egui::Button::new(
                                        egui::RichText::new("Continuar →")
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
                                "Plantilla: {} ({})",
                                selected_template.title(),
                                selected_template.tag()
                            ))
                            .size(11.5)
                            .strong()
                            .color(accent),
                        );
                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new("Nombre del proyecto")
                                .size(13.0)
                                .color(text),
                        );
                        ui.add_space(8.0);

                        let resp = ui.add(
                            TextEdit::singleline(&mut self.view.new_project_name)
                                .hint_text("Ej. Crónicas de Babel")
                                .desired_width(ui.available_width()),
                        );
                        resp.request_focus();

                        ui.add_space(6.0);
                        ui.label(
                            egui::RichText::new(selected_template.structure_hint())
                                .size(11.0)
                                .color(muted),
                        );

                        ui.add_space(14.0);

                        let enter_pressed = ui.input(|i| i.key_pressed(egui::Key::Enter));
                        let can_create = !self.view.new_project_name.trim().is_empty();

                        ui.horizontal(|ui| {
                            if ui.button("← Volver").clicked() {
                                self.view.start_screen = StartScreen::NewTemplate;
                            }
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let create_btn = egui::Button::new(
                                        egui::RichText::new("Crear proyecto")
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