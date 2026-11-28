use crate::{
    novel_format::{
        ensure_novel_extension, is_novel_path, read_novel_file, write_novel_file,
        NovelProjectData, NOVEL_FORMAT_VERSION,
    },
    settings::{Alignment, ChapterItem, OpenTab, PageFormat, ResourceItem, WorkbenchSection},
};
use std::{
    env, fs, io,
    ops::Range,
    path::{Path, PathBuf},
};

/// Línea que fuerza un salto de página.
pub const PAGE_BREAK: &str = "===";

const RECENT_PROJECTS_FILE: &str = "recent_projects.json";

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

/// Guarda la lista de rutas recientes en `recent_projects.json`.
pub fn save_recent_projects(paths: &[PathBuf]) {
    let serialized: Vec<String> = paths
        .iter()
        .take(8)
        .filter_map(|p| p.to_str().map(str::to_owned))
        .collect();
    if let Ok(json) = serde_json::to_string_pretty(&serialized) {
        let _ = fs::write(recent_projects_path(), json);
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

fn format_path(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(".formato.json");
    PathBuf::from(s)
}

/// Devuelve `<Nombre>.resources` junto al archivo del proyecto.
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

/// Conteos que se muestran en la barra de estado.
pub struct Stats {
    pub chars: usize,
    pub words: usize,
    pub paragraphs: usize,
}

/// El documento abierto: su texto, su formato y si hay cambios sin guardar.
pub struct Document {
    pub text: String,
    pub format: PageFormat,
    pub path: Option<PathBuf>,
    pub project_name: Option<String>,
    pub dirty: bool,
    pub status: String,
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
        }
    }

    pub fn resources_dir(&self) -> PathBuf {
        resources_dir_for_project_path(self.path.as_deref(), &self.title())
    }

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
            if !trimmed.is_empty() {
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
        !self.dirty
            || rfd::MessageDialog::new()
                .set_title("Cambios sin guardar")
                .set_description("Hay cambios sin guardar. ¿Descartarlos?")
                .set_buttons(rfd::MessageButtons::YesNo)
                .show()
                == rfd::MessageDialogResult::Yes
    }

    pub fn confirm_delete(&self, label: &str) -> bool {
        rfd::MessageDialog::new()
            .set_title("Eliminar elemento")
            .set_description(format!("¿Eliminar \"{label}\"? Esta acción no se puede deshacer."))
            .set_buttons(rfd::MessageButtons::YesNo)
            .show()
            == rfd::MessageDialogResult::Yes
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
            let title = self.format.header.clone();
            let fallback = NovelProjectData {
                version: NOVEL_FORMAT_VERSION,
                project_name: self.title(),
                format: self.format.clone(),
                chapters: vec![ChapterItem::new(1, title, self.text.clone())],
                characters: Vec::new(),
                worldbuilding: Vec::new(),
                resources: Vec::new(),
                open_tabs: vec![OpenTab {
                    section: WorkbenchSection::Story,
                    index: 0,
                }],
                active_section: Some(WorkbenchSection::Story),
                active_index: Some(0),
            };
            Some((path, fallback))
        }
    }

    pub fn load_novel_project(&mut self, path: PathBuf) -> io::Result<NovelProjectData> {
        let mut data = read_novel_file(&path)?;
        data.format.sanitize();
        self.format = data.format.clone();
        if !data.project_name.trim().is_empty() {
            self.project_name = Some(data.project_name.trim().to_owned());
        } else {
            self.project_name = path
                .file_stem()
                .and_then(|n| n.to_str())
                .map(str::to_owned);
        }
        self.path = Some(path);
        self.dirty = false;
        self.status = "Proyecto .novel abierto".into();
        Ok(data)
    }

    pub fn save_novel_project(&mut self, data: &mut NovelProjectData) {
        match self.path.clone() {
            Some(p) => self.write_novel_to(ensure_novel_extension(p), data),
            None => self.save_novel_as(data),
        }
    }

    pub fn save_novel_as(&mut self, data: &mut NovelProjectData) {
        let default_name = format!("{}.novel", self.title());
        if let Some(raw_path) = rfd::FileDialog::new()
            .add_filter("Proyecto Novel (.novel)", &["novel"])
            .set_file_name(&default_name)
            .save_file()
        {
            let target = ensure_novel_extension(raw_path);
            self.write_novel_to(target, data);
        }
    }

    fn write_novel_to(&mut self, path: PathBuf, data: &mut NovelProjectData) {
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

        match write_novel_file(&path, data) {
            Ok(()) => {
                self.path = Some(path);
                self.dirty = false;
                self.status = "Guardado (.novel)".into();
            }
            Err(e) => {
                self.status = format!("No se pudo guardar .novel: {e}");
            }
        }
    }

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

    pub fn save(&mut self) {
        match self.path.clone() {
            Some(p) => self.write_to(p),
            None => self.save_as(),
        }
    }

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

    /// Guarda una copia sin marcas, lista para publicar o pegar en otro sitio.
    pub fn export_clean(&mut self) {
        let Some(path) = rfd::FileDialog::new()
            .add_filter("Texto", &["txt"])
            .set_file_name(format!("{}-limpio.txt", self.title()))
            .save_file()
        else {
            return;
        };
        if self.path.as_ref() == Some(&path) {
            self.status = "Elige otro nombre para no sobrescribir el original".into();
            return;
        }
        self.status = match fs::write(&path, clean_text(&self.text)) {
            Ok(()) => "Exportado".into(),
            Err(e) => format!("No se pudo exportar: {e}"),
        };
    }
}