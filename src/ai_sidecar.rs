//! Seccion oculta del `.novel` con los resumenes del asistente.
//!
//! El editor solo la guarda y la devuelve tal cual (datos opacos): no se muestra en el arbol,
//! no entra en ninguna exportacion, no se busca y no forma parte del texto de ningun documento.
//! Solo el modulo `ai` la lee y la escribe. Los resumenes son metadatos, nunca texto del documento.
//!
//! En el archivo vive en el campo opcional `ai_summaries` de `NovelProjectData`
//! (`#[serde(default, skip_serializing_if = ...)]`): los `.novel` viejos cargan sin ella y las
//! versiones viejas de la app la ignoran. La build web (sin asistente) la conserva intacta.
#![cfg_attr(not(feature = "ai-assistant"), allow(dead_code))]

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::sync::{Mutex, MutexGuard, OnceLock};

pub const SIDECAR_VERSION: u32 = 1;
pub const SECTION_STORY: &str = "story";
/// Secciones del proyecto en el orden en que se guardan las entradas.
pub const SECTIONS: [&str; 6] = ["story", "characters", "worldbuilding", "drafts", "outline", "notes"];

fn section_rank(section: &str) -> usize {
    SECTIONS.iter().position(|s| *s == section).unwrap_or(SECTIONS.len())
}

fn section_of(id: &str) -> &str {
    id.split(':').next().unwrap_or("")
}

/// Un documento del proyecto tal como esta ahora (posicion, titulo y hash de su texto).
#[derive(Clone, Debug, PartialEq)]
pub struct DocRef {
    pub section: String,
    pub pos: usize,
    pub title: String,
    pub hash: u64,
}

