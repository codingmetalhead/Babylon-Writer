//! Servidor MCP local (solo escritorio).
//!
//! Permite que un agente externo (Cursor, Cline, Claude Code, etc.) se conecte
//! por MCP a Babylon y lea el proyecto abierto. El servidor escucha únicamente
//! en `127.0.0.1` y es de solo lectura: expone el proyecto como herramientas y
//! recursos, pero nunca modifica el documento.
//!
//! Transporte: Streamable HTTP sobre `POST http://127.0.0.1:<puerto>/mcp`.
//! La interfaz (hilo de egui) procesa las llamadas en `pump`, así el agente ve
//! siempre el estado actual del proyecto sin copias ni serializaciones caras.

use crate::{
    document::Document,
    settings::{ViewSettings, WorkbenchSection},
};
use eframe::egui::Context;
use serde_json::{json, Value};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, OnceLock,
    },
    thread,
    time::Duration,
};

/// Tiempo máximo que un pedido espera a que la interfaz lo resuelva.
const UI_TIMEOUT: Duration = Duration::from_secs(30);

type RpcResult = Result<Value, (i64, String)>;

struct Pending {
    method: String,
    params: Value,
    reply: mpsc::Sender<RpcResult>,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Vec<Pending>>,
    /// Contexto de egui, para despertar la interfaz cuando llega un pedido MCP.
    ctx: Mutex<Option<Context>>,
}

impl Shared {
    fn wake(&self) {
        if let Some(ctx) = self
            .ctx
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_ref()
        {
            ctx.request_repaint();
        }
    }
}

struct Running {
    port: u16,
    shared: Arc<Shared>,
    stop: Arc<AtomicBool>,
}

impl Drop for Running {
    fn drop(&mut self) {
        // El hilo de aceptación mira esta bandera cada 50 ms y termina solo.
        self.stop.store(true, Ordering::Relaxed);
    }
}

static SERVER: OnceLock<Mutex<Option<Running>>> = OnceLock::new();
static LAST_ERROR: OnceLock<Mutex<Option<(u16, String)>>> = OnceLock::new();

fn servers() -> &'static Mutex<Option<Running>> {
    SERVER.get_or_init(|| Mutex::new(None))
}

fn last_error() -> &'static Mutex<Option<(u16, String)>> {
    LAST_ERROR.get_or_init(|| Mutex::new(None))
}

/// Estado que muestra la interfaz.
#[derive(Clone, PartialEq, Eq)]
pub enum Status {
    Stopped,
    Running { port: u16 },
    Error(String),
}

/// Ajusta el servidor al estado pedido. Se llama una vez por frame.
pub fn ensure(enabled: bool, port: u16) -> Status {
    let mut guard = servers().lock().unwrap_or_else(|e| e.into_inner());
    if !enabled {
        if guard.is_some() {
            *guard = None;
        }
        *last_error().lock().unwrap_or_else(|e| e.into_inner()) = None;
        return Status::Stopped;
    }
    if guard.as_ref().is_some_and(|r| r.port == port) {
        return Status::Running { port };
    }
    // Cambió el puerto o estaba apagado: cerrar lo anterior.
    *guard = None;

    if let Some((err_port, err)) = last_error()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        if *err_port == port {
            return Status::Error(err.clone());
        }
    }

    match start(port) {
        Ok(running) => {
            *guard = Some(running);
            *last_error().lock().unwrap_or_else(|e| e.into_inner()) = None;
            Status::Running { port }
        }
        Err(e) => {
            *last_error().lock().unwrap_or_else(|e| e.into_inner()) = Some((port, e.clone()));
            Status::Error(e)
        }
    }
}

/// Fuerza un nuevo intento (botón «Reintentar» o cambio de puerto).
pub fn retry() {
    *servers().lock().unwrap_or_else(|e| e.into_inner()) = None;
    *last_error().lock().unwrap_or_else(|e| e.into_inner()) = None;
}

pub fn status() -> Status {
    let guard = servers().lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = guard.as_ref() {
        return Status::Running { port: r.port };
    }
    drop(guard);
    if let Some((_, err)) = last_error()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
    {
        return Status::Error(err.clone());
    }
    Status::Stopped
}

