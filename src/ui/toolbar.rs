//! Toolbar vertical izquierdo: elige entre el espacio de trabajo y la pizarra.

use crate::{
    i18n::Language,
    settings::{ViewMode, ViewSettings},
    theme::color,
};
use eframe::egui::{
    self, Color32, Context, Frame, Margin, Pos2, Rect, Sense, Shape, Stroke, Vec2,
};

const WIDTH: f32 = 50.0;
const BUTTON: f32 = 36.0;

fn workspace_tip(lang: Language) -> &'static str {
    match lang {
        Language::Spanish => "Espacio de trabajo",
        Language::English => "Workspace",
        Language::Portuguese => "Espaço de trabalho",
    }
}

fn board_tip(lang: Language) -> &'static str {
    match lang {
        Language::Spanish => "Pizarra",
        Language::English => "Board",
        Language::Portuguese => "Quadro",
    }
}

fn preview_tip(lang: Language) -> &'static str {
    match lang {
        Language::Spanish => "Previsualizar publicación",
        Language::English => "Preview publication",
        Language::Portuguese => "Pré-visualizar publicação",
    }
}

fn cartography_tip(lang: Language) -> &'static str {
    match lang {
        Language::Spanish => "Cartografía",
        Language::English => "Cartography",
        Language::Portuguese => "Cartografia",
    }
}

fn settings_tip(lang: Language) -> &'static str {
    match lang {
        Language::Spanish => "Ajustes",
        Language::English => "Settings",
        Language::Portuguese => "Configurações",
    }
}

pub fn show(ctx: &Context, view: &mut ViewSettings) {
    let lang = view.language;
    let theme = view.theme;
    let bg = crate::theme::color_a(theme.tab_bar, view.chrome_alpha());

    egui::SidePanel::left("view_toolbar")
        .exact_width(WIDTH)
        .resizable(false)
        .frame(Frame::new().fill(bg).inner_margin(Margin::symmetric(7, 10)))
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;

            ui.vertical_centered(|ui| {
                view_button(ui, view, ViewMode::Workspace, workspace_tip(lang));
                view_button(ui, view, ViewMode::Board, board_tip(lang));
                ui.add_space(6.0);
                view_button(ui, view, ViewMode::Preview, preview_tip(lang));
                view_button(ui, view, ViewMode::Cartography, cartography_tip(lang));
                #[cfg(all(feature = "ai-assistant", not(target_arch = "wasm32")))]
                crate::ai::toolbar_button(ui, view);
            });

            // La tuerca queda anclada abajo del todo, sobre el riel izquierdo.
            ui.with_layout(egui::Layout::bottom_up(egui::Align::Center), |ui| {
                settings_button(ui, view, settings_tip(lang));
            });
        });
}

fn settings_button(ui: &mut egui::Ui, view: &mut ViewSettings, tip: &str) {
    let theme = view.theme;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(BUTTON), Sense::click());
    let hovered = resp.hovered();
    if hovered {
        ui.painter().rect_filled(rect, 8.0, color(theme.active));
    }
    let icon_color = if hovered {
        color(theme.text)
    } else {
        color(theme.muted)
    };
    draw_gear_icon(ui.painter(), rect.center(), icon_color);
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.on_hover_text(tip).clicked() {
        view.show_settings = true;
    }
}

/// Engranaje de ocho dientes con eje hueco.
fn draw_gear_icon(painter: &egui::Painter, center: Pos2, icon_color: Color32) {
    let r_out = 7.6_f32;
    let r_in = 4.4_f32;
    let stroke = Stroke::new(1.3_f32, icon_color);
    for i in 0..8 {
        let a = i as f32 * std::f32::consts::TAU / 8.0;
        let (s, c) = a.sin_cos();
        painter.line_segment(
            [
                Pos2::new(center.x + c * (r_out - 0.6), center.y + s * (r_out - 0.6)),
                Pos2::new(center.x + c * (r_out + 2.1), center.y + s * (r_out + 2.1)),
            ],
            stroke,
        );
    }
    painter.circle_stroke(center, r_out, stroke);
    painter.circle_stroke(center, r_in, stroke);
}

fn view_button(ui: &mut egui::Ui, view: &mut ViewSettings, mode: ViewMode, tip: &str) {
    let theme = view.theme;
    let selected = view.view_mode == mode;

    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(BUTTON), Sense::click());
    let hovered = resp.hovered();

    let fill = if selected {
        color(theme.accent)
    } else if hovered {
        color(theme.active)
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 8.0, fill);
    }

    let icon_color = if selected {
        Color32::WHITE
    } else if hovered {
        color(theme.text)
    } else {
        color(theme.muted)
    };
    match mode {
        ViewMode::Workspace => draw_workspace_icon(ui.painter(), rect.center(), icon_color),
        ViewMode::Board => draw_board_icon(ui.painter(), rect.center(), icon_color),
        ViewMode::Preview | ViewMode::Pages => {
            draw_publication_icon(ui.painter(), rect.center(), icon_color)
        }
        ViewMode::Cartography => draw_cartography_icon(ui.painter(), rect.center(), icon_color),
    }

    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    if resp.on_hover_text(tip).clicked() {
        view.view_mode = mode;
    }
}

