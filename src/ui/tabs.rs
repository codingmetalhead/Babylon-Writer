//! Barra de pestañas abiertas.

use crate::{
    app::NovelEditor,
    settings::{OpenTab, WorkbenchSection},
    theme::color,
    ui::workspace::open_and_focus_tab,
};
use eframe::egui::{self, Align2, Color32, Frame, Margin, Stroke};

impl NovelEditor {
    fn tab_label(&self, tab: OpenTab) -> String {
        match tab.section {
            WorkbenchSection::Story => self
                .view
                .chapters
                .get(tab.index)
                .map(|c| format!("📄 {}", c.display_name()))
                .unwrap_or_else(|| format!("📄 Chapter {}", tab.index + 1)),
            WorkbenchSection::Characters => self
                .view
                .characters
                .get(tab.index)
                .map(|c| format!("🪪 {}", c.display_name()))
                .unwrap_or_else(|| format!("🪪 Character {}", tab.index + 1)),
            WorkbenchSection::Worldbuilding => self
                .view
                .worldbuilding
                .get(tab.index)
                .map(|c| format!("🌍 {}", c.display_name()))
                .unwrap_or_else(|| format!("🌍 World {}", tab.index + 1)),
        }
    }

    pub(crate) fn show_tabs_bar(&mut self, ctx: &egui::Context) {
        if self.view.open_tabs.is_empty() {
            return;
        }

        let mut select_tab: Option<OpenTab> = None;
        let mut close_tab_pos: Option<usize> = None;

        let theme = self.view.theme;
        egui::TopBottomPanel::top("editor_tabs_bar")
            .exact_height(30.0)
            .frame(
                Frame::new()
                    .fill(color(theme.tab_bar))
                    .inner_margin(Margin::symmetric(6, 3)),
            )
            .show(ctx, |ui| {
                ui.painter()
                    .rect_filled(ui.max_rect(), 0.0, color(theme.tab_bar));
                egui::ScrollArea::horizontal()
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (pos, tab) in self.view.open_tabs.iter().copied().enumerate() {
                                let is_active = self.view.active_section == Some(tab.section)
                                    && self.view.active_index == Some(tab.index);

                                let label_txt = self.tab_label(tab);
                                let galley = ui.painter().layout_no_wrap(
                                    label_txt.clone(),
                                    egui::FontId::proportional(12.0),
                                    color(theme.text),
                                );
                                let tab_w = (galley.size().x + 34.0).clamp(90.0, 210.0);
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(tab_w, 24.0),
                                    egui::Sense::click(),
                                );

                                let fill = if is_active {
                                    color(theme.active)
                                } else if resp.hovered() {
                                    color(theme.active).gamma_multiply(0.6)
                                } else {
                                    Color32::TRANSPARENT
                                };
                                ui.painter().rect_filled(rect, 4.0, fill);
                                if is_active {
                                    ui.painter().line_segment(
                                        [
                                            egui::pos2(rect.left() + 4.0, rect.bottom() - 1.0),
                                            egui::pos2(rect.right() - 4.0, rect.bottom() - 1.0),
                                        ],
                                        Stroke::new(2.0_f32, color(theme.accent)),
                                    );
                                }

                                ui.painter().text(
                                    egui::pos2(rect.left() + 8.0, rect.center().y),
                                    Align2::LEFT_CENTER,
                                    label_txt,
                                    egui::FontId::proportional(12.0),
                                    if is_active {
                                        color(theme.text)
                                    } else {
                                        color(theme.muted)
                                    },
                                );

                                let close_rect = egui::Rect::from_center_size(
                                    egui::pos2(rect.right() - 12.0, rect.center().y),
                                    egui::vec2(14.0, 14.0),
                                );
                                let close_hovered = ui
                                    .input(|i| i.pointer.hover_pos())
                                    .is_some_and(|p| close_rect.contains(p));
                                ui.painter().text(
                                    close_rect.center(),
                                    Align2::CENTER_CENTER,
                                    "×",
                                    egui::FontId::proportional(12.5),
                                    if close_hovered {
                                        color(theme.text)
                                    } else {
                                        color(theme.muted)
                                    },
                                );

                                if resp.clicked() {
                                    if close_hovered {
                                        close_tab_pos = Some(pos);
                                    } else if !is_active {
                                        select_tab = Some(tab);
                                    }
                                }
                            }
                        });
                    });
            });

        if let Some(tab) = select_tab {
            self.save_active_item();
            open_and_focus_tab(tab.section, tab.index, &mut self.doc, &mut self.view);
        }

        if let Some(pos) = close_tab_pos {
            self.save_active_item();
            let closed = self.view.open_tabs.remove(pos);
            let was_active = self.view.active_section == Some(closed.section)
                && self.view.active_index == Some(closed.index);

            if was_active {
                if let Some(next_tab) = self
                    .view
                    .open_tabs
                    .get(pos.min(self.view.open_tabs.len().saturating_sub(1)))
                    .copied()
                {
                    open_and_focus_tab(
                        next_tab.section,
                        next_tab.index,
                        &mut self.doc,
                        &mut self.view,
                    );
                } else {
                    self.view.active_section = None;
                    self.view.active_index = None;
                    self.view.has_pages = false;
                    self.doc.text.clear();
                    self.doc.format.header.clear();
                }
            }
        }
    }
}
