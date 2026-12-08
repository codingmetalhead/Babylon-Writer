use super::{Actions, Insert};
use crate::{
    document::Document,
    i18n::Language,
    settings::{Alignment, Paper, ViewMode, ViewSettings},
    theme::color,
};
use eframe::egui::{self, Button, Color32, Context, Frame, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};

#[derive(Clone, Copy)]
enum PanelSide {
    Left,
    Right,
}

fn panel_tip(lang: Language, side: PanelSide) -> &'static str {
    if !crate::platform::FLOATING_PANELS {
        return match (lang, side) {
            (Language::Spanish, PanelSide::Left) => "Panel izquierdo\nClic: mostrar / ocultar",
            (Language::Spanish, PanelSide::Right) => "Panel derecho\nClic: mostrar / ocultar",
            (Language::English, PanelSide::Left) => "Left panel\nClick: show / hide",
            (Language::English, PanelSide::Right) => "Right panel\nClick: show / hide",
            (Language::Portuguese, PanelSide::Left) => "Painel esquerdo\nClique: mostrar / ocultar",
            (Language::Portuguese, PanelSide::Right) => "Painel direito\nClique: mostrar / ocultar",
        };
    }
    match (lang, side) {
        (Language::Spanish, PanelSide::Left) => {
            "Panel izquierdo\nClic: mostrar / ocultar · Clic derecho: flotante"
        }
        (Language::Spanish, PanelSide::Right) => {
            "Panel derecho\nClic: mostrar / ocultar · Clic derecho: flotante"
        }
        (Language::English, PanelSide::Left) => {
            "Left panel\nClick: show / hide · Right-click: floating"
        }
        (Language::English, PanelSide::Right) => {
            "Right panel\nClick: show / hide · Right-click: floating"
        }
        (Language::Portuguese, PanelSide::Left) => {
            "Painel esquerdo\nClique: mostrar / ocultar · Clique direito: flutuante"
        }
        (Language::Portuguese, PanelSide::Right) => {
            "Painel direito\nClique: mostrar / ocultar · Clique direito: flutuante"
        }
    }
}

fn panel_button(ui: &mut egui::Ui, view: &mut ViewSettings, side: PanelSide, lang: Language) {
    let theme = view.theme;
    let visible = match side {
        PanelSide::Left => view.show_workbench,
        PanelSide::Right => view.show_panel,
    };
    let floating = match side {
        PanelSide::Left => view.workbench_floating,
        PanelSide::Right => view.panel_floating,
    };

    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::click());
    let hovered = resp.hovered();
    let fill = if visible {
        color(theme.active)
    } else if hovered {
        color(theme.active).gamma_multiply(0.5)
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 5.0, fill);
    }

    let icon_color = if visible || hovered {
        color(theme.text)
    } else {
        color(theme.muted)
    };
    let icon = Rect::from_center_size(rect.center(), Vec2::new(15.0, 13.0));
    ui.painter().rect_stroke(
        icon,
        2.0,
        Stroke::new(1.35_f32, icon_color),
        StrokeKind::Inside,
    );
    let filled = match side {
        PanelSide::Left => Rect::from_min_max(icon.min, Pos2::new(icon.center().x, icon.max.y)),
        PanelSide::Right => Rect::from_min_max(Pos2::new(icon.center().x, icon.min.y), icon.max),
    };
    if visible {
        ui.painter().rect_filled(filled.shrink(1.5), 1.5, icon_color);
    }
    if crate::platform::FLOATING_PANELS && floating {
        ui.painter().circle_filled(
            Pos2::new(icon.right() - 1.0, icon.top() + 1.0),
            2.4,
            color(theme.accent),
        );
    }

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let resp = resp.on_hover_text(panel_tip(lang, side));
    if resp.clicked() {
        match side {
            PanelSide::Left => view.show_workbench = !view.show_workbench,
            PanelSide::Right => view.show_panel = !view.show_panel,
        }
    }
    if crate::platform::FLOATING_PANELS && resp.secondary_clicked() {
        match side {
            PanelSide::Left => {
                view.workbench_floating = !view.workbench_floating;
                view.show_workbench = true;
            }
            PanelSide::Right => {
                view.panel_floating = !view.panel_floating;
                view.show_panel = true;
            }
        }
    }
}

