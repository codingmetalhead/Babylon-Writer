//! Resumen en segundo plano.
//!
//! Un hilo propio (prioridad baja) arma, al abrir el proyecto, el resumen de CADA documento de la
//! historia (del primero al último, en orden) escena por escena con el «modelo de resumen». Solo
//! rehace los documentos cuyo texto, pipeline o modelo no coinciden. Los resúmenes se guardan en la
//! sección oculta del `.novel` (ver `crate::ai_sidecar`): el worker los deja en memoria tras CADA
//! escena y la interfaz marca el proyecto como modificado, así el guardado normal (autoguardado o
//! Ctrl+S) los escribe. Nunca toca el texto de ningún documento. Reglas:
//! - Una sola petición a Ollama a la vez: si el chat envía algo, el worker cancela la suya,
//!   descarga el modelo pesado y reanuda unos segundos después de que el chat termine.
//! - Sin escenas pendientes, el modelo se descarga enseguida (`keep_alive: 0`).
//! - Si la RAM del sistema pasa el límite, cancela, descarga y queda en pausa hasta que el
//!   usuario reanude a mano.
//! - Contexto fijo (8192) para el modelo de resumen: nunca alterna entre peticiones.

use super::{
    ollama, prompt,
    summary_store::{self, StoredChunk, StoredSummary},
    AiState,
};
use crate::ai_sidecar::{self, DocRef};
use crate::document::Document;
use crate::settings::{ViewSettings, WorkbenchSection};
use eframe::egui::Context;
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc::RecvTimeoutError,
        Arc, Mutex, MutexGuard, OnceLock, TryLockError,
    },
    thread,
    time::{Duration, Instant},
};

pub const DEFAULT_RAM_LIMIT_PCT: u32 = 85;
/// Espera tras terminar una respuesta del chat antes de reanudar el resumen.
const RESUME_DELAY: Duration = Duration::from_secs(20);
/// Sin ediciones durante este tiempo, las escenas modificadas se vuelven a poner en cola.
const EDIT_DEBOUNCE: Duration = Duration::from_secs(60);
const RAM_CHECK_EVERY: Duration = Duration::from_secs(3);
/// Con menos RAM libre que esto también se pausa (si el límite está activo).
const MIN_FREE_MB: u64 = 3072;
const SILENCE_LIMIT: Duration = Duration::from_secs(600);
const RETRY_WAIT: Duration = Duration::from_secs(30);
/// Orden del modo automático; si no está ninguno, se usa el modelo del chat.
const PREFERRED_SUMMARY: [&str; 2] = ["qwen3:8b", "qwen2.5:14b"];
// Salidas cortas: menos tokens generados = menos tiempo (el modelo pesado corre en parte en CPU).
const PREDICT_EXTRACT: u32 = 800;
const PREDICT_DEEP: u32 = 320;
const PREDICT_SHORT: u32 = 450;

// ───────────────────────── estado compartido ─────────────────────────

#[derive(Clone, Debug, PartialEq)]
pub enum WState {
    Idle,
    Starting,
    Working,
    UserPaused,
    ChatWait,
    /// Porcentaje de RAM en uso cuando se cortó.
    RamPaused(u32),
    Done,
    Stopped,
    Error(String),
}

#[derive(Clone)]
pub struct Progress {
    pub state: WState,
    pub done: usize,
    pub total: usize,
    pub model: String,
    /// Sube cada vez que se guardó algo en disco (la interfaz recarga el resumen).
    pub version: u64,
}

struct Hub {
    paused: AtomicBool,
    ram_paused: AtomicBool,
    ram_limit: AtomicU32,
    chat_busy: AtomicBool,
    chat_idle_at: Mutex<Option<Instant>>,
    chat_model: Mutex<String>,
    /// El modelo del chat ya se descargó para dejar la GPU/RAM al resumen (se rearma con el chat).
    chat_unloaded: AtomicBool,
    progress: Mutex<Progress>,
    /// Un solo worker activo: el nuevo espera a que el anterior termine de cancelar.
    run_lock: Mutex<()>,
    /// Modelo que dejamos cargado en Ollama (host, modelo).
    loaded: Mutex<Option<(String, String)>>,
    current_cancel: Mutex<Option<Arc<AtomicBool>>>,
    /// `.novel` abierto (ruta, generación de la sección oculta) donde se escriben los resúmenes.
    project: Mutex<Option<(PathBuf, u64)>>,
}

fn hub() -> &'static Hub {
    static H: OnceLock<Hub> = OnceLock::new();
    H.get_or_init(|| Hub {
        paused: AtomicBool::new(false),
        ram_paused: AtomicBool::new(false),
        ram_limit: AtomicU32::new(DEFAULT_RAM_LIMIT_PCT),
        chat_busy: AtomicBool::new(false),
        chat_idle_at: Mutex::new(None),
        chat_model: Mutex::new(String::new()),
        chat_unloaded: AtomicBool::new(false),
        progress: Mutex::new(Progress {
            state: WState::Idle,
            done: 0,
            total: 0,
            model: String::new(),
            version: 0,
        }),
        run_lock: Mutex::new(()),
        loaded: Mutex::new(None),
        current_cancel: Mutex::new(None),
        project: Mutex::new(None),
    })
}

fn lk<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// El chat empezó o terminó una petición. Al terminar arranca la espera antes de reanudar.
pub fn set_chat_busy(busy: bool) {
    let h = hub();
    let prev = h.chat_busy.swap(busy, Ordering::Relaxed);
    if prev && !busy {
        *lk(&h.chat_idle_at) = Some(Instant::now());
    }
}

pub fn chat_started() {
    hub().chat_unloaded.store(false, Ordering::Relaxed);
    set_chat_busy(true);
}

/// Descarga de la memoria el modelo que dejó cargado el worker (si hay).
fn unload_loaded() {
    let taken = lk(&hub().loaded).take();
    if let Some((host, model)) = taken {
        ollama::unload(&host, &model);
    }
}

/// Al cerrar la app: corta el worker y descarga el modelo pesado.
pub fn shutdown() {
    if let Some(c) = lk(&hub().current_cancel).as_ref() {
        c.store(true, Ordering::Relaxed);
    }
    unload_loaded();
}

pub struct Line {
    pub text: String,
    /// Hay trabajo en curso o en espera (se muestra en la barra de estado).
    pub active: bool,
}

pub fn status_line() -> Option<Line> {
    let p = lk(&hub().progress).clone();
    let model = if p.model.is_empty() { "auto".to_owned() } else { p.model.clone() };
    let n = format!("{}/{} ({model})", p.done, p.total);
    let lim = hub().ram_limit.load(Ordering::Relaxed);
    let (text, active) = match &p.state {
        WState::Idle => return None,
        WState::Starting | WState::Working => {
            if p.total == 0 {
                (format!("Resúmenes: preparando… ({model})"), true)
            } else {
                (format!("Resúmenes: {n}"), true)
            }
        }
        WState::UserPaused => (format!("Resúmenes: en pausa, {n}"), true),
        WState::ChatWait => (
            format!("Resúmenes: en espera mientras usás el chat, {n}"),
            true,
        ),
        WState::RamPaused(pct) => (
            format!(
                "Resúmenes: pausado por RAM ({pct}% en uso, límite {lim}%); reanudalo a mano, {n}"
            ),
            true,
        ),
        WState::Done => {
            let tail = if p.model.is_empty() {
                "modelo descargado".to_owned()
            } else {
                format!("{}, modelo descargado", p.model)
            };
            (
                format!("Resúmenes al día: {}/{} ({tail})", p.total, p.total),
                false,
            )
        }
        WState::Stopped => (format!("Resúmenes: detenido, {n}"), false),
        WState::Error(e) => (format!("Resúmenes: {e}"), true),
    };
    Some(Line { text, active })
}

pub fn state() -> WState {
    lk(&hub().progress).state.clone()
}

pub fn is_paused() -> bool {
    let h = hub();
    h.paused.load(Ordering::Relaxed) || h.ram_paused.load(Ordering::Relaxed)
}

fn set_progress_state(state: WState) {
    lk(&hub().progress).state = state;
}

// ───────────────────────── sistema (RAM, prioridad) ─────────────────────────

