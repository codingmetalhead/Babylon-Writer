//! Aviso de proyecto vacío, modo concentración y banner de actualización.

use crate::{
    settings::ViewSettings,
    theme::{color, Palette},
    update::{self, ReleaseNotice},
};
use eframe::egui::{self, Align2, Context, Frame, Id, Margin, Order, Stroke};

pub fn empty_project(ctx: &Context, theme: &Palette, view: &ViewSettings) {
    let tr = view.language.tr();
    egui::CentralPanel::default()
        .frame(Frame::new().fill(color(theme.background)))
        .show(ctx, |ui| {
            ui.centered_and_justified(|ui| {
                ui.label(
                    egui::RichText::new(tr.empty_project_hint)
                        .size(14.0)
                        .color(color(theme.muted)),
                );
            });
        });
}

pub fn exit_focus(ctx: &Context, view: &mut ViewSettings) {
    let theme = view.theme;
    let tr = view.language.tr();
    egui::Window::new("salir_concentracion")
        .title_bar(false)
        .resizable(false)
        .collapsible(false)
        .anchor(Align2::RIGHT_TOP, egui::vec2(-16.0, 16.0))
        .frame(
            Frame::new()
                .fill(color(theme.background))
                .stroke(Stroke::new(1.0_f32, color(theme.border)))
                .inner_margin(Margin::symmetric(10, 6)),
        )
        .show(ctx, |ui| {
            if ui.button(tr.exit_focus_btn).clicked() {
                view.focus_mode = false;
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
            }
        });
}

/// Aviso discreto si hay una versión más nueva en GitHub Releases.
pub fn update_banner(
    ctx: &Context,
    view: &mut ViewSettings,
    notice: &mut Option<ReleaseNotice>,
) {
    if !view.check_updates || view.focus_mode {
        return;
    }
    let Some(info) = notice.clone() else {
        return;
    };
    let theme = view.theme;
    let tr = view.language.tr();
    let msg = tr.update_available.replace("{}", &info.version);
    let mut dismiss = false;
    egui::Area::new(Id::new("update_banner"))
        .anchor(Align2::CENTER_TOP, [0.0, 12.0])
        .order(Order::Foreground)
        .show(ctx, |ui| {
            Frame::new()
                .fill(color(theme.card))
                .stroke(Stroke::new(1.0_f32, color(theme.border)))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(msg)
                                .color(color(theme.text)),
                        );
                        if ui.button(tr.update_download).clicked() {
                            update::open_url(&info.html_url);
                        }
                        if ui.button(tr.update_ignore).clicked() {
                            view.ignored_update = Some(info.version.clone());
                            let _ = view.save_preferences();
                            dismiss = true;
                        }
                    });
                });
        });
    if dismiss {
        *notice = None;
    }
}