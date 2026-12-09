//! Asistente de escritura con IA (Ollama local).
//!
//! MÓDULO AISLADO: todo el asistente vive en `src/ai/`, detrás de la feature de
//! Cargo `ai-assistant`. Para quitarlo, ver `REMOVE_AI.md`.
//!
//! Garantías: solo usa el texto del documento activo. Cualquier cambio (texto o
//! notas) se propone y espera confirmación (Aplicar / Descartar); nunca se aplica
//! solo. El texto se edita en memoria (deshacer con Ctrl+Z); las notas usan la
//! API existente y se pueden deshacer desde el chat. Nunca guarda archivos.

mod background;
mod diffview;
mod ollama;
mod panel;
mod prompt;
mod quality;
mod revise;
mod chunked;
mod summary_store;
mod mcp;

use crate::{
    document::{Document, PAGE_BREAK},
    settings::{OpenTab, ViewSettings, WorkbenchSection},
    theme::color,
    ui::{editor, notes},
};
use eframe::egui::{self, Align2, Color32, Context, FontId, Sense, Vec2};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, TryRecvError},
        Arc, Mutex, MutexGuard,
    },
    time::{Duration, Instant},
};

pub const NEED_FILE: &str = "Abrí un archivo .novel";
pub const REQUEST_TIMEOUT_SECS: u64 = 120;
const DEFAULT_HOST: &str = "http://localhost:11434";
const STATE_KEY: &str = "babylon_ai_assistant";
const HISTORY_MESSAGES: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    Selection,
    Chapter,
    Novel,
}

/// Preferencias del asistente (`ai_assistant.json` junto al ejecutable).
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct AiSettings {
    pub enabled: bool,
    pub model: String,
    pub scope: Scope,
    pub insert_at_cursor: bool,
    pub host: String,
    /// Armar el resumen en segundo plano al abrir un archivo.
    pub bg_summary: bool,
    /// Modelo del resumen en segundo plano; vacío = automático (qwen3:8b, luego qwen2.5:14b, luego el del chat).
    pub summary_model: String,
    /// Límite de RAM del sistema en uso (%); al pasarlo el resumen se corta. 0 = sin límite.
    pub ram_limit_pct: u32,
    /// Servidor MCP local para conectar un agente externo (solo escritorio).
    pub mcp_enabled: bool,
    /// Puerto local del servidor MCP (siempre en 127.0.0.1).
    pub mcp_port: u16,
    /// Token local obligatorio para autenticar clientes MCP.
    pub mcp_token: String,
    /// Permitir que un agente externo modifique el proyecto abierto por MCP.
    /// Solo aplica a documentos en memoria; nunca escribe archivos del sistema.
    pub mcp_allow_write: bool,
    /// Ancho recordado del panel del asistente.
    pub panel_width: f32,
}

impl Default for AiSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            model: String::new(),
            scope: Scope::Chapter,
            insert_at_cursor: false,
            host: DEFAULT_HOST.to_owned(),
            bg_summary: true,
            summary_model: String::new(),
            ram_limit_pct: background::DEFAULT_RAM_LIMIT_PCT,
            mcp_enabled: false,
            mcp_port: 8765,
            mcp_token: String::new(),
            mcp_allow_write: false,
            panel_width: 340.0,
        }
    }
}

impl AiSettings {
    fn path() -> PathBuf {
        std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|d| d.join("ai_assistant.json")))
            .unwrap_or_else(|| PathBuf::from("ai_assistant.json"))
    }

    fn load() -> Self {
        std::fs::read_to_string(Self::path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(self) {
            if let Err(e) = std::fs::write(Self::path(), json) {
                eprintln!("No se pudieron guardar las preferencias del asistente: {e}");
            }
        }
    }
}

/// Genera un token local para autenticar clientes MCP. No usa dependencias
/// externas: mezcla tiempo de alta resolución con el id del proceso.
pub(super) fn new_mcp_token() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0) as u64;
    let mut x = nanos ^ ((std::process::id() as u64) << 32) ^ 0x9E37_79B9_7F4A_7C15;
    let mut out = String::with_capacity(32);
    for _ in 0..4 {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        out.push_str(&format!("{:08x}", (x & 0xffff_ffff) as u32));
    }
    out
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    User,
    Assistant,
}

struct ChatMsg {
    role: Role,
    text: String,
}

#[derive(Clone, PartialEq)]
enum ModelsState {
    Unknown,
    Loading,
    Ready,
    Failed(String),
}

/// Rango del documento activo que se reemplazaría (índices de carácter).
#[derive(Clone)]
struct Target {
    tab: Option<OpenTab>,
    pane: usize,
    start: usize,
    end: usize,
    original: String,
    /// True si el destino es una selección del autor (único rango permitido en ese caso).
    from_selection: bool,
}

#[derive(Clone)]
struct NoteDraft {
    quote: String,
    note: String,
    score: Option<f32>,
    range: Option<(usize, usize)>,
}

#[derive(Clone)]
enum ChangeKind {
    Text {
        target: Target,
        replacement: String,
        /// Si hay aviso, Aplicar queda desactivado (recorte masivo).
        blocked: Option<String>,
    },
    Note { draft: NoteDraft },
    /// Comentario sin efecto en el documento (p. ej. la valoración general): no se «aplica».
    Comment { draft: NoteDraft },
}

impl ChangeKind {
    fn is_applyable(&self) -> bool {
        match self {
            ChangeKind::Text { blocked, .. } => blocked.is_none(),
            ChangeKind::Note { .. } => true,
            ChangeKind::Comment { .. } => true,
        }
    }

    fn blocked_warning(&self) -> Option<&str> {
        match self {
            ChangeKind::Text { blocked, .. } => blocked.as_deref(),
            _ => None,
        }
    }
}

/// Pedido de cambio de texto: si el modelo no devuelve el bloque, se reintenta una sola vez.
struct PendingEdit {
    retried: bool,
    first_reply: String,
}

struct Synthesis {
    extracts: Vec<String>,
    user: String,
    scope: Scope,
    /// Huellas del texto leído, para refrescar el resumen al terminar una relectura.
    hashes: Vec<(usize, u64)>,
    path: Option<PathBuf>,
}

enum JobKind {
    Answer,
    Summary {
        path: PathBuf,
        answer_after: bool,
        novel_hash: u64,
        novel_summary: String,
        reused: Vec<CachedExtract>,
    },
    /// Redacta la sección profunda de cada escena sin sección.
    Deep {
        path: PathBuf,
        answer_after: bool,
        novel_hash: u64,
        novel_summary: String,
        all: Vec<CachedExtract>,
        numbers: Vec<usize>,
        total: usize,
    },
    /// Elige los 3 hechos clave de cada escena (índices).
    Pick {
        path: PathBuf,
        answer_after: bool,
        novel_hash: u64,
        novel_summary: String,
        all: Vec<CachedExtract>,
    },
}

#[derive(Clone)]
struct CachedExtract {
    offset: usize,
    hash: u64,
    extract: String,
    /// Sección del resumen profundo de esta escena.
    section: String,
}

struct SummaryCache {
    path: PathBuf,
    chunks: Vec<CachedExtract>,
    chapter_summary: String,
    novel_hash: Option<u64>,
    novel_summary: Option<String>,
    /// El autor editó el resumen: se usa tal cual y nunca se pisa sin confirmar.
    edited: bool,
    /// Resumen profundo (secciones por escena) y si el autor lo editó.
    deep: String,
    edited_deep: bool,
}

#[derive(Clone)]
struct SummaryBuild {
    path: PathBuf,
    chunks: Vec<CachedExtract>,
    answer_after: bool,
    novel_hash: u64,
    novel_summary: String,
}

struct PendingAnswer {
    user_text: String,
    scope: Scope,
    review: bool,
    has_sel: bool,
    target: Target,
    source_text: String,
    source_offset: usize,
    source_chars: usize,
    num_ctx: u32,
    host: String,
    model: String,
    search_text: String,
    search_offset: usize,
    cursor: usize,
}

struct Streaming {
    rx: Receiver<ollama::Event>,
    cancel: Arc<AtomicBool>,
    buf: String,
    target: Target,
    review: bool,
    started: Instant,
    /// Último dato recibido: el tope de {REQUEST_TIMEOUT_SECS} s cuenta desde acá.
    last_activity: Instant,
    search_text: String,
    search_offset: usize,
    num_ctx: u32,
    tried_fallback: bool,
    host: String,
    model: String,
    messages: Vec<(&'static str, String)>,
    chunk: Option<usize>,
    synthesis: Option<Synthesis>,
    summary_build: Option<SummaryBuild>,
}

struct ChunkJob {
    chunks: Vec<(usize, String, u64)>,
    index: usize,
    retries: u8,
    extracts: Vec<String>,
    review: bool,
    num_ctx: u32,
    user_text: String,
    target: Target,
    search_text: String,
    search_offset: usize,
    scope: Scope,
    host: String,
    model: String,
    kind: JobKind,
}

enum Applied {
    Text {
        pane: usize,
        start: usize,
        old: String,
        new: String,
        tab: Option<OpenTab>,
    },
    Notes {
        notes: Vec<crate::settings::StickyNote>,
    },
}

struct AiState {
    settings: AiSettings,
    open: bool,
    was_open: bool,
    input: String,
    messages: Vec<ChatMsg>,
    models: Vec<String>,
    models_state: ModelsState,
    models_rx: Option<Receiver<Result<Vec<String>, String>>>,
    stream: Option<Streaming>,
    changes: Vec<ChangeKind>,
    last_target: Option<Target>,
    undo_stack: Vec<Applied>,
    redo_stack: Vec<Applied>,
    applied_note_ids: Vec<u64>,
    chunk_job: Option<ChunkJob>,
    finalizing: bool,
    /// Pasos visibles en el bloque «Procesando».
    steps: Vec<String>,
    /// Razonamiento del modelo («Pensamiento»); nunca va a la respuesta ni a propuestas.
    thinking: String,
    error: Option<String>,
    notice: Option<String>,
    pending_edit: Option<PendingEdit>,
    /// «Pedir cambio» en curso sobre una propuesta.
    revise: Option<revise::ReviseJob>,
    /// Propuestas por tramos en curso (selección grande): un tramo a la vez.
    multi: Option<chunked::MultiJob>,
    /// Última selección del autor: «no mejoramos…», «más cambios» la retoman sin volver a seleccionar.
    scope_memory: Option<Target>,
    /// Texto escrito en el campo «Pedir cambio» de cada tarjeta (clave: el original anclado).
    revise_inputs: Vec<(String, String)>,
    /// Versiones anteriores de cada propuesta, para «Deshacer cambio de propuesta».
    revise_hist: Vec<(String, Vec<String>)>,
    /// Posición k/N y motivo de cada tarjeta cuando una respuesta trae varias propuestas.
    card_meta: Vec<(String, revise::CardMeta)>,
    /// Objetos que la última propuesta introducía sin estar en el texto (para el reintento).
    ground_words: String,
    /// Recorte grande permitido que espera la segunda pulsación de Aplicar: (inicio, fin, largo nuevo).
    cut_confirm: Option<(usize, usize, usize)>,
    /// Propuesta de texto abierta en la vista doble (índice en `changes`).
    diff_open: Option<usize>,
    /// Centrar el scroll de la vista doble en el tramo que cambia (una vez).
    diff_center: bool,
    diff_cache: Option<diffview::Cache>,
    summary: Option<SummaryCache>,
    summary_pending: Option<PendingAnswer>,
    /// El resumen no se pudo armar: se responde releyendo (no se queda esperando).
    summary_failed: bool,
    /// Nombres propios del capítulo (del texto), para la redacción profunda.
    summary_names: String,
    /// Próxima llamada a Ollama con temperatura 0 (resumen fiel).
    cold_next: bool,
    /// Si hay valor, es el `num_predict` de la próxima llamada (pasada clave: 200).
    predict_next: Option<u32>,
    summary_open: bool,
    summary_edit: String,
    summary_edit_deep: String,
    /// Documento al que pertenecen los textos editables de la ventana de resumen.
    summary_edit_doc: Option<(WorkbenchSection, usize)>,
    /// Copia del resumen cargado en los textos editables (para detectar cambios del worker sin pisar ediciones).
    summary_edit_src: (String, String),
    summary_tab_deep: bool,
    summary_regen_confirm: bool,
    /// Estado del resumen en segundo plano (lado de la interfaz).
    bg: background::Ui,
    /// Rectángulo del panel del asistente en el último frame (para el tirador de ancho).
    panel_rect: Option<egui::Rect>,
}

impl AiState {
    fn new() -> Self {
        Self {
            settings: AiSettings::load(),
            open: false,
            was_open: false,
            input: String::new(),
            messages: Vec::new(),
            models: Vec::new(),
            models_state: ModelsState::Unknown,
            models_rx: None,
            stream: None,
            changes: Vec::new(),
            last_target: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            applied_note_ids: Vec::new(),
            chunk_job: None,
            finalizing: false,
            steps: Vec::new(),
            thinking: String::new(),
            error: None,
            notice: None,
            pending_edit: None,
            revise: None,
            multi: None,
            scope_memory: None,
            revise_inputs: Vec::new(),
            revise_hist: Vec::new(),
            card_meta: Vec::new(),
            ground_words: String::new(),
            cut_confirm: None,
            diff_open: None,
            diff_center: false,
            diff_cache: None,
            summary: None,
            summary_pending: None,
            summary_failed: false,
            summary_names: String::new(),
            cold_next: false,
            predict_next: None,
            summary_open: false,
            summary_edit: String::new(),
            summary_edit_deep: String::new(),
            summary_edit_doc: None,
            summary_edit_src: (String::new(), String::new()),
            summary_tab_deep: false,
            summary_regen_confirm: false,
            bg: background::Ui::default(),
            panel_rect: None,
        }
    }
}

type Shared = Arc<Mutex<AiState>>;

/// Texto para la barra de estado mientras el resumen en segundo plano trabaja o espera.
pub fn status_text() -> Option<String> {
    background::status_line().filter(|l| l.active).map(|l| l.text)
}

/// Al cerrar la app: corta el resumen en segundo plano y descarga el modelo de Ollama.
pub fn shutdown() {
    background::shutdown();
}

fn cache_from_stored(path: &PathBuf, s: summary_store::StoredSummary) -> SummaryCache {
    SummaryCache {
        path: path.clone(),
        chunks: s
            .chunks
            .iter()
            .map(|c| CachedExtract {
                offset: c.offset,
                hash: c.hash,
                extract: c.summary.clone(),
                section: c.section.clone(),
            })
            .collect(),
        chapter_summary: s.merged,
        novel_hash: None,
        novel_summary: None,
        edited: s.edited_by_user,
        deep: s.deep,
        edited_deep: s.edited_deep,
    }
}

fn state(ctx: &Context) -> Shared {
    let id = egui::Id::new(STATE_KEY);
    if let Some(s) = ctx.data(|d| d.get_temp::<Shared>(id)) {
        return s;
    }
    let s: Shared = Arc::new(Mutex::new(AiState::new()));
    ctx.data_mut(|d| d.insert_temp(id, s.clone()));
    s
}

fn lock(m: &Shared) -> MutexGuard<'_, AiState> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

// ───────────────────────── ganchos públicos ─────────────────────────

/// Descarta el estado que pertenece al proyecto anterior al abrir otro archivo:
/// chat, propuestas, deshacer y resumen. Si no, el panel sigue mostrando el
/// resumen del proyecto viejo (y el asistente responde con contexto viejo).
pub(crate) fn reset_project_state(st: &mut AiState) {
    if let Some(s) = st.stream.take() {
        s.cancel.store(true, Ordering::Relaxed);
    }
    st.chunk_job = None;
    st.finalizing = false;
    st.input.clear();
    st.messages.clear();
    st.changes.clear();
    st.last_target = None;
    st.undo_stack.clear();
    st.redo_stack.clear();
    st.applied_note_ids.clear();
    st.steps.clear();
    st.thinking.clear();
    st.error = None;
    st.notice = None;
    st.pending_edit = None;
    st.revise = None;
    st.multi = None;
    st.scope_memory = None;
    st.revise_inputs.clear();
    st.revise_hist.clear();
    st.card_meta.clear();
    st.ground_words.clear();
    st.cut_confirm = None;
    st.diff_open = None;
    st.diff_center = false;
    st.diff_cache = None;
    st.summary = None;
    st.summary_pending = None;
    st.summary_failed = false;
    st.summary_names.clear();
    st.cold_next = false;
    st.predict_next = None;
    st.summary_open = false;
    st.summary_edit.clear();
    st.summary_edit_deep.clear();
    st.summary_edit_doc = None;
    st.summary_edit_src = (String::new(), String::new());
    st.summary_tab_deep = false;
    st.summary_regen_confirm = false;
}

/// Resumen en segundo plano: se llama una vez por frame desde `app`, en cualquier vista
/// (también con el splash, la pantalla de inicio o el modo foco), así arranca apenas se abre un .novel.
pub fn background_tick(ctx: &Context, view: &mut ViewSettings, doc: &mut Document) {
    let shared = state(ctx);
    // Servidor MCP: ajustar el estado y responder a los agentes externos con el
    // proyecto vivo. Va antes de bloquear el estado del asistente.
    let (mcp_enabled, mcp_port, mcp_allow_write, mcp_token) = {
        let mut guard = lock(&shared);
        if guard.settings.mcp_enabled && guard.settings.mcp_token.trim().is_empty() {
            guard.settings.mcp_token = new_mcp_token();
            guard.settings.save();
        }
        (
            guard.settings.mcp_enabled,
            guard.settings.mcp_port,
            guard.settings.mcp_allow_write,
            guard.settings.mcp_token.clone(),
        )
    };
    mcp::ensure(mcp_enabled, mcp_port, &mcp_token);

    let mut guard = lock(&shared);
    mcp::pump(ctx, view, doc, &mut guard, mcp_allow_write);
    background::tick(ctx, &mut guard, view, doc);
}

/// Panel lateral del chat (se llama una vez por frame en la vista de trabajo).
pub fn show_panel(ctx: &Context, view: &mut ViewSettings, doc: &mut Document) {
    panel::show(ctx, view, doc);
}

/// Tirador de ancho del panel del asistente.
///
/// El panel se dibuja antes que el editor, así que su borde izquierdo queda
/// tapado por los widgets del editor y el tirador interno de egui no recibe el
/// arrastre (parpadea y no deja redimensionar). Este tirador se dibuja al final
/// del frame, encima de todo, y ajusta el ancho guardado en la configuración.
pub fn panel_resize_overlay(ctx: &Context, view: &ViewSettings) {
    let shared = state(ctx);
    let mut st = lock(&shared);
    if !st.settings.enabled
        || !st.open
        || view.focus_mode
        || view.view_mode != crate::settings::ViewMode::Workspace
    {
        st.panel_rect = None;
        return;
    }
    let Some(rect) = st.panel_rect else {
        return;
    };
    let screen = ctx.screen_rect();
    let grip = egui::Rect::from_min_max(
        egui::pos2(rect.left() - 3.0, screen.top()),
        egui::pos2(rect.left() + 3.0, screen.bottom()),
    );
    let mut new_width = None;
    let mut finished = false;
    egui::Area::new(egui::Id::new("ai_panel_resize_grip"))
        .order(egui::Order::Foreground)
        .fixed_pos(grip.min)
        .show(ctx, |ui| {
            let resp = ui.allocate_rect(
                egui::Rect::from_min_size(grip.min, grip.size()),
                egui::Sense::drag(),
            );
            if resp.hovered() || resp.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            if resp.dragged() {
                if let Some(pointer) = resp.interact_pointer_pos() {
                    new_width = Some((rect.right() - pointer.x).clamp(260.0, 560.0));
                }
            }
            finished = resp.drag_stopped();
        });
    if let Some(width) = new_width {
        st.settings.panel_width = width;
    }
    if finished {
        st.settings.save();
    }
}

/// Botón de la barra lateral izquierda.
pub fn toolbar_button(ui: &mut egui::Ui, view: &ViewSettings) {
    let shared = state(ui.ctx());
    let mut st = lock(&shared);
    if !st.settings.enabled {
        return;
    }
    ui.add_space(6.0);
    let theme = view.theme;
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(36.0), Sense::click());
    let selected = st.open;
    let hovered = resp.hovered();
    let fill = if selected {
        color(theme.accent)
    } else if hovered {
        color(theme.active)
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 8.0, fill);
    }
    let icon = if selected {
        Color32::WHITE
    } else if hovered {
        color(theme.text)
    } else {
        color(theme.muted)
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        egui_remixicon::icons::SPARKLING_LINE,
        FontId::proportional(18.0),
        icon,
    );
    if hovered {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.on_hover_text("Asistente de escritura (IA)").clicked() {
        st.open = !st.open;
    }
}

