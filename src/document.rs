use crate::novel_format::NovelProjectData;
#[cfg(target_arch = "wasm32")]
use crate::novel_format::{decode_novel_bytes, encode_novel_bytes};
use crate::settings::{Alignment, PageFormat};
#[cfg(not(target_arch = "wasm32"))]
use crate::{
    novel_format::{
        encode_novel_bytes, ensure_novel_extension, is_novel_path, read_novel_file,
        write_novel_encoded, NOVEL_FORMAT_VERSION,
    },
    settings::{ChapterItem, OpenTab, ResourceItem, WorkbenchSection},
};
#[cfg(target_arch = "wasm32")]
use crate::{
    novel_format::NOVEL_FORMAT_VERSION,
    settings::{ChapterItem, OpenTab, WorkbenchSection},
};
use std::{ops::Range, path::PathBuf};
#[cfg(not(target_arch = "wasm32"))]
use std::{env, fs, io, path::Path};

/// Línea que fuerza un salto de página.
pub const PAGE_BREAK: &str = "===";

#[cfg(not(target_arch = "wasm32"))]
const RECENT_PROJECTS_FILE: &str = "recent_projects.json";

#[cfg(not(target_arch = "wasm32"))]
fn recent_projects_path() -> PathBuf {
    if let Ok(exe) = env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join(RECENT_PROJECTS_FILE);
        }
    }
    PathBuf::from(RECENT_PROJECTS_FILE)
}

/// Carga las rutas recientes guardadas en `recent_projects.json` y filtra las inexistentes.
pub fn load_recent_projects() -> Vec<PathBuf> {
    #[cfg(target_arch = "wasm32")]
    {
        Vec::new()
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let path = recent_projects_path();
        let Ok(content) = fs::read_to_string(&path) else {
            return Vec::new();
        };
        let Ok(raw_paths) = serde_json::from_str::<Vec<String>>(&content) else {
            return Vec::new();
        };
        let mut valid = Vec::new();
        for p_str in raw_paths {
            let p = PathBuf::from(p_str);
            if p.exists() && !valid.contains(&p) {
                valid.push(p);
            }
            if valid.len() >= 8 {
                break;
            }
        }
        valid
    }
}

/// Guarda la lista de rutas recientes en `recent_projects.json`.
pub fn save_recent_projects(paths: &[PathBuf]) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = paths;
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let serialized: Vec<String> = paths
            .iter()
            .take(8)
            .filter_map(|p| p.to_str().map(str::to_owned))
            .collect();
        if let Ok(json) = serde_json::to_string_pretty(&serialized) {
            let _ = fs::write(recent_projects_path(), json);
        }
    }
}

/// Estilos dentro de un párrafo. Se activan/desactivan con una marca doble:
/// `**negrita**`, `//cursiva//`, `__subrayado__`, `~~tachado~~`.
#[derive(Clone, Copy, PartialEq)]
pub enum Inline {
    Bold,
    Italic,
    Underline,
    Strike,
}

impl Inline {
    pub const ALL: [Inline; 4] = [Self::Bold, Self::Italic, Self::Underline, Self::Strike];

    pub fn token(self) -> &'static str {
        match self {
            Self::Bold => "**",
            Self::Italic => "//",
            Self::Underline => "__",
            Self::Strike => "~~",
        }
    }
}

#[derive(Clone, Copy, Default)]
pub struct Flags {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
}

impl Flags {
    fn toggle(&mut self, s: Inline) {
        match s {
            Inline::Bold => self.bold = !self.bold,
            Inline::Italic => self.italic = !self.italic,
            Inline::Underline => self.underline = !self.underline,
            Inline::Strike => self.strike = !self.strike,
        }
    }
}

/// Trozo de una línea: o es una marca (`**`...) o texto con sus estilos.
pub struct Span {
    pub range: Range<usize>,
    pub marker: bool,
    pub flags: Flags,
}