fn start(port: u16) -> Result<Running, String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("No se pudo abrir el puerto {port}: {e}"))?;
    let port = listener
        .local_addr()
        .map(|addr| addr.port())
        .unwrap_or(port);
    listener
        .set_nonblocking(true)
        .map_err(|e| format!("No se pudo preparar el puerto {port}: {e}"))?;
    let shared = Arc::new(Shared::default());
    let stop = Arc::new(AtomicBool::new(false));
    let shared2 = shared.clone();
    let stop2 = stop.clone();
    thread::Builder::new()
        .name("babylon-mcp".into())
        .spawn(move || accept_loop(listener, shared2, stop2))
        .map_err(|e| format!("No se pudo iniciar el hilo MCP: {e}"))?;
    Ok(Running {
        port,
        shared,
        stop,
    })
}

fn accept_loop(listener: TcpListener, shared: Arc<Shared>, stop: Arc<AtomicBool>) {
    while !stop.load(Ordering::Relaxed) {
        match listener.accept() {
            Ok((stream, _)) => {
                let shared = shared.clone();
                let _ = thread::Builder::new()
                    .name("babylon-mcp-conn".into())
                    .spawn(move || handle_conn(stream, shared));
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(50));
            }
            Err(_) => break,
        }
    }
}

/// Procesa los pedidos pendientes con el estado vivo del proyecto.
pub fn pump(ctx: &Context, view: &ViewSettings, doc: &Document) {
    let shared = {
        let guard = servers().lock().unwrap_or_else(|e| e.into_inner());
        match guard.as_ref() {
            Some(r) => r.shared.clone(),
            None => return,
        }
    };
    *shared.ctx.lock().unwrap_or_else(|e| e.into_inner()) = Some(ctx.clone());
    let pending: Vec<Pending> = {
        let mut queue = shared.queue.lock().unwrap_or_else(|e| e.into_inner());
        queue.drain(..).collect()
    };
    for req in pending {
        let result = handle_ui(&req.method, &req.params, view, doc);
        let _ = req.reply.send(result);
    }
}

// ───────────────────────── HTTP ─────────────────────────

fn handle_conn(mut stream: TcpStream, shared: Arc<Shared>) {
    // En Windows el socket aceptado hereda el modo no bloqueante del listener.
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(Duration::from_secs(20)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(20)));
    let (method, _path, body) = match read_http(&mut stream) {
        Ok(v) => v,
        Err(_) => return,
    };

    let (status, payload) = match method.as_str() {
        "OPTIONS" => (204, String::new()),
        "POST" => handle_post(&body, &shared),
        "GET" | "HEAD" => (
            405,
            json!({
                "error": "Este servidor MCP usa Streamable HTTP. Enviá POST a /mcp."
            })
            .to_string(),
        ),
        _ => (405, json!({ "error": "Método no permitido" }).to_string()),
    };
    write_http(&mut stream, status, &payload);
}

fn read_http(stream: &mut TcpStream) -> Result<(String, String, Vec<u8>), String> {
    // Leemos las cabeceras byte a byte para no perder el cuerpo en un BufReader:
    // con `Expect: 100-continue` hay que responder antes de recibir el cuerpo.
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while head.len() < 64 * 1024 {
        let n = stream.read(&mut byte).map_err(|e| e.to_string())?;
        if n == 0 {
            return Err("conexión cerrada".into());
        }
        head.push(byte[0]);
        if head.ends_with(b"\r\n\r\n") || head.ends_with(b"\n\n") {
            break;
        }
    }

    let text = String::from_utf8_lossy(&head);
    let mut lines = text.lines();
    let request_line = lines.next().unwrap_or("");
    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or("").to_ascii_uppercase();
    let path = parts.next().unwrap_or("/").to_owned();

    let mut content_length = 0usize;
    let mut expect_continue = false;
    for line in lines {
        if let Some((key, value)) = line.split_once(':') {
            if key.eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().unwrap_or(0);
            }
            if key.eq_ignore_ascii_case("expect")
                && value.to_ascii_lowercase().contains("100-continue")
            {
                expect_continue = true;
            }
        }
    }

    if expect_continue {
        // PowerShell y otros clientes esperan esta respuesta antes de enviar el cuerpo.
        stream
            .write_all(b"HTTP/1.1 100 Continue\r\n\r\n")
            .map_err(|e| e.to_string())?;
        stream.flush().map_err(|e| e.to_string())?;
    }

    // Los pedidos MCP son pequeños; 8 MB es un techo de seguridad.
    let len = content_length.min(8 * 1024 * 1024);
    let mut body = vec![0u8; len];
    if len > 0 {
        stream.read_exact(&mut body).map_err(|e| e.to_string())?;
    }
    Ok((method, path, body))
}