#[cfg(windows)]
mod sys {
    #[repr(C)]
    struct MemStatus {
        length: u32,
        load: u32,
        total_phys: u64,
        avail_phys: u64,
        total_page: u64,
        avail_page: u64,
        total_virt: u64,
        avail_virt: u64,
        avail_ext: u64,
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GlobalMemoryStatusEx(buf: *mut MemStatus) -> i32;
        fn GetCurrentThread() -> isize;
        fn SetThreadPriority(h: isize, p: i32) -> i32;
    }

    /// `(total, disponible)` en bytes de memoria física.
    pub fn memory() -> Option<(u64, u64)> {
        let mut m = MemStatus {
            length: std::mem::size_of::<MemStatus>() as u32,
            load: 0,
            total_phys: 0,
            avail_phys: 0,
            total_page: 0,
            avail_page: 0,
            total_virt: 0,
            avail_virt: 0,
            avail_ext: 0,
        };
        // SAFETY: `m` es un MEMORYSTATUSEX válido con `length` correcto.
        let ok = unsafe { GlobalMemoryStatusEx(&mut m) };
        (ok != 0 && m.total_phys > 0).then_some((m.total_phys, m.avail_phys))
    }

    pub fn lower_priority() {
        // SAFETY: afecta solo al hilo actual (THREAD_PRIORITY_BELOW_NORMAL = -1).
        unsafe {
            SetThreadPriority(GetCurrentThread(), -1);
        }
    }
}

#[cfg(not(windows))]
mod sys {
    pub fn memory() -> Option<(u64, u64)> {
        None
    }
    pub fn lower_priority() {}
}

/// Porcentaje de RAM en uso si se pasó el límite (`0` = sin límite) o queda poca RAM libre.
fn ram_exceeded(limit_pct: u32) -> Option<u32> {
    if limit_pct == 0 {
        return None;
    }
    let (total, avail) = sys::memory()?;
    let used_pct = (100 - (avail.saturating_mul(100) / total).min(100)) as u32;
    let free_mb = avail / (1024 * 1024);
    (used_pct >= limit_pct || free_mb < MIN_FREE_MB).then_some(used_pct)
}

// ───────────────────────── worker ─────────────────────────

/// Un documento de la historia por resumir.
#[derive(Clone)]
pub struct Job {
    pub r: DocRef,
    pub text: String,
}

struct Slot {
    /// (generación, documentos en orden): una generación nueva = hay que volver a planificar.
    data: Mutex<(u64, Vec<Job>)>,
}

pub struct Worker {
    cancel: Arc<AtomicBool>,
    slot: Arc<Slot>,
    unload_on_cancel: Arc<AtomicBool>,
}

impl Worker {
    fn post_jobs(&self, jobs: Vec<Job>) {
        let mut d = lk(&self.slot.data);
        d.0 += 1;
        d.1 = jobs;
    }

    fn bump(&self) {
        lk(&self.slot.data).0 += 1;
    }

    fn cancel(&self, unload: bool) {
        self.unload_on_cancel.store(unload, Ordering::Relaxed);
        self.cancel.store(true, Ordering::Relaxed);
    }
}

struct Scene {
    idx: usize,
    offset: usize,
    text: String,
    hash: u64,
}

enum Step {
    /// Hubo trabajo (o hay que replanificar): vuelve a empezar el ciclo.
    Again,
    /// Todo está resumido.
    Idle,
    /// Error de Ollama: reintenta en un rato.
    Failed(String),
}

enum Stop {
    Cancelled,
    Failed(String),
}

enum Req {
    Cancelled,
    Interrupted,
    Failed(String),
}

struct Run {
    ctx: Context,
    host: String,
    /// Documento que se está resumiendo ahora (donde se guardan sus escenas).
    cur: Option<DocRef>,
    pref: String,
    cancel: Arc<AtomicBool>,
    slot: Arc<Slot>,
    unload_on_cancel: Arc<AtomicBool>,
    model: String,
    last_ram: Instant,
    ram_pct: u32,
    seen_gen: u64,
    /// Documentos que fallaron (Ollama o texto): se saltean hasta `Instant` y la cola sigue.
    deferred: Vec<(DocRef, Instant)>,
    last_state: WState,
    last_progress: (usize, usize),
}

fn compute_scenes(text: &str) -> Result<Vec<Scene>, String> {
    let fps = prompt::fingerprints(text, prompt::SCENE_CHARS);
    let split = prompt::split_scenes(text, prompt::SCENE_CHARS);
    let coverage = prompt::scene_coverage(text, &split);
    if coverage < 0.95 {
        return Err(format!(
            "no armo el resumen: las escenas cubren solo el {:.0}% del texto",
            coverage * 100.0
        ));
    }
    Ok(split
        .into_iter()
        .zip(fps.iter())
        .enumerate()
        .map(|(idx, ((offset, text), fp))| Scene {
            idx,
            offset,
            text,
            hash: fp.hash,
        })
        .collect())
}

/// Escena lista: mismo hash, pipeline y modelo, con sección profunda (o sin nada que resumir).
fn processed(stored: &Option<StoredSummary>, s: &Scene, model: &str) -> bool {
    stored.as_ref().is_some_and(|st| {
        st.chunks.iter().any(|c| {
            c.is_current(s.hash, model)
                && (!c.section.trim().is_empty() || c.summary.trim().is_empty())
        })
    })
}

/// Todas las escenas están listas pero falta unir (corto/profundo), o el archivo está vencido.
fn need_final(stored: &Option<StoredSummary>, scenes: &[Scene], model: &str) -> bool {
    let Some(st) = stored else {
        return false;
    };
    let stale_chunks = st.chunks.len() != scenes.len()
        || st.chunks.iter().zip(scenes).any(|(c, s)| c.hash != s.hash);
    if stale_chunks || !st.complete || (st.merged.trim().is_empty() && !st.edited_by_user) {
        return true;
    }
    if st.is_current(model) {
        return false;
    }
    !st.edited_by_user || !st.edited_deep
}

/// Cambia el número inicial de una sección profunda («3. Título…») por el de su escena actual.
fn renumber(section: &str, n: usize) -> String {
    let t = section.trim();
    let d = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if d > 0 && t[d..].starts_with('.') {
        format!("{n}.{}", &t[d + 1..])
    } else {
        format!("{n}. {t}")
    }
}

/// Contexto del resumen: 4096 si el pedido entra (≈3 caracteres por token, más la salida);
/// si no, 8192.
pub(super) fn summary_ctx(sys: &str, usr: &str, predict: u32) -> u32 {
    let tokens = (sys.chars().count() + usr.chars().count()) / 3 + predict as usize + 160;
    if tokens <= prompt::CTX_TINY as usize {
        prompt::CTX_TINY
    } else {
        prompt::CTX_SMALL
    }
}

pub(super) fn choose_model(pref: &str, models: &[String], chat: &str) -> String {
    if !pref.is_empty() && models.iter().any(|m| m == pref) {
        return pref.to_owned();
    }
    for p in PREFERRED_SUMMARY {
        if models.iter().any(|m| m == p) {
            return p.to_owned();
        }
    }
    if !chat.is_empty() && models.iter().any(|m| m == chat) {
        return chat.to_owned();
    }
    ollama::pick_default(models).unwrap_or_default()
}

impl Run {
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    fn gen(&self) -> u64 {
        lk(&self.slot.data).0
    }

    fn shown_model(&self) -> String {
        if self.model.is_empty() {
            self.pref.clone()
        } else {
            self.model.clone()
        }
    }

    fn set_state(&mut self, s: WState) {
        if self.cancelled() || self.last_state == s {
            return;
        }
        self.last_state = s.clone();
        {
            let mut p = lk(&hub().progress);
            p.state = s;
            p.model = self.shown_model();
        }
        self.ctx.request_repaint();
    }

    fn set_progress(&mut self, done: usize, total: usize) {
        if self.cancelled() || self.last_progress == (done, total) {
            return;
        }
        self.last_progress = (done, total);
        {
            let mut p = lk(&hub().progress);
            p.done = done;
            p.total = total;
            p.model = self.shown_model();
        }
        self.ctx.request_repaint();
    }