fn item(ui: &mut egui::Ui, text: &str, shortcut: &str) -> bool {
    let clicked = ui.add(Button::new(text).shortcut_text(shortcut)).clicked();
    if clicked {
        ui.close_menu();
    }
    clicked
}

pub fn show(ctx: &Context, _doc: &Document, view: &mut ViewSettings, a: &mut Actions) {
    let bg = color(view.theme.panel);
    let lang = view.language;
    let tr = lang.tr();

    egui::TopBottomPanel::top("menu")
        .frame(Frame::new().fill(bg).inner_margin(6.0))
        .show(ctx, |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, bg);
            ui.horizontal(|ui| {
                egui::menu::bar(ui, |ui| {
                    ui.menu_button(tr.menu_file, |ui| {
                        a.new_doc |= item(ui, tr.menu_new, "Ctrl+N");
                        a.open |= item(ui, tr.menu_open, "Ctrl+O");
                        a.save |= item(ui, tr.menu_save, "Ctrl+S");
                        a.save_as |= item(ui, tr.menu_save_as, "Ctrl+Shift+S");
                        ui.separator();
                        a.export |= item(ui, tr.menu_export, "Ctrl+M");
                    });
                    ui.menu_button(tr.menu_paragraph, |ui| {
                        for (align, key) in Alignment::ALL.into_iter().zip(["L", "E", "R", "J"]) {
                            if item(ui, lang.alignment_name(align), &format!("Ctrl+{key}")) {
                                a.align = Some(align);
                            }
                        }
                    });
                    ui.menu_button(tr.menu_insert, |ui| {
                        for (insert, _default_name, key) in Insert::ALL {
                            if item(ui, lang.insert_name(insert), key) {
                                a.insert = Some(insert);
                            }
                        }
                    });
                    ui.menu_button(tr.menu_view, |ui| {
                        ui.checkbox(&mut view.show_workbench, tr.menu_show_workbench);
                        ui.checkbox(&mut view.show_panel, tr.menu_show_panel);
                        ui.checkbox(&mut view.show_notes, tr.menu_notes);
                        ui.checkbox(&mut view.show_notes_on_page, tr.menu_notes_on_page);
                        #[cfg(all(feature = "ai-assistant", not(target_arch = "wasm32")))]
                        crate::ai::menu_entry(ui);
                        ui.separator();
                        a.find_replace |= item(ui, tr.menu_find, "Ctrl+H");
                        ui.separator();
                        ui.checkbox(&mut view.show_margins, tr.menu_margins);
                        a.toggle_focus |= item(ui, tr.menu_focus_mode, "F11");
                        ui.separator();
                        let pages_label = match lang {
                            Language::Spanish => "Todas las páginas",
                            Language::English => "All pages",
                            Language::Portuguese => "Todas as páginas",
                        };
                        if item(ui, pages_label, "Ctrl+Shift+P") {
                            view.view_mode = ViewMode::Pages;
                            ui.close_menu();
                        }
                        if ui
                            .selectable_label(
                                view.view_mode == ViewMode::Preview,
                                match lang {
                                    Language::Spanish => "Previsualizar publicación",
                                    Language::English => "Preview publication",
                                    Language::Portuguese => "Pré-visualizar publicação",
                                },
                            )
                            .clicked()
                        {
                            view.view_mode = ViewMode::Preview;
                            ui.close_menu();
                        }
                        ui.separator();
                        ui.label(tr.menu_paper);
                        ui.radio_value(&mut view.paper, Paper::White, tr.menu_paper_white);
                        ui.radio_value(&mut view.paper, Paper::Cream, tr.menu_paper_cream);
                        ui.radio_value(&mut view.paper, Paper::Dark, tr.menu_paper_dark);
                    });
                    if ui.button(tr.menu_preferences).clicked() {
                        view.show_preferences = true;
                    }
                });

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.add_space(4.0);
                    ui.spacing_mut().item_spacing.x = 4.0;
                    panel_button(ui, view, PanelSide::Right, lang);
                    panel_button(ui, view, PanelSide::Left, lang);
                });
            });
        });
}