//! Ventana de Ajustes: apariencia, interfaz, asistente y actualizaciones.

use super::{close_on_click_outside, reset_click_outside_guard};
use crate::{
    i18n::{Language, Translations},
    settings::ViewSettings,
    theme::{FramePace, Palette},
};
use eframe::egui::{self, Context, Id, Window};

const TAB_ID: &str = "settings_tab";

/// Pestaña activa, guardada en memoria temporal de egui.
fn selected_tab(ctx: &Context) -> usize {
    ctx.data(|d| d.get_temp::<usize>(Id::new(TAB_ID)).unwrap_or(0))
}

pub fn show(ctx: &Context, view: &mut ViewSettings) {
    if !view.show_settings {
        return;
    }
    let mut open = true;
    let before_theme = view.theme;
    let before_updates = view.check_updates;
    let before_lang = view.language;
    let before_fps = view.show_fps;
    let before_pace = view.frame_pace;
    let before_collapse = view.collapse_blank_lines;
    let before_bg = view.background.clone();
    let before_paper = (view.paper, view.paper_sheet, view.paper_ink);
    let lang = view.language;
    let tr = lang.tr();
    let mut selected = selected_tab(ctx);

    let shown = Window::new(tr.pref_title)
        .id(Id::new("settings_window"))
        .open(&mut open)
        .collapsible(false)
        .resizable(true)
        .default_width(390.0)
        .show(ctx, |ui| {
            ui.set_min_width(360.0);
            ui.horizontal_wrapped(|ui| {
                for (idx, label) in [
                    tr.pref_tab_appearance,
                    tr.pref_tab_interface,
                    tr.pref_tab_assistant,
                    tr.pref_tab_updates,
                ]
                .into_iter()
                .enumerate()
                {
                    if ui.selectable_label(selected == idx, label).clicked() {
                        selected = idx;
                    }
                }
            });
            ui.separator();
            egui::ScrollArea::vertical()
                .id_salt("settings_scroll")
                .auto_shrink([false, false])
                .max_height(540.0)
                .show(ui, |ui| {
                    ui.set_min_width(360.0);
                    match selected {
                        0 => appearance(ui, view, &tr),
                        1 => interface(ui, view, &tr, lang),
                        2 => assistant(ui),
                        _ => updates(ui, view, &tr),
                    }
                });
        });

    ctx.data_mut(|d| d.insert_temp(Id::new(TAB_ID), selected));

    let win_id = Id::new("settings_window");
    if let Some(resp) = &shown {
        if close_on_click_outside(ctx, win_id, &resp.response) {
            open = false;
        }
    }
    if !open {
        reset_click_outside_guard(ctx, win_id);
    }

    if view.theme != before_theme {
        view.theme.apply(ctx);
        view.theme_dirty = true;
    }
    if view.check_updates != before_updates
        || view.language != before_lang
        || view.show_fps != before_fps
        || view.frame_pace != before_pace
        || view.collapse_blank_lines != before_collapse
        || view.background != before_bg
        || (view.paper, view.paper_sheet, view.paper_ink) != before_paper
    {
        view.theme_dirty = true;
    }
    // Se guarda al soltar el ratón o al cerrar, no en cada paso del selector.
    if view.theme_dirty && (!open || !ctx.input(|i| i.pointer.any_down())) {
        if let Err(e) = view.save_preferences() {
            eprintln!("No se pudieron guardar los ajustes: {e}");
        }
        view.theme_dirty = false;
    }
    view.show_settings = open;
}