/// Entrada del menú Ver.
pub fn menu_entry(ui: &mut egui::Ui) {
    let shared = state(ui.ctx());
    let mut st = lock(&shared);
    if st.settings.enabled {
        ui.checkbox(&mut st.open, "Asistente de escritura (IA)");
    }
}

/// Sección de la ventana de Preferencias: interruptor en ejecución.
pub fn preferences_section(ui: &mut egui::Ui) {
    let shared = state(ui.ctx());
    let mut st = lock(&shared);
    ui.separator();
    ui.label("Asistente de escritura (IA)");
    if ui
        .checkbox(&mut st.settings.enabled, "Activar asistente (Ollama local)")
        .changed()
    {
        if !st.settings.enabled {
            st.open = false;
        }
        st.settings.save();
    }
    if st.settings.enabled
        && ui
            .checkbox(&mut st.settings.bg_summary, "Armar el resumen en segundo plano al abrir un archivo")
            .changed()
    {
        st.settings.save();
    }
}

// ───────────────────────── lógica ─────────────────────────

fn refresh_models(ctx: &Context, st: &mut AiState) {
    st.models_state = ModelsState::Loading;
    st.models_rx = Some(ollama::spawn_models(ctx.clone(), st.settings.host.clone()));
}

fn push_assistant(st: &mut AiState, text: String) {
    if text.trim().is_empty() {
        return;
    }
    st.messages.push(ChatMsg {
        role: Role::Assistant,
        text,
    });
}

fn step(st: &mut AiState, text: impl Into<String>) {
    st.steps.push(text.into());
    if st.steps.len() > 40 {
        st.steps.remove(0);
    }
}

fn push_error(st: &mut AiState, msg: String) {
    st.error = Some(msg.clone());
    push_assistant(st, format!("No pude completar el pedido: {msg}"));
}

