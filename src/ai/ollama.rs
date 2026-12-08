//! Cliente mínimo de Ollama (HTTP local). Nunca inicia, reinicia ni cierra procesos.

use eframe::egui::Context;
use std::{
    io::{BufRead, BufReader},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
        Arc,
    },
    thread,
    time::Duration,
};

pub enum Event {
    Token(String),
    /// Razonamiento del modelo (campo `thinking` o bloque `<think>`); nunca es parte de la respuesta.
    Thinking(String),
    Done,
    Error(String),
}

/// Descarta modelos de visión, embeddings y similares.
pub fn is_text_model(name: &str) -> bool {
    let n = name.to_lowercase();
    ![
        "vl", "vision", "llava", "embed", "minicpm-v", "moondream", "bge", "nomic", "rerank",
    ]
    .iter()
    .any(|k| n.contains(k))
}

/// Modelo por defecto: uno de texto general (los `coder` quedan al final).
pub fn pick_default(models: &[String]) -> Option<String> {
    const PREFERRED: [&str; 6] = [
        "qwen2.5:7b",
        "llama3.1:8b",
        "qwen2.5:3b",
        "llama3.2:3b",
        "gemma2:9b",
        "mistral:7b",
    ];
    for p in PREFERRED {
        if let Some(m) = models.iter().find(|m| m.as_str() == p) {
            return Some(m.clone());
        }
    }
    models
        .iter()
        .find(|m| !m.to_lowercase().contains("coder"))
        .or_else(|| models.first())
        .cloned()
}

fn down_message(host: &str) -> String {
    format!(
        "No se pudo conectar con Ollama ({host}). Abrí Ollama (la app o `ollama serve`) y tocá Reintentar."
    )
}

fn map_err(host: &str, model: &str, e: ureq::Error) -> String {
    match e {
        ureq::Error::Status(404, _) if !model.is_empty() => format!(
            "El modelo «{model}» no está instalado en Ollama (ollama pull {model})."
        ),
        ureq::Error::Status(code, resp) => {
            let body = resp.into_string().unwrap_or_default();
            let short: String = body.chars().take(200).collect();
            format!("Ollama respondió con error {code}: {short}")
        }
        ureq::Error::Transport(_) => down_message(host),
    }
}

pub fn spawn_models(ctx: Context, host: String) -> Receiver<Result<Vec<String>, String>> {
    let (tx, rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("babylon-ai-models".into())
        .spawn(move || {
            let _ = tx.send(fetch_models(&host));
            ctx.request_repaint();
        });
    rx
}

pub fn fetch_models(host: &str) -> Result<Vec<String>, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(3))
        .timeout(Duration::from_secs(8))
        .build();
    let url = format!("{}/api/tags", host.trim_end_matches('/'));
    let resp = agent.get(&url).call().map_err(|e| map_err(host, "", e))?;
    let v: serde_json::Value = serde_json::from_reader(resp.into_reader())
        .map_err(|e| format!("Respuesta inválida de Ollama: {e}"))?;
    let mut names: Vec<String> = v
        .get("models")
        .and_then(|m| m.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|m| m.get("name").and_then(|n| n.as_str()))
                .filter(|n| is_text_model(n))
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    names.sort();
    if names.is_empty() {
        return Err(
            "Ollama no tiene modelos de texto instalados. Ejecutá `ollama pull qwen2.5:7b`."
                .to_owned(),
        );
    }
    Ok(names)
}

/// Opciones de generación. `num_ctx` debe ser el mismo en todo el asistente: cambiarlo
/// obliga a Ollama a recargar el modelo (en esta PC llegó a tardar ~190 s).
#[derive(Clone, Copy)]
pub struct Opts {
    pub num_ctx: u32,
    pub num_predict: u32,
    pub temperature: f32,
}

/// Separa el razonamiento `<think>…</think>` del texto de respuesta, aunque las etiquetas
/// lleguen partidas entre dos fragmentos del stream.
#[derive(Default)]
pub struct ThinkSplitter {
    in_think: bool,
    /// Ya salió texto de respuesta: desde ahí un `<think>` es texto literal (por ejemplo, del
    /// documento), no razonamiento. El razonamiento del modelo siempre abre la respuesta.
    answered: bool,
    pending: String,
}