fn appearance(ui: &mut egui::Ui, view: &mut ViewSettings, tr: &Translations) {
    let lang = view.language;
    ui.label(tr.pref_themes);
    ui.horizontal_wrapped(|ui| {
        for (idx, (_default_name, preset)) in Palette::PRESETS.iter().enumerate() {
            let label = Palette::preset_name(lang, idx);
            if ui.selectable_label(view.theme == *preset, label).clicked() {
                view.theme = *preset;
            }
        }
    });
    ui.separator();
    ui.label(tr.pref_custom_colors);
    egui::Grid::new("settings_colors")
        .num_columns(2)
        .spacing([24.0, 6.0])
        .show(ui, |ui| {
            for (name, value) in [
                (tr.color_bg, &mut view.theme.background),
                (tr.color_panel, &mut view.theme.panel),
                (tr.color_tab_bar, &mut view.theme.tab_bar),
                (tr.color_editor, &mut view.theme.editor),
                (tr.color_card, &mut view.theme.card),
                (tr.color_active, &mut view.theme.active),
                (tr.color_border, &mut view.theme.border),
                (tr.color_accent, &mut view.theme.accent),
                (tr.color_text, &mut view.theme.text),
                (tr.color_muted, &mut view.theme.muted),
            ] {
                ui.label(name);
                ui.color_edit_button_srgb(value);
                ui.end_row();
            }
        });
    ui.separator();
    background_section(ui, view, lang);
    paper_section(ui, view, lang);
    theme_file_section(ui, view, lang);
}

fn paper_section(ui: &mut egui::Ui, view: &mut ViewSettings, lang: Language) {
    use crate::settings::Paper;
    ui.separator();
    ui.label(tt(lang, "Hoja y texto", "Sheet and text", "Folha e texto"));
    ui.horizontal_wrapped(|ui| {
        for (p, name) in [
            (Paper::White, tt(lang, "Blanco", "White", "Branco")),
            (Paper::Cream, tt(lang, "Crema", "Cream", "Creme")),
            (Paper::Dark, tt(lang, "Oscuro", "Dark", "Escuro")),
        ] {
            if ui.selectable_label(view.paper == p, name).clicked() {
                view.paper = p;
            }
        }
    });
    let mut custom = view.paper == Paper::Custom;
    if ui
        .checkbox(
            &mut custom,
            tt(lang, "Colores personalizados", "Custom colors", "Cores personalizadas"),
        )
        .changed()
    {
        view.paper = if custom { Paper::Custom } else { Paper::Cream };
    }
    if view.paper == Paper::Custom {
        egui::Grid::new("settings_paper_custom")
            .num_columns(2)
            .spacing([24.0, 6.0])
            .show(ui, |ui| {
                ui.label(tt(lang, "Color de la hoja", "Sheet color", "Cor da folha"));
                ui.color_edit_button_srgb(&mut view.paper_sheet);
                ui.end_row();
                ui.label(tt(lang, "Color del texto", "Text color", "Cor do texto"));
                ui.color_edit_button_srgb(&mut view.paper_ink);
                ui.end_row();
            });
    }
    ui.add(
        egui::Slider::new(&mut view.background.parts.paper, 0..=100)
            .text(tt(lang, "Transparencia de la hoja", "Sheet transparency", "Transparência da folha")),
    );
    ui.label(
        egui::RichText::new(tt(
            lang,
            "El texto de la hoja usa el color de tinta elegido arriba.",
            "Sheet text uses the ink color chosen above.",
            "O texto da folha usa a cor de tinta escolhida acima.",
        ))
        .small(),
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn theme_file_section(ui: &mut egui::Ui, view: &mut ViewSettings, lang: Language) {
    ui.separator();
    ui.label(tt(lang, "Archivo de tema", "Theme file", "Arquivo de tema"));
    ui.horizontal(|ui| {
        if ui
            .button(tt(lang, "Exportar tema…", "Export theme…", "Exportar tema…"))
            .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Tema de Babylon", &["babylontheme"])
                .set_file_name("mi-tema.babylontheme")
                .save_file()
            {
                let theme = crate::theme::ThemeFile {
                    app: "babylon".to_owned(),
                    version: 1,
                    palette: view.theme,
                    paper: view.paper,
                    paper_sheet: view.paper_sheet,
                    paper_ink: view.paper_ink,
                    background: view.background.clone(),
                    language: Some(view.language),
                };
                if let Err(e) = theme.save_to(&path) {
                    eprintln!("No se pudo exportar el tema: {e}");
                }
            }
        }
        if ui
            .button(tt(lang, "Importar tema…", "Import theme…", "Importar tema…"))
            .clicked()
        {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("Tema de Babylon", &["babylontheme"])
                .pick_file()
            {
                match crate::theme::ThemeFile::load_from(&path) {
                    Ok(theme) => {
                        view.theme = theme.palette;
                        view.paper = theme.paper;
                        view.paper_sheet = theme.paper_sheet;
                        view.paper_ink = theme.paper_ink;
                        view.background = theme.background;
                        if let Some(language) = theme.language {
                            view.language = language;
                        }
                        view.theme_dirty = true;
                    }
                    Err(e) => eprintln!("No se pudo importar el tema: {e}"),
                }
            }
        }
    });
    ui.label(
        egui::RichText::new(tt(
            lang,
            "El archivo .babylontheme guarda paleta, hoja, tinta, fondo e idioma.",
            "The .babylontheme file stores palette, sheet, ink, background and language.",
            "O arquivo .babylontheme guarda paleta, folha, tinta, fundo e idioma.",
        ))
        .small(),
    );
}

#[cfg(target_arch = "wasm32")]
fn theme_file_section(_ui: &mut egui::Ui, _view: &mut ViewSettings, _lang: Language) {}

fn bg_fit_name(lang: Language, fit: crate::theme::BgFit) -> &'static str {
    use crate::theme::BgFit;
    match (lang, fit) {
        (Language::Spanish, BgFit::Cover) => "Cubrir",
        (Language::Spanish, BgFit::Contain) => "Contener",
        (Language::Spanish, BgFit::Stretch) => "Estirar",
        (Language::English, BgFit::Cover) => "Cover",
        (Language::English, BgFit::Contain) => "Contain",
        (Language::English, BgFit::Stretch) => "Stretch",
        (Language::Portuguese, BgFit::Cover) => "Cobrir",
        (Language::Portuguese, BgFit::Contain) => "Conter",
        (Language::Portuguese, BgFit::Stretch) => "Esticar",
    }
}

