use crate::{i18n::Language, theme::{FramePace, Palette}};
use egui_remixicon::icons;
use eframe::egui::{pos2, vec2, Color32, FontFamily, FontId, Modifiers, Pos2, Vec2};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// Píxeles por milímetro a zoom 100 % (96 dpi).
pub const PX_PER_MM: f32 = 96.0 / 25.4;

/// Tamaños de hoja predefinidos: (nombre, ancho mm, alto mm).
pub const PAGE_PRESETS: &[(&str, f32, f32)] = &[
    ("Bunko (A6)", 105.0, 148.0),
    ("Tankōbon (B6)", 128.0, 182.0),
    ("A5", 148.0, 210.0),
    ("A4", 210.0, 297.0),
    ("Carta", 215.9, 279.4),
];

fn installer_language_override() -> Option<Language> {
    let local_app_data = std::env::var_os("LOCALAPPDATA")?;
    let path = PathBuf::from(local_app_data)
        .join(crate::channel::DATA_DIR)
        .join("installer_language.txt");
    let raw = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    match raw.trim().to_ascii_lowercase().as_str() {
        "spanish" | "es" => Some(Language::Spanish),
        "portuguese" | "pt" => Some(Language::Portuguese),
        "english" | "en" => Some(Language::English),
        _ => None,
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum StartScreen {
    Home,
    NewTemplate,
    NameProject,
    Editor,
}

/// Vista principal del editor, elegida en el toolbar vertical.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ViewMode {
    /// Espacio de trabajo con la hoja de papel y el workbench.
    Workspace,
    /// Pizarra 3D con los papeles del proyecto y sus hilos.
    Board,
    /// Vista previa de publicación: portada, índice, capítulos y contraportada.
    Preview,
    /// Rejilla con todas las páginas del documento en orden de lectura.
    Pages,
    /// Editor de mapas de fantasía sobre pergamino.
    Cartography,
}

impl ViewMode {
    /// Modos que solo muestran el libro y no permiten editar la hoja.
    pub fn is_reader(self) -> bool {
        matches!(self, Self::Preview | Self::Pages)
    }
}

/// Distribución de la zona de edición: una o varias páginas a la vez.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SplitLayout {
    Single,
    TwoVertical,
    TwoHorizontal,
    Three,
    Four,
}

impl SplitLayout {
    pub const ALL: [SplitLayout; 5] = [
        Self::Single,
        Self::TwoVertical,
        Self::TwoHorizontal,
        Self::Three,
        Self::Four,
    ];

    pub fn count(self) -> usize {
        match self {
            Self::Single => 1,
            Self::TwoVertical | Self::TwoHorizontal => 2,
            Self::Three => 3,
            Self::Four => 4,
        }
    }

    pub fn name(self, lang: Language) -> &'static str {
        lang.split_name(self)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum WorkbenchSection {
    Story,
    Characters,
    Worldbuilding,
    Drafts,
    Outline,
    Notes,
    Resources,
}

/// Categorías disponibles para añadir al workbench, en el orden del menú.
pub const CREATABLE_SECTIONS: [WorkbenchSection; 7] = [
    WorkbenchSection::Story,
    WorkbenchSection::Characters,
    WorkbenchSection::Worldbuilding,
    WorkbenchSection::Drafts,
    WorkbenchSection::Outline,
    WorkbenchSection::Notes,
    WorkbenchSection::Resources,
];

/// Categorías por defecto de un proyecto nuevo completo.
pub fn default_categories() -> Vec<WorkbenchSection> {
    CREATABLE_SECTIONS.to_vec()
}

/// Categorías de los proyectos antiguos que aún no guardaban la lista.
/// Ahora todas las categorías están siempre visibles.
pub fn legacy_categories() -> Vec<WorkbenchSection> {
    CREATABLE_SECTIONS.to_vec()
}

impl WorkbenchSection {
    /// Icono de la categoría: cabeceras del workbench, pestañas y pizarra.
    pub fn icon(self) -> &'static str {
        match self {
            Self::Story => icons::BOOK_OPEN_LINE,
            Self::Characters => icons::USER_3_LINE,
            Self::Worldbuilding => icons::MAP_LINE,
            Self::Drafts => icons::DRAFT_LINE,
            Self::Outline => icons::LIST_CHECK,
            Self::Notes => icons::STICKY_NOTE_LINE,
            Self::Resources => icons::FOLDER_OPEN_LINE,
        }
    }