impl ThinkSplitter {
    /// Devuelve trozos `(es_pensamiento, texto)`.
    pub fn feed(&mut self, chunk: &str) -> Vec<(bool, String)> {
        self.pending.push_str(chunk);
        let mut out = Vec::new();
        loop {
            if !self.in_think && self.answered {
                if !self.pending.is_empty() {
                    out.push((false, std::mem::take(&mut self.pending)));
                }
                break;
            }
            let tag = if self.in_think { "</think>" } else { "<think>" };
            if let Some(p) = self.pending.find(tag) {
                let before = self.pending[..p].to_owned();
                if !before.is_empty() {
                    if !self.in_think && !before.trim().is_empty() {
                        self.answered = true;
                    }
                    out.push((self.in_think, before));
                }
                self.pending = self.pending[p + tag.len()..].to_owned();
                self.in_think = !self.in_think;
                continue;
            }
            let keep = (1..tag.len())
                .rev()
                .find(|&n| self.pending.ends_with(&tag[..n]))
                .unwrap_or(0);
            let cut = self.pending.len() - keep;
            if cut > 0 {
                let emit = self.pending[..cut].to_owned();
                self.pending = self.pending[cut..].to_owned();
                if !self.in_think && !emit.trim().is_empty() {
                    self.answered = true;
                }
                out.push((self.in_think, emit));
            }
            break;
        }
        out
    }

    pub fn flush(&mut self) -> Vec<(bool, String)> {
        if self.pending.is_empty() {
            Vec::new()
        } else {
            vec![(self.in_think, std::mem::take(&mut self.pending))]
        }
    }
}