fn tt(lang: Language, es: &'static str, en: &'static str, pt: &'static str) -> &'static str {
    match lang {
        Language::Spanish => es,
        Language::English => en,
        Language::Portuguese => pt,
    }
}

fn background_section(ui: &mut egui::Ui, view: &mut ViewSettings, lang: Language) {
    use crate::theme::BgFit;
    ui.label(tt(
        lang,
        "Fondo de la app",
        "App background",
        "Fundo do app",
    ));
    ui.label(
        egui::RichText::new(tt(
            lang,
            "Imagen fija (PNG/JPG/WebP), GIF o video (WebM/MP4) detrás de toda la interfaz. Los videos usan ffmpeg.",
            "Still image (PNG/JPG/WebP), GIF or video (WebM/MP4) behind the whole interface. Videos use ffmpeg.",
            "Imagem fixa (PNG/JPG/WebP), GIF ou vídeo (WebM/MP4) atrás de toda a interface. Os vídeos usam ffmpeg.",
        ))
        .small(),
    );

    #[cfg(not(target_arch = "wasm32"))]
    ui.horizontal(|ui| {
        if ui
            .button(tt(
                lang,
                "Elegir imagen, GIF o video…",
                "Choose image, GIF or video…",
                "Escolher imagem, GIF ou vídeo…",
            ))
            .clicked()
        {
            if let Some(path) = crate::ui::background::pick_file() {
                view.background.path = Some(path);
            }
        }
        if view.background.path.is_some()
            && ui
                .button(tt(lang, "Quitar", "Remove", "Remover"))
                .clicked()
        {
            view.background.path = None;
        }
    });

    if let Some(path) = &view.background.path {
        let name = std::path::Path::new(path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(path.as_str())
            .to_owned();
        ui.add(
            egui::Label::new(egui::RichText::new(name).small().monospace()).truncate(),
        )
        .on_hover_text(path);

        egui::ComboBox::from_id_salt("bg_fit")
            .selected_text(bg_fit_name(lang, view.background.fit))
            .show_ui(ui, |ui| {
                for fit in [BgFit::Cover, BgFit::Contain, BgFit::Stretch] {
                    ui.selectable_value(&mut view.background.fit, fit, bg_fit_name(lang, fit));
                }
            });

        ui.add(
            egui::Slider::new(&mut view.background.parts.chrome, 0..=100)
                .text(tt(lang, "Barra y menú", "Bar and menu", "Barra e menu")),
        );
        ui.add(
            egui::Slider::new(&mut view.background.parts.panels, 0..=100)
                .text(tt(lang, "Paneles", "Panels", "Painéis")),
        );
        ui.add(
            egui::Slider::new(&mut view.background.parts.editor, 0..=100)
                .text(tt(lang, "Editor", "Editor", "Editor")),
        );
        ui.add(
            egui::Slider::new(&mut view.background.parts.cards, 0..=100)
                .text(tt(lang, "Tarjetas", "Cards", "Cartões")),
        );
        ui.add(
            egui::Slider::new(&mut view.background.parts.paper, 0..=100)
                .text(tt(lang, "Hoja", "Sheet", "Folha")),
        );
        ui.label(
            egui::RichText::new(tt(
                lang,
                "0 = tapado; 100 = clarito. El fondo siempre queda detrás de la interfaz.",
                "0 = hidden; 100 = clear. The background always stays behind the interface.",
                "0 = escondido; 100 = nítido. O fundo fica sempre atrás da interface.",
            ))
            .small(),
        );
    }
}

fn interface(
    ui: &mut egui::Ui,
    view: &mut ViewSettings,
    tr: &Translations,
    lang: Language,
) {
    ui.label(tr.pref_language);
    egui::ComboBox::from_id_salt("language_selector")
        .selected_text(lang.name())
        .show_ui(ui, |ui| {
            for item in Language::ALL {
                ui.selectable_value(&mut view.language, item, item.name());
            }
        });

    ui.separator();
    ui.label(tr.pref_performance);
    ui.checkbox(&mut view.show_fps, tr.pref_show_fps);
    ui.checkbox(&mut view.collapse_blank_lines, tr.pref_collapse_blank);
    let pace_label = match view.frame_pace {
        FramePace::Vsync => tr.pref_vsync,
        FramePace::Cap60 => tr.pref_cap60,
        FramePace::Cap120 => tr.pref_cap120,
        FramePace::Uncapped => tr.pref_uncapped,
    };
    egui::ComboBox::from_id_salt("frame_pace")
        .selected_text(pace_label)
        .show_ui(ui, |ui| {
            for (pace, label) in [
                (FramePace::Vsync, tr.pref_vsync),
                (FramePace::Cap60, tr.pref_cap60),
                (FramePace::Cap120, tr.pref_cap120),
                (FramePace::Uncapped, tr.pref_uncapped),
            ] {
                ui.selectable_value(&mut view.frame_pace, pace, label);
            }
        });
    ui.label(tr.pref_frame_pace_hint);
}

#[cfg(all(feature = "ai-assistant", not(target_arch = "wasm32")))]
fn assistant(ui: &mut egui::Ui) {
    crate::ai::preferences_section(ui);
}

#[cfg(not(all(feature = "ai-assistant", not(target_arch = "wasm32"))))]
fn assistant(ui: &mut egui::Ui) {
    ui.label("—");
}

fn updates(ui: &mut egui::Ui, view: &mut ViewSettings, tr: &Translations) {
    if crate::platform::DESKTOP_UPDATES && !crate::channel::IS_DEV {
        ui.label(tr.pref_updates_section);
        ui.checkbox(&mut view.check_updates, tr.pref_check_updates);
    } else {
        ui.label(tr.pref_updates_section);
    }
}