fn poll(ctx: &Context, st: &mut AiState, view: &ViewSettings, doc: &Document) {
    let doc_text = doc.text.as_str();
    if st.stream.is_none() && st.chunk_job.is_none() {
        if let Some(pending) = st.summary_pending.take() {
            if st.summary_failed
                || st
                    .summary
                    .as_ref()
                    .is_some_and(|c| !c.chapter_summary.trim().is_empty())
            {
                start_answer(ctx, st, view, doc, pending);
            } else {
                st.summary_pending = Some(pending);
            }
        }
    }

    if let Some(res) = st.models_rx.as_ref().map(|rx| rx.try_recv()) {
        match res {
            Ok(Ok(models)) => {
                st.models_rx = None;
                let valid = models.iter().any(|m| *m == st.settings.model);
                if !valid {
                    st.settings.model = ollama::pick_default(&models).unwrap_or_default();
                    st.settings.save();
                }
                st.models = models;
                st.models_state = ModelsState::Ready;
                st.error = None;
            }
            Ok(Err(e)) => {
                st.models_rx = None;
                st.models_state = ModelsState::Failed(e.clone());
                st.error = Some(e);
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => {
                st.models_rx = None;
                let e = "Se perdió la consulta a Ollama.".to_owned();
                st.models_state = ModelsState::Failed(e.clone());
                st.error = Some(e);
            }
        }
    }

    let mut events = Vec::new();
    let mut disconnected = false;
    let mut timed_out = false;
    if let Some(s) = &st.stream {
        if s.last_activity.elapsed() >= Duration::from_secs(REQUEST_TIMEOUT_SECS) {
            timed_out = true;
        } else {
            ctx.request_repaint_after(Duration::from_millis(200));
            loop {
                match s.rx.try_recv() {
                    Ok(e) => events.push(e),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => {
                        disconnected = true;
                        break;
                    }
                }
            }
        }
    }
    if timed_out {
        finish(
            ctx, st,
            Some(format!(
                "Ollama dejó de enviar datos durante {REQUEST_TIMEOUT_SECS} s. Comprobá que esté abierto y que el modelo esté instalado; la primera carga puede tardar. Reintentá."
            )),
            doc_text,
        );
        return;
    }
    let mut finished_one = false;
    for e in events {
        if st.stream.is_none() {
            break;
        }
        match e {
            ollama::Event::Token(t) => {
                if let Some(s) = &mut st.stream {
                    s.buf.push_str(&t);
                    s.last_activity = Instant::now();
                }
            }
            ollama::Event::Thinking(t) => {
                if let Some(s) = &mut st.stream {
                    s.last_activity = Instant::now();
                }
                st.thinking.push_str(&t);
            }
            ollama::Event::Done => {
                finish(ctx, st, None, doc_text);
                finished_one = true;
            }
            ollama::Event::Error(m) => {
                finish(ctx, st, Some(m), doc_text);
                finished_one = true;
            }
        }
        // `finish` puede arrancar el stream siguiente (otra parte, la unión): lo que
        // queda de este lote pertenece al stream anterior y no se le aplica.
        if finished_one {
            break;
        }
    }
    if disconnected && !finished_one && st.stream.is_some() {
        finish(ctx, st, None, doc_text);
    }
}

fn finish(ctx: &Context, st: &mut AiState, err: Option<String>, doc_text: &str) {
    let Some(s) = st.stream.take() else {
        return;
    };
    s.cancel.store(true, Ordering::Relaxed);

    // Propuestas por tramos: cada respuesta es de un tramo; el resto del flujo no interviene.
    if st.multi.is_some() {
        chunked::on_reply(ctx, st, s.buf, err, doc_text);
        return;
    }

    // Si el contexto grande falló, reintentamos esta misma pasada con 8192.
    if let Some(e) = err.as_ref() {
        let looks_ctx = e.contains("8192")
            || e.to_lowercase().contains("context")
            || e.contains("resource")
            || e.contains("memory")
            || e.contains("CUDA")
            || e.contains("out of memory");
        if s.num_ctx >= prompt::CTX_LARGE && !s.tried_fallback && looks_ctx && s.synthesis.is_none() && s.summary_build.is_none()
        {
            st.notice = Some(
                "El contexto de 16384 no entró en la GPU; reintento con 8192.".to_owned(),
            );
            restart_stream(
                ctx,
                st,
                s.host,
                s.model,
                s.messages,
                prompt::CTX_SMALL,
                s.review,
                s.target,
                s.search_text,
                s.search_offset,
                true,
                s.chunk,
                s.synthesis,
            );
            return;
        }
        // Si estamos armando la respuesta final, no muestres el error todavía:
        // reintentamos con extractos comprimidos o mostramos los resúmenes.
        let defer = st.finalizing && s.buf.trim().is_empty();
        if !defer {
            push_error(st, e.clone());
        }
    }

    let reply = s.buf.trim().to_owned();

    if st.revise.is_some() {
        revise::finish_revision(ctx, st, s, reply, doc_text);
        return;
    }

    if let Some(mut job) = st.chunk_job.take() {
        if matches!(job.kind, JobKind::Pick { .. }) {
            finish_pick_part(ctx, st, job, reply);
            return;
        }
        let deep = matches!(job.kind, JobKind::Deep { .. });
        let summarizing = deep || matches!(job.kind, JobKind::Summary { .. });
        if reply.is_empty() && st.error.is_some() {
            if summarizing {
                // Error real de Ollama: no dejar el pedido ni el estado colgados.
                st.summary_pending = None;
                st.finalizing = false;
                st.notice = None;
            }
            return;
        }
        // Resumen: se aceptan puntos aunque la cita falte o no valide (véase validate_reply).
        if summarizing && !deep {
            dump_summary_part(job.index + 1, &reply);
        }
        let deep_n = match &job.kind {
            JobKind::Deep { numbers, .. } => numbers.get(job.index).copied(),
            _ => None,
        };
        let reply = if let Some(n) = deep_n {
            prompt::normalize_section(n, &reply)
        } else if summarizing {
            let v = summary_store::validate_events(&job.chunks[job.index].1, &reply);
            dump_scene_validation(job.index + 1, &v.kept, &v.dropped);
            v.kept.join("\n")
        } else {
            reply
        };
        let part = job.index + 1;
        let total = job.chunks.len();
        let usable = if deep {
            reply.chars().count() >= 40
        } else if summarizing {
            !reply.trim().is_empty()
        } else {
            prompt::extract_is_usable(&reply)
        };
        if !usable && job.retries < 1 {
            // Parte vacía o sin formato: se reintenta una vez antes de omitirla.
            job.retries += 1;
            step(st, format!("Parte {part}/{total} vino vacía o sin formato; la reintento…"));
            st.chunk_job = Some(job);
            start_chunk_part(ctx, st);
            return;
        }
        job.retries = 0;
        if usable {
            if deep {
                step(st, format!("Escena {part}/{total} escrita."));
            } else {
                let preview = prompt::extract_preview(&reply, 3, 90);
                step(st, prompt::part_step_label(part, total, &preview));
            }
            job.extracts.push(reply);
        } else if deep {
            let n = deep_n.unwrap_or(part);
            step(st, format!("Escena {part}/{total}: la redacción vino vacía; uso los eventos tal cual."));
            job.extracts.push(prompt::fallback_section(n, &job.chunks[job.index].1));
        } else if summarizing {
            step(
                st,
                format!("Fragmento {part}/{total}: ninguna cita validó; uso frases literales del texto."),
            );
            job.extracts
                .push(summary_store::fallback_events(&job.chunks[job.index].1));
        } else {
            step(st, format!("Parte {part}/{total}: sin contenido útil, la omito."));
            job.extracts.push(String::new());
        }
        job.index += 1;
        if job.index < job.chunks.len() {
            st.chunk_job = Some(job);
            start_chunk_part(ctx, st);
            return;
        }
        if job.extracts.iter().all(|e| e.trim().is_empty()) {
            st.finalizing = false;
            if summarizing {
                // Sin resumen: se responde releyendo el capítulo, sin error ni espera infinita.
                st.summary_failed = true;
                st.notice = None;
                step(st, "No pude armar el resumen; sigo sin él.");
                return;
            }
            push_error(
                st,
                "Ollama no devolvió contenido útil en ninguna parte del capítulo. Reintentá o probá otro modelo."
                    .to_owned(),
            );
            return;
        }
        match job.kind {
            JobKind::Summary {
                path,
                answer_after,
                novel_hash,
                novel_summary,
                reused,
            } => {
                let mut all = reused;
                // Los fragmentos de una misma escena (mismo hash) se juntan en un solo apunte.
                let mut grouped: Vec<CachedExtract> = Vec::new();
                for (i, extract) in job.extracts.iter().enumerate() {
                    let (offset, _, hash) = job.chunks[i];
                    match grouped.last_mut() {
                        Some(g) if g.hash == hash => {
                            if !extract.trim().is_empty() {
                                if !g.extract.is_empty() {
                                    g.extract.push('\n');
                                }
                                g.extract.push_str(extract.trim());
                            }
                        }
                        _ => grouped.push(CachedExtract {
                            offset,
                            hash,
                            extract: extract.trim().to_owned(),
                            section: String::new(),
                        }),
                    }
                }
                all.extend(grouped);
                all.sort_by_key(|c| c.offset);
                after_extraction(ctx, st, job.host, job.model, all, path, answer_after, novel_hash, novel_summary);
                return;
            }
            JobKind::Deep {
                path,
                answer_after,
                novel_hash,
                novel_summary,
                mut all,
                ..
            } => {
                for (i, section) in job.extracts.iter().enumerate() {
                    let (offset, _, hash) = job.chunks[i];
                    if let Some(c) = all.iter_mut().find(|c| c.offset == offset && c.hash == hash) {
                        c.section = section.clone();
                    }
                }
                st.notice = Some("Armando resumen…".to_owned());
                step(st, "Armando resumen corto…");
                let extracts: Vec<String> = all.iter().map(|c| c.extract.clone()).collect();
                start_summary_synth(
                    ctx,
                    st,
                    job.host,
                    job.model,
                    extracts,
                    all,
                    path,
                    answer_after,
                    novel_hash,
                    novel_summary,
                    false,
                );
                return;
            }
            JobKind::Answer | JobKind::Pick { .. } => {}
        }
        // Pasada final: comprimimos extractos para que entren en el contexto.
        let n = job.chunks.len();
        st.notice = Some(format!("Leí el capítulo completo en {n} partes. Armando la respuesta…"));
        step(st, "Uniendo respuesta…");
        let hashes: Vec<(usize, u64)> = job.chunks.iter().map(|(o, _, h)| (*o, *h)).collect();
        start_synthesis(
            ctx,
            st,
            job.host,
            job.model,
            job.user_text,
            job.extracts,
            job.review,
            job.scope,
            job.target,
            job.search_text,
            job.search_offset,
            job.num_ctx,
            false,
        );
        if let Some(s) = st.stream.as_mut() {
            if let Some(syn) = s.synthesis.as_mut() {
                syn.hashes = hashes;
            }
        }
        return;
    }

    if reply.is_empty() && s.summary_build.is_none() {
        let cancelled = err.as_deref() == Some("Pedido cancelado.");
        let stalled = err.as_deref().is_some_and(|e| e.contains("dejó de enviar"));
        if st.finalizing && !cancelled {
            if let Some(syn) = s.synthesis.as_ref() {
                if !s.tried_fallback && !stalled {
                    // Mismo contexto (no recargar el modelo), apuntes más cortos.
                    st.notice = Some(
                        "La respuesta unificada vino vacía; reintento con un resumen más corto."
                            .to_owned(),
                    );
                    step(st, "La respuesta unificada vino vacía; reintento con apuntes más cortos…");
                    start_synthesis(
                        ctx,
                        st,
                        s.host,
                        s.model,
                        syn.user.clone(),
                        syn.extracts.clone(),
                        s.review,
                        syn.scope,
                        s.target,
                        s.search_text,
                        s.search_offset,
                        s.num_ctx,
                        true,
                    );
                    return;
                }
                let text = prompt::format_extracts_as_answer(&syn.extracts);
                if !text.is_empty() {
                    step(st, "No se pudo unir la respuesta; muestro los puntos de cada parte.");
                    push_assistant(st, text);
                    st.notice = Some(
                        "Leí el capítulo en partes, pero Ollama no armó una respuesta unificada."
                            .to_owned(),
                    );
                    st.error = None;
                    st.finalizing = false;
                    return;
                }
            }
        }
        if st.error.is_none() {
            push_error(
                st,
                "Ollama no devolvió texto. Reintentá o probá otro modelo.".to_owned(),
            );
        }
        st.finalizing = false;
        return;
    }

    if let Some(build) = s.summary_build.clone() {
        if err.as_deref() == Some("Pedido cancelado.") {
            st.finalizing = false;
            st.summary_pending = None;
            st.notice = None;
            return;
        }
        if reply.is_empty() && !s.tried_fallback {
            // Unión vacía: una vez más con apuntes más cortos (mismo contexto, sin recargar).
            st.error = None;
            st.notice = Some("Armando resumen… (apuntes más cortos)".to_owned());
            step(st, "La unión vino vacía; reintento con apuntes más cortos…");
            let extracts: Vec<String> = build.chunks.iter().map(|c| c.extract.clone()).collect();
            start_summary_synth(
                ctx,
                st,
                s.host,
                s.model,
                extracts,
                build.chunks,
                build.path,
                build.answer_after,
                build.novel_hash,
                build.novel_summary,
                true,
            );
            return;
        }
        st.finalizing = false;
        st.error = None;
        let summary = if reply.is_empty() {
            // Sin unión: los eventos clave encadenados son el resumen corto (sin error).
            step(st, "No pude escribir el resumen corto; uso los eventos clave.");
            let extracts: Vec<String> = build.chunks.iter().map(|c| c.extract.clone()).collect();
            prompt::fallback_short(&extracts)
        } else {
            prompt::normalize_short(&reply)
        };
        let prev = st.summary.as_ref().filter(|c| c.path == build.path);
        let prev_short = prev
            .filter(|c| c.edited && !c.chapter_summary.trim().is_empty())
            .map(|c| c.chapter_summary.clone());
        let prev_deep = prev
            .filter(|c| c.edited_deep && !c.deep.trim().is_empty())
            .map(|c| c.deep.clone());
        let deep_new = build
            .chunks
            .iter()
            .map(|c| c.section.trim())
            .filter(|t| !t.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        let (summary, edited) = match prev_short {
            Some(t) => {
                step(st, "El texto cambió; conservo tu resumen editado (usá «Regenerar» en Resumen para rehacerlo).");
                (t, true)
            }
            None => (summary, false),
        };
        let (deep, edited_deep) = match prev_deep {
            Some(t) => (t, true),
            None => (deep_new, false),
        };
        persist_summary(&st.settings.model, &build.path, &build.chunks, &summary, &deep, edited, edited_deep);
        st.summary = Some(SummaryCache {
            path: build.path,
            chunks: build.chunks,
            chapter_summary: summary,
            novel_hash: Some(build.novel_hash),
            novel_summary: Some(build.novel_summary),
            edited,
            deep,
            edited_deep,
        });
        st.summary_failed = false;
        step(st, "Resumen del capítulo listo.");
        st.notice = if build.answer_after {
            Some("Resumen del capítulo listo.".to_owned())
        } else {
            None
        };
        if build.answer_after {
            if let Some(pending) = st.summary_pending.take() {
                // start_answer necesita ViewSettings + Document; se retoma en poll
                // al siguiente frame vía notice. Guardamos de nuevo y lo dispara send_pending.
                st.summary_pending = Some(pending);
                st.notice = Some("Resumen listo. Armando la respuesta…".to_owned());
            }
        }
        return;
    }

    let was_final = st.finalizing;
    st.finalizing = false;
    if was_final {
        if let Some(msg) = st.notice.as_mut() {
            if msg.contains("Armando la respuesta") {
                if let Some(n) = msg.split_whitespace().find(|w| w.chars().all(|c| c.is_ascii_digit())) {
                    *msg = format!("Leí el capítulo completo en {n} partes.");
                }
            }
        }
    }

    if s.review {
        if let Some(fb) = prompt::parse_review(&reply) {
            push_assistant(st, review_comment(&fb, &reply));
            st.changes.extend(
                drafts_from_review(fb, &s.search_text, s.search_offset)
                    .into_iter()
                    .map(|draft| {
                        // Sin cita ni ancla (valoración general): es un comentario, no una nota aplicable.
                        if draft.quote.is_empty() && draft.range.is_none() {
                            ChangeKind::Comment { draft }
                        } else {
                            ChangeKind::Note { draft }
                        }
                    }),
            );
        } else {
            push_assistant(st, reply);
            st.notice = Some(
                "La revisión no trajo notas estructuradas. Pedile de nuevo que deje notas."
                    .to_owned(),
            );
        }
        return;
    }
    // Pedido de mejora sobre un alcance largo: varias propuestas con anclas distintas (tarjetas 1/N).
    let blocks = prompt::parse_blocks(&reply);
    let scope_chars = if s.target.from_selection {
        s.target.end.saturating_sub(s.target.start)
    } else {
        doc_text.chars().count()
    };
    let retried = st.pending_edit.as_ref().is_some_and(|p| p.retried);
    if revise::needs_spread_retry(&last_user_text(st), scope_chars, blocks.len(), retried) {
        if let Some(pe) = st.pending_edit.as_mut() {
            pe.retried = true;
            pe.first_reply = reply.clone();
        } else {
            st.pending_edit = Some(PendingEdit {
                retried: true,
                first_reply: reply.clone(),
            });
        }
        step(st, "El alcance es largo y solo trajo un cambio; le pido varios, en distintas partes…");
        let mut msgs = s.messages.clone();
        msgs.push(("assistant", reply));
        msgs.push(("user", revise::RETRY_SPREAD_MESSAGE.to_owned()));
        restart_stream(
            ctx,
            st,
            s.host,
            s.model,
            msgs,
            s.num_ctx,
            false,
            s.target,
            s.search_text,
            s.search_offset,
            s.tried_fallback,
            None,
            None,
        );
        return;
    }
    if blocks.len() >= 2 && revise::commit_multi(st, doc_text, &s.target, blocks) {
        return;
    }
    let parsed = prompt::parse_reply(&reply);
    match parsed.proposal.filter(|t| !t.trim().is_empty()) {
        Some(text) => {
            let retried = st.pending_edit.as_ref().is_some_and(|p| p.retried);
            let retry = commit_text_proposal(
                st,
                doc_text,
                s.target.clone(),
                parsed.original_quote.as_deref(),
                text,
                parsed.comment,
                retried,
            );
            if retry != Retry::No {
                if let Some(pe) = st.pending_edit.as_mut() {
                    pe.retried = true;
                    pe.first_reply = reply.clone();
                } else {
                    st.pending_edit = Some(PendingEdit {
                        retried: true,
                        first_reply: reply.clone(),
                    });
                }
                let (label, ask): (String, String) = match retry {
                    Retry::Strict => (
                        "La propuesta borraba demasiado texto; la pido de nuevo con cambios puntuales…".to_owned(),
                        prompt::RETRY_STRICT_MESSAGE.to_owned(),
                    ),
                    Retry::Grounded => {
                        let words: Vec<String> = st.ground_words.split(", ").map(str::to_owned).collect();
                        (
                            format!("La propuesta introducía «{}», que no está en el texto; la pido de nuevo…", st.ground_words),
                            revise::grounding_message(&words),
                        )
                    }
                    _ => (
                        "El recorte no está bien anclado; pido el pasaje exacto…".to_owned(),
                        prompt::RETRY_ANCHOR_MESSAGE.to_owned(),
                    ),
                };
                step(st, label);
                let mut msgs = s.messages.clone();
                msgs.push(("assistant", reply));
                msgs.push(("user", ask));
                restart_stream(
                    ctx,
                    st,
                    s.host,
                    s.model,
                    msgs,
                    s.num_ctx,
                    false,
                    s.target,
                    s.search_text,
                    s.search_offset,
                    s.tried_fallback,
                    None,
                    None,
                );
                return;
            }
        }
        None => {
            if st.error.is_some() {
                return;
            }
            // Pidió un cambio y no llegó el bloque: se reintenta una sola vez pidiendo solo el bloque.
            let retry = match st.pending_edit.as_mut() {
                Some(pe) if !pe.retried && s.chunk.is_none() && s.synthesis.is_none() => {
                    pe.retried = true;
                    pe.first_reply = reply.clone();
                    true
                }
                _ => false,
            };
            if retry {
                step(st, "El modelo no marcó el bloque del cambio; se lo pido de nuevo…");
                let mut msgs = s.messages.clone();
                msgs.push(("assistant", reply));
                msgs.push(("user", prompt::RETRY_BLOCK_MESSAGE.to_owned()));
                restart_stream(
                    ctx,
                    st,
                    s.host,
                    s.model,
                    msgs,
                    s.num_ctx,
                    false,
                    s.target,
                    s.search_text,
                    s.search_offset,
                    s.tried_fallback,
                    None,
                    None,
                );
                return;
            }
            let had_edit = st.pending_edit.is_some();
            let shown = match st.pending_edit.take() {
                Some(pe) if pe.retried && !pe.first_reply.is_empty() => pe.first_reply,
                _ => reply,
            };
            if had_edit {
                // Pidió un cambio y no hubo bloque: solo la explicación, nunca prosa reescrita.
                let long = shown.chars().count() > 600;
                let clean = if long {
                    String::new()
                } else {
                    prompt::explanation_only(&shown, &[doc_text])
                };
                push_assistant(st, if clean.is_empty() { NO_CHANGE_NOTE.to_owned() } else { clean });
            } else {
                push_assistant(st, shown);
            }
        }
    }
}

fn start_synthesis(
    ctx: &Context,
    st: &mut AiState,
    host: String,
    model: String,
    user: String,
    extracts: Vec<String>,
    review: bool,
    scope: Scope,
    target: Target,
    search_text: String,
    search_offset: usize,
    num_ctx: u32,
    tried_fallback: bool,
) {
    let budget = if tried_fallback {
        3_500
    } else {
        prompt::extracts_char_budget(num_ctx).min(12_000)
    };
    let compressed = prompt::compress_extracts(&extracts, budget);
    let prompt_txt = prompt::final_from_extracts_prompt(&user, &compressed, review, scope);
    let messages = vec![("system", prompt_txt), ("user", user.clone())];
    st.finalizing = true;
    restart_stream(
        ctx,
        st,
        host,
        model,
        messages,
        num_ctx,
        review,
        target,
        search_text,
        search_offset,
        tried_fallback,
        None,
        Some(Synthesis {
            extracts,
            user,
            scope,
            hashes: Vec::new(),
            path: None,
        }),
    );
}

fn restart_stream(
    ctx: &Context,
    st: &mut AiState,
    host: String,
    model: String,
    messages: Vec<(&'static str, String)>,
    num_ctx: u32,
    review: bool,
    target: Target,
    search_text: String,
    search_offset: usize,
    tried_fallback: bool,
    chunk: Option<usize>,
    synthesis: Option<Synthesis>,
) {
    let cancel = Arc::new(AtomicBool::new(false));
    let cold = std::mem::take(&mut st.cold_next);
    let predict = std::mem::take(&mut st.predict_next);
    // Leer una parte: salida corta y poco creativa. Responder: más larga.
    let opts = ollama::Opts {
        num_ctx,
        num_predict: predict.unwrap_or(if chunk.is_some() { 600 } else { 1200 }),
        temperature: if cold {
            0.0
        } else if chunk.is_some() {
            0.2
        } else {
            0.7
        },
    };
    let rx = ollama::spawn_chat(
        ctx.clone(),
        host.clone(),
        model.clone(),
        messages.clone(),
        cancel.clone(),
        opts,
    );
    st.stream = Some(Streaming {
        rx,
        cancel,
        buf: String::new(),
        target,
        review,
        started: Instant::now(),
        last_activity: Instant::now(),
        search_text,
        search_offset,
        num_ctx,
        tried_fallback,
        host,
        model,
        messages,
        chunk,
        synthesis,
        summary_build: None,
    });
    ctx.request_repaint();
}

fn dump_summary_part(part: usize, raw: &str) {
    let dir = std::path::Path::new(r"D:\VsCode\proyects\Babylon\_tmp_ai");
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(dir.join(format!("last_summary_part_{part}.txt")), raw);
    let _ = std::fs::write(dir.join(format!("scene_{part}_raw.txt")), raw);
}

/// Debug: lo que se le manda al modelo en cada fragmento (largo, primeros y últimos 200 caracteres).
fn dump_scene_input(part: usize, offset: usize, chunk: &str) {
    let dir = std::path::Path::new(r"D:\VsCode\proyects\Babylon\_tmp_ai");
    let _ = std::fs::create_dir_all(dir);
    let n = chunk.chars().count();
    let head: String = chunk.chars().take(200).collect();
    let tail: String = chunk.chars().skip(n.saturating_sub(200)).collect();
    let _ = std::fs::write(
        dir.join(format!("scene_{part}_input.txt")),
        format!("offset: {offset}\nlargo: {n} caracteres\n--- primeros 200 ---\n{head}\n--- últimos 200 ---\n{tail}\n"),
    );
}

/// Debug: eventos validados y descartados (cita falsa, nombre o cifra inventados) de un fragmento.
fn dump_scene_validation(part: usize, kept: &[String], dropped: &[String]) {
    let dir = std::path::Path::new(r"D:\VsCode\proyects\Babylon\_tmp_ai");
    let _ = std::fs::create_dir_all(dir);
    let _ = std::fs::write(
        dir.join(format!("scene_{part}_discarded.txt")),
        format!(
            "validados: {}\ndescartados: {}\n--- descartados ---\n{}\n--- validados ---\n{}\n",
            kept.len(),
            dropped.len(),
            dropped.join("\n"),
            kept.join("\n")
        ),
    );
}

/// Debug: cuántas escenas se detectaron y qué parte del capítulo cubren.
fn dump_scene_report(text: &str, scenes: &[(usize, String)], coverage: f32) {
    let dir = std::path::Path::new(r"D:\VsCode\proyects\Babylon\_tmp_ai");
    let _ = std::fs::create_dir_all(dir);
    let mut out = format!(
        "capítulo: {} caracteres, {} saltos de página ===\nescenas: {}\ncobertura: {:.1}%\n",
        text.chars().count(),
        text.lines().filter(|l| l.trim() == "===").count(),
        scenes.len(),
        coverage * 100.0
    );
    for (i, (o, s)) in scenes.iter().enumerate() {
        out.push_str(&format!("escena {}: offset {o}, {} caracteres\n", i + 1, s.chars().count()));
    }
    let _ = std::fs::write(dir.join("scenes_report.txt"), out);
}

fn start_chunk_part(ctx: &Context, st: &mut AiState) {
    let Some(job) = st.chunk_job.as_ref() else {
        return;
    };
    let i = job.index;
    let total = job.chunks.len();
    let (offset, chunk, _) = job.chunks[i].clone();
    let review = job.review;
    let host = job.host.clone();
    let model = job.model.clone();
    let num_ctx = job.num_ctx;
    let target = job.target.clone();
    let search_text = job.search_text.clone();
    let search_offset = job.search_offset;
    let retrying = job.retries > 0;
    let deep_info = match &job.kind {
        JobKind::Deep { numbers, total, .. } => numbers.get(i).map(|n| (*n, *total)),
        _ => None,
    };
    let is_pick = matches!(job.kind, JobKind::Pick { .. });
    let deep_names = match &job.kind {
        JobKind::Deep { all, .. } => {
            if st.summary_names.is_empty() {
                let ex: Vec<String> = all.iter().map(|c| c.extract.clone()).collect();
                prompt::chapter_names(&ex)
            } else {
                st.summary_names.clone()
            }
        }
        _ => String::new(),
    };
    let summarizing = deep_info.is_some() || matches!(job.kind, JobKind::Summary { .. });
    if is_pick {
        st.notice = Some("Armando resumen…".to_owned());
        if !retrying {
            step(st, format!("Eligiendo hechos clave… escena {}/{}", i + 1, total));
        }
    } else if summarizing {
        st.notice = Some("Armando resumen…".to_owned());
        if !retrying {
            if deep_info.is_some() {
                step(st, format!("Resumen profundo… escena {}/{}", i + 1, total));
            } else {
                step(st, format!("Armando resumen… fragmento {}/{}", i + 1, total));
            }
        }
    } else {
        st.notice = Some(format!("Leyendo parte {}/{}…", i + 1, total));
        if !retrying {
            step(st, format!("Leyendo parte {}/{}…", i + 1, total));
        }
    }
    if summarizing && deep_info.is_none() {
        dump_scene_input(i + 1, offset, &chunk);
    }
    let (sys, usr) = if is_pick {
        prompt::key_pick_messages(&chunk)
    } else if let Some((n, tot)) = deep_info {
        prompt::deep_section_messages_ctx(n, tot, &chunk, &deep_names)
    } else if summarizing {
        prompt::summary_chunk_messages(i + 1, total, offset, &chunk)
    } else {
        prompt::chunk_extract_messages(i + 1, total, offset, &chunk, review)
    };
    let messages = vec![("system", sys), ("user", usr)];
    st.cold_next = is_pick || (summarizing && deep_info.is_none());
    if is_pick {
        st.predict_next = Some(200);
    } else if summarizing && deep_info.is_none() {
        // La lista de eventos no se corta antes del final del fragmento.
        st.predict_next = Some(800);
    }
    restart_stream(
        ctx, st, host, model, messages, num_ctx, review, target, search_text,
        search_offset, false, Some(i), None,
    );
}

fn review_comment(fb: &prompt::ReviewFeedback, raw: &str) -> String {
    let parsed = prompt::parse_reply(raw);
    let mut text = parsed.comment;
    if text.trim().is_empty() {
        text = if fb.summary.is_empty() {
            "Revisión lista. ¿Agrego estas notas al documento?".to_owned()
        } else {
            fb.summary.clone()
        };
    }
    if let Some(s) = fb.score {
        if !text.contains("/10") {
            text = format!("{text}\n\nValoración general: {s}/10");
        }
    }
    text
}

fn drafts_from_review(
    fb: prompt::ReviewFeedback,
    haystack: &str,
    offset: usize,
) -> Vec<NoteDraft> {
    let mut out = Vec::new();
    let summary = fb.summary.clone();
    if !fb.summary.is_empty() {
        let note = match fb.score {
            Some(s) if !fb.summary.contains("/10") => {
                format!("Valoración: {s}/10. {}", fb.summary)
            }
            _ => fb.summary,
        };
        out.push(NoteDraft {
            quote: String::new(),
            note,
            score: fb.score,
            range: None,
        });
    }
    for n in fb.notes {
        if n.quote.trim().is_empty() && n.note.trim() == summary.trim() {
            continue; // el resumen ya salió como comentario general
        }
        let range = crate::ui::notes::locate_quote(haystack, &n.quote)
            .or_else(|| prompt::locate_quote(haystack, &n.quote))
            .map(|(a, b)| (a + offset, b + offset));
        let note = match n.score {
            Some(s) => format!("{} ({s}/10)", n.note),
            None => n.note,
        };
        out.push(NoteDraft {
            quote: n.quote,
            note,
            score: n.score,
            range,
        });
    }
    out
}

fn stop(ctx: &Context, st: &mut AiState, doc_text: &str) {
    if st.stream.is_some() {
        st.chunk_job = None;
        st.finalizing = false;
        finish(ctx, st, Some("Pedido cancelado.".to_owned()), doc_text);
    }
}

fn propose_last_reply(ctx: &Context, st: &mut AiState, view: &ViewSettings, doc: &Document) {
    let Some(mut target) = st.last_target.clone() else {
        st.error = Some("No hay un documento de referencia para armar la propuesta.".into());
        return;
    };
    let Some(msg) = st.messages.iter().rev().find(|m| m.role == Role::Assistant) else {
        return;
    };
    let text = msg.text.trim().to_owned();
    if text.is_empty() {
        return;
    }
    let pane = view.focused_pane;
    let sel = editor::selection(ctx, &doc.text, pane);
    target.pane = pane;
    target.tab = view.pane_tabs.get(pane).copied().flatten();
    if sel.0 < sel.1 {
        target.from_selection = true;
        target.start = sel.0;
        target.end = sel.1;
        target.original = prompt::char_slice(&doc.text, sel.0, sel.1);
    }
    let parsed = prompt::parse_reply(&text);
    let replacement = parsed.proposal.unwrap_or(text);
    let _ = commit_text_proposal(
        st,
        &doc.text,
        target,
        parsed.original_quote.as_deref(),
        replacement,
        parsed.comment,
        true,
    );
}

fn window_bounds(len: usize, center: usize, max: usize) -> (usize, usize) {
    if len <= max {
        return (0, len);
    }
    let start = center.saturating_sub(max / 2).min(len - max);
    (start, start + max)
}

fn persist_summary(
    model: &str,
    path: &PathBuf,
    chunks: &[CachedExtract],
    merged: &str,
    deep: &str,
    edited: bool,
    edited_deep: bool,
) {
    let old = summary_store::load(path);
    let s = summary_store::StoredSummary {
        version: 2,
        model: old
            .as_ref()
            .map(|o| o.model.clone())
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| model.to_owned()),
        created_unix: summary_store::now_unix(),
        edited_by_user: edited,
        chunks: chunks
            .iter()
            .map(|c| {
                let prev = old
                    .as_ref()
                    .and_then(|o| o.chunks.iter().find(|x| x.hash == c.hash));
                summary_store::StoredChunk {
                    offset: c.offset,
                    hash: c.hash,
                    summary: c.extract.clone(),
                    section: c.section.clone(),
                    pipeline_version: prev.map(|p| p.pipeline_version).unwrap_or(0),
                    model: prev.map(|p| p.model.clone()).unwrap_or_default(),
                }
            })
            .collect(),
        merged: merged.to_owned(),
        deep: deep.to_owned(),
        edited_deep,
        complete: old.as_ref().map_or(true, |o| o.complete),
        pipeline_version: old.as_ref().map(|o| o.pipeline_version).unwrap_or(0),
    };
    if let Err(e) = summary_store::save(path, &s) {
        eprintln!("No se pudo guardar el resumen: {e}");
    }
}

/// Guarda los textos editados por el autor (corto y profundo); no toca el documento.
fn save_user_summary(st: &mut AiState) {
    let short = st.summary_edit.trim().to_owned();
    let deep = st.summary_edit_deep.trim().to_owned();
    let model = st.settings.model.clone();
    let Some(c) = st.summary.as_mut() else {
        return;
    };
    if short.is_empty() && deep.is_empty() {
        return;
    }
    if !short.is_empty() && short != c.chapter_summary.trim() {
        c.chapter_summary = short;
        c.edited = true;
    }
    if !deep.is_empty() && deep != c.deep.trim() {
        c.deep = deep;
        c.edited_deep = true;
    }
    persist_summary(&model, &c.path, &c.chunks, &c.chapter_summary, &c.deep, c.edited, c.edited_deep);
    st.notice = Some("Resumen guardado; el asistente usa tu versión.".to_owned());
}

/// Descarta el resumen (y el archivo) y lo vuelve a armar. La confirmación se pide en el panel.
fn regenerate_summary(ctx: &Context, st: &mut AiState, view: &ViewSettings, doc: &Document) {
    if st.stream.is_some() || st.chunk_job.is_some() {
        return;
    }
    if let Some(p) = doc.path.as_ref() {
        summary_store::remove(p);
    }
    st.summary = None;
    st.summary_failed = false;
    st.summary_regen_confirm = false;
    if st.settings.bg_summary {
        // Lo rehace el worker de fondo, escena por escena.
        background::kick(st);
        return;
    }
    prepare_summary_if_needed(ctx, st, view, doc, false);
}

fn cache_current(cache: &SummaryCache, path: &PathBuf, chapter_text: &str) -> bool {
    if cache.path != *path || cache.chapter_summary.trim().is_empty() || cache.deep.trim().is_empty() {
        return false;
    }
    let fps = prompt::fingerprints(chapter_text, prompt::SCENE_CHARS);
    cache.chunks.len() == fps.len()
        && cache
            .chunks
            .iter()
            .zip(&fps)
            .all(|(c, f)| c.hash == f.hash)
}

fn novel_overview(view: &ViewSettings, active_text: &str, tab: Option<OpenTab>) -> (u64, String) {
    let active_idx = tab
        .filter(|t| t.section == WorkbenchSection::Story)
        .map(|t| t.index);
    let mut blob = String::new();
    let mut out = String::new();
    for (i, c) in view.chapters.iter().enumerate() {
        let text = if Some(i) == active_idx {
            active_text
        } else {
            &c.text
        };
        blob.push_str(text);
        blob.push('\n');
        let preview: String = text.chars().take(280).collect();
        out.push_str(&format!("## {}\n{preview}\n\n", c.title));
    }
    (prompt::hash_text(&blob), out)
}

fn last_user_text(st: &AiState) -> String {
    st.messages
        .iter()
        .rev()
        .find(|m| m.role == Role::User)
        .map(|m| m.text.clone())
        .unwrap_or_default()
}

/// Empieza o actualiza el resumen cacheado. Si `answer_after` es true, al terminar
/// se responde el pedido ya enviado (sin releer el capítulo entero).
pub(crate) fn prepare_summary_if_needed(
    ctx: &Context,
    st: &mut AiState,
    view: &ViewSettings,
    doc: &Document,
    answer_after: bool,
) -> bool {
    if st.stream.is_some() || st.chunk_job.is_some() {
        return false;
    }
    let Some(path) = doc.path.clone() else {
        return false;
    };
    if st.settings.model.is_empty() {
        return false;
    }
    if st.summary.as_ref().map_or(true, |c| c.path != path) {
        st.summary = summary_store::load(&path).map(|s| SummaryCache {
            path: path.clone(),
            chunks: s
                .chunks
                .iter()
                .map(|c| CachedExtract {
                    offset: c.offset,
                    hash: c.hash,
                    extract: c.summary.clone(),
                    section: c.section.clone(),
                })
                .collect(),
            chapter_summary: s.merged,
            novel_hash: None,
            novel_summary: None,
            edited: s.edited_by_user,
            deep: s.deep,
            edited_deep: s.edited_deep,
        });
        if st.summary.is_some() {
            step(st, "Resumen cargado del disco.");
        }
    }
    if st
        .summary
        .as_ref()
        .is_some_and(|c| cache_current(c, &path, &doc.text))
    {
        return false;
    }

    let fps = prompt::fingerprints(&doc.text, prompt::SCENE_CHARS);
    let split = prompt::split_scenes(&doc.text, prompt::SCENE_CHARS);
    let coverage = prompt::scene_coverage(&doc.text, &split);
    dump_scene_report(&doc.text, &split, coverage);
    st.summary_names = prompt::names_from_text(&doc.text);
    if coverage < 0.95 {
        st.notice = None;
        push_error(
            st,
            format!(
                "No armo el resumen: las escenas cubren solo el {:.0}% del capítulo y quedaría incompleto. Reintentá o avisame.",
                coverage * 100.0
            ),
        );
        return false;
    }
    let scene_count = split.len();
    let mut to_read: Vec<(usize, String, u64)> = Vec::new();
    let mut reused: Vec<CachedExtract> = Vec::new();
    let prev = st.summary.as_ref().filter(|c| c.path == path);
    for ((offset, text), fp) in split.into_iter().zip(fps.iter()) {
        if let Some(old) = prev.and_then(|c| c.chunks.iter().find(|o| o.hash == fp.hash)) {
            reused.push(old.clone());
        } else {
            // Cada escena se lee en fragmentos chicos: así el modelo cubre toda la escena.
            for (po, ps) in prompt::split_balanced(&text, prompt::SUB_CHARS) {
                to_read.push((offset + po, ps, fp.hash));
            }
        }
    }
    if to_read.is_empty()
        && reused
            .iter()
            .all(|c| !c.section.trim().is_empty() || c.extract.trim().is_empty())
    {
        if let Some(cache) = st.summary.as_mut() {
            cache.chunks = reused;
            return false;
        }
    }

    let (novel_hash, novel_summary) = novel_overview(view, &doc.text, view.pane_tabs.get(view.focused_pane).copied().flatten());
    if let Some(cache) = st.summary.as_mut() {
        cache.novel_hash = Some(novel_hash);
        cache.novel_summary = Some(novel_summary.clone());
    }

    let host = st.settings.host.clone();
    let model = st.settings.model.clone();
    let pane = view.focused_pane;
    let tab = view.pane_tabs.get(pane).copied().flatten();
    let dummy = Target {
        tab,
        pane,
        start: 0,
        end: 0,
        original: String::new(),
        from_selection: false,
    };
    if to_read.is_empty() {
        // Apuntes al día pero faltan secciones profundas: se redactan sin releer el texto.
        after_extraction(ctx, st, host, model, reused, path, answer_after, novel_hash, novel_summary);
        return true;
    }
    step(
        st,
        format!(
            "Armando resumen… {scene_count} escenas, {} fragmentos por leer, cobertura {:.0}%.",
            to_read.len(),
            coverage * 100.0
        ),
    );
    st.notice = Some("Armando resumen…".to_owned());
    st.chunk_job = Some(ChunkJob {
        chunks: to_read,
        index: 0,
        retries: 0,
        extracts: Vec::new(),
        review: false,
        num_ctx: prompt::CTX_LARGE,
        user_text: String::new(),
        target: dummy,
        search_text: String::new(),
        search_offset: 0,
        scope: Scope::Chapter,
        host,
        model,
        kind: JobKind::Summary {
            path,
            answer_after,
            novel_hash,
            novel_summary,
            reused,
        },
    });
    start_chunk_part(ctx, st);
    true
}

/// Aplica la respuesta de la pasada clave (o el fallback) y sigue con la siguiente escena.
fn finish_pick_part(ctx: &Context, st: &mut AiState, mut job: ChunkJob, reply: String) {
    let apply = |extract: &str, raw: &str| -> String {
        let n = prompt::event_count(extract);
        let idxs = prompt::parse_key_indices(raw, n);
        prompt::apply_key_picks(extract, &idxs)
    };
    let failed = reply.trim().is_empty() && st.error.is_some();
    if failed {
        // Si Ollama falla, no abortamos el resumen: se usa el fallback en las que quedan.
        for i in job.index..job.chunks.len() {
            job.extracts.push(apply(&job.chunks[i].1, ""));
        }
        st.error = None;
    } else {
        job.extracts.push(apply(&job.chunks[job.index].1, &reply));
        job.index += 1;
        if job.index < job.chunks.len() {
            st.chunk_job = Some(job);
            start_chunk_part(ctx, st);
            return;
        }
    }
    let JobKind::Pick {
        path,
        answer_after,
        novel_hash,
        novel_summary,
        mut all,
    } = job.kind
    else {
        return;
    };
    for (i, picked) in job.extracts.iter().enumerate() {
        if i >= job.chunks.len() {
            break;
        }
        let (offset, _, hash) = job.chunks[i];
        if let Some(c) = all.iter_mut().find(|c| c.offset == offset && c.hash == hash) {
            c.extract = picked.clone();
        }
    }
    step(st, "Hechos clave listos.");
    after_extraction(
        ctx, st, job.host, job.model, all, path, answer_after, novel_hash, novel_summary,
    );
}

/// Tras leer las escenas: redacta las secciones profundas que faltan y luego el resumen corto.
fn after_extraction(
    ctx: &Context,
    st: &mut AiState,
    host: String,
    model: String,
    all: Vec<CachedExtract>,
    path: PathBuf,
    answer_after: bool,
    novel_hash: u64,
    novel_summary: String,
) {
    let need: Vec<(usize, String, u64)> = all
        .iter()
        .filter(|c| !c.extract.trim().is_empty() && !prompt::has_key_picks(&c.extract))
        .map(|c| (c.offset, c.extract.clone(), c.hash))
        .collect();
    if !need.is_empty() {
        let dummy = Target {
            tab: None,
            pane: 0,
            start: 0,
            end: 0,
            original: String::new(),
            from_selection: false,
        };
        st.notice = Some("Armando resumen…".to_owned());
        step(st, format!("Eligiendo hechos clave… 1/{}", need.len()));
        st.chunk_job = Some(ChunkJob {
            chunks: need,
            index: 0,
            retries: 0,
            extracts: Vec::new(),
            review: false,
            num_ctx: prompt::CTX_LARGE,
            user_text: String::new(),
            target: dummy,
            search_text: String::new(),
            search_offset: 0,
            scope: Scope::Chapter,
            host,
            model,
            kind: JobKind::Pick {
                path,
                answer_after,
                novel_hash,
                novel_summary,
                all,
            },
        });
        start_chunk_part(ctx, st);
        return;
    }
    let total = all.len();
    let mut chunks: Vec<(usize, String, u64)> = Vec::new();
    let mut numbers: Vec<usize> = Vec::new();
    for (i, c) in all.iter().enumerate() {
        if c.section.trim().is_empty() && !c.extract.trim().is_empty() {
            chunks.push((c.offset, c.extract.clone(), c.hash));
            numbers.push(i + 1);
        }
    }
    if chunks.is_empty() {
        st.notice = Some("Armando resumen…".to_owned());
        step(st, "Armando resumen corto…");
        let extracts: Vec<String> = all.iter().map(|c| c.extract.clone()).collect();
        start_summary_synth(
            ctx, st, host, model, extracts, all, path, answer_after, novel_hash, novel_summary, false,
        );
        return;
    }
    let dummy = Target {
        tab: None,
        pane: 0,
        start: 0,
        end: 0,
        original: String::new(),
        from_selection: false,
    };
    st.notice = Some("Armando resumen…".to_owned());
    st.chunk_job = Some(ChunkJob {
        chunks,
        index: 0,
        retries: 0,
        extracts: Vec::new(),
        review: false,
        num_ctx: prompt::CTX_LARGE,
        user_text: String::new(),
        target: dummy,
        search_text: String::new(),
        search_offset: 0,
        scope: Scope::Chapter,
        host,
        model,
        kind: JobKind::Deep {
            path,
            answer_after,
            novel_hash,
            novel_summary,
            all,
            numbers,
            total,
        },
    });
    start_chunk_part(ctx, st);
}

/// Contexto del chat: resumen CORTO siempre + sección PROFUNDA de la escena que contiene `pos`.
fn chat_summary(short: &str, deep: &str, offsets: &[usize], pos: usize) -> String {
    let mut out = short.trim().to_owned();
    let secs = prompt::deep_sections(deep);
    if secs.is_empty() {
        return out;
    }
    let idx = offsets.iter().rposition(|o| *o <= pos).unwrap_or(0);
    if secs.len() == offsets.len() {
        out.push_str("\n\nDetalle de la escena relevante:\n");
        out.push_str(&secs[idx.min(secs.len() - 1)]);
    } else {
        out.push_str("\n\nDetalle por escenas:\n");
        out.push_str(&prompt::truncate_chars(deep, 6_000));
    }
    out
}

fn start_summary_synth(
    ctx: &Context,
    st: &mut AiState,
    host: String,
    model: String,
    extracts: Vec<String>,
    chunks: Vec<CachedExtract>,
    path: PathBuf,
    answer_after: bool,
    novel_hash: u64,
    novel_summary: String,
    short: bool,
) {
    // El corto se arma desde el profundo ya escrito (causa y consecuencia, todas las escenas).
    let sections: Vec<String> = chunks.iter().map(|c| c.section.clone()).filter(|x| !x.trim().is_empty()).collect();
    let prompt_txt = if sections.is_empty() {
        prompt::short_summary_prompt(&extracts, short)
    } else {
        quality::short_from_deep_prompt(&sections, short)
    };
    let messages = vec![
        ("system", prompt_txt),
        ("user", "Escribí el resumen corto.".to_owned()),
    ];
    st.finalizing = true;
    st.cold_next = true;
    let dummy = Target {
        tab: None,
        pane: 0,
        start: 0,
        end: 0,
        original: String::new(),
        from_selection: false,
    };
    restart_stream(
        ctx,
        st,
        host,
        model,
        messages,
        prompt::CTX_LARGE,
        false,
        dummy,
        String::new(),
        0,
        short,
        None,
        None,
    );
    if let Some(s) = st.stream.as_mut() {
        s.summary_build = Some(SummaryBuild {
            path,
            chunks,
            answer_after,
            novel_hash,
            novel_summary,
        });
    }
}

fn start_answer(ctx: &Context, st: &mut AiState, view: &ViewSettings, doc: &Document, p: PendingAnswer) {
    // Selección grande + pedido de mejora: tramo por tramo, con el texto original sacado por código.
    if !p.review
        && p.has_sel
        && p.target.from_selection
        && revise::wants_multi(&p.user_text, p.source_chars)
        && chunked::start(ctx, st, &doc.text, &p)
    {
        return;
    }
    let cache = st
        .summary
        .as_ref()
        .filter(|c| doc.path.as_ref() == Some(&c.path) && !c.chapter_summary.is_empty());
    let full_reread = !p.has_sel && prompt::wants_full_reread(&p.user_text);
    let use_cache = cache.is_some() && !full_reread;

    if use_cache {
        let sc = cache
            .map(|c| {
                (
                    c.chapter_summary.clone(),
                    c.deep.clone(),
                    c.chunks.iter().map(|x| x.offset).collect::<Vec<usize>>(),
                )
            })
            .unwrap_or_default();
        let novel_summary = cache.and_then(|c| c.novel_summary.clone());
        let cache = ();
        let _ = cache;
        let budget = prompt::context_char_budget(p.num_ctx).min(8_000);
        let mut pos = p.cursor;
        let (passage, label) = if p.has_sel {
            pos = p.source_offset;
            (p.source_text.clone(), "FRAGMENTO SELECCIONADO")
        } else if let Some((ps, pass)) = prompt::relevant_passage(&doc.text, &p.user_text, budget) {
            pos = ps;
            (pass, "PASAJE RELEVANTE")
        } else {
            let (w, _) = prompt::window(&doc.text, p.cursor, budget);
            (w, "FRAGMENTO ALREDEDOR DEL CURSOR")
        };
        let chapter_summary = chat_summary(&sc.0, &sc.1, &sc.2, pos);
        let mut context = prompt::context_from_summary(&chapter_summary, label, &passage);
        if let Some(ns) = novel_summary.as_ref().filter(|s| !s.trim().is_empty()) {
            if p.scope == Scope::Novel {
                context = format!("(Resumen breve de la novela.)\n{ns}\n\n{context}");
            }
        }
        for (_, extra) in prompt::passages_missing_from_summary(&doc.text, &chapter_summary, &p.user_text, 2_500)
        {
            let head: String = extra.chars().take(40).collect();
            if head.is_empty() || !context.contains(&head) {
                context.push_str("\n--- PASAJE ADICIONAL ---\n");
                context.push_str(&extra);
                context.push('\n');
            }
        }
        let read_msg = if p.has_sel {
            format!(
                "Uso el resumen del capítulo y la selección ({} caracteres).",
                p.source_chars
            )
        } else {
            "Uso el resumen del capítulo y el pasaje pedido (sin releer el texto entero).".to_owned()
        };
        st.notice = Some(read_msg.clone());
        step(st, read_msg);
        if !p.review && prompt::wants_edit(&p.user_text) {
            st.pending_edit = Some(PendingEdit {
                retried: false,
                first_reply: String::new(),
            });
        }
        let system = if p.review {
            prompt::review_system_prompt(p.scope, &context, false)
        } else {
            revise::with_hint(
                prompt::system_prompt(p.scope, &context, false, !p.has_sel && p.target.start == p.target.end),
                &p.user_text,
                p.source_chars,
            )
        };
        let mut msgs: Vec<(&'static str, String)> = vec![("system", system)];
        let skip = st.messages.len().saturating_sub(HISTORY_MESSAGES + 1);
        for m in st.messages.iter().skip(skip) {
            if st.messages.last().map(|l| l.text.as_str()) == Some(m.text.as_str()) && m.role == Role::User
            {
                continue;
            }
            let role = if m.role == Role::User { "user" } else { "assistant" };
            msgs.push((role, m.text.clone()));
        }
        msgs.push(("user", p.user_text));
        restart_stream(
            ctx,
            st,
            p.host,
            p.model,
            msgs,
            p.num_ctx,
            p.review,
            p.target,
            p.search_text,
            p.search_offset,
            false,
            None,
            None,
        );
        return;
    }

    // Relectura completa (pedido explícito o sin resumen usable).
    let (num_ctx, need_chunks) = prompt::plan_read(p.source_chars);
    if need_chunks && p.scope != Scope::Novel {
        let chunks = prompt::split_chunks(&p.source_text, prompt::CHUNK_CHARS)
            .into_iter()
            .map(|(o, t)| {
                let h = prompt::hash_text(&t);
                (o, t, h)
            })
            .collect::<Vec<_>>();
        st.chunk_job = Some(ChunkJob {
            chunks,
            index: 0,
            retries: 0,
            extracts: Vec::new(),
            review: p.review,
            num_ctx,
            user_text: p.user_text,
            target: p.target,
            search_text: p.source_text,
            search_offset: p.source_offset,
            scope: p.scope,
            host: p.host,
            model: p.model,
            kind: JobKind::Answer,
        });
        let n = st.chunk_job.as_ref().map_or(0, |j| j.chunks.len());
        step(st, format!("El capítulo es largo: lo leo en {n} partes."));
        start_chunk_part(ctx, st);
        return;
    }

    let budget = prompt::context_char_budget(num_ctx);
    let (context, truncated) = match p.scope {
        Scope::Selection => prompt::window(&p.source_text, 0, budget),
        Scope::Chapter => prompt::window(&doc.text, p.cursor, budget),
        Scope::Novel => {
            let active_idx = p
                .target
                .tab
                .filter(|t| t.section == WorkbenchSection::Story)
                .map(|t| t.index);
            let pieces: Vec<(String, String)> = view
                .chapters
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let text = if Some(i) == active_idx {
                        doc.text.clone()
                    } else {
                        c.text.clone()
                    };
                    (c.title.clone(), text)
                })
                .collect();
            prompt::novel_context(&pieces, active_idx.map(|i| (i, p.cursor)))
        }
    };
    let read_msg = if p.has_sel {
        format!("Leí solo la selección ({} caracteres).", p.source_chars)
    } else if truncated {
        format!(
            "Leí un fragmento de {budget} caracteres (el capítulo tiene {}).",
            p.source_chars
        )
    } else {
        "Leí el capítulo completo.".to_owned()
    };
    st.notice = Some(read_msg.clone());
    step(st, read_msg);
    if !p.review && prompt::wants_edit(&p.user_text) {
        st.pending_edit = Some(PendingEdit {
            retried: false,
            first_reply: String::new(),
        });
    }
    let system = if p.review {
        prompt::review_system_prompt(p.scope, &context, truncated)
    } else {
        revise::with_hint(
            prompt::system_prompt(p.scope, &context, truncated, p.target.start == p.target.end),
            &p.user_text,
            p.source_chars,
        )
    };
    let mut msgs: Vec<(&'static str, String)> = vec![("system", system)];
    let skip = st.messages.len().saturating_sub(HISTORY_MESSAGES + 1);
    for m in st.messages.iter().skip(skip) {
        if st.messages.last().map(|l| l.text.as_str()) == Some(m.text.as_str()) && m.role == Role::User
        {
            continue;
        }
        let role = if m.role == Role::User { "user" } else { "assistant" };
        msgs.push((role, m.text.clone()));
    }
    msgs.push(("user", p.user_text));
    restart_stream(
        ctx,
        st,
        p.host,
        p.model,
        msgs,
        num_ctx,
        p.review,
        p.target,
        p.search_text,
        p.search_offset,
        false,
        None,
        None,
    );
}

/// Qué hay que pedirle de nuevo al modelo (una sola vez).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Retry {
    No,
    /// Falta un ancla exacta.
    Anchor,
    /// La propuesta borraba demasiado texto: se pide de nuevo con cambios puntuales.
    Strict,
    /// La propuesta introducía objetos o armas que no están en el texto.
    Grounded,
}

const DISCARDED_NOTE: &str = "La propuesta borraba demasiado texto y se descartó.";
const NO_CHANGE_NOTE: &str =
    "No pude armar un cambio aplicable. Seleccioná el pasaje o pedime un cambio más puntual.";

fn cut_key(target: &Target, replacement: &str) -> (usize, usize, usize) {
    (target.start, target.end, replacement.chars().count())
}

/// Un recorte grande permitido (el autor pidió recortar) necesita una segunda pulsación de Aplicar.
/// Devuelve el aviso la primera vez; la segunda, con la misma propuesta, deja pasar.
fn needs_cut_confirmation(st: &mut AiState, target: &Target, replacement: &str) -> Option<String> {
    let warning = prompt::massive_shrink(&target.original, replacement)?;
    let key = cut_key(target, replacement);
    if st.cut_confirm == Some(key) {
        st.cut_confirm = None;
        return None;
    }
    st.cut_confirm = Some(key);
    Some(format!("{warning}. Pulsá Aplicar otra vez para confirmar."))
}

/// Propuesta que borra de más sin que el autor lo pidiera: un reintento estricto y, si repite,
/// se descarta sin tarjeta ni diff.
fn discard_unsafe(st: &mut AiState, retried: bool) -> Retry {
    if !retried {
        return Retry::Strict;
    }
    st.pending_edit = None;
    push_assistant(st, DISCARDED_NOTE.to_owned());
    st.notice = Some(DISCARDED_NOTE.to_owned());
    Retry::No
}

fn commit_text_proposal(
    st: &mut AiState,
    doc_text: &str,
    mut target: Target,
    quote: Option<&str>,
    replacement: String,
    comment: String,
    retried: bool,
) -> Retry {
    let selection = if target.from_selection {
        Some((target.start, target.end))
    } else {
        None
    };
    let allow_cut = prompt::wants_large_cut(&last_user_text(st));
    // El comentario es solo explicación: nunca prosa del documento ni del texto propuesto.
    let comment = prompt::explanation_only(&comment, &[doc_text, &replacement]);
    match prompt::bind_text_proposal(doc_text, selection, quote, &replacement, allow_cut) {
        prompt::BindOutcome::Apply {
            start,
            end,
            original,
        } => {
            target.start = start;
            target.end = end;
            // Anti-duplicación: si NUEVO repite el texto que ya sigue (o precede) al rango, se recorta.
            let replacement = prompt::trim_overlap(doc_text, start, end, &replacement);
            let (start, end, original, replacement) = {
                let (pre, suf, o, r) = diffview::tighten_edit(&original, &replacement);
                if o.trim().is_empty() && r.trim().is_empty() {
                    (start, end, original, replacement)
                } else {
                    let ns = start + pre;
                    let ne = end.saturating_sub(suf);
                    if ne < ns {
                        (start, end, original, replacement)
                    } else {
                        (ns, ne, o, r)
                    }
                }
            };
            target.start = start;
            target.end = end;
            let shrink = prompt::massive_shrink(&original, &replacement);
            if shrink.is_some() && !allow_cut {
                return discard_unsafe(st, retried);
            }
            // Anclaje: no se aceptan armas ni objetos que no estén en el texto (salvo que el autor los pida).
            let invented = revise::invented_objects(
                &revise::grounding_source(doc_text, start, end),
                &replacement,
                &[&revise::recent_user_text(st)],
            );
            if !invented.is_empty() {
                return revise::discard_invented(st, invented, retried);
            }
            target.original = original;
            st.pending_edit = None;
            let comment = if comment.is_empty() {
                "¿Aplico este cambio? Revisalo en la vista doble y elegí Aplicar o Descartar."
                    .to_owned()
            } else {
                comment
            };
            push_assistant(st, comment);
            if let Some(w) = shrink {
                // El autor pidió recortar: se puede aplicar, pero con aviso y confirmación.
                st.notice = Some(format!("{w}. Aplicar te va a pedir confirmación."));
            }
            st.changes.push(ChangeKind::Text {
                target,
                replacement,
                blocked: None,
            });
            st.diff_open = Some(st.changes.len() - 1);
            st.diff_center = true;
            Retry::No
        }
        prompt::BindOutcome::NoAnchor { reason } => {
            if !retried {
                return Retry::Anchor;
            }
            st.pending_edit = None;
            let mut msg = if comment.is_empty() {
                reason.clone()
            } else {
                format!("{comment}\n\n{reason}")
            };
            msg.push_str("\n\nNo se puede aplicar solo; seleccioná el pasaje exacto o pedime un cambio más puntual.");
            push_assistant(st, msg);
            st.notice = Some(reason);
            Retry::No
        }
        prompt::BindOutcome::Unsafe { .. } => discard_unsafe(st, retried),
    }
}


fn send(ctx: &Context, st: &mut AiState, view: &ViewSettings, doc: &Document, force_review: bool) {
    if st.stream.is_some() {
        return;
    }
    st.summary_failed = false;
    st.error = None;
    st.notice = None;
    st.chunk_job = None;
    st.finalizing = false;
    st.pending_edit = None;
    st.cut_confirm = None;
    st.multi = None;
    let mut user_text = st.input.trim().to_owned();
    if force_review && user_text.is_empty() {
        user_text = "Revisá el texto y dejá notas, por favor.".to_owned();
    }
    if user_text.is_empty() || st.stream.is_some() {
        return;
    }
    if doc.path.is_none() {
        st.error = Some(NEED_FILE.to_owned());
        return;
    }
    if st.settings.model.is_empty() {
        st.error = Some("Elegí un modelo de Ollama.".to_owned());
        return;
    }
    let pane = view.focused_pane;
    let len = doc.text.chars().count();
    let mut sel = editor::selection(ctx, &doc.text, pane);
    // «no mejoramos la escena», «más cambios»: sin selección nueva se retoma la anterior (el mismo
    // texto, no solo el resumen del capítulo).
    let mut reused_scope = false;
    if let Some(r) = revise::scope_for_followup(st.scope_memory.as_ref(), &doc.text, sel, &user_text) {
        sel = r;
        reused_scope = true;
    }
    let has_sel = sel.0 < sel.1;
    let mut scope = st.settings.scope;
    let mut insert = st.settings.insert_at_cursor;
    if has_sel {
        scope = Scope::Selection;
        insert = false;
    }
    let review = force_review || prompt::wants_review(&user_text);
    if scope == Scope::Selection && !has_sel {
        st.error = Some("Seleccioná texto en el editor o cambiá el alcance.".to_owned());
        return;
    }
    let tab = view.pane_tabs.get(pane).copied().flatten();

    let source_text = match scope {
        Scope::Selection => prompt::char_slice(&doc.text, sel.0, sel.1),
        Scope::Chapter | Scope::Novel => doc.text.clone(),
    };
    let source_offset = if scope == Scope::Selection { sel.0 } else { 0 };
    let source_chars = source_text.chars().count();
    let (num_ctx, need_chunks) = prompt::plan_read(source_chars);
    let budget = prompt::context_char_budget(num_ctx);

    let (context, truncated) = match scope {
        Scope::Selection => prompt::window(&source_text, 0, budget),
        Scope::Chapter => prompt::window(&doc.text, sel.1, budget),
        Scope::Novel => {
            let active_idx = tab
                .filter(|t| t.section == WorkbenchSection::Story)
                .map(|t| t.index);
            let pieces: Vec<(String, String)> = view
                .chapters
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let text = if Some(i) == active_idx {
                        doc.text.clone()
                    } else {
                        c.text.clone()
                    };
                    (c.title.clone(), text)
                })
                .collect();
            prompt::novel_context(&pieces, active_idx.map(|i| (i, sel.1)))
        }
    };

    let search = match scope {
        Scope::Selection => sel,
        _ => window_bounds(len, sel.1, budget),
    };
    let (start, end) = if has_sel {
        sel
    } else if review {
        search
    } else {
        prompt::target_range(scope, insert, truncated && !need_chunks, sel, len)
    };
    let target = Target {
        tab,
        pane,
        start,
        end,
        original: prompt::char_slice(&doc.text, start, end),
        from_selection: has_sel,
    };

    let read_msg = if has_sel && reused_scope {
        format!("Sigo con la misma selección de antes ({source_chars} caracteres).")
    } else if has_sel {
        format!("Leí solo la selección ({source_chars} caracteres).")
    } else if need_chunks {
        let n = prompt::split_chunks(&source_text, prompt::CHUNK_CHARS).len();
        format!("Leí el capítulo completo en {n} partes.")
    } else if truncated {
        format!(
            "Leí un fragmento de {budget} caracteres (el capítulo tiene {source_chars}). Voy a leerlo por partes."
        )
    } else {
        "Leí el capítulo completo.".to_owned()
    };
    st.notice = Some(read_msg.clone());

    st.messages.push(ChatMsg {
        role: Role::User,
        text: user_text.clone(),
    });
    st.input.clear();
    st.changes.clear();
    st.diff_open = None;
    st.steps.clear();
    st.thinking.clear();
    st.last_target = Some(target.clone());
    if has_sel {
        st.scope_memory = Some(target.clone());
    }

    let host = st.settings.host.clone();
    let model = st.settings.model.clone();
    let _ = (context, truncated, need_chunks, read_msg);
    // El resumen de fondo cede Ollama al chat: cancela su pedido y descarga su modelo.
    background::chat_started();

    let pending = PendingAnswer {
        user_text,
        scope,
        review,
        has_sel,
        target,
        source_text,
        source_offset,
        source_chars,
        num_ctx,
        host,
        model,
        search_text: prompt::char_slice(&doc.text, search.0, search.1),
        search_offset: search.0,
        cursor: sel.1,
    };

    let cache_ok = doc
        .path
        .as_ref()
        .is_some_and(|p| st.summary.as_ref().is_some_and(|c| cache_current(c, p, &doc.text)));
    // Con el resumen en segundo plano el chat no arma nada: usa las escenas ya listas y el texto.
    if !cache_ok && !st.settings.bg_summary {
        st.summary_pending = Some(pending);
        if prepare_summary_if_needed(ctx, st, view, doc, true) {
            return;
        }
        let pending = st.summary_pending.take().expect("pending answer");
        start_answer(ctx, st, view, doc, pending);
        return;
    }
    start_answer(ctx, st, view, doc, pending);
}