fn write_http(stream: &mut TcpStream, status: u16, body: &str) {
    let reason = match status {
        200 => "OK",
        202 => "Accepted",
        204 => "No Content",
        400 => "Bad Request",
        405 => "Method Not Allowed",
        _ => "Internal Server Error",
    };
    let head = format!(
        "HTTP/1.1 {status} {reason}\r\n\
         Content-Type: application/json; charset=utf-8\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         Access-Control-Allow-Origin: *\r\n\
         Access-Control-Allow-Methods: POST, GET, OPTIONS\r\n\
         Access-Control-Allow-Headers: Content-Type, Accept, Mcp-Session-Id\r\n\
         Cache-Control: no-store\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
    let _ = stream.flush();
}

fn handle_post(body: &[u8], shared: &Shared) -> (u16, String) {
    let parsed: Value = match serde_json::from_slice(body) {
        Ok(v) => v,
        Err(e) => {
            return (
                400,
                rpc_error(Value::Null, -32700, &format!("JSON inválido: {e}")).to_string(),
            );
        }
    };

    let responses = match parsed {
        Value::Array(items) => items
            .into_iter()
            .filter_map(|item| process_one(item, shared))
            .collect::<Vec<_>>(),
        other => process_one(other, shared).into_iter().collect(),
    };

    if responses.is_empty() {
        // Solo notificaciones: MCP espera 202 sin cuerpo.
        return (202, String::new());
    }
    let payload = if responses.len() == 1 {
        responses[0].to_string()
    } else {
        Value::Array(responses).to_string()
    };
    (200, payload)
}

fn process_one(message: Value, shared: &Shared) -> Option<Value> {
    let id = message.get("id").cloned();
    let method = message
        .get("method")
        .and_then(|m| m.as_str())
        .unwrap_or("")
        .to_owned();
    let params = message.get("params").cloned().unwrap_or(Value::Null);

    // Notificación: no lleva `id` y no se responde.
    let Some(id) = id else {
        return None;
    };
    if method.is_empty() {
        return Some(rpc_error(id, -32600, "Pedido inválido: falta method"));
    }

    if let Some(result) = direct_method(&method, &params) {
        return Some(match result {
            Ok(value) => rpc_ok(id, value),
            Err((code, msg)) => rpc_error(id, code, &msg),
        });
    }

    let (tx, rx) = mpsc::channel();
    shared
        .queue
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Pending {
            method: method.clone(),
            params,
            reply: tx,
        });
    // Sin esto, la interfaz puede estar inactiva y el pedido esperaría hasta el timeout.
    shared.wake();
    Some(match rx.recv_timeout(UI_TIMEOUT) {
        Ok(Ok(value)) => rpc_ok(id, value),
        Ok(Err((code, msg))) => rpc_error(id, code, &msg),
        Err(_) => rpc_error(
            id,
            -32603,
            "Babylon no respondió. ¿La ventana está abierta con un proyecto?",
        ),
    })
}