    /// Icono de los elementos que viven dentro de la categoría.
    pub fn item_icon(self) -> &'static str {
        match self {
            Self::Story => icons::FILE_EDIT_LINE,
            Self::Characters => icons::ID_CARD_LINE,
            Self::Worldbuilding => icons::EARTH_LINE,
            Self::Drafts => icons::EDIT_LINE,
            Self::Outline => icons::LIST_UNORDERED,
            Self::Notes => icons::STICKY_NOTE_LINE,
            Self::Resources => icons::FILE_LINE,
        }
    }

    /// Categorías cuyos ítems son `WorkbenchEntry` (texto libre con título).
    pub fn is_entry(self) -> bool {
        matches!(
            self,
            Self::Characters
                | Self::Worldbuilding
                | Self::Drafts
                | Self::Outline
                | Self::Notes
        )
    }

    /// Índice estable para arrays de estado (por ejemplo, el plegado).
    pub fn idx(self) -> usize {
        match self {
            Self::Story => 0,
            Self::Characters => 1,
            Self::Worldbuilding => 2,
            Self::Drafts => 3,
            Self::Outline => 4,
            Self::Notes => 5,
            Self::Resources => 6,
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ResourceItem {
    pub title: String,
    pub file_name: String,
    pub is_image: bool,
    /// Estantería dentro de la categoría. `None` = a la vista.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shelf: Option<String>,
}

impl ResourceItem {
    pub fn new(title: String, file_name: String, is_image: bool) -> Self {
        Self {
            title,
            file_name,
            is_image,
            shelf: None,
        }
    }

    pub fn display_name(&self) -> String {
        let clean = self.title.trim();
        if clean.is_empty() {
            self.file_name.clone()
        } else {
            clean.to_owned()
        }
    }

    /// Icono según el tipo de archivo del recurso.
    pub fn icon(&self) -> &'static str {
        if self.is_image {
            return icons::FILE_IMAGE_LINE;
        }
        match Path::new(&self.file_name)
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref()
        {
            Some("pdf") => icons::FILE_PDF_LINE,
            Some("txt" | "md" | "markdown") => icons::FILE_TEXT_LINE,
            Some("doc" | "docx" | "odt" | "rtf") => icons::FILE_WORD_LINE,
            _ => icons::FILE_LINE,
        }
    }

    pub fn markdown_link(&self) -> String {
        let label = self.display_name().replace(']', "\\]");
        format!("![{label}](resources/{})", self.file_name)
    }

    pub fn is_supported_image_path(path: &Path) -> bool {
        path.extension()
            .and_then(|e| e.to_str())
            .is_some_and(|ext| {
                matches!(
                    ext.to_ascii_lowercase().as_str(),
                    "png" | "jpg" | "jpeg" | "webp"
                )
            })
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OpenTab {
    pub section: WorkbenchSection,
    pub index: usize,
}

/// Tipo de un ítem de la categoría Historia. Solo los capítulos se numeran.
/// Los proyectos antiguos no guardan el tipo: `#[serde(default)]` los carga como `Chapter`.
#[derive(Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ChapterKind {
    Prologue,
    #[default]
    Chapter,
    Epilogue,
}

impl ChapterKind {
    pub const ALL: [ChapterKind; 3] = [Self::Prologue, Self::Chapter, Self::Epilogue];

    pub fn label(self, lang: Language) -> &'static str {
        match (self, lang) {
            (Self::Chapter, l) => l.chapter_label(),
            (Self::Prologue, Language::Spanish) => "Prólogo",
            (Self::Prologue, Language::English) => "Prologue",
            (Self::Prologue, Language::Portuguese) => "Prólogo",
            (Self::Epilogue, Language::Spanish) => "Epílogo",
            (Self::Epilogue, Language::English) => "Epilogue",
            (Self::Epilogue, Language::Portuguese) => "Epílogo",
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ChapterItem {
    /// Número de capítulo (solo significativo si `kind == Chapter`; 0 en los demás).
    pub index: usize,
    pub title: String,
    pub text: String,
    #[serde(default)]
    pub kind: ChapterKind,
    /// Formato propio del archivo. `None` hereda el formato del proyecto.
    #[serde(default)]
    pub format: Option<PageFormat>,
    /// Estantería dentro de la categoría. `None` = a la vista, sin estantería.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shelf: Option<String>,
}

impl ChapterItem {
    #[allow(dead_code)]
    pub fn new(index: usize, title: String, text: String) -> Self {
        Self {
            index,
            title,
            text,
            kind: ChapterKind::Chapter,
            format: None,
            shelf: None,
        }
    }

    pub fn new_with_kind(index: usize, kind: ChapterKind, title: String, text: String) -> Self {
        Self {
            index,
            title,
            text,
            kind,
            format: None,
            shelf: None,
        }
    }

    pub fn display_name(&self, lang: Language) -> String {
        let clean = self.title.trim();
        let label = self.kind.label(lang);
        match (self.kind, clean.is_empty()) {
            (ChapterKind::Chapter, true) => format!("{label} {}", self.index),
            (ChapterKind::Chapter, false) => format!("{label} {} : {clean}", self.index),
            (_, true) => label.to_owned(),
            (_, false) => format!("{label} : {clean}"),
        }
    }

    pub fn set_from_input(&mut self, raw: &str) {
        let trimmed = raw.trim();
        let prefix = format!("Chapter {} :", self.index);
        if let Some(rest) = trimmed.strip_prefix(&prefix) {
            self.title = rest.trim().to_owned();
        } else if let Some((_, after_colon)) = trimmed.split_once(':') {
            self.title = after_colon.trim().to_owned();
        } else {
            self.title = trimmed.to_owned();
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct WorkbenchEntry {
    pub index: usize,
    pub label_prefix: String,
    pub title: String,
    pub text: String,
    /// Formato propio del archivo. `None` hereda el formato del proyecto.
    #[serde(default)]
    pub format: Option<PageFormat>,
    /// Estantería dentro de la categoría. `None` = a la vista, sin estantería.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shelf: Option<String>,
}

impl WorkbenchEntry {
    pub fn new(index: usize, label_prefix: &str, title: String, text: String) -> Self {
        Self {
            index,
            label_prefix: label_prefix.to_owned(),
            title,
            text,
            format: None,
            shelf: None,
        }
    }

    pub fn display_name(&self, lang: Language) -> String {
        let clean = self.title.trim();
        let label = match self.label_prefix.as_str() {
            "Character" | "Personaje" | "Personagem" => lang.character_label(),
            "Entry" | "Entrada" => lang.entry_label(),
            "Resource" | "Recurso" => lang.resource_label(),
            other => other,
        };
        if clean.is_empty() {
            format!("{label} {}", self.index)
        } else {
            format!("{label} {} : {clean}", self.index)
        }
    }

    pub fn set_from_input(&mut self, raw: &str) {
        let trimmed = raw.trim();
        let prefix = format!("{} {} :", self.label_prefix, self.index);
        if let Some(rest) = trimmed.strip_prefix(&prefix) {
            self.title = rest.trim().to_owned();
        } else if let Some((_, after_colon)) = trimmed.split_once(':') {
            self.title = after_colon.trim().to_owned();
        } else {
            self.title = trimmed.to_owned();
        }
    }
}

/// Nota adhesiva 3D anclada a un punto de la hoja.
#[derive(Clone, Serialize, Deserialize)]
pub struct StickyNote {
    pub id: u64,
    /// Comentario editable del usuario.
    pub text: String,
    /// Texto seleccionado al crear un comentario (vacío en notas normales).
    #[serde(default)]
    pub quote: String,
    /// Rango de caracteres del texto comentado (para subrayarlo).
    #[serde(default)]
    pub sel_start: usize,
    #[serde(default)]
    pub sel_end: usize,
    /// Fecha de creación en segundos Unix (0 si es desconocida).
    #[serde(default)]
    pub created_at: i64,
    /// Índice de color en la paleta de notas.
    pub color: u8,
    /// Página del ítem donde está pegada.
    pub page: usize,
    /// Ítem al que pertenece (categoría e índice dentro de ella).
    #[serde(default)]
    pub section: Option<WorkbenchSection>,
    #[serde(default)]
    pub index: Option<usize>,
    /// Posición normalizada (0..1) del ancla dentro de la hoja.
    pub x: f32,
    pub y: f32,
    /// Si el usuario movió el papelito, su posición guardada (relativa a la hoja).
    #[serde(default)]
    pub note_pos: bool,
    #[serde(default)]
    pub note_x: f32,
    #[serde(default)]
    pub note_y: f32,
    /// Profundidad: a mayor valor, más al frente.
    pub depth: f32,
    /// Nota general del archivo (sin cita; se muestra arriba en el panel de notas).
    #[serde(default)]
    pub general: bool,
}

impl StickyNote {
    pub fn belongs_to(&self, section: Option<WorkbenchSection>, index: Option<usize>) -> bool {
        self.section == section && self.index == index
    }
}

/// Elemento enviado a la papelera.
#[derive(Clone, Serialize, Deserialize)]
pub enum TrashedItem {
    Chapter(ChapterItem),
    Character(WorkbenchEntry),
    World(WorkbenchEntry),
    Draft(WorkbenchEntry),
    Outline(WorkbenchEntry),
    Note(WorkbenchEntry),
    Resource(ResourceItem),
    Map(crate::cartography::MapEntry),
}

impl TrashedItem {
    pub fn display_name(&self, lang: Language) -> String {
        match self {
            Self::Chapter(c) => format!(
                "{} {}",
                WorkbenchSection::Story.item_icon(),
                c.display_name(lang)
            ),
            Self::Character(e) => format!(
                "{} {}",
                WorkbenchSection::Characters.item_icon(),
                e.display_name(lang)
            ),
            Self::World(e) => format!(
                "{} {}",
                WorkbenchSection::Worldbuilding.item_icon(),
                e.display_name(lang)
            ),
            Self::Draft(e) => format!(
                "{} {}",
                WorkbenchSection::Drafts.item_icon(),
                e.display_name(lang)
            ),
            Self::Outline(e) => format!(
                "{} {}",
                WorkbenchSection::Outline.item_icon(),
                e.display_name(lang)
            ),
            Self::Note(e) => format!(
                "{} {}",
                WorkbenchSection::Notes.item_icon(),
                e.display_name(lang)
            ),
            Self::Resource(r) => format!(
                "{} {}",
                WorkbenchSection::Resources.item_icon(),
                r.display_name()
            ),
            Self::Map(m) => format!("🗺 {}", m.title),
        }
    }
}

/// Categoría del workbench a la que pertenece la selección múltiple.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SelectionCategory {
    Story,
    Characters,
    Worldbuilding,
    Drafts,
    Outline,
    Notes,
    Resources,
    Trash,
}

impl SelectionCategory {
    pub fn from_section(section: WorkbenchSection) -> Self {
        match section {
            WorkbenchSection::Story => Self::Story,
            WorkbenchSection::Characters => Self::Characters,
            WorkbenchSection::Worldbuilding => Self::Worldbuilding,
            WorkbenchSection::Drafts => Self::Drafts,
            WorkbenchSection::Outline => Self::Outline,
            WorkbenchSection::Notes => Self::Notes,
            WorkbenchSection::Resources => Self::Resources,
        }
    }

    pub fn section(self) -> Option<WorkbenchSection> {
        match self {
            Self::Story => Some(WorkbenchSection::Story),
            Self::Characters => Some(WorkbenchSection::Characters),
            Self::Worldbuilding => Some(WorkbenchSection::Worldbuilding),
            Self::Drafts => Some(WorkbenchSection::Drafts),
            Self::Outline => Some(WorkbenchSection::Outline),
            Self::Notes => Some(WorkbenchSection::Notes),
            Self::Resources => Some(WorkbenchSection::Resources),
            Self::Trash => None,
        }
    }
}

/// Un elemento seleccionable del explorador: una entrada de una categoría o un mapa
/// (los mapas viven dentro de Mundo junto a las entradas).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum SelItem {
    Entry(usize),
    Map(usize),
}

/// Selección múltiple del workbench. Solo puede haber ítems de UNA categoría a la vez:
/// al pulsar en otra categoría, la selección anterior se descarta.
#[derive(Clone, Default)]
pub struct Selection {
    category: Option<SelectionCategory>,
    items: BTreeSet<SelItem>,
    anchor: Option<SelItem>,
}

impl Selection {
    pub fn clear(&mut self) {
        self.category = None;
        self.items.clear();
        self.anchor = None;
    }

    pub fn category(&self) -> Option<SelectionCategory> {
        if self.items.is_empty() {
            None
        } else {
            self.category
        }
    }

    /// ¿La selección actual (no vacía) pertenece a esta categoría?
    pub fn owns(&self, cat: SelectionCategory) -> bool {
        self.category == Some(cat) && !self.items.is_empty()
    }

    pub fn contains(&self, cat: SelectionCategory, idx: usize) -> bool {
        self.contains_item(cat, SelItem::Entry(idx))
    }

    pub fn contains_map(&self, cat: SelectionCategory, idx: usize) -> bool {
        self.contains_item(cat, SelItem::Map(idx))
    }

    pub fn contains_item(&self, cat: SelectionCategory, item: SelItem) -> bool {
        self.category == Some(cat) && self.items.contains(&item)
    }

    pub fn indices(&self, cat: SelectionCategory) -> Vec<usize> {
        if self.category != Some(cat) {
            return Vec::new();
        }
        self.items
            .iter()
            .filter_map(|i| match i {
                SelItem::Entry(n) => Some(*n),
                SelItem::Map(_) => None,
            })
            .collect()
    }

    pub fn map_indices(&self, cat: SelectionCategory) -> Vec<usize> {
        if self.category != Some(cat) {
            return Vec::new();
        }
        self.items
            .iter()
            .filter_map(|i| match i {
                SelItem::Map(n) => Some(*n),
                SelItem::Entry(_) => None,
            })
            .collect()
    }

    /// Cuántos elementos hay seleccionados en total (entradas + mapas).
    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn anchor(&self) -> Option<SelItem> {
        self.anchor
    }

    /// Reemplaza (o suma, con `additive`) la selección por un conjunto de filas.
    /// Se usa para la caja de selección.
    pub fn select_many(&mut self, cat: SelectionCategory, items: &[SelItem], additive: bool) {
        if !additive {
            self.items.clear();
        }
        if !items.is_empty() || !additive {
            self.category = Some(cat);
        }
        self.items.extend(items.iter().copied());
        if !additive {
            self.anchor = items.first().copied();
        } else if self.anchor.is_none() {
            self.anchor = items.first().copied();
        }
    }

    /// Clic estilo explorador: clic = solo ese; Ctrl/Cmd = alterna; Shift = rango desde el ancla
    /// (Ctrl+Shift suma el rango). `ordered` es el orden visible de las filas y `baseline` es el
    /// ítem abierto: si se empieza a multiseleccionar con Ctrl/Shift, entra como punto de partida.
    pub fn click_item(
        &mut self,
        cat: SelectionCategory,
        item: SelItem,
        mods: Modifiers,
        ordered: &[SelItem],
        baseline: Option<SelItem>,
    ) {
        let multi = mods.shift || mods.command;
        if self.category != Some(cat) || self.items.is_empty() {
            self.items.clear();
            self.anchor = None;
            self.category = Some(cat);
            if multi {
                if let Some(b) = baseline.filter(|b| ordered.contains(b)) {
                    self.items.insert(b);
                    self.anchor = Some(b);
                }
            }
        }

        if mods.shift {
            let anchor = self
                .anchor
                .filter(|a| ordered.contains(a))
                .or(baseline)
                .unwrap_or(item);
            let ai = ordered.iter().position(|x| *x == anchor);
            let bi = ordered.iter().position(|x| *x == item);
            if let (Some(ai), Some(bi)) = (ai, bi) {
                let (lo, hi) = (ai.min(bi), ai.max(bi));
                if !mods.command {
                    self.items.clear();
                }
                self.items.extend(ordered[lo..=hi].iter().copied());
                self.anchor = Some(anchor);
            } else {
                if !mods.command {
                    self.items.clear();
                }
                self.items.insert(item);
                self.anchor = Some(item);
            }
        } else if mods.command {
            if !self.items.remove(&item) {
                self.items.insert(item);
            }
            self.anchor = Some(item);
        } else {
            self.items.clear();
            self.items.insert(item);
            self.anchor = Some(item);
        }
    }

    /// Clic simple por índice (papelera y otros listados sin mapas).
    pub fn click(
        &mut self,
        cat: SelectionCategory,
        idx: usize,
        mods: Modifiers,
        baseline: Option<usize>,
    ) {
        let anchor_idx = match self.anchor {
            Some(SelItem::Entry(i)) if self.category == Some(cat) => Some(i),
            _ => None,
        };
        let hi = idx.max(anchor_idx.unwrap_or(idx));
        let ordered: Vec<SelItem> = (0..=hi).map(SelItem::Entry).collect();
        self.click_item(
            cat,
            SelItem::Entry(idx),
            mods,
            &ordered,
            baseline.map(SelItem::Entry),
        );
    }
}

pub fn character_sheet_template(index: usize, lang: Language) -> String {
    lang.character_sheet_template(index)
}

pub fn worldbuilding_template(index: usize, lang: Language) -> String {
    lang.worldbuilding_template(index)
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Alignment {
    Left,
    Center,
    Right,
    Justify,
}

impl Alignment {
    pub const ALL: [Alignment; 4] = [Self::Left, Self::Center, Self::Right, Self::Justify];

    pub fn name(self, lang: Language) -> &'static str {
        lang.alignment_name(self)
    }

    /// Marca al inicio de un párrafo que cambia solo su alineación.
    pub fn marker(self) -> &'static str {
        match self {
            Self::Left => ":i:",
            Self::Center => ":c:",
            Self::Right => ":d:",
            Self::Justify => ":j:",
        }
    }
}

/// Alineación vertical del texto dentro de cada hoja.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum VAlign {
    Top,
    Middle,
    Bottom,
}

impl VAlign {
    pub const ALL: [VAlign; 3] = [Self::Top, Self::Middle, Self::Bottom];

    pub fn name(self, lang: Language) -> &'static str {
        lang.valign_name(self)
    }
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum Paper {
    White,
    #[default]
    Cream,
    Dark,
    /// Colores elegidos en Ajustes (`paper_sheet` y `paper_ink`).
    Custom,
}

impl Paper {
    pub fn colors(self) -> (Color32, Color32) {
        // (hoja, tinta)
        match self {
            Self::White => (
                Color32::from_rgb(252, 252, 252),
                Color32::from_rgb(25, 25, 25),
            ),
            Self::Cream => (
                Color32::from_rgb(244, 236, 216),
                Color32::from_rgb(50, 40, 30),
            ),
            Self::Dark => (
                Color32::from_rgb(30, 28, 30),
                Color32::from_rgb(225, 220, 220),
            ),
            Self::Custom => (
                Color32::from_rgb(244, 236, 216),
                Color32::from_rgb(50, 40, 30),
            ),
        }
    }
}

/// Zonas de la app cuya transparencia se puede ajustar por separado.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Surface {
    Chrome,
    Panels,
    Editor,
    Cards,
    Paper,
}

/// Posición de la imagen destacada dentro de la hoja. La cuadrícula del panel
/// ofrece las nueve anclas clásicas (centro, cuatro lados y cuatro esquinas).
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ImagePlacement {
    /// Sin imagen destacada.
    #[default]
    None,
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    BottomRight,
    /// Portada a página completa; el texto empieza en la página siguiente.
    FullPage,
    /// Posición desconocida de una versión anterior; se trata como `Top`.
    #[serde(other)]
    Legacy,
}

impl ImagePlacement {
    pub const ALL: [Self; 10] = [
        Self::TopLeft,
        Self::Top,
        Self::TopRight,
        Self::Left,
        Self::Center,
        Self::Right,
        Self::BottomLeft,
        Self::Bottom,
        Self::BottomRight,
        Self::FullPage,
    ];

    pub fn name(self, lang: Language) -> &'static str {
        let tr = lang.tr();
        match self {
            Self::None | Self::Legacy => tr.page_image_none,
            Self::TopLeft => tr.page_image_top_left,
            Self::Top => tr.page_image_top,
            Self::TopRight => tr.page_image_top_right,
            Self::Left => tr.page_image_left,
            Self::Center => tr.page_image_center,
            Self::Right => tr.page_image_right,
            Self::BottomLeft => tr.page_image_bottom_left,
            Self::Bottom => tr.page_image_bottom,
            Self::BottomRight => tr.page_image_bottom_right,
            Self::FullPage => tr.page_image_full,
        }
    }

    /// Ocupa la hoja entera y empuja el texto a la página siguiente.
    pub fn is_full_page(self) -> bool {
        self == Self::FullPage
    }

    /// Columna (0 = izquierda, 1 = centro, 2 = derecha) y fila de la cuadrícula.
    pub fn cell(self) -> Option<(u8, u8)> {
        Some(match self {
            Self::TopLeft => (0, 0),
            Self::Top => (1, 0),
            Self::TopRight => (2, 0),
            Self::Left => (0, 1),
            Self::Center => (1, 1),
            Self::Right => (2, 1),
            Self::BottomLeft => (0, 2),
            Self::Bottom => (1, 2),
            Self::BottomRight => (2, 2),
            Self::None | Self::FullPage | Self::Legacy => return None,
        })
    }

    pub fn from_cell(col: u8, row: u8) -> Self {
        match (col, row) {
            (0, 0) => Self::TopLeft,
            (1, 0) => Self::Top,
            (2, 0) => Self::TopRight,
            (0, 1) => Self::Left,
            (1, 1) => Self::Center,
            (2, 1) => Self::Right,
            (0, 2) => Self::BottomLeft,
            (1, 2) => Self::Bottom,
            _ => Self::BottomRight,
        }
    }
}

/// Punto del texto donde se ancla la imagen: un párrafo, una línea visual y un lado.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ImageAnchor {
    /// Índice de párrafo (línea del documento) donde empieza la imagen.
    pub paragraph: usize,
    /// Fila visual dentro del párrafo, para poder bajarla en textos largos.
    pub line: usize,
    /// `true`: imagen a la derecha, texto a la izquierda. `false`: al revés.
    pub right: bool,
}

