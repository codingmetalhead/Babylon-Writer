//! Resumen de cada documento guardado DENTRO del `.novel` (sección oculta, ver `crate::ai_sidecar`),
//! validación de citas y conservación de las ediciones del autor. Lógica pura: no toca el documento.

use crate::ai_sidecar::{self, AiDocEntry, AiSidecar, DocRef};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

/// Versión del pipeline de extracto/prompt. Subirla cuando cambie el prompt o la
/// lógica de extracción, para que los resúmenes anteriores se vuelvan a generar.
pub const PIPELINE_VERSION: u32 = 3;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoredChunk {
    pub offset: usize,
    pub hash: u64,
    /// Puntos: `- punto «cita literal»` o `- punto (sin cita)` si no hubo cita válida.
    pub summary: String,
    /// Sección del resumen profundo de esta escena («N. Título. …»).
    #[serde(default)]
    pub section: String,
    /// Versión del pipeline que produjo este apunte. `0` en archivos viejos (vencido).
    #[serde(default)]
    pub pipeline_version: u32,
    /// Modelo que produjo este apunte. Vacío en archivos viejos (vencido).
    #[serde(default)]
    pub model: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StoredSummary {
    pub version: u32,
    pub model: String,
    /// Segundos Unix de la última generación.
    pub created_unix: u64,
    pub edited_by_user: bool,
    pub chunks: Vec<StoredChunk>,
    /// Resumen CORTO (un párrafo).
    pub merged: String,
    /// Resumen PROFUNDO (secciones numeradas por escena).
    #[serde(default)]
    pub deep: String,
    #[serde(default)]
    pub edited_deep: bool,
    /// El corto y el profundo ya reflejan todas las escenas (los escribe el worker de fondo).
    /// Los archivos anteriores a este campo se toman como completos.
    #[serde(default = "default_true")]
    pub complete: bool,
    /// Versión del pipeline del corto/profundo. `0` en archivos viejos (vencido).
    #[serde(default)]
    pub pipeline_version: u32,
}

fn default_true() -> bool {
    true
}

impl StoredChunk {
    /// El apunte sigue valiendo: mismo texto, misma versión de pipeline y mismo modelo.
    pub fn is_current(&self, hash: u64, model: &str) -> bool {
        self.hash == hash
            && self.pipeline_version == PIPELINE_VERSION
            && !self.model.is_empty()
            && self.model == model
    }
}

impl StoredSummary {
    /// El corto/profundo sigue valiendo para este modelo y esta versión de pipeline.
    pub fn is_current(&self, model: &str) -> bool {
        self.pipeline_version == PIPELINE_VERSION
            && !self.model.is_empty()
            && self.model == model
    }

    /// Marca como vencidas las partes que el autor no editó, para volver a generarlas.
    pub fn mark_stale(&mut self) {
        for c in &mut self.chunks {
            c.pipeline_version = 0;
            c.model.clear();
        }
        if !self.edited_by_user {
            self.pipeline_version = 0;
            self.model.clear();
            self.complete = false;
        } else if !self.edited_deep {
            self.complete = false;
        }
    }
}

pub fn now_unix() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// `capitulo.novel` -> `capitulo.novel.ai-summary.json` (mismo directorio).
pub fn path_for(doc: &Path) -> PathBuf {
    let mut s = doc.as_os_str().to_owned();
    s.push(".ai-summary.json");
    PathBuf::from(s)
}

/// Archivo externo de versiones anteriores (`capitulo.novel.ai-summary.json`). Ya no se escribe:
/// solo se lee una vez para pasar su contenido al `.novel`.
pub fn legacy_load(doc: &Path) -> Option<StoredSummary> {
    let raw = std::fs::read_to_string(path_for(doc)).ok()?;
    let s: StoredSummary = serde_json::from_str(&raw).ok()?;
    (s.version == 2).then_some(s)
}

// ───────── almacenamiento dentro del .novel (sección oculta `ai_summaries`) ─────────

/// Documento que tiene abierto el editor: las funciones sin `_for` trabajan sobre él.
static ACTIVE: Mutex<Option<DocRef>> = Mutex::new(None);

fn active_lock() -> MutexGuard<'static, Option<DocRef>> {
    ACTIVE.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn set_active(d: Option<DocRef>) {
    *active_lock() = d;
}

fn entry_summary(e: &AiDocEntry) -> Option<StoredSummary> {
    let s: StoredSummary = serde_json::from_value(e.summary.clone()).ok()?;
    (s.version == 2).then_some(s)
}

/// La entrada está al día: mismo texto, mismo pipeline y mismo modelo (resumen completo).
pub fn entry_is_verified(e: &AiDocEntry, hash: u64, model: &str) -> bool {
    hash != 0
        && e.hash == hash
        && e.pipeline_version == PIPELINE_VERSION
        && !model.is_empty()
        && e.model == model
}

/// Índices de los documentos que hay que (re)resumir; los demás se saltean sin recalcular nada.
#[allow(dead_code)]
pub fn pending_indices(sc: &AiSidecar, docs: &[DocRef], model: &str) -> Vec<usize> {
    docs.iter()
        .enumerate()
        .filter(|(_, d)| !sc.get(d).is_some_and(|e| entry_is_verified(e, d.hash, model)))
        .map(|(i, _)| i)
        .collect()
}

pub fn is_verified(d: &DocRef, model: &str) -> bool {
    ai_sidecar::read(|sc| sc.get(d).is_some_and(|e| entry_is_verified(e, d.hash, model)))
}

/// Con Ollama caído: el modelo común si TODOS los documentos ya están resumidos y al día.
pub fn common_verified_model(docs: &[DocRef]) -> Option<String> {
    ai_sidecar::read(|sc| {
        let mut found: Option<String> = None;
        for d in docs {
            let e = sc.get(d)?;
            if !entry_is_verified(e, d.hash, &e.model) {
                return None;
            }
            match &found {
                None => found = Some(e.model.clone()),
                Some(m) if *m != e.model => return None,
                _ => {}
            }
        }
        found
    })
}

pub fn load_for(d: &DocRef) -> Option<StoredSummary> {
    ai_sidecar::read(|sc| sc.get(d).and_then(entry_summary))
}

/// Guarda el resumen en la memoria del proyecto (se escribe en el `.novel` con el guardado normal).
/// `verified`: el resumen quedó completo para el texto actual.
pub fn save_for(d: &DocRef, s: &StoredSummary, verified: bool) -> Result<(), String> {
    let v = serde_json::to_value(s).map_err(|e| e.to_string())?;
    ai_sidecar::write(|sc| sc.upsert(d, s.pipeline_version, &s.model, verified, v));
    ai_sidecar::mark_dirty();
    Ok(())
}

pub fn remove_for(d: &DocRef) {
    if ai_sidecar::write(|sc| sc.remove(d)) {
        ai_sidecar::mark_dirty();
    }
}

/// Todas las escenas ya estaban listas: se anota que el documento está al día.
pub fn verify_for(d: &DocRef, model: &str) {
    if ai_sidecar::write(|sc| sc.verify(d, PIPELINE_VERSION, model)) {
        ai_sidecar::mark_dirty();
    }
}

/// Marca como vencidos los resúmenes de todos los documentos (lo editado por el autor se conserva).
pub fn mark_all_stale() {
    ai_sidecar::write(|sc| {
        for e in &mut sc.docs {
            if let Some(mut s) = entry_summary(e) {
                s.mark_stale();
                if let Ok(v) = serde_json::to_value(&s) {
                    e.summary = v;
                    e.pipeline_version = s.pipeline_version;
                    e.model = s.model.clone();
                    e.hash = 0;
                }
            }
        }
    });
    ai_sidecar::mark_dirty();
}

/// Escribe el resumen del documento abierto (ediciones del autor, resumen manual).
pub fn save(_doc: &Path, s: &StoredSummary) -> Result<(), String> {
    let d = active_lock().clone().ok_or_else(|| "no hay un documento abierto".to_owned())?;
    save_for(&d, s, false)
}

/// Resumen del documento abierto; si falta o está corrupto devuelve `None` (se reconstruye).
pub fn load(_doc: &Path) -> Option<StoredSummary> {
    let d = active_lock().clone()?;
    load_for(&d)
}

pub fn remove(_doc: &Path) {
    let d = active_lock().clone();
    if let Some(d) = d {
        remove_for(&d);
    }
}

/// Dígitos de ancho completo (０-９) a ASCII, para comparar cifras sin importar el tipo de letra.
fn ascii_digit(c: char) -> char {
    match c {
        '\u{ff10}'..='\u{ff19}' => char::from_u32(c as u32 - 0xff10 + '0' as u32).unwrap_or(c),
        _ => c,
    }
}

/// Clave tolerante: minúsculas, sin acentos, solo letras y dígitos (sin espacios, comillas,
/// guiones tipográficos ni puntuación).
fn key(s: &str) -> String {
    super::prompt::fold_key(s)
        .chars()
        .map(ascii_digit)
        .filter(|c| c.is_alphanumeric())
        .collect()
}

/// Palabras normalizadas (minúsculas, sin acentos ni puntuación) de un texto.
fn tokens(s: &str) -> Vec<String> {
    s.split(|c: char| !c.is_alphanumeric())
        .map(key)
        .filter(|t| !t.is_empty())
        .collect()
}

/// Las palabras de `q` aparecen seguidas, tal cual, en `hay`.
fn tokens_contiguous(hay: &[String], q: &[String]) -> bool {
    !q.is_empty() && hay.windows(q.len()).any(|w| w == q)
}

/// Las palabras de `q` aparecen en orden en `hay`, con a lo sumo `MAX_GAP` palabras de por medio
/// (p. ej. «404 Not Found» cuando el texto dice «404 / Debajo, casi borrado: / Not Found»).
fn tokens_in_order(hay: &[String], q: &[String]) -> bool {
    const MAX_GAP: usize = 6;
    if q.len() < 2 {
        return false;
    }
    'starts: for i in 0..hay.len() {
        if hay[i] != q[0] {
            continue;
        }
        let mut j = i + 1;
        for qt in &q[1..] {
            let end = (j + MAX_GAP + 1).min(hay.len());
            match (j..end).find(|k| hay[*k] == *qt) {
                Some(k) => j = k + 1,
                None => continue 'starts,
            }
        }
        return true;
    }
    false
}

