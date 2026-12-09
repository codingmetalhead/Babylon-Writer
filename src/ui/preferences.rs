//! Ventana de preferencias: colores de la interfaz, idioma y actualizaciones.

use super::{close_on_click_outside, reset_click_outside_guard};
use crate::{
    i18n::Language,
    settings::ViewSettings,
    theme::{FramePace, Palette},
};
use eframe::egui::{self, Context, Id, Window};

pub fn show(ctx: &Context, view: &mut ViewSettings) {
    if !view.show_preferences {
        return;
    }
    let mut open = true;
    let before_theme = view.theme;
    let before_updates = view.check_updates;
    let before_lang = view.language;
    let before_fps = view.show_fps;
    let before_pace = view.frame_pace;
    let before_collapse = view.collapse_blank_lines;
    let lang = view.language;
    let tr = lang.tr();

    let shown = Window::new(tr.pref_title)
        .id(Id::new("preferences_window"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.set_min_width(300.0);

            ui.label(tr.pref_language);
            egui::ComboBox::from_id_salt("language_selector")
                .selected_text(lang.name())
                .show_ui(ui, |ui| {
                    for item in Language::ALL {
                        ui.selectable_value(&mut view.language, item, item.name());
                    }
                });

            ui.separator();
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
            egui::Grid::new("preferences_colors")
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
            #[cfg(all(feature = "ai-assistant", not(target_arch = "wasm32")))]
            crate::ai::preferences_section(ui);
            if crate::platform::DESKTOP_UPDATES && !crate::channel::IS_DEV {
                ui.separator();
                ui.label(tr.pref_updates_section);
                ui.checkbox(&mut view.check_updates, tr.pref_check_updates);
            }
        });

    let win_id = Id::new("preferences_window");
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
    {
        view.theme_dirty = true;
    }
    // Se guarda al soltar el ratón o al cerrar, no en cada paso del selector.
    if view.theme_dirty && (!open || !ctx.input(|i| i.pointer.any_down())) {
        if let Err(e) = view.save_preferences() {
            eprintln!("No se pudieron guardar las preferencias: {e}");
        }
        view.theme_dirty = false;
    }
    view.show_preferences = open;
}