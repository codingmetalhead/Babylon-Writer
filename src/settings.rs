use crate::{i18n::Language, theme::Palette};
use eframe::egui::{pos2, vec2, Color32, FontFamily, FontId, Pos2, Vec2};
use serde::{Deserialize, Serialize};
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

#[derive(Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum WorkbenchSection {
    Story,
    Characters,
    Worldbuilding,
    Resources,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct ResourceItem {
    pub title: String,
    pub file_name: String,
    pub is_image: bool,
}

impl ResourceItem {
    pub fn new(title: String, file_name: String, is_image: bool) -> Self {
        Self {
            title,
            file_name,
            is_image,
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

#[derive(Clone, Serialize, Deserialize)]
pub struct ChapterItem {
    pub index: usize,
    pub title: String,
    pub text: String,
}

impl ChapterItem {
    pub fn new(index: usize, title: String, text: String) -> Self {
        Self { index, title, text }
    }

    pub fn display_name(&self, lang: Language) -> String {
        let clean = self.title.trim();
        let label = lang.chapter_label();
        if clean.is_empty() {
            format!("{label} {}", self.index)
        } else {
            format!("{label} {} : {clean}", self.index)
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
}

impl WorkbenchEntry {
    pub fn new(index: usize, label_prefix: &str, title: String, text: String) -> Self {
        Self {
            index,
            label_prefix: label_prefix.to_owned(),
            title,
            text,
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

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Paper {
    White,
    Cream,
    Dark,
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
        }
    }
}

/// Formato del documento. Se guarda dentro del proyecto `.novel` (y en `<archivo>.formato.json` al abrir legacy).
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PageFormat {
    // Hoja (mm)
    pub width: f32,
    pub height: f32,
    pub margin_top: f32,
    pub margin_bottom: f32,
    pub margin_left: f32,
    pub margin_right: f32,
    // Texto (canvas, título y descripción/subtítulo)
    pub font: Option<String>,
    pub font_size: f32,
    pub title_font_size: f32,
    pub subtitle_font_size: f32,
    pub line_spacing: f32,
    pub letter_spacing: f32,
    pub paragraph_indent: f32, // mm, medida de la sangría de primera línea
    pub auto_indent: bool,     // si es false, la sangría solo sale al pulsar Tab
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
            width: 148.0,
            height: 210.0,
            margin_top: 24.0,
            margin_bottom: 22.0,
            margin_left: 18.0,
            margin_right: 18.0,
            font: None,
            font_size: 12.0,
            title_font_size: 22.0,
            subtitle_font_size: 16.0,
            line_spacing: 1.5,
            letter_spacing: 0.0,
            paragraph_indent: 8.0,
            auto_indent: false,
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

    /// Evita márgenes que dejen la hoja sin espacio para escribir y asegura que
    /// título y descripción sean mayores que `font_size` (con título >= descripción).
    pub fn sanitize(&mut self) {
        self.width = self.width.clamp(60.0, 420.0);
        self.height = self.height.clamp(80.0, 600.0);
        let max_x = (self.width - 30.0) / 2.0;
        let max_y = (self.height - 40.0) / 2.0;
        self.margin_left = self.margin_left.clamp(0.0, max_x);
        self.margin_right = self.margin_right.clamp(0.0, max_x);
        self.margin_top = self.margin_top.clamp(0.0, max_y);
        self.margin_bottom = self.margin_bottom.clamp(0.0, max_y);
        self.font_size = self.font_size.clamp(8.0, 72.0);

        let min_subtitle = (self.font_size + 1.0).clamp(9.0, 96.0);
        self.subtitle_font_size = self.subtitle_font_size.clamp(min_subtitle, 96.0);

        let min_title = (self.subtitle_font_size + 1.0)
            .max(self.font_size + 2.0)
            .clamp(10.0, 120.0);
        self.title_font_size = self.title_font_size.clamp(min_title, 120.0);

        self.line_spacing = self.line_spacing.clamp(1.0, 3.0);
        self.paragraph_indent = self.paragraph_indent.clamp(0.0, 25.0);
    }
}

/// Ajustes de pantalla (no cambian el documento).
#[derive(Clone)]
pub struct ViewSettings {
    pub language: Language,
    pub theme: Palette,
    /// Vista activa: espacio de trabajo o pizarra 3D.
    pub view_mode: ViewMode,
    pub show_preferences: bool,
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
    pub show_panel: bool,
    pub show_margins: bool,
    pub drop_cap: bool,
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
    pub resources: Vec<ResourceItem>,
    pub selected_resource: Option<usize>,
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
}

impl ViewSettings {
    pub fn new(font_names: Vec<String>) -> Self {
        let prefs = crate::theme::Preferences::load();
        let initial_lang = installer_language_override().unwrap_or(prefs.language);
        let settings = Self {
            language: initial_lang,
            theme: prefs.palette,
            view_mode: ViewMode::Workspace,
            show_preferences: false,
            theme_dirty: false,
            check_updates: prefs.check_updates,
            ignored_update: prefs.ignored_update,
            font_names,
            zoom: 1.0,
            fit: true,
            paper: Paper::Cream,
            show_panel: true,
            show_margins: false,
            drop_cap: false,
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
            resources: Vec::new(),
            selected_resource: None,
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
        };

        if initial_lang != prefs.language {
            let _ = settings.save_preferences();
        }

        settings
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

    pub fn save_preferences(&self) -> std::io::Result<()> {
        crate::theme::Preferences {
            language: self.language,
            palette: self.theme,
            check_updates: self.check_updates,
            ignored_update: self.ignored_update.clone(),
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