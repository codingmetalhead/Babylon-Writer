use super::{Actions, Insert};
use crate::{
    document::Document,
    settings::{Alignment, Paper, ViewSettings},
};
use eframe::egui::{self, Button, Color32, Context, Frame};

const BAR_BG: Color32 = Color32::from_rgb(28, 26, 30);

fn item(ui: &mut egui::Ui, text: &str, shortcut: &str) -> bool {
    let clicked = ui.add(Button::new(text).shortcut_text(shortcut)).clicked();
    if clicked {
        ui.close_menu();
    }
    clicked
}

pub fn show(ctx: &Context, _doc: &Document, view: &mut ViewSettings, a: &mut Actions) {
    egui::TopBottomPanel::top("menu")
        .frame(Frame::new().fill(BAR_BG).inner_margin(6.0))
        .show(ctx, |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, BAR_BG);
            egui::menu::bar(ui, |ui| {
                ui.menu_button("Archivo", |ui| {
                    a.new_doc |= item(ui, "Nuevo", "Ctrl+N");
                    a.open |= item(ui, "Abrir…", "Ctrl+O");
                    a.save |= item(ui, "Guardar", "Ctrl+S");
                    a.save_as |= item(ui, "Guardar como…", "Ctrl+Shift+S");
                    ui.separator();
                    a.export |= item(ui, "Exportar texto limpio…", "Ctrl+M");
                });
                ui.menu_button("Párrafo", |ui| {
                    for (align, key) in Alignment::ALL.into_iter().zip(["L", "E", "R", "J"]) {
                        if item(ui, align.name(), &format!("Ctrl+{key}")) {
                            a.align = Some(align);
                        }
                    }
                });
                ui.menu_button("Insertar", |ui| {
                    for (insert, name, key) in Insert::ALL {
                        if item(ui, name, key) {
                            a.insert = Some(insert);
                        }
                    }
                });
                ui.menu_button("Vista", |ui| {
                    ui.checkbox(&mut view.show_panel, "Panel de formato");
                    ui.checkbox(&mut view.show_margins, "Guías de márgenes");
                    ui.checkbox(&mut view.drop_cap, "Letra capital grande");
                    a.toggle_focus |= item(ui, "Modo concentración", "F11");
                    ui.separator();
                    ui.label("Papel");
                    ui.radio_value(&mut view.paper, Paper::White, "Blanco");
                    ui.radio_value(&mut view.paper, Paper::Cream, "Crema");
                    ui.radio_value(&mut view.paper, Paper::Dark, "Oscuro");
                });
            });
        });
}