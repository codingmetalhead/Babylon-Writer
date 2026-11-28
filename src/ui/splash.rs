//! Pantalla de carga con el banner.

use crate::{
    assets,
    theme::{color, Palette},
    SPLASH_SIZE,
};
use eframe::egui::{
    self, pos2, vec2, Color32, Context, Frame, Rect, Sense, TextureHandle, ViewportCommand,
};

/// Duración de la pantalla de carga en segundos.
const DURATION: f64 = 2.2;

#[derive(Default)]
pub struct Splash {
    started: Option<f64>,
    banner: Option<TextureHandle>,
    last_monitor_size: Option<egui::Vec2>,
}

impl Splash {
    pub fn new(ctx: &Context) -> Self {
        Self {
            started: None,
            banner: assets::banner()
                .map(|img| ctx.load_texture("banner", img, egui::TextureOptions::LINEAR)),
            last_monitor_size: None,
        }
    }

    fn keep_centered(&mut self, ctx: &Context) {
        let monitor_size = ctx.input(|i| i.viewport().monitor_size);
        let outer_pos = ctx.input(|i| i.viewport().outer_rect.map(|r| r.min));

        let monitor_changed = monitor_size != self.last_monitor_size;
        let expected_x = monitor_size.map(|m| ((m.x - SPLASH_SIZE[0]) * 0.5).max(0.0));
        let expected_y = monitor_size.map(|m| ((m.y - SPLASH_SIZE[1]) * 0.5).max(0.0));

        let needs_recenter = monitor_changed
            || match (outer_pos, expected_x, expected_y) {
                (Some(pos), Some(ex), Some(ey)) => {
                    (pos.x - ex).abs() > 1.0 || (pos.y - ey).abs() > 1.0
                }
                (_, Some(_), Some(_)) => true,
                _ => false,
            };

        if let (Some(ex), Some(ey)) = (expected_x, expected_y) {
            if needs_recenter {
                ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(ex, ey)));
            }
        }
        self.last_monitor_size = monitor_size;
    }

    /// Dibuja la pantalla. Devuelve `true` cuando ha terminado (o al hacer clic).
    pub fn show(&mut self, ctx: &Context, theme: &Palette) -> bool {
        self.keep_centered(ctx);

        let now = ctx.input(|i| i.time);
        let started = *self.started.get_or_insert(now);
        let progress = ((now - started) / DURATION).clamp(0.0, 1.0) as f32;
        let mut skip = false;

        egui::CentralPanel::default()
            .frame(Frame::NONE)
            .show(ctx, |ui| {
                let area = ui.max_rect();
                skip = ui
                    .interact(area, ui.id().with("splash"), Sense::click())
                    .clicked();

                let mut bottom = area.center().y;
                if let Some(tex) = &self.banner {
                    let size = tex.size_vec2();
                    let scale = (area.width() * 0.8 / size.x).min(area.height() * 0.6 / size.y);
                    let rect =
                        Rect::from_center_size(area.center() - vec2(0.0, 30.0), size * scale);
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    ui.painter().image(tex.id(), rect, uv, Color32::WHITE);
                    bottom = rect.bottom();
                }

                let width = (area.width() * 0.4).min(360.0);
                let bar = Rect::from_min_size(
                    pos2(area.center().x - width / 2.0, bottom + 28.0),
                    vec2(width, 6.0),
                );
                ui.painter().rect_filled(bar, 3.0, color(theme.active));
                let done = Rect::from_min_size(bar.min, vec2(width * progress, bar.height()));
                ui.painter().rect_filled(done, 3.0, color(theme.accent));
            });

        ctx.request_repaint();
        skip || progress >= 1.0
    }
}