fn estimate_pos(text: &str, char_index: usize) -> (usize, f32, f32) {
    let prefix = prompt::char_slice(text, 0, char_index);
    let page = prefix.lines().filter(|l| l.trim() == PAGE_BREAK).count();
    let after = prefix
        .rsplit('\n')
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .skip_while(|l| l.trim() != PAGE_BREAK)
        .skip(1)
        .fold(String::new(), |mut a, l| {
            if !a.is_empty() {
                a.push('\n');
            }
            a.push_str(l);
            a
        });
    let after = if after.is_empty() { prefix } else { after };
    let y = (after.chars().count() as f32 / 1800.0).fract().clamp(0.12, 0.88);
    if y.is_nan() {
        (page, 0.52, 0.3)
    } else {
        (page, 0.52, y)
    }
}

fn snapshot_before_apply(doc: &Document) -> Option<String> {
    let path = doc.path.as_ref()?;
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let name = format!("{}.ai-bak-{secs}", path.file_name()?.to_string_lossy());
    let bak = path.with_file_name(&name);
    if bak.exists() {
        // Varias propuestas en el mismo segundo: se conserva el primer snapshot (el previo a todo).
        return Some(bak.display().to_string());
    }
    if let Err(e) = std::fs::copy(path, &bak) {
        eprintln!("No se pudo copiar el snapshot: {e}");
    }
    let buffer = path.with_file_name(format!("{name}.buffer.txt"));
    if let Err(e) = std::fs::write(&buffer, &doc.text) {
        eprintln!("No se pudo guardar el buffer del snapshot: {e}");
    }
    Some(bak.display().to_string())
}

