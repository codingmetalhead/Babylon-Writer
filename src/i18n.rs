use crate::{
    settings::{Alignment, SplitLayout, VAlign, WorkbenchSection},
    ui::Insert,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum Language {
    Spanish,
    #[default]
    English,
    Portuguese,
}

impl Language {
    pub const ALL: [Language; 3] = [Self::Spanish, Self::English, Self::Portuguese];

    pub fn name(self) -> &'static str {
        match self {
            Self::Spanish => "Español",
            Self::English => "English",
            Self::Portuguese => "Português",
        }
    }

    pub fn alignment_name(self, align: Alignment) -> &'static str {
        match (self, align) {
            (Language::Spanish, Alignment::Left) => "Izquierda",
            (Language::Spanish, Alignment::Center) => "Centro",
            (Language::Spanish, Alignment::Right) => "Derecha",
            (Language::Spanish, Alignment::Justify) => "Justificado",

            (Language::English, Alignment::Left) => "Left",
            (Language::English, Alignment::Center) => "Center",
            (Language::English, Alignment::Right) => "Right",
            (Language::English, Alignment::Justify) => "Justified",

            (Language::Portuguese, Alignment::Left) => "Esquerda",
            (Language::Portuguese, Alignment::Center) => "Centro",
            (Language::Portuguese, Alignment::Right) => "Direita",
            (Language::Portuguese, Alignment::Justify) => "Justificado",
        }
    }

    pub fn valign_name(self, valign: VAlign) -> &'static str {
        match (self, valign) {
            (Language::Spanish, VAlign::Top) => "Arriba",
            (Language::Spanish, VAlign::Middle) => "Centro",
            (Language::Spanish, VAlign::Bottom) => "Abajo",

            (Language::English, VAlign::Top) => "Top",
            (Language::English, VAlign::Middle) => "Middle",
            (Language::English, VAlign::Bottom) => "Bottom",

            (Language::Portuguese, VAlign::Top) => "Topo",
            (Language::Portuguese, VAlign::Middle) => "Centro",
            (Language::Portuguese, VAlign::Bottom) => "Base",
        }
    }

    pub fn split_name(self, split: SplitLayout) -> &'static str {
        match (self, split) {
            (Language::Spanish, SplitLayout::Single) => "Simple",
            (Language::Spanish, SplitLayout::TwoVertical) => "Doble (lado a lado)",
            (Language::Spanish, SplitLayout::TwoHorizontal) => "Doble (arriba / abajo)",
            (Language::Spanish, SplitLayout::Three) => "Triple",
            (Language::Spanish, SplitLayout::Four) => "Cuádruple",

            (Language::English, SplitLayout::Single) => "Single",
            (Language::English, SplitLayout::TwoVertical) => "Split (side by side)",
            (Language::English, SplitLayout::TwoHorizontal) => "Split (top / bottom)",
            (Language::English, SplitLayout::Three) => "Triple",
            (Language::English, SplitLayout::Four) => "Quad",

            (Language::Portuguese, SplitLayout::Single) => "Simples",
            (Language::Portuguese, SplitLayout::TwoVertical) => "Duplo (lado a lado)",
            (Language::Portuguese, SplitLayout::TwoHorizontal) => "Duplo (cima / baixo)",
            (Language::Portuguese, SplitLayout::Three) => "Triplo",
            (Language::Portuguese, SplitLayout::Four) => "Quádruplo",
        }
    }

    pub fn insert_name(self, ins: Insert) -> &'static str {
        match (self, ins) {
            (Language::Spanish, Insert::Dash) => "Raya de diálogo —",
            (Language::Spanish, Insert::Quotes) => "Comillas japonesas 「」",
            (Language::Spanish, Insert::DoubleQuotes) => "Comillas dobles 『』",
            (Language::Spanish, Insert::Angles) => "Comillas latinas «»",
            (Language::Spanish, Insert::Ellipsis) => "Puntos suspensivos …",
            (Language::Spanish, Insert::SceneBreak) => "Separador de escena ◇ ◇ ◇",
            (Language::Spanish, Insert::PageBreak) => "Salto de página",

            (Language::English, Insert::Dash) => "Dialogue dash —",
            (Language::English, Insert::Quotes) => "Japanese quotes 「」",
            (Language::English, Insert::DoubleQuotes) => "Double quotes 『』",
            (Language::English, Insert::Angles) => "Angle quotes «»",
            (Language::English, Insert::Ellipsis) => "Ellipsis …",
            (Language::English, Insert::SceneBreak) => "Scene break ◇ ◇ ◇",
            (Language::English, Insert::PageBreak) => "Page break",

            (Language::Portuguese, Insert::Dash) => "Travessão de diálogo —",
            (Language::Portuguese, Insert::Quotes) => "Aspas japonesas 「」",
            (Language::Portuguese, Insert::DoubleQuotes) => "Aspas duplas 『』",
            (Language::Portuguese, Insert::Angles) => "Aspas latinas «»",
            (Language::Portuguese, Insert::Ellipsis) => "Reticências …",
            (Language::Portuguese, Insert::SceneBreak) => "Separador de cena ◇ ◇ ◇",
            (Language::Portuguese, Insert::PageBreak) => "Quebra de página",
        }
    }

    pub fn tower_section_name(self, section: WorkbenchSection) -> &'static str {
        match (self, section) {
            (Language::Spanish, WorkbenchSection::Story) => "Historia",
            (Language::Spanish, WorkbenchSection::Characters) => "Personajes",
            (Language::Spanish, WorkbenchSection::Worldbuilding) => "Mundo",
            (Language::Spanish, WorkbenchSection::Drafts) => "Borradores",
            (Language::Spanish, WorkbenchSection::Outline) => "Esquema",
            (Language::Spanish, WorkbenchSection::Notes) => "Notas",
            (Language::Spanish, WorkbenchSection::Resources) => "Recursos",

            (Language::English, WorkbenchSection::Story) => "Story",
            (Language::English, WorkbenchSection::Characters) => "Characters",
            (Language::English, WorkbenchSection::Worldbuilding) => "Worldbuilding",
            (Language::English, WorkbenchSection::Drafts) => "Drafts",
            (Language::English, WorkbenchSection::Outline) => "Outline",
            (Language::English, WorkbenchSection::Notes) => "Notes",
            (Language::English, WorkbenchSection::Resources) => "Resources",

            (Language::Portuguese, WorkbenchSection::Story) => "História",
            (Language::Portuguese, WorkbenchSection::Characters) => "Personagens",
            (Language::Portuguese, WorkbenchSection::Worldbuilding) => "Mundo",
            (Language::Portuguese, WorkbenchSection::Drafts) => "Rascunhos",
            (Language::Portuguese, WorkbenchSection::Outline) => "Esquema",
            (Language::Portuguese, WorkbenchSection::Notes) => "Notas",
            (Language::Portuguese, WorkbenchSection::Resources) => "Recursos",
        }
    }

    /// Nombre de los elementos del workbench según el idioma.
    pub fn chapter_label(self) -> &'static str {
        match self {
            Self::Spanish | Self::Portuguese => "Capítulo",
            Self::English => "Chapter",
        }
    }

    pub fn character_label(self) -> &'static str {
        match self {
            Self::Spanish => "Personaje",
            Self::English => "Character",
            Self::Portuguese => "Personagem",
        }
    }

    pub fn entry_label(self) -> &'static str {
        match self {
            Self::Spanish | Self::Portuguese => "Entrada",
            Self::English => "Entry",
        }
    }

    pub fn resource_label(self) -> &'static str {
        match self {
            Self::Spanish | Self::Portuguese => "Recurso",
            Self::English => "Resource",
        }
    }

    pub fn draft_label(self) -> &'static str {
        match self {
            Self::Spanish => "Borrador",
            Self::English => "Draft",
            Self::Portuguese => "Rascunho",
        }
    }

    pub fn outline_label(self) -> &'static str {
        match self {
            Self::Spanish => "Punto",
            Self::English => "Beat",
            Self::Portuguese => "Ponto",
        }
    }

    pub fn note_label(self) -> &'static str {
        match self {
            Self::Spanish | Self::Portuguese => "Nota",
            Self::English => "Note",
        }
    }

    /// Etiqueta de los ítems de una categoría concreta.
    pub fn section_item_label(self, section: WorkbenchSection) -> &'static str {
        match section {
            WorkbenchSection::Story => self.chapter_label(),
            WorkbenchSection::Characters => self.character_label(),
            WorkbenchSection::Worldbuilding => self.entry_label(),
            WorkbenchSection::Drafts => self.draft_label(),
            WorkbenchSection::Outline => self.outline_label(),
            WorkbenchSection::Notes => self.note_label(),
            WorkbenchSection::Resources => self.resource_label(),
        }
    }

    pub fn character_sheet_template(self, index: usize) -> String {
        match self {
            Language::Spanish => format!(
                "FICHA DE PERSONAJE #{index}\n\n\
                 Nombre completo:\n\
                 Alias / Apodo:\n\
                 Edad / Rol:\n\
                 Afiliación:\n\n\
                 Apariencia:\n\n\n\
                 Personalidad:\n\n\n\
                 Habilidades / Fortalezas:\n\n\n\
                 Debilidades / Conflictos:\n\n\n\
                 Trasfondo / Notas:\n"
            ),
            Language::English => format!(
                "CHARACTER SHEET #{index}\n\n\
                 Full name:\n\
                 Alias / Nickname:\n\
                 Age / Role:\n\
                 Affiliation:\n\n\
                 Appearance:\n\n\n\
                 Personality:\n\n\n\
                 Abilities / Strengths:\n\n\n\
                 Weaknesses / Conflicts:\n\n\n\
                 Background / Notes:\n"
            ),
            Language::Portuguese => format!(
                "FICHA DE PERSONAGEM #{index}\n\n\
                 Nome completo:\n\
                 Apelido / Alcunha:\n\
                 Idade / Papel:\n\
                 Afiliação:\n\n\
                 Aparência:\n\n\n\
                 Personalidade:\n\n\n\
                 Habilidades / Pontos fortes:\n\n\n\
                 Fraquezas / Conflitos:\n\n\n\
                 Histórico / Notas:\n"
            ),
        }
    }

    pub fn worldbuilding_template(self, index: usize) -> String {
        match self {
            Language::Spanish => format!(
                "ENTRADA DE WORLDBUILDING #{index}\n\n\
                 Tipo (Lugar / Facción / Sistema / Objeto):\n\
                 Región / Ubicación:\n\n\
                 Resumen:\n\n\n\
                 Reglas o características clave:\n\n\n\
                 Historia / Conexiones con la trama:\n"
            ),
            Language::English => format!(
                "WORLDBUILDING ENTRY #{index}\n\n\
                 Type (Place / Faction / System / Artifact):\n\
                 Region / Location:\n\n\
                 Summary:\n\n\n\
                 Key rules or traits:\n\n\n\
                 History / Plot connections:\n"
            ),
            Language::Portuguese => format!(
                "ENTRADA DE WORLDBUILDING #{index}\n\n\
                 Tipo (Lugar / Facção / Sistema / Artefato):\n\
                 Região / Localização:\n\n\
                 Resumo:\n\n\n\
                 Regras ou características principais:\n\n\n\
                 História / Conexões com o enredo:\n"
            ),
        }
    }

    pub fn tr(self) -> Translations {
        match self {
            Language::Spanish => Translations {
                app_title: crate::channel::APP_NAME,
                // Menú
                menu_file: "Archivo",
                menu_new: "Nuevo",
                menu_open: "Abrir…",
                menu_save: "Guardar",
                menu_save_as: "Guardar como…",
                menu_export: "Exportar texto limpio…",
                menu_paragraph: "Párrafo",
                menu_insert: "Insertar",
                menu_view: "Vista",
                menu_show_workbench: "Panel de trabajo",
                menu_show_panel: "Panel de formato",
                menu_margins: "Guías de márgenes",
                menu_drop_cap: "Letra capital grande",
                menu_focus_mode: "Modo concentración",
                menu_paper: "Papel",
                menu_paper_white: "Blanco",
                menu_paper_cream: "Crema",
                menu_paper_dark: "Oscuro",
                menu_preferences: "Preferencias",
                // Ajustes
                pref_title: "Ajustes",
                pref_tab_appearance: "Apariencia",
                pref_tab_interface: "Interfaz",
                pref_tab_assistant: "Asistente",
                pref_tab_updates: "Actualizaciones",
                pref_themes: "Temas",
                pref_custom_colors: "Colores personalizados",
                pref_language: "Idioma / Language",
                pref_updates_section: "Actualizaciones",
                pref_check_updates: "Avisarme si hay una nueva versión",
                pref_performance: "Rendimiento",
                pref_show_fps: "Mostrar FPS",
                pref_collapse_blank:
                    "Eliminar líneas vacías entre párrafos al abrir y al escribir",
                pref_frame_pace: "Sincronización",
                pref_vsync: "Vsync (recomendado)",
                pref_cap60: "Tope 60 FPS",
                pref_cap120: "Tope 120 FPS",
                pref_uncapped: "Sin límite",
                pref_frame_pace_hint: "En un monitor de 60 Hz, Vsync llega a 60. 100+ FPS solo con Sin límite o un monitor de 120/144 Hz. Cambiar Vsync o Sin límite se aplica al reiniciar.",
                color_bg: "Fondo",
                color_panel: "Paneles y barras",
                color_tab_bar: "Barra de pestañas",
                color_editor: "Fondo del editor",
                color_card: "Ventanas",
                color_active: "Elemento activo",
                color_border: "Bordes y líneas",
                color_accent: "Acento",
                color_text: "Texto",
                color_muted: "Texto secundario",
                // Workbench
                wb_story: "historia",
                wb_characters: "personajes",
                wb_worldbuilding: "mundo",
                wb_resources: "recursos",
                wb_drafts: "borradores",
                wb_outline: "esquema",
                wb_notes: "notas",
                wb_add_category: "categoría",
                wb_trash: "papelera",
                wb_title: "MESA DE TRABAJO",
                wb_window_title: "Mesa de trabajo",
                wb_rename: "Renombrar",
                wb_delete: "Eliminar",
                wb_restore: "Restaurar",
                wb_delete_forever: "Eliminar permanentemente",
                wb_empty_trash: "Vaciar",
                wb_selected_suffix: "elemento(s) seleccionado(s)",
                wb_all_trash: "toda la papelera",
                wb_import_unavailable:
                    "Importar recursos desde disco está disponible en la versión de escritorio.",
                wb_shelf: "estantería",
                wb_new_shelf: "Nueva estantería",
                wb_move_to_shelf: "Mover a estantería",
                wb_no_shelf: "Quitar de la estantería",
                wb_shelf_delete: "Eliminar estantería (los archivos quedan)",
                wb_add_file: "Archivo",
                wb_add_shelf: "Estantería",
                wb_add_map: "Mapa",
                wb_add_resource: "Recurso",
                menu_notes: "Panel de notas",
                menu_notes_on_page: "Notas en la hoja",
                notes_title: "Notas de la hoja",
                notes_add: "Nota",
                notes_place: "Colocar en hoja",
                notes_cancel_place: "Cancelar colocación",
                notes_placing_hint: "Hacé clic en la hoja para pegar la nota.",
                notes_hint: "Arrastrá las notas sobre la página; clic para traerlas al frente.",
                notes_empty: "Sin notas todavía.",
                notes_page: "Pág.",
                notes_placeholder: "Escribí una nota rápida…",
                notes_front: "Traer al frente",
                notes_back: "Enviar al fondo",
                notes_delete: "Eliminar nota",
                notes_no_quote: "(sin texto citado)",
                editor_comment: "Comentar selección",
                // Panel de formato
                panel_title: "FORMATO",
                panel_window_title: "Formato",
                panel_page: "Hoja",
                panel_text: "Texto",
                panel_header_footer: "Cabecera y pie",
                panel_stats: "Estadísticas",
                panel_preview: "Vista previa",
                panel_preview_empty: "Sin vista previa",
                // Sección Hoja
                page_image_section: "Imagen destacada",
                page_image_placement: "Colocación",
                page_image_none: "Sin imagen",
                page_image_top_left: "Arriba izquierda",
                page_image_top: "Arriba",
                page_image_top_right: "Arriba derecha",
                page_image_left: "Izquierda",
                page_image_center: "Centro",
                page_image_right: "Derecha",
                page_image_bottom_left: "Abajo izquierda",
                page_image_bottom: "Abajo",
                page_image_bottom_right: "Abajo derecha",
                page_image_full: "Página completa",
                page_image_file: "Archivo",
                page_image_scale: "Tamaño",
                page_image_hint: "Arrastrá la imagen sobre el texto: se ancla al párrafo más cercano y el texto se ajusta en vivo. Soltá para confirmar.",
                page_image_delete: "Quitar imagen",
                page_width: "Ancho",
                page_height: "Alto",
                page_margins_hint: "Márgenes (separación del texto al borde)",
                margin_top: "Superior",
                margin_bottom: "Inferior",
                margin_left: "Izquierdo",
                margin_right: "Derecho",
                // Sección Texto
                font_default: "Predeterminada",
                text_size: "Tamaño",
                text_line_spacing: "Interlineado",
                text_letter_spacing: "Entre letras",
                text_indent: "Sangría (mm)",
                text_alignment: "Alineación general",
                // Sección Cabecera y pie
                hf_header: "Cabecera",
                hf_subtitle: "Subtítulo / descripción",
                hf_footer: "Pie de página",
                hf_first_page: "Mostrar en la primera página",
                hf_placeholders: "Comodines: {pagina} {total} {titulo}",
                // Sección Estadísticas
                stats_pages: "Páginas:",
                stats_words: "Palabras:",
                stats_chars: "Caracteres:",
                stats_no_spaces: "Sin espacios:",
                // Pizarra 3D
                tower_title: "PIZARRA",
                tower_empty_title: "Aún no hay papeles",
                tower_empty_subtitle:
                    "Crea capítulos, personajes o entradas de mundo para ver la pizarra",
                tower_hint_selected: "Rueda: acercar / alejar · Esc: vista general",
                tower_hint_overview: "Haz clic en un papel para viajar · Rueda: acercar / alejar",
                tower_paper_label: "papel",
                tower_open_editor: "Abrir en el editor",
                tower_overview_btn: "Vista general",
                tower_layout_rings: "Capas",
                tower_layout_grid: "Cuadrícula",
                tower_layout_sections: "Por tipo",
                tower_shuffle: "Desordenar",
                // Editor hints y menú contextual
                editor_character_title_hint: "Nombre del personaje…",
                editor_world_title_hint: "Nombre de la entrada…",
                editor_title_hint: "Título…",
                editor_subtitle_hint: "Descripción o subtítulo…",
                ctx_copy: "Copiar",
                ctx_paste: "Pegar",
                ctx_insert_resource: "Insertar recurso",
                // Overlays y avisos
                empty_project_hint:
                    "Proyecto en blanco — usa '+' en historia, personajes o mundo",
                exit_focus_btn: "Salir de concentración (Esc)",
                update_available: "Nueva versión {} disponible",
                update_download: "Descargar",
                update_ignore: "Ignorar",
                // Pantalla de inicio
                start_win_home: "Estudio de Proyectos",
                start_win_template: "Elegir Plantilla",
                start_win_name: "Nuevo Proyecto",
                start_kicker: "BABYLON · NOVEL STUDIO",
                start_heading: "Proyectos y Manuscritos",
                start_recents_title: "PROYECTOS RECIENTES",
                start_open_file: "Abrir archivo…",
                start_no_recents: "Aún no hay proyectos recientes",
                start_no_recents_hint:
                    "Crea un proyecto nuevo o abre un archivo .novel existente.",
                start_recent_fallback: "Proyecto",
                start_new_project_title: "NUEVO PROYECTO",
                start_new_project_desc:
                    "Inicia una obra con carpetas, plantillas de fichas y formato listos.",
                start_from_template: "Crear desde plantilla…",
                start_quick_blank: "Proyecto en blanco rápido",
                start_templates_avail: "PLANTILLAS DISPONIBLES",
                start_select_tpl_hint: "Selecciona el punto de partida de tu proyecto",
                start_back: "← Volver",
                start_continue: "Continuar →",
                start_tpl_prefix: "Plantilla",
                start_project_name_lbl: "Nombre del proyecto",
                start_project_name_hint: "Ej. Crónicas de Babel",
                start_create_project: "Crear proyecto",
                tpl_blank_title: "Proyecto en blanco",
                tpl_blank_tag: "VACÍO",
                tpl_blank_summary:
                    "Empieza desde cero y arma tu propia estructura de capítulos, personajes y mundo.",
                tpl_blank_hint: "Estructura: limpia · Lista para añadir secciones",
                tpl_ln_title: "Novela ligera",
                tpl_ln_tag: "FICCIÓN",
                tpl_ln_summary:
                    "Incluye un primer capítulo listo para escribir, ficha de protagonista y entrada de mundo.",
                tpl_ln_hint: "Estructura: Historia (Cap. 1) · Personajes (1) · Mundo (1)",
                tpl_wb_title: "Biblia de mundo",
                tpl_wb_tag: "WORLDBUILDING",
                tpl_wb_summary:
                    "Enfocado en construir el universo primero: fichas de personajes y entradas de mundo.",
                tpl_wb_hint: "Estructura: Personajes (1) · Mundo (1)",
                default_chapter_1: "Capítulo 1",
                default_protagonist: "Protagonista",
                default_setting: "Escenario principal",
                default_key_char: "Personaje clave",
                default_region: "Región / Facción",
                menu_find: "Buscar y reemplazar",
                find_tip: "Buscar y reemplazar (Ctrl+H)",
                find_placeholder: "Buscar…",
                find_replace_placeholder: "Reemplazar…",
                find_search: "Buscar",
                find_replace: "Reemplazar",
                find_replace_all: "Reemplazar todo",
                find_whole_word: "Palabra completa",
                find_next: "Siguiente",
                find_prev: "Anterior",
                find_none: "Sin resultados",
                find_matches_label: "coincidencias",
            },
            Language::English => Translations {
                app_title: crate::channel::APP_NAME,
                // Menu
                menu_file: "File",
                menu_new: "New",
                menu_open: "Open…",
                menu_save: "Save",
                menu_save_as: "Save As…",
                menu_export: "Export Clean Text…",
                menu_paragraph: "Paragraph",
                menu_insert: "Insert",
                menu_view: "View",
                menu_show_workbench: "Workbench panel",
                menu_show_panel: "Format panel",
                menu_margins: "Margin guides",
                menu_drop_cap: "Large drop cap",
                menu_focus_mode: "Focus mode",
                menu_paper: "Paper",
                menu_paper_white: "White",
                menu_paper_cream: "Cream",
                menu_paper_dark: "Dark",
                menu_preferences: "Preferences",
                // Settings
                pref_title: "Settings",
                pref_tab_appearance: "Appearance",
                pref_tab_interface: "Interface",
                pref_tab_assistant: "Assistant",
                pref_tab_updates: "Updates",
                pref_themes: "Themes",
                pref_custom_colors: "Custom Colors",
                pref_language: "Language / Idioma",
                pref_updates_section: "Updates",
                pref_check_updates: "Notify me when a new version is available",
                pref_performance: "Performance",
                pref_show_fps: "Show FPS",
                pref_collapse_blank:
                    "Remove blank lines between paragraphs when opening and typing",
                pref_frame_pace: "Frame pacing",
                pref_vsync: "Vsync (recommended)",
                pref_cap60: "Cap 60 FPS",
                pref_cap120: "Cap 120 FPS",
                pref_uncapped: "Uncapped",
                pref_frame_pace_hint: "On a 60 Hz display, Vsync tops out at 60. 100+ FPS needs Uncapped or a 120/144 Hz monitor. Switching Vsync or Uncapped applies after restart.",
                color_bg: "Background",
                color_panel: "Panels and Bars",
                color_tab_bar: "Tab Bar",
                color_editor: "Editor Background",
                color_card: "Windows",
                color_active: "Active Item",
                color_border: "Borders & Lines",
                color_accent: "Accent",
                color_text: "Text",
                color_muted: "Secondary Text",
                // Workbench
                wb_story: "story",
                wb_characters: "characters",
                wb_worldbuilding: "worldbuilding",
                wb_resources: "resources",
                wb_drafts: "drafts",
                wb_outline: "outline",
                wb_notes: "notes",
                wb_add_category: "category",
                wb_trash: "trash",
                wb_title: "WORKBENCH",
                wb_window_title: "Workbench",
                wb_rename: "Rename",
                wb_delete: "Delete",
                wb_restore: "Restore",
                wb_delete_forever: "Delete permanently",
                wb_empty_trash: "Empty",
                wb_selected_suffix: "item(s) selected",
                wb_all_trash: "the entire trash",
                wb_import_unavailable:
                    "Importing resources from disk is available in the desktop version.",
                wb_shelf: "shelf",
                wb_new_shelf: "New shelf",
                wb_move_to_shelf: "Move to shelf",
                wb_no_shelf: "Remove from shelf",
                wb_shelf_delete: "Delete shelf (files stay)",
                wb_add_file: "File",
                wb_add_shelf: "Shelf",
                wb_add_map: "Map",
                wb_add_resource: "Resource",
                menu_notes: "Notes panel",
                menu_notes_on_page: "Notes on page",
                notes_title: "Page notes",
                notes_add: "Note",
                notes_place: "Place on page",
                notes_cancel_place: "Cancel placing",
                notes_placing_hint: "Click on the page to stick the note.",
                notes_hint: "Drag notes over the page; click to bring one to the front.",
                notes_empty: "No notes yet.",
                notes_page: "Page",
                notes_placeholder: "Write a quick note…",
                notes_front: "Bring to front",
                notes_back: "Send to back",
                notes_delete: "Delete note",
                notes_no_quote: "(no quoted text)",
                editor_comment: "Comment selection",
                // Format panel
                panel_title: "FORMAT",
                panel_window_title: "Format",
                panel_page: "Page",
                panel_text: "Text",
                panel_header_footer: "Header & Footer",
                panel_stats: "Statistics",
                panel_preview: "Preview",
                panel_preview_empty: "No preview",
                // Page section
                page_image_section: "Featured image",
                page_image_placement: "Placement",
                page_image_none: "No image",
                page_image_top_left: "Top left",
                page_image_top: "Top",
                page_image_top_right: "Top right",
                page_image_left: "Left",
                page_image_center: "Center",
                page_image_right: "Right",
                page_image_bottom_left: "Bottom left",
                page_image_bottom: "Bottom",
                page_image_bottom_right: "Bottom right",
                page_image_full: "Full page",
                page_image_file: "File",
                page_image_scale: "Size",
                page_image_hint: "Drag the image over the text: it snaps to the nearest paragraph and the text reflows live. Release to confirm.",
                page_image_delete: "Remove image",
                page_width: "Width",
                page_height: "Height",
                page_margins_hint: "Margins (distance from text to edge)",
                margin_top: "Top",
                margin_bottom: "Bottom",
                margin_left: "Left",
                margin_right: "Right",
                // Text section
                font_default: "Default",
                text_size: "Size",
                text_line_spacing: "Line spacing",
                text_letter_spacing: "Letter spacing",
                text_indent: "Indent (mm)",
                text_alignment: "General alignment",
                // Header & Footer section
                hf_header: "Header",
                hf_subtitle: "Subtitle / description",
                hf_footer: "Footer",
                hf_first_page: "Show on first page",
                hf_placeholders: "Placeholders: {page} {total} {title}",
                // Statistics section
                stats_pages: "Pages:",
                stats_words: "Words:",
                stats_chars: "Characters:",
                stats_no_spaces: "No spaces:",
                // Tower 3D
                tower_title: "BOARD",
                tower_empty_title: "No papers yet",
                tower_empty_subtitle:
                    "Create chapters, characters, or worldbuilding entries to see the board",
                tower_hint_selected: "Scroll: zoom in / out · Esc: overview",
                tower_hint_overview: "Click a paper to travel · Scroll: zoom in / out",
                tower_paper_label: "paper",
                tower_open_editor: "Open in editor",
                tower_overview_btn: "Overview",
                tower_layout_rings: "Layers",
                tower_layout_grid: "Grid",
                tower_layout_sections: "By type",
                tower_shuffle: "Shuffle",
                // Editor hints and context menu
                editor_character_title_hint: "Character name…",
                editor_world_title_hint: "Entry name…",
                editor_title_hint: "Title…",
                editor_subtitle_hint: "Description or subtitle…",
                ctx_copy: "Copy",
                ctx_paste: "Paste",
                ctx_insert_resource: "Insert resource",
                // Overlays and notices
                empty_project_hint:
                    "Blank project — use '+' in story, characters, or worldbuilding",
                exit_focus_btn: "Exit focus mode (Esc)",
                update_available: "New version {} available",
                update_download: "Download",
                update_ignore: "Ignore",
                // Start screen
                start_win_home: "Project Studio",
                start_win_template: "Choose Template",
                start_win_name: "New Project",
                start_kicker: "BABYLON · NOVEL STUDIO",
                start_heading: "Projects & Manuscripts",
                start_recents_title: "RECENT PROJECTS",
                start_open_file: "Open file…",
                start_no_recents: "No recent projects yet",
                start_no_recents_hint:
                    "Create a new project or open an existing .novel file.",
                start_recent_fallback: "Project",
                start_new_project_title: "NEW PROJECT",
                start_new_project_desc:
                    "Start a manuscript with folders, sheet templates, and formatting ready.",
                start_from_template: "Create from template…",
                start_quick_blank: "Quick blank project",
                start_templates_avail: "AVAILABLE TEMPLATES",
                start_select_tpl_hint: "Choose the starting point for your project",
                start_back: "← Back",
                start_continue: "Continue →",
                start_tpl_prefix: "Template",
                start_project_name_lbl: "Project name",
                start_project_name_hint: "E.g. Chronicles of Babel",
                start_create_project: "Create project",
                tpl_blank_title: "Blank project",
                tpl_blank_tag: "EMPTY",
                tpl_blank_summary:
                    "Start from scratch and build your own structure of chapters, characters, and world.",
                tpl_blank_hint: "Structure: clean · Ready to add sections",
                tpl_ln_title: "Light novel",
                tpl_ln_tag: "FICTION",
                tpl_ln_summary:
                    "Includes a first chapter ready to write, protagonist sheet, and world entry.",
                tpl_ln_hint: "Structure: Story (Ch. 1) · Characters (1) · Worldbuilding (1)",
                tpl_wb_title: "World bible",
                tpl_wb_tag: "WORLDBUILDING",
                tpl_wb_summary:
                    "Focused on building the universe first: character sheets and world entries.",
                tpl_wb_hint: "Structure: Characters (1) · Worldbuilding (1)",
                default_chapter_1: "Chapter 1",
                default_protagonist: "Protagonist",
                default_setting: "Main setting",
                default_key_char: "Key character",
                default_region: "Region / Faction",
                menu_find: "Find and replace",
                find_tip: "Find and replace (Ctrl+H)",
                find_placeholder: "Find…",
                find_replace_placeholder: "Replace…",
                find_search: "Find",
                find_replace: "Replace",
                find_replace_all: "Replace all",
                find_whole_word: "Whole word",
                find_next: "Next",
                find_prev: "Previous",
                find_none: "No results",
                find_matches_label: "matches",
            },
            Language::Portuguese => Translations {
                app_title: crate::channel::APP_NAME,
                // Menu
                menu_file: "Arquivo",
                menu_new: "Novo",
                menu_open: "Abrir…",
                menu_save: "Salvar",
                menu_save_as: "Salvar como…",
                menu_export: "Exportar texto limpo…",
                menu_paragraph: "Parágrafo",
                menu_insert: "Inserir",
                menu_view: "Exibir",
                menu_show_workbench: "Painel de trabalho",
                menu_show_panel: "Painel de formatação",
                menu_margins: "Guias de margem",
                menu_drop_cap: "Capitular grande",
                menu_focus_mode: "Modo concentração",
                menu_paper: "Papel",
                menu_paper_white: "Branco",
                menu_paper_cream: "Creme",
                menu_paper_dark: "Escuro",
                menu_preferences: "Preferências",
                // Configurações
                pref_title: "Configurações",
                pref_tab_appearance: "Aparência",
                pref_tab_interface: "Interface",
                pref_tab_assistant: "Assistente",
                pref_tab_updates: "Atualizações",
                pref_themes: "Temas",
                pref_custom_colors: "Cores personalizadas",
                pref_language: "Idioma / Language",
                pref_updates_section: "Atualizações",
                pref_check_updates: "Avisar-me sobre novas versões",
                pref_performance: "Desempenho",
                pref_show_fps: "Mostrar FPS",
                pref_collapse_blank:
                    "Remover linhas vazias entre parágrafos ao abrir e ao digitar",
                pref_frame_pace: "Sincronização",
                pref_vsync: "Vsync (recomendado)",
                pref_cap60: "Limite 60 FPS",
                pref_cap120: "Limite 120 FPS",
                pref_uncapped: "Sem limite",
                pref_frame_pace_hint: "Num monitor de 60 Hz, o Vsync chega a 60. 100+ FPS só sem limite ou num monitor de 120/144 Hz. Mudar Vsync ou Sem limite aplica-se ao reiniciar.",
                color_bg: "Fundo",
                color_panel: "Painéis e barras",
                color_tab_bar: "Barra de abas",
                color_editor: "Fundo do editor",
                color_card: "Janelas",
                color_active: "Item ativo",
                color_border: "Bordas e linhas",
                color_accent: "Acento",
                color_text: "Texto",
                color_muted: "Texto secundário",
                // Workbench
                wb_story: "história",
                wb_characters: "personagens",
                wb_worldbuilding: "mundo",
                wb_resources: "recursos",
                wb_drafts: "rascunhos",
                wb_outline: "esquema",
                wb_notes: "notas",
                wb_add_category: "categoria",
                wb_trash: "lixeira",
                wb_title: "ÁREA DE TRABALHO",
                wb_window_title: "Área de trabalho",
                wb_rename: "Renomear",
                wb_delete: "Excluir",
                wb_restore: "Restaurar",
                wb_delete_forever: "Excluir permanentemente",
                wb_empty_trash: "Esvaziar",
                wb_selected_suffix: "item(ns) selecionado(s)",
                wb_all_trash: "toda a lixeira",
                wb_import_unavailable:
                    "Importar recursos do disco está disponível na versão para desktop.",
                wb_shelf: "estante",
                wb_new_shelf: "Nova estante",
                wb_move_to_shelf: "Mover para estante",
                wb_no_shelf: "Remover da estante",
                wb_shelf_delete: "Excluir estante (os arquivos ficam)",
                wb_add_file: "Arquivo",
                wb_add_shelf: "Estante",
                wb_add_map: "Mapa",
                wb_add_resource: "Recurso",
                menu_notes: "Painel de notas",
                menu_notes_on_page: "Notas na página",
                notes_title: "Notas da página",
                notes_add: "Nota",
                notes_place: "Colocar na página",
                notes_cancel_place: "Cancelar colocação",
                notes_placing_hint: "Clique na página para colar a nota.",
                notes_hint: "Arraste as notas sobre a página; clique para trazê-las à frente.",
                notes_empty: "Sem notas ainda.",
                notes_page: "Pág.",
                notes_placeholder: "Escreva uma nota rápida…",
                notes_front: "Trazer para a frente",
                notes_back: "Enviar para o fundo",
                notes_delete: "Excluir nota",
                notes_no_quote: "(sem texto citado)",
                editor_comment: "Comentar seleção",
                // Painel de formatação
                panel_title: "FORMATO",
                panel_window_title: "Formato",
                panel_page: "Página",
                panel_text: "Texto",
                panel_header_footer: "Cabeçalho e rodapé",
                panel_stats: "Estatísticas",
                panel_preview: "Visualização",
                panel_preview_empty: "Sem visualização",
                // Seção Página
                page_image_section: "Imagem em destaque",
                page_image_placement: "Posição",
                page_image_none: "Sem imagem",
                page_image_top_left: "Acima à esquerda",
                page_image_top: "Acima",
                page_image_top_right: "Acima à direita",
                page_image_left: "Esquerda",
                page_image_center: "Centro",
                page_image_right: "Direita",
                page_image_bottom_left: "Abaixo à esquerda",
                page_image_bottom: "Abaixo",
                page_image_bottom_right: "Abaixo à direita",
                page_image_full: "Página inteira",
                page_image_file: "Arquivo",
                page_image_scale: "Tamanho",
                page_image_hint: "Arraste a imagem sobre o texto: ela se ancora ao parágrafo mais próximo e o texto se ajusta ao vivo. Solte para confirmar.",
                page_image_delete: "Remover imagem",
                page_width: "Largura",
                page_height: "Altura",
                page_margins_hint: "Margens (distância do texto até a borda)",
                margin_top: "Superior",
                margin_bottom: "Inferior",
                margin_left: "Esquerda",
                margin_right: "Direita",
                // Seção Texto
                font_default: "Padrão",
                text_size: "Tamanho",
                text_line_spacing: "Espaçamento entre linhas",
                text_letter_spacing: "Espaçamento entre letras",
                text_indent: "Recuo (mm)",
                text_alignment: "Alinhamento geral",
                // Seção Cabeçalho e rodapé
                hf_header: "Cabeçalho",
                hf_subtitle: "Subtítulo / descrição",
                hf_footer: "Rodapé",
                hf_first_page: "Mostrar na primeira página",
                hf_placeholders: "Marcadores: {pagina} {total} {titulo}",
                // Seção Estatísticas
                stats_pages: "Páginas:",
                stats_words: "Palavras:",
                stats_chars: "Caracteres:",
                stats_no_spaces: "Sem espaços:",
                // Quadro 3D
                tower_title: "QUADRO",
                tower_empty_title: "Ainda não há papéis",
                tower_empty_subtitle:
                    "Crie capítulos, personagens ou entradas de mundo para ver o quadro",
                tower_hint_selected: "Roda: aproximar / afastar · Esc: visão geral",
                tower_hint_overview: "Clique em um papel para viajar · Roda: aproximar / afastar",
                tower_paper_label: "papel",
                tower_open_editor: "Abrir no editor",
                tower_overview_btn: "Visão geral",
                tower_layout_rings: "Camadas",
                tower_layout_grid: "Grade",
                tower_layout_sections: "Por tipo",
                tower_shuffle: "Embaralhar",
                // Editor hints e menu de contexto
                editor_character_title_hint: "Nome do personagem…",
                editor_world_title_hint: "Nome da entrada…",
                editor_title_hint: "Título…",
                editor_subtitle_hint: "Descrição ou subtítulo…",
                ctx_copy: "Copiar",
                ctx_paste: "Colar",
                ctx_insert_resource: "Inserir recurso",
                // Overlays e avisos
                empty_project_hint:
                    "Projeto em branco — use '+' em história, personagens ou mundo",
                exit_focus_btn: "Sair do modo foco (Esc)",
                update_available: "Nova versão {} disponível",
                update_download: "Baixar",
                update_ignore: "Ignorar",
                // Tela inicial
                start_win_home: "Estúdio de Projetos",
                start_win_template: "Escolher Modelo",
                start_win_name: "Novo Projeto",
                start_kicker: "BABYLON · NOVEL STUDIO",
                start_heading: "Projetos e Manuscritos",
                start_recents_title: "PROJETOS RECENTES",
                start_open_file: "Abrir arquivo…",
                start_no_recents: "Ainda não há projetos recentes",
                start_no_recents_hint:
                    "Crie um projeto novo ou abra um arquivo .novel existente.",
                start_recent_fallback: "Projeto",
                start_new_project_title: "NOVO PROJETO",
                start_new_project_desc:
                    "Inicie uma obra com pastas, modelos de fichas e formatação prontos.",
                start_from_template: "Criar a partir de modelo…",
                start_quick_blank: "Projeto em branco rápido",
                start_templates_avail: "MODELOS DISPONÍVEIS",
                start_select_tpl_hint: "Selecione o ponto de partida do seu projeto",
                start_back: "← Voltar",
                start_continue: "Continuar →",
                start_tpl_prefix: "Modelo",
                start_project_name_lbl: "Nome do projeto",
                start_project_name_hint: "Ex. Crônicas de Babel",
                start_create_project: "Criar projeto",
                tpl_blank_title: "Projeto em branco",
                tpl_blank_tag: "VAZIO",
                tpl_blank_summary:
                    "Comece do zero e monte sua própria estrutura de capítulos, personagens e mundo.",
                tpl_blank_hint: "Estrutura: limpa · Pronta para adicionar seções",
                tpl_ln_title: "Light novel",
                tpl_ln_tag: "FICÇÃO",
                tpl_ln_summary:
                    "Inclui um primeiro capítulo pronto para escrever, ficha de protagonista e entrada de mundo.",
                tpl_ln_hint: "Estrutura: História (Cap. 1) · Personagens (1) · Mundo (1)",
                tpl_wb_title: "Bíblia de mundo",
                tpl_wb_tag: "WORLDBUILDING",
                tpl_wb_summary:
                    "Focado em construir o universo primeiro: fichas de personagens e entradas de mundo.",
                tpl_wb_hint: "Estrutura: Personagens (1) · Mundo (1)",
                default_chapter_1: "Capítulo 1",
                default_protagonist: "Protagonista",
                default_setting: "Cenário principal",
                default_key_char: "Personagem principal",
                default_region: "Região / Facção",
                menu_find: "Buscar e substituir",
                find_tip: "Buscar e substituir (Ctrl+H)",
                find_placeholder: "Buscar…",
                find_replace_placeholder: "Substituir…",
                find_search: "Buscar",
                find_replace: "Substituir",
                find_replace_all: "Substituir tudo",
                find_whole_word: "Palavra completa",
                find_next: "Próxima",
                find_prev: "Anterior",
                find_none: "Sem resultados",
                find_matches_label: "ocorrências",
            },
        }
    }
}