/// Parte una línea (sin la marca de alineación) en trozos de texto y marcas.
/// Los estilos se reinician en cada línea.
pub fn inline_spans(s: &str) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut flags = Flags::default();
    let (mut i, mut seg_start) = (0, 0);
    while i < s.len() {
        let rest = &s[i..];
        if let Some(tok) = Inline::ALL.iter().find(|t| rest.starts_with(t.token())) {
            if seg_start < i {
                spans.push(Span {
                    range: seg_start..i,
                    marker: false,
                    flags,
                });
            }
            flags.toggle(*tok);
            let len = tok.token().len();
            spans.push(Span {
                range: i..i + len,
                marker: true,
                flags,
            });
            i += len;
            seg_start = i;
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    if seg_start < s.len() {
        spans.push(Span {
            range: seg_start..s.len(),
            marker: false,
            flags,
        });
    }
    spans
}

/// Separa la marca de alineación (si la hay) del contenido de una línea.
pub fn split_marker(line: &str) -> (Option<Alignment>, &str) {
    for a in Alignment::ALL {
        if let Some(rest) = line.strip_prefix(a.marker()) {
            return (Some(a), rest);
        }
    }
    (None, line)
}

/// Nivel de título markdown: 1 = `# `, 2 = `## `, 3 = `### `.
/// Tiene que ir al inicio de la línea (después de la marca de alineación) y
/// llevar un espacio; hasta `######`.
pub fn heading_level(line: &str) -> Option<u8> {
    let hashes = line.bytes().take_while(|&b| b == b'#').count();
    if (1..=6).contains(&hashes) && line.as_bytes().get(hashes) == Some(&b' ') {
        Some(hashes as u8)
    } else {
        None
    }
}

/// Tamaño fijo del texto normal (no configurable).
pub const TEXT_SIZE: f32 = 12.0;

/// Tamaño fijo del título de página (la banda superior de la hoja).
pub const PAGE_TITLE_SIZE: f32 = 22.0;

/// Tamaño fijo de la descripción de página (la banda bajo el título).
pub const PAGE_DESC_SIZE: f32 = 16.0;

/// Tamaño fijo de cada nivel de título markdown: `#` = 20, `##` = 16,
/// `###` = 14 y del cuarto nivel en adelante el del texto normal.
pub fn heading_size(level: u8) -> f32 {
    match level {
        1 => 20.0,
        2 => 16.0,
        3 => 14.0,
        _ => TEXT_SIZE,
    }
}

/// Bytes del prefijo (`#`… más el espacio).
pub fn heading_prefix_len(level: u8) -> usize {
    level as usize + 1
}

/// Si una línea es una inserción de recurso `![titulo](resources/archivo)`, devuelve `(titulo, archivo)`.
pub fn parse_resource_line(line: &str) -> Option<(&str, &str)> {
    let trimmed = split_marker(line).1.trim();
    let rest = trimmed.strip_prefix("![")?;
    let (alt, after_bracket) = rest.split_once("](")?;
    let target = after_bracket.strip_suffix(')')?;
    let file = target.strip_prefix("resources/")?;
    if file.is_empty() || file.contains('/') || file.contains('\\') {
        return None;
    }
    Some((alt, file))
}

/// Quita las marcas de estilo de una línea.
fn strip_inline(s: &str) -> String {
    inline_spans(s)
        .into_iter()
        .filter(|sp| !sp.marker)
        .map(|sp| &s[sp.range])
        .collect()
}

/// Texto visible de una línea: sin marca de alineación ni marcas de estilo.
pub fn plain_line(line: &str) -> String {
    strip_inline(split_marker(line).1)
}

/// Texto sin marcas de alineación, de estilo, saltos de página ni líneas de recurso.
fn clean_text(text: &str) -> String {
    text.split('\n')
        .map(|l| split_marker(l).1)
        .filter(|l| l.trim() != PAGE_BREAK && parse_resource_line(l).is_none())
        .map(strip_inline)
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(not(target_arch = "wasm32"))]
fn format_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".formato.json");
    PathBuf::from(s)
}

/// Devuelve `<Nombre>.resources` junto al archivo del proyecto.
#[cfg(not(target_arch = "wasm32"))]
pub fn resources_dir_for_project_path(project_path: Option<&Path>, project_name: &str) -> PathBuf {
    if let Some(p) = project_path {
        let stem = p
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("proyecto");
        let parent = p.parent().unwrap_or_else(|| Path::new("."));
        return parent.join(format!("{stem}.resources"));
    }

    let clean_name = project_name.trim();
    let base = if clean_name.is_empty() {
        "Sin título"
    } else {
        clean_name
    };
    let exe_dir = env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| PathBuf::from("."));
    exe_dir.join(format!("{base}.resources"))
}

/// Copia un archivo externo a `<Nombre>.resources\<archivo>` evitando colisiones de nombre.
#[cfg(not(target_arch = "wasm32"))]
pub fn copy_resource_to_dir(source: &Path, resources_dir: &Path) -> io::Result<String> {
    fs::create_dir_all(resources_dir)?;
    let orig_name = source
        .file_name()
        .and_then(|n| n.to_str())
        .filter(|n| !n.is_empty())
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "Nombre de archivo inválido"))?;

    let mut candidate = PathBuf::from(orig_name);
    let mut counter = 1usize;
    while resources_dir.join(&candidate).exists() {
        let stem = source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("recurso");
        let ext = source.extension().and_then(|e| e.to_str()).unwrap_or("");
        candidate = if ext.is_empty() {
            PathBuf::from(format!("{stem}_{counter}"))
        } else {
            PathBuf::from(format!("{stem}_{counter}.{ext}"))
        };
        counter += 1;
    }

    let dest = resources_dir.join(&candidate);
    fs::copy(source, &dest)?;
    Ok(candidate.to_string_lossy().into_owned())
}