fn direct_method(method: &str, params: &Value) -> Option<RpcResult> {
    match method {
        "initialize" => {
            let requested = params
                .get("protocolVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("2025-06-18");
            let version = match requested {
                "2024-11-05" | "2025-03-26" | "2025-06-18" => requested,
                _ => "2025-06-18",
            };
            Some(Ok(json!({
                "protocolVersion": version,
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false }
                },
                "serverInfo": {
                    "name": "babylon-writer",
                    "version": env!("CARGO_PKG_VERSION")
                },
                "instructions": "Acceso de solo lectura al proyecto abierto en Babylon Writer. Usá babylon_project_info para orientarte y babylon_read_document para leer."
            })))
        }
        "ping" => Some(Ok(json!({}))),
        "tools/list" => Some(Ok(json!({ "tools": tool_defs() }))),
        "prompts/list" => Some(Ok(json!({ "prompts": [] }))),
        "resources/templates/list" => Some(Ok(json!({ "resourceTemplates": [] }))),
        "logging/setLevel" => Some(Ok(json!({}))),
        _ => None,
    }
}

fn rpc_ok(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn rpc_error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

// ───────────────────────── MCP: interfaz con la app ─────────────────────────

fn handle_ui(method: &str, params: &Value, view: &ViewSettings, doc: &Document) -> RpcResult {
    match method {
        "tools/call" => {
            let name = params
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or((-32602, "Falta el nombre de la herramienta".to_owned()))?;
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match call_tool(name, &args, view, doc) {
                Ok(value) => {
                    let text = serde_json::to_string_pretty(&value)
                        .unwrap_or_else(|_| value.to_string());
                    Ok(json!({
                        "content": [{ "type": "text", "text": text }],
                        "isError": false
                    }))
                }
                Err((code, msg)) => Ok(json!({
                    "content": [{ "type": "text", "text": format!("Error: {msg}") }],
                    "isError": true,
                    "_meta": { "code": code }
                })),
            }
        }
        "resources/list" => Ok(resources_list(view)),
        "resources/read" => {
            let uri = params
                .get("uri")
                .and_then(|v| v.as_str())
                .ok_or((-32602, "Falta uri".to_owned()))?;
            let (text, mime) = read_resource(uri, view, doc)?;
            Ok(json!({
                "contents": [{ "uri": uri, "mimeType": mime, "text": text }]
            }))
        }
        _ => Err((-32601, format!("Método no soportado: {method}"))),
    }
}

fn tool_defs() -> Value {
    let section_schema = json!({
        "type": "string",
        "enum": ["story", "characters", "worldbuilding", "drafts", "outline", "notes", "resources"],
        "description": "Categoría del workbench. Historia, personajes, mundo, borradores, esquema, notas o recursos."
    });
    json!([
        {
            "name": "babylon_project_info",
            "description": "Datos generales del proyecto abierto: nombre, ruta, idioma, cantidad de documentos, pestañas abiertas y metadatos del libro.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "babylon_list_documents",
            "description": "Lista los documentos del proyecto (título, categoría, índice, estantería y cantidad de caracteres). Empezá por acá para saber qué hay.",
            "inputSchema": {
                "type": "object",
                "properties": { "section": section_schema },
                "additionalProperties": false
            }
        },
        {
            "name": "babylon_read_document",
            "description": "Devuelve el texto completo de un documento del proyecto. Usá el índice que devuelve babylon_list_documents.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "section": section_schema,
                    "index": { "type": "integer", "minimum": 0 }
                },
                "required": ["section", "index"],
                "additionalProperties": false
            }
        },
        {
            "name": "babylon_active_document",
            "description": "Texto que el autor tiene abierto ahora mismo, tal como está en el editor (incluye cambios sin guardar).",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        },
        {
            "name": "babylon_search",
            "description": "Busca texto en todo el proyecto (o en una categoría) y devuelve coincidencias con contexto.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": { "type": "string" },
                    "section": section_schema,
                    "limit": { "type": "integer", "minimum": 1, "maximum": 200 }
                },
                "required": ["query"],
                "additionalProperties": false
            }
        },
        {
            "name": "babylon_book_metadata",
            "description": "Metadatos de publicación: autor, sinopsis, lema, editorial, año y portadas.",
            "inputSchema": { "type": "object", "properties": {}, "additionalProperties": false }
        }
    ])
}

