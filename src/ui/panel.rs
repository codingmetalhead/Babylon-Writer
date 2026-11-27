use crate::{
    document::Document,
    settings::{Alignment, PageFormat, ViewSettings, PAGE_PRESETS},
};
use eframe::egui::{self, Color32, ComboBox, Context, DragValue, Frame, Slider, Ui};

const PANEL_BG: Color32 = Color32::from_rgb(28, 26, 30);

fn mm(ui: &mut Ui, label: &str, value: &mut f32) -> bool {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.add(DragValue::new(value).speed(0.5).suffix(" mm"))
            .changed()
    })
    .inner
}

fn align_combo(ui: &mut Ui, id: &str, value: &mut Alignment, options: &[Alignment]) -> bool {
    let before = *value;
    ComboBox::from_id_salt(id)
        .selected_text(value.name())
        .show_ui(ui, |ui| {
            for &a in options {
                ui.selectable_value(value, a, a.name());
            }
        });
    before != *value
}

fn page_section(ui: &mut Ui, f: &mut PageFormat) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for &(name, w, h) in PAGE_PRESETS {
            if ui
                .selectable_label(f.width == w && f.height == h, name)
                .clicked()
            {
                f.width = w;
                f.height = h;
                changed = true;
            }
        }
    });
    changed |= mm(ui, "Ancho", &mut f.width);
    changed |= mm(ui, "Alto", &mut f.height);
    ui.separator();
    ui.label("Márgenes (separación del texto al borde)");
    changed |= mm(ui, "Superior", &mut f.margin_top);
    changed |= mm(ui, "Inferior", &mut f.margin_bottom);
    changed |= mm(ui, "Izquierdo", &mut f.margin_left);
    changed |= mm(ui, "Derecho", &mut f.margin_right);
    changed
}

fn text_section(ui: &mut Ui, f: &mut PageFormat, fonts: &[String]) -> bool {
    let mut changed = false;
    let before = f.font.clone();
    ComboBox::from_id_salt("font")
        .selected_text(f.font.as_deref().unwrap_or("Predeterminada"))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut f.font, None, "Predeterminada");
            for name in fonts {
                ui.selectable_value(&mut f.font, Some(name.clone()), name.as_str());
            }
        });
    changed |= before != f.font;
    changed |= ui
        .add(Slider::new(&mut f.font_size, 8.0..=72.0).text("Tamaño"))
        .changed();
    changed |= ui
        .add(Slider::new(&mut f.line_spacing, 1.0..=3.0).text("Interlineado"))
        .changed();
    changed |= ui
        .add(Slider::new(&mut f.letter_spacing, 0.0..=8.0).text("Entre letras"))
        .changed();
    changed |= ui
        .add(Slider::new(&mut f.paragraph_indent, 0.0..=25.0).text("Sangría (mm)"))
        .changed();
    ui.horizontal(|ui| {
        ui.label("Alineación general");
        changed |= align_combo(ui, "align", &mut f.alignment, &Alignment::ALL);
    });
    changed
}

fn header_section(ui: &mut Ui, f: &mut PageFormat) -> bool {
    let sides = [Alignment::Left, Alignment::Center, Alignment::Right];
    let mut changed = false;
    ui.label("Cabecera");
    changed |= ui.text_edit_singleline(&mut f.header).changed();
    changed |= align_combo(ui, "header_align", &mut f.header_align, &sides);
    ui.label("Subtítulo / descripción");
    changed |= ui.text_edit_singleline(&mut f.subtitle).changed();
    changed |= align_combo(ui, "subtitle_align", &mut f.subtitle_align, &sides);
    ui.label("Pie de página");
    changed |= ui.text_edit_singleline(&mut f.footer).changed();
    changed |= align_combo(ui, "footer_align", &mut f.footer_align, &sides);
    changed |= ui
        .checkbox(&mut f.header_on_first, "Mostrar en la primera página")
        .changed();
    ui.small("Comodines: {pagina} {total} {titulo}");
    changed
}

fn stats_section(ui: &mut Ui, doc: &Document, pages: usize) {
    let words = doc.text.split_whitespace().count();
    let chars_all = doc.text.chars().count();
    let chars_no_spaces = doc.text.chars().filter(|c| !c.is_whitespace()).count();

    egui::Grid::new("stats_grid")
        .num_columns(2)
        .spacing([12.0, 4.0])
        .show(ui, |ui| {
            ui.label("Páginas:");
            ui.label(pages.to_string());
            ui.end_row();

            ui.label("Palabras:");
            ui.label(words.to_string());
            ui.end_row();

            ui.label("Caracteres:");
            ui.label(chars_all.to_string());
            ui.end_row();

            ui.label("Sin espacios:");
            ui.label(chars_no_spaces.to_string());
            ui.end_row();
        });
}

pub fn show(ctx: &Context, doc: &mut Document, view: &ViewSettings, pages: usize) {
    egui::SidePanel::right("format")
        .default_width(270.0)
        .frame(Frame::new().fill(PANEL_BG).inner_margin(10.0))
        .show(ctx, |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, PANEL_BG);

            egui::ScrollArea::vertical().show(ui, |ui| {
                let f = &mut doc.format;
                let mut changed = false;
                ui.collapsing("Hoja", |ui| changed |= page_section(ui, f));
                egui::CollapsingHeader::new("Texto")
                    .default_open(true)
                    .show(ui, |ui| changed |= text_section(ui, f, &view.font_names));
                ui.collapsing("Cabecera y pie", |ui| changed |= header_section(ui, f));
                if changed {
                    f.sanitize();
                    doc.dirty = true;
                }

                ui.separator();
                egui::CollapsingHeader::new("Estadísticas")
                    .default_open(true)
                    .show(ui, |ui| stats_section(ui, doc, pages));
            });
        });
}