/// Formato del documento. Se guarda dentro del proyecto `.novel` (y en `<archivo>.formato.json` al abrir legacy).
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PageFormat {
    /// Imagen destacada: nombre de archivo de un recurso de tipo imagen.
    pub illustration: Option<String>,
    /// Modo de imagen: `None`, `FullPage` o un valor heredado.
    pub image_placement: ImagePlacement,
    /// Párrafo y lado donde flota la imagen, con el texto ajustado alrededor.
    pub image_anchor: Option<ImageAnchor>,
    /// Ancho de la imagen como % del ancho útil.
    pub image_scale: f32,
    // Hoja (mm)
    pub width: f32,
    pub height: f32,
    pub margin_top: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,
    pub margin_right: f32,
    // Texto (canvas y títulos de página)
    pub font: Option<String>,
    pub line_spacing: f32,
    pub letter_spacing: f32,
    pub paragraph_indent: f32, // mm, medida de la sangría de primera línea
    pub auto_indent: bool,     // si es false, la sangría solo sale al pulsar Tab
    /// Letra capital grande en la primera página. Es parte del formato de este
    /// archivo, no de la vista.
    #[serde(default)]
    pub drop_cap: bool,
    pub alignment: Alignment,
    pub valign: VAlign,
    // Zonas de la hoja: 1) cabecera/título, 2) banda bajo el título, 4) pie de página.
    pub header: String,
    pub header_align: Alignment,
    pub subtitle: String,
    pub subtitle_align: Alignment,
    pub footer: String,
    pub footer_align: Alignment,
    pub header_on_first: bool,
}