/// ¿La cita aparece en el texto (ignorando espacios, acentos, mayúsculas, puntuación, comillas y
/// guiones tipográficos)? Una cita con puntos suspensivos se valida por tramos. Cada tramo vale si:
/// - tiene ≥ 8 letras/cifras y aparece seguido en el texto; o
/// - es corto (≥ 3) pero sus palabras aparecen exactas y seguidas («404 Not Found», «¡Adam!»); o
/// - sus palabras aparecen en orden con pocas palabras de por medio (≥ 8 letras).
pub fn quote_in_text(chunk: &str, quote: &str) -> bool {
    let frags: Vec<&str> = quote
        .split('…')
        .flat_map(|p| p.split("..."))
        .filter(|p| !key(p).is_empty())
        .collect();
    if frags.is_empty() {
        return false;
    }
    let hay = key(chunk);
    let hay_tok = tokens(chunk);
    let mut longest = 0;
    for f in &frags {
        let k = key(f);
        let n = k.chars().count();
        longest = longest.max(n);
        let q_tok = tokens(f);
        let ok = if n >= 8 {
            hay.contains(k.as_str()) || tokens_in_order(&hay_tok, &q_tok)
        } else {
            n >= 3 && tokens_contiguous(&hay_tok, &q_tok)
        };
        if !ok {
            return false;
        }
    }
    longest >= 3
}