fn call_tool(name: &str, args: &Value, view: &ViewSettings, doc: &Document) -> RpcResult {
    match name {
        "babylon_project_info" => Ok(project_info(view, doc)),
        "babylon_list_documents" => {
            let filter = args.get("section").and_then(|v| v.as_str()).and_then(parse_section);
            if args.get("section").is_some_and(|v| !v.is_null()) && filter.is_none() {
                return Err((-32602, "Categoría desconocida".into()));
            }
            Ok(list_documents(view, filter))
        }
        "babylon_read_document" => {
            let section = args
                .get("section")
                .and_then(|v| v.as_str())
                .and_then(parse_section)
                .ok_or((-32602, "Falta section o es inválida".to_owned()))?;
            let index = args
                .get("index")
                .and_then(|v| v.as_u64())
                .ok_or((-32602, "Falta index".to_owned()))? as usize;
            let (title, text) = read_doc(view, doc, section, index)?;
            Ok(json!({
                "section": section_key(section),
                "index": index,
                "title": title,
                "chars": text.chars().count(),
                "text": text
            }))
        }
        "babylon_active_document" => Ok(active_document(view, doc)),
        "babylon_search" => {
            let query = args
                .get("query")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|q| !q.is_empty())
                .ok_or((-32602, "Falta query".to_owned()))?;
            let filter = args.get("section").and_then(|v| v.as_str()).and_then(parse_section);
            let limit = args
                .get("limit")
                .and_then(|v| v.as_u64())
                .unwrap_or(50)
                .clamp(1, 200) as usize;
            Ok(search(view, doc, query, filter, limit))
        }
        "babylon_book_metadata" => Ok(book_metadata(view)),
        _ => Err((-32602, format!("Herramienta desconocida: {name}"))),
    }
}

// ───────────────────────── datos del proyecto ─────────────────────────

fn all_sections() -> [WorkbenchSection; 7] {
    [
        WorkbenchSection::Story,
        WorkbenchSection::Characters,
        WorkbenchSection::Worldbuilding,
        WorkbenchSection::Drafts,
        WorkbenchSection::Outline,
        WorkbenchSection::Notes,
        WorkbenchSection::Resources,
    ]
}

fn section_key(section: WorkbenchSection) -> &'static str {
    match section {
        WorkbenchSection::Story => "story",
        WorkbenchSection::Characters => "characters",
        WorkbenchSection::Worldbuilding => "worldbuilding",
        WorkbenchSection::Drafts => "drafts",
        WorkbenchSection::Outline => "outline",
        WorkbenchSection::Notes => "notes",
        WorkbenchSection::Resources => "resources",
    }
}

fn parse_section(raw: &str) -> Option<WorkbenchSection> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "story" | "historia" | "chapters" | "capitulos" | "capítulos" => {
            Some(WorkbenchSection::Story)
        }
        "characters" | "personajes" | "personagens" => Some(WorkbenchSection::Characters),
        "worldbuilding" | "world" | "mundo" => Some(WorkbenchSection::Worldbuilding),
        "drafts" | "borradores" | "rascunhos" => Some(WorkbenchSection::Drafts),
        "outline" | "esquema" | "estructura" => Some(WorkbenchSection::Outline),
        "notes" | "notas" => Some(WorkbenchSection::Notes),
        "resources" | "recursos" | "arquivos" => Some(WorkbenchSection::Resources),
        _ => None,
    }
}

fn section_counts(view: &ViewSettings) -> Value {
    let mut map = serde_json::Map::new();
    for section in all_sections() {
        map.insert(
            section_key(section).to_owned(),
            json!(view.section_len(section)),
        );
    }
    Value::Object(map)
}

fn project_info(view: &ViewSettings, doc: &Document) -> Value {
    let open_tabs = view
        .open_tabs
        .iter()
        .filter_map(|tab| {
            let (title, _) = meta(view, tab.section, tab.index)?;
            Some(json!({
                "section": section_key(tab.section),
                "index": tab.index,
                "title": title
            }))
        })
        .collect::<Vec<_>>();

    json!({
        "name": doc.title(),
        "path": doc.path.as_ref().map(|p| p.display().to_string()),
        "language": format!("{:?}", view.language),
        "dirty": doc.dirty,
        "counts": section_counts(view),
        "open_tabs": open_tabs,
        "active": active_ref(view),
        "book": book_metadata(view)
    })
}