impl Default for PageFormat {
    fn default() -> Self {
        Self {
            illustration: None,
            image_placement: ImagePlacement::None,
            image_anchor: None,
            image_scale: 45.0,
            width: 148.0,
            height: 210.0,
            margin_top: 24.0,
            margin_bottom: 22.0,
            margin_left: 18.0,
            margin_right: 18.0,
            font: None,
            line_spacing: 1.5,
            letter_spacing: 0.0,
            paragraph_indent: 8.0,
            auto_indent: false,
            drop_cap: false,
            alignment: Alignment::Left,
            valign: VAlign::Top,
            header: String::new(),
            header_align: Alignment::Center,
            subtitle: String::new(),
            subtitle_align: Alignment::Center,
            footer: "{pagina}".into(),
            footer_align: Alignment::Center,
            header_on_first: true,
        }
    }
}

impl PageFormat {
    /// Fuente elegida, o la predeterminada si no existe en esta PC.
    pub fn font_id(&self, available: &[String], size: f32) -> FontId {
        let family = match &self.font {
            Some(name) if available.contains(name) => FontFamily::Name(name.as_str().into()),
            _ => FontFamily::Proportional,
        };
        FontId::new(size, family)
    }

    /// Variante negrita de la fuente elegida: busca en `fonts/` un archivo cuyo
    /// nombre empiece igual y contenga "bold" (p. ej. `Mincho-Bold.ttf`).
    /// Si no existe, usa la misma fuente.
    pub fn bold_font_id(&self, available: &[String], size: f32) -> FontId {
        if let Some(name) = &self.font {
            let base = name.to_lowercase();
            let bold = available.iter().find(|a| {
                let a = a.to_lowercase();
                a != base && a.starts_with(&base) && a.contains("bold")
            });
            if let Some(b) = bold {
                return FontId::new(size, FontFamily::Name(b.as_str().into()));
            }
        }
        self.font_id(available, size)
    }