/// Nombres propios y cifras del evento deben figurar en el fragmento (si no, es un invento).
fn point_is_grounded(chunk: &str, point: &str) -> bool {
    let body = match point.trim().strip_prefix('[').and_then(|r| r.split_once(']')) {
        Some((_, rest)) => rest,
        None => point,
    };
    let hay = super::prompt::fold_key(chunk);
    for (i, w) in body
        .split(|c: char| !c.is_alphanumeric())
        .filter(|t| !t.is_empty())
        .enumerate()
    {
        if w.chars().all(|c| c.is_ascii_digit()) {
            if !hay.contains(w) {
                return false;
            }
        } else if w.chars().count() >= 3 && w.chars().next().is_some_and(|c| c.is_uppercase()) {
            let k = super::prompt::fold_key(w);
            // La primera palabra puede ser un verbo conjugado: alcanza con que su raíz esté en el texto.
            let probe: String = if i == 0 { k.chars().take(4).collect() } else { k };
            if !hay.contains(&probe) {
                return false;
            }
        }
    }
    true
}

/// Separa líneas de evento pegadas («…»- [2] …) para que cada una se valide por su cuenta.
fn split_glued_events(reply: &str) -> String {
    let c: Vec<char> = reply.chars().collect();
    let mut out = String::with_capacity(reply.len() + 16);
    for i in 0..c.len() {
        if c[i] == '-'
            && i > 0
            && c[i - 1] != '\n'
            && c.get(i + 1) == Some(&' ')
            && c.get(i + 2) == Some(&'[')
            && c.get(i + 3).is_some_and(|d| d.is_ascii_digit())
        {
            out.push('\n');
        }
        out.push(c[i]);
    }
    out
}

fn is_section_label(s: &str) -> bool {
    matches!(
        s.trim().trim_matches(|c: char| matches!(c, '*' | '#' | '_' | ' ')).to_lowercase().as_str(),
        "puntos"
            | "puntos clave"
            | "resumen"
            | "resumen del fragmento"
            | "citas"
            | "citas textuales"
            | "notas"
            | "fragmento"
            | "fin del fragmento"
    )
}