pub struct Translations {
    pub app_title: &'static str,
    // Menu
    pub menu_file: &'static str,
    pub menu_new: &'static str,
    pub menu_open: &'static str,
    pub menu_save: &'static str,
    pub menu_save_as: &'static str,
    pub menu_export: &'static str,
    pub menu_paragraph: &'static str,
    pub menu_insert: &'static str,
    pub menu_view: &'static str,
    pub menu_show_workbench: &'static str,
    pub menu_show_panel: &'static str,
    pub menu_margins: &'static str,
    pub menu_drop_cap: &'static str,
    pub menu_focus_mode: &'static str,
    pub menu_paper: &'static str,
    pub menu_paper_white: &'static str,
    pub menu_paper_cream: &'static str,
    pub menu_paper_dark: &'static str,
    pub menu_preferences: &'static str,
    // Ajustes
    pub pref_title: &'static str,
    pub pref_tab_appearance: &'static str,
    pub pref_tab_interface: &'static str,
    pub pref_tab_assistant: &'static str,
    pub pref_tab_updates: &'static str,
    pub pref_themes: &'static str,
    pub pref_custom_colors: &'static str,
    pub pref_language: &'static str,
    pub pref_updates_section: &'static str,
    pub pref_check_updates: &'static str,
    pub pref_performance: &'static str,
    pub pref_show_fps: &'static str,
    pub pref_collapse_blank: &'static str,
    pub pref_frame_pace: &'static str,
    pub pref_vsync: &'static str,
    pub pref_cap60: &'static str,
    pub pref_cap120: &'static str,
    pub pref_uncapped: &'static str,
    pub pref_frame_pace_hint: &'static str,
    pub color_bg: &'static str,
    pub color_panel: &'static str,
    pub color_tab_bar: &'static str,
    pub color_editor: &'static str,
    pub color_card: &'static str,
    pub color_active: &'static str,
    pub color_border: &'static str,
    pub color_accent: &'static str,
    pub color_text: &'static str,
    pub color_muted: &'static str,
    // Workbench
    pub wb_story: &'static str,
    pub wb_characters: &'static str,
    pub wb_worldbuilding: &'static str,
    pub wb_resources: &'static str,
    pub wb_drafts: &'static str,
    pub wb_outline: &'static str,
    pub wb_notes: &'static str,
    pub wb_add_category: &'static str,
    pub wb_trash: &'static str,
    pub wb_title: &'static str,
    pub wb_window_title: &'static str,
    pub wb_rename: &'static str,
    pub wb_delete: &'static str,
    pub wb_restore: &'static str,
    pub wb_delete_forever: &'static str,
    pub wb_empty_trash: &'static str,
    pub wb_selected_suffix: &'static str,
    pub wb_all_trash: &'static str,
    pub wb_import_unavailable: &'static str,
    pub wb_shelf: &'static str,
    pub wb_new_shelf: &'static str,
    pub wb_move_to_shelf: &'static str,
    pub wb_no_shelf: &'static str,
    pub wb_shelf_delete: &'static str,
    pub wb_add_file: &'static str,
    pub wb_add_shelf: &'static str,
    pub wb_add_map: &'static str,
    pub wb_add_resource: &'static str,
    // Sticky notes
    pub menu_notes: &'static str,
    pub menu_notes_on_page: &'static str,
    pub notes_title: &'static str,
    pub notes_add: &'static str,
    pub notes_place: &'static str,
    pub notes_cancel_place: &'static str,
    pub notes_placing_hint: &'static str,
    pub notes_hint: &'static str,
    pub notes_empty: &'static str,
    pub notes_page: &'static str,
    pub notes_placeholder: &'static str,
    pub notes_front: &'static str,
    pub notes_back: &'static str,
    pub notes_delete: &'static str,
    pub notes_no_quote: &'static str,
    pub editor_comment: &'static str,
    // Format panel
    pub panel_title: &'static str,
    pub panel_window_title: &'static str,
    pub panel_page: &'static str,
    pub panel_text: &'static str,
    pub panel_header_footer: &'static str,
    pub panel_stats: &'static str,
    pub panel_preview: &'static str,
    pub panel_preview_empty: &'static str,
    // Page section
    pub page_image_section: &'static str,
    pub page_image_placement: &'static str,
    pub page_image_none: &'static str,
    pub page_image_top_left: &'static str,
    pub page_image_top: &'static str,
    pub page_image_top_right: &'static str,
    pub page_image_left: &'static str,
    pub page_image_center: &'static str,
    pub page_image_right: &'static str,
    pub page_image_bottom_left: &'static str,
    pub page_image_bottom: &'static str,
    pub page_image_bottom_right: &'static str,
    pub page_image_full: &'static str,
    pub page_image_file: &'static str,
    pub page_image_scale: &'static str,
    pub page_image_hint: &'static str,
    pub page_image_delete: &'static str,
    pub page_width: &'static str,
    pub page_height: &'static str,
    pub page_margins_hint: &'static str,
    pub margin_top: &'static str,
    pub margin_bottom: &'static str,
    pub margin_left: &'static str,
    pub margin_right: &'static str,
    // Text section
    pub font_default: &'static str,
    pub text_size: &'static str,
    pub text_line_spacing: &'static str,
    pub text_letter_spacing: &'static str,
    pub text_indent: &'static str,
    pub text_alignment: &'static str,
    // Header & Footer section
    pub hf_header: &'static str,
    pub hf_subtitle: &'static str,
    pub hf_footer: &'static str,
    pub hf_first_page: &'static str,
    pub hf_placeholders: &'static str,
    // Statistics section
    pub stats_pages: &'static str,
    pub stats_words: &'static str,
    pub stats_chars: &'static str,
    pub stats_no_spaces: &'static str,
    // Tower 3D
    pub tower_title: &'static str,
    pub tower_empty_title: &'static str,
    pub tower_empty_subtitle: &'static str,
    pub tower_hint_selected: &'static str,
    pub tower_hint_overview: &'static str,
    pub tower_paper_label: &'static str,
    pub tower_open_editor: &'static str,
    pub tower_overview_btn: &'static str,
    pub tower_layout_rings: &'static str,
    pub tower_layout_grid: &'static str,
    pub tower_layout_sections: &'static str,
    pub tower_shuffle: &'static str,
    // Editor hints and context menu
    pub editor_character_title_hint: &'static str,
    pub editor_world_title_hint: &'static str,
    pub editor_title_hint: &'static str,
    pub editor_subtitle_hint: &'static str,
    pub ctx_copy: &'static str,
    pub ctx_paste: &'static str,
    pub ctx_insert_resource: &'static str,
    // Overlays and notices
    pub empty_project_hint: &'static str,
    pub exit_focus_btn: &'static str,
    pub update_available: &'static str,
    pub update_download: &'static str,
    pub update_ignore: &'static str,
    // Start screen
    pub start_win_home: &'static str,
    pub start_win_template: &'static str,
    pub start_win_name: &'static str,
    pub start_kicker: &'static str,
    pub start_heading: &'static str,
    pub start_recents_title: &'static str,
    pub start_open_file: &'static str,
    pub start_no_recents: &'static str,
    pub start_no_recents_hint: &'static str,
    pub start_recent_fallback: &'static str,
    pub start_new_project_title: &'static str,
    pub start_new_project_desc: &'static str,
    pub start_from_template: &'static str,
    pub start_quick_blank: &'static str,
    pub start_templates_avail: &'static str,
    pub start_select_tpl_hint: &'static str,
    pub start_back: &'static str,
    pub start_continue: &'static str,
    pub start_tpl_prefix: &'static str,
    pub start_project_name_lbl: &'static str,
    pub start_project_name_hint: &'static str,
    pub start_create_project: &'static str,
    pub tpl_blank_title: &'static str,
    pub tpl_blank_tag: &'static str,
    pub tpl_blank_summary: &'static str,
    pub tpl_blank_hint: &'static str,
    pub tpl_ln_title: &'static str,
    pub tpl_ln_tag: &'static str,
    pub tpl_ln_summary: &'static str,
    pub tpl_ln_hint: &'static str,
    pub tpl_wb_title: &'static str,
    pub tpl_wb_tag: &'static str,
    pub tpl_wb_summary: &'static str,
    pub tpl_wb_hint: &'static str,
    pub default_chapter_1: &'static str,
    pub default_protagonist: &'static str,
    pub default_setting: &'static str,
    pub default_key_char: &'static str,
    pub default_region: &'static str,
    pub menu_find: &'static str,
    pub find_tip: &'static str,
    pub find_placeholder: &'static str,
    pub find_replace_placeholder: &'static str,
    pub find_search: &'static str,
    pub find_replace: &'static str,
    pub find_replace_all: &'static str,
    pub find_whole_word: &'static str,
    pub find_next: &'static str,
    pub find_prev: &'static str,
    pub find_none: &'static str,
    pub find_matches_label: &'static str,
}