fn active_ref(view: &ViewSettings) -> Value {
    match (view.active_section, view.active_index) {
        (Some(section), Some(index)) => {
            let title = meta(view, section, index)
                .map(|(t, _)| t)
                .unwrap_or_default();
            json!({
                "section": section_key(section),
                "index": index,
                "title": title
            })
        }
        _ => Value::Null,
    }
}

fn active_document(view: &ViewSettings, doc: &Document) -> Value {
    match (view.active_section, view.active_index) {
        (Some(section), Some(index)) => {
            let title = meta(view, section, index)
                .map(|(t, _)| t)
                .unwrap_or_else(|| doc.title());
            json!({
                "section": section_key(section),
                "index": index,
                "title": title,
                "chars": doc.text.chars().count(),
                "text": doc.text
            })
        }
        _ => json!({
            "section": null,
            "index": null,
            "title": doc.title(),
            "chars": doc.text.chars().count(),
            "text": doc.text
        }),
    }
}

fn book_metadata(view: &ViewSettings) -> Value {
    json!({
        "author": view.book_author,
        "synopsis": view.book_synopsis,
        "tagline": view.book_tagline,
        "publisher": view.book_publisher,
        "year": view.book_year,
        "cover": view.book_cover,
        "back_cover": view.book_back_cover
    })
}

/// Título y estantería de un documento.
fn meta(view: &ViewSettings, section: WorkbenchSection, index: usize) -> Option<(String, Option<String>)> {
    match section {
        WorkbenchSection::Story => view
            .chapters
            .get(index)
            .map(|c| (c.title.clone(), c.shelf.clone())),
        WorkbenchSection::Resources => view
            .resources
            .get(index)
            .map(|r| (r.title.clone(), r.shelf.clone())),
        _ => view
            .entry(section, index)
            .map(|e| (e.title.clone(), e.shelf.clone())),
    }
}

fn list_documents(view: &ViewSettings, filter: Option<WorkbenchSection>) -> Value {
    let mut documents = Vec::new();
    for section in all_sections() {
        if filter.is_some_and(|f| f != section) {
            continue;
        }
        for index in 0..view.section_len(section) {
            let Some((title, shelf)) = meta(view, section, index) else {
                continue;
            };
            let mut entry = json!({
                "section": section_key(section),
                "index": index,
                "title": title,
                "shelf": shelf,
                "uri": format!("babylon://{}/{}", section_key(section), index)
            });
            if section == WorkbenchSection::Resources {
                if let Some(resource) = view.resources.get(index) {
                    entry["file"] = json!(resource.file_name);
                    entry["kind"] = json!(if resource.is_image { "image" } else { "file" });
                }
            } else {
                let chars = text_of(view, section, index)
                    .map(|text| text.chars().count())
                    .unwrap_or(0);
                entry["chars"] = json!(chars);
            }
            documents.push(entry);
        }
    }
    json!({ "count": documents.len(), "documents": documents })
}

/// Texto en memoria de un documento (no lee recursos del disco).
fn text_of(view: &ViewSettings, section: WorkbenchSection, index: usize) -> Option<String> {
    match section {
        WorkbenchSection::Story => view.chapters.get(index).map(|c| c.text.clone()),
        WorkbenchSection::Resources => None,
        _ => view.entry(section, index).map(|e| e.text.clone()),
    }
}