fn is_heading_only(l: &str) -> bool {
    let t = l.trim().trim_matches(|c: char| matches!(c, '*' | '#' | '-' | '_' | ':' | ' '));
    if t.is_empty() {
        return true;
    }
    let k = t.to_lowercase();
    is_section_label(&k) || k.starts_with("parte ")
}

fn strip_bullet(s: &str) -> &str {
    let s = s.trim();
    let s = s.trim_start_matches(['-', '*', '•', '·']).trim_start();
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i > 0 && i < bytes.len() && (bytes[i] == b'.' || bytes[i] == b')') {
        return s[i + 1..].trim_start();
    }
    s
}

fn maybe_strip_label(l: &str) -> &str {
    if let Some(i) = l.find(':') {
        if is_section_label(&l[..i]) {
            return l[i + 1..].trim();
        }
    }
    l
}

fn consider(best: &mut Option<(usize, usize)>, i: usize, skip: usize) {
    if best.map_or(true, |(c, _)| i < c) {
        *best = Some((i, skip));
    }
}

fn clean_quote(s: &str) -> String {
    s.trim()
        .trim_matches(|c: char| {
            matches!(
                c,
                '«' | '»' | '"' | '\u{201c}' | '\u{201d}' | '\'' | '\u{2018}' | '\u{2019}' | ')' | ']' | '.' | ' '
            )
        })
        .to_owned()
}

fn strip_thinking(s: &str) -> &str {
    let t = s.trim();
    let Some(rest) = t.strip_prefix("<think>") else {
        return t;
    };
    match rest.find("</think>") {
        Some(end) => rest[end + "</think>".len()..].trim(),
        None => "",
    }
}

/// Punto y, si hay, la cita. Descarta solo líneas vacías y encabezados (PUNTOS:, RESUMEN:, …).
fn parse_point_line(line: &str) -> Option<(String, Option<String>)> {
    let l = strip_bullet(line);
    if l.is_empty() || is_heading_only(l) {
        return None;
    }
    let l = maybe_strip_label(l);
    let l = strip_bullet(l);
    if l.is_empty() || is_heading_only(l) {
        return None;
    }
    let (point, quote) = split_quote(l);
    if point.is_empty() {
        return None;
    }
    Some((point, quote))
}

fn split_quote(l: &str) -> (String, Option<String>) {
    let lower = l.to_lowercase();
    let mut cut: Option<(usize, usize)> = None;

    if let Some(i) = lower.find("cita:") {
        consider(&mut cut, i, 5);
    }
    if let Some(i) = l.find("||") {
        consider(&mut cut, i, 2);
    }
    let mut k = 0;
    while let Some(rel) = l[k..].find('|') {
        let i = k + rel;
        let next_bar = l[i + 1..].starts_with('|');
        let prev_bar = i > 0 && l.as_bytes()[i - 1] == b'|';
        if !next_bar && !prev_bar {
            consider(&mut cut, i, 1);
            break;
        }
        k = i + 1;
    }
    for mark in [" — ", " – ", " -- "] {
        if let Some(i) = l.find(mark) {
            consider(&mut cut, i, mark.len());
        }
    }
    for mark in ["«", "\"", "\u{201c}"] {
        if let Some(i) = l.find(mark) {
            consider(&mut cut, i, 0);
        }
    }
    for (i, c) in l.char_indices() {
        if c == '\'' || c == '\u{2018}' || c == '\u{2019}' {
            let prev_ok = i == 0
                || l[..i]
                    .chars()
                    .rev()
                    .next()
                    .is_some_and(|p| p.is_whitespace() || matches!(p, '|' | ':' | '—' | '–'));
            if prev_ok {
                consider(&mut cut, i, 0);
                break;
            }
        }
    }
    if let Some(i) = l.find(':') {
        let already_cita = lower.get(i.saturating_sub(4)..i + 1).is_some_and(|s| s.ends_with("cita:"));
        if !already_cita {
            let after = l[i + 1..].trim_start();
            let starts_quote = after.starts_with('«')
                || after.starts_with('"')
                || after.starts_with('\u{201c}')
                || after.starts_with('\'')
                || after.starts_with('\u{2018}');
            if starts_quote || after.chars().count() >= 8 {
                consider(&mut cut, i, 1);
            }
        }
    }

    let Some((i, skip)) = cut else {
        return (l.trim().to_owned(), None);
    };
    let point = l[..i]
        .trim()
        .trim_end_matches(['|', '(', '[', '-', '—', '–', ':'])
        .trim()
        .to_owned();
    let rest = if skip == 0 { &l[i..] } else { &l[i + skip..] };
    let quote = clean_quote(rest);
    if quote.is_empty() {
        (if point.is_empty() { l.trim().to_owned() } else { point }, None)
    } else {
        (if point.is_empty() { quote.clone() } else { point }, Some(quote))
    }
}