    /// Evita márgenes que dejen la hoja sin espacio para escribir. Los
    /// tamaños de letra son fijos y no se guardan en el formato.
    pub fn sanitize(&mut self) {
        self.width = self.width.clamp(60.0, 420.0);
        self.height = self.height.clamp(80.0, 600.0);
        let max_x = (self.width - 30.0) / 2.0;
        let max_y = (self.height - 40.0) / 2.0;
        self.margin_left = self.margin_left.clamp(0.0, max_x);
        self.margin_right = self.margin_right.clamp(0.0, max_x);
        self.margin_top = self.margin_top.clamp(0.0, max_y);
        self.margin_bottom = self.margin_bottom.clamp(0.0, max_y);

        self.line_spacing = self.line_spacing.clamp(0.9, 4.0);
        self.paragraph_indent = self.paragraph_indent.clamp(0.0, 25.0);
        self.image_scale = self.image_scale.clamp(15.0, 70.0);
    }
}

/// Foto del workbench antes/después de una operación. Se usa para deshacer y
/// rehacer borrados sin depender de índices de la papelera.
#[derive(Clone)]
pub struct WorkbenchSnapshot {
    chapters: Vec<ChapterItem>,
    characters: Vec<WorkbenchEntry>,
    worldbuilding: Vec<WorkbenchEntry>,
    drafts: Vec<WorkbenchEntry>,
    outline: Vec<WorkbenchEntry>,
    notes: Vec<WorkbenchEntry>,
    /// Estanterías por categoría (incluye las vacías), en orden.
    shelves: BTreeMap<WorkbenchSection, Vec<String>>,
    categories: Vec<WorkbenchSection>,
    sticky_notes: Vec<StickyNote>,
    resources: Vec<ResourceItem>,
    trash: Vec<TrashedItem>,
    selected_resource: Option<usize>,
    selection: Selection,
    active_section: Option<WorkbenchSection>,
    active_index: Option<usize>,
    open_tabs: Vec<OpenTab>,
    pane_tabs: [Option<OpenTab>; 4],
    focused_pane: usize,
    has_pages: bool,
    workspace_empty: bool,
    text: String,
    header: String,
}

/// Ajustes de pantalla (no cambian el documento).
#[derive(Clone)]
pub struct ViewSettings {
    pub language: Language,
    pub theme: Palette,
    /// Vista activa: espacio de trabajo o pizarra 3D.
    pub view_mode: ViewMode,
    pub show_settings: bool,
    /// Fondo personalizado (imagen o GIF) y opacidad de la interfaz.
    pub background: crate::theme::Background,
    /// Hay cambios de color pendientes de guardar.
    pub theme_dirty: bool,
    /// Si es false, no se consulta GitHub por actualizaciones.
    pub check_updates: bool,
    /// Versión ignorada (sin el prefijo v) al pulsar Ignorar.
    pub ignored_update: Option<String>,
    pub font_names: Vec<String>,
    pub zoom: f32,
    /// Si es true, ajusta la hoja para ocupar casi todo el alto visible con margen.
    pub fit: bool,
    pub paper: Paper,
    /// Color de hoja personalizado (con `Paper::Custom`).
    pub paper_sheet: [u8; 3],
    /// Color del texto sobre la hoja (con `Paper::Custom`).
    pub paper_ink: [u8; 3],
    pub show_panel: bool,
    pub show_margins: bool,
    pub focus_mode: bool,
    // Panel de formato: acoplado a la derecha o flotando como ventana.
    pub panel_floating: bool,
    pub panel_pos: Pos2,
    pub panel_dragging: bool,
    pub panel_grab: Vec2,
    // Menú inicial, secciones del workbench, tabs y flujo de proyecto.
    pub start_screen: StartScreen,
    pub new_project_name: String,
    pub has_pages: bool,
    pub workspace_empty: bool,
    pub recent_files: Vec<PathBuf>,
    pub chapters: Vec<ChapterItem>,
    pub characters: Vec<WorkbenchEntry>,
    pub worldbuilding: Vec<WorkbenchEntry>,
    pub drafts: Vec<WorkbenchEntry>,
    pub outline: Vec<WorkbenchEntry>,
    pub notes: Vec<WorkbenchEntry>,
    /// Estanterías por categoría (incluye las vacías), en orden. Los ítems
    /// guardan a cuál pertenecen; esto solo conserva nombres y orden.
    pub shelves: BTreeMap<WorkbenchSection, Vec<String>>,
    /// Categorías visibles en el workbench, en su orden. La papelera siempre se muestra.
    pub categories: Vec<WorkbenchSection>,
    /// Notas adhesivas 3D ancladas a las hojas.
    pub sticky_notes: Vec<StickyNote>,
    /// Panel de notas visible.
    pub show_notes: bool,
    /// Dibujar las notas adheridas sobre la hoja.
    pub show_notes_on_page: bool,
    /// Modo de colocación: el próximo clic sobre la hoja pega una nota.
    pub notes_placing: bool,
    /// Metadatos para la vista previa de publicación / portada.
    pub book_author: String,
    pub book_synopsis: String,
    pub book_tagline: String,
    pub book_publisher: String,
    pub book_year: String,
    /// Archivo de imagen (dentro de `resources`) usado como portada.
    pub book_cover: Option<String>,
    /// Archivo de imagen usado como contraportada.
    pub book_back_cover: Option<String>,
    pub resources: Vec<ResourceItem>,
    pub selected_resource: Option<usize>,
    /// Papelera: elementos borrados que aún se pueden restaurar.
    pub trash: Vec<TrashedItem>,
    /// Historial de borrados para Ctrl+Z / Ctrl+Y (no se guarda en el .novel).
    pub undo_stack: Vec<WorkbenchSnapshot>,
    pub redo_stack: Vec<WorkbenchSnapshot>,
    /// Selección múltiple del workbench (una sola categoría a la vez).
    pub selection: Selection,
    pub active_section: Option<WorkbenchSection>,
    pub active_index: Option<usize>,
    pub open_tabs: Vec<OpenTab>,
    // Paneles divididos: una pestaña por panel y el panel que tiene el foco.
    pub split: SplitLayout,
    pub focused_pane: usize,
    pub pane_tabs: [Option<OpenTab>; 4],
    /// Zoom recordado de cada panel.
    pub pane_zoom: [f32; 4],
    /// Autoajuste (`fit`) recordado de cada panel.
    pub pane_fit: [bool; 4],
    // Panel izquierdo (workbench): visible y acoplado o flotante.
    pub show_workbench: bool,
    pub workbench_floating: bool,
    pub workbench_pos: Pos2,
    pub workbench_dragging: bool,
    pub workbench_grab: Vec2,
    /// Mostrar FPS y tiempo de maquetación en la barra de estado.
    pub show_fps: bool,
    /// Ritmo de fotogramas. Se persiste en las preferencias.
    pub frame_pace: FramePace,
    /// Colapsar las líneas vacías entre párrafos al abrir y al escribir.
    pub collapse_blank_lines: bool,
    /// Mapa de cartografía del proyecto.
    pub cartography: crate::cartography::CartographyState,
    /// Mapa abierto como vista previa en el espacio de trabajo (no cambia de pestaña).
    pub preview_map: Option<usize>,
}