/// Única vía que muta el texto del documento. Solo se llama desde un clic en Aplicar.
fn apply_proposal(
    ctx: &Context,
    st: &mut AiState,
    view: &mut ViewSettings,
    doc: &mut Document,
    index: usize,
) {
    if index >= st.changes.len() {
        return;
    }
    let _ = snapshot_before_apply(doc);
    let change = st.changes[index].clone();
    let tab = view.pane_tabs.get(view.focused_pane).copied().flatten();
    match &change {
        ChangeKind::Text {
            target,
            replacement,
            blocked,
        } => {
            if let Some(w) = blocked {
                st.error = Some(w.clone());
                return;
            }
            // Recorte grande permitido: la primera pulsación solo avisa; la segunda aplica.
            if let Some(w) = needs_cut_confirmation(st, target, replacement) {
                st.error = None;
                st.notice = Some(w);
                return;
            }
            match apply_text(ctx, view, doc, target, replacement) {
            Ok(applied) => {
                st.changes.remove(index);
                st.undo_stack.push(applied);
                st.redo_stack.clear();
                st.error = None;
                st.notice = Some(
                    "Cambio aplicado en memoria. Ctrl+Z o Deshacer lo deshacen; el archivo no se guardó.".into(),
                );
            }
            Err(e) => st.error = Some(e),
        }
        }
        ChangeKind::Note { draft } | ChangeKind::Comment { draft } => match apply_note(view, doc, tab, draft) {
            Ok((note, created)) => {
                st.changes.remove(index);
                if created {
                    st.applied_note_ids.push(note.id);
                    st.undo_stack.push(Applied::Notes { notes: vec![note] });
                    st.redo_stack.clear();
                }
                st.error = None;
                st.notice = Some(
                    "Nota agregada (no se tocó el texto). Si fue general, queda arriba en el panel de notas; podés editarla o borrarla.".into(),
                );
            }
            Err(e) => st.error = Some(e),
        },
    }
}