/// Eventos de una escena tras validar: solo se usan los de `kept`; `dropped` va al debug.
pub struct Validated {
    pub kept: Vec<String>,
    pub dropped: Vec<String>,
}

/// Cita válida: tal cual si aparece en el fragmento; si el modelo copió de más (cita larga), se
/// acorta a su primera frase o a sus primeras palabras mientras siga siendo literal.
fn recover_quote(chunk: &str, q: String) -> Option<String> {
    if quote_in_text(chunk, &q) {
        return Some(q);
    }
    let words: Vec<&str> = q.split_whitespace().collect();
    let mut tries: Vec<String> = Vec::new();
    if let Some(i) = q.find(['.', '?', '!', '…']) {
        let first = q[..i + q[i..].chars().next().map_or(1, |c| c.len_utf8())].trim().to_owned();
        if first.split_whitespace().count() >= 3 {
            tries.push(first);
        }
    }
    for n in [10usize, 6] {
        if words.len() > n {
            tries.push(words[..n].join(" "));
        }
    }
    if let Some(t) = tries.into_iter().find(|t| quote_in_text(chunk, t)) {
        return Some(t);
    }
    // Prefijo o subcadena literal de ≥ 8 letras: el tramo contiguo más largo que sí está en el texto.
    let n = words.len().min(40);
    for len in (1..=n).rev() {
        for a in 0..=(n - len) {
            let cand = words[a..a + len].join(" ");
            if key(&cand).chars().count() >= 8 && tokens_contiguous(&tokens(chunk), &tokens(&cand)) {
                return Some(clean_quote(&cand));
            }
        }
    }
    None
}

/// Valida cada evento contra el fragmento: la cita debe aparecer (normalizada, ≥ 8 letras) y los
/// nombres y cifras del evento deben estar en el fragmento. Lo demás se descarta, nunca se usa
/// para redactar. Quedan como `- [n] evento «cita»`.
pub fn validate_events(chunk: &str, reply: &str) -> Validated {
    let reply = split_glued_events(strip_thinking(reply));
    let mut v = Validated { kept: Vec::new(), dropped: Vec::new() };
    for line in reply.lines() {
        let Some((point, quote)) = parse_point_line(line) else {
            continue;
        };
        let quote = quote
            .and_then(|q| recover_quote(chunk, q))
            .and_then(|q| super::quality::verbatim_quote(chunk, &q));
        match quote {
            Some(q) if point_is_grounded(chunk, &point) => v.kept.push(format!("- {point} «{q}»")),
            _ => v.dropped.push(line.trim().to_owned()),
        }
    }
    v
}

