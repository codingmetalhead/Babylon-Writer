use super::{Actions, Insert};
use crate::{
    document::Document,
    settings::{Alignment, Paper, ViewSettings},
    theme::color,
};
use eframe::egui::{self, Button, Context, Frame};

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
                    ui.separator();
                    ui.checkbox(&mut view.show_margins, tr.menu_margins);
                    ui.checkbox(&mut view.drop_cap, tr.menu_drop_cap);
                    a.toggle_focus |= item(ui, tr.menu_focus_mode, "F11");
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
        });
}