fn apply_all_clicked(
    ctx: &Context,
    st: &mut AiState,
    view: &mut ViewSettings,
    doc: &mut Document,
) {
    let _ = snapshot_before_apply(doc);
    // Los comentarios (valoración general) no se aplican: se saltean.
    while let Some(i) = st
        .changes
        .iter()
        .position(|c| c.is_applyable())
    {
        let before = st.changes.len();
        apply_proposal(ctx, st, view, doc, i);
        if st.changes.len() == before {
            break;
        }
    }
}

fn apply_clicked(
    ctx: &Context,
    st: &mut AiState,
    view: &mut ViewSettings,
    doc: &mut Document,
    index: usize,
) {
    apply_proposal(ctx, st, view, doc, index);
}

fn apply_text(
    ctx: &Context,
    view: &ViewSettings,
    doc: &mut Document,
    target: &Target,
    replacement: &str,
) -> Result<Applied, String> {
    let tab_now = view.pane_tabs.get(view.focused_pane).copied().flatten();
    if doc.path.is_none() || view.focused_pane != target.pane || tab_now != target.tab {
        return Err("El documento activo cambió desde la propuesta. No se aplicó nada.".into());
    }
    let sel = editor::selection(ctx, &doc.text, target.pane);
    let (start, end, original) = prompt::resolve_text_target(
        &doc.text,
        target.start,
        target.end,
        &target.original,
        sel,
        sel.1,
    );
    let a = editor::byte_at(&doc.text, start);
    let b = editor::byte_at(&doc.text, end);
    editor::push_editor_undo_point(ctx, &doc.text, target.pane);
    doc.text.replace_range(a..b, replacement);
    doc.dirty = true;
    let new_end = start + replacement.chars().count();
    editor::set_selection(ctx, start, new_end, target.pane);
    Ok(Applied::Text {
        pane: target.pane,
        start,
        old: original,
        new: replacement.to_owned(),
        tab: target.tab,
    })
}

