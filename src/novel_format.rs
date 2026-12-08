use crate::settings::{
    legacy_categories, ChapterItem, OpenTab, PageFormat, ResourceItem, StickyNote, TrashedItem,
    WorkbenchEntry, WorkbenchSection,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

/// Cabecera mágica exclusiva del formato `.novel`.
pub const NOVEL_MAGIC: &[u8; 10] = b"NOVELBAAL\0";
pub const NOVEL_FORMAT_VERSION: u16 = 1;

#[derive(Clone, Serialize, Deserialize)]
pub struct NovelProjectData {
    pub version: u16,
    pub project_name: String,
    pub format: PageFormat,
    pub chapters: Vec<ChapterItem>,
    pub characters: Vec<WorkbenchEntry>,
    pub worldbuilding: Vec<WorkbenchEntry>,
    #[serde(default)]
    pub drafts: Vec<WorkbenchEntry>,
    #[serde(default)]
    pub outline: Vec<WorkbenchEntry>,
    #[serde(default)]
    pub notes: Vec<WorkbenchEntry>,
    /// Categorías visibles del workbench, en orden.
    #[serde(default = "legacy_categories")]
    pub categories: Vec<WorkbenchSection>,
    #[serde(default)]
    pub sticky_notes: Vec<StickyNote>,
    #[serde(default)]
    pub resources: Vec<ResourceItem>,
    /// Metadatos de publicación (autor, sinopsis y portada).
    #[serde(default)]
    pub book_author: String,
    #[serde(default)]
    pub book_synopsis: String,
    #[serde(default)]
    pub book_tagline: String,
    #[serde(default)]
    pub book_publisher: String,
    #[serde(default)]
    pub book_year: String,
    #[serde(default)]
    pub book_cover: Option<String>,
    #[serde(default)]
    pub book_back_cover: Option<String>,
    /// Mapa de cartografía del proyecto (opcional para `.novel` antiguos).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cartography: Option<crate::cartography::CartographyMap>,
    /// Todos los mapas del proyecto (mesa de trabajo de cartografía). Los
    /// `.novel` con un solo mapa (`cartography`) se migran al abrir.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub maps: Vec<crate::cartography::MapEntry>,
    /// Papelera. `default` mantiene compatibles los `.novel` antiguos.
    #[serde(default)]
    pub trash: Vec<TrashedItem>,
    pub open_tabs: Vec<OpenTab>,
    pub active_section: Option<WorkbenchSection>,
    pub active_index: Option<usize>,
    /// Seccion oculta del asistente (resumenes por documento, de primero a ultimo).
    /// Opaca para el editor: nunca se muestra, exporta ni busca; solo la lee el modulo `ai`.
    /// `default` + `skip_serializing_if`: los `.novel` viejos cargan sin ella y las versiones
    /// viejas de la app la ignoran.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_summaries: Option<serde_json::Value>,
}

pub fn ensure_novel_extension(path: PathBuf) -> PathBuf {
    if path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("novel"))
    {
        path
    } else {
        path.with_extension("novel")
    }
}

pub fn is_novel_path(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("novel"))
}

pub fn encode_novel_bytes(data: &NovelProjectData) -> io::Result<Vec<u8>> {
    let payload = serde_json::to_vec_pretty(data).map_err(io::Error::other)?;
    let mut out = Vec::with_capacity(NOVEL_MAGIC.len() + 2 + 8 + payload.len());
    out.extend_from_slice(NOVEL_MAGIC);
    out.extend_from_slice(&NOVEL_FORMAT_VERSION.to_le_bytes());
    out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    out.extend_from_slice(&payload);
    Ok(out)
}

pub fn decode_novel_bytes(bytes: &[u8]) -> io::Result<NovelProjectData> {
    let min_len = NOVEL_MAGIC.len() + 2 + 8;
    if bytes.len() < min_len {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Archivo .novel incompleto",
        ));
    }
    if &bytes[..NOVEL_MAGIC.len()] != NOVEL_MAGIC {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Firma de archivo .novel inválida",
        ));
    }
    let ver = u16::from_le_bytes([bytes[10], bytes[11]]);
    if ver != NOVEL_FORMAT_VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Versión de .novel no soportada: {ver}"),
        ));
    }
    let payload_len = u64::from_le_bytes([
        bytes[12], bytes[13], bytes[14], bytes[15], bytes[16], bytes[17], bytes[18], bytes[19],
    ]) as usize;
    if min_len + payload_len > bytes.len() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Bloque de datos .novel truncado",
        ));
    }
    let slice = &bytes[min_len..min_len + payload_len];
    serde_json::from_slice::<NovelProjectData>(slice).map_err(io::Error::other)
}