/// Lee un documento. Para recursos de texto lee el archivo del disco.
fn read_doc(
    view: &ViewSettings,
    doc: &Document,
    section: WorkbenchSection,
    index: usize,
) -> Result<(String, String), (i64, String)> {
    let missing = || (-32602, "Documento no encontrado".to_owned());
    match section {
        WorkbenchSection::Story => view
            .chapters
            .get(index)
            .map(|c| (c.title.clone(), c.text.clone()))
            .ok_or_else(missing),
        WorkbenchSection::Resources => {
            let resource = view.resources.get(index).ok_or_else(missing)?;
            if resource.is_image {
                return Ok((
                    resource.title.clone(),
                    format!("[imagen: {}]", resource.file_name),
                ));
            }
            let path = doc.resources_dir().join(&resource.file_name);
            let too_big = std::fs::metadata(&path).map(|m| m.len() > 4 * 1024 * 1024);
            if too_big.unwrap_or(false) {
                return Ok((
                    resource.title.clone(),
                    format!("[archivo grande: {}]", resource.file_name),
                ));
            }
            let text = std::fs::read_to_string(&path).unwrap_or_else(|_| {
                format!("[no se pudo leer el archivo {}]", resource.file_name)
            });
            Ok((resource.title.clone(), text))
        }
        _ => view
            .entry(section, index)
            .map(|e| (e.title.clone(), e.text.clone()))
            .ok_or_else(missing),
    }
}

fn search(
    view: &ViewSettings,
    doc: &Document,
    query: &str,
    filter: Option<WorkbenchSection>,
    limit: usize,
) -> Value {
    let needle = query.to_lowercase();
    let mut matches = Vec::new();

    'outer: for section in all_sections() {
        if filter.is_some_and(|f| f != section) {
            continue;
        }
        for index in 0..view.section_len(section) {
            let Ok((title, text)) = read_doc(view, doc, section, index) else {
                continue;
            };
            let hay = text.to_lowercase();
            let mut from = 0;
            while let Some(pos) = hay[from..].find(&needle) {
                let start = from + pos;
                let end = start + needle.len();
                matches.push(json!({
                    "section": section_key(section),
                    "index": index,
                    "title": title,
                    "offset": start,
                    "context": snippet(&text, &hay, start, end)
                }));
                if matches.len() >= limit {
                    break 'outer;
                }
                from = end.max(start + 1);
                if from >= hay.len() {
                    break;
                }
            }
        }
    }

    json!({
        "query": query,
        "limit": limit,
        "count": matches.len(),
        "matches": matches
    })
}

fn snippet(text: &str, hay: &str, start: usize, end: usize) -> String {
    // `to_lowercase` puede cambiar longitudes en Unicode; en ese caso usamos el
    // texto en minúsculas para no cortar en un índice inválido.
    let src = if hay.len() == text.len() { text } else { hay };
    let a = floor_boundary(src, start.saturating_sub(80));
    let b = ceil_boundary(src, (end + 80).min(src.len()));
    let mut out = String::new();
    if a > 0 {
        out.push('…');
    }
    out.push_str(
        &src[a..b]
            .replace('\n', " ")
            .replace('\r', " ")
            .trim(),
    );
    if b < src.len() {
        out.push('…');
    }
    out
}