impl DocRef {
    /// Clave por posicion: `story:0` es el primer capitulo.
    pub fn id(&self) -> String {
        format!("{}:{}", self.section, self.pos)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AiDocEntry {
    /// `seccion:posicion` (por ejemplo `story:3`).
    pub id: String,
    /// Posicion del documento en el proyecto (primero a ultimo).
    pub order: usize,
    pub title: String,
    /// Hash del texto con el que se verifico por ultima vez el resumen completo (0 = sin verificar).
    #[serde(default)]
    pub hash: u64,
    #[serde(default)]
    pub pipeline_version: u32,
    #[serde(default)]
    pub model: String,
    /// El resumen en si (lo interpreta solo el asistente).
    pub summary: Value,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct AiSidecar {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub docs: Vec<AiDocEntry>,
}

impl AiSidecar {
    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    /// Entrada de un documento: misma posicion y titulo; si no, mismo texto; si no, mismo titulo
    /// (sobrevive a reordenar capitulos y a editar su texto).
    fn find_in(&self, d: &DocRef, used: &[bool]) -> Option<usize> {
        let n = self.docs.len();
        let free = |i: usize| !used.get(i).copied().unwrap_or(false) && section_of(&self.docs[i].id) == d.section;
        let id = d.id();
        if let Some(i) = (0..n).find(|&i| free(i) && self.docs[i].id == id && self.docs[i].title == d.title) {
            return Some(i);
        }
        let by_hash: Vec<usize> = (0..n).filter(|&i| free(i) && d.hash != 0 && self.docs[i].hash == d.hash).collect();
        if by_hash.len() == 1 {
            return Some(by_hash[0]);
        }
        if !d.title.trim().is_empty() {
            let by_title: Vec<usize> = (0..n).filter(|&i| free(i) && self.docs[i].title == d.title).collect();
            if by_title.len() == 1 {
                return Some(by_title[0]);
            }
        }
        None
    }

    fn index_of(&self, d: &DocRef) -> Option<usize> {
        self.find_in(d, &[])
    }

    pub fn get(&self, d: &DocRef) -> Option<&AiDocEntry> {
        self.index_of(d).map(|i| &self.docs[i])
    }

    /// Crea o actualiza la entrada y deja todas ordenadas por documento (primero a ultimo).
    /// `verified`: el resumen quedo completo para el texto actual (se guarda su hash).
    pub fn upsert(&mut self, d: &DocRef, pipeline_version: u32, model: &str, verified: bool, summary: Value) {
        self.version = SIDECAR_VERSION;
        match self.index_of(d) {
            Some(i) => {
                let e = &mut self.docs[i];
                e.id = d.id();
                e.order = d.pos;
                e.title = d.title.clone();
                if verified {
                    e.hash = d.hash;
                }
                e.pipeline_version = pipeline_version;
                e.model = model.to_owned();
                e.summary = summary;
            }
            None => self.docs.push(AiDocEntry {
                id: d.id(),
                order: d.pos,
                title: d.title.clone(),
                hash: if verified { d.hash } else { 0 },
                pipeline_version,
                model: model.to_owned(),
                summary,
            }),
        }
        self.docs.sort_by_key(|e| (section_rank(section_of(&e.id)), e.order));
    }

    /// Marca el resumen de un documento como al dia (mismo texto, pipeline y modelo). `true` si cambio.
    pub fn verify(&mut self, d: &DocRef, pipeline_version: u32, model: &str) -> bool {
        let Some(i) = self.index_of(d) else {
            return false;
        };
        let e = &mut self.docs[i];
        let changed = e.hash != d.hash || e.pipeline_version != pipeline_version || e.model != model;
        e.hash = d.hash;
        e.pipeline_version = pipeline_version;
        e.model = model.to_owned();
        changed
    }

    pub fn remove(&mut self, d: &DocRef) -> bool {
        match self.index_of(d) {
            Some(i) => {
                self.docs.remove(i);
                true
            }
            None => false,
        }
    }

    /// Alinea las entradas con los documentos actuales (`docs` ya viene en orden de proyecto):
    /// actualiza posicion y titulo, ordena de primero a ultimo y descarta las huerfanas.
    /// Devuelve `true` si algo cambio.
    pub fn sync(&mut self, docs: &[DocRef]) -> bool {
        let mut used = vec![false; self.docs.len()];
        let mut picked: Vec<(usize, usize)> = Vec::new();
        for (k, d) in docs.iter().enumerate() {
            if let Some(i) = self.find_in(d, &used) {
                used[i] = true;
                picked.push((i, k));
            }
        }
        let mut changed = picked.len() != self.docs.len();
        let mut last: Option<usize> = None;
        for &(i, k) in &picked {
            let (e, d) = (&self.docs[i], &docs[k]);
            if e.id != d.id() || e.order != d.pos || e.title != d.title {
                changed = true;
            }
            if last.is_some_and(|l| i < l) {
                changed = true;
            }
            last = Some(i);
        }
        if changed {
            let mut old: Vec<Option<AiDocEntry>> = std::mem::take(&mut self.docs).into_iter().map(Some).collect();
            for (i, k) in picked {
                if let Some(mut e) = old[i].take() {
                    let d = &docs[k];
                    e.id = d.id();
                    e.order = d.pos;
                    e.title = d.title.clone();
                    self.docs.push(e);
                }
            }
        }
        changed
    }
}

// ───────────────────────── estado compartido del proyecto abierto ─────────────────────────

struct Shared {
    side: AiSidecar,
    /// Seccion que esta version no entiende: se conserva tal cual al guardar.
    opaque: Option<Value>,
    dirty: bool,
    generation: u64,
}

fn shared() -> MutexGuard<'static, Shared> {
    static S: OnceLock<Mutex<Shared>> = OnceLock::new();
    S.get_or_init(|| {
        Mutex::new(Shared {
            side: AiSidecar::default(),
            opaque: None,
            dirty: false,
            generation: 1,
        })
    })
    .lock()
    .unwrap_or_else(|e| e.into_inner())
}

/// Al abrir un proyecto: instala la seccion leida del `.novel` (o ninguna).
pub fn install(v: Option<Value>) {
    let mut g = shared();
    g.generation += 1;
    g.dirty = false;
    g.side = AiSidecar::default();
    g.opaque = None;
    if let Some(v) = v {
        match serde_json::from_value::<AiSidecar>(v.clone()) {
            Ok(s) if s.version <= SIDECAR_VERSION => g.side = s,
            _ => g.opaque = Some(v),
        }
    }
}

/// Proyecto nuevo o cerrado.
pub fn clear() {
    install(None);
}

/// Lo que se escribe en el `.novel` al guardar (`None` si no hay nada).
pub fn snapshot() -> Option<Value> {
    let g = shared();
    if !g.side.is_empty() {
        return serde_json::to_value(&g.side).ok();
    }
    g.opaque.clone()
}

/// Sube cada vez que se abre o se cierra un proyecto.
pub fn generation() -> u64 {
    shared().generation
}

pub fn read<R>(f: impl FnOnce(&AiSidecar) -> R) -> R {
    f(&shared().side)
}

pub fn write<R>(f: impl FnOnce(&mut AiSidecar) -> R) -> R {
    f(&mut shared().side)
}

/// Hay cambios que todavia no se guardaron en el `.novel`.
pub fn mark_dirty() {
    shared().dirty = true;
}

pub fn take_dirty() -> bool {
    std::mem::take(&mut shared().dirty)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn d(section: &str, pos: usize, title: &str, hash: u64) -> DocRef {
        DocRef { section: section.into(), pos, title: title.into(), hash }
    }

    #[test]
    fn entries_are_ordered_first_to_last_across_sections() {
        let mut s = AiSidecar::default();
        s.upsert(&d("story", 2, "C", 3), 3, "m", true, json!("c"));
        s.upsert(&d("characters", 0, "Ana", 9), 3, "m", true, json!("ana"));
        s.upsert(&d("story", 0, "A", 1), 3, "m", true, json!("a"));
        s.upsert(&d("story", 1, "B", 2), 3, "m", true, json!("b"));
        let ids: Vec<&str> = s.docs.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["story:0", "story:1", "story:2", "characters:0"]);
    }

    #[test]
    fn sync_follows_reorders_edits_and_drops_orphans() {
        let mut s = AiSidecar::default();
        for (i, (t, h)) in [("A", 1u64), ("B", 2), ("C", 3)].iter().enumerate() {
            s.upsert(&d("story", i, t, *h), 3, "m", true, json!(t));
        }
        // B pasa al principio, C se edita (otro hash, mismo titulo) y A se borra.
        let now = [d("story", 0, "B", 2), d("story", 1, "C", 33)];
        assert!(s.sync(&now));
        assert_eq!(s.docs.len(), 2);
        assert_eq!((s.docs[0].id.as_str(), s.docs[0].title.as_str()), ("story:0", "B"));
        assert_eq!((s.docs[1].id.as_str(), s.docs[1].title.as_str()), ("story:1", "C"));
        assert_eq!(s.docs[1].summary, json!("C"), "el resumen del capitulo editado se conserva");
        assert_eq!(s.docs[1].hash, 3, "sigue marcado con el texto verificado, no con el nuevo");
        assert!(!s.sync(&now), "sin cambios no hace nada");
    }

    #[test]
    fn global_section_installs_snapshots_and_keeps_unknown_data() {
        let g0 = generation();
        install(None);
        assert!(snapshot().is_none());
        assert!(generation() > g0);
        write(|s| s.upsert(&d("story", 0, "A", 1), 3, "m", true, json!({"x": 1})));
        mark_dirty();
        assert!(take_dirty() && !take_dirty());
        let v = snapshot().expect("hay resumenes");
        install(Some(v.clone()));
        assert_eq!(read(|s| s.docs.len()), 1);
        assert_eq!(snapshot(), Some(v));
        // Una seccion que esta version no entiende no se pierde al guardar.
        let weird = json!({"version": 99, "docs": "otro formato"});
        install(Some(weird.clone()));
        assert!(read(|s| s.is_empty()));
        assert_eq!(snapshot(), Some(weird));
        clear();
        assert!(snapshot().is_none());
    }
}