impl ViewSettings {
    pub fn new(font_names: Vec<String>) -> Self {
        let prefs = crate::theme::Preferences::load();
        let initial_lang = installer_language_override().unwrap_or(prefs.language);
        let settings = Self {
            language: initial_lang,
            theme: prefs.palette,
            view_mode: ViewMode::Workspace,
            show_settings: false,
            background: prefs.background.clone(),
            theme_dirty: false,
            check_updates: prefs.check_updates,
            ignored_update: prefs.ignored_update,
            font_names,
            zoom: 1.0,
            fit: true,
            paper: prefs.paper,
            paper_sheet: prefs.paper_sheet,
            paper_ink: prefs.paper_ink,
            show_panel: true,
            show_margins: false,
            focus_mode: false,
            panel_floating: false,
            panel_pos: pos2(200.0, 120.0),
            panel_dragging: false,
            panel_grab: vec2(70.0, 11.0),
            start_screen: StartScreen::Home,
            new_project_name: String::new(),
            has_pages: true,
            workspace_empty: false,
            recent_files: Vec::new(),
            chapters: Vec::new(),
            characters: Vec::new(),
            worldbuilding: Vec::new(),
            drafts: Vec::new(),
            outline: Vec::new(),
            notes: Vec::new(),
            shelves: BTreeMap::new(),
            categories: legacy_categories(),
            sticky_notes: Vec::new(),
            show_notes: false,
            show_notes_on_page: true,
            notes_placing: false,
            book_author: String::new(),
            book_synopsis: String::new(),
            book_tagline: String::new(),
            book_publisher: String::new(),
            book_year: String::new(),
            book_cover: None,
            book_back_cover: None,
            resources: Vec::new(),
            selected_resource: None,
            trash: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            selection: Selection::default(),
            active_section: None,
            active_index: None,
            open_tabs: Vec::new(),
            split: SplitLayout::Single,
            focused_pane: 0,
            pane_tabs: [None; 4],
            pane_zoom: [1.0; 4],
            pane_fit: [true; 4],
            show_workbench: true,
            workbench_floating: false,
            workbench_pos: pos2(70.0, 96.0),
            workbench_dragging: false,
            workbench_grab: vec2(70.0, 11.0),
            show_fps: prefs.show_fps,
            frame_pace: prefs.frame_pace,
            collapse_blank_lines: prefs.collapse_blank_lines,
            cartography: Default::default(),
            preview_map: None,
        };

        if initial_lang != prefs.language {
            let _ = settings.save_preferences();
        }

        settings
    }

    /// Captura el estado del workbench y del texto visible para el historial.
    pub fn snapshot_workbench(&self, text: &str, header: &str) -> WorkbenchSnapshot {
        WorkbenchSnapshot {
            chapters: self.chapters.clone(),
            characters: self.characters.clone(),
            worldbuilding: self.worldbuilding.clone(),
            drafts: self.drafts.clone(),
            outline: self.outline.clone(),
            notes: self.notes.clone(),
            shelves: self.shelves.clone(),
            categories: self.categories.clone(),
            sticky_notes: self.sticky_notes.clone(),
            resources: self.resources.clone(),
            trash: self.trash.clone(),
            selected_resource: self.selected_resource,
            selection: self.selection.clone(),
            active_section: self.active_section,
            active_index: self.active_index,
            open_tabs: self.open_tabs.clone(),
            pane_tabs: self.pane_tabs,
            focused_pane: self.focused_pane,
            has_pages: self.has_pages,
            workspace_empty: self.workspace_empty,
            text: text.to_owned(),
            header: header.to_owned(),
        }
    }

    /// Guarda un estado previo a un borrado. Cualquier borrado nuevo invalida
    /// el rehacer, igual que en un editor de texto.
    pub fn push_undo(&mut self, snapshot: WorkbenchSnapshot) {
        self.undo_stack.push(snapshot);
        if self.undo_stack.len() > 64 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn undo_workbench(&mut self, text: &mut String, header: &mut String) -> bool {
        let Some(previous) = self.undo_stack.pop() else {
            return false;
        };
        let current = self.snapshot_workbench(text, header);
        self.redo_stack.push(current);
        self.restore_workbench(previous, text, header);
        true
    }

    pub fn redo_workbench(&mut self, text: &mut String, header: &mut String) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        let current = self.snapshot_workbench(text, header);
        self.undo_stack.push(current);
        self.restore_workbench(next, text, header);
        true
    }

