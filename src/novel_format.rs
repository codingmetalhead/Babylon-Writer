use crate::settings::{
    legacy_categories, ChapterItem, OpenTab, PageFormat, ResourceItem, StickyNote, TrashedItem,
    WorkbenchEntry, WorkbenchSection,
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard, OnceLock},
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
    /// Estanterías por categoría (incluye las vacías), para ordenar los ítems.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub shelves: std::collections::BTreeMap<WorkbenchSection, Vec<String>>,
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
    let _g = novel_io();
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
    let _g = novel_io();
    write_novel_encoded_unlocked(path, encoded)
}

fn write_novel_encoded_unlocked(path: &Path, encoded: &[u8]) -> io::Result<()> {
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
// ───────── actualización de un solo campo (`ai_summaries`) sin reserializar el resto ─────────

/// Candado de E/S de los `.novel`: el guardado normal y la escritura de resúmenes en segundo
/// plano no se pisan (en Windows el reemplazo es borrar + renombrar).
fn novel_io() -> MutexGuard<'static, ()> {
    static L: OnceLock<Mutex<()>> = OnceLock::new();
    L.get_or_init(|| Mutex::new(()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

fn skip_ws(b: &[u8], mut i: usize) -> usize {
    while i < b.len() && matches!(b[i], b' ' | b'\n' | b'\r' | b'\t') {
        i += 1;
    }
    i
}

/// `i` apunta a la comilla inicial; devuelve el índice siguiente a la comilla final.
fn skip_string(b: &[u8], mut i: usize) -> Option<usize> {
    if b.get(i) != Some(&b'"') {
        return None;
    }
    i += 1;
    while i < b.len() {
        match b[i] {
            b'\\' => i += 2,
            b'"' => return Some(i + 1),
            _ => i += 1,
        }
    }
    None
}

/// `i` apunta al inicio de un valor; devuelve el índice siguiente a su último byte.
fn skip_value(b: &[u8], i: usize) -> Option<usize> {
    match *b.get(i)? {
        b'"' => skip_string(b, i),
        b'{' | b'[' => {
            let mut depth = 0usize;
            let mut j = i;
            while j < b.len() {
                match b[j] {
                    b'"' => {
                        j = skip_string(b, j)?;
                        continue;
                    }
                    b'{' | b'[' => depth += 1,
                    b'}' | b']' => {
                        depth -= 1;
                        if depth == 0 {
                            return Some(j + 1);
                        }
                    }
                    _ => {}
                }
                j += 1;
            }
            None
        }
        _ => {
            let mut j = i;
            while j < b.len() && !matches!(b[j], b',' | b'}' | b']' | b' ' | b'\n' | b'\r' | b'\t') {
                j += 1;
            }
            (j > i).then_some(j)
        }
    }
}

struct Member {
    key: String,
    /// Desde la comilla inicial de la clave hasta el final del valor.
    start: usize,
    end: usize,
}

/// Miembros del objeto raíz y posición de su `}` de cierre.
fn root_members(b: &[u8]) -> Option<(Vec<Member>, usize)> {
    let mut i = skip_ws(b, 0);
    if b.get(i) != Some(&b'{') {
        return None;
    }
    i += 1;
    let mut out = Vec::new();
    loop {
        i = skip_ws(b, i);
        match b.get(i)? {
            b'}' => return Some((out, i)),
            b',' => {
                i += 1;
                continue;
            }
            b'"' => {}
            _ => return None,
        }
        let start = i;
        let key_end = skip_string(b, i)?;
        let key: String = serde_json::from_slice(&b[start..key_end]).ok()?;
        i = skip_ws(b, key_end);
        if b.get(i) != Some(&b':') {
            return None;
        }
        i = skip_ws(b, i + 1);
        let end = skip_value(b, i)?;
        out.push(Member { key, start, end });
        i = end;
    }
}

/// Devuelve el payload JSON con solo `ai_summaries` cambiado (o quitado si es `None`).
fn splice_ai_summaries(payload: &[u8], summaries: Option<&serde_json::Value>) -> Option<Vec<u8>> {
    let (members, close) = root_members(payload)?;
    let found = members.iter().position(|m| m.key == "ai_summaries");
    let mut out = payload.to_vec();
    match (found, summaries) {
        (Some(k), Some(v)) => {
            let m = &members[k];
            let colon = payload[m.start..m.end].iter().position(|&c| c == b':')?;
            let vstart = skip_ws(payload, m.start + colon + 1);
            let vbytes = serde_json::to_vec_pretty(v).ok()?;
            out.splice(vstart..m.end, vbytes);
        }
        (Some(k), None) => {
            if k > 0 {
                // Desde el final del miembro anterior (se lleva la coma que los separa).
                out.drain(members[k - 1].end..members[k].end);
            } else if members.len() > 1 {
                // Primer miembro: se quita también la coma que lo sigue.
                let mut e = skip_ws(payload, members[k].end);
                if payload.get(e) == Some(&b',') {
                    e += 1;
                }
                out.drain(members[k].start..e);
            } else {
                out.drain(members[k].start..members[k].end);
            }
        }
        (None, Some(v)) => {
            let vbytes = serde_json::to_vec_pretty(v).ok()?;
            let mut ins = Vec::new();
            if let Some(last) = members.last() {
                ins.extend_from_slice(b",\n  ");
                ins.extend_from_slice(b"\"ai_summaries\": ");
                ins.extend_from_slice(&vbytes);
                out.splice(last.end..last.end, ins);
            } else {
                ins.extend_from_slice(b"\n  \"ai_summaries\": ");
                ins.extend_from_slice(&vbytes);
                ins.push(b'\n');
                out.splice(close..close, ins);
            }
        }
        (None, None) => {}
    }
    Some(out)
}

/// Escribe en el `.novel` del disco SOLO el campo `ai_summaries`: lee el archivo, reemplaza ese
/// campo en el JSON (el resto de los bytes queda igual, incluidos campos desconocidos) y lo
/// reescribe de forma atómica (temporal + rename). Nunca escribe el texto en memoria.
pub fn patch_novel_ai_summaries(path: &Path, summaries: Option<&serde_json::Value>) -> io::Result<()> {
    let _g = novel_io();
    let bytes = fs::read(path)?;
    let header = NOVEL_MAGIC.len() + 2 + 8;
    if bytes.len() < header || &bytes[..NOVEL_MAGIC.len()] != NOVEL_MAGIC {
        return Err(invalid("Firma de archivo .novel inválida"));
    }
    let ver = u16::from_le_bytes([bytes[10], bytes[11]]);
    if ver != NOVEL_FORMAT_VERSION {
        return Err(invalid("Versión de .novel no soportada"));
    }
    let payload_len = u64::from_le_bytes(bytes[12..20].try_into().ok().unwrap_or([0; 8])) as usize;
    if header + payload_len > bytes.len() {
        return Err(invalid("Bloque de datos .novel truncado"));
    }
    let payload = &bytes[header..header + payload_len];
    let new_payload = splice_ai_summaries(payload, summaries)
        .ok_or_else(|| invalid("JSON del .novel inválido"))?;
    // Comprobación: el resultado tiene que seguir siendo un .novel legible.
    serde_json::from_slice::<NovelProjectData>(&new_payload).map_err(io::Error::other)?;
    if new_payload == payload {
        return Ok(());
    }
    let mut out = Vec::with_capacity(header + new_payload.len() + bytes.len() - header - payload_len);
    out.extend_from_slice(&bytes[..12]);
    out.extend_from_slice(&(new_payload.len() as u64).to_le_bytes());
    out.extend_from_slice(&new_payload);
    out.extend_from_slice(&bytes[header + payload_len..]);
    write_novel_encoded_unlocked(path, &out)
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
            shelves: std::collections::BTreeMap::new(),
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
    fn shelves_roundtrip_with_their_items() {
        let mut d = sample();
        d.shelves
            .insert(WorkbenchSection::Characters, vec!["Principal".into(), "Secundarios".into()]);
        d.characters.push(crate::settings::WorkbenchEntry::new(
            1,
            "Personaje",
            "Ana".into(),
            String::new(),
        ));
        d.characters[0].shelf = Some("Principal".into());
        let back = decode_novel_bytes(&encode_novel_bytes(&d).unwrap()).unwrap();
        assert_eq!(
            back.shelves.get(&WorkbenchSection::Characters).unwrap(),
            &vec!["Principal".to_string(), "Secundarios".to_string()]
        );
        assert_eq!(back.characters[0].shelf.as_deref(), Some("Principal"));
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

    fn wrap(payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend_from_slice(NOVEL_MAGIC);
        out.extend_from_slice(&NOVEL_FORMAT_VERSION.to_le_bytes());
        out.extend_from_slice(&(payload.len() as u64).to_le_bytes());
        out.extend_from_slice(payload);
        out
    }

    fn payload_of(bytes: &[u8]) -> &[u8] {
        let len = u64::from_le_bytes(bytes[12..20].try_into().unwrap()) as usize;
        &bytes[20..20 + len]
    }

    #[test]
    fn patch_changes_only_ai_summaries_and_keeps_disk_text() {
        let dir = std::env::temp_dir().join(format!("bbl_patch_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("p.novel");
        let data = sample();
        let mut base = serde_json::to_value(&data).unwrap();
        base["campo_futuro"] = json!({"a": [1, 2, "x\"y"]});
        // Texto "en disco" distinto del que tendría el editor en memoria.
        base["chapters"][0]["text"] = json!("texto guardado en disco: { \"ai_summaries\": 1 }");
        let payload = serde_json::to_vec_pretty(&base).unwrap();
        std::fs::write(&path, wrap(&payload)).unwrap();

        let side = json!({"version": 1, "docs": [{"id": "story:0", "order": 0, "title": "Uno", "summary": "s"}]});
        patch_novel_ai_summaries(&path, Some(&side)).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        let after: serde_json::Value = serde_json::from_slice(payload_of(&bytes)).unwrap();
        assert_eq!(after["ai_summaries"], side);
        assert_eq!(after["chapters"], base["chapters"], "el texto del disco no cambia");
        assert_eq!(after["campo_futuro"], base["campo_futuro"], "los campos desconocidos se conservan");
        // El resto de los bytes es idéntico: solo se agregó el campo al final.
        let p_after = payload_of(&bytes);
        assert!(p_after.starts_with(&payload[..payload.len() - 2]));
        let back = read_novel_file(&path).unwrap();
        assert_eq!(back.ai_summaries, Some(side.clone()));

        // Reemplazo de un campo existente.
        let side2 = json!({"version": 1, "docs": []});
        patch_novel_ai_summaries(&path, Some(&side2)).unwrap();
        let back = read_novel_file(&path).unwrap();
        assert_eq!(back.ai_summaries, Some(side2));
        let _ = std::fs::remove_dir_all(&dir);
    }

}