#[cfg(target_arch = "wasm32")]
fn trigger_browser_download(filename: &str, bytes: &[u8], mime: &str) -> Result<(), String> {
    use wasm_bindgen::JsCast;

    let window = web_sys::window().ok_or("No window available")?;
    let document = window.document().ok_or("No document available")?;

    let array = js_sys::Uint8Array::from(bytes);
    let parts = js_sys::Array::new();
    parts.push(&array.buffer());

    let opts = web_sys::BlobPropertyBag::new();
    opts.set_type(mime);

    let blob = web_sys::Blob::new_with_u8_array_sequence_and_options(&parts, &opts)
        .map_err(|_| "Failed to create Blob")?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)
        .map_err(|_| "Failed to create object URL")?;

    let anchor = document
        .create_element("a")
        .map_err(|_| "Failed to create anchor element")?
        .dyn_into::<web_sys::HtmlAnchorElement>()
        .map_err(|_| "Failed to cast anchor element")?;

    anchor.set_href(&url);
    anchor.set_download(filename);

    let body = document.body().ok_or("No document body")?;
    body.append_child(&anchor)
        .map_err(|_| "Failed to append anchor")?;
    anchor.click();
    let _ = body.remove_child(&anchor);
    let _ = web_sys::Url::revoke_object_url(&url);

    Ok(())
}

#[cfg(target_arch = "wasm32")]
fn parse_imported_bytes(
    filename: &str,
    bytes: &[u8],
    default_format: &PageFormat,
) -> Result<NovelProjectData, String> {
    let lower = filename.to_ascii_lowercase();
    let has_novel_magic = bytes.len() >= 10 && &bytes[..10] == b"NOVELBAAL\0";

    if lower.ends_with(".novel") || has_novel_magic {
        let mut data = decode_novel_bytes(bytes).map_err(|e| e.to_string())?;
        data.format.sanitize();
        if data.project_name.trim().is_empty() {
            data.project_name = PathBuf::from(filename)
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("Sin título")
                .to_owned();
        }
        return Ok(data);
    }

    let raw_text = String::from_utf8(bytes.to_vec()).map_err(|e| e.to_string())?;
    let normalized = raw_text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let mut fmt = default_format.clone();
    fmt.sanitize();
    let stem = PathBuf::from(filename)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("Sin título")
        .to_owned();
    let title = if fmt.header.trim().is_empty() {
        stem.clone()
    } else {
        fmt.header.clone()
    };

    Ok(NovelProjectData {
        version: NOVEL_FORMAT_VERSION,
        project_name: stem,
        format: fmt,
        chapters: vec![ChapterItem::new(1, title, normalized)],
        characters: Vec::new(),
        worldbuilding: Vec::new(),
        drafts: Vec::new(),
        outline: Vec::new(),
        notes: Vec::new(),
        shelves: std::collections::BTreeMap::new(),
        categories: crate::settings::legacy_categories(),
        sticky_notes: Vec::new(),
        resources: Vec::new(),
        book_author: String::new(),
        book_synopsis: String::new(),
        book_tagline: String::new(),
        book_publisher: String::new(),
        book_year: String::new(),
        book_cover: None,
        book_back_cover: None,
        cartography: None,
        maps: Vec::new(),
        trash: Vec::new(),
        open_tabs: vec![OpenTab {
            section: WorkbenchSection::Story,
            index: 0,
        }],
        active_section: Some(WorkbenchSection::Story),
        active_index: Some(0),
        ai_summaries: None,
    })
}

/// Abre un selector de archivo en el navegador y devuelve el receptor con el proyecto cargado.
#[cfg(target_arch = "wasm32")]
pub fn open_novel_web_dialog(
    ctx: &eframe::egui::Context,
    default_format: &PageFormat,
) -> Result<
    std::sync::mpsc::Receiver<Result<(String, NovelProjectData), String>>,
    String,