pub fn read_novel_file(path: &Path) -> io::Result<NovelProjectData> {
    let mut file = fs::File::open(path)?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes)?;
    decode_novel_bytes(&bytes)
}

pub fn write_novel_file(path: &Path, data: &NovelProjectData) -> io::Result<()> {
    write_novel_encoded(path, &encode_novel_bytes(data)?)
}

/// Escritura atómica de un .novel ya codificado (tmp + rename).
pub fn write_novel_encoded(path: &Path, encoded: &[u8]) -> io::Result<()> {
    // Primero el temporal y luego reemplazo, para que un cierre inesperado
    // no deje el .novel truncado.
    let file_name = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("proyecto.novel");
    let tmp = path.with_file_name(format!(".{file_name}.tmp"));
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(&encoded)?;
        file.sync_all()?;
    }
    if fs::rename(&tmp, path).is_err() {
        // En Windows el rename no reemplaza: se borra el destino y se reintenta.
        let _ = fs::remove_file(path);
        if let Err(e) = fs::rename(&tmp, path) {
            let _ = fs::remove_file(&tmp);
            return Err(e);
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{ChapterItem, OpenTab, PageFormat, WorkbenchSection};
    use serde_json::json;

    fn sample() -> NovelProjectData {
        NovelProjectData {
            version: NOVEL_FORMAT_VERSION,
            project_name: "Prueba".into(),
            format: PageFormat::default(),
            chapters: vec![ChapterItem::new(1, "Uno".into(), "Texto del capitulo.".into())],
            characters: Vec::new(),
            worldbuilding: Vec::new(),
            drafts: Vec::new(),
            outline: Vec::new(),
            notes: Vec::new(),
            categories: legacy_categories(),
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
            open_tabs: vec![OpenTab { section: WorkbenchSection::Story, index: 0 }],
            active_section: Some(WorkbenchSection::Story),
            active_index: Some(0),
            ai_summaries: None,
        }
    }

    #[test]
    fn novel_with_summaries_roundtrips_through_bytes_and_file() {
        let mut d = sample();
        let side = json!({"version": 1, "docs": [{"id": "story:0", "order": 0, "title": "Uno",
            "hash": 7, "pipeline_version": 3, "model": "qwen3:8b", "summary": {"merged": "corto"}}]});
        d.ai_summaries = Some(side.clone());
        let back = decode_novel_bytes(&encode_novel_bytes(&d).unwrap()).unwrap();
        assert_eq!(back.ai_summaries, Some(side.clone()));
        assert_eq!(back.chapters[0].text, "Texto del capitulo.", "el texto no se toca");

        let dir = std::env::temp_dir().join(format!("bbl_sidecar_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p.novel");
        write_novel_file(&path, &d).unwrap();
        assert_eq!(read_novel_file(&path).unwrap().ai_summaries, Some(side));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn old_novel_without_the_section_loads_and_does_not_write_it() {
        let bytes = encode_novel_bytes(&sample()).unwrap();
        let payload = String::from_utf8_lossy(&bytes[20..]).into_owned();
        assert!(!payload.contains("ai_summaries"), "sin resumenes no se escribe el campo");
        assert!(decode_novel_bytes(&bytes).unwrap().ai_summaries.is_none());
        // Un archivo hecho por una version futura, con campos que esta no conoce, tambien carga.
        let mut v = serde_json::to_value(sample()).unwrap();
        v["campo_futuro"] = json!({"a": 1});
        let raw = serde_json::to_vec(&v).unwrap();
        let mut out = Vec::new();
        out.extend_from_slice(NOVEL_MAGIC);
        out.extend_from_slice(&NOVEL_FORMAT_VERSION.to_le_bytes());
        out.extend_from_slice(&(raw.len() as u64).to_le_bytes());
        out.extend_from_slice(&raw);
        assert!(decode_novel_bytes(&out).is_ok());
    }
}