    fn main(mut self) {
        sys::lower_priority();
        let h = hub();
        let _guard = loop {
            if self.cancelled() {
                return;
            }
            match h.run_lock.try_lock() {
                Ok(g) => break g,
                Err(TryLockError::Poisoned(e)) => break e.into_inner(),
                Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(100)),
            }
        };
        self.set_state(WState::Starting);
        loop {
            if self.cancelled() || !self.wait_ready() {
                break;
            }
            let (generation, jobs) = {
                let d = lk(&self.slot.data);
                (d.0, d.1.clone())
            };
            self.seen_gen = generation;
            match self.step(&jobs) {
                Step::Again => {}
                Step::Idle => self.idle(),
                Step::Failed(e) => {
                    self.set_state(WState::Error(e));
                    self.sleep_until_wake(RETRY_WAIT);
                }
            }
        }
        if self.unload_on_cancel.load(Ordering::Relaxed) {
            unload_loaded();
        }
    }

    /// Duerme hasta `dur`, hasta cancelar o hasta que llegue texto nuevo.
    fn sleep_until_wake(&self, dur: Duration) {
        let t0 = Instant::now();
        while !self.cancelled() && self.gen() == self.seen_gen && t0.elapsed() < dur {
            thread::sleep(Duration::from_millis(300));
        }
    }

    /// Nada pendiente: descarga el modelo pesado y espera cambios.
    fn idle(&mut self) {
        unload_loaded();
        self.set_state(WState::Done);
        self.sleep_until_wake(Duration::from_secs(u64::MAX / 4));
    }

    /// Motivo por el que no se debe pedir nada a Ollama ahora (si lo hay).
    fn gate_reason(&mut self) -> Option<WState> {
        let h = hub();
        if h.ram_paused.load(Ordering::Relaxed) {
            return Some(WState::RamPaused(self.ram_pct));
        }
        if h.paused.load(Ordering::Relaxed) {
            return Some(WState::UserPaused);
        }
        if h.chat_busy.load(Ordering::Relaxed) {
            return Some(WState::ChatWait);
        }
        if lk(&h.chat_idle_at).is_some_and(|t| t.elapsed() < RESUME_DELAY) {
            return Some(WState::ChatWait);
        }
        if self.last_ram.elapsed() >= RAM_CHECK_EVERY {
            self.last_ram = Instant::now();
            if let Some(p) = ram_exceeded(h.ram_limit.load(Ordering::Relaxed)) {
                self.ram_pct = p;
                h.ram_paused.store(true, Ordering::Relaxed);
                return Some(WState::RamPaused(p));
            }
        }
        None
    }

    /// Espera mientras haya un motivo para no trabajar. `false` si se canceló.
    fn wait_ready(&mut self) -> bool {
        let mut unloaded = false;
        loop {
            if self.cancelled() {
                return false;
            }
            match self.gate_reason() {
                None => {
                    self.set_state(WState::Working);
                    return true;
                }
                Some(r) => {
                    self.set_state(r.clone());
                    if !unloaded && lk(&hub().loaded).is_some() {
                        let same = lk(&hub().chat_model).as_str() == self.model;
                        // Con el mismo modelo que el chat no se descarga: lo está usando él.
                        if !(matches!(r, WState::ChatWait) && same) {
                            unload_loaded();
                        }
                        unloaded = true;
                    }
                    thread::sleep(Duration::from_millis(250));
                }
            }
        }
    }

    fn resolve_model(&mut self) -> Result<(), String> {
        let models = ollama::fetch_models(&self.host)?;
        let chat = lk(&hub().chat_model).clone();
        let m = choose_model(&self.pref, &models, &chat);
        if m.is_empty() {
            return Err("No hay un modelo de Ollama para el resumen.".to_owned());
        }
        self.model = m;
        lk(&hub().progress).model = self.model.clone();
        self.ctx.request_repaint();
        Ok(())
    }

    fn ask(&mut self, sys: String, usr: String, temp: f32, predict: u32) -> Result<String, Stop> {
        loop {
            if !self.wait_ready() {
                return Err(Stop::Cancelled);
            }
            if self.model.is_empty() {
                self.resolve_model().map_err(Stop::Failed)?;
            }
            match self.request(&sys, &usr, temp, predict) {
                Ok(s) => return Ok(s),
                Err(Req::Interrupted) => continue,
                Err(Req::Cancelled) => return Err(Stop::Cancelled),
                Err(Req::Failed(e)) => return Err(Stop::Failed(e)),
            }
        }
    }

    fn request(&mut self, sys: &str, usr: &str, temp: f32, predict: u32) -> Result<String, Req> {
        let same_as_chat = lk(&hub().chat_model).as_str() == self.model;
        // Mismo modelo que el chat: mismo contexto, para no obligar a Ollama a recargarlo.
        let num_ctx = if same_as_chat { prompt::CTX_LARGE } else { summary_ctx(sys, usr, predict) };
        // Nunca dos modelos a la vez: el del chat sale de la memoria antes de cargar el del resumen.
        let chat_model = lk(&hub().chat_model).clone();
        if !same_as_chat && !chat_model.is_empty() && !hub().chat_unloaded.swap(true, Ordering::Relaxed) {
            ollama::unload(&self.host, &chat_model);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let rx = ollama::spawn_chat_quiet(
            self.host.clone(),
            self.model.clone(),
            vec![("system", sys.to_owned()), ("user", usr.to_owned())],
            cancel.clone(),
            ollama::Opts {
                num_ctx,
                num_predict: predict,
                temperature: temp,
            },
        );
        *lk(&hub().loaded) = Some((self.host.clone(), self.model.clone()));
        let mut buf = String::new();
        let mut last = Instant::now();
        loop {
            if self.cancelled() {
                cancel.store(true, Ordering::Relaxed);
                return Err(Req::Cancelled);
            }
            if self.gate_reason().is_some() {
                cancel.store(true, Ordering::Relaxed);
                return Err(Req::Interrupted);
            }
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok(ollama::Event::Token(t)) => {
                    buf.push_str(&t);
                    last = Instant::now();
                }
                Ok(ollama::Event::Thinking(_)) => last = Instant::now(),
                Ok(ollama::Event::Done) => return Ok(ollama::strip_think_blocks(&buf)),
                Ok(ollama::Event::Error(e)) => return Err(Req::Failed(e)),
                Err(RecvTimeoutError::Timeout) => {
                    if last.elapsed() > SILENCE_LIMIT {
                        cancel.store(true, Ordering::Relaxed);
                        return Err(Req::Failed("Ollama dejó de responder.".to_owned()));
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    return if buf.is_empty() {
                        Err(Req::Failed("Se perdió la conexión con Ollama.".to_owned()))
                    } else {
                        Ok(ollama::strip_think_blocks(&buf))
                    };
                }
            }
        }
    }

    fn is_deferred(&self, r: &DocRef) -> bool {
        self.deferred.iter().any(|(d, until)| d == r && Instant::now() < *until)
    }

    /// Un documento falló: se registra, se aparta un rato y se sigue con el siguiente.
    fn defer(&mut self, r: &DocRef, why: &str) {
        eprintln!("[ai] Resúmenes: se saltea «{}» ({}) por ahora: {why}", r.title, r.id());
        self.deferred.retain(|(d, _)| d != r);
        self.deferred.push((r.clone(), Instant::now() + RETRY_WAIT));
    }

    /// Un paso de trabajo: el primer documento (en orden) que no está al día avanza una escena (o su
    /// resumen final). Los documentos al día se saltean sin leerlos.
    fn step(&mut self, jobs: &[Job]) -> Step {
        if jobs.is_empty() {
            self.set_progress(0, 0);
            return Step::Idle;
        }
        if self.model.is_empty() {
            if let Err(e) = self.resolve_model() {
                // Ollama no responde: si todo ya está resumido con lo guardado, solo se muestra el estado.
                let refs: Vec<DocRef> = jobs.iter().map(|j| j.r.clone()).collect();
                if let Some(m) = summary_store::common_verified_model(&refs) {
                    self.model = m;
                    self.set_progress(jobs.len(), jobs.len());
                    return Step::Idle;
                }
                // Ollama no responde: se reintenta en un rato (no hay nada que saltear).
                return Step::Failed(e);
            }
        }
        let total = jobs.len();
        self.deferred.retain(|(_, until)| Instant::now() < *until);
        let mut deferred_pending = false;
        let fast: Vec<bool> = jobs.iter().map(|j| summary_store::is_verified(&j.r, &self.model)).collect();
        let mut done = fast.iter().filter(|b| **b).count();
        self.set_progress(done, total);
        let mut blocked: Option<String> = None;
        for (i, j) in jobs.iter().enumerate() {
            if fast[i] {
                continue;
            }
            if self.is_deferred(&j.r) {
                deferred_pending = true;
                continue;
            }
            let scenes = match compute_scenes(&j.text) {
                Ok(s) => s,
                Err(e) => {
                    // Error del texto: se registra, se aparta y se sigue con el siguiente documento.
                    self.defer(&j.r, &e);
                    deferred_pending = true;
                    blocked.get_or_insert(e);
                    continue;
                }
            };
            self.cur = Some(j.r.clone());
            let stored = summary_store::load_for(&j.r);
            if let Some(s) = scenes.iter().find(|s| !processed(&stored, s, &self.model)) {
                return match self.do_scene(&scenes, s, &stored, &j.text) {
                    Step::Failed(e) => {
                        self.defer(&j.r, &e);
                        Step::Again
                    }
                    other => other,
                };
            }
            if need_final(&stored, &scenes, &self.model) {
                return match self.do_final(&scenes, &stored) {
                    Step::Failed(e) => {
                        self.defer(&j.r, &e);
                        Step::Again
                    }
                    other => other,
                };
            }
            // Escenas y resumen final ya están: solo se anota que el documento está al día.
            summary_store::verify_for(&j.r, &self.model);
            done += 1;
            self.set_progress(done, total);
        }
        if deferred_pending {
            // Quedan documentos apartados por un error: se reintentan cuando venza su espera.
            return Step::Failed(blocked.unwrap_or_else(|| "reintentando documentos con error".to_owned()));
        }
        Step::Idle
    }

    /// Eventos de una escena: una sola llamada por fragmento (importancia + cita), validados contra
    /// el texto; los 3 hechos clave se eligen por importancia sin una segunda llamada.
    fn extract_scene(&mut self, s: &Scene) -> Result<String, Stop> {
        let subs = prompt::split_balanced(&s.text, prompt::SUB_CHARS);
        let n = subs.len().max(1);
        let names = prompt::names_from_text(&s.text);
        let mut parts: Vec<String> = Vec::new();
        for (j, (po, ps)) in subs.iter().enumerate() {
            let (sys, usr) = prompt::summary_chunk_messages(j + 1, n, s.offset + po, ps);
            let mut kept = String::new();
            for _ in 0..2 {
                let reply = self.ask(sys.clone(), usr.clone(), 0.0, PREDICT_EXTRACT)?;
                let v = summary_store::validate_events(ps, &reply);
                if !v.kept.is_empty() {
                    kept = v.kept.join("\n");
                    break;
                }
            }
            if kept.is_empty() {
                kept = summary_store::fallback_events(ps);
            }
            // El final del fragmento tiene que quedar cubierto: si los eventos se cortan antes
            // (salida acotada), se lee la cola aparte y se suman sus eventos.
            if let Some((off, tail)) = super::quality::uncovered_tail(ps, &kept) {
                let (tsys, tusr) = prompt::summary_chunk_messages(j + 1, n, s.offset + po + off, &tail);
                let reply = self.ask(tsys, tusr, 0.0, PREDICT_EXTRACT)?;
                let v = summary_store::validate_events(&tail, &reply);
                kept = super::quality::merge_tail(&kept, &v.kept);
            }
            let kept = super::quality::canonical_in_events(&kept, &names);
            if !kept.trim().is_empty() {
                parts.push(kept);
            }
        }
        Ok(with_key_picks(&parts.join("\n")))
    }

    fn do_scene(
        &mut self,
        scenes: &[Scene],
        s: &Scene,
        stored: &Option<StoredSummary>,
        text: &str,
    ) -> Step {
        let total = scenes.len();
        let n = s.idx + 1;
        let mut extract = stored
            .as_ref()
            .and_then(|st| st.chunks.iter().find(|c| c.is_current(s.hash, &self.model)))
            .map(|c| c.summary.clone())
            .unwrap_or_default();
        if extract.trim().is_empty() {
            match self.extract_scene(s) {
                Ok(e) => extract = e,
                Err(Stop::Cancelled) => return Step::Again,
                Err(Stop::Failed(e)) => return Step::Failed(e),
            }
            // Apuntes primero: si se interrumpe la redacción no se vuelve a leer la escena.
            self.write_summary(
                scenes,
                Some(StoredChunk {
                    offset: s.offset,
                    hash: s.hash,
                    summary: extract.clone(),
                    section: String::new(),
                    pipeline_version: summary_store::PIPELINE_VERSION,
                    model: self.model.clone(),
                }),
                None,
            );
        } else if !prompt::has_key_picks(&extract) {
            extract = with_key_picks(&extract);
        }
        let mut section = String::new();
        if !extract.trim().is_empty() {
            let names = prompt::names_from_text(text);
            for _ in 0..2 {
                let (sys, usr) = prompt::deep_section_messages_ctx(n, total, &extract, &names);
                match self.ask(sys, usr, 0.2, PREDICT_DEEP) {
                    Ok(r) => {
                        let t = prompt::normalize_section(n, &r);
                        // Sin interpretación, citas literales, soporte de la cita y nombres unificados.
                        let t = super::quality::polish(&t, &s.text, &names);
                        if t.chars().count() >= 40 {
                            section = t;
                            break;
                        }
                    }
                    Err(Stop::Cancelled) => return Step::Again,
                    Err(Stop::Failed(e)) => return Step::Failed(e),
                }
            }
            if section.is_empty() {
                section = prompt::fallback_section(n, &extract);
            }
        }
        self.write_summary(
            scenes,
            Some(StoredChunk {
                offset: s.offset,
                hash: s.hash,
                summary: extract,
                section,
                pipeline_version: summary_store::PIPELINE_VERSION,
                model: self.model.clone(),
            }),
            None,
        );
        Step::Again
    }

    fn do_final(&mut self, scenes: &[Scene], stored: &Option<StoredSummary>) -> Step {
        let Some(st) = stored else {
            return Step::Idle;
        };
        let extracts: Vec<String> = scenes
            .iter()
            .filter_map(|s| st.chunks.iter().find(|c| c.hash == s.hash))
            .map(|c| c.summary.clone())
            .collect();
        let keep = st.edited_by_user && !st.merged.trim().is_empty();
        // El corto se arma desde el PROFUNDO ya terminado (causa y consecuencia, todas las escenas).
        let sections: Vec<String> = scenes
            .iter()
            .filter_map(|s| st.chunks.iter().find(|c| c.hash == s.hash))
            .map(|c| c.section.clone())
            .filter(|x| !x.trim().is_empty())
            .collect();
        let all_text = scenes.iter().map(|s| s.text.as_str()).collect::<Vec<_>>().join("\n");
        let names = prompt::names_from_text(&all_text);
        let short = if keep {
            st.merged.clone()
        } else {
            let mut out = String::new();
            for shorter in [false, true] {
                let sys = if sections.is_empty() {
                    prompt::short_summary_prompt(&extracts, shorter)
                } else {
                    super::quality::short_from_deep_prompt(&sections, shorter)
                };
                match self.ask(sys, "Escribí el resumen corto.".to_owned(), 0.0, PREDICT_SHORT) {
                    Ok(r) => {
                        let t = prompt::normalize_short(&r);
                        let t = super::quality::polish(&t, &all_text, &names);
                        if !t.trim().is_empty() {
                            out = super::quality::ensure_ending(&t, &sections);
                            break;
                        }
                    }
                    Err(Stop::Cancelled) => return Step::Again,
                    Err(Stop::Failed(e)) => return Step::Failed(e),
                }
            }
            if out.is_empty() {
                out = if sections.is_empty() {
                    prompt::fallback_short(&extracts)
                } else {
                    super::quality::fallback_short_from_deep(&sections)
                };
            }
            out
        };
        self.write_summary(scenes, None, Some(short));
        Step::Again
    }

    /// Guarda en el proyecto (memoria, sección oculta del .novel) el estado actual: escenas con su apunte y sección, corto y profundo.
    /// Respeta lo editado por el autor. Sin `final_short` deja el corto anterior (o uno provisional).
    fn write_summary(&mut self, scenes: &[Scene], new: Option<StoredChunk>, final_short: Option<String>) {
        let Some(cur) = self.cur.clone() else {
            return;
        };
        let old = summary_store::load_for(&cur);
        let mut chunks: Vec<StoredChunk> = Vec::new();
        let mut sections: Vec<String> = Vec::new();
        for s in scenes {
            let found = new
                .as_ref()
                .filter(|c| c.hash == s.hash)
                .cloned()
                .or_else(|| old.as_ref().and_then(|o| o.chunks.iter().find(|c| c.hash == s.hash).cloned()));
            if let Some(mut c) = found {
                c.offset = s.offset;
                if !c.section.trim().is_empty() {
                    sections.push(renumber(&c.section, s.idx + 1));
                }
                chunks.push(c);
            }
        }
        let extracts: Vec<String> = chunks.iter().map(|c| c.summary.clone()).collect();
        let old_edited = old.as_ref().is_some_and(|o| o.edited_by_user && !o.merged.trim().is_empty());
        let old_edited_deep = old.as_ref().is_some_and(|o| o.edited_deep && !o.deep.trim().is_empty());
        let merged = match (&final_short, &old) {
            (_, Some(o)) if old_edited => o.merged.clone(),
            (Some(s), _) => s.clone(),
            (None, Some(o)) if !o.merged.trim().is_empty() => o.merged.clone(),
            (None, _) => prompt::fallback_short(&extracts),
        };
        let deep = match &old {
            Some(o) if old_edited_deep => o.deep.clone(),
            _ => sections.join("\n"),
        };
        let model = if self.model.is_empty() {
            old.as_ref().map(|o| o.model.clone()).unwrap_or_default()
        } else {
            self.model.clone()
        };
        let pipeline_version = if final_short.is_some() {
            summary_store::PIPELINE_VERSION
        } else {
            old.as_ref().map(|o| o.pipeline_version).unwrap_or(0)
        };
        let out = StoredSummary {
            version: 2,
            model,
            created_unix: summary_store::now_unix(),
            edited_by_user: old.as_ref().is_some_and(|o| o.edited_by_user),
            chunks,
            merged,
            deep,
            edited_deep: old.as_ref().is_some_and(|o| o.edited_deep),
            complete: final_short.is_some(),
            pipeline_version,
        };
        match summary_store::save_for(&cur, &out, final_short.is_some()) {
            Ok(()) => {
                // Queda escrito en el .novel enseguida, sin esperar a que el autor guarde.
                persist_to_disk();
                lk(&hub().progress).version += 1;
                self.ctx.request_repaint();
            }
            Err(e) => eprintln!("[ai] No se pudo guardar el resumen en segundo plano: {e}"),
        }
    }
}