> {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::mpsc;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;

    let window = web_sys::window().ok_or("No window available")?;
    let document = window.document().ok_or("No document available")?;
    let body = document.body().ok_or("No document body")?;

    let input = document
        .create_element("input")
        .map_err(|_| "No se pudo crear el input de archivo")?
        .dyn_into::<web_sys::HtmlInputElement>()
        .map_err(|_| "El elemento no es HtmlInputElement")?;

    input.set_type("file");
    input.set_accept(".novel,.txt,.md");
    let _ = input.style().set_property("position", "fixed");
    let _ = input.style().set_property("left", "0");
    let _ = input.style().set_property("top", "0");
    let _ = input.style().set_property("width", "1px");
    let _ = input.style().set_property("height", "1px");
    let _ = input.style().set_property("opacity", "0.001");
    body.append_child(&input)
        .map_err(|_| "No se pudo adjuntar el input al DOM")?;

    let (tx, rx) = mpsc::channel::<Result<(String, NovelProjectData), String>>();
    let ctx_rc = Rc::new(ctx.clone());
    let fmt_rc = Rc::new(default_format.clone());
    let input_holder: Rc<RefCell<Option<web_sys::HtmlInputElement>>> =
        Rc::new(RefCell::new(Some(input.clone())));
    let body_rc = Rc::new(body.clone());

    // No captura nada, así que es `Copy` y se puede usar dentro de varias closures.
    let schedule_repaint = |egui_ctx: &eframe::egui::Context| {
        egui_ctx.request_repaint();
        if let Some(win) = web_sys::window() {
            let c = egui_ctx.clone();
            let cb = Closure::<dyn FnMut()>::once(move || {
                c.request_repaint();
            });
            let _ = win.set_timeout_with_callback_and_timeout_and_arguments_0(
                cb.as_ref().unchecked_ref(),
                10,
            );
            cb.forget();
        }
    };

    let on_change = Closure::<dyn FnMut(web_sys::Event)>::once({
        let input_holder = input_holder.clone();
        let body_rc = body_rc.clone();
        let tx = tx;
        let ctx_rc = ctx_rc.clone();
        let fmt_rc = fmt_rc.clone();

        move |_event: web_sys::Event| {
            let maybe_input = input_holder.borrow_mut().take();
            let Some(inp) = maybe_input else {
                return;
            };

            // Closure con sus propias copias de `inp` y `body_rc` (move),
            // y clonable para poder entregarle una copia a `on_load`.
            let remove_input = {
                let inp = inp.clone();
                let body_rc = body_rc.clone();
                move || {
                    let _ = body_rc.remove_child(&inp);
                }
            };

            let Some(files) = inp.files() else {
                remove_input();
                return;
            };
            let Some(file) = files.get(0) else {
                remove_input();
                return;
            };

            let filename = file.name();
            let Ok(reader) = web_sys::FileReader::new() else {
                let _ = tx.send(Err("No se pudo iniciar FileReader".into()));
                schedule_repaint(&ctx_rc);
                remove_input();
                return;
            };

            let reader_ref = reader.clone();
            let ctx_onload = ctx_rc.clone();
            let fmt_onload = fmt_rc.clone();
            let filename_onload = filename.clone();
            let remove_input_load = remove_input.clone();
            let tx_load = tx.clone();

            let on_load = Closure::<dyn FnMut(web_sys::Event)>::once(move |_e: web_sys::Event| {
                let res = match reader_ref.result() {
                    Ok(val) => {
                        let array = js_sys::Uint8Array::new(&val);
                        let bytes = array.to_vec();
                        parse_imported_bytes(&filename_onload, &bytes, &fmt_onload)
                            .map(|data| (filename_onload.clone(), data))
                    }
                    Err(_) => Err("Error al leer el contenido del archivo".into()),
                };

                let _ = tx_load.send(res);
                schedule_repaint(&ctx_onload);
                remove_input_load();
            });

            reader.set_onload(Some(on_load.as_ref().unchecked_ref()));
            on_load.forget();

            if reader.read_as_array_buffer(&file).is_err() {
                let _ = tx.send(Err("No se pudo leer el archivo seleccionado".into()));
                schedule_repaint(&ctx_rc);
                remove_input();
            }
        }
    });

    input.set_onchange(Some(on_change.as_ref().unchecked_ref()));
    on_change.forget();

    input.click();
    Ok(rx)
}

/// Conteos que se muestran en la barra de estado.
pub struct Stats {
    pub chars: usize,
    pub words: usize,
    pub paragraphs: usize,
}

/// Nombre vacío o el marcador que el editor usa cuando todavía no hay archivo.
pub(crate) fn is_untitled_name(name: &str) -> bool {
    matches!(
        name.trim(),
        "" | "Sin título" | "Sin titulo" | "Untitled" | "Sem título"
    )
}

/// El documento abierto: su texto, su formato y si hay cambios sin guardar.
pub struct Document {
    pub text: String,
    pub format: PageFormat,
    pub path: Option<PathBuf>,
    pub project_name: Option<String>,
    pub dirty: bool,
    pub status: String,
    /// Hash del último .novel escrito; evita reescribir el mismo contenido.
    #[cfg(not(target_arch = "wasm32"))]
    last_saved_hash: Option<u64>,
}