fn floor_boundary(s: &str, mut i: usize) -> usize {
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn ceil_boundary(s: &str, mut i: usize) -> usize {
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

// ───────────────────────── recursos MCP ─────────────────────────

fn resources_list(view: &ViewSettings) -> Value {
    let mut resources = vec![
        json!({
            "uri": "babylon://project",
            "name": "Proyecto abierto",
            "description": "Información general del proyecto",
            "mimeType": "application/json"
        }),
        json!({
            "uri": "babylon://book",
            "name": "Metadatos del libro",
            "description": "Autor, sinopsis, editorial y portadas",
            "mimeType": "application/json"
        }),
    ];
    for section in all_sections() {
        for index in 0..view.section_len(section) {
            let Some((title, _)) = meta(view, section, index) else {
                continue;
            };
            resources.push(json!({
                "uri": format!("babylon://{}/{}", section_key(section), index),
                "name": title,
                "description": format!("{} · índice {}", section_key(section), index),
                "mimeType": "text/plain"
            }));
        }
    }
    json!({ "resources": resources })
}

fn read_resource(uri: &str, view: &ViewSettings, doc: &Document) -> Result<(String, &'static str), (i64, String)> {
    let path = uri
        .strip_prefix("babylon://")
        .ok_or((-32602, format!("URI desconocida: {uri}")))?;
    match path {
        "project" => Ok((
            serde_json::to_string_pretty(&project_info(view, doc)).unwrap_or_default(),
            "application/json",
        )),
        "book" => Ok((
            serde_json::to_string_pretty(&book_metadata(view)).unwrap_or_default(),
            "application/json",
        )),
        other => {
            let (section, index) = other
                .rsplit_once('/')
                .ok_or((-32602, format!("URI desconocida: {uri}")))?;
            let section = parse_section(section)
                .ok_or((-32602, format!("Categoría desconocida en {uri}")))?;
            let index: usize = index
                .parse()
                .map_err(|_| (-32602, format!("Índice inválido en {uri}")))?;
            let (_, text) = read_doc(view, doc, section, index)?;

            // Envolvemos el texto con el título para que el agente sepa qué lee.
            let title = meta(view, section, index)
                .map(|(t, _)| t)
                .unwrap_or_default();
            Ok((format!("# {title}\n\n{text}"), "text/plain"))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parsea_categorias_en_espanol_e_ingles() {
        assert_eq!(parse_section("historia").map(section_key), Some("story"));
        assert_eq!(parse_section("Story").map(section_key), Some("story"));
        assert_eq!(
            parse_section("mundo").map(section_key),
            Some("worldbuilding")
        );
        assert_eq!(
            parse_section("recursos").map(section_key),
            Some("resources")
        );
        assert!(parse_section("otra").is_none());
    }

    #[test]
    fn recorta_contexto_sin_romper_utf8() {
        let text = "Hola mundo, esto es una prueba de contexto.";
        let hay = text.to_lowercase();
        let start = hay.find("prueba").unwrap();
        let out = snippet(text, &hay, start, start + "prueba".len());
        assert!(out.contains("prueba"));
    }

    #[test]
    fn el_servidor_no_responde_a_notificaciones() {
        let shared = Shared::default();
        let value = json!({ "jsonrpc": "2.0", "method": "notifications/initialized" });
        assert!(process_one(value, &shared).is_none());
    }

    #[test]
    fn initialize_y_tools_list_se_resuelven_sin_la_interfaz() {
        let shared = Shared::default();
        let init = process_one(
            json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": { "protocolVersion": "2025-03-26" }
            }),
            &shared,
        )
        .expect("respuesta");
        assert_eq!(init["result"]["protocolVersion"], "2025-03-26");
        assert_eq!(init["result"]["serverInfo"]["name"], "babylon-writer");

        let tools = process_one(
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            &shared,
        )
        .expect("respuesta");
        assert_eq!(tools["result"]["tools"].as_array().unwrap().len(), 6);
    }

    #[test]
    fn http_responde_initialize() {
        let running = start(0).expect("servidor MCP");
        let addr = format!("127.0.0.1:{}", running.port);
        let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#;
        let request = format!(
            "POST /mcp HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );

        let mut stream = TcpStream::connect(&addr).expect("conectar");
        stream.write_all(request.as_bytes()).expect("enviar");
        let mut response = String::new();
        stream.read_to_string(&mut response).expect("leer");

        assert!(response.contains("HTTP/1.1 200 OK"), "{response}");
        assert!(response.contains("\"serverInfo\""), "{response}");
        drop(running);
    }

    #[test]
    fn http_acepta_expect_continue() {
        let running = start(0).expect("servidor MCP");
        let addr = format!("127.0.0.1:{}", running.port);
        let body = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}"#;
        let head = format!(
            "POST /mcp HTTP/1.1\r\nHost: {addr}\r\nContent-Type: application/json\r\nExpect: 100-continue\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );

        let mut stream = TcpStream::connect(&addr).expect("conectar");
        stream.write_all(head.as_bytes()).expect("enviar cabeceras");
        let mut buf = [0u8; 256];
        let n = stream.read(&mut buf).expect("leer 100");
        let first = String::from_utf8_lossy(&buf[..n]).to_string();
        assert!(first.contains("100 Continue"), "{first}");

        stream.write_all(body.as_bytes()).expect("enviar cuerpo");
        let mut response = String::new();
        stream.read_to_string(&mut response).expect("leer");
        assert!(response.contains("HTTP/1.1 200 OK"), "{response}");
        drop(running);
    }
}