/// Chat en streaming (NDJSON) en un hilo; los eventos llegan por el canal.
pub fn spawn_chat(
    ctx: Context,
    host: String,
    model: String,
    messages: Vec<(&'static str, String)>,
    cancel: Arc<AtomicBool>,
    opts: Opts,
) -> Receiver<Event> {
    let (tx, rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("babylon-ai-chat".into())
        .spawn(move || {
            let result = run_chat(Some(&ctx), &host, &model, &messages, &cancel, &tx, opts);
            let _ = tx.send(match result {
                Ok(()) => Event::Done,
                Err(e) => Event::Error(e),
            });
            ctx.request_repaint();
        });
    rx
}

/// Igual que `spawn_chat` pero sin pedir repintados (el resumen en segundo plano no debe
/// despertar la interfaz por cada token).
pub fn spawn_chat_quiet(
    host: String,
    model: String,
    messages: Vec<(&'static str, String)>,
    cancel: Arc<AtomicBool>,
    opts: Opts,
) -> Receiver<Event> {
    let (tx, rx) = mpsc::channel();
    let _ = thread::Builder::new()
        .name("babylon-ai-bg-chat".into())
        .spawn(move || {
            let result = run_chat(None, &host, &model, &messages, &cancel, &tx, opts);
            let _ = tx.send(match result {
                Ok(()) => Event::Done,
                Err(e) => Event::Error(e),
            });
        });
    rx
}

/// Descarga el modelo de la memoria (`keep_alive: 0`). Solo un POST; nunca inicia ni cierra Ollama.
pub fn unload(host: &str, model: &str) {
    if model.is_empty() {
        return;
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(2))
        .timeout(Duration::from_secs(10))
        .build();
    let url = format!("{}/api/generate", host.trim_end_matches('/'));
    let body = serde_json::json!({ "model": model, "keep_alive": 0 });
    let _ = agent
        .post(&url)
        .set("Content-Type", "application/json")
        .send_string(&body.to_string());
}

/// Quita los bloques `<think>…</think>` (y uno abierto sin cerrar al final) de una respuesta.
pub fn strip_think_blocks(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    loop {
        match rest.find("<think>") {
            None => {
                out.push_str(rest);
                break;
            }
            Some(a) => {
                out.push_str(&rest[..a]);
                match rest[a..].find("</think>") {
                    Some(b) => rest = &rest[a + b + "</think>".len()..],
                    None => break,
                }
            }
        }
    }
    out.trim().to_owned()
}

fn chat_body(
    model: &str,
    messages: &[(&'static str, String)],
    opts: Opts,
    stream: bool,
) -> serde_json::Value {
    serde_json::json!({
        "model": model,
        "stream": stream,
        // qwen3 y similares: nunca modo razonamiento (lento y gasta tokens). Los modelos sin
        // razonamiento ignoran `think: false`.
        "think": false,
        "keep_alive": "10m",
        "options": {
            "num_ctx": opts.num_ctx,
            "temperature": opts.temperature,
            "num_predict": opts.num_predict
        },
        "messages": messages
            .iter()
            .map(|(r, c)| serde_json::json!({ "role": r, "content": c }))
            .collect::<Vec<_>>(),
    })
}

fn message_text(v: &serde_json::Value) -> Option<String> {
    let c = v
        .pointer("/message/content")
        .and_then(|c| c.as_str())
        .or_else(|| v.get("response").and_then(|c| c.as_str()))?;
    if c.trim().is_empty() {
        None
    } else {
        Some(c.to_owned())
    }
}

fn message_thinking(v: &serde_json::Value) -> Option<&str> {
    v.pointer("/message/thinking")
        .and_then(|c| c.as_str())
        .or_else(|| v.get("thinking").and_then(|c| c.as_str()))
        .filter(|c| !c.is_empty())
}

/// Envía los trozos al canal; `false` si ya nadie escucha.
fn emit(ctx: Option<&Context>, tx: &mpsc::Sender<Event>, parts: Vec<(bool, String)>) -> bool {
    for (think, t) in parts {
        let ev = if think {
            Event::Thinking(t)
        } else {
            Event::Token(t)
        };
        if tx.send(ev).is_err() {
            return false;
        }
    }
    if let Some(c) = ctx {
        c.request_repaint();
    }
    true
}

fn log_empty(v: &serde_json::Value) {
    eprintln!(
        "[ai] Ollama devolvió respuesta vacía: done_reason={:?} prompt_eval_count={:?} eval_count={:?}",
        v.get("done_reason").and_then(|d| d.as_str()),
        v.get("prompt_eval_count").and_then(|d| d.as_u64()),
        v.get("eval_count").and_then(|d| d.as_u64()),
    );
}

fn run_chat(
    ctx: Option<&Context>,
    host: &str,
    model: &str,
    messages: &[(&'static str, String)],
    cancel: &AtomicBool,
    tx: &mpsc::Sender<Event>,
    opts: Opts,
) -> Result<(), String> {
    let body = chat_body(model, messages, opts, true);
    // `timeout_read` es por lectura: cuenta desde el último dato recibido, no desde el inicio.
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(3))
        .timeout_read(Duration::from_secs(120))
        .build();
    let url = format!("{}/api/chat", host.trim_end_matches('/'));
    let resp = agent
        .post(&url)
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
        .map_err(|e| map_err(host, model, e))?;
    let mut reader = BufReader::new(resp.into_reader());
    let mut line = String::new();
    let mut split = ThinkSplitter::default();
    let mut got_any = false;
    let mut got_answer = false;
    let mut last = serde_json::Value::Null;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(());
        }
        line.clear();
        let n = reader
            .read_line(&mut line)
            .map_err(|e| format!("Se cortó la conexión con Ollama: {e}"))?;
        if n == 0 {
            break;
        }
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let Ok(v) = serde_json::from_str::<serde_json::Value>(t) else {
            continue;
        };
        if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
            return Err(e.to_owned());
        }
        if let Some(th) = message_thinking(&v) {
            got_any = true;
            if !emit(ctx, tx, vec![(true, th.to_owned())]) {
                return Ok(());
            }
        }
        if let Some(c) = message_text(&v) {
            got_any = true;
            let parts = split.feed(&c);
            got_answer |= parts.iter().any(|(th, s)| !*th && !s.trim().is_empty());
            if !emit(ctx, tx, parts) {
                return Ok(());
            }
        }
        if v.get("done").and_then(|d| d.as_bool()).unwrap_or(false) {
            last = v;
            break;
        }
    }
    let rest = split.flush();
    got_answer |= rest.iter().any(|(th, s)| !*th && !s.trim().is_empty());
    if !emit(ctx, tx, rest) {
        return Ok(());
    }
    if got_answer || got_any || cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    log_empty(&last);
    // El stream terminó sin nada (p. ej. el último NDJSON viene sin content).
    // Releemos sin stream, aceptando `message.content` o `response`.
    run_chat_non_stream(ctx, host, model, messages, cancel, tx, opts, &agent, &url)
}

fn run_chat_non_stream(
    ctx: Option<&Context>,
    host: &str,
    model: &str,
    messages: &[(&'static str, String)],
    cancel: &AtomicBool,
    tx: &mpsc::Sender<Event>,
    opts: Opts,
    agent: &ureq::Agent,
    url: &str,
) -> Result<(), String> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    let body = chat_body(model, messages, opts, false);
    let resp = agent
        .post(url)
        .set("Content-Type", "application/json")
        .send_string(&body.to_string())
        .map_err(|e| map_err(host, model, e))?;
    if cancel.load(Ordering::Relaxed) {
        return Ok(());
    }
    let v: serde_json::Value = serde_json::from_reader(resp.into_reader())
        .map_err(|e| format!("Respuesta inválida de Ollama: {e}"))?;
    if let Some(e) = v.get("error").and_then(|e| e.as_str()) {
        return Err(e.to_owned());
    }
    let mut parts = Vec::new();
    if let Some(th) = message_thinking(&v) {
        parts.push((true, th.to_owned()));
    }
    let mut split = ThinkSplitter::default();
    if let Some(c) = message_text(&v) {
        parts.extend(split.feed(&c));
        parts.extend(split.flush());
    } else {
        log_empty(&v);
    }
    emit(ctx, tx, parts);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(chunks: &[&str]) -> (String, String) {
        let mut sp = ThinkSplitter::default();
        let (mut ans, mut th) = (String::new(), String::new());
        let mut all = Vec::new();
        for c in chunks {
            all.extend(sp.feed(c));
        }
        all.extend(sp.flush());
        for (t, s) in all {
            if t {
                th.push_str(&s);
            } else {
                ans.push_str(&s);
            }
        }
        (ans, th)
    }

    #[test]
    fn splits_think_blocks_even_when_tags_are_split() {
        let (a, t) = run(&["<thi", "nk>razono", " algo</th", "ink>Hola ", "mundo"]);
        assert_eq!(t, "razono algo");
        assert_eq!(a, "Hola mundo");
        let (a, t) = run(&["sin etiquetas con < y ñ"]);
        assert_eq!(a, "sin etiquetas con < y ñ");
        assert!(t.is_empty());
        let (a, t) = run(&["<think>nunca cierra"]);
        assert!(a.is_empty());
        assert_eq!(t, "nunca cierra");
    }

    #[test]
    fn story_text_is_never_thinking() {
        // Párrafo de la historia (pensamiento interno del personaje): jamás es «Pensamiento».
        let p = "Hipótesis. Es lo único que tiene. Que los paneles sencillos sean un cifrado básico... Cada idea se rompe antes de terminar.";
        let chars: Vec<char> = p.chars().collect();
        let chunks: Vec<String> = chars.chunks(7).map(|c| c.iter().collect()).collect();
        let refs: Vec<&str> = chunks.iter().map(|s| s.as_str()).collect();
        let (a, t) = run(&refs);
        assert_eq!(a, p);
        assert!(t.is_empty());
        // Un `<think>` literal después de texto de respuesta tampoco es razonamiento.
        let (a, t) = run(&["Escena: ", "<think>", "no es pensamiento</think> fin"]);
        assert!(t.is_empty());
        assert_eq!(a, "Escena: <think>no es pensamiento</think> fin");
        // Razonamiento real al inicio + historia en la respuesta.
        let (a, t) = run(&["<think>pienso", "</think>", p]);
        assert_eq!(a, p);
        assert_eq!(t, "pienso");
    }
}

#[cfg(test)]
mod think_tests {
    use super::*;

    #[test]
    fn strips_think_blocks_and_requests_no_thinking() {
        assert_eq!(strip_think_blocks("<think>\n\n</think>\n\nHola"), "Hola");
        assert_eq!(strip_think_blocks("a<think>x</think>b<think>y</think>c"), "abc");
        assert_eq!(strip_think_blocks("Hola <think>sin cerrar"), "Hola");
        assert_eq!(strip_think_blocks("sin etiquetas"), "sin etiquetas");
        let body = chat_body(
            "qwen3:8b",
            &[("user", "hola".to_owned())],
            Opts { num_ctx: 4096, num_predict: 10, temperature: 0.2 },
            false,
        );
        assert_eq!(body["think"], serde_json::json!(false));
        assert_eq!(body["options"]["num_ctx"], 4096);
    }
}

#[cfg(test)]
mod qwen3_chat_tests {
    use super::*;

    #[test]
    fn qwen3_is_listed_and_chat_never_shows_its_thinking() {
        assert!(is_text_model("qwen3:8b"));
        assert!(!is_text_model("qwen3-vl:8b"));
        // elegir el modelo no lo cambia solo: pick_default sigue prefiriendo qwen2.5:7b
        let models = vec!["qwen3:8b".to_owned(), "qwen2.5:7b".to_owned()];
        assert_eq!(pick_default(&models).as_deref(), Some("qwen2.5:7b"));
        for stream in [true, false] {
            let b = chat_body(
                "qwen3:8b",
                &[("user", "hola".to_owned())],
                Opts { num_ctx: 16384, num_predict: 1200, temperature: 0.7 },
                stream,
            );
            assert_eq!(b["think"], serde_json::json!(false));
        }
        // un modelo que ignora think:false y escribe <think> en el contenido
        let mut sp = ThinkSplitter::default();
        let mut all = sp.feed("<think>\nrazono mucho\n</think>\n\nPARRAFO: 1\nNUEVO:\nHola");
        all.extend(sp.flush());
        let ans: String = all.iter().filter(|(t, _)| !*t).map(|(_, s)| s.as_str()).collect();
        let th: String = all.iter().filter(|(t, _)| *t).map(|(_, s)| s.as_str()).collect();
        assert!(ans.trim_start().starts_with("PARRAFO: 1"), "{ans:?}");
        assert!(!ans.contains("razono") && th.contains("razono"));
        assert_eq!(strip_think_blocks("<think>x</think>\nHola"), "Hola");
    }
}