/// Hoja de papel con renglones y esquina superior derecha doblada.
fn draw_workspace_icon(painter: &egui::Painter, center: Pos2, icon_color: Color32) {
    let rect = Rect::from_center_size(center + Vec2::new(0.0, 0.5), Vec2::new(15.0, 18.0));
    let fold = 4.0;
    let outline = Stroke::new(1.5_f32, icon_color);

    let top_right_notch = Pos2::new(rect.right() - fold, rect.top());
    let top_right_fold = Pos2::new(rect.right(), rect.top() + fold);
    painter.add(Shape::closed_line(
        vec![
            rect.left_top(),
            top_right_notch,
            top_right_fold,
            rect.right_bottom(),
            rect.left_bottom(),
        ],
        outline,
    ));
    painter.line_segment(
        [top_right_notch, Pos2::new(top_right_notch.x, top_right_fold.y)],
        Stroke::new(1.1_f32, icon_color),
    );
    painter.line_segment(
        [Pos2::new(top_right_notch.x, top_right_fold.y), top_right_fold],
        Stroke::new(1.1_f32, icon_color),
    );

    let line_stroke = Stroke::new(1.25_f32, icon_color);
    for (i, frac) in [0.65_f32, 0.90, 0.52].iter().enumerate() {
        let y = rect.top() + 7.5 + i as f32 * 3.5;
        painter.line_segment(
            [
                Pos2::new(rect.left() + 3.5, y),
                Pos2::new(rect.left() + 3.5 + (rect.width() - 7.0) * frac, y),
            ],
            line_stroke,
        );
    }
}

/// Cubo isométrico con trazo definido y cara superior sutil.
fn draw_board_icon(painter: &egui::Painter, center: Pos2, icon_color: Color32) {
    let s = 7.6;
    let top = Pos2::new(center.x, center.y - s);
    let right = Pos2::new(center.x + s * 0.9, center.y - s * 0.45);
    let bottom = Pos2::new(center.x, center.y + s * 0.1);
    let left = Pos2::new(center.x - s * 0.9, center.y - s * 0.45);
    let lower = Pos2::new(center.x, center.y + s * 0.95);
    let lower_right = Pos2::new(center.x + s * 0.9, center.y + s * 0.4);
    let lower_left = Pos2::new(center.x - s * 0.9, center.y + s * 0.4);

    painter.add(Shape::convex_polygon(
        vec![top, right, bottom, left],
        icon_color.gamma_multiply(0.18),
        Stroke::NONE,
    ));

    let stroke = Stroke::new(1.45_f32, icon_color);
    painter.add(Shape::closed_line(vec![top, right, bottom, left], stroke));
    painter.add(Shape::closed_line(
        vec![left, lower_left, lower, bottom],
        stroke,
    ));
    painter.add(Shape::closed_line(
        vec![right, lower_right, lower, bottom],
        stroke,
    ));
}

/// Libro cerrado con una estrella/insignia en la portada.
fn draw_publication_icon(painter: &egui::Painter, center: Pos2, icon_color: Color32) {
    let rect = Rect::from_center_size(center, Vec2::new(13.0, 17.0));
    let stroke = Stroke::new(1.45_f32, icon_color);
    painter.rect_stroke(
        rect,
        1.5,
        stroke,
        egui::StrokeKind::Inside,
    );
    // Lomo.
    painter.line_segment(
        [
            Pos2::new(rect.left() + 3.0, rect.top()),
            Pos2::new(rect.left() + 3.0, rect.bottom()),
        ],
        Stroke::new(1.1_f32, icon_color.gamma_multiply(0.8)),
    );
    // Adorno de portada.
    let c = Pos2::new(rect.center().x + 1.5, rect.top() + 7.0);
    painter.circle_stroke(c, 2.6, Stroke::new(1.0_f32, icon_color));
    painter.circle_filled(c, 0.9, icon_color);
    painter.line_segment(
        [
            Pos2::new(rect.left() + 5.5, rect.bottom() - 4.0),
            Pos2::new(rect.right() - 2.5, rect.bottom() - 4.0),
        ],
        Stroke::new(1.0_f32, icon_color.gamma_multiply(0.8)),
    );
}

/// Mapa desplegado con una ruta punteada y un pequeño compás.
fn draw_cartography_icon(painter: &egui::Painter, center: Pos2, icon_color: Color32) {
    let rect = Rect::from_center_size(center, Vec2::new(18.0, 15.0));
    let stroke = Stroke::new(1.4_f32, icon_color);
    // Pergamino con los bordes ondulados.
    let points = vec![
        Pos2::new(rect.left(), rect.top() + 2.0),
        Pos2::new(rect.left() + 4.5, rect.top()),
        Pos2::new(rect.left() + 9.0, rect.top() + 2.0),
        Pos2::new(rect.right() - 4.5, rect.top()),
        Pos2::new(rect.right(), rect.top() + 2.0),
        Pos2::new(rect.right(), rect.bottom() - 2.0),
        Pos2::new(rect.right() - 4.5, rect.bottom()),
        Pos2::new(rect.right() - 9.0, rect.bottom() - 2.0),
        Pos2::new(rect.left() + 4.5, rect.bottom()),
        Pos2::new(rect.left(), rect.bottom() - 2.0),
    ];
    painter.add(Shape::closed_line(points, stroke));
    // Ruta punteada.
    for (i, t) in [0.18f32, 0.36, 0.54, 0.72].iter().enumerate() {
        let x = rect.left() + rect.width() * t;
        let y = rect.center().y + (i as f32 - 1.5) * 1.6;
        painter.circle_filled(Pos2::new(x, y), 0.9, icon_color);
    }
    // Rosa de los vientos diminuta.
    let c = Pos2::new(rect.center().x + 1.5, rect.center().y - 1.0);
    painter.circle_stroke(c, 2.4, Stroke::new(0.9_f32, icon_color));
    painter.line_segment(
        [Pos2::new(c.x, c.y - 3.0), Pos2::new(c.x, c.y + 3.0)],
        Stroke::new(0.9_f32, icon_color),
    );
    painter.line_segment(
        [Pos2::new(c.x - 3.0, c.y), Pos2::new(c.x + 3.0, c.y)],
        Stroke::new(0.9_f32, icon_color),
    );
}