/// Apunte con la cabecera `# claves:` (los 3 de mayor importancia) si todavía no la tiene.
fn with_key_picks(extract: &str) -> String {
    if prompt::event_count(extract) == 0 || prompt::has_key_picks(extract) {
        return extract.to_owned();
    }
    prompt::apply_key_picks(extract, &prompt::fallback_key_indices(extract))
}

/// Registra el `.novel` abierto para que los resúmenes se escriban en él (solo ese campo).
fn set_project_file(path: Option<PathBuf>) {
    let target = path
        .filter(|p| crate::novel_format::is_novel_path(p))
        .map(|p| (p, ai_sidecar::generation()));
    let h = hub();
    let mut cur = lk(&h.project);
    if *cur != target {
        *cur = target;
    }
}

/// Como mucho un reintento de escritura cada 10 s.
/// Espera entre reintentos si la escritura en el .novel falló.
const PERSIST_RETRY: Duration = Duration::from_secs(10);

fn persist_retry_lock() -> &'static Mutex<Option<Instant>> {
    static LAST_FAIL: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
    LAST_FAIL.get_or_init(|| Mutex::new(None))
}

/// `true` si el último intento falló hace menos de `PERSIST_RETRY` (todavía no toca reintentar).
fn persist_retry_waiting() -> bool {
    lk(&persist_retry_lock()).is_some_and(|t| t.elapsed() < PERSIST_RETRY)
}

