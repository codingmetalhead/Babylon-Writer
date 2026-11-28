//! Pantalla de inicio: nuevo proyecto, cargar y recientes.

use crate::{
    app::NovelEditor,
    document::Document,
    novel_format::is_novel_path,
    settings::{ChapterItem, OpenTab, StartScreen, WorkbenchSection},
    theme::color,
};
use eframe::egui::{self, Align2, Frame, Margin, Stroke, TextEdit, Vec2, Window};

impl NovelEditor {
    pub(crate) fn show_start_window(&mut self, ctx: &egui::Context) {
        let theme = self.view.theme;
        egui::CentralPanel::default()
            .frame(Frame::new().fill(color(theme.background)))
            .show(ctx, |ui| {
                ui.painter()
                    .rect_filled(ui.max_rect(), 0.0, color(theme.background));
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
                    .fill(color(theme.card))
                    .stroke(Stroke::new(1.0_f32, color(theme.border)))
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
                                .color(color(theme.muted)),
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
                                .color(color(theme.muted)),
                        );
                        ui.add_space(4.0);

                        if self.view.recent_files.is_empty() {
                            ui.label(
                                egui::RichText::new("Sin proyectos recientes")
                                    .size(12.0)
                                    .color(color(theme.muted)),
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
                                        self.view.chapters.push(ChapterItem::new(
                                            1,
                                            title,
                                            self.doc.text.clone(),
                                        ));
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
                                .color(color(theme.muted)),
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
                                .color(color(theme.muted)),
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