fn apply_note(
    view: &mut ViewSettings,
    doc: &mut Document,
    tab: Option<OpenTab>,
    draft: &NoteDraft,
) -> Result<(crate::settings::StickyNote, bool), String> {
    if view.active_section.is_none() || view.active_index.is_none() {
        if let Some(t) = tab {
            view.active_section = Some(t.section);
            view.active_index = Some(t.index);
        } else {
            return Err("No hay un capítulo o entrada activa para anclar las notas.".into());
        }
    }
    let (page, x, y, quote, start, end) = if let Some((a, b)) = draft.range {
        let quote = if draft.quote.is_empty() {
            prompt::char_slice(&doc.text, a, b)
        } else {
            draft.quote.clone()
        };
        let (page, x, y) = estimate_pos(&doc.text, a);
        (page, x, y, quote, a, b)
    } else if let Some((a, b)) = crate::ui::notes::locate_quote(&doc.text, &draft.quote)
        .or_else(|| prompt::locate_quote(&doc.text, &draft.quote))
    {
        let (page, x, y) = estimate_pos(&doc.text, a);
        (page, x, y, draft.quote.clone(), a, b)
    } else {
        // Sin cita ubicable (o valoración general): nota general del archivo.
        let text = if draft.quote.trim().is_empty() {
            draft.note.clone()
        } else {
            format!("\u{ab}{}\u{bb} {}", draft.quote.trim(), draft.note)
        };
        let (note, created) = notes::add_general_note(view, &text)
            .ok_or_else(|| "No se pudo crear la nota general.".to_owned())?;
        view.show_notes = true;
        view.show_notes_on_page = true;
        doc.dirty = true;
        return Ok((note, created));
    };
    if start < end {
        notes::add_comment(view, page, x, y, quote, start, end);
    } else {
        notes::add_note(view);
    }
    let note = view
        .sticky_notes
        .last()
        .cloned()
        .ok_or_else(|| "No se pudo crear la nota.".to_owned())?;
    if let Some(n) = view.sticky_notes.last_mut() {
        n.text = draft.note.clone();
    }
    let mut note = note;
    note.text = draft.note.clone();
    view.show_notes = true;
    view.show_notes_on_page = true;
    // Las notas no tocan el búfer de texto. Solo se marca el proyecto como modificado.
    doc.dirty = true;
    Ok((note, true))
}

fn undo_last(ctx: &Context, st: &mut AiState, view: &mut ViewSettings, doc: &mut Document) {
    let Some(applied) = st.undo_stack.pop() else {
        return;
    };
    match &applied {
        Applied::Text {
            pane,
            start,
            old,
            new,
            tab,
        } => {
            let tab_now = view.pane_tabs.get(*pane).copied().flatten();
            if tab_now != *tab {
                st.undo_stack.push(applied);
                st.error = Some("No se pudo deshacer: cambió la pestaña.".into());
                return;
            }
            let end = *start + new.chars().count();
            let current = prompt::char_slice(&doc.text, *start, end.min(doc.text.chars().count()));
            let (s, e, _) = if current == *new {
                (*start, end, new.clone())
            } else {
                prompt::resolve_text_target(&doc.text, *start, end, new, (0, 0), *start)
            };
            let a = editor::byte_at(&doc.text, s);
            let b = editor::byte_at(&doc.text, e);
            editor::push_editor_undo_point(ctx, &doc.text, *pane);
            doc.text.replace_range(a..b, old);
            doc.dirty = true;
            editor::set_selection(ctx, s, s + old.chars().count(), *pane);
        }
        Applied::Notes { notes } => {
            let ids: Vec<u64> = notes.iter().map(|n| n.id).collect();
            view.sticky_notes.retain(|n| !ids.contains(&n.id));
            st.applied_note_ids.retain(|id| !ids.contains(id));
            doc.dirty = true;
        }
    }
    st.redo_stack.push(applied);
    st.notice = Some("Cambio deshecho.".into());
}

fn redo_last(ctx: &Context, st: &mut AiState, view: &mut ViewSettings, doc: &mut Document) {
    let Some(applied) = st.redo_stack.pop() else {
        return;
    };
    match &applied {
        Applied::Text {
            pane,
            start,
            old,
            new,
            tab,
        } => {
            let tab_now = view.pane_tabs.get(*pane).copied().flatten();
            if tab_now != *tab {
                st.redo_stack.push(applied);
                st.error = Some("No se pudo rehacer: cambió la pestaña.".into());
                return;
            }
            let end = *start + old.chars().count();
            let (s, e, _) = if prompt::char_slice(&doc.text, *start, end.min(doc.text.chars().count())) == *old
            {
                (*start, end, old.clone())
            } else {
                prompt::resolve_text_target(&doc.text, *start, end, old, (0, 0), *start)
            };
            let a = editor::byte_at(&doc.text, s);
            let b = editor::byte_at(&doc.text, e);
            editor::push_editor_undo_point(ctx, &doc.text, *pane);
            doc.text.replace_range(a..b, new);
            doc.dirty = true;
            editor::set_selection(ctx, s, s + new.chars().count(), *pane);
        }
        Applied::Notes { notes } => {
            for n in notes {
                if !view.sticky_notes.iter().any(|x| x.id == n.id) {
                    view.sticky_notes.push(n.clone());
                    st.applied_note_ids.push(n.id);
                }
            }
            view.show_notes = true;
            view.show_notes_on_page = true;
            doc.dirty = true;
        }
    }
    st.undo_stack.push(applied);
    st.notice = Some("Cambio rehecho.".into());
}

/// Notas aplicadas que todavía existen en el documento.
/// Se filtra cada frame: si se borra una nota (panel, editor o Deshacer),
/// su chip desaparece; si Rehacer la restaura, el chip vuelve. Los números
/// visibles se renumeran 1..n.
pub(crate) struct AppliedNoteChip {
    pub id: u64,
    pub label: String,
}

pub(crate) fn live_applied_note_chips(
    applied_ids: &[u64],
    notes: &[crate::settings::StickyNote],
) -> Vec<AppliedNoteChip> {
    let mut out = Vec::new();
    for &id in applied_ids {
        if out.iter().any(|c: &AppliedNoteChip| c.id == id) {
            continue;
        }
        let Some(n) = notes.iter().find(|n| n.id == id) else {
            continue;
        };
        let number = out.len() + 1;
        let q = n.quote.trim();
        let body = if !q.is_empty() {
            let t: String = q.chars().take(24).collect();
            format!("«{t}»")
        } else {
            let t = n.text.trim();
            if t.is_empty() {
                "Nota".to_owned()
            } else {
                t.chars().take(24).collect()
            }
        };
        out.push(AppliedNoteChip {
            id,
            label: format!("#{number} {body}"),
        });
    }
    out
}