/// Resumen mínimo sin inventar: 1-2 frases literales clave del fragmento (la primera con cuerpo
/// y la más larga), como eventos de importancia 2 con su cita.
pub fn fallback_events(chunk: &str) -> String {
    let mut sentences: Vec<String> = Vec::new();
    let mut cur = String::new();
    for ch in chunk.chars() {
        if ch == '\n' {
            sentences.push(std::mem::take(&mut cur));
            continue;
        }
        cur.push(ch);
        if matches!(ch, '.' | '?' | '!' | '…') {
            sentences.push(std::mem::take(&mut cur));
        }
    }
    sentences.push(cur);
    let good: Vec<String> = sentences
        .into_iter()
        .map(|s| s.trim().to_owned())
        .filter(|s| s.chars().filter(|c| c.is_alphanumeric()).count() >= 25 && s.chars().count() <= 220)
        .collect();
    let mut picks: Vec<&String> = Vec::new();
    if let Some(f) = good.first() {
        picks.push(f);
    }
    if let Some(l) = good.iter().max_by_key(|s| s.chars().count()) {
        if !picks.contains(&l) {
            picks.push(l);
        }
    }
    picks
        .into_iter()
        .map(|s| {
            let quote = s.split_whitespace().take(10).collect::<Vec<_>>().join(" ");
            format!("- [2] {s} «{}»", clean_quote(&quote))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Extrae `(punto, cita)` de un resumen de parte; omite los puntos sin cita válida.
pub fn points_with_quotes(summary: &str) -> Vec<(String, String)> {
    summary
        .lines()
        .filter_map(|l| {
            let (point, quote) = parse_point_line(l)?;
            let q = quote.filter(|q| !q.is_empty() && q != "sin cita")?;
            Some((point, q))
        })
        .collect()
}

/// Tras un cambio del texto: si el resumen fue editado por el autor, nunca se pisa;
/// si no, se usa el recién unido.
pub fn merged_after_rebuild(old: Option<&StoredSummary>, fresh: String) -> (String, bool) {
    match old {
        Some(o) if o.edited_by_user && !o.merged.trim().is_empty() => (o.merged.clone(), true),
        _ => (fresh, false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> StoredSummary {
        StoredSummary {
            version: 2,
            model: "qwen2.5:7b".into(),
            created_unix: 1,
            edited_by_user: false,
            chunks: vec![StoredChunk {
                offset: 0,
                hash: u64::MAX,
                summary: "- Adam llega «llegó a la aldea»".into(),
                section: String::new(),
                pipeline_version: PIPELINE_VERSION,
                model: "qwen2.5:7b".into(),
            }],
            merged: "Adam llega.".into(),
            deep: String::new(),
            edited_deep: false,
            complete: true,
            pipeline_version: PIPELINE_VERSION,
        }
    }

    #[test]
    fn legacy_file_loads_for_migration_and_corrupt_is_ignored() {
        let dir = std::env::temp_dir().join(format!("bbl_ai_sum_{}", now_unix()));
        std::fs::create_dir_all(&dir).unwrap();
        let doc = dir.join("cap.novel");
        assert!(legacy_load(&doc).is_none());
        let s = sample();
        assert!(path_for(&doc).to_string_lossy().ends_with("cap.novel.ai-summary.json"));
        std::fs::write(path_for(&doc), serde_json::to_string_pretty(&s).unwrap()).unwrap();
        assert_eq!(legacy_load(&doc), Some(s));
        std::fs::write(path_for(&doc), "{ roto").unwrap();
        assert!(legacy_load(&doc).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn quotes_are_validated_tolerantly_and_unverified_points_are_dropped() {
        let chunk = "Adam llegó a la aldea,  al amanecer. Nico cortaba leña.";
        assert!(quote_in_text(chunk, "LLEGÓ a la aldea al amanecer"));
        assert!(quote_in_text(chunk, "llego a la aldea…"));
        assert!(quote_in_text(chunk, "llegó a la aldea ... Nico cortaba leña"));
        assert!(!quote_in_text(chunk, "mató al panadero por venganza"));
        assert!(!quote_in_text(chunk, "corto"));
        let reply = "PUNTOS:\n- Adam llega a la aldea || «llegó a la aldea, al amanecer»\n- Nico odia a Adam CITA: \"Nico odiaba a Adam desde niño\"\n- Nico corta leña «Nico cortaba leña.»\n- Sin cita";
        let v = validate_events(chunk, reply);
        assert_eq!(v.kept.len(), 2);
        assert!(v.kept[0].contains("Adam llega a la aldea «llegó a la aldea, al amanecer»"));
        assert!(v.kept[1].contains("Nico corta leña «Nico cortaba leña»"));
        assert_eq!(v.dropped.len(), 2);
        assert!(v.dropped.iter().any(|d| d.contains("odiaba")));
        assert!(!v.kept.join("\n").contains("odiaba"));
        assert_eq!(points_with_quotes(&v.kept.join("\n")).len(), 2);
    }

    #[test]
    fn event_with_fake_quote_name_or_number_is_dropped() {
        let chunk = "Adam toma el hacha. Pesa más de lo que parece. El muchacho corta leña con facilidad.";
        let reply = "- [3] Adam coge una pluma y una pizarra || «anota rápidamente unas cifras»\n\
- [3] Adam anota 42 + 17 = 59 || «Pesa más de lo que parece»\n\
- [2] Lía y los demás abandonan la aldea || «Pesa más de lo que parece»\n\
- [3] Adam toma el hacha || «Adam toma el hacha»- [2] El muchacho corta leña || «corta leña con facilidad»";
        let v = validate_events(chunk, reply);
        assert_eq!(v.kept.len(), 2, "{:?}", v.kept);
        assert!(v.kept[0].contains("Adam toma el hacha") && v.kept[1].contains("El muchacho corta leña"));
        assert_eq!(v.dropped.len(), 3);
        let all = v.kept.join("\n");
        assert!(!all.contains("pluma") && !all.contains("42") && !all.contains("Lía"));
    }

    #[test]
    fn scene_without_valid_events_uses_literal_sentences() {
        let chunk = "El viento corta el cuello del abrigo.\nAdam empuja la puerta de la tienda y la campanilla suena igual que siempre.\nSí.";
        let f = fallback_events(chunk);
        assert!(f.lines().count() >= 1 && f.lines().count() <= 2);
        for l in f.lines() {
            assert!(l.starts_with("- [2] "));
            let q = l.rsplit_once('«').unwrap().1.trim_end_matches('»');
            assert!(quote_in_text(chunk, q));
        }
        assert!(fallback_events("  \n ").is_empty());
    }

    #[test]
    fn user_edits_are_preserved_when_text_changes() {
        let mut old = sample();
        old.edited_by_user = true;
        old.merged = "Versión del autor".into();
        let (m, kept) = merged_after_rebuild(Some(&old), "Resumen nuevo".into());
        assert!(kept);
        assert_eq!(m, "Versión del autor");
        old.edited_by_user = false;
        let (m, kept) = merged_after_rebuild(Some(&old), "Resumen nuevo".into());
        assert!(!kept);
        assert_eq!(m, "Resumen nuevo");
    }

    #[test]
    fn old_json_without_pipeline_fields_is_stale() {
        let raw = r#"{
            "version": 2,
            "model": "qwen2.5:7b",
            "created_unix": 1,
            "edited_by_user": false,
            "chunks": [{"offset": 0, "hash": 1, "summary": "x", "section": "1. a"}],
            "merged": "viejo",
            "deep": "1. a"
        }"#;
        let mut s: StoredSummary = serde_json::from_str(raw).unwrap();
        assert_eq!(s.pipeline_version, 0);
        assert_eq!(s.chunks[0].pipeline_version, 0);
        assert_eq!(s.chunks[0].model, "");
        assert!(!s.is_current("qwen2.5:7b"));
        assert!(!s.chunks[0].is_current(1, "qwen2.5:7b"));
        s.pipeline_version = PIPELINE_VERSION;
        s.chunks[0].pipeline_version = PIPELINE_VERSION;
        s.chunks[0].model = "qwen2.5:7b".into();
        assert!(s.is_current("qwen2.5:7b"));
        assert!(s.chunks[0].is_current(1, "qwen2.5:7b"));
        assert!(!s.is_current("qwen2.5:14b"));
        assert!(!s.chunks[0].is_current(99, "qwen2.5:7b"));
    }

    #[test]
    fn mark_stale_keeps_user_edits() {
        let mut s = sample();
        s.edited_by_user = true;
        s.merged = "Versión del autor".into();
        s.mark_stale();
        assert_eq!(s.merged, "Versión del autor");
        assert!(s.edited_by_user);
        assert_eq!(s.chunks[0].pipeline_version, 0);
        assert!(s.chunks[0].model.is_empty());
        assert_eq!(s.pipeline_version, PIPELINE_VERSION);
        assert_eq!(s.model, "qwen2.5:7b");
        s.edited_by_user = false;
        s.chunks[0].pipeline_version = PIPELINE_VERSION;
        s.chunks[0].model = "qwen2.5:7b".into();
        s.mark_stale();
        assert_eq!(s.pipeline_version, 0);
        assert!(s.model.is_empty());
        assert!(!s.complete);
    }
}

#[cfg(test)]
mod recover_quote_tests {
    use super::*;

    #[test]
    fn long_quote_is_shortened_to_a_literal_prefix() {
        let chunk = "Adam ve: solo hay piedra negra y quebrada, arcos que sostienen el vacío y columnas partidas. Más allá, nada.";
        let q = "Adam ve: solo hay piedra negra y quebrada, arcos que sostienen el vacío y columnas partidas. Y un cielo rojo.".to_owned();
        let r = recover_quote(chunk, q).unwrap();
        assert!(r.starts_with("Adam ve") && quote_in_text(chunk, &r));
        assert!(recover_quote(chunk, "algo que no aparece en el texto para nada".to_owned()).is_none());
        let v = validate_events(chunk, "- [3] Adam aparece entre ruinas || «Adam ve: solo hay piedra negra y quebrada, arcos que sostienen el vacío y columnas partidas. Y un cielo rojo.»");
        assert_eq!(v.kept.len(), 1);
    }
}

#[cfg(test)]
mod quote_filter_tests {
    use super::*;

    const CHUNK: &str = "Adam empuja la puerta de la tienda. ¡Adam! grita Ana desde el fondo.\nSolo, en el centro, tres números pálidos, a punto de desvanecerse.\n404\nDebajo, casi borrado:\nNot Found\nAdam se queda quieto. El muchacho dice: «Ya veo...» y luego «Ninguno.» con calma. Ahí \u{ff14}\u{ff10}\u{ff14} otra vez.";

    #[test]
    fn short_exact_and_gapped_quotes_are_accepted() {
        assert!(quote_in_text(CHUNK, "404 Not Found"));
        assert!(quote_in_text(CHUNK, "\"404 Not Found\""));
        assert!(quote_in_text(CHUNK, "¡Adam!"));
        assert!(quote_in_text(CHUNK, "Ya veo..."));
        assert!(quote_in_text(CHUNK, "Ninguno."));
        // cifras de ancho completo y guiones/comillas tipográficas
        assert!(quote_in_text(CHUNK, "404 otra vez"));
        // inventos: siguen fuera
        assert!(!quote_in_text(CHUNK, "Nadie"));
        assert!(!quote_in_text(CHUNK, "404 Forbidden"));
        assert!(!quote_in_text(CHUNK, "Not Found 404 Debajo"));
    }

    #[test]
    fn the_404_event_is_kept_by_the_validator() {
        let reply = "- [3] Adam descubre que el panel del chico es negro y muestra un error 404 || «404 Not Found»\n\
- [2] Adam empuja la puerta de la tienda || «Adam empuja la puerta de la tienda y se rinde y se va lejos»";
        let v = validate_events(CHUNK, reply);
        assert_eq!(v.kept.len(), 2, "kept={:?} dropped={:?}", v.kept, v.dropped);
        assert!(v.kept[0].contains("404 Not Found"));
        // la cita con cola inventada se acorta a su prefijo literal
        assert!(v.kept[1].contains("«Adam empuja la puerta de la") && !v.kept[1].contains("rinde"), "{:?}", v.kept[1]);
    }
}

#[cfg(test)]
mod sidecar_tests {
    use super::*;
    use serde_json::json;

    fn d(pos: usize, title: &str, hash: u64) -> DocRef {
        DocRef { section: "story".into(), pos, title: title.into(), hash }
    }

    fn stored(model: &str) -> StoredSummary {
        StoredSummary {
            version: 2,
            model: model.into(),
            created_unix: 1,
            edited_by_user: false,
            chunks: vec![StoredChunk {
                offset: 0,
                hash: 5,
                summary: "- [3] algo «literal»".into(),
                section: "1. Escena".into(),
                pipeline_version: PIPELINE_VERSION,
                model: model.into(),
            }],
            merged: "corto".into(),
            deep: "1. Escena".into(),
            edited_deep: false,
            complete: true,
            pipeline_version: PIPELINE_VERSION,
        }
    }

    #[test]
    fn summary_survives_the_trip_through_the_hidden_section_in_project_order() {
        let mut sc = AiSidecar::default();
        for (pos, title, hash) in [(2usize, "C", 30u64), (0, "A", 10), (1, "B", 20)] {
            let s = stored("qwen3:8b");
            sc.upsert(&d(pos, title, hash), s.pipeline_version, &s.model, true, serde_json::to_value(&s).unwrap());
        }
        let titles: Vec<&str> = sc.docs.iter().map(|e| e.title.as_str()).collect();
        assert_eq!(titles, ["A", "B", "C"], "de primero a ultimo");
        let back = entry_summary(sc.get(&d(1, "B", 20)).unwrap()).unwrap();
        assert_eq!(back, stored("qwen3:8b"));
        let json = serde_json::to_string(&sc).unwrap();
        let again: AiSidecar = serde_json::from_str(&json).unwrap();
        assert_eq!(again, sc);
    }

    #[test]
    fn stale_detection_only_picks_docs_whose_hash_pipeline_or_model_changed() {
        let mut sc = AiSidecar::default();
        let docs = [d(0, "A", 10), d(1, "B", 20), d(2, "C", 30)];
        for (i, doc) in docs.iter().enumerate() {
            let s = stored("m");
            // El segundo no quedó completo; los otros dos están al día.
            sc.upsert(doc, s.pipeline_version, &s.model, i != 1, serde_json::to_value(&s).unwrap());
        }
        assert_eq!(pending_indices(&sc, &docs, "m"), vec![1], "los que están al día se saltean");
        assert_eq!(pending_indices(&sc, &docs, "otro"), vec![0, 1, 2], "otro modelo: todo de nuevo");
        let edited = [d(0, "A", 11), docs[1].clone(), docs[2].clone()];
        assert_eq!(pending_indices(&sc, &edited, "m"), vec![0, 1], "texto editado: se rehace ese documento");
        let old = stored("m");
        sc.upsert(&docs[2], PIPELINE_VERSION - 1, "m", true, serde_json::to_value(&old).unwrap());
        assert_eq!(pending_indices(&sc, &docs, "m"), vec![1, 2], "pipeline viejo");
        sc.verify(&docs[1], PIPELINE_VERSION, "m");
        assert_eq!(pending_indices(&sc, &docs, "m"), vec![2]);
    }
}
