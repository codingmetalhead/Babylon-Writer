use crate::settings::{Alignment, SplitLayout, WorkbenchSection};
use eframe::egui::{self, Rect, Vec2};

/// Divide un rectángulo en los paneles de la distribución elegida.
pub fn split_rects(layout: SplitLayout, rect: Rect, gap: f32) -> Vec<Rect> {
    let w = rect.width();
    let h = rect.height();
    let half_w = ((w - gap) * 0.5).max(1.0);
    let half_h = ((h - gap) * 0.5).max(1.0);
    match layout {
        SplitLayout::Single => vec![rect],
        SplitLayout::TwoVertical => vec![
            Rect::from_min_size(rect.min, Vec2::new(half_w, h)),
            Rect::from_min_size(
                egui::pos2(rect.left() + half_w + gap, rect.top()),
                Vec2::new(half_w, h),
            ),
        ],
        SplitLayout::TwoHorizontal => vec![
            Rect::from_min_size(rect.min, Vec2::new(w, half_h)),
            Rect::from_min_size(
                egui::pos2(rect.left(), rect.top() + half_h + gap),
                Vec2::new(w, half_h),
            ),
        ],
        SplitLayout::Three => vec![
            Rect::from_min_size(rect.min, Vec2::new(half_w, h)),
            Rect::from_min_size(
                egui::pos2(rect.left() + half_w + gap, rect.top()),
                Vec2::new(half_w, half_h),
            ),
            Rect::from_min_size(
                egui::pos2(rect.left() + half_w + gap, rect.top() + half_h + gap),
                Vec2::new(half_w, half_h),
            ),
        ],
        SplitLayout::Four => vec![
            Rect::from_min_size(rect.min, Vec2::new(half_w, half_h)),
            Rect::from_min_size(
                egui::pos2(rect.left() + half_w + gap, rect.top()),
                Vec2::new(half_w, half_h),
            ),
            Rect::from_min_size(
                egui::pos2(rect.left(), rect.top() + half_h + gap),
                Vec2::new(half_w, half_h),
            ),
            Rect::from_min_size(
                egui::pos2(rect.left() + half_w + gap, rect.top() + half_h + gap),
                Vec2::new(half_w, half_h),
            ),
        ],
    }
}

/// `true` si el usuario hizo clic fuera de la ventana. Ignora el primer frame
/// (el mismo clic que la abrió) y los pases repetidos del mismo frame.
pub fn close_on_click_outside(
    ctx: &egui::Context,
    id: egui::Id,
    resp: &egui::Response,
) -> bool {
    let key = id.with("outside_click_guard");
    let now = ctx.input(|i| i.time);
    let prev = ctx.data(|d| d.get_temp::<f64>(key));
    ctx.data_mut(|d| d.insert_temp(key, now));
    if prev.map_or(true, |p| now <= p) {
        return false;
    }
    resp.clicked_elsewhere()
}

/// Olvida la guarda de una ventana para que, al reabrirla, su primer frame
/// tampoco se cierre con el clic del menú.
pub fn reset_click_outside_guard(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|d| d.remove::<f64>(id.with("outside_click_guard")));
}

pub mod board;
pub mod background;
pub mod cartography;
pub mod editor;
pub mod find;
pub mod layout;
pub mod md;
pub mod menu;
pub mod notes;
pub mod overlays;
pub mod pages;
pub mod panel;
pub mod preferences;
pub mod publication;
pub mod shortcuts;
pub mod splash;
pub mod start;
pub mod status_bar;
pub mod tabs;
pub mod toolbar;
pub mod workspace;

/// Algo que se inserta en el cursor.
#[derive(Clone, Copy)]
pub enum Insert {
    Dash,
    Quotes,
    DoubleQuotes,
    Angles,
    Ellipsis,
    SceneBreak,
    PageBreak,
}

impl Insert {
    pub const ALL: [(Insert, &'static str, &'static str); 7] = [
        (Insert::Dash, "Raya de diálogo —", "Ctrl+G"),
        (Insert::Quotes, "Comillas japonesas 「」", "Ctrl+1"),
        (Insert::DoubleQuotes, "Comillas dobles 『』", "Ctrl+2"),
        (Insert::Angles, "Comillas latinas «»", "Ctrl+3"),
        (Insert::Ellipsis, "Puntos suspensivos …", "Ctrl+4"),
        (
            Insert::SceneBreak,
            "Separador de escena ◇ ◇ ◇",
            "Ctrl+Shift+Enter",
        ),
        (Insert::PageBreak, "Salto de página", "Ctrl+Enter"),
    ];
}

/// Acciones pedidas por el usuario en este frame (menú o atajos).
#[derive(Default)]
pub struct Actions {
    pub new_doc: bool,
    pub new_chapter: bool,
    pub new_character_sheet: bool,
    pub new_world_entry: bool,
    /// Nueva entrada en una categoría de texto (borradores, esquema, notas).
    pub new_entry: Option<WorkbenchSection>,
    pub open: bool,
    pub save: bool,
    pub save_as: bool,
    pub export: bool,
    pub toggle_focus: bool,
    /// Mostrar/ocultar la rejilla con todas las páginas.
    pub toggle_pages: bool,
    pub undo: bool,
    pub redo: bool,
    pub zoom_step: i32,
    pub align: Option<Alignment>,
    pub insert: Option<Insert>,
    /// Abrir o enfocar el panel de buscar y reemplazar (Ctrl+H).
    pub find_replace: bool,
}