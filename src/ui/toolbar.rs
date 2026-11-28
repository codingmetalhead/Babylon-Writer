//! Toolbar vertical izquierdo: elige entre el espacio de trabajo y la torre 3D,
//! y controla la visibilidad o modo flotante de los paneles laterales.

use crate::{
    i18n::Language,
    settings::{ViewMode, ViewSettings},
    theme::color,
};
use eframe::egui::{
    self, Color32, Context, Frame, Margin, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2,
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

fn tower_tip(lang: Language) -> &'static str {
    match lang {
        Language::Spanish => "Pizarra",
        Language::English => "Board",
        Language::Portuguese => "Quadro",
    }
}

fn panel_tip(lang: Language, side: PanelSide) -> &'static str {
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

pub fn show(ctx: &Context, view: &mut ViewSettings) {
    let lang = view.language;
    let theme = view.theme;
    let bg = color(theme.tab_bar);

    egui::SidePanel::left("view_toolbar")
        .exact_width(WIDTH)
        .resizable(false)
        .frame(Frame::new().fill(bg).inner_margin(Margin::symmetric(7, 10)))
        .show(ctx, |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0.0, bg);
            ui.spacing_mut().item_spacing.y = 8.0;

            ui.vertical_centered(|ui| {
                view_button(ui, view, ViewMode::Workspace, workspace_tip(lang));
                view_button(ui, view, ViewMode::Tower, tower_tip(lang));

                ui.add_space(4.0);
                ui.separator();
                ui.add_space(4.0);

                panel_button(ui, view, PanelSide::Left, lang);
                panel_button(ui, view, PanelSide::Right, lang);
            });
        });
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
        ViewMode::Tower => draw_tower_icon(ui.painter(), rect.center(), icon_color),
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

    // Contorno con esquina superior derecha recortada/doblada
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
fn draw_tower_icon(painter: &egui::Painter, center: Pos2, icon_color: Color32) {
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

#[derive(Clone, Copy)]
enum PanelSide {
    Left,
    Right,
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

    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(BUTTON), Sense::click());
    let hovered = resp.hovered();
    let fill = if visible {
        color(theme.active)
    } else if hovered {
        color(theme.active).gamma_multiply(0.5)
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 8.0, fill);
    }

    let icon_color = if visible || hovered {
        color(theme.text)
    } else {
        color(theme.muted)
    };
    let icon = Rect::from_center_size(rect.center(), Vec2::new(17.0, 15.0));
    ui.painter().rect_stroke(
        icon,
        2.0,
        Stroke::new(1.4_f32, icon_color),
        StrokeKind::Inside,
    );
    let filled = match side {
        PanelSide::Left => Rect::from_min_max(icon.min, Pos2::new(icon.center().x, icon.max.y)),
        PanelSide::Right => Rect::from_min_max(Pos2::new(icon.center().x, icon.min.y), icon.max),
    };
    if visible {
        ui.painter().rect_filled(filled.shrink(1.5), 1.5, icon_color);
    }
    if floating {
        ui.painter().circle_filled(
            Pos2::new(icon.right() - 1.0, icon.top() + 1.0),
            2.6,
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
    if resp.secondary_clicked() {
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