fn note_persist_result(ok: bool) {
    *lk(&persist_retry_lock()) = if ok { None } else { Some(Instant::now()) };
}

/// Escribe la sección oculta actual en el `.novel` del disco, SOLO el campo `ai_summaries`.
/// Lee el archivo y reemplaza ese campo: no guarda el texto sin guardar del editor y no marca
/// el proyecto como modificado. Si mientras tanto se abrió otro proyecto, no escribe nada.
pub(super) fn persist_to_disk() -> bool {
    let Some((path, generation)) = lk(&hub().project).clone() else {
        return false;
    };
    if generation != ai_sidecar::generation() {
        return false;
    }
    let snap = ai_sidecar::snapshot();
    let result = crate::novel_format::patch_novel_ai_summaries(&path, snap.as_ref());
    note_persist_result(result.is_ok());
    match result {
        Ok(()) => true,
        Err(e) => {
            eprintln!("[ai] No se pudo escribir los resúmenes en el .novel: {e}");
            false
        }
    }
}

// ───────────────────────── lado de la interfaz ─────────────────────────

#[derive(Default)]
pub struct Ui {
    worker: Option<Worker>,
    path: Option<PathBuf>,
    /// El usuario detuvo el resumen de este archivo: no se reinicia solo.
    stopped: bool,
    seen_hash: u64,
    posted_hash: u64,
    last_change: Option<Instant>,
    last_check: Option<Instant>,
    last_version: u64,
    applied_pref: String,
    /// Proyecto (apertura) para el que ya se revisó el archivo externo viejo.
    sidecar_gen: u64,
    /// Documento abierto en el editor (sección:posición); al cambiar se recarga su resumen.
    active_id: String,
}

fn stop_worker(ui: &mut Ui, unload: bool) {
    if let Some(w) = ui.worker.take() {
        w.cancel(unload);
    }
}

fn spawn(ctx: &Context, st: &AiState, jobs: Vec<Job>) -> Worker {
    let cancel = Arc::new(AtomicBool::new(false));
    let unload_on_cancel = Arc::new(AtomicBool::new(false));
    let slot = Arc::new(Slot {
        data: Mutex::new((1, jobs)),
    });
    *lk(&hub().current_cancel) = Some(cancel.clone());
    {
        let mut p = lk(&hub().progress);
        p.state = WState::Starting;
        p.done = 0;
        p.total = 0;
        p.model = st.settings.summary_model.clone();
    }
    let run = Run {
        ctx: ctx.clone(),
        host: st.settings.host.clone(),
        cur: None,
        pref: st.settings.summary_model.clone(),
        cancel: cancel.clone(),
        slot: slot.clone(),
        unload_on_cancel: unload_on_cancel.clone(),
        model: String::new(),
        last_ram: Instant::now()
            .checked_sub(Duration::from_secs(10))
            .unwrap_or_else(Instant::now),
        ram_pct: 0,
        seen_gen: 0,
        deferred: Vec::new(),
        last_state: WState::Idle,
        last_progress: (usize::MAX, usize::MAX),
    };
    let _ = thread::Builder::new()
        .name("babylon-ai-summary".into())
        .spawn(move || run.main());
    Worker {
        cancel,
        slot,
        unload_on_cancel,
    }
}

/// Recarga el resumen del documento abierto (memoria del proyecto) en el estado de la interfaz (lo que usa el chat y «Resumen»).
fn reload_cache(st: &mut AiState, path: &PathBuf) {
    match summary_store::load(path) {
        Some(s) => st.summary = Some(super::cache_from_stored(path, s)),
        // Si el proyecto nuevo no trae resumen, el anterior ya no sirve:
        // limpiarlo aunque la ruta guardada en la caché sea otra.
        None => st.summary = None,
    }
}