    /// Invalida el historial (al vaciar la papelera, borrar algo para siempre
    /// o cargar otro proyecto).
    pub fn clear_undo_history(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    fn restore_workbench(
        &mut self,
        snapshot: WorkbenchSnapshot,
        text: &mut String,
        header: &mut String,
    ) {
        self.chapters = snapshot.chapters;
        self.characters = snapshot.characters;
        self.worldbuilding = snapshot.worldbuilding;
        self.drafts = snapshot.drafts;
        self.outline = snapshot.outline;
        self.notes = snapshot.notes;
        self.shelves = snapshot.shelves;
        self.categories = snapshot.categories;
        self.sticky_notes = snapshot.sticky_notes;
        self.resources = snapshot.resources;
        self.trash = snapshot.trash;
        self.selected_resource = snapshot.selected_resource;
        self.selection = snapshot.selection;
        self.active_section = snapshot.active_section;
        self.active_index = snapshot.active_index;
        self.open_tabs = snapshot.open_tabs;
        self.pane_tabs = snapshot.pane_tabs;
        self.focused_pane = snapshot.focused_pane;
        self.has_pages = snapshot.has_pages;
        self.workspace_empty = snapshot.workspace_empty;
        *text = snapshot.text;
        *header = snapshot.header;
        self.sync_panes();
    }

    pub fn set_pane_zoom(&mut self, pane: usize, zoom: f32) {
        if pane < 4 {
            let clamped = zoom.clamp(0.5, 3.0);
            self.pane_zoom[pane] = clamped;
            self.pane_fit[pane] = false;
            if pane == self.focused_pane {
                self.zoom = clamped;
                self.fit = false;
            }
        }
    }

    pub fn set_pane_fit(&mut self, pane: usize, fit: bool) {
        if pane < 4 {
            self.pane_fit[pane] = fit;
            if pane == self.focused_pane {
                self.fit = fit;
            }
        }
    }

    /// Actualiza `open_tabs`, `pane_tabs` y los índices activos tras eliminar un ítem
    /// en `section` en la posición `removed_idx`.
    pub fn adjust_tabs_on_remove(&mut self, section: WorkbenchSection, removed_idx: usize) {
        let remap = |tab: OpenTab| -> Option<OpenTab> {
            if tab.section != section {
                return Some(tab);
            }
            if tab.index == removed_idx {
                None
            } else if tab.index > removed_idx {
                Some(OpenTab {
                    section,
                    index: tab.index - 1,
                })
            } else {
                Some(tab)
            }
        };

        self.open_tabs = self.open_tabs.iter().copied().filter_map(remap).collect();
        for slot in self.pane_tabs.iter_mut() {
            *slot = slot.and_then(remap);
        }

        if self.active_section == Some(section) {
            if let Some(cur) = self.active_index {
                if cur == removed_idx {
                    self.active_section = None;
                    self.active_index = None;
                } else if cur > removed_idx {
                    self.active_index = Some(cur - 1);
                }
            }
        }
    }

    /// Entrada de texto de una categoría `WorkbenchEntry`, si existe.
    pub fn entry_ref(&self, section: WorkbenchSection, idx: usize) -> Option<&WorkbenchEntry> {
        match section {
            WorkbenchSection::Characters => self.characters.get(idx),
            WorkbenchSection::Worldbuilding => self.worldbuilding.get(idx),
            WorkbenchSection::Drafts => self.drafts.get(idx),
            WorkbenchSection::Outline => self.outline.get(idx),
            WorkbenchSection::Notes => self.notes.get(idx),
            WorkbenchSection::Story | WorkbenchSection::Resources => None,
        }
    }

    /// Entrada de texto mutable de una categoría `WorkbenchEntry`, si existe.
    /// Ítem de una categoría de texto, sin modificarlo.
    pub fn entry(&self, section: WorkbenchSection, idx: usize) -> Option<&WorkbenchEntry> {
        match section {
            WorkbenchSection::Characters => self.characters.get(idx),
            WorkbenchSection::Worldbuilding => self.worldbuilding.get(idx),
            WorkbenchSection::Drafts => self.drafts.get(idx),
            WorkbenchSection::Outline => self.outline.get(idx),
            WorkbenchSection::Notes => self.notes.get(idx),
            WorkbenchSection::Story | WorkbenchSection::Resources => None,
        }
    }

    pub fn entry_mut(
        &mut self,
        section: WorkbenchSection,
        idx: usize,
    ) -> Option<&mut WorkbenchEntry> {
        match section {
            WorkbenchSection::Characters => self.characters.get_mut(idx),
            WorkbenchSection::Worldbuilding => self.worldbuilding.get_mut(idx),
            WorkbenchSection::Drafts => self.drafts.get_mut(idx),
            WorkbenchSection::Outline => self.outline.get_mut(idx),
            WorkbenchSection::Notes => self.notes.get_mut(idx),
            WorkbenchSection::Story | WorkbenchSection::Resources => None,
        }
    }

    /// Número de ítems de una categoría.
    pub fn section_len(&self, section: WorkbenchSection) -> usize {
        match section {
            WorkbenchSection::Story => self.chapters.len(),
            WorkbenchSection::Characters => self.characters.len(),
            WorkbenchSection::Worldbuilding => self.worldbuilding.len(),
            WorkbenchSection::Drafts => self.drafts.len(),
            WorkbenchSection::Outline => self.outline.len(),
            WorkbenchSection::Notes => self.notes.len(),
            WorkbenchSection::Resources => self.resources.len(),
        }
    }

    /// Estanterías declaradas de una categoría, en orden.
    pub fn shelf_names(&self, section: WorkbenchSection) -> &[String] {
        self.shelves
            .get(&section)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    /// Estantería a la que pertenece un ítem (`None` = a la vista).
    pub fn item_shelf(&self, section: WorkbenchSection, idx: usize) -> Option<String> {
        let shelf = match section {
            WorkbenchSection::Story => self.chapters.get(idx).and_then(|e| e.shelf.clone()),
            WorkbenchSection::Resources => self.resources.get(idx).and_then(|e| e.shelf.clone()),
            _ => self.entry(section, idx).and_then(|e| e.shelf.clone()),
        };
        shelf.filter(|s| !s.trim().is_empty())
    }

    /// Asigna (o quita, con `None`) la estantería de un ítem.
    pub fn set_item_shelf(
        &mut self,
        section: WorkbenchSection,
        idx: usize,
        shelf: Option<String>,
    ) {
        let clean = shelf
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        match section {
            WorkbenchSection::Story => {
                if let Some(e) = self.chapters.get_mut(idx) {
                    e.shelf = clean;
                }
            }
            WorkbenchSection::Resources => {
                if let Some(e) = self.resources.get_mut(idx) {
                    e.shelf = clean;
                }
            }
            _ => {
                if let Some(e) = self.entry_mut(section, idx) {
                    e.shelf = clean;
                }
            }
        }
    }

    /// Crea una estantería si el nombre no existe y devuelve su nombre final.
    pub fn add_shelf(&mut self, section: WorkbenchSection, name: &str) -> String {
        let clean = name.trim();
        if clean.is_empty() {
            return String::new();
        }
        let list = self.shelves.entry(section).or_default();
        if let Some(existing) = list.iter().find(|s| s.eq_ignore_ascii_case(clean)) {
            return existing.clone();
        }
        list.push(clean.to_owned());
        clean.to_owned()
    }

    /// Renombra una estantería y todos sus ítems. Devuelve el nombre final.
    pub fn rename_shelf(&mut self, section: WorkbenchSection, old: &str, new: &str) -> String {
        let clean = new.trim();
        if clean.is_empty() {
            return old.to_owned();
        }
        let final_name = {
            let list = self.shelves.entry(section).or_default();
            if let Some(existing) = list
                .iter()
                .find(|s| s.eq_ignore_ascii_case(clean) && s.as_str() != old)
            {
                existing.clone()
            } else {
                if let Some(slot) = list.iter_mut().find(|s| s.as_str() == old) {
                    *slot = clean.to_owned();
                } else {
                    list.push(clean.to_owned());
                }
                clean.to_owned()
            }
        };
        for idx in 0..self.section_len(section) {
            if self.item_shelf(section, idx).as_deref() == Some(old) {
                self.set_item_shelf(section, idx, Some(final_name.clone()));
            }
        }
        final_name
    }

    /// Elimina una estantería: sus ítems vuelven a la vista, sin borrarse.
    pub fn remove_shelf(&mut self, section: WorkbenchSection, name: &str) {
        if let Some(list) = self.shelves.get_mut(&section) {
            list.retain(|s| s != name);
        }
        for idx in 0..self.section_len(section) {
            if self.item_shelf(section, idx).as_deref() == Some(name) {
                self.set_item_shelf(section, idx, None);
            }
        }
    }

    /// Renumera los ítems. En Historia solo se numeran los capítulos (1, 2, 3…);
    /// prólogos y epílogos quedan con índice 0.
    pub fn renumber_all(&mut self) {
        let mut chapter_no = 0;
        for c in self.chapters.iter_mut() {
            if c.kind == ChapterKind::Chapter {
                chapter_no += 1;
                c.index = chapter_no;
            } else {
                c.index = 0;
            }
        }
        for (i, e) in self.characters.iter_mut().enumerate() {
            e.index = i + 1;
        }
        for (i, e) in self.worldbuilding.iter_mut().enumerate() {
            e.index = i + 1;
        }
        for (i, e) in self.drafts.iter_mut().enumerate() {
            e.index = i + 1;
        }
        for (i, e) in self.outline.iter_mut().enumerate() {
            e.index = i + 1;
        }
        for (i, e) in self.notes.iter_mut().enumerate() {
            e.index = i + 1;
        }
    }

    /// Mueve varios ítems de una sección a la papelera (conservando su orden relativo).
    /// Devuelve cuántos se movieron.
    pub fn move_many_to_trash(&mut self, section: WorkbenchSection, indices: &[usize]) -> usize {
        let mut idxs = indices.to_vec();
        idxs.sort_unstable();
        idxs.dedup();

        let mut moved = Vec::new();
        // De mayor a menor índice para que los índices pendientes no se desplacen.
        for &i in idxs.iter().rev() {
            let item = match section {
                WorkbenchSection::Story if i < self.chapters.len() => {
                    TrashedItem::Chapter(self.chapters.remove(i))
                }
                WorkbenchSection::Characters if i < self.characters.len() => {
                    TrashedItem::Character(self.characters.remove(i))
                }
                WorkbenchSection::Worldbuilding if i < self.worldbuilding.len() => {
                    TrashedItem::World(self.worldbuilding.remove(i))
                }
                WorkbenchSection::Drafts if i < self.drafts.len() => {
                    TrashedItem::Draft(self.drafts.remove(i))
                }
                WorkbenchSection::Outline if i < self.outline.len() => {
                    TrashedItem::Outline(self.outline.remove(i))
                }
                WorkbenchSection::Notes if i < self.notes.len() => {
                    TrashedItem::Note(self.notes.remove(i))
                }
                WorkbenchSection::Resources if i < self.resources.len() => {
                    TrashedItem::Resource(self.resources.remove(i))
                }
                _ => continue,
            };
            self.adjust_tabs_on_remove(section, i);
            moved.push(item);
        }
        moved.reverse();
        let count = moved.len();
        self.renumber_all();
        self.trash.extend(moved);
        self.selection.clear();
        if section == WorkbenchSection::Resources {
            self.selected_resource = None;
        }
        count
    }

    /// Mueve varios mapas a la papelera (conservando su orden relativo).
    /// Devuelve cuántos se movieron.
    pub fn move_maps_to_trash(&mut self, indices: &[usize]) -> usize {
        let mut idxs = indices.to_vec();
        idxs.sort_unstable();
        idxs.dedup();

        let mut moved = Vec::new();
        // De mayor a menor índice para que los índices pendientes no se desplacen.
        for &i in idxs.iter().rev() {
            if let Some(entry) = self.cartography.take_map(i) {
                moved.push(TrashedItem::Map(entry));
            }
        }
        moved.reverse();
        let count = moved.len();
        self.trash.extend(moved);
        self.preview_map = None;
        self.selection.clear();
        count
    }

    /// Quita de la papelera los índices dados y devuelve los ítems (en su orden original).
    fn take_from_trash(&mut self, indices: &[usize]) -> Vec<TrashedItem> {
        let mut idxs = indices.to_vec();
        idxs.sort_unstable();
        idxs.dedup();
        let mut items = Vec::new();
        for &i in idxs.iter().rev() {
            if i < self.trash.len() {
                items.push(self.trash.remove(i));
            }
        }
        items.reverse();
        self.selection.clear();
        items
    }

    /// Restaura los ítems al final de su sección (así no se desplazan los índices de las pestañas).
    pub fn restore_from_trash(&mut self, indices: &[usize]) {
        for item in self.take_from_trash(indices) {
            match item {
                TrashedItem::Chapter(c) => {
                    // El número lo reasigna `renumber_all` al final.
                    self.chapters.push(c);
                }
                TrashedItem::Character(mut e) => {
                    e.index = self.characters.len() + 1;
                    self.characters.push(e);
                }
                TrashedItem::World(mut e) => {
                    e.index = self.worldbuilding.len() + 1;
                    self.worldbuilding.push(e);
                }
                TrashedItem::Draft(mut e) => {
                    e.index = self.drafts.len() + 1;
                    self.drafts.push(e);
                }
                TrashedItem::Outline(mut e) => {
                    e.index = self.outline.len() + 1;
                    self.outline.push(e);
                }
                TrashedItem::Note(mut e) => {
                    e.index = self.notes.len() + 1;
                    self.notes.push(e);
                }
                TrashedItem::Resource(r) => {
                    self.resources.push(r);
                }
                TrashedItem::Map(m) => {
                    self.cartography.push_restored_map(m);
                }
            }
        }
        self.renumber_all();
        self.workspace_empty = false;
    }

    /// Elimina definitivamente los ítems indicados de la papelera.
    pub fn purge_trash(&mut self, indices: &[usize]) {
        let _ = self.take_from_trash(indices);
    }

    /// Sincroniza las pestañas de los paneles con la pestaña activa y la
    /// distribución elegida. Rellena paneles vacíos con pestañas abiertas.
    pub fn sync_panes(&mut self) {
        let count = self.split.count();
        if self.focused_pane >= count {
            self.focused_pane = count - 1;
        }

        // La pestaña activa siempre vive en el panel enfocado.
        if let (Some(section), Some(index)) = (self.active_section, self.active_index) {
            self.pane_tabs[self.focused_pane] = Some(OpenTab { section, index });
        }

        // Quita pestañas cerradas o duplicadas (se conserva la del panel enfocado).
        let open = self.open_tabs.clone();
        for pane in 0..4 {
            if let Some(tab) = self.pane_tabs[pane] {
                if !open.contains(&tab) {
                    self.pane_tabs[pane] = None;
                }
            }
        }
        for pane in 0..4 {
            let Some(tab) = self.pane_tabs[pane] else {
                continue;
            };
            for other in 0..4 {
                if other == pane || self.pane_tabs[other] != Some(tab) {
                    continue;
                }
                // El panel enfocado conserva siempre su pestaña.
                if other == self.focused_pane {
                    self.pane_tabs[pane] = None;
                } else {
                    self.pane_tabs[other] = None;
                }
            }
        }

        // Rellena huecos con pestañas abiertas que aún no estén en otro panel.
        for pane in 0..count {
            if self.pane_tabs[pane].is_none() {
                let free = self.open_tabs.iter().copied().find(|tab| {
                    !self.pane_tabs.iter().flatten().any(|shown| shown == tab)
                });
                if let Some(tab) = free {
                    self.pane_tabs[pane] = Some(tab);
                }
            }
        }

        for pane in count..4 {
            self.pane_tabs[pane] = None;
        }

        if let Some(tab) = self.pane_tabs[self.focused_pane] {
            self.active_section = Some(tab.section);
            self.active_index = Some(tab.index);
        }
    }

    /// Asigna una pestaña a un panel y la quita de cualquier otro panel.
    pub fn set_pane_tab(&mut self, pane: usize, tab: Option<OpenTab>) {
        if pane >= 4 {
            return;
        }
        self.pane_tabs[pane] = tab;
        if let Some(tab) = tab {
            for other in 0..4 {
                if other != pane && self.pane_tabs[other] == Some(tab) {
                    self.pane_tabs[other] = None;
                }
            }
        }
    }

    /// Intercambia las pestañas de dos paneles.
    pub fn swap_pane_tabs(&mut self, a: usize, b: usize) {
        if a < 4 && b < 4 && a != b {
            self.pane_tabs.swap(a, b);
        }
    }

    /// Alfa del relleno de cada zona. El fondo siempre queda detrás de todo;
    /// este valor solo decide cuánto se transparenta la interfaz para dejarlo
    /// ver. Sin fondo, todas las superficies quedan opacas como siempre.
    pub fn surface_alpha(&self, surface: Surface) -> u8 {
        if self.background.path.is_none() {
            return 255;
        }
        let parts = &self.background.parts;
        let visible = match surface {
            Surface::Chrome => parts.chrome,
            Surface::Panels => parts.panels,
            Surface::Editor => parts.editor,
            Surface::Cards => parts.cards,
            Surface::Paper => parts.paper,
        }
        .min(100) as f32;
        let min = match surface {
            // La hoja no baja de 150 para que el texto siga leyéndose.
            Surface::Paper => 150.0,
            _ => 96.0,
        };
        (255.0 - visible * 1.45).clamp(min, 255.0).round() as u8
    }

    /// Alfa de la barra superior, menú, estado y pestañas.
    pub fn chrome_alpha(&self) -> u8 {
        self.surface_alpha(Surface::Chrome)
    }

    /// Colores de hoja y tinta según el estilo elegido.
    pub fn paper_colors(&self) -> (Color32, Color32) {
        if self.paper == Paper::Custom {
            (
                crate::theme::color(self.paper_sheet),
                crate::theme::color(self.paper_ink),
            )
        } else {
            self.paper.colors()
        }
    }

    pub fn save_preferences(&self) -> std::io::Result<()> {
        crate::theme::Preferences {
            language: self.language,
            palette: self.theme,
            check_updates: self.check_updates,
            ignored_update: self.ignored_update.clone(),
            show_fps: self.show_fps,
            frame_pace: self.frame_pace,
            collapse_blank_lines: self.collapse_blank_lines,
            background: self.background.clone(),
            paper: self.paper,
            paper_sheet: self.paper_sheet,
            paper_ink: self.paper_ink,
        }
        .save()
    }

    pub fn shows_subtitle(&self) -> bool {
        matches!(self.active_section, Some(WorkbenchSection::Story) | None)
    }

    pub fn shows_footer(&self) -> bool {
        matches!(self.active_section, Some(WorkbenchSection::Story) | None)
    }

    pub fn effective_format(&self, base: &PageFormat) -> PageFormat {
        let mut fmt = base.clone();
        fmt.sanitize();
        if !self.shows_subtitle() {
            fmt.subtitle.clear();
        }
        if !self.shows_footer() {
            fmt.footer.clear();
        }
        fmt
    }
}