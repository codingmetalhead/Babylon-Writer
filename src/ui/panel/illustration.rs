//! Sección "Imagen destacada": archivo, tamaño y colocación sobre el texto.

use crate::{
    i18n::Language,
    settings::{ImageAnchor, ImagePlacement, PageFormat, ResourceItem},
};
use eframe::egui::{self, Ui};

pub(super) fn image_section(
    ui: &mut Ui,
    f: &mut PageFormat,
    resources: &[ResourceItem],
    lang: Language,
) -> bool {
    let tr = lang.tr();
    let mut changed = false;

    ui.horizontal(|ui| {
        if ui
            .selectable_label(f.illustration.is_none(), tr.page_image_none)
            .clicked()
        {
            f.illustration = None;
            f.image_anchor = None;
            f.image_placement = ImagePlacement::None;
            changed = true;
        }
        if ui
            .selectable_label(
                f.image_placement == ImagePlacement::FullPage,
                tr.page_image_full,
            )
            .clicked()
        {
            if f.image_placement == ImagePlacement::FullPage {
                // Volver a pulsar devuelve la imagen al texto.
                f.image_placement = ImagePlacement::Center;
                if f.image_anchor.is_none() {
                    f.image_anchor = Some(ImageAnchor {
                        paragraph: 0,
                        line: 0,
                        right: true,
                    });
                }
            } else {
                f.image_placement = ImagePlacement::FullPage;
            }
            changed = true;
        }
    });

    let images: Vec<&ResourceItem> = resources.iter().filter(|r| r.is_image).collect();
    let selected = f
        .illustration
        .clone()
        .unwrap_or_else(|| tr.page_image_none.to_owned());
    ui.horizontal(|ui| {
        ui.label(tr.page_image_file);
        egui::ComboBox::from_id_salt("page_image_file")
            .selected_text(selected.as_str())
            .width(140.0)
            .show_ui(ui, |ui| {
                if ui
                    .selectable_label(f.illustration.is_none(), tr.page_image_none)
                    .clicked()
                {
                    f.illustration = None;
                    f.image_anchor = None;
                    f.image_placement = ImagePlacement::None;
                    changed = true;
                }
                for item in &images {
                    let is_selected = f.illustration.as_deref() == Some(item.file_name.as_str());
                    if ui
                        .selectable_label(is_selected, item.display_name())
                        .clicked()
                    {
                        f.illustration = Some(item.file_name.clone());
                        // Al elegir la primera imagen, empieza al lado derecho
                        // del primer párrafo y se puede arrastrar desde ahí.
                        if f.image_placement != ImagePlacement::FullPage
                            && f.image_anchor.is_none()
                        {
                            f.image_anchor = Some(ImageAnchor {
                                paragraph: 0,
                                line: 0,
                                right: true,
                            });
                            f.image_placement = ImagePlacement::Center;
                        }
                        changed = true;
                    }
                }
            });
    });

    if f.illustration.is_some() && f.image_placement != ImagePlacement::FullPage {
        changed |= ui
            .add(
                egui::Slider::new(&mut f.image_scale, 15.0..=70.0)
                    .suffix("%")
                    .text(tr.page_image_scale),
            )
            .changed();
    }

    if f.illustration.is_some() {
        ui.small(tr.page_image_hint);
    }
    changed
}