#[cfg(test)]
mod apply_tests {
    use super::prompt;

    #[test]
    fn notes_flow_does_not_use_chat_as_replacement() {
        // Una revisión solo produce ChangeKind::Note; el texto del chat no es un reemplazo.
        let raw = "Bien.\n<<<NOTAS\n{\"summary\":\"Solido\",\"score\":8,\"notes\":[{\"quote\":\"el gato\",\"note\":\"Bien hallado\"}]}\n>>>";
        let fb = prompt::parse_review(raw).expect("json");
        assert!(fb.notes.iter().all(|n| n.note != raw));
        let parsed = prompt::parse_reply(raw);
        assert!(parsed.proposal.is_none());
    }

    /// Cuerpo del módulo sin la sección de tests (para inspeccionar el código real).
    fn prod(src: &str) -> &str {
        src.split("#[cfg(test)]").next().unwrap_or(src)
    }

    #[test]
    fn document_only_changes_through_apply_paths() {
        let m = prod(include_str!("mod.rs"));
        // Cada mutación del texto vive en apply_text / undo_last / redo_last.
        for chunk in m.split("\nfn ") {
            if chunk.contains("replace_range(") {
                let name = chunk.split('(').next().unwrap_or("");
                assert!(
                    ["apply_text", "undo_last", "redo_last"].contains(&name),
                    "mutación fuera de la vía de aplicar: fn {name}"
                );
            }
        }
        assert!(!m.contains("doc.text = "));
        // apply_text solo se llama desde apply_proposal, y esta solo desde apply_clicked/apply_all_clicked.
        let calls = m.matches("apply_text(").count();
        assert_eq!(calls, 2, "definición + una llamada en apply_proposal");
        for chunk in m.split("\nfn ") {
            if chunk.contains("apply_text(ctx") {
                assert!(chunk.starts_with("apply_proposal"));
            }
            if chunk.contains("apply_proposal(ctx") {
                let name = chunk.split('(').next().unwrap_or("");
                assert!(["apply_clicked", "apply_all_clicked"].contains(&name), "{name}");
            }
        }
        // La vista doble y el chat nunca escriben el texto; la vista doble ni siquiera recibe `&mut Document`.
        let d = prod(include_str!("diffview.rs"));
        assert!(!d.contains("replace_range") && !d.contains("&mut Document") && !d.contains(".text ="));
        let pn = prod(include_str!("panel.rs"));
        assert!(!pn.contains("replace_range") && !pn.contains("doc.text ="));
        // El panel solo aplica desde botones: apply_clicked / apply_all_clicked.
        assert!(pn.contains("act.apply_one = Some") && pn.contains("act.apply_all = true"));
    }

    #[test]
    fn reply_with_glued_marker_becomes_a_text_proposal_without_touching_the_document() {
        let doc_text = String::from("Antes. El muchacho se adelanta. Después.");
        let snapshot = doc_text.clone();
        let reply = "Claro, aquí tienes una versión mejorada:\n\n<<<TEXTOEl muchacho no espera el tajo.\n>>>\nEste cambio añade tensión.";
        let parsed = prompt::parse_reply(reply);
        let text = parsed.proposal.expect("proposal");
        let target = super::Target {
            tab: None,
            pane: 0,
            start: 7,
            end: 31,
            original: prompt::char_slice(&doc_text, 7, 31),
            from_selection: true,
        };
        let change = super::ChangeKind::Text {
            target: target.clone(),
            replacement: text.clone(),
            blocked: None,
        };
        // Crear la propuesta no modifica el documento; solo apply_text (clic en Aplicar) lo hace.
        assert!(matches!(change, super::ChangeKind::Text { .. }));
        assert_eq!(doc_text, snapshot);
        // Con selección activa, la propuesta reemplaza exactamente esa selección.
        let (s, e, o) = prompt::resolve_text_target(&doc_text, 7, 31, &target.original, (7, 31), 31);
        assert_eq!((s, e), (7, 31));
        assert_eq!(o, "El muchacho se adelanta.");
        let mut applied = doc_text.clone();
        let a = applied.char_indices().nth(s).map_or(applied.len(), |x| x.0);
        let b = applied.char_indices().nth(e).map_or(applied.len(), |x| x.0);
        applied.replace_range(a..b, &text);
        assert_eq!(applied, "Antes. El muchacho no espera el tajo. Después.");
    }

    #[test]
    fn general_review_summary_is_a_comment_not_an_applicable_note() {
        let raw = "Bien.\n<<<NOTAS\n{\"summary\":\"Sólido, 7/10\",\"score\":7,\"notes\":[{\"quote\":\"\",\"note\":\"Sólido, 7/10\"},{\"quote\":\"el gato\",\"note\":\"Bien hallado\"}]}\n>>>";
        let fb = prompt::parse_review(raw).expect("json");
        let drafts = super::drafts_from_review(fb, "el gato gris", 0);
        assert_eq!(drafts.len(), 2, "el resumen no se duplica");
        assert!(drafts[0].quote.is_empty() && drafts[0].range.is_none());
        assert!(drafts[1].range.is_some());
    }

    /// Prueba contra Ollama real (qwen2.5:7b, num_ctx 16384). Se corre a mano:
    /// `cargo test --features ai-assistant live_qwen -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_qwen_proposals_parse() {
        let sel = "El muchacho se adelanta y mete el cuchillo bajo la barbilla del enemigo sin esperar el tajo.";
        let ask = |msgs: Vec<(&str, String)>| -> String {
            let body = serde_json::json!({
                "model": "qwen2.5:7b", "stream": false, "keep_alive": "10m",
                "options": {"num_ctx": 16384, "temperature": 0.7, "num_predict": 600},
                "messages": msgs.iter().map(|(r, c)| serde_json::json!({"role": r, "content": c})).collect::<Vec<_>>(),
            });
            let agent = ureq::AgentBuilder::new()
                .timeout_read(std::time::Duration::from_secs(400))
                .build();
            let resp = agent
                .post("http://localhost:11434/api/chat")
                .set("Content-Type", "application/json")
                .send_string(&body.to_string())
                .expect("ollama");
            let v: serde_json::Value = serde_json::from_reader(resp.into_reader()).expect("json");
            v["message"]["content"].as_str().unwrap_or("").to_owned()
        };
        for q in [
            "podriamaos mejorar la accion de esta escena",
            "reescribí esto con más tensión",
            "corregí la redacción",
            "mejorá el ritmo",
        ] {
            assert!(prompt::wants_edit(q), "{q}");
            let sys = prompt::system_prompt(super::Scope::Selection, sel, false, false);
            let mut msgs = vec![("system", sys), ("user", q.to_owned())];
            let reply = ask(msgs.clone());
            println!("=== {q}\n--- respuesta 1:\n{reply}\n---");
            let mut parsed = prompt::parse_reply(&reply);
            if parsed.proposal.is_none() {
                msgs.push(("assistant", reply));
                msgs.push(("user", prompt::RETRY_BLOCK_MESSAGE.to_owned()));
                let r2 = ask(msgs);
                println!("--- reintento:\n{r2}\n---");
                parsed = prompt::parse_reply(&r2);
            }
            let p = parsed.proposal.expect("sin propuesta");
            println!("PROPUESTA: {p:?}\nCOMENTARIO: {:?}", parsed.comment);
            assert!(!p.contains("<<<") && !p.contains(">>>"));
        }
    }
}

#[cfg(test)]
mod applied_chips_tests {
    use super::live_applied_note_chips;
    use crate::settings::StickyNote;

    fn note(id: u64, quote: &str, text: &str) -> StickyNote {
        StickyNote {
            general: false,
            id,
            text: text.to_owned(),
            quote: quote.to_owned(),
            sel_start: 0,
            sel_end: 0,
            created_at: 0,
            color: 0,
            page: 0,
            section: None,
            index: None,
            x: 0.5,
            y: 0.5,
            note_pos: false,
            note_x: 0.0,
            note_y: 0.0,
            depth: 0.0,
        }
    }

    #[test]
    fn hides_deleted_notes_and_renumbers_visible_chips() {
        let applied = [1u64, 2, 3];
        let after_delete = vec![note(2, "dos", ""), note(3, "tres", "")];
        let chips = live_applied_note_chips(&applied, &after_delete);
        let got: Vec<(u64, &str)> = chips
            .iter()
            .map(|c| (c.id, c.label.as_str()))
            .collect();
        assert_eq!(got, vec![(2, "#1 «dos»"), (3, "#2 «tres»")]);
    }

    #[test]
    fn redo_that_restores_a_note_brings_the_chip_back() {
        let applied = [7u64];
        assert!(live_applied_note_chips(&applied, &[]).is_empty());
        let chips = live_applied_note_chips(&applied, &[note(7, "hola", "")]);
        assert_eq!(chips.len(), 1);
        assert_eq!(chips[0].id, 7);
        assert_eq!(chips[0].label, "#1 «hola»");
    }

    #[test]
    fn skips_duplicate_ids() {
        let chips = live_applied_note_chips(&[4, 4], &[note(4, "x", "")]);
        assert_eq!(chips.len(), 1);
        assert_eq!(chips[0].id, 4);
        assert_eq!(chips[0].label, "#1 «x»");
    }
}

#[cfg(test)]
mod guard_tests {
    use super::*;

    fn doc() -> String {
        (0..30)
            .map(|i| format!("Parrafo {i}: una armada de caballeros santos entra a la aldea numero {i} sin desconfiar de nada en absoluto."))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    fn whole(d: &str) -> Target {
        Target {
            tab: None,
            pane: 0,
            start: 0,
            end: d.chars().count(),
            original: d.to_owned(),
            from_selection: true,
        }
    }

    fn state(user: &str) -> AiState {
        let mut st = AiState::new();
        st.messages.push(ChatMsg {
            role: Role::User,
            text: user.to_owned(),
        });
        st.pending_edit = Some(PendingEdit {
            retried: false,
            first_reply: String::new(),
        });
        st
    }

    fn last_assistant(st: &AiState) -> String {
        st.messages
            .iter()
            .rev()
            .find(|m| m.role == Role::Assistant)
            .map(|m| m.text.clone())
            .unwrap_or_default()
    }

    #[test]
    fn destructive_proposal_retries_once_then_is_discarded() {
        let d = doc();
        let mut st = state("mejorá la escena");
        let nuevo = "El muchacho tampoco se ha movido.".to_owned();
        let r1 = commit_text_proposal(&mut st, &d, whole(&d), None, nuevo.clone(), String::new(), false);
        assert_eq!(r1, Retry::Strict);
        assert!(st.changes.is_empty(), "no hay tarjeta en el primer intento");
        let r2 = commit_text_proposal(&mut st, &d, whole(&d), None, nuevo, String::new(), true);
        assert_eq!(r2, Retry::No);
        assert!(st.changes.is_empty() && st.diff_open.is_none(), "sin tarjeta ni diff");
        assert_eq!(last_assistant(&st), DISCARDED_NOTE);
        assert!(st.pending_edit.is_none());
    }

    #[test]
    fn explicit_cut_is_allowed_but_needs_a_second_click() {
        let d = doc();
        let mut st = state("acortá toda la escena a la mitad");
        let nuevo = "El muchacho tampoco se ha movido.".to_owned();
        let r = commit_text_proposal(&mut st, &d, whole(&d), None, nuevo, String::new(), false);
        assert_eq!(r, Retry::No);
        let ChangeKind::Text { target, replacement, blocked } = st.changes[0].clone() else {
            panic!("debía haber propuesta")
        };
        assert!(blocked.is_none());
        assert!(st.notice.as_deref().unwrap_or("").contains("confirmación"));
        assert!(needs_cut_confirmation(&mut st, &target, &replacement).is_some(), "1.ª pulsación: aviso");
        assert!(needs_cut_confirmation(&mut st, &target, &replacement).is_none(), "2.ª pulsación: aplica");
        assert!(needs_cut_confirmation(&mut st, &target, &replacement).is_some(), "se vuelve a pedir");
    }

    #[test]
    fn small_edit_in_a_big_selection_is_local_and_needs_no_confirmation() {
        let d = doc();
        assert!(d.chars().count() > prompt::LARGE_SELECTION_CHARS);
        let quote = "Parrafo 3: una armada de caballeros santos entra a la aldea numero 3 sin desconfiar de nada en absoluto.";
        let nuevo = "Parrafo 3: una armada de caballeros santos entra a la aldea numero 3 sin desconfiar de nada.".to_owned();
        let comment = format!("Ajusté el ritmo de esa frase.\n{quote}");
        let mut st = state("mejorá esa frase");
        let r = commit_text_proposal(&mut st, &d, whole(&d), Some(quote), nuevo, comment, false);
        assert_eq!(r, Retry::No);
        let ChangeKind::Text { target, replacement, blocked } = st.changes[0].clone() else {
            panic!("debía haber propuesta")
        };
        assert!(blocked.is_none());
        assert!(quote.contains(target.original.trim()), "ancla local, no la selección entera: {}", target.original);
        assert!(target.original.chars().count() < quote.chars().count(), "tramo recortado al cambio minimo");
        assert_eq!(target.end - target.start, target.original.chars().count());
        assert!(target.end - target.start < d.chars().count());
        assert!(needs_cut_confirmation(&mut st, &target, &replacement).is_none());
        // El comentario es solo explicación: la prosa del documento no se muestra.
        let shown = last_assistant(&st);
        assert!(shown.contains("ritmo") && !shown.contains("armada"), "{shown}");
    }

    #[test]
    fn missing_anchor_note_never_dumps_the_proposed_prose() {
        let d = "Antes de todo. El viento de invierno se cuela por el cuello del abrigo de Adam. Después.".to_owned();
        let target = Target {
            tab: None,
            pane: 0,
            start: 0,
            end: 0,
            original: String::new(),
            from_selection: false,
        };
        let nuevo = "Una versión totalmente reescrita de la escena que nunca debe aparecer en el chat.".to_owned();
        let mut st = state("reescribí la escena");
        let r1 = commit_text_proposal(&mut st, &d, target.clone(), None, nuevo.clone(), String::new(), false);
        assert_eq!(r1, Retry::Anchor);
        let r2 = commit_text_proposal(&mut st, &d, target, None, nuevo.clone(), "Va.".to_owned(), true);
        assert_eq!(r2, Retry::No);
        assert!(st.changes.is_empty());
        let shown = last_assistant(&st);
        assert!(!shown.contains("reescrita"), "{shown}");
    }
}
