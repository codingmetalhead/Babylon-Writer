use crate::settings::Alignment;
use eframe::egui::Color32;

pub mod editor;
pub mod layout;
pub mod menu;
pub mod panel;
pub mod shortcuts;
pub mod status_bar;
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
    pub open: bool,
    pub save: bool,
    pub save_as: bool,
    pub export: bool,
    pub toggle_focus: bool,
    pub zoom_step: i32,
    pub align: Option<Alignment>,
    pub insert: Option<Insert>,
}

/// Fondo oscuro semitransparente de las barras superior e inferior.
pub fn bar_fill() -> Color32 {
    Color32::from_black_alpha(90)
}