/// Deja el resumen en segundo plano listo para el próximo proyecto.
fn reset_bg(st: &mut AiState) {
    st.bg.path = None;
    st.bg.stopped = false;
    st.bg.seen_hash = 0;
    st.bg.posted_hash = 0;
    st.bg.last_change = None;
    st.bg.last_check = None;
    st.bg.last_version = 0;
    st.bg.applied_pref.clear();
    st.bg.sidecar_gen = 0;
    st.bg.active_id.clear();
}

/// Documento del proyecto con su texto (la ficha abierta usa el texto vivo del editor).
struct Item<'a> {
    r: DocRef,
    text: &'a str,
}

fn section_name(s: WorkbenchSection) -> Option<&'static str> {
    Some(match s {
        WorkbenchSection::Story => "story",
        WorkbenchSection::Characters => "characters",
        WorkbenchSection::Worldbuilding => "worldbuilding",
        WorkbenchSection::Drafts => "drafts",
        WorkbenchSection::Outline => "outline",
        WorkbenchSection::Notes => "notes",
        WorkbenchSection::Resources => return None,
    })
}

/// Todos los documentos del proyecto en orden (historia primero, de primero a último).
fn collect_items<'a>(view: &'a ViewSettings, doc: &'a Document) -> Vec<Item<'a>> {
    let active = view.active_section.zip(view.active_index);
    let mut out: Vec<Item<'a>> = Vec::new();
    let mut push = |section: WorkbenchSection, i: usize, title: &'a str, text: &'a str| {
        let Some(name) = section_name(section) else {
            return;
        };
        let (title, text) = if active == Some((section, i)) {
            (doc.format.header.as_str(), doc.text.as_str())
        } else {
            (title, text)
        };
        out.push(Item {
            r: DocRef {
                section: name.to_owned(),
                pos: i,
                title: title.to_owned(),
                hash: prompt::hash_text(text),
            },
            text,
        });
    };
    for (i, c) in view.chapters.iter().enumerate() {
        push(WorkbenchSection::Story, i, &c.title, &c.text);
    }
    let others = [
        (WorkbenchSection::Characters, &view.characters),
        (WorkbenchSection::Worldbuilding, &view.worldbuilding),
        (WorkbenchSection::Drafts, &view.drafts),
        (WorkbenchSection::Outline, &view.outline),
        (WorkbenchSection::Notes, &view.notes),
    ];
    for (section, list) in others {
        for (i, e) in list.iter().enumerate() {
            push(section, i, &e.title, &e.text);
        }
    }
    out
}

/// Documentos con texto, de primero a último: lo que resume el worker.
/// Incluye la historia y los borradores (donde también se escribe la novela),
/// además de las demás secciones con texto.
fn doc_jobs(items: &[Item]) -> Vec<Job> {
    items
        .iter()
        .filter(|i| !i.text.trim().is_empty())
        .map(|i| Job {
            r: i.r.clone(),
            text: i.text.to_owned(),
        })
        .collect()
}

fn docs_hash(refs: &[DocRef]) -> u64 {
    let mut s = String::new();
    for r in refs {
        s.push_str(&format!("{}|{}|{}|{};", r.section, r.pos, r.title, r.hash));
    }
    prompt::hash_text(&s)
}

/// Documento de la historia al que pertenece un resumen viejo (el archivo externo): el que más
/// escenas comparte con él. `None` si ninguno coincide.
fn legacy_target(old: &StoredSummary, jobs: &[Job]) -> Option<usize> {
    let hashes: std::collections::HashSet<u64> = old.chunks.iter().map(|c| c.hash).collect();
    let mut best: Option<(usize, usize)> = None;
    for (i, j) in jobs.iter().enumerate() {
        let n = prompt::fingerprints(&j.text, prompt::SCENE_CHARS)
            .iter()
            .filter(|f| hashes.contains(&f.hash))
            .count();
        if n > 0 && best.map_or(true, |(b, _)| n > b) {
            best = Some((n, i));
        }
    }
    best.map(|(_, i)| i)
}

/// Pasa el archivo externo viejo (`.ai-summary.json`) al proyecto, solo si el `.novel` no tiene resúmenes.
fn migrate_legacy(path: &std::path::Path, jobs: &[Job]) {
    if ai_sidecar::read(|s| !s.is_empty()) {
        return;
    }
    let Some(old) = summary_store::legacy_load(path) else {
        return;
    };
    if let Some(i) = legacy_target(&old, jobs) {
        if let Err(e) = summary_store::save_for(&jobs[i].r, &old, false) {
            eprintln!("[ai] No se pudo importar el resumen anterior: {e}");
        }
    }
}

/// Una vez por frame: arranca, cambia o corta el worker según proyecto y ajustes, avisa si el chat
/// está ocupado, detecta ediciones (con espera de 60 s), mantiene la sección oculta del `.novel`
/// alineada con los documentos y recarga el resumen cuando hay progreso. Todo lo que cuesta
/// (hashes de los textos) se hace como mucho cada 500 ms.
pub(super) fn tick(ctx: &Context, st: &mut AiState, view: &ViewSettings, doc: &mut Document) {
    let h = hub();
    h.ram_limit.store(st.settings.ram_limit_pct, Ordering::Relaxed);
    {
        let mut m = lk(&h.chat_model);
        if *m != st.settings.model {
            *m = st.settings.model.clone();
        }
    }
    set_chat_busy(st.stream.is_some() || st.chunk_job.is_some());

    let path = match (st.settings.enabled, doc.path.clone()) {
        (true, Some(p)) => p,
        _ => {
            // Proyecto nuevo o cerrado: si venía de otro archivo, descartar su
            // chat y su resumen para no mostrarlos en el proyecto actual.
            let had_project = st.bg.path.is_some();
            set_project_file(None);
            if st.bg.worker.is_some() {
                stop_worker(&mut st.bg, true);
                set_progress_state(WState::Idle);
            }
            if had_project {
                super::reset_project_state(st);
                reset_bg(st);
            }
            st.bg.path = None;
            st.bg.active_id.clear();
            summary_store::set_active(None);
            return;
        }
    };
    let want = st.settings.bg_summary;
    let pref = st.settings.summary_model.clone();
    let gen = ai_sidecar::generation();
    let path_changed = st.bg.path.as_ref() != Some(&path);
    let file_changed = path_changed || st.bg.sidecar_gen != gen;
    if path_changed {
        super::reset_project_state(st);
        reset_bg(st);
    }
    if st.bg.worker.is_some() {
        if !want {
            stop_worker(&mut st.bg, true);
            set_progress_state(WState::Idle);
        } else if file_changed || st.bg.applied_pref != pref {
            // Cambio de proyecto: el modelo sigue cargado para el siguiente. Cambio de modelo: se descarga.
            stop_worker(&mut st.bg, !file_changed);
        }
    }
    st.bg.path = Some(path.clone());
    set_project_file(Some(path.clone()));

    let need_worker = want && st.bg.worker.is_none() && !st.bg.stopped;
    let due = file_changed
        || need_worker
        || st.bg.last_check.map_or(true, |t| t.elapsed() >= Duration::from_millis(500));
    if due {
        st.bg.last_check = Some(Instant::now());
        let items = collect_items(view, &*doc);
        let refs: Vec<DocRef> = items.iter().map(|i| i.r.clone()).collect();
        if st.bg.sidecar_gen != gen {
            // Proyecto recién abierto: si el .novel no trae resúmenes, se importa el archivo externo viejo.
            st.bg.sidecar_gen = gen;
            migrate_legacy(&path, &doc_jobs(&items));
        }
        if ai_sidecar::write(|s| s.sync(&refs)) {
            ai_sidecar::mark_dirty();
        }
        let active = view
            .active_section
            .zip(view.active_index)
            .and_then(|(s, i)| {
                let n = section_name(s)?;
                refs.iter().find(|r| r.section == n && r.pos == i).cloned()
            });
        let active_id = active.as_ref().map(|r| r.id()).unwrap_or_default();
        summary_store::set_active(active);
        if file_changed || active_id != st.bg.active_id {
            st.bg.active_id = active_id;
            reload_cache(st, &path);
            // La ventana de resumen (si está abierta) debe mostrar el del documento nuevo.
            ctx.request_repaint();
        }
        if want {
            let hsh = docs_hash(&refs);
            if st.bg.worker.is_none() {
                if !st.bg.stopped {
                    st.bg.worker = Some(spawn(ctx, st, doc_jobs(&items)));
                    st.bg.seen_hash = hsh;
                    st.bg.posted_hash = hsh;
                    st.bg.last_change = None;
                    st.bg.applied_pref = pref;
                }
            } else {
                // Ediciones: se espera a que pasen 60 s sin tocar los textos antes de volver a poner en cola.
                if hsh != st.bg.seen_hash {
                    st.bg.seen_hash = hsh;
                    st.bg.last_change = Some(Instant::now());
                }
                if hsh == st.bg.posted_hash {
                    st.bg.last_change = None;
                } else if let Some(t) = st.bg.last_change {
                    if t.elapsed() >= EDIT_DEBOUNCE {
                        if let Some(w) = st.bg.worker.as_ref() {
                            w.post_jobs(doc_jobs(&items));
                        }
                        st.bg.posted_hash = hsh;
                        st.bg.last_change = None;
                    } else {
                        ctx.request_repaint_after(Duration::from_secs(5));
                    }
                }
            }
        }
    }

    let v = lk(&h.progress).version;
    if v != st.bg.last_version {
        st.bg.last_version = v;
        reload_cache(st, &path);
        ctx.request_repaint();
    }
    // Los resúmenes son metadatos: se escriben solos en el campo `ai_summaries` del .novel del
    // disco (sin guardar el texto sin guardar del editor) y no marcan el proyecto como modificado.
    // Si todavía no hay .novel en disco, el aviso queda pendiente hasta que el proyecto tenga
    // archivo (además, todo guardado normal escribe la sección oculta: `build_project_data`).
    if ai_sidecar::take_dirty() {
        if lk(&hub().project).is_none() || persist_retry_waiting() || !persist_to_disk() {
            ai_sidecar::mark_dirty();
            ctx.request_repaint_after(PERSIST_RETRY);
        }
    }
}

pub(super) fn toggle_pause() {
    let h = hub();
    if is_paused() {
        h.paused.store(false, Ordering::Relaxed);
        h.ram_paused.store(false, Ordering::Relaxed);
    } else {
        h.paused.store(true, Ordering::Relaxed);
    }
}

/// Detiene el worker y descarga el modelo.
pub(super) fn stop(st: &mut AiState) {
    st.bg.stopped = true;
    stop_worker(&mut st.bg, true);
    set_progress_state(WState::Stopped);
}

/// Arranca de nuevo (tras Detener o un error); el próximo frame crea el worker.
pub(super) fn start(st: &mut AiState) {
    let h = hub();
    h.paused.store(false, Ordering::Relaxed);
    h.ram_paused.store(false, Ordering::Relaxed);
    st.bg.stopped = false;
}

/// Pide replanificar (p. ej. tras «Regenerar»): el worker vuelve a leer el archivo del disco.
pub(super) fn kick(st: &mut AiState) {
    st.bg.stopped = false;
    if let Some(w) = st.bg.worker.as_ref() {
        w.bump();
    }
}

/// Marca como vencidos los resúmenes de todos los documentos (lo editado por el autor se conserva)
/// y reencola el worker.
pub(super) fn regenerate(st: &mut AiState, path: &std::path::Path) {
    summary_store::mark_all_stale();
    reload_cache(st, &path.to_path_buf());
    start(st);
    kick(st);
    set_progress_state(WState::Starting);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_jobs(text: &str) -> Vec<Job> {
        vec![Job {
            r: DocRef { section: "story".into(), pos: 0, title: "t".into(), hash: prompt::hash_text(text) },
            text: text.to_owned(),
        }]
    }

    fn models(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn summary_model_prefers_qwen3_then_14b_then_chat() {
        let all = models(&["qwen2.5:7b", "qwen2.5:14b", "qwen3:8b", "llama3.1:8b"]);
        assert_eq!(choose_model("", &all, "qwen2.5:7b"), "qwen3:8b");
        assert_eq!(choose_model("llama3.1:8b", &all, "qwen2.5:7b"), "llama3.1:8b");
        assert_eq!(choose_model("no-existe", &all, "qwen2.5:7b"), "qwen3:8b");
        let sin_qwen3 = models(&["qwen2.5:7b", "qwen2.5:14b", "llama3.1:8b"]);
        assert_eq!(choose_model("", &sin_qwen3, "qwen2.5:7b"), "qwen2.5:14b");
        let small = models(&["qwen2.5:7b", "llama3.1:8b"]);
        assert_eq!(choose_model("", &small, "llama3.1:8b"), "llama3.1:8b");
        let other = models(&["llama3.1:8b", "mistral:7b"]);
        assert_eq!(choose_model("", &other, "mistral:7b"), "mistral:7b");
    }

    #[test]
    fn deep_sections_are_renumbered_by_scene_position() {
        assert_eq!(renumber("3. El trueno. Algo pasa.", 5), "5. El trueno. Algo pasa.");
        assert_eq!(renumber("Sin número aquí", 2), "2. Sin número aquí");
    }

    #[test]
    fn final_pass_is_needed_only_when_incomplete_or_stale() {
        let sc = |i: usize, h: u64| Scene { idx: i, offset: i * 10, text: String::new(), hash: h };
        let scenes = vec![sc(0, 1), sc(1, 2)];
        let chunk = |h: u64| StoredChunk {
            offset: 0,
            hash: h,
            summary: "- [3] x «xxxxxxxx»".into(),
            section: "1. a".into(),
            pipeline_version: summary_store::PIPELINE_VERSION,
            model: "m".into(),
        };
        let mut st = StoredSummary {
            version: 2,
            model: "m".into(),
            created_unix: 0,
            edited_by_user: false,
            chunks: vec![chunk(1), chunk(2)],
            merged: "corto".into(),
            deep: "1. a".into(),
            edited_deep: false,
            complete: true,
            pipeline_version: summary_store::PIPELINE_VERSION,
        };
        assert!(!need_final(&Some(st.clone()), &scenes, "m"));
        st.complete = false;
        assert!(need_final(&Some(st.clone()), &scenes, "m"));
        st.complete = true;
        st.chunks.push(chunk(9));
        assert!(need_final(&Some(st.clone()), &scenes, "m"), "escena vieja sobrante");
        assert!(processed(&Some(st.clone()), &scenes[0], "m"));
        st.chunks.pop();
        st.pipeline_version = 0;
        assert!(need_final(&Some(st.clone()), &scenes, "m"), "pipeline viejo");
        st.pipeline_version = summary_store::PIPELINE_VERSION;
        assert!(need_final(&Some(st.clone()), &scenes, "otro"), "otro modelo");
        assert!(!processed(&Some(st.clone()), &scenes[0], "otro"));
        st.edited_by_user = true;
        st.edited_deep = true;
        assert!(!need_final(&Some(st), &scenes, "otro"), "editado por el autor no se pisa");
    }

    #[test]
    fn ram_limit_zero_never_trips() {
        assert!(ram_exceeded(0).is_none());
    }

    /// Prueba real contra Ollama (qwen2.5:7b): `cargo test --features ai-assistant live_worker -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn live_worker_builds_summary_saves_per_scene_and_unloads() {
        let dir = std::env::temp_dir().join(format!("bbl_bg_{}", summary_store::now_unix()));
        std::fs::create_dir_all(&dir).unwrap();
        let _path = dir.join("cap.novel");
        let full = std::fs::read_to_string(r"D:\VsCode\proyects\Babylon\_tmp_ai\chapter_test.txt").unwrap();
        let text: String = full.chars().take(6500).collect();
        hub().ram_limit.store(0, Ordering::Relaxed);
        let jobs = test_jobs(&text);
        let mut run = Run {
            ctx: Context::default(),
            host: "http://localhost:11434".into(),
            cur: None,
            pref: "qwen2.5:7b".into(),
            cancel: Arc::new(AtomicBool::new(false)),
            slot: Arc::new(Slot { data: Mutex::new((1, jobs.clone())) }),
            unload_on_cancel: Arc::new(AtomicBool::new(false)),
            model: String::new(),
            last_ram: Instant::now(),
            ram_pct: 0,
            seen_gen: 0,
            deferred: Vec::new(),
            last_state: WState::Idle,
            last_progress: (usize::MAX, usize::MAX),
        };
        let t0 = Instant::now();
        let mut saves = 0;
        for _ in 0..30 {
            let before = lk(&hub().progress).version;
            match run.step(&jobs) {
                Step::Again => {
                    saves += lk(&hub().progress).version - before;
                    println!("[{:?}] guardado #{saves}", t0.elapsed());
                }
                Step::Idle => break,
                Step::Failed(e) => panic!("{e}"),
            }
        }
        println!("total {:?}, modelo {}", t0.elapsed(), run.model);
        let s = summary_store::load_for(&jobs[0].r).expect("resumen del proyecto");
        println!("CORTO: {}\nPROFUNDO:\n{}", s.merged, s.deep);
        assert!(s.complete && !s.merged.trim().is_empty() && !s.deep.trim().is_empty());
        assert!(saves >= 3, "guarda tras cada escena y al final");
        assert!(lk(&hub().loaded).is_some());
        unload_loaded();
        assert!(lk(&hub().loaded).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Ronda x: capítulo completo con qwen3:8b. `cargo test --features ai-assistant live_round_x -- --ignored --nocapture`
    /// Escribe `_tmp_ai\summary_round_x.txt`.
    #[test]
    #[ignore]
    fn live_round_x_full_chapter() {
        let dir = std::env::temp_dir().join(format!("bbl_rx_{}", summary_store::now_unix()));
        std::fs::create_dir_all(&dir).unwrap();
        let _path = dir.join("cap.novel");
        let text = std::fs::read_to_string(r"D:\VsCode\proyects\Babylon\_tmp_ai\chapter_test.txt").unwrap();
        hub().ram_limit.store(0, Ordering::Relaxed);
        let jobs = test_jobs(&text);
        let mut run = Run {
            ctx: Context::default(),
            host: "http://localhost:11434".into(),
            cur: None,
            pref: "qwen3:8b".into(),
            cancel: Arc::new(AtomicBool::new(false)),
            slot: Arc::new(Slot { data: Mutex::new((1, jobs.clone())) }),
            unload_on_cancel: Arc::new(AtomicBool::new(false)),
            model: String::new(),
            last_ram: Instant::now(),
            ram_pct: 0,
            seen_gen: 0,
            deferred: Vec::new(),
            last_state: WState::Idle,
            last_progress: (usize::MAX, usize::MAX),
        };
        let t0 = Instant::now();
        for _ in 0..200 {
            match run.step(&jobs) {
                Step::Again => println!("[{:?}] paso", t0.elapsed()),
                Step::Idle => break,
                Step::Failed(e) => panic!("{e}"),
            }
        }
        let s = summary_store::load_for(&jobs[0].r).expect("resumen del proyecto");
        let mut rep = format!("modelo {}\ntiempo {:?}\ncapitulo {} caracteres\n\n=== CORTO ===\n{}\n\n=== PROFUNDO ===\n{}\n\n=== APUNTES (claves) ===\n", run.model, t0.elapsed(), text.chars().count(), s.merged, s.deep);
        for (i, c) in s.chunks.iter().enumerate() {
            rep.push_str(&format!("--- escena {} ---\n{}\n", i + 1, c.summary));
        }
        std::fs::write(r"D:\VsCode\proyects\Babylon\_tmp_ai\summary_round_x.txt", &rep).unwrap();
        println!("{rep}");
        assert!(s.complete && !s.merged.trim().is_empty());
        unload_loaded();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod ctx_tests {
    use super::*;

    #[test]
    fn summary_ctx_is_4096_when_it_fits_and_8192_otherwise() {
        assert_eq!(summary_ctx("sistema corto", &"a".repeat(6_500), 500), prompt::CTX_TINY);
        assert_eq!(summary_ctx("sistema", &"a".repeat(12_000), 500), prompt::CTX_SMALL);
        assert_eq!(PREFERRED_SUMMARY[0], "qwen3:8b");
        assert!(summary_store::PIPELINE_VERSION >= 3, "ronda x: el pipeline nuevo regenera los resúmenes");
    }

    #[test]
    fn extraction_requests_fit_4096_and_a_big_chunk_is_raised_to_8192() {
        let (sys, usr) = prompt::summary_chunk_messages(1, 3, 0, &"a".repeat(prompt::SUB_CHARS));
        assert_eq!(summary_ctx(&sys, &usr, PREDICT_EXTRACT), prompt::CTX_TINY);
        let (sys, usr) = prompt::summary_chunk_messages(1, 1, 0, &"a".repeat(9_000));
        assert_eq!(summary_ctx(&sys, &usr, PREDICT_EXTRACT), prompt::CTX_SMALL);
        // la salida ya no se corta a la mitad de los eventos
        assert!(PREDICT_EXTRACT >= 800);
    }

    #[test]
    fn the_last_scene_and_its_last_fragment_reach_the_end_of_the_text() {
        let mut text = String::new();
        for i in 0..160 {
            text.push_str(&format!("Párrafo {i}: la columna avanza por el camino estrecho entre las casas de la aldea sin hablar.\n"));
        }
        text.push_str("El oficial cae muerto y el muchacho alza la mano hacia Adam.");
        let scenes = compute_scenes(&text).expect("cobertura");
        let last = scenes.last().unwrap();
        assert!(last.text.trim_end().ends_with("alza la mano hacia Adam."));
        let total: usize = scenes.iter().map(|s| s.text.chars().count()).sum();
        assert!(total >= text.chars().count() - 8, "las escenas cubren todo el texto");
        let subs = prompt::split_balanced(&last.text, prompt::SUB_CHARS);
        assert!(subs.last().unwrap().1.trim_end().ends_with("alza la mano hacia Adam."));
        assert_eq!(subs.iter().map(|(_, t)| t.chars().count()).sum::<usize>(), last.text.chars().count());
        for (_, t) in &subs {
            assert!(t.chars().count() <= prompt::SUB_CHARS + 100, "cada fragmento cabe en el contexto");
        }
    }
}

#[cfg(test)]
mod project_tests {
    use super::*;

    fn job(pos: usize, title: &str, text: &str) -> Job {
        Job {
            r: DocRef { section: "story".into(), pos, title: title.into(), hash: prompt::hash_text(text) },
            text: text.to_owned(),
        }
    }

    #[test]
    fn docs_hash_changes_with_any_document_text_or_order() {
        let a = [job(0, "A", "uno").r, job(1, "B", "dos").r];
        let b = [job(0, "A", "uno").r, job(1, "B", "dos!").r];
        let c = [job(0, "B", "dos").r, job(1, "A", "uno").r];
        assert_eq!(docs_hash(&a), docs_hash(&a));
        assert_ne!(docs_hash(&a), docs_hash(&b));
        assert_ne!(docs_hash(&a), docs_hash(&c));
    }

    #[test]
    fn legacy_summary_goes_to_the_chapter_that_shares_its_scenes() {
        let long = |tag: &str| (0..60).map(|i| format!("{tag} párrafo {i}: la columna avanza por el camino.\n")).collect::<String>();
        let (t0, t1) = (long("Primero"), long("Segundo"));
        let fps = prompt::fingerprints(&t1, prompt::SCENE_CHARS);
        let old = StoredSummary {
            version: 2,
            model: "m".into(),
            created_unix: 0,
            edited_by_user: false,
            chunks: fps
                .iter()
                .map(|f| StoredChunk {
                    offset: f.offset,
                    hash: f.hash,
                    summary: "- [3] x".into(),
                    section: "1. a".into(),
                    pipeline_version: summary_store::PIPELINE_VERSION,
                    model: "m".into(),
                })
                .collect(),
            merged: "corto".into(),
            deep: "1. a".into(),
            edited_deep: false,
            complete: true,
            pipeline_version: summary_store::PIPELINE_VERSION,
        };
        let jobs = [job(0, "Uno", &t0), job(1, "Dos", &t1)];
        assert_eq!(legacy_target(&old, &jobs), Some(1));
        assert_eq!(legacy_target(&old, &[job(0, "Uno", &t0)]), None, "sin coincidencia no se importa");
    }
}