impl Document {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            format: PageFormat::default(),
            path: None,
            project_name: None,
            dirty: false,
            status: String::from("Listo"),
            #[cfg(not(target_arch = "wasm32"))]
            last_saved_hash: None,
        }
    }

    pub fn resources_dir(&self) -> PathBuf {
        #[cfg(target_arch = "wasm32")]
        {
            PathBuf::from("resources")
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            resources_dir_for_project_path(self.path.as_deref(), &self.title())
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn import_resource_file(&mut self, source: &Path) -> io::Result<ResourceItem> {
        let res_dir = self.resources_dir();
        let file_name = copy_resource_to_dir(source, &res_dir)?;
        let title = source
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&file_name)
            .to_owned();
        let is_image = ResourceItem::is_supported_image_path(source);
        self.dirty = true;
        self.status = format!("Recurso añadido: {file_name}");
        Ok(ResourceItem::new(title, file_name, is_image))
    }

    pub fn stats(&self) -> Stats {
        let text = clean_text(&self.text);
        Stats {
            // Sin espacios: es lo útil para texto japonés, donde no hay palabras separadas.
            chars: text.chars().filter(|c| !c.is_whitespace()).count(),
            words: text.split_whitespace().count(),
            paragraphs: text.lines().filter(|l| !l.trim().is_empty()).count(),
        }
    }

    pub fn title(&self) -> String {
        if let Some(name) = &self.project_name {
            let trimmed = name.trim();
            if !trimmed.is_empty() && !is_untitled_name(trimmed) {
                return trimmed.to_owned();
            }
        }
        self.path
            .as_ref()
            .and_then(|p| p.file_stem())
            .and_then(|n| n.to_str())
            .unwrap_or("Sin título")
            .to_owned()
    }

    pub fn set_project_name(&mut self, name: &str) {
        let clean = name.trim();
        if clean.is_empty() {
            return;
        }
        self.project_name = Some(clean.to_owned());
        self.dirty = true;
    }

    pub fn window_title(&self) -> String {
        let mark = if self.dirty { "*" } else { "" };
        format!("{mark}{} - Editor de Novelas Ligeras", self.title())
    }

    pub fn confirm_discard(&self) -> bool {
        if !self.dirty {
            return true;
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            rfd::MessageDialog::new()
                .set_title("Cambios sin guardar")
                .set_description("Hay cambios sin guardar. ¿Descartarlos?")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
        }
        #[cfg(target_arch = "wasm32")]
        {
            web_sys::window()
                .and_then(|w| {
                    w.confirm_with_message("Hay cambios sin guardar. ¿Descartarlos?")
                        .ok()
                })
                .unwrap_or(true)
        }
    }

    pub fn confirm_delete(&self, label: &str) -> bool {
        #[cfg(not(target_arch = "wasm32"))]
        {
            rfd::MessageDialog::new()
                .set_title("Eliminar elemento")
                .set_description(format!("¿Eliminar \"{label}\"? Esta acción no se puede deshacer."))
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
        }
        #[cfg(target_arch = "wasm32")]
        {
            web_sys::window()
                .and_then(|w| {
                    w.confirm_with_message(&format!(
                        "¿Eliminar \"{label}\"? Esta acción no se puede deshacer."
                    ))
                    .ok()
                })
                .unwrap_or(true)
        }
    }

    pub fn new_doc(&mut self) {
        if !self.confirm_discard() {
            return;
        }
        let mut fmt = self.format.clone();
        fmt.sanitize();
        self.text.clear();
        self.format = fmt;
        self.path = None;
        self.project_name = None;
        self.dirty = false;
        self.status = "Documento nuevo".into();
    }

    pub fn open_novel_dialog(&mut self) -> Option<(PathBuf, NovelProjectData)> {
        #[cfg(target_arch = "wasm32")]
        {
            self.status =
                "En web, cargá tu archivo desde el navegador para importarlo a la sesión.".into();
            None
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            if !self.confirm_discard() {
                return None;
            }
            let path = rfd::FileDialog::new()
                .add_filter("Proyecto Novel (.novel)", &["novel"])
                .add_filter("Texto heredado", &["txt", "md"])
                .pick_file()?;

            if is_novel_path(&path) {
                match self.load_novel_project(path.clone()) {
                    Ok(data) => Some((path, data)),
                    Err(e) => {
                        self.status = format!("No se pudo abrir .novel: {e}");
                        None
                    }
                }
            } else {
                self.open_path(path.clone());
                let title = if self.format.header.trim().is_empty() {
                    self.title()
                } else {
                    self.format.header.clone()
                };
                if self.format.header.trim().is_empty() {
                    self.format.header = title.clone();
                }
                let fallback = NovelProjectData {
                    version: NOVEL_FORMAT_VERSION,
                    project_name: self.title(),
                    format: self.format.clone(),
                    chapters: vec![ChapterItem::new(1, title, self.text.clone())],
                    characters: Vec::new(),
                    worldbuilding: Vec::new(),
                    drafts: Vec::new(),
                    outline: Vec::new(),
                    notes: Vec::new(),
                    shelves: std::collections::BTreeMap::new(),
                    categories: crate::settings::legacy_categories(),
                    sticky_notes: Vec::new(),
                    resources: Vec::new(),
                    book_author: String::new(),
                    book_synopsis: String::new(),
                    book_tagline: String::new(),
                    book_publisher: String::new(),
                    book_year: String::new(),
                    book_cover: None,
                    book_back_cover: None,
                    cartography: None,
                    maps: Vec::new(),
                    trash: Vec::new(),
                    open_tabs: vec![OpenTab {
                        section: WorkbenchSection::Story,
                        index: 0,
                    }],
                    active_section: Some(WorkbenchSection::Story),
                    active_index: Some(0),
                    ai_summaries: None,
                };
                Some((path, fallback))
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn load_novel_project(&mut self, path: PathBuf) -> io::Result<NovelProjectData> {
        let mut data = read_novel_file(&path)?;
        data.format.sanitize();
        self.format = data.format.clone();
        let stem = path
            .file_stem()
            .and_then(|n| n.to_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        if !is_untitled_name(&data.project_name) {
            self.project_name = Some(data.project_name.trim().to_owned());
        } else {
            self.project_name = stem;
        }
        self.path = Some(path);
        self.dirty = false;
        self.status = "Proyecto .novel abierto".into();
        Ok(data)
    }

    pub fn save_novel_project(&mut self, data: &mut NovelProjectData) {
        #[cfg(target_arch = "wasm32")]
        {
            self.save_novel_as(data);
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            match self.path.clone() {
                // Guardar: escribe directo en el archivo abierto, sin diálogos.
                Some(p) => {
                    self.write_novel_to(ensure_novel_extension(p), data);
                }
                // Primera vez: se elige una ruta por defecto y se guarda en
                // silencio. "Guardar como" es el único que abre el diálogo.
                None => {
                    let target = self.default_save_path();
                    self.write_novel_to(target, data);
                    if self.path.is_none() {
                        // Si no se pudo escribir, se ofrece elegir otra ruta.
                        self.save_novel_as(data);
                    }
                }
            }
        }
    }

    /// Guardado silencioso para autosave y cierre: nunca abre diálogos.
    /// Devuelve `true` solo si el proyecto quedó escrito en disco.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn autosave_project(&mut self, data: &mut NovelProjectData) -> bool {
        let target = self
            .path
            .clone()
            .map(ensure_novel_extension)
            .unwrap_or_else(|| self.default_save_path());
        self.write_novel_to(target, data)
    }

    /// Ruta automática para el primer guardado: Documentos/Babylon/<título>.novel.
    #[cfg(not(target_arch = "wasm32"))]
    fn default_save_path(&self) -> PathBuf {
        let base = env::var_os("USERPROFILE")
            .or_else(|| env::var_os("HOME"))
            .map(PathBuf::from)
            .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        let dir = base.join("Documents").join("Babylon");
        let _ = fs::create_dir_all(&dir);
        let raw = self.title();
        let safe: String = raw
            .chars()
            .map(|c| match c {
                '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|' => '_',
                c if c.is_control() => '_',
                c => c,
            })
            .collect();
        let name = safe.trim().trim_matches('.').trim();
        let name = if name.is_empty() { "Sin titulo" } else { name };
        ensure_novel_extension(dir.join(format!("{name}.novel")))
    }

    pub fn save_novel_as(&mut self, data: &mut NovelProjectData) {
        let default_name = format!("{}.novel", self.title());

        #[cfg(target_arch = "wasm32")]
        {
            data.version = NOVEL_FORMAT_VERSION;
            data.project_name = self.title();
            self.format.sanitize();
            data.format = self.format.clone();
            match encode_novel_bytes(data) {
                Ok(bytes) => {
                    match trigger_browser_download(&default_name, &bytes, "application/octet-stream")
                    {
                        Ok(()) => {
                            self.dirty = false;
                            self.status = format!("Descargado: {default_name}");
                        }
                        Err(e) => {
                            self.status = format!("No se pudo descargar .novel: {e}");
                        }
                    }
                }
                Err(e) => {
                    self.status = format!("Error al codificar .novel: {e}");
                }
            }
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            if let Some(raw_path) = rfd::FileDialog::new()
                .add_filter("Proyecto Novel (.novel)", &["novel"])
                .set_file_name(&default_name)
                .save_file()
            {
                let target = ensure_novel_extension(raw_path);
                self.write_novel_to(target, data);
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn write_novel_to(&mut self, path: PathBuf, data: &mut NovelProjectData) -> bool {
        data.version = NOVEL_FORMAT_VERSION;
        data.project_name = self.title();
        self.format.sanitize();
        data.format = self.format.clone();

        let target_res_dir = resources_dir_for_project_path(Some(&path), &data.project_name);
        if let Some(old_path) = &self.path {
            let old_res_dir = resources_dir_for_project_path(Some(old_path), &data.project_name);
            if old_res_dir != target_res_dir && old_res_dir.exists() {
                let _ = fs::create_dir_all(&target_res_dir);
                if let Ok(entries) = fs::read_dir(&old_res_dir) {
                    for entry in entries.flatten() {
                        let p = entry.path();
                        if p.is_file() {
                            if let Some(name) = p.file_name() {
                                let _ = fs::copy(&p, target_res_dir.join(name));
                            }
                        }
                    }
                }
            }
        }

        let encoded = match encode_novel_bytes(data) {
            Ok(bytes) => bytes,
            Err(e) => {
                self.status = format!("No se pudo guardar .novel: {e}");
                return false;
            }
        };
        let hash = {
            use std::hash::{Hash, Hasher};
            let mut hasher = std::collections::hash_map::DefaultHasher::new();
            encoded.hash(&mut hasher);
            hasher.finish()
        };
        if self.last_saved_hash == Some(hash) {
            self.path = Some(path);
            self.dirty = false;
            return false;
        }

        match write_novel_encoded(&path, &encoded) {
            Ok(()) => {
                self.path = Some(path);
                self.dirty = false;
                self.last_saved_hash = Some(hash);
                self.status = "Guardado (.novel)".into();
                true
            }
            Err(e) => {
                self.status = format!("No se pudo guardar .novel: {e}");
                false
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn open(&mut self) -> Option<PathBuf> {
        if !self.confirm_discard() {
            return None;
        }
        let path = rfd::FileDialog::new()
            .add_filter("Proyecto Novel (.novel)", &["novel"])
            .add_filter("Texto", &["txt", "md"])
            .pick_file()?;
        self.open_path(path.clone());
        Some(path)
    }

    pub fn open_path(&mut self, path: PathBuf) {
        #[cfg(target_arch = "wasm32")]
        {
            let _ = path;
            self.status = "Abrir por ruta local no está disponible en web.".into();
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            if is_novel_path(&path) {
                if let Ok(data) = self.load_novel_project(path) {
                    if let Some(ch) = data.chapters.first() {
                        self.text = ch.text.clone();
                        self.format.header = ch.title.clone();
                    }
                }
                return;
            }

            match fs::read_to_string(&path) {
                Ok(t) => {
                    // Normaliza saltos de línea de Windows y quita el BOM.
                    self.text = t.trim_start_matches('\u{feff}').replace("\r\n", "\n");
                    self.format = fs::read_to_string(format_path(&path))
                        .ok()
                        .and_then(|s| serde_json::from_str(&s).ok())
                        .unwrap_or_default();
                    self.format.sanitize();
                    self.project_name = path
                        .file_stem()
                        .and_then(|n| n.to_str())
                        .map(str::to_owned);
                    self.path = Some(path);
                    self.dirty = false;
                    self.status = "Abierto".into();
                }
                Err(e) => self.status = format!("No se pudo abrir: {e}"),
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn write_to(&mut self, path: PathBuf) {
        if let Err(e) = fs::write(&path, &self.text) {
            self.status = format!("No se pudo guardar: {e}");
            return;
        }
        let saved_format = serde_json::to_string_pretty(&self.format)
            .map_err(std::io::Error::from)
            .and_then(|json| fs::write(format_path(&path), json));
        self.path = Some(path);
        match saved_format {
            Ok(()) => {
                self.dirty = false;
                self.status = "Guardado".into();
            }
            Err(e) => self.status = format!("Texto guardado, pero el formato no: {e}"),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn save(&mut self) {
        match self.path.clone() {
            Some(p) => self.write_to(p),
            None => self.save_as(),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn save_as(&mut self) {
        let default_name = format!("{}.txt", self.title());
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Texto", &["txt"])
            .add_filter("Markdown", &["md"])
            .set_file_name(&default_name)
            .save_file()
        {
            self.write_to(path);
        }
    }

    /// Guarda o descarga una copia sin marcas, lista para publicar o pegar en otro sitio.
    pub fn export_clean(&mut self) {
        let clean = clean_text(&self.text);
        let default_name = format!("{}-limpio.txt", self.title());

        #[cfg(target_arch = "wasm32")]
        {
            match trigger_browser_download(&default_name, clean.as_bytes(), "text/plain;charset=utf-8")
            {
                Ok(()) => self.status = format!("Exportado: {default_name}"),
                Err(e) => self.status = format!("No se pudo exportar: {e}"),
            }
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(path) = rfd::FileDialog::new()
                .add_filter("Texto", &["txt"])
                .set_file_name(default_name)
                .save_file()
            else {
                return;
            };
            if self.path.as_ref() == Some(&path) {
                self.status = "Elige otro nombre para no sobrescribir el original".into();
                return;
            }
            self.status = match fs::write(&path, clean) {
                Ok(()) => "Exportado".into(),
                Err(e) => format!("No se pudo exportar: {e}"),
            };
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::novel_format::{write_novel_file, NovelProjectData, NOVEL_FORMAT_VERSION};
    use crate::settings::{ChapterItem, OpenTab, PageFormat, WorkbenchSection};

    fn sample_project(name: &str, chapter_title: &str) -> NovelProjectData {
        NovelProjectData {
            version: NOVEL_FORMAT_VERSION,
            project_name: name.to_owned(),
            format: PageFormat::default(),
            chapters: vec![ChapterItem::new(1, chapter_title.to_owned(), "hola".into())],
            characters: Vec::new(),
            worldbuilding: Vec::new(),
            drafts: Vec::new(),
            outline: Vec::new(),
            notes: Vec::new(),
            shelves: std::collections::BTreeMap::new(),
            categories: crate::settings::legacy_categories(),
            sticky_notes: Vec::new(),
            resources: Vec::new(),
            book_author: String::new(),
            book_synopsis: String::new(),
            book_tagline: String::new(),
            book_publisher: String::new(),
            book_year: String::new(),
            book_cover: None,
            book_back_cover: None,
            cartography: None,
            maps: Vec::new(),
            trash: Vec::new(),
            open_tabs: vec![OpenTab {
                section: WorkbenchSection::Story,
                index: 0,
            }],
            active_section: Some(WorkbenchSection::Story),
            active_index: Some(0),
            ai_summaries: None,
        }
    }

    #[test]
    fn clean_export_never_contains_the_assistant_summaries() {
        let marker = "RESUMEN-OCULTO-DEL-ASISTENTE";
        let mut data = sample_project("P", "Uno");
        data.ai_summaries = Some(serde_json::json!({
            "version": 1,
            "docs": [{"id": "story:0", "order": 0, "title": "Uno", "summary": {"merged": marker}}]
        }));
        // Los exportadores (txt limpio) parten solo del texto de cada documento.
        for chapter in &data.chapters {
            assert!(!clean_text(&chapter.text).contains(marker));
            assert!(!serde_json::to_string(chapter).unwrap().contains(marker));
        }
        assert!(data.ai_summaries.as_ref().unwrap().to_string().contains(marker));
    }

    #[test]
    fn load_novel_keeps_path_and_uses_file_stem_when_untitled() {
        let dir = env::temp_dir().join("babylon-open-path-test");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("MiHistoria.novel");
        let data = sample_project("Sin título", "");
        write_novel_file(&path, &data).unwrap();

        let mut doc = Document::new();
        let loaded = doc.load_novel_project(path.clone()).unwrap();
        assert_eq!(doc.path.as_ref(), Some(&path), "la ruta abierta tiene que quedar guardada");
        assert_eq!(doc.title(), "MiHistoria");
        assert_eq!(loaded.chapters[0].text, "hola");
        assert!(!doc.dirty);
    }

    #[test]
    fn heading_level_detects_hash_prefixes() {
        assert_eq!(heading_level("# Título"), Some(1));
        assert_eq!(heading_level("## Sub"), Some(2));
        assert_eq!(heading_level("### Pequeño"), Some(3));
        assert_eq!(heading_level("#### cuatro"), Some(4));
        assert_eq!(heading_level("####### no"), None);
        assert_eq!(heading_level("#sin-espacio"), None);
        assert_eq!(heading_level(" # no al inicio"), None);
        assert_eq!(heading_level("texto"), None);
        assert_eq!(heading_level("#"), None);
        assert_eq!(heading_level("# "), Some(1));
        assert_eq!(heading_size(1), 20.0);
        assert_eq!(heading_size(2), 16.0);
        assert_eq!(heading_size(3), 14.0);
        assert_eq!(heading_size(4), TEXT_SIZE);
        assert_eq!(heading_prefix_len(1), 2);
        assert_eq!(heading_prefix_len(3), 4);
    }
}
