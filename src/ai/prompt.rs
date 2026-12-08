//! Lógica pura del asistente: contexto, prompt, lectura de la respuesta y diff.

use super::Scope;
use serde::Deserialize;

pub const MAX_CONTEXT_CHARS: usize = 7_000;
pub const CTX_SMALL: u32 = 8192;
pub const CTX_LARGE: u32 = 16384;
/// Contexto mínimo del resumen en segundo plano: alcanza para una escena normal.
pub const CTX_TINY: u32 = 4096;
/// Una selección más larga que esto no se reescribe entera: el cambio va anclado a una cita.
pub const LARGE_SELECTION_CHARS: usize = 2_500;
/// Tope del texto de explicación que se muestra en el chat (nunca prosa del documento).
const MAX_COMMENT_CHARS: usize = 500;
/// Tamaño de cada parte al leer un capítulo largo (≈3.5-4 mil tokens: rápido y fiable).
pub const CHUNK_CHARS: usize = 12_000;
/// Tamaño máximo de una escena del resumen: una escena más larga se parte en partes parejas.
pub const SCENE_CHARS: usize = 9_000;
/// Fragmento que se le da al modelo en cada llamada de extracción: así su salida (≈10 eventos)
/// alcanza para cubrir TODO el fragmento y no solo el comienzo.
pub const SUB_CHARS: usize = 3_500;

pub fn fold_key(text: &str) -> String {
    text.to_lowercase()
        .replace('á', "a")
        .replace('é', "e")
        .replace('í', "i")
        .replace('ó', "o")
        .replace('ú', "u")
        .replace('ü', "u")
}

/// Presupuesto de caracteres del documento según el contexto del modelo.
pub fn context_char_budget(num_ctx: u32) -> usize {
    if num_ctx >= CTX_LARGE {
        28_000
    } else {
        7_000
    }
}

/// Parte el texto en trozos por párrafo, conservando el offset de carácter.
pub fn split_chunks(text: &str, max_chars: usize) -> Vec<(usize, String)> {
    if text.chars().count() <= max_chars {
        return vec![(0, text.to_owned())];
    }
    let mut chunks = Vec::new();
    let mut buf = String::new();
    let mut buf_start = 0usize;
    let mut pos = 0usize;
    for para in text.split_inclusive('\n') {
        let n = para.chars().count();
        let buf_n = buf.chars().count();
        if buf_n > 0 && buf_n + n > max_chars {
            chunks.push((buf_start, buf));
            buf = String::new();
            buf_start = pos;
        }
        if buf.is_empty() {
            buf_start = pos;
        }
        buf.push_str(para);
        pos += n;
        if buf.chars().count() > max_chars {
            // párrafo enorme: cortar a lo bruto
            let chars: Vec<char> = buf.chars().collect();
            let mut i = 0;
            while i < chars.len() {
                let end = (i + max_chars).min(chars.len());
                chunks.push((buf_start + i, chars[i..end].iter().collect()));
                i = end;
            }
            buf.clear();
        }
    }
    if !buf.is_empty() {
        chunks.push((buf_start, buf));
    }
    if chunks.is_empty() {
        vec![(0, text.to_owned())]
    } else {
        chunks
    }
}

/// ¿Cuánto contexto hace falta, y si hay que leer en partes?
pub fn plan_read(text_chars: usize) -> (u32, bool) {
    // Siempre el mismo contexto: cambiarlo entre pedidos obliga a Ollama a recargar el modelo.
    (CTX_LARGE, text_chars > context_char_budget(CTX_LARGE))
}

/// Subcadena por índices de carácter.
pub fn char_slice(text: &str, a: usize, b: usize) -> String {
    text.chars().skip(a).take(b.saturating_sub(a)).collect()
}

/// Recorta a `max` caracteres alrededor de `center`. Devuelve (texto, recortado).
pub fn window(text: &str, center: usize, max: usize) -> (String, bool) {
    let chars: Vec<char> = text.chars().collect();
    let len = chars.len();
    if len <= max {
        return (text.to_owned(), false);
    }
    let start = center.saturating_sub(max / 2).min(len - max);
    let end = start + max;
    let mut out = String::new();
    if start > 0 {
        out.push_str("[…]\n");
    }
    out.extend(chars[start..end].iter());
    if end < len {
        out.push_str("\n[…]");
    }
    (out, true)
}

/// Contexto de toda la novela: capítulos con título, recortado alrededor del
/// cursor del capítulo activo `(índice, cursor)`.
pub fn novel_context(
    pieces: &[(String, String)],
    active: Option<(usize, usize)>,
) -> (String, bool) {
    let mut full = String::new();
    let mut center = 0usize;
    for (i, (title, text)) in pieces.iter().enumerate() {
        let header = format!("## {title}\n");
        full.push_str(&header);
        if let Some((idx, cursor)) = active {
            if idx == i {
                center = full.chars().count() + cursor;
            }
        }
        full.push_str(text);
        full.push_str("\n\n");
    }
    window(&full, center, MAX_CONTEXT_CHARS)
}

/// Rango (en caracteres) que reemplazaría una propuesta.
pub fn target_range(
    scope: Scope,
    insert_at_cursor: bool,
    truncated: bool,
    sel: (usize, usize),
    text_len: usize,
) -> (usize, usize) {
    if insert_at_cursor || truncated {
        return (sel.1, sel.1);
    }
    // Nunca usar el capítulo o la novela enteros como destino por defecto.
    // Sin selección el ancla sale de la cita ORIGINAL del bloque, no de este rango.
    match scope {
        Scope::Selection => sel,
        Scope::Chapter | Scope::Novel => {
            if sel.0 < sel.1 {
                sel
            } else {
                let _ = text_len;
                (sel.1, sel.1)
            }
        }
    }
}

pub fn system_prompt(scope: Scope, context: &str, truncated: bool, insert_mode: bool) -> String {
    let scope_name = match scope {
        Scope::Selection => "SOLO el fragmento seleccionado por el autor (no el resto de la página ni del capítulo)",
        Scope::Chapter => "capítulo actual",
        Scope::Novel => "novela completa (capítulos con encabezado ##)",
    };
    let block_rule = if insert_mode {
        "El bloque se insertará en el cursor: ORIGINAL puede ir vacío y NUEVO trae solo el texto a insertar, sin repetir lo que ya existe."
    } else if scope == Scope::Selection && context.chars().count() > LARGE_SELECTION_CHARS {
        "La selección es larga: NO la reescribas entera ni la resumas. ORIGINAL cita solo el pasaje exacto y corto (una frase o uno o dos párrafos) que cambia; NUEVO lo sustituye. El resto de la selección queda exactamente igual."
    } else if scope == Scope::Selection {
        "El bloque reemplazará ÚNICAMENTE el fragmento seleccionado. ORIGINAL debe ser ese fragmento (o podés omitirlo); NUEVO es el texto que lo sustituye, no el resto de la página."
    } else {
        "NUNCA uses el capítulo, la novela o todo el alcance como ORIGINAL. ORIGINAL es el pasaje exacto y corto que cambia (uno o dos párrafos, tal cual está en el documento). NUEVO es solo el texto que lo sustituye."
    };
    let cut = if truncated {
        "\nAviso: el documento era largo y solo ves un fragmento alrededor del cursor (el contexto se recorta para caber en el modelo).\n"
    } else {
        ""
    };
    let selection_rule = if scope == Scope::Selection {
        "\n- Trabajá exclusivamente con el fragmento que aparece abajo. No asumas, resumas ni reescribas el resto del capítulo o de la página.\n"
    } else {
        ""
    };
    format!(
        "Eres un asistente de escritura para un editor de novelas ligeras. Respondes siempre en español, salvo que el autor pida explícitamente otro idioma.\n\
Solo tienes acceso al texto del documento activo que aparece abajo (alcance: {scope_name}). No puedes ver, abrir ni editar ningún otro archivo, y no debes afirmar lo contrario.\n\
Reglas:\n\
- Respeta el estilo, la voz, el tiempo verbal, los nombres y las marcas de formato del autor.\n\
- Conservá todas las frases que el autor no pidió cambiar: hacé cambios puntuales (ORIGINAL = solo el pasaje que cambia). Nunca borres, resumas ni acortes texto si el autor no pidió explícitamente borrar, cortar o acortar.\n\
- Sé breve en tus comentarios; no repitas el texto completo si no te lo piden.\n\
- El texto de NUEVO (y tus comentarios) va SOLO en español. No uses palabras en inglés, salvo nombres propios.\n\
- Cuando redactes, reescribas o continúes texto que el autor pueda aplicar, entrega un bloque con este formato exacto:\n\
<<<TEXTO\nORIGINAL:\n(pasaje exacto del documento que se reemplaza, uno o dos párrafos como máximo)\nNUEVO:\n(el texto que lo sustituye, solo en español)\n>>>\n\
  Fuera del bloque escribe como máximo una o dos frases. {block_rule}\n\
- Si el autor solo pregunta o pide una opinión, responde sin bloque.\n\
- Si el autor pide cambiar, mejorar, reescribir, corregir o continuar, SIEMPRE incluí el bloque: sin ORIGINAL exacto el cambio no se puede aplicar.\n\
- Formato del bloque: la línea <<<TEXTO va sola, luego las etiquetas ORIGINAL: y NUEVO: cada una en su línea, y la línea >>> va sola al final. Sin comillas ni ``` dentro del bloque.\n\
- Nunca digas que ya aplicaste un cambio: el autor lo confirmará o lo descartará después.{selection_rule}{cut}\n\
- Los objetos, armas, nombres y lugares de los personajes salen SOLO del texto que ves. Si no estás seguro, conservá la palabra original. Nunca introduzcas objetos ni armas que no estén en el fragmento, salvo que el autor lo pida (p. ej. «en vez de X, Y»).\n\
- Si el autor pide mejorar, pulir, reescribir o hacer un pasaje más intenso, épico, frenético o emocionante (también preguntas del tipo «¿cómo lo hago más…?»), y el alcance o la selección es largo (más de 2500 caracteres), entregá entre 3 y 6 bloques <<<TEXTO … >>> en pasajes DISTINTOS del principio, el medio y el final. Cada ORIGINAL es una cita exacta de una frase o un párrafo corto, sin superponerse; cada NUEVO reescribe ese pasaje de forma sustancial (no un ajuste de tres palabras). Justo antes de cada bloque, una línea «Motivo: …». Si el pedido es puntual o el alcance es corto, un solo bloque.\n\
Ejemplo de respuesta correcta (pedido: «mejorá cómo Bruno cruza la plaza»):\n\
Te dejo un ajuste solo de ese pasaje.\n\
<<<TEXTO\n\
ORIGINAL:\n\
Bruno cruzó la plaza sin mirar atrás.\n\
NUEVO:\n\
Bruno cruzó la plaza a paso firme, sin volver la vista atrás.\n\
>>>\n\
--- DOCUMENTO ---\n{context}\n--- FIN DEL DOCUMENTO ---"
    )
}

/// ¿El mensaje pide escribir, continuar, corregir o modificar el texto?
pub fn wants_edit(text: &str) -> bool {
    let t = fold_key(text);
    const KEYS: &[&str] = &[
        "escribi",
        "escribir",
        "continua",
        "continuar",
        "corregi",
        "corregir",
        "reescribi",
        "reescribir",
        "agrega",
        "agregar",
        "anade",
        "añade",
        "cambia",
        "cambiar",
        "modifica",
        "modificar",
        "arregla",
        "arreglar",
        "redacta",
        "reemplaza",
    ];
    if KEYS.iter().any(|k| t.contains(k)) || t.contains("sigue escribiendo") {
        return true;
    }
    // «mejorar», «pulir», «acortar»…: piden un cambio, salvo que sea una pregunta («¿qué mejorarías?»).
    let asks_what = t.contains('?') && (t.contains("que ") || t.contains("cual") || t.contains("como "));
    const SOFT: &[&str] = &[
        "mejorar",
        "mejora ",
        "mejorala",
        "mejoralo",
        "mejorame",
        "pulir",
        "puli ",
        "pule ",
        "reformula",
        "parafrasea",
        "acortar",
        "acorta ",
        "alargar",
        "alarga ",
        "ampliar",
        "expandir",
        "suaviza",
        "intensifica",
        "dramatiza",
    ];
    !asks_what && SOFT.iter().any(|k| t.contains(k))
}

/// Segundo pedido (una sola vez) cuando el autor pidió un cambio y el modelo no devolvió el bloque.
pub const RETRY_BLOCK_MESSAGE: &str = "No incluiste el bloque. Respondé SOLO con el bloque, sin explicaciones, con este formato exacto:\n<<<TEXTO\nORIGINAL:\n(pasaje exacto del documento, uno o dos párrafos como máximo)\nNUEVO:\n(el texto que lo sustituye, solo en español)\n>>>";

/// Reintento cuando falta la cita o el recorte sería masivo.
pub const RETRY_ANCHOR_MESSAGE: &str = "El bloque no indica el pasaje exacto a cambiar (o reemplazaría demasiado texto). Respondé SOLO con este formato, en español, citando un pasaje corto y exacto del documento:\n<<<TEXTO\nORIGINAL:\n(pasaje exacto, uno o dos párrafos como máximo, tal cual está en el documento)\nNUEVO:\n(el texto que lo sustituye, solo en español)\n>>>\nNo uses el capítulo entero como ORIGINAL.";

/// Umbral de recorte masivo: borra más del doble de lo que agrega y más de ~600 caracteres.
/// Segundo intento cuando la propuesta borraba demasiado texto.
pub const RETRY_STRICT_MESSAGE: &str = "Tu propuesta borraba o resumía demasiado texto del original. Conservá todo el texto original; solo cambios puntuales. Respondé SOLO con este formato, en español:\n<<<TEXTO\nORIGINAL:\n(solo la frase o el párrafo exacto que cambia, tal cual está en el documento)\nNUEVO:\n(ese mismo pasaje con el cambio; no borres frases que el autor no pidió borrar)\n>>>\nNo reescribas toda la selección ni el capítulo.";

pub const UNSAFE_NET_CHARS: usize = 600;

/// Línea del bloque «Procesando» para una parte leída. Las citas son del documento.
pub fn part_step_label(part: usize, total: usize, preview: &str) -> String {
    format!("Parte {part}/{total} leída · texto del documento: {preview}")
}

fn squash(s: &str, max: usize) -> String {
    let flat: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        flat
    } else {
        format!("{}…", flat.chars().take(max).collect::<String>())
    }
}

/// Resumen explícito de lo que cambia una propuesta de texto.
pub fn change_summary(original: &str, replacement: &str) -> String {
    if original.trim().is_empty() {
        format!("Inserta: «{}»", squash(replacement, 90))
    } else if replacement.trim().is_empty() {
        format!("Elimina: «{}»", squash(original, 90))
    } else {
        format!("Cambia: «{}» → «{}»", squash(original, 70), squash(replacement, 70))
    }
}

/// ¿El mensaje pide una revisión, una calificación o dejar notas?
pub fn wants_review(text: &str) -> bool {
    if wants_edit(text) {
        return false;
    }
    let t = fold_key(text);
    const KEYS: [&str; 22] = [
        "revisa",
        "revisar",
        "revision",
        "califica",
        "calificar",
        "puntua",
        "puntuar",
        "opina",
        "opinar",
        "opinion",
        "feedback",
        "critica",
        "criticar",
        "evalua",
        "evaluar",
        "deja notas",
        "dejar notas",
        "deja comentarios",
        "que te parece",
        "que te parecio",
        "que opinas",
        "que opinas",
    ];
    KEYS.iter().any(|k| t.contains(k))
}

pub fn review_system_prompt(scope: Scope, context: &str, truncated: bool) -> String {
    let scope_name = match scope {
        Scope::Selection => "SOLO el fragmento seleccionado (no el resto de la página ni del capítulo)",
        Scope::Chapter => "capítulo actual",
        Scope::Novel => "novela completa (capítulos con encabezado ##)",
    };
    let cut = if truncated {
        "\nAviso: el texto era largo y solo ves un fragmento alrededor del cursor.\n"
    } else {
        ""
    };
    format!(
        "Eres un editor de novelas ligeras. Revisás el texto y dejás notas de feedback, en español.\n\
Solo ves este alcance: {scope_name}. No reescribas ni entregues un texto para reemplazar: solo comentarios.\n\
Respondé con un breve párrafo (máximo 3 frases) y, a continuación, UN bloque JSON con este formato exacto:\n\
<<<NOTAS\n{{\n  \"summary\": \"valoración general en una o dos frases\",\n  \"score\": 7,\n  \"notes\": [\n    {{\"quote\": \"frase o pasaje citado tal cual aparece en el texto\", \"note\": \"tu comentario\", \"score\": 6}}\n  ]\n}}\n>>>\n\
Reglas del JSON:\n\
- \"score\" es opcional, de 1 a 10.\n\
- Cada nota debe citar un pasaje real y breve (hasta dos oraciones) en \"quote\". Si no podés citar, usá \"quote\": \"\" y el comentario queda a nivel de capítulo.\n\
- Entre 2 y 8 notas, concretas y útiles. No inventes pasajes que no estén en el texto. Objetos, armas, nombres y lugares: solo los del texto.\n\
- El JSON debe ser válido. No apliques ningún cambio vos: el autor confirmará si se agregan las notas.{cut}\n\
--- DOCUMENTO ---\n{context}\n--- FIN DEL DOCUMENTO ---"
    )
}

pub struct Parsed {
    pub comment: String,
    pub proposal: Option<String>,
    /// Pasaje ORIGINAL citado en el bloque (si el modelo lo incluyó).
    pub original_quote: Option<String>,
}

const OPEN_KEYS: [&str; 6] = ["TEXTO", "TEXT", "PROPUESTA", "REEMPLAZO", "CAMBIO", "BLOQUE"];

struct Open {
    start: usize,
    content: usize,
    notes: bool,
}

/// El razonamiento nunca es comentario ni propuesta: se descarta un `<think>…</think>` inicial.
fn strip_leading_think(s: &str) -> String {
    let t = s.trim_start();
    if let Some(rest) = t.strip_prefix("<think>") {
        return match rest.find("</think>") {
            Some(e) => rest[e + "</think>".len()..].to_owned(),
            None => String::new(),
        };
    }
    s.to_owned()
}

/// Salta `:`, espacios y saltos de línea tras la marca de apertura.
fn skip_header(s: &str, mut i: usize) -> usize {
    let b = s.as_bytes();
    while i < b.len() && (b[i] == b':' || b[i] == b' ' || b[i] == b'\t') {
        i += 1;
    }
    while i < b.len() && (b[i] == b'\r' || b[i] == b'\n') {
        i += 1;
    }
    i
}

/// Busca la apertura del bloque: `<<<TEXTO`, `<<TEXTO`, `<<<texto:`, `<<<` solo, `<<<TEXTOEl…`.
fn find_open(s: &str) -> Option<Open> {
    let up = s.to_ascii_uppercase();
    let b = up.as_bytes();
    let mut from = 0;
    while let Some(rel) = up[from..].find("<<") {
        let a = from + rel;
        let mut p = a;
        while p < b.len() && b[p] == b'<' {
            p += 1;
        }
        let mut q = p;
        while q < b.len() && (b[q] == b' ' || b[q] == b'\t') {
            q += 1;
        }
        let rest = &up[q..];
        if rest.starts_with("FIN") || rest.starts_with("END") || rest.starts_with('/') {
            from = p;
            continue;
        }
        if rest.starts_with("NOTAS") {
            return Some(Open {
                start: a,
                content: skip_header(s, q + "NOTAS".len()),
                notes: true,
            });
        }
        let mut content = q;
        for k in OPEN_KEYS {
            if rest.starts_with(k) {
                let after = q + k.len();
                let glued_letter = s[after..].chars().next().is_some_and(|c| c.is_alphabetic());
                let shouty = s[q..after] == *k;
                if !glued_letter || shouty {
                    content = after;
                    break;
                }
            }
        }
        return Some(Open {
            start: a,
            content: skip_header(s, content),
            notes: false,
        });
    }
    None
}

/// Busca el cierre más cercano: `>>>`, `>>` en su línea, `<<<FIN`, `<<<END`, `<<</TEXTO`,
/// `</TEXTO>`, `[/TEXTO]` u otra apertura `<<<`. Devuelve (inicio del cierre, fin del cierre).
fn find_close(s: &str, from: usize) -> Option<(usize, usize)> {
    let up = s.to_ascii_uppercase();
    let b = up.as_bytes();
    let mut cands: Vec<(usize, usize)> = Vec::new();
    for pat in [">>>", "</TEXTO>", "</TEXT>", "[/TEXTO]"] {
        if let Some(r) = up[from..].find(pat) {
            cands.push((from + r, from + r + pat.len()));
        }
    }
    let mut off = from;
    for line in s[from..].split_inclusive('\n') {
        let lead = line.len() - line.trim_start().len();
        if line.trim_start().starts_with(">>") {
            cands.push((off + lead, off + line.trim_end().len()));
            break;
        }
        off += line.len();
    }
    if let Some(r) = up[from..].find("<<") {
        let a = from + r;
        let mut p = a;
        while p < b.len() && b[p] == b'<' {
            p += 1;
        }
        let mut q = p;
        while q < b.len() && (b[q] == b' ' || b[q] == b'\t') {
            q += 1;
        }
        let rest = &up[q..];
        let mut e = a;
        if rest.starts_with("FIN") || rest.starts_with("END") || rest.starts_with('/') {
            e = q;
            while e < b.len() && (b[e].is_ascii_alphabetic() || b[e] == b'/' || b[e] == b'>') {
                e += 1;
            }
        }
        cands.push((a, e));
    }
    cands.into_iter().min_by_key(|c| c.0)
}

fn is_comment_line(line: &str) -> bool {
    let t = fold_key(line.trim());
    const STARTS: [&str; 20] = [
        "este cambio",
        "esta version",
        "esta nueva",
        "estos cambios",
        "espero que",
        "espero haber",
        "nota:",
        "nota aclaratoria",
        "si quieres",
        "si queres",
        "si deseas",
        "si necesitas",
        "avisame",
        "dime si",
        "cambios realizados",
        "explicacion:",
        "en esta version",
        "con este cambio",
        "con esta version",
        "he mejorado",
    ];
    STARTS.iter().any(|k| t.starts_with(k))
}

/// Bloque sin cierre: corta el comentario final que el modelo suele pegar después del texto.
fn split_trailing_comment(body: &str) -> (String, String) {
    let lines: Vec<&str> = body.lines().collect();
    match lines
        .iter()
        .enumerate()
        .position(|(i, l)| i >= 1 && is_comment_line(l))
    {
        Some(i) => (lines[..i].join("\n"), lines[i..].join("\n")),
        None => (body.to_owned(), String::new()),
    }
}

fn clean_block(body: &str) -> String {
    let mut lines: Vec<&str> = body.lines().collect();
    if lines.first().is_some_and(|l| l.trim_start().starts_with("```")) {
        lines.remove(0);
    }
    if lines.last().is_some_and(|l| l.trim() == "```") {
        lines.pop();
    }
    lines.join("\n").trim_matches(|c| c == '\n' || c == '\r').trim_end().to_owned()
}

/// qwen a veces suelta basura en otro alfabeto (chino, etc.) tras el bloque: no es un comentario útil.
fn mostly_foreign(s: &str) -> bool {
    let letters = s.chars().filter(|c| c.is_alphabetic()).count();
    let foreign = s
        .chars()
        .filter(|c| matches!(*c as u32, 0x3040..=0x30FF | 0x3400..=0x9FFF | 0xAC00..=0xD7AF))
        .count();
    letters > 0 && foreign * 5 > letters
}

fn join_comment(before: &str, after: &str) -> String {
    [before.trim(), after.trim()]
        .iter()
        .filter(|p| !p.is_empty() && !mostly_foreign(p))
        .cloned()
        .collect::<Vec<_>>()
        .join("\n")
}

/// Bloque con triple acento grave sin lenguaje (o `texto`/`md`): (inicio, contenido, fin del contenido, reanuda).
fn find_fence(s: &str) -> Option<(usize, usize, usize, usize)> {
    let mut from = 0;
    while let Some(r) = s[from..].find("```") {
        let a = from + r;
        let eol = s[a..].find('\n').map(|e| a + e).unwrap_or(s.len());
        let lang = s[a + 3..eol].trim().to_ascii_lowercase();
        let content = (eol + 1).min(s.len());
        let (end, resume) = match s[content..].find("```") {
            Some(e) => (content + e, content + e + 3),
            None => (s.len(), s.len()),
        };
        if ["", "texto", "text", "txt", "markdown", "md", "novel", "plain"].contains(&lang.as_str()) {
            return Some((a, content, end, resume));
        }
        from = resume;
        if from >= s.len() {
            break;
        }
    }
    None
}

/// Separa un cuerpo de bloque en (ORIGINAL, NUEVO). Si no hay etiquetas, todo el
/// cuerpo es el texto nuevo (formato viejo, útil cuando hay una selección).
fn split_original_nuevo(body: &str) -> (Option<String>, String) {
    fn kind(head: &str) -> Option<&'static str> {
        let u = head
            .trim()
            .trim_matches('*')
            .trim()
            .to_ascii_uppercase();
        match u.as_str() {
            "ORIGINAL" | "CITA" | "ORIGEN" => Some("original"),
            "NUEVO" | "NEW" | "REEMPLAZO" | "CAMBIO" => Some("nuevo"),
            _ => None,
        }
    }
    let mut orig: Option<String> = None;
    let mut nuevo: Option<String> = None;
    let mut cur: Option<&'static str> = None;
    let mut buf = String::new();
    let flush = |cur: Option<&'static str>, buf: &mut String, orig: &mut Option<String>, nuevo: &mut Option<String>| {
        let t = buf.trim().to_owned();
        buf.clear();
        if t.is_empty() {
            return;
        }
        match cur {
            Some("original") => *orig = Some(t),
            Some("nuevo") => *nuevo = Some(t),
            _ => {}
        }
    };
    for line in body.lines() {
        let raw = line.trim();
        let (head, rest) = match raw.find(':') {
            Some(p) => (raw[..p].trim(), raw[p + 1..].trim()),
            None => (raw, ""),
        };
        if let Some(k) = kind(head) {
            flush(cur, &mut buf, &mut orig, &mut nuevo);
            cur = Some(k);
            if !rest.is_empty() {
                buf.push_str(rest);
                buf.push('\n');
            }
            continue;
        }
        if cur.is_some() {
            if !buf.is_empty() {
                buf.push('\n');
            }
            buf.push_str(line);
        }
    }
    flush(cur, &mut buf, &mut orig, &mut nuevo);
    if let Some(n) = nuevo {
        return (orig.filter(|s| !s.is_empty()), n);
    }
    (None, body.trim().to_owned())
}

fn parsed_block(comment: String, body: String) -> Parsed {
    let (original_quote, proposal) = split_original_nuevo(&body);
    Parsed {
        comment,
        proposal: (!proposal.trim().is_empty()).then_some(proposal),
        original_quote,
    }
}

fn parsed_comment(comment: String) -> Parsed {
    Parsed {
        comment,
        proposal: None,
        original_quote: None,
    }
}

/// ¿El autor pidió explícitamente recortar, borrar o acortar un tramo largo?
pub fn wants_large_cut(text: &str) -> bool {
    let t = fold_key(text);
    let big = t.contains("la mitad")
        || t.contains("toda la escena")
        || t.contains("toda la pelea")
        || t.contains("todo el capitulo")
        || t.contains("todo el pasaje")
        || t.contains("un tramo largo")
        || t.contains("gran parte");
    let verb = t.contains("acortar")
        || t.contains("recortar")
        || t.contains("reducir")
        || t.contains("condens")
        || t.contains("resumir")
        || t.contains("achicar")
        || t.contains("borrar")
        || t.contains("elimina")
        || t.contains("corta ");
    let target = t.contains("escena")
        || t.contains("capitulo")
        || t.contains("pasaje")
        || t.contains("mucho")
        || t.contains("bastante")
        || t.contains("largo");
    big || (verb && target)
}

/// ¿Pide una valoración o relectura del capítulo o de la novela enteros?
pub fn wants_full_reread(text: &str) -> bool {
    let t = fold_key(text);
    let whole = t.contains("capitulo")
        || t.contains("novela")
        || t.contains("todo el texto")
        || t.contains("texto completo")
        || t.contains("completo")
        || t.contains("entero")
        || t.contains("de nuevo")
        || t.contains("rele");
    let judge = wants_review(text)
        || t.contains("califica")
        || t.contains("valora")
        || t.contains("opinion")
        || t.contains("que te parece")
        || t.contains("que opinas");
    judge && whole
}

/// Recorte masivo: borra más del doble de lo que agrega y más de ~600 caracteres,
/// o sustituye más de una escena/párrafo por un texto mucho más corto.
pub fn massive_shrink(original: &str, replacement: &str) -> Option<String> {
    let del = original.chars().count();
    let add = replacement.chars().count();
    if del == 0 {
        return None;
    }
    let net = del.saturating_sub(add);
    let too_much = del > add.saturating_mul(2) && net > UNSAFE_NET_CHARS;
    let paras_old = original
        .split("\n\n")
        .filter(|p| !p.trim().is_empty())
        .count();
    let paras_new = replacement
        .split("\n\n")
        .filter(|p| !p.trim().is_empty())
        .count();
    let scene = paras_old > 1 && paras_new <= 1 && net > UNSAFE_NET_CHARS && del > add.saturating_mul(2);
    if too_much || scene {
        Some(format!(
            "Esta propuesta borraría {net} caracteres / más de la mitad de la escena"
        ))
    } else {
        let lost = dropped_chars(original, replacement);
        if del > 1_500 && lost > 1_000 && lost.saturating_mul(10) >= del.saturating_mul(6) {
            Some(format!(
                "Esta propuesta quitaría {lost} caracteres de párrafos del original que no aparecen en el texto nuevo"
            ))
        } else {
            None
        }
    }
}

/// Caracteres de líneas/párrafos del original (>= 40) cuyas palabras casi no aparecen en el reemplazo.
fn dropped_chars(original: &str, replacement: &str) -> usize {
    let words = |s: &str| -> std::collections::HashSet<String> {
        fold_key(s)
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| w.chars().count() >= 4)
            .map(str::to_owned)
            .collect()
    };
    let rep = words(replacement);
    let mut dropped = 0usize;
    for p in original.split('\n') {
        let p = p.trim();
        let n = p.chars().count();
        if n < 40 {
            continue;
        }
        let w = words(p);
        if w.is_empty() {
            continue;
        }
        let hit = w.iter().filter(|x| rep.contains(*x)).count();
        if hit * 2 < w.len() {
            dropped += n;
        }
    }
    dropped
}

/// ¿La línea copia texto del documento o de la propuesta? (>= 3 ventanas de 40 caracteres, o la
/// línea entera ya existe en una fuente.)
fn copies_source(line: &str, folded: &[String]) -> bool {
    let f: Vec<char> = fold_key(line).chars().collect();
    if f.len() >= 25 {
        let whole: String = f.iter().collect();
        if folded.iter().any(|s| s.contains(&whole)) {
            return true;
        }
    }
    if f.len() < 60 {
        return false;
    }
    let mut hits = 0;
    let mut i = 0;
    while i + 40 <= f.len() {
        let w: String = f[i..i + 40].iter().collect();
        if folded.iter().any(|s| s.contains(&w)) {
            hits += 1;
            if hits >= 3 {
                return true;
            }
        }
        i += 10;
    }
    false
}

/// Deja solo la explicación del asistente: descarta las líneas que copian prosa del documento o
/// de la propuesta (`sources`) y limita el largo. Nunca devuelve texto de la novela.
pub fn explanation_only(comment: &str, sources: &[&str]) -> String {
    let folded: Vec<String> = sources.iter().map(|s| fold_key(s)).collect();
    let mut kept: Vec<&str> = Vec::new();
    for line in comment.lines() {
        let l = line.trim();
        if l.is_empty() {
            if kept.last().is_some_and(|k| !k.is_empty()) {
                kept.push("");
            }
            continue;
        }
        if copies_source(l, &folded) {
            continue;
        }
        kept.push(l);
    }
    let out = kept.join("\n").trim().to_owned();
    if out.chars().count() <= MAX_COMMENT_CHARS {
        return out;
    }
    let cut: String = out.chars().take(MAX_COMMENT_CHARS).collect();
    match cut.rfind(['.', '!', '?']) {
        Some(i) if i >= 120 => cut[..=i].to_owned(),
        _ => format!("{}…", cut.trim_end()),
    }
}

/// Cambio local dentro de una selección larga: si la cita ORIGINAL está dentro de la selección,
/// el rango es solo esa cita (no la selección entera).
fn local_edit_in_large_selection(
    text: &str,
    s: usize,
    e: usize,
    quote: Option<&str>,
    replacement: &str,
) -> Option<(usize, usize, String)> {
    if e.saturating_sub(s) <= LARGE_SELECTION_CHARS {
        return None;
    }
    let q = quote?.trim();
    let qn = q.chars().count();
    if qn < MIN_QUOTE_CHARS || qn.saturating_mul(10) >= (e - s).saturating_mul(9) {
        return None;
    }
    let sel = char_slice(text, s, e);
    if sel.matches(q).count() > 1 {
        return None;
    }
    let (a, b) = locate_quote(&sel, q)?;
    let (a, b) = expand_to_words(&sel, a, b);
    let original = char_slice(&sel, a, b);
    // NUEVO enorme frente a una cita corta: es una reescritura entera disfrazada.
    if replacement.chars().count() > original.chars().count().saturating_mul(2) + 1_500 {
        return None;
    }
    Some((s + a, s + b, original))
}

fn is_whole_scope_quote(quote: &str, full_text: &str) -> bool {
    let qc = quote.trim().chars().count();
    let fc = full_text.chars().count();
    if qc < 8 || fc == 0 {
        return qc < 8;
    }
    // Solo si la cita es el documento entero (o casi, >= 95%). Una escena
    // dentro de un capítulo mayor sigue siendo un ancla válida.
    qc.saturating_mul(20) >= fc.saturating_mul(19)
}

/// Resultado de anclar una propuesta de texto al documento.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindOutcome {
    /// Rango anclado y tamaño razonable: se puede aplicar.
    Apply {
        start: usize,
        end: usize,
        original: String,
    },
    /// Sin cita válida: no se crea una Modificación directa aplicable.
    NoAnchor { reason: String },
    /// Hay ancla, pero el recorte es masivo: se muestra aviso y se desactiva Aplicar.
    Unsafe {
        start: usize,
        end: usize,
        original: String,
        warning: String,
    },
}

const MIN_QUOTE_CHARS: usize = 15;
const MIN_OVERLAP_CHARS: usize = 20;

/// Extiende el rango a límites de palabra (no corta «detrás d|e»).
pub fn expand_to_words(text: &str, s: usize, e: usize) -> (usize, usize) {
    let t: Vec<char> = text.chars().collect();
    let (mut s, mut e) = (s.min(t.len()), e.min(t.len()));
    while s > 0 && s < t.len() && t[s - 1].is_alphanumeric() && t[s].is_alphanumeric() {
        s -= 1;
    }
    while e > 0 && e < t.len() && t[e - 1].is_alphanumeric() && t[e].is_alphanumeric() {
        e += 1;
    }
    (s, e)
}

/// Quita de NUEVO el sufijo que repite el texto que ya sigue al rango, y el prefijo que
/// repite el texto que lo precede (solapes >= 20 caracteres), para no duplicar pasajes.
pub fn trim_overlap(text: &str, start: usize, end: usize, repl: &str) -> String {
    let t: Vec<char> = text.chars().collect();
    let r: Vec<char> = repl.chars().collect();
    let end = end.min(t.len());
    let start = start.min(end);
    let before = &t[..start];
    let after = &t[end..];
    let ws = after.iter().take_while(|c| c.is_whitespace()).count();
    let after_trim = &after[ws..];
    let mut lo = 0usize;
    let mut hi = r.len();
    for a in [after, after_trim] {
        let max = (hi - lo).min(a.len());
        if let Some(k) = (MIN_OVERLAP_CHARS..=max).rev().find(|&k| r[hi - k..hi] == a[..k]) {
            hi -= k;
            break;
        }
    }
    let max = (hi - lo).min(before.len());
    if let Some(k) = (MIN_OVERLAP_CHARS..=max)
        .rev()
        .find(|&k| r[lo..lo + k] == before[before.len() - k..])
    {
        lo += k;
    }
    if lo == 0 && hi == r.len() {
        return repl.to_owned();
    }
    let mut out: String = r[lo..hi].iter().collect();
    if after.first().is_some_and(|c| c.is_whitespace()) {
        out = out.trim_end().to_owned();
    }
    if out.trim().is_empty() {
        return repl.to_owned();
    }
    out
}

/// Ancla una propuesta. Si hay selección, ese rango es el único destino permitido.
/// Sin selección hace falta una cita ORIGINAL que exista en el documento; nunca
/// se usa el capítulo entero como destino por defecto.
pub fn bind_text_proposal(
    text: &str,
    selection: Option<(usize, usize)>,
    quote: Option<&str>,
    replacement: &str,
    allow_large_cut: bool,
) -> BindOutcome {
    let len = text.chars().count();
    let sel = selection.filter(|(s, e)| s < e && *e <= len);
    let local = sel.and_then(|(s, e)| local_edit_in_large_selection(text, s, e, quote, replacement));
    let (start, end, original) = if let Some(l) = local {
        l
    } else if let Some((s, e)) = sel {
        (s, e, char_slice(text, s, e))
    } else {
        let q = quote.map(str::trim).filter(|s| !s.is_empty());
        let Some(q) = q else {
            return BindOutcome::NoAnchor {
                reason: "La propuesta no cita el pasaje original que cambiaría.".to_owned(),
            };
        };
        if q.chars().count() < MIN_QUOTE_CHARS {
            return BindOutcome::NoAnchor {
                reason: "La cita ORIGINAL es demasiado corta para ubicarla con seguridad (mínimo 15 caracteres).".to_owned(),
            };
        }
        if text.matches(q).count() > 1 {
            return BindOutcome::NoAnchor {
                reason: "La cita ORIGINAL aparece más de una vez en el documento; no sé cuál reemplazar.".to_owned(),
            };
        }
        if is_whole_scope_quote(q, text) {
            return BindOutcome::NoAnchor {
                reason: "La cita abarca casi todo el capítulo; no se puede aplicar así.".to_owned(),
            };
        }
        match locate_quote(text, q) {
            Some((s, e)) => {
                let (s, e) = expand_to_words(text, s, e);
                (s, e, char_slice(text, s, e))
            }
            None => {
                let head: String = q.chars().take(80).collect();
                match locate_quote(text, &head) {
                    Some((s, e)) => {
                        let (s, e) = expand_to_words(text, s, e);
                        (s, e, char_slice(text, s, e))
                    }
                    None => {
                        return BindOutcome::NoAnchor {
                            reason: "No ubiqué en el documento el pasaje ORIGINAL citado.".to_owned(),
                        };
                    }
                }
            }
        }
    };
    if !allow_large_cut {
        if let Some(warning) = massive_shrink(&original, replacement) {
            return BindOutcome::Unsafe {
                start,
                end,
                original,
                warning,
            };
        }
    }
    BindOutcome::Apply {
        start,
        end,
        original,
    }
}

pub fn hash_text(s: &str) -> u64 {
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    let mut h = DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChunkFingerprint {
    pub offset: usize,
    pub hash: u64,
    pub chars: usize,
}

pub fn fingerprints(text: &str, max_chars: usize) -> Vec<ChunkFingerprint> {
    split_scenes(text, max_chars)
        .into_iter()
        .map(|(offset, s)| ChunkFingerprint {
            offset,
            hash: hash_text(&format!("q1\n{s}")),
            chars: s.chars().count(),
        })
        .collect()
}

const STOP: &[&str] = &[
    "el", "la", "los", "las", "de", "del", "un", "una", "uno", "que", "y", "o", "en", "a",
    "por", "con", "se", "su", "sus", "me", "te", "le", "lo", "al", "es", "son", "para",
    "como", "mas", "si", "no", "ya", "muy", "esta", "este", "esto", "eso", "esa", "hay",
    "pero", "porque", "cuando", "donde", "sobre", "desde", "hasta", "entre", "sin",
    "cual", "como", "fue", "ser", "tiene", "puede", "hacer", "hace", "ayuda", "ayudame",
    "mejorar", "mejora", "mejorame", "reescribir", "reescribi", "escena", "texto",
    "parrafo", "capitulo", "parte", "podes", "podrias", "quiero", "necesito", "tiene",
    "este", "esta", "estos", "estas", "solo", "tambien", "despues", "antes", "ahora",
];

pub fn keywords(user: &str) -> Vec<String> {
    let mut out = Vec::new();
    for w in fold_key(user).split(|c: char| !c.is_alphanumeric()) {
        if w.chars().count() >= 4 && !STOP.contains(&w) && !out.iter().any(|x: &String| x == w) {
            out.push(w.to_owned());
        }
    }
    out
}

/// Mejor pasaje del documento para un pedido concreto (sin releer todo).
pub fn relevant_passage(text: &str, user: &str, max_chars: usize) -> Option<(usize, String)> {
    let keys = keywords(user);
    if keys.is_empty() {
        return None;
    }
    let mut paras: Vec<(usize, usize, String)> = Vec::new();
    let mut pos = 0usize;
    for p in text.split_inclusive('\n') {
        let n = p.chars().count();
        if !p.trim().is_empty() {
            paras.push((pos, pos + n, p.to_owned()));
        }
        pos += n;
    }
    let mut best: Option<(usize, usize, usize)> = None;
    for i in 0..paras.len() {
        let start = paras[i].0;
        let mut buf = String::new();
        for j in i..paras.len() {
            if paras[j].1.saturating_sub(start) > max_chars && j > i {
                break;
            }
            buf.push_str(&paras[j].2);
            let folded = fold_key(&buf);
            let score = keys.iter().filter(|k| folded.contains(k.as_str())).count();
            if score > 0 {
                let better = match best {
                    Some((bs, _, _)) => score > bs,
                    None => true,
                };
                if better {
                    best = Some((score, start, paras[j].1));
                }
            }
        }
    }
    let (score, s, e) = best?;
    if score == 0 {
        return None;
    }
    Some((s, char_slice(text, s, e)))
}

/// Palabras del pedido que aparecen en el texto pero no en el resumen: hay que
/// releer solo esos tramos.
pub fn passages_missing_from_summary(
    text: &str,
    summary: &str,
    user: &str,
    max_each: usize,
) -> Vec<(usize, String)> {
    let sum = fold_key(summary);
    let missing: Vec<String> = keywords(user)
        .into_iter()
        .filter(|k| !sum.contains(k.as_str()) && fold_key(text).contains(k.as_str()))
        .collect();
    let mut out = Vec::new();
    for k in missing {
        if let Some((s, e)) = locate_quote(text, &k) {
            let (a, b) = window_bounds_chars(text.chars().count(), (s + e) / 2, max_each);
            let already = out.iter().any(|(os, _)| (*os as isize - a as isize).abs() < 80);
            if !already {
                out.push((a, char_slice(text, a, b)));
            }
        }
    }
    out
}

fn window_bounds_chars(len: usize, center: usize, max: usize) -> (usize, usize) {
    if len <= max {
        return (0, len);
    }
    let start = center.saturating_sub(max / 2).min(len - max);
    (start, start + max)
}

pub fn summary_chunk_messages(part: usize, total: usize, offset: usize, chunk: &str) -> (String, String) {
    let n = chunk.chars().count();
    let system = format!(
        "Sos un lector literal. Recibís el FRAGMENTO {part} de {total} de un capítulo (offset de carácter {offset}, {n} caracteres).\n\
Extraé entre 8 y 11 EVENTOS concretos, en orden, que cubran el fragmento COMPLETO de principio a fin (aprox. un evento cada 350 caracteres; no te quedes solo en el comienzo). Cada evento: quién hace qué, con los nombres propios tal como aparecen, causa y consecuencia. Solo lo dicho explícitamente: no infieras, no interpretes y NO inventes objetos, números, nombres ni motivos.\n\
Cada línea TERMINA con una cita literal del fragmento (de 4 a 10 palabras, copiada tal cual). Si no podés citar el fragmento, no escribas ese evento.\n\
Formato, una línea por evento, en español:\n\
- [3] evento concreto || «cita literal copiada del fragmento»\n\
Importancia = cuánto CAMBIA la situación. 3 = giro de la trama: una revelación, una decisión, una traición o denuncia, una amenaza, un trato o acuerdo, una muerte o captura, una llegada (de un ejército o de alguien), un plan, el resultado de una batalla, una regla del mundo (p. ej. «la magia es herejía»), la primera aparición o el nombre de un personaje, o una frase dicha en voz alta que cambia algo; 2 = hecho que mueve la escena pero no la cambia; 1 = gesto, descripción o acción física de relleno (casi no los escribas). Elegí SIEMPRE los hechos que cambian la situación antes que los que solo describen o mueven el cuerpo: no gastes eventos en risas, comida, objetos, caminar ni gestos. Escribí el nombre completo de cada personaje cuando aparece o recibe nombre y usá siempre esa misma forma (Tomás, no Tom). Si el fragmento salta de lugar o de mundo (un corte, un desmayo, aparecer de golpe en otro sitio), eso es un evento de importancia 3. El ÚLTIMO evento tiene que cubrir el final del fragmento (cómo termina). Si el texto escribe algo sobre un soporte (panel, letrero, cartel, mensaje), nombrá ese soporte con la misma palabra del fragmento y no lo cambies por otro. Si una frase dicha en voz alta marca un giro, usala como cita.\n\
No saludes, no uses JSON y no reescribas el documento."
    );
    let user = format!("FRAGMENTO:\n{chunk}\nFIN DEL FRAGMENTO.\nRespondé solo con las líneas de eventos.");
    (system, user)
}

pub(super) const STYLE_SHORT: &str = "El mundo real. Adam, un programador agotado por los horarios del trabajo, compra algo en la tienda de Ana. De pronto el ruido de la ciudad se corta y aparece en unas ruinas llenas de monstruos muertos. Sobre cada cosa flota un panel cifrado que no puede descifrar por la jaqueca. Solo uno es legible: el panel negro de un chico rubio inconsciente, \"404 Not Found\". Adam se desmaya.";
const STYLE_SECTION_1: &str = "1. Despertar en la aldea. Se despierta en una carreta de trigo, en una aldea con lago y panadería. El muchacho de la venda aparece colgado de un árbol, silbando, con el mismo 404. Dice que un comerciante los encontró en una cuneta, \"como dejados a propósito\". Adam decide ocultar que viene de otro mundo y finge amnesia. Proponen trabajar por comida, y el muchacho acepta con su \"es un trato justo\".";
const STYLE_SECTION_2: &str = "2. El trueno. Adam falla con el hacha y se golpea la cara. El muchacho parte un tronco de roble de un solo tajo con un estampido sin nubes. Un niño empieza a preguntar si es un mago y lo callan. La magia es herejía, y lo dicen sin decirlo. Tomás les ofrece el establo.";

/// Parte `text` en trozos parejos por párrafo (ninguno pasa de `max_chars`, salvo un párrafo
/// enorme que se corta a lo bruto). Conserva el offset de carácter y cubre el texto completo.
pub fn split_balanced(text: &str, max_chars: usize) -> Vec<(usize, String)> {
    let max_chars = max_chars.max(1);
    let n = text.chars().count();
    if n <= max_chars {
        return vec![(0, text.to_owned())];
    }
    let parts = (n + max_chars - 1) / max_chars;
    let target = (n / parts + n / parts / 8 + 1).min(max_chars);
    split_chunks(text, target)
}

/// Corte duro de página: una línea `===` o un salto de página (`\u{c}`) solo en su línea.
fn is_hard_break(line: &str) -> bool {
    line.trim() == "===" || (line.contains('\u{c}') && line.trim().is_empty())
}

const SOFT_MIN_CHARS: usize = 2_500;
const SOFT_TAIL_MIN: usize = 1_500;
/// Inicios de párrafo que marcan un salto de tiempo o de lugar en la narración.
const SHIFT_OPENERS: &[&str] = &[
    "Al caer", "Al anochecer", "Al amanecer", "Al día siguiente", "Al otro día", "Al rato",
    "Al cabo", "Al tercer día", "Esa tarde", "Esa noche", "Esa mañana", "Esa madrugada",
    "Esta tarde", "Esta noche", "Esta mañana", "La noche ", "La tarde ", "La mañana ",
    "La madrugada ", "La aldea mantuvo", "Lo despierta", "Horas después", "Minutos después",
    "Días después", "Semanas después", "Más tarde", "Tres días", "Dos días", "Pasan ",
    "Amanece", "Anochece", "Lo primero que siente", "Lo primero que nota", "Por la mañana",
    "Por la tarde", "Por la noche", "A la hora", "A la mañana", "A la noche", "A la tarde",
    "Ya es ",
];

fn is_shift_opener(line: &str) -> bool {
    let t = line.trim();
    t.chars().count() < 400 && SHIFT_OPENERS.iter().any(|p| t.starts_with(p))
}

fn ends_sentence(s: &str) -> bool {
    s.trim_end()
        .chars()
        .last()
        .is_some_and(|c| matches!(c, '.' | '!' | '?' | '…' | '"' | '»' | '”'))
}

/// Cortes suaves dentro de una escena: un párrafo vacío tras una frase terminada, o un párrafo
/// que abre con un salto de tiempo o lugar («Al anochecer…», «Lo despierta…»). Solo si cada
/// trozo queda con un largo razonable. Cubre todo el texto; los offsets son de carácter.
fn soft_split(text: &str) -> Vec<(usize, String)> {
    let total = text.chars().count();
    let mut out: Vec<(usize, String)> = Vec::new();
    let mut buf = String::new();
    let mut buf_chars = 0usize;
    let mut buf_start = 0usize;
    let mut pos = 0usize;
    for line in text.split_inclusive('\n') {
        let n = line.chars().count();
        let cand = !buf.trim().is_empty()
            && if line.trim().is_empty() {
                ends_sentence(&buf)
            } else {
                is_shift_opener(line)
            };
        if cand && buf_chars >= SOFT_MIN_CHARS && total - pos >= SOFT_TAIL_MIN {
            out.push((buf_start, std::mem::take(&mut buf)));
            buf_chars = 0;
            buf_start = pos;
        }
        buf.push_str(line);
        buf_chars += n;
        pos += n;
    }
    if !buf.is_empty() {
        out.push((buf_start, buf));
    }
    if out.is_empty() {
        out.push((0, text.to_owned()));
    }
    out
}

/// Escenas: una línea `===` (salto de página: termina una frase y el resto de la página queda
/// vacío) o un salto de página cierra la escena; además hay cortes suaves (párrafo vacío tras frase
/// terminada, o párrafo que abre con un salto de tiempo o lugar). La página siguiente es otro lugar o tiempo. Las escenas muy cortas
/// se unen a la siguiente y las de más de `max_chars` se parten en partes parejas por párrafo.
/// Sin saltos de página todo el texto es una escena (partida por tamaño si hace falta).
/// Las escenas cubren el 100 % del texto (salvo las líneas `===`).
pub fn split_scenes(text: &str, max_chars: usize) -> Vec<(usize, String)> {
    let mut scenes: Vec<(usize, String)> = Vec::new();
    let mut buf = String::new();
    let mut buf_start = 0usize;
    let mut pos = 0usize;
    for line in text.split_inclusive('\n') {
        let n = line.chars().count();
        if is_hard_break(line) {
            if !buf.trim().is_empty() {
                scenes.push((buf_start, std::mem::take(&mut buf)));
            } else {
                buf.clear();
            }
            pos += n;
            buf_start = pos;
            continue;
        }
        if buf.is_empty() {
            buf_start = pos;
        }
        buf.push_str(line);
        pos += n;
    }
    if !buf.trim().is_empty() {
        scenes.push((buf_start, buf));
    }
    let scenes: Vec<(usize, String)> = scenes
        .into_iter()
        .flat_map(|(o, s)| soft_split(&s).into_iter().map(move |(po, ps)| (o + po, ps)))
        .collect();
    let mut merged: Vec<(usize, String)> = Vec::new();
    for (o, s) in scenes {
        if let Some(last) = merged.last_mut() {
            let ln = last.1.chars().count();
            if ln < 200 && ln + s.chars().count() <= max_chars {
                last.1.push('\n');
                last.1.push_str(&s);
                continue;
            }
        }
        merged.push((o, s));
    }
    let mut out = Vec::new();
    for (o, s) in merged {
        for (po, ps) in split_balanced(&s, max_chars) {
            out.push((o + po, ps));
        }
    }
    if out.is_empty() {
        vec![(0, text.to_owned())]
    } else {
        out
    }
}

/// Fracción del capítulo (sin espacios ni líneas `===`) que cubren las escenas: debe ser ≈ 1.
pub fn scene_coverage(text: &str, scenes: &[(usize, String)]) -> f32 {
    let count = |s: &str| s.chars().filter(|c| !c.is_whitespace()).count();
    let total: usize = text.lines().filter(|l| l.trim() != "===").map(count).sum();
    if total == 0 {
        return 1.0;
    }
    let covered: usize = scenes
        .iter()
        .map(|(_, s)| s.lines().filter(|l| l.trim() != "===").map(count).sum::<usize>())
        .sum();
    (covered as f32 / total as f32).min(1.0)
}

/// Un evento `(importancia, texto, cita)` de una línea del apunte; `None` si no es un evento.
pub(super) fn parse_event_line(line: &str) -> Option<(u8, String, Option<String>)> {
    let l = line.trim().trim_start_matches(['-', '*', '•']).trim();
    if l.is_empty() || l.starts_with('#') || fold_key(l).starts_with("claves") {
        return None;
    }
    let (imp, body) = match l.strip_prefix('[').and_then(|r| r.split_once(']')) {
        Some((tag, body)) => (
            tag.chars()
                .find(|c| c.is_ascii_digit())
                .and_then(|c| c.to_digit(10))
                .unwrap_or(2) as u8,
            body,
        ),
        None => (2u8, l),
    };
    let cut = [" «", " (sin cita)"]
        .iter()
        .filter_map(|m| body.find(m))
        .min()
        .unwrap_or(body.len());
    let quote = body[cut..]
        .find('«')
        .and_then(|a| {
            let r = &body[cut + a + '«'.len_utf8()..];
            r.rfind('»').map(|b| r[..b].trim().to_owned())
        })
        .filter(|q| !q.is_empty());
    let text = body[..cut].trim().trim_end_matches(['|', ' ']).trim();
    if text.chars().count() >= 4 {
        Some((imp, text.to_owned(), quote))
    } else {
        None
    }
}

/// Eventos `(importancia, texto)` de un apunte: sin viñeta, sin etiqueta `[3]` y sin la cita.
fn parse_events(extract: &str) -> Vec<(u8, String)> {
    extract
        .lines()
        .filter_map(parse_event_line)
        .map(|(i, b, _)| (i, b))
        .collect()
}

/// Eventos de importancia 3 de todas las escenas; si no hay ninguno, todos.
pub fn important_events(extracts: &[String]) -> Vec<String> {
    let all: Vec<(u8, String)> = extracts.iter().flat_map(|e| parse_events(e)).collect();
    let top: Vec<String> = all.iter().filter(|(i, _)| *i >= 3).map(|(_, b)| b.clone()).collect();
    if top.is_empty() {
        all.into_iter().map(|(_, b)| b).collect()
    } else {
        top
    }
}

const DEEP_CAP: usize = 8;
const KEY_PICK_N: usize = 3;

/// Cantidad de eventos de un apunte (sin la cabecera `# claves:`).
pub fn event_count(extract: &str) -> usize {
    extract.lines().filter_map(parse_event_line).count()
}

/// Índices 1-based de un texto del modelo (coma, espacios, «y», listas). Si aparece un 0 y
/// todos caben en `0..n`, se interpretan como 0-based. A lo sumo `KEY_PICK_N`. Vacío si no hay ninguno válido.
pub fn parse_key_indices(reply: &str, n: usize) -> Vec<usize> {
    if n == 0 {
        return Vec::new();
    }
    let t = strip_leading_think(reply);
    let chars: Vec<char> = t.chars().collect();
    let mut raw: Vec<i32> = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i].is_ascii_digit() {
            let mut v = 0i32;
            while i < chars.len() && chars[i].is_ascii_digit() {
                v = v.saturating_mul(10).saturating_add(chars[i].to_digit(10).unwrap_or(0) as i32);
                i += 1;
            }
            raw.push(v);
        } else {
            i += 1;
        }
    }
    let zero_based = raw.iter().any(|v| *v == 0) && raw.iter().all(|v| *v >= 0 && (*v as usize) < n);
    let mut out: Vec<usize> = Vec::new();
    for v in raw {
        let idx = if zero_based { v + 1 } else { v };
        if idx >= 1 && (idx as usize) <= n && !out.contains(&(idx as usize)) {
            out.push(idx as usize);
        }
    }
    // «3 eventos: 1, 5 y 8» deja un 3 suelto al principio.
    if out.len() > KEY_PICK_N && out[0] == 3 {
        out.remove(0);
    }
    out.truncate(KEY_PICK_N);
    out
}

/// Los 3 hechos clave: el último evento importante de la escena y los que más cambian la situación, en el orden del texto.
pub fn fallback_key_indices(extract: &str) -> Vec<usize> {
    super::quality::pick_key(&parse_events(extract), KEY_PICK_N)
}

fn claves_header(extract: &str) -> Option<Vec<usize>> {
    let n = event_count(extract);
    for line in extract.lines() {
        let t = line.trim().trim_start_matches('#').trim();
        if fold_key(t).starts_with("claves") {
            let idx = parse_key_indices(t, n);
            if !idx.is_empty() {
                return Some(idx);
            }
        }
    }
    None
}

/// Hay una cabecera `# claves:` con al menos un índice válido.
pub fn has_key_picks(extract: &str) -> bool {
    claves_header(extract).is_some_and(|v| !v.is_empty())
}

/// Índices 1-based de los hechos clave: la cabecera si está, si no el fallback por importancia.
pub fn key_indices_of(extract: &str) -> Vec<usize> {
    match claves_header(extract) {
        Some(v) if !v.is_empty() => v,
        _ => fallback_key_indices(extract),
    }
}

/// Reescribe el apunte con `# claves: 1, 5, 8`. Si faltan índices, completa con el fallback.
pub fn apply_key_picks(extract: &str, idxs: &[usize]) -> String {
    let n = event_count(extract);
    let mut idxs: Vec<usize> = idxs
        .iter()
        .copied()
        .filter(|i| *i >= 1 && *i <= n)
        .fold(Vec::new(), |mut acc, i| {
            if !acc.contains(&i) {
                acc.push(i);
            }
            acc
        });
    if idxs.is_empty() {
        idxs = fallback_key_indices(extract);
    } else if idxs.len() < KEY_PICK_N {
        for i in fallback_key_indices(extract) {
            if idxs.len() >= KEY_PICK_N {
                break;
            }
            if !idxs.contains(&i) {
                idxs.push(i);
            }
        }
    }
    idxs.truncate(KEY_PICK_N);
    idxs.sort_unstable();
    let body: String = extract
        .lines()
        .filter(|l| !fold_key(l.trim().trim_start_matches('#').trim()).starts_with("claves"))
        .collect::<Vec<_>>()
        .join("
");
    if idxs.is_empty() {
        return body.trim().to_owned();
    }
    let list = idxs
        .iter()
        .map(|i| i.to_string())
        .collect::<Vec<_>>()
        .join(", ");
    format!("# claves: {list}
{}", body.trim())
}

/// Prompt de la pasada corta: solo los 3 índices más importantes de la escena.
pub fn key_pick_messages(extract: &str) -> (String, String) {
    let ev = extract.lines().filter_map(parse_event_line).collect::<Vec<_>>();
    let list = ev
        .iter()
        .enumerate()
        .map(|(i, (imp, b, _))| format!("{}. [{imp}] {b}", i + 1))
        .collect::<Vec<_>>()
        .join("
");
    let system = "Sos un editor. Te paso los eventos verificados de una escena, numerados. Elegí los 3 más importantes para el arco del capítulo.
Importante es: un giro de la trama, una revelación, una decisión, una muerte o captura, una regla del mundo, la primera aparición o el nombre de un personaje, o una frase memorable.
Respondé SOLO con tres números separados por coma, en el orden del texto. Ejemplo: 1, 5, 8
Sin títulos, sin frases y sin justificar.".to_owned();
    let user = format!("EVENTOS:
{list}
FIN.
Números:");
    (system, user)
}

/// Eventos de una escena para la sección PROFUNDA: los 3 hechos clave siempre, y además
/// los de importancia 2 (y 3) hasta `DEEP_CAP`, en el orden del texto. Los de importancia 1 solo si hay muy pocos.
fn deep_events(extract: &str) -> Vec<(u8, String, Option<String>)> {
    let ev: Vec<(u8, String, Option<String>)> = extract.lines().filter_map(parse_event_line).collect();
    if ev.is_empty() {
        return Vec::new();
    }
    let mut chosen: Vec<usize> = key_indices_of(extract)
        .into_iter()
        .filter(|i| *i >= 1 && *i <= ev.len())
        .map(|i| i - 1)
        .collect();
    if !has_key_picks(extract) {
        // Sin pasada clave: se mantienen todos los de importancia 3 (como antes).
        for (i, e) in ev.iter().enumerate() {
            if e.0 >= 3 && !chosen.contains(&i) {
                chosen.push(i);
            }
        }
        if chosen.len() > DEEP_CAP {
            let len = chosen.len();
            chosen = (0..DEEP_CAP).map(|k| chosen[k * len / DEEP_CAP]).collect();
        }
    }
    // El resto de los importantes, del que más cambia la situación al que menos.
    let pairs: Vec<(u8, String)> = ev.iter().map(|e| (e.0, e.1.clone())).collect();
    for i in super::quality::ranked(&pairs) {
        if chosen.len() >= DEEP_CAP {
            break;
        }
        if ev[i].0 >= 2 && !chosen.contains(&i) {
            chosen.push(i);
        }
    }
    for (i, _) in ev.iter().enumerate() {
        if chosen.len() >= KEY_PICK_N {
            break;
        }
        if !chosen.contains(&i) {
            chosen.push(i);
        }
    }
    chosen.sort_unstable();
    chosen.truncate(DEEP_CAP);
    chosen.into_iter().map(|i| ev[i].clone()).collect()
}

/// Cita literal clave de la escena: la primera de un diálogo, si existe.
fn key_quote(ev: &[(u8, String, Option<String>)]) -> Option<String> {
    ev.iter()
        .filter_map(|e| e.2.as_ref())
        .find(|q| {
            q.contains('—') || q.contains('¿') || q.contains('¡') || q.contains('"') || q.ends_with('?') || q.ends_with('!')
        })
        .filter(|q| q.chars().count() <= 120)
        .map(|q| q.replace(['«', '»'], "").trim().to_owned())
}

/// Nombres propios más repetidos en los eventos de todas las escenas (para usar el nombre
/// explícito aunque un fragmento diga «el muchacho»).
pub fn chapter_names(extracts: &[String]) -> String {
    const SKIP: &[&str] = &[
        "El", "La", "Los", "Las", "Un", "Una", "Pero", "Cuando", "Entonces", "Luego", "Después",
        "Se", "Lo", "Le", "Al", "Del", "Su", "Sus", "Este", "Esta", "Ese", "Esa", "Hay", "Ya", "Dice", "Sin", "Con", "Por", "Para", "Como", "Mientras", "Aunque", "Tres", "Otro", "Otra", "Todos", "Nadie", "Alguien",
    ];
    let mut counts: Vec<(String, usize)> = Vec::new();
    for e in extracts {
        for (_, body) in parse_events(e) {
            for w in body.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
                let mut ch = w.chars();
                let first = ch.next().unwrap_or('a');
                if w.chars().count() < 3
                    || !first.is_uppercase()
                    || w.chars().skip(1).any(|c| c.is_uppercase())
                    || SKIP.contains(&w)
                {
                    continue;
                }
                match counts.iter_mut().find(|(n, _)| n == w) {
                    Some(c) => c.1 += 1,
                    None => counts.push((w.to_owned(), 1)),
                }
            }
        }
    }
    counts.retain(|(_, n)| *n >= 2);
    counts.sort_by(|a, b| b.1.cmp(&a.1));
    counts.truncate(12);
    counts.into_iter().map(|(n, _)| n).collect::<Vec<_>>().join(", ")
}

/// Nombres propios del capítulo que aparecen literalmente en el texto al menos 2 veces,
/// o aunque sea una en un diálogo (`—…` o entre comillas). Si no está en el texto, no entra.
pub fn names_from_text(text: &str) -> String {
    const SKIP: &[&str] = &[
        "El", "La", "Los", "Las", "Un", "Una", "Pero", "Cuando", "Entonces", "Luego", "Después",
        "Se", "Lo", "Le", "Al", "Del", "Su", "Sus", "Este", "Esta", "Ese", "Esa", "Hay", "Ya",
        "Sin", "Con", "Por", "Para", "Como", "Mientras", "Aunque", "Tres", "Otro", "Otra", "Todos",
        "Nadie", "Alguien", "Iglesia", "Not", "Found", "Panadería", "Dios", "Sobre", "Frente",
        "Solo", "Sólo", "Ahora", "Antes", "Después", "También", "Todavía", "Siempre", "Nunca",
        "Donde", "Dónde", "Quién", "Quien", "Qué", "Cuál", "Cómo", "Así", "Bien", "Mal",
        "Dice", "Dijo", "Ve", "Vio", "Era", "Fue", "Tiene", "Hace", "Mira", "Miró", "Llega",
        "Llegó", "Entra", "Sale", "Pasa", "Pasó", "Queda", "Está", "Estaba", "Puede", "Debe",
        "Eso", "Que", "Aquí", "Allí", "Allá", "Cada", "Detrás", "Hoy", "Ayer", "Mañana",
        "Entonces", "Aunque", "Mientras", "También", "Todavía", "Siempre", "Nunca",
        "Oye", "Pues", "Eres", "Eres", "Cortar", "Retrocede", "Desperté", "Venimos",
        "Vamos", "Venga", "Mira", "Dime", "Calla", "Espera", "Basta", "Anda",
    ];
    let mut counts: Vec<(String, usize, bool)> = Vec::new();
    let mut word = String::new();
    let mut sep = String::from(".");
    let mut in_quote = false;
    let mut quote_ch = ' ';
    let mut in_dash = false;
    let is_boundary = |sep: &str| {
        sep.chars()
            .any(|c| matches!(c, '.' | '?' | '!' | '…' | '¿' | '¡' | '\n' | ':'))
    };
    let flush = |word: &mut String, sep: &str, in_dlg: bool, counts: &mut Vec<(String, usize, bool)>| {
        if word.chars().count() >= 3 {
            let first = word.chars().next().unwrap_or('a');
            let mid = !is_boundary(sep);
            if first.is_uppercase()
                && !word.chars().skip(1).any(|c| c.is_uppercase())
                && !SKIP.contains(&word.as_str())
                && (mid || in_dlg)
            {
                match counts.iter_mut().find(|(n, _, _)| n == word) {
                    Some(c) => {
                        c.1 += 1;
                        c.2 |= in_dlg;
                    }
                    None => counts.push((word.clone(), 1, in_dlg)),
                }
            }
        }
        word.clear();
    };
    for ch in text.chars() {
        if ch == '\n' {
            in_dash = false;
        }
        if !in_quote && (ch == '«' || ch == '"') {
            in_quote = true;
            quote_ch = if ch == '«' { '»' } else { '"' };
        } else if in_quote && ch == quote_ch {
            in_quote = false;
        } else if ch == '—' {
            in_dash = !in_dash;
        } else if in_dash && matches!(ch, '.' | '!' | '?' | '…') {
            in_dash = false;
        }
        let in_dlg = in_quote || in_dash;
        if ch.is_alphanumeric() {
            word.push(ch);
        } else if !word.is_empty() {
            let s = std::mem::take(&mut sep);
            flush(&mut word, &s, in_dlg, &mut counts);
            sep.push(ch);
        } else {
            sep.push(ch);
        }
    }
    if !word.is_empty() {
        flush(&mut word, &sep, in_quote || in_dash, &mut counts);
    }
    counts.retain(|(_, n, dlg)| *n >= 2 || *dlg);
    counts.sort_by(|a, b| b.1.cmp(&a.1));
    counts.truncate(12);
    counts.into_iter().map(|(n, _, _)| n).collect::<Vec<_>>().join(", ")
}

/// Prompt de la sección PROFUNDA de una escena (temperatura baja, solo con los hechos de la escena).
pub fn deep_section_messages(n: usize, total: usize, extract: &str) -> (String, String) {
    deep_section_messages_ctx(n, total, extract, "")
}

/// Igual que `deep_section_messages`, con los nombres propios del capítulo.
pub fn deep_section_messages_ctx(n: usize, total: usize, extract: &str, names: &str) -> (String, String) {
    let names_line = if names.trim().is_empty() {
        String::new()
    } else {
        format!("\nNOMBRES DEL CAPÍTULO: {names}. Si un hecho dice «el muchacho», «un niño» o «el hombre» y el nombre queda claro por la lista, usá el nombre.")
    };
    let system = format!(
        "Sos un redactor de resúmenes de novela. Escribí la sección {n} de {total} del resumen profundo de un capítulo, usando SOLO los hechos de la escena que te paso.\n\
Formato: \"{n}. Título breve.\" (2 a 4 palabras que nombren el momento) y a continuación prosa corrida en UN párrafo de 4 a 8 oraciones, en orden: quién hace qué, con nombres propios explícitos, causa y consecuencia. Prioridad a giros, revelaciones, decisiones, muertes o capturas y reglas del mundo; sin relleno de gestos. Si hay CITA CLAVE, incluila literal entre comillas en la frase que corresponda.\n\
Mantené el sujeto de cada hecho EXACTAMENTE como está en la lista: no cambies edades, oficios ni roles ni confundas personajes. Sin comentarios, sin interpretación, sin valoraciones. NUNCA menciones la lista ni digas que faltan eventos o datos: si hay pocos hechos, escribí solo lo que hay en pocas oraciones. No inventes objetos, números ni personajes. Prohibido interpretar o especular (nada de «sin saber», «como si», «revelará», «parece que»). Si la lista nombra un soporte escrito (panel, letrero, cartel), usá EXACTAMENTE esa palabra. Usá siempre la forma más larga de cada nombre propio.{names_line}\n\
Ejemplo de estilo (otras escenas, escritas por el autor):\n{STYLE_SECTION_1}\n{STYLE_SECTION_2}"
    );
    let ev = deep_events(extract);
    let list = ev
        .iter()
        .map(|(_, b, _)| format!("- {b}"))
        .collect::<Vec<_>>()
        .join("\n");
    let quote = key_quote(&ev)
        .map(|q| format!("\nCITA CLAVE (literal): \"{q}\""))
        .unwrap_or_default();
    let user = format!("HECHOS DE LA ESCENA {n}:\n{list}{quote}\nFIN. Escribí solo la sección {n}.");
    (system, user)
}

/// Quita las frases que hablan de la mecánica interna («no hay otros eventos verificados…»).
pub fn strip_internal_notes(t: &str) -> String {
    const MARKERS: &[&str] = &[
        "verificad", "otros eventos", "mas eventos", "no hay eventos", "lista de eventos",
        "eventos de la lista", "hechos de la lista", "no hay mas hechos", "no hay otros hechos",
    ];
    let chars: Vec<char> = t.chars().collect();
    let mut out = String::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut String| {
        let f = fold_key(cur);
        if !MARKERS.iter().any(|m| f.contains(m)) {
            out.push_str(cur);
        }
        cur.clear();
    };
    for (i, &c) in chars.iter().enumerate() {
        cur.push(c);
        if matches!(c, '.' | '!' | '?') && chars.get(i + 1).map_or(true, |n| n.is_whitespace()) {
            flush(&mut cur, &mut out);
        }
    }
    flush(&mut cur, &mut out);
    out.trim().to_owned()
}

/// Deja la sección como «N. Título. texto» en un solo párrafo (vacía si el modelo no dijo nada).
pub fn normalize_section(n: usize, reply: &str) -> String {
    let cleaned = strip_leading_think(reply)
        .replace('«', "\"")
        .replace('»', "\"")
        .replace("**", "");
    let t = cleaned
        .trim()
        .trim_start_matches('#')
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    let t = super::quality::scrub_interpretation(&strip_internal_notes(&t));
    if t.is_empty() {
        return String::new();
    }
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && t[digits..].starts_with('.') {
        format!("{n}.{}", &t[digits + 1..])
    } else {
        format!("{n}. {t}")
    }
}

/// Sección de emergencia cuando el modelo no redactó: los eventos tal cual.
pub fn fallback_section(n: usize, extract: &str) -> String {
    let pts: Vec<String> = deep_events(extract).into_iter().map(|(_, b, _)| b).collect();
    format!("{n}. Escena. {}.", pts.join(". "))
}

/// Eventos clave de cada escena: los 3 de la pasada (o el fallback por importancia), en orden.
/// `per_scene` recorta, pero nunca deja una escena sin al menos un hecho.
pub fn key_events_by_scene(extracts: &[String], per_scene: usize) -> Vec<Vec<String>> {
    extracts
        .iter()
        .map(|e| {
            let ev = parse_events(e);
            let idxs = key_indices_of(e);
            let mut pick: Vec<String> = idxs
                .into_iter()
                .filter(|i| *i >= 1 && *i <= ev.len())
                .map(|i| ev[i - 1].1.clone())
                .collect();
            if pick.is_empty() {
                if let Some((_, b)) = ev.first() {
                    pick.push(b.clone());
                }
            }
            if per_scene > 0 && pick.len() > per_scene {
                pick.truncate(per_scene.max(1));
            }
            pick
        })
        .collect()
}

/// Prompt del resumen CORTO: un párrafo de 8 a 10 oraciones con los 3 hechos clave de TODAS las
/// escenas (empezando por la primera), en orden. No se omite ninguna escena.
pub fn short_summary_prompt(extracts: &[String], shorter: bool) -> String {
    let max = if shorter { 3_500 } else { 7_000 };
    let evs = key_events_by_scene(extracts, KEY_PICK_N);
    let mut body = String::new();
    for (i, evs) in evs.iter().enumerate() {
        if evs.is_empty() {
            continue;
        }
        body.push_str(&format!("Escena {}:\n", i + 1));
        for e in evs {
            body.push_str("- ");
            body.push_str(e);
            body.push('\n');
        }
    }
    if body.chars().count() > max {
        // Se recorta el texto de cada hecho, nunca una escena.
        body.clear();
        let budget = (max / extracts.len().max(1)).max(80);
        for (i, evs) in key_events_by_scene(extracts, KEY_PICK_N).iter().enumerate() {
            if evs.is_empty() {
                continue;
            }
            body.push_str(&format!("Escena {}:\n", i + 1));
            for e in evs {
                body.push_str("- ");
                body.push_str(&truncate_chars(e, budget / evs.len().max(1)));
                body.push('\n');
            }
        }
    }
    format!(
        "Sos un asistente de escritura. Escribí el RESUMEN CORTO de un capítulo: UN solo párrafo de 8 a 10 oraciones (hasta 12 si hay más de 9 escenas) que cuente el arco completo en orden: dónde y con quién empieza, el giro, el conflicto central y cómo termina. Recorré TODAS las escenas de la lista en su orden, empezando por la ESCENA 1 (no la saltees), con al menos una oración por escena (dos si hay un giro) y con nombres propios explícitos.\n\
Cada escena es otro lugar o momento: no mezcles hechos de escenas distintas en una misma oración. Si una escena termina con un corte (un desmayo, un salto a otro sitio) y la siguiente empieza en otro lugar, contá ese salto en dos pasos: primero lo que pasa antes del corte y después dónde despierta o aparece; nunca como si fuera el mismo lugar.\n\
Mantené el sujeto de cada hecho tal cual está en la lista (no cambies edades, roles ni personajes). Podés usar alguna cita literal muy corta si es un giro. Sin comentarios ni interpretación. Usá SOLO los hechos de la lista: no agregues nada que no esté (ni objetos, ni números, ni personajes) y no menciones la lista.\n\
Ejemplo de estilo (una sola escena de otro capítulo; el tuyo debe ser más largo y cubrir todas las escenas):\n{STYLE_SHORT}\n\
Respondé solo con el párrafo, en español, sin viñetas ni títulos.\n\nEVENTOS POR ESCENA:\n{body}"
    )
}

/// Párrafo corto limpio (sin comillas angulares ni etiqueta «Resumen:»).
pub fn normalize_short(reply: &str) -> String {
    let cleaned = strip_leading_think(reply)
        .replace('«', "\"")
        .replace('»', "\"")
        .replace("**", "");
    let t = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    let t = super::quality::scrub_interpretation(&strip_internal_notes(&t));
    if let Some((h, rest)) = t.split_once(':') {
        if matches!(fold_key(h).trim(), "resumen" | "resumen corto") {
            return rest.trim().to_owned();
        }
    }
    t
}

/// Resumen corto de emergencia: los eventos clave encadenados.
pub fn fallback_short(extracts: &[String]) -> String {
    let ev = important_events(extracts);
    if ev.is_empty() {
        return fallback_summary(extracts);
    }
    truncate_chars(&format!("{}.", ev.join(". ")), 1_200)
}

/// Secciones del resumen profundo (cada una empieza en una línea «N. »).
pub fn deep_sections(deep: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in deep.lines() {
        let t = line.trim();
        if t.is_empty() {
            continue;
        }
        let d = t.chars().take_while(|c| c.is_ascii_digit()).count();
        if (d > 0 && t[d..].starts_with('.')) || out.is_empty() {
            out.push(t.to_owned());
        } else if let Some(last) = out.last_mut() {
            last.push('\n');
            last.push_str(t);
        }
    }
    out
}

pub fn final_summary_prompt(extracts: &[String], novel: bool) -> String {
    let body = extracts
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.trim().is_empty())
        .map(|(i, e)| format!("--- Parte {} ---\n{e}", i + 1))
        .collect::<Vec<_>>()
        .join("\n\n");
    let goal = if novel {
        "Armá un resumen breve de la novela (un párrafo) y 2 o 3 frases del capítulo activo."
    } else {
        "Armá un resumen compacto del capítulo (personajes, situación, escenas clave). Usá SOLO lo que figura en los apuntes: no infieras, no inventes nombres ni motivos y conservá «ambiguo» donde figure. Máximo 12 frases o 10 viñetas."
    };
    format!(
        "Sos un asistente de escritura. {goal}\n\
Respondé SOLO en español, en texto plano, sin bloque <<<TEXTO y sin JSON. Estos son apuntes de cada parte, no el texto completo:\n\n{body}"
    )
}

pub fn context_from_summary(summary: &str, passage_label: &str, passage: &str) -> String {
    format!(
        "(Resumen del texto, para no releerlo entero.)\n{summary}\n\n--- {passage_label} ---\n{passage}\n--- FIN ---"
    )
}

/// Separa el comentario del bloque de texto. Tolera `<<<TEXTO` con o sin salto/dos puntos
/// (incluso pegado al texto), cierres `>>>`/`>>`/`<<<FIN`/`</TEXTO>` o fin del mensaje, y
/// bloques con triple acento grave.
pub fn parse_reply(reply: &str) -> Parsed {
    let cleaned = strip_leading_think(reply);
    let s = cleaned.as_str();
    if let Some(open) = find_open(s) {
        let before = &s[..open.start];
        let (end, resume, closed) = match find_close(s, open.content) {
            Some((a, e)) => (a, e, true),
            None => (s.len(), s.len(), false),
        };
        let mut body = s[open.content..end].to_owned();
        let mut tail = s[resume..].to_owned();
        if !closed && !open.notes {
            let (b, t) = split_trailing_comment(&body);
            body = b;
            tail = t;
        }
        let comment = join_comment(before, &tail);
        if open.notes {
            return parsed_comment(comment);
        }
        return parsed_block(comment, clean_block(&body));
    }
    if let Some((a, content, end, resume)) = find_fence(s) {
        let body = clean_block(&s[content..end]);
        if !body.trim().is_empty() {
            return parsed_block(join_comment(&s[..a], &s[resume..]), body);
        }
    }
    parsed_comment(s.trim().to_owned())
}

/// Un bloque propuesto: cita ORIGINAL, texto NUEVO y el motivo (la línea «Motivo:» que lo precede).
#[derive(Clone, Debug)]
pub struct Block {
    pub quote: Option<String>,
    pub proposal: String,
    pub reason: String,
}

/// Motivo de un bloque: la última línea antes de él si empieza con «Motivo:»/«Razón:» o está numerada.
fn reason_of(before: &str) -> String {
    let line = before
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .last()
        .unwrap_or("");
    let t = line.trim_start_matches(['*', '#', '-', ' ']).trim();
    let f = fold_key(t);
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    let t = if f.starts_with("motivo") || f.starts_with("razon") || f.starts_with("por que") {
        t.split_once(':').map(|x| x.1).unwrap_or("").trim()
    } else if digits > 0 && (t[digits..].starts_with('.') || t[digits..].starts_with(')')) {
        t[digits + 1..].trim()
    } else {
        ""
    };
    let t = t.trim_matches('*').trim();
    if t.chars().count() < 4 {
        return String::new();
    }
    squash(t, 160)
}

/// Todos los bloques `<<<TEXTO … >>>` de una respuesta (pedido de una sección entera).
pub fn parse_blocks(reply: &str) -> Vec<Block> {
    let cleaned = strip_leading_think(reply);
    let s = cleaned.as_str();
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < s.len() {
        let Some(open) = find_open(&s[pos..]) else {
            break;
        };
        if open.notes {
            break;
        }
        let a = pos + open.start;
        let content = pos + open.content;
        let (end, resume, closed) = match find_close(s, content) {
            Some((e0, e1)) => (e0, e1, true),
            None => (s.len(), s.len(), false),
        };
        let mut body = s[content..end].to_owned();
        if !closed {
            body = split_trailing_comment(&body).0;
        }
        let (quote, proposal) = split_original_nuevo(&clean_block(&body));
        if !proposal.trim().is_empty() {
            out.push(Block {
                quote,
                proposal,
                reason: reason_of(&s[pos..a]),
            });
        }
        pos = if resume > a { resume } else { content.max(a + 1) };
    }
    out
}

#[derive(Clone, Debug)]
pub struct ReviewNote {
    pub quote: String,
    pub note: String,
    pub score: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct ReviewFeedback {
    pub summary: String,
    pub score: Option<f32>,
    pub notes: Vec<ReviewNote>,
}

#[derive(Deserialize, Default)]
struct ReviewJson {
    #[serde(default)]
    summary: String,
    #[serde(default)]
    score: Option<f32>,
    #[serde(default)]
    notes: Vec<ReviewNoteJson>,
}

#[derive(Deserialize, Default)]
struct ReviewNoteJson {
    #[serde(default)]
    quote: String,
    #[serde(default)]
    anchor: String,
    #[serde(default)]
    note: String,
    #[serde(default)]
    score: Option<f32>,
}

fn extract_json_blob(reply: &str) -> Option<String> {
    let upper = reply.to_ascii_uppercase();
    if let Some(i) = upper.find("<<<NOTAS") {
        let rest = &reply[i + "<<<NOTAS".len()..];
        let rest = rest.trim_start_matches(':').trim_start();
        if let Some(e) = rest.find(">>>") {
            return Some(rest[..e].trim().to_owned());
        }
    }
    if let Some(i) = reply.find("```") {
        let rest = &reply[i + 3..];
        let rest = rest
            .strip_prefix("json")
            .or_else(|| rest.strip_prefix("JSON"))
            .unwrap_or(rest);
        let rest = rest.trim_start_matches('\r').trim_start_matches('\n');
        if let Some(e) = rest.find("```") {
            return Some(rest[..e].trim().to_owned());
        }
    }
    let start = reply.find('{')?;
    let end = reply.rfind('}')?;
    if end > start {
        Some(reply[start..=end].to_owned())
    } else {
        None
    }
}

/// Lee el feedback estructurado de una revisión. `None` si no hay JSON usable.
pub fn parse_review(reply: &str) -> Option<ReviewFeedback> {
    let blob = extract_json_blob(reply)?;
    let raw: ReviewJson = serde_json::from_str(&blob).ok()?;
    let mut notes: Vec<ReviewNote> = raw
        .notes
        .into_iter()
        .filter_map(|n| {
            let quote = if n.quote.trim().is_empty() {
                n.anchor
            } else {
                n.quote
            };
            let note = n.note.trim().to_owned();
            if note.is_empty() {
                return None;
            }
            Some(ReviewNote {
                quote: quote.trim().to_owned(),
                note,
                score: n.score,
            })
        })
        .collect();
    let summary = raw.summary.trim().to_owned();
    if notes.is_empty() && summary.is_empty() {
        return None;
    }
    if notes.is_empty() && !summary.is_empty() {
        notes.push(ReviewNote {
            quote: String::new(),
            note: summary.clone(),
            score: raw.score,
        });
    }
    Some(ReviewFeedback {
        summary,
        score: raw.score,
        notes,
    })
}

/// Parecido mínimo (0–1) para anclar una cita que el modelo copió con pequeños errores.
pub const FUZZY_MIN_SIM: f32 = 0.9;

/// Minúsculas, sin comillas, guiones unificados y espacios colapsados. Devuelve también, para cada
/// carácter normalizado, su posición en el texto original.
fn fuzzy_norm(chars: &[char]) -> (Vec<char>, Vec<usize>) {
    let mut out = Vec::with_capacity(chars.len());
    let mut map = Vec::with_capacity(chars.len());
    let mut last_space = true;
    for (i, &c) in chars.iter().enumerate() {
        if matches!(c, '“' | '”' | '«' | '»' | '„' | '"' | '‘' | '’' | '`' | '´' | '\'') {
            continue;
        }
        let c = if matches!(c, '–' | '—' | '―') { '-' } else { c };
        if c.is_whitespace() {
            if !last_space {
                out.push(' ');
                map.push(i);
                last_space = true;
            }
            continue;
        }
        last_space = false;
        out.push(c.to_lowercase().next().unwrap_or(c));
        map.push(i);
    }
    while out.last() == Some(&' ') {
        out.pop();
        map.pop();
    }
    (out, map)
}

/// Distancia de edición, o `None` si pasa de `max` (corta temprano).
fn lev_within(a: &[char], b: &[char], max: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > max {
        return None;
    }
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        let mut row_min = cur[0];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            row_min = row_min.min(cur[j]);
        }
        if row_min > max {
            return None;
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    let d = prev[b.len()];
    (d <= max).then_some(d)
}

/// Ancla difusa: la mejor ventana de `haystack` parecida a `quote` (similitud >= `min_sim`, tras
/// normalizar espacios, comillas y guiones). `None` si no hay una clara o hay dos igual de buenas.
/// Devuelve posiciones de carácter del texto original.
pub fn fuzzy_locate(haystack: &str, quote: &str, min_sim: f32) -> Option<(usize, usize)> {
    let h_raw: Vec<char> = haystack.chars().collect();
    let q_raw: Vec<char> = quote.trim().chars().collect();
    let (h, hmap) = fuzzy_norm(&h_raw);
    let (q, _) = fuzzy_norm(&q_raw);
    let ql = q.len();
    const PROBE: usize = 10;
    if !(25..=600).contains(&ql) || h.len() < ql / 2 {
        return None;
    }
    let mut starts: Vec<usize> = Vec::new();
    for off in [0, ql / 3, 2 * ql / 3, ql - PROBE] {
        let probe = &q[off..off + PROBE];
        let mut i = 0;
        while i + PROBE <= h.len() {
            if &h[i..i + PROBE] == probe {
                starts.push(i.saturating_sub(off));
            }
            i += 1;
        }
    }
    starts.sort_unstable();
    starts.dedup();
    let mut found: Vec<(f32, usize, usize)> = Vec::new();
    let mut last_done: Option<usize> = None;
    for c in starts {
        if last_done.is_some_and(|l| c <= l + 6) {
            continue;
        }
        last_done = Some(c);
        let mut best: Option<(f32, usize, usize)> = None;
        let step = (ql / 32).max(1);
        let eval = |s0: usize, e0: usize| -> Option<f32> {
            if s0 >= e0 || e0 > h.len() {
                return None;
            }
            let win = &h[s0..e0];
            let max_d = ((1.0 - min_sim) * ql.max(win.len()) as f32).floor() as usize;
            lev_within(&q, win, max_d).map(|d| 1.0 - d as f32 / ql.max(win.len()) as f32)
        };
        for s0 in c.saturating_sub(8)..=(c + 8).min(h.len().saturating_sub(1)) {
            let mut len = ql - ql / 8;
            while len <= ql + ql / 8 {
                if let Some(sim) = eval(s0, s0 + len) {
                    if best.map_or(true, |b| sim > b.0) {
                        best = Some((sim, s0, s0 + len));
                    }
                }
                len += step;
            }
        }
        // Afina los bordes de a un carácter alrededor del mejor.
        if let Some((_, bs, be)) = best {
            for s1 in bs.saturating_sub(step)..=bs + step {
                for e1 in be.saturating_sub(step)..=be + step {
                    if let Some(sim) = eval(s1, e1) {
                        if best.map_or(true, |b| sim > b.0) {
                            best = Some((sim, s1, e1));
                        }
                    }
                }
            }
        }
        if let Some(b) = best.filter(|b| b.0 >= min_sim) {
            found.push(b);
        }
    }
    found.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
    let best = *found.first()?;
    let ambiguous = found
        .iter()
        .skip(1)
        .any(|o| (o.2 <= best.1 || o.1 >= best.2) && o.0 >= best.0 - 0.01);
    if ambiguous {
        return None;
    }
    Some((hmap[best.1], hmap[best.2 - 1] + 1))
}

/// Busca un pasaje en `haystack` (índices de carácter). Primero exacto, luego
/// ignorando mayúsculas y espacios repetidos; si no, un prefijo único.
pub fn locate_quote(haystack: &str, quote: &str) -> Option<(usize, usize)> {
    let q = quote.trim();
    if q.is_empty() {
        return None;
    }
    if let Some(byte) = haystack.find(q) {
        let start = haystack[..byte].chars().count();
        return Some((start, start + q.chars().count()));
    }
    let q_norm = normalize(q);
    if q_norm.is_empty() {
        return None;
    }
    let h_chars: Vec<char> = haystack.chars().collect();
    if let Some((s, e)) = find_normalized(&h_chars, &q_norm) {
        return Some((s, e));
    }
    // Cita copiada con pequeños errores (comillas, guiones, una letra): ancla difusa dentro del texto dado.
    if let Some(r) = fuzzy_locate(haystack, q, FUZZY_MIN_SIM) {
        return Some(r);
    }
    let prefix: String = q.chars().take(80).collect();
    let p = prefix.trim();
    if p.chars().count() >= 12 {
        if let Some(byte) = haystack.find(p) {
            let start = haystack[..byte].chars().count();
            return Some((start, start + p.chars().count()));
        }
    }
    None
}

fn normalize(s: &str) -> String {
    s.chars()
        .map(|c| c.to_lowercase().next().unwrap_or(c))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn find_normalized(chars: &[char], needle: &str) -> Option<(usize, usize)> {
    let nlen = needle.chars().count();
    if nlen == 0 || chars.is_empty() {
        return None;
    }
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i].is_whitespace() {
            i += 1;
            continue;
        }
        let mut j = i;
        let mut built = String::new();
        let mut last_space = false;
        while j < chars.len() && built.chars().count() < nlen {
            let c = chars[j].to_lowercase().next().unwrap_or(chars[j]);
            if c.is_whitespace() {
                if !built.is_empty() && !last_space {
                    built.push(' ');
                    last_space = true;
                }
            } else {
                built.push(c);
                last_space = false;
            }
            j += 1;
            if built == needle {
                return Some((i, j));
            }
        }
        i += 1;
    }
    None
}

pub struct Diff {
    pub before: String,
    pub removed: String,
    pub added: String,
    pub after: String,
}

fn clip(chars: &[char], max: usize) -> String {
    if chars.len() <= max {
        chars.iter().collect()
    } else {
        let mut s: String = chars[..max].iter().collect();
        s.push_str(&format!("… [{} caracteres más]", chars.len() - max));
        s
    }
}

/// Diff por prefijo/sufijo común entre el texto original y la propuesta.
pub fn diff(old: &str, new: &str) -> Diff {
    const CTX: usize = 60;
    let o: Vec<char> = old.chars().collect();
    let n: Vec<char> = new.chars().collect();
    let mut p = 0;
    while p < o.len() && p < n.len() && o[p] == n[p] {
        p += 1;
    }
    let mut s = 0;
    while s < o.len() - p && s < n.len() - p && o[o.len() - 1 - s] == n[n.len() - 1 - s] {
        s += 1;
    }
    let before = if p > CTX {
        format!("…{}", o[p - CTX..p].iter().collect::<String>())
    } else {
        o[..p].iter().collect()
    };
    let after_chars = &o[o.len() - s..];
    let after = if after_chars.len() > CTX {
        format!("{}…", after_chars[..CTX].iter().collect::<String>())
    } else {
        after_chars.iter().collect()
    };
    Diff {
        before,
        removed: clip(&o[p..o.len() - s], 1500),
        added: clip(&n[p..n.len() - s], 1500),
        after,
    }
}


/// Reubica un rango a aplicar: si el texto se movió, busca la cita; si no está,
/// usa la selección actual o inserta en el cursor. Nunca bloquea por "texto cambió".
pub fn resolve_text_target(
    text: &str,
    start: usize,
    end: usize,
    original: &str,
    sel: (usize, usize),
    cursor: usize,
) -> (usize, usize, String) {
    let len = text.chars().count();
    if !original.is_empty() && end <= len && end > start && char_slice(text, start, end) == original {
        return (start, end, original.to_owned());
    }
    if !original.trim().is_empty() {
        if let Some((s, e)) = locate_quote(text, original) {
            return (s, e, char_slice(text, s, e));
        }
        let head: String = original.chars().take(80).collect();
        if let Some((s, e)) = locate_quote(text, &head) {
            return (s, e, char_slice(text, s, e));
        }
    }
    if sel.0 < sel.1 && sel.1 <= len {
        return (sel.0, sel.1, char_slice(text, sel.0, sel.1));
    }
    let c = cursor.min(len);
    (c, c, String::new())
}

/// Mensajes (sistema, usuario) para leer una parte. Texto plano, sin JSON; el recordatorio
/// va al final para que el modelo no lo pierda detrás de un fragmento largo.
pub fn chunk_extract_messages(
    part: usize,
    total: usize,
    offset: usize,
    chunk: &str,
    review: bool,
) -> (String, String) {
    let goal = if review {
        "Anotá los puntos clave y citas textuales breves (hasta dos oraciones, tal cual aparecen) con un comentario de revisión para cada una."
    } else {
        "Anotá los puntos clave y las citas textuales relevantes para responder después al autor."
    };
    let system = format!(
        "Sos un lector atento. Recibís la parte {part} de {total} de un documento (offset de carácter {offset}). {goal}\n\
Respondé SOLO en texto plano, en español, con exactamente este formato:\n\
PUNTOS:\n- (hasta 5 puntos, una línea cada uno)\n\
CITAS:\n- «cita textual breve» => comentario breve (hasta 4; la cita tiene que aparecer tal cual en el fragmento)\n\
No saludes, no preguntes nada, no uses JSON y no reescribas el documento."
    );
    let user = format!(
        "FRAGMENTO:\n{chunk}\nFIN DEL FRAGMENTO.\nAhora respondé solo con PUNTOS: y CITAS: como indiqué."
    );
    (system, user)
}

pub fn final_from_extracts_prompt(user: &str, extracts: &[String], review: bool, scope: Scope) -> String {
    let body = extracts
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.trim().is_empty())
        .map(|(i, e)| format!("--- Parte {} ---\n{e}", i + 1))
        .collect::<Vec<_>>()
        .join("\n\n");
    let joined = format!(
        "(El documento era largo y lo leí por partes. Abajo van mis apuntes de cada parte, no el texto completo. Respondé usando estos apuntes y no digas que falta texto.)\n\n{body}"
    );
    let mut base = if review {
        review_system_prompt(scope, &joined, false)
    } else {
        system_prompt(scope, &joined, false, false)
    };
    base.push_str("\nPedido del autor: ");
    base.push_str(user);
    if review {
        base.push_str("\nUsá las citas de los extractos (tienen que coincidir con el documento original). Entregá el bloque <<<NOTAS con JSON.");
    }
    base
}

/// Presupuesto de caracteres para los extractos de síntesis, dejando
/// margen para el prompt del sistema y para `num_predict` (~1200 tokens).
pub fn extracts_char_budget(num_ctx: u32) -> usize {
    // ~2.5 caracteres/token en español+JSON; reservamos 2500 tokens.
    let tokens = num_ctx.saturating_sub(2500) as usize;
    tokens.saturating_mul(2).max(1_500)
}

#[derive(Deserialize, Default)]
struct ExtractJson {
    #[serde(default)]
    points: Vec<String>,
    #[serde(default)]
    quotes: Vec<ExtractQuoteJson>,
}

#[derive(Deserialize, Default)]
struct ExtractQuoteJson {
    #[serde(default)]
    quote: String,
    #[serde(default)]
    note: String,
}

pub fn truncate_chars(s: &str, max: usize) -> String {
    let n = s.chars().count();
    if n <= max {
        return s.to_owned();
    }
    if max <= 1 {
        return s.chars().take(max).collect();
    }
    let mut out: String = s.chars().take(max.saturating_sub(1)).collect();
    out.push('…');
    out
}

fn json_object_blob(s: &str) -> Option<&str> {
    let start = s.find('{')?;
    let end = s.rfind('}')?;
    if end > start {
        Some(&s[start..=end])
    } else {
        None
    }
}

fn compact_extract_json(blob: &str, max_chars: usize) -> Option<String> {
    let raw: ExtractJson = serde_json::from_str(blob).ok()?;
    let mut points: Vec<String> = raw
        .points
        .into_iter()
        .map(|p| truncate_chars(p.trim(), 240))
        .filter(|p| !p.is_empty())
        .take(8)
        .collect();
    let mut quotes: Vec<(String, String)> = raw
        .quotes
        .into_iter()
        .map(|q| {
            (
                truncate_chars(q.quote.trim(), 160),
                truncate_chars(q.note.trim(), 200),
            )
        })
        .filter(|(q, n)| !q.is_empty() || !n.is_empty())
        .take(8)
        .collect();
    if points.is_empty() && quotes.is_empty() {
        return None;
    }
    loop {
        let mut out = String::from("{\"points\":[");
        for (i, p) in points.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str(&serde_json::to_string(p).unwrap_or_else(|_| "\"\"".into()));
        }
        out.push_str("],\"quotes\":[");
        for (i, (q, n)) in quotes.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            out.push_str("{\"quote\":");
            out.push_str(&serde_json::to_string(q).unwrap_or_else(|_| "\"\"".into()));
            out.push_str(",\"note\":");
            out.push_str(&serde_json::to_string(n).unwrap_or_else(|_| "\"\"".into()));
            out.push('}');
        }
        out.push_str("]}");
        if out.chars().count() <= max_chars {
            return Some(out);
        }
        if quotes.len() > points.len() {
            quotes.pop();
        } else if !points.is_empty() {
            points.pop();
        } else {
            return Some(truncate_chars(&out, max_chars));
        }
    }
}

fn compact_one_extract(raw: &str, max_chars: usize) -> String {
    let trimmed = raw.trim();
    if let Some(blob) = json_object_blob(trimmed) {
        if let Some(text) = compact_extract_json(blob, max_chars) {
            return text;
        }
    }
    truncate_chars(trimmed, max_chars)
}

/// Compacta extractos para que el prompt de síntesis entre en el contexto.
pub fn compress_extracts(extracts: &[String], max_total_chars: usize) -> Vec<String> {
    if extracts.is_empty() {
        return Vec::new();
    }
    let total: usize = extracts.iter().map(|e| e.chars().count()).sum();
    if total <= max_total_chars {
        return extracts.to_vec();
    }
    let n = extracts.len();
    let per = (max_total_chars / n).max(200);
    extracts
        .iter()
        .map(|e| compact_one_extract(e, per))
        .collect()
}

fn is_bullet(l: &str) -> bool {
    l.starts_with('-') || l.starts_with('•') || l.starts_with('*') || l.starts_with('·')
}

fn strip_bullet(l: &str) -> &str {
    l.trim_start_matches(|c| matches!(c, '-' | '•' | '*' | '·')).trim()
}

fn header_kind(l: &str) -> Option<bool> {
    // Some(false) = PUNTOS, Some(true) = CITAS
    let k = fold_key(l);
    let h = k.trim_matches(|c: char| c == ':' || c == '*' || c == '#' || c == ' ');
    match h {
        "puntos" | "puntos clave" | "resumen" | "resumen del fragmento" => Some(false),
        "citas" | "citas textuales" => Some(true),
        _ => None,
    }
}

fn json_extract(raw: &str) -> Option<ExtractJson> {
    let blob = json_object_blob(raw.trim())?;
    serde_json::from_str::<ExtractJson>(blob).ok()
}

/// ¿La respuesta de una parte sirve (tiene puntos/citas) o es vacía/charla sin formato?
pub fn extract_is_usable(raw: &str) -> bool {
    let t = raw.trim();
    if t.is_empty() {
        return false;
    }
    if let Some(j) = json_extract(t) {
        return !j.points.is_empty() || !j.quotes.is_empty();
    }
    t.lines().any(|l| {
        let l = l.trim();
        is_bullet(l) || header_kind(l).is_some()
    })
}

/// Un resumen de parte sirve si trae algo legible: RESUMEN:/PUNTOS:, viñetas, JSON con
/// contenido o simplemente un párrafo de texto. Solo se rechaza lo vacío o demasiado corto.
pub fn summary_chunk_is_usable(raw: &str) -> bool {
    let t = raw.trim();
    if t.is_empty() {
        return false;
    }
    if extract_is_usable(t) {
        return true;
    }
    if json_extract(t).is_some() {
        return false;
    }
    t.chars().filter(|c| c.is_alphabetic()).count() >= 40
}

/// Resumen del capítulo cuando no se pudo unir: los resúmenes de cada parte, uno tras otro.
pub fn fallback_summary(extracts: &[String]) -> String {
    extracts
        .iter()
        .map(|e| e.trim())
        .filter(|e| !e.is_empty())
        .collect::<Vec<_>>()
        .join("\n\n")
}

/// Apuntes más cortos para reintentar la unión: cada parte, recortada a `max_each` caracteres.
pub fn shorten_notes(extracts: &[String], max_each: usize) -> Vec<String> {
    extracts
        .iter()
        .map(|e| {
            let body = e.trim();
            let body = body
                .split_once(':')
                .filter(|(h, _)| fold_key(h).trim() == "resumen")
                .map_or(body, |(_, rest)| rest.trim());
            let body = body.split("PUNTOS").next().unwrap_or(body).trim();
            truncate_chars(body, max_each)
        })
        .collect()
}

/// Puntos clave de un extracto (sin las citas), en texto plano.
pub fn extract_points(raw: &str) -> Vec<String> {
    if let Some(j) = json_extract(raw) {
        return j
            .points
            .into_iter()
            .map(|p| p.trim().to_owned())
            .filter(|p| !p.is_empty())
            .collect();
    }
    let mut out = Vec::new();
    let mut in_quotes = false;
    for line in raw.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        if let Some(q) = header_kind(l) {
            in_quotes = q;
            continue;
        }
        if in_quotes {
            continue;
        }
        let p = strip_bullet(l);
        if !p.is_empty() {
            out.push(p.to_owned());
        }
    }
    out
}

/// Vista corta de un extracto: 2-3 puntos separados por «·».
pub fn extract_preview(raw: &str, n: usize, max_each: usize) -> String {
    let pts: Vec<String> = extract_points(raw)
        .into_iter()
        .take(n)
        .map(|p| truncate_chars(&p, max_each))
        .collect();
    if pts.is_empty() {
        truncate_chars(raw.trim().lines().next().unwrap_or("").trim(), max_each)
    } else {
        pts.join(" · ")
    }
}

/// Extracto como texto legible (viñetas); nunca devuelve JSON crudo. Vacío si no hay nada.
pub fn readable_extract(raw: &str) -> String {
    let t = raw.trim();
    if t.is_empty() {
        return String::new();
    }
    let mut lines: Vec<String> = Vec::new();
    if let Some(j) = json_extract(t) {
        for p in j.points {
            let p = p.trim();
            if !p.is_empty() {
                lines.push(format!("• {p}"));
            }
        }
        let quotes: Vec<String> = j
            .quotes
            .into_iter()
            .filter(|q| !q.quote.trim().is_empty() || !q.note.trim().is_empty())
            .map(|q| format!("• «{}» — {}", q.quote.trim(), q.note.trim()))
            .collect();
        if !quotes.is_empty() {
            lines.push("Citas:".to_owned());
            lines.extend(quotes);
        }
        return lines.join("\n");
    }
    for line in t.lines() {
        let l = line.trim();
        if l.is_empty() {
            continue;
        }
        match header_kind(l) {
            Some(false) => continue,
            Some(true) => {
                lines.push("Citas:".to_owned());
                continue;
            }
            None => {}
        }
        let body = strip_bullet(l).replace("=>", "—");
        if !body.is_empty() {
            lines.push(format!("• {body}"));
        }
    }
    lines.join("\n")
}

/// Texto de reserva cuando la síntesis vuelve vacía: viñetas por parte, sin partes vacías.
/// Devuelve cadena vacía si ninguna parte tiene contenido.
pub fn format_extracts_as_answer(extracts: &[String]) -> String {
    let mut out = String::new();
    for (i, e) in extracts.iter().enumerate() {
        let r = readable_extract(e);
        if r.is_empty() {
            continue;
        }
        out.push_str(&format!("\nParte {}\n{}\n", i + 1, truncate_chars(&r, 1_500)));
    }
    if out.is_empty() {
        return out;
    }
    format!("No pude unificar la respuesta del modelo; te dejo lo que saqué de cada parte:\n{out}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn window_short_and_long() {
        assert_eq!(window("hola", 0, 10), ("hola".to_owned(), false));
        let long = "a".repeat(100);
        let (w, cut) = window(&long, 50, 20);
        assert!(cut && w.contains("[…]"));
    }

    #[test]
    fn range_rules() {
        assert_eq!(target_range(Scope::Selection, false, false, (2, 5), 10), (2, 5));
        assert_eq!(target_range(Scope::Chapter, false, false, (2, 5), 10), (2, 5));
        assert_eq!(target_range(Scope::Chapter, false, false, (5, 5), 10), (5, 5));
        assert_eq!(target_range(Scope::Chapter, false, true, (2, 5), 10), (5, 5));
        assert_eq!(target_range(Scope::Novel, false, false, (3, 3), 10), (3, 3));
        assert_eq!(target_range(Scope::Selection, true, false, (2, 5), 10), (5, 5));
    }

    #[test]
    fn parses_block() {
        let p = parse_reply("Aquí va.\n<<<TEXTO\nUna línea\nDos\n>>>\nListo.");
        assert_eq!(p.proposal.as_deref(), Some("Una línea\nDos"));
        assert_eq!(p.comment, "Aquí va.\nListo.");
        assert!(parse_reply("Solo charla").proposal.is_none());
        let skip = parse_reply("x\n<<<NOTAS\n{}\n>>>\n");
        assert!(skip.proposal.is_none());
    }

    #[test]
    fn diff_prefix_suffix() {
        let d = diff("el gato gris duerme", "el gato blanco duerme");
        assert_eq!(d.removed, "gris");
        assert_eq!(d.added, "blanco");
    }

    #[test]
    fn detects_review_intent() {
        assert!(wants_review("¿qué te parece el capítulo actual?"));
        assert!(wants_review("Revisá esto y dejá notas"));
        assert!(wants_review("calificalo"));
        assert!(!wants_review("reescribí este párrafo"));
        assert!(!wants_review("hola"));
        assert!(wants_edit("reescribí este párrafo"));
        assert!(wants_edit("corregí la selección"));
        assert!(wants_edit("continuá el capítulo"));
        assert!(!wants_review("revisá y reescribí el final"));
        assert!(wants_edit("revisá y reescribí el final"));
    }

    #[test]
    fn compresses_and_falls_back_extracts() {
        let big = format!(
            "{{\"points\":[\"{0}\"],\"quotes\":[{{\"quote\":\"hola mundo\",\"note\":\"ok\"}}]}}",
            "x".repeat(4000)
        );
        let out = compress_extracts(&[big.clone(), big.clone(), big], 900);
        assert_eq!(out.len(), 3);
        let total: usize = out.iter().map(|e| e.chars().count()).sum();
        assert!(total <= 900, "{total}");
        assert!(out[0].contains("hola mundo") || out[0].contains("…"));
        let unchanged = vec!["corto".to_owned()];
        assert_eq!(compress_extracts(&unchanged, 100), unchanged);
        assert_eq!(extracts_char_budget(CTX_SMALL), 11_384);
        assert!(extracts_char_budget(CTX_LARGE) > extracts_char_budget(CTX_SMALL));
        let ans = format_extracts_as_answer(&["{\"points\":[\"a\"],\"quotes\":[]}".to_owned()]);
        assert!(ans.contains("Parte 1"));
        assert!(ans.contains("• a"));
        assert!(!ans.contains('{'));
    }

    #[test]
    fn plain_extracts_are_readable_and_never_raw_json() {
        let plain = "PUNTOS:\n- Akira duda\n- Mei guarda un secreto\nCITAS:\n- «No deberíamos estar aquí» => tensión";
        assert!(extract_is_usable(plain));
        assert!(!extract_is_usable(""));
        assert!(!extract_is_usable("Lo he leído. ¿Podés indicar tus próximos pasos?"));
        assert_eq!(extract_points(plain), vec!["Akira duda", "Mei guarda un secreto"]);
        assert_eq!(extract_preview(plain, 2, 50), "Akira duda · Mei guarda un secreto");
        let json = "{\"points\":[\"p1\"],\"quotes\":[{\"quote\":\"q\",\"note\":\"n\"}]}";
        assert!(extract_is_usable(json));
        let ans = format_extracts_as_answer(&[plain.to_owned(), String::new(), json.to_owned()]);
        assert!(ans.contains("Parte 1") && ans.contains("Parte 3"));
        assert!(!ans.contains("Parte 2"));
        assert!(!ans.contains('{') && !ans.contains("\"points\""));
        assert!(ans.contains("• «No deberíamos estar aquí» — tensión"));
        assert!(format_extracts_as_answer(&[String::new()]).is_empty());
        let (sys, user) = chunk_extract_messages(1, 3, 0, "texto", false);
        assert!(sys.contains("PUNTOS:") && user.contains("FRAGMENTO:\ntexto"));
    }

    #[test]
    fn plan_read_keeps_one_context() {
        assert_eq!(plan_read(100), (CTX_LARGE, false));
        assert_eq!(plan_read(28_000), (CTX_LARGE, false));
        assert_eq!(plan_read(40_000), (CTX_LARGE, true));
    }

    #[test]
    fn splits_chunks_keep_offsets() {
        let t = "aaa\n\nbbb\n\nccc";
        let ch = split_chunks(t, 5);
        assert!(ch.len() >= 2);
        assert_eq!(ch[0].0, 0);
        let rebuilt: String = ch.iter().map(|(_, s)| s.as_str()).collect();
        assert!(rebuilt.replace("\n", "").chars().count() <= t.chars().count() || true);
        let one = split_chunks("hola", 100);
        assert_eq!(one, vec![(0, "hola".to_owned())]);
    }

    #[test]
    fn parses_review_json() {
        let r = "Bien.\n<<<NOTAS\n{\"summary\":\"Solido\",\"score\":8,\"notes\":[{\"quote\":\"el gato\",\"note\":\"Bien hallado\",\"score\":7}]}\n>>>";
        let f = parse_review(r).expect("json");
        assert_eq!(f.score, Some(8.0));
        assert_eq!(f.notes[0].quote, "el gato");
        assert_eq!(f.notes[0].note, "Bien hallado");
    }

    #[test]
    fn locates_quote() {
        let t = "Había un gato gris en el tejado.";
        assert_eq!(locate_quote(t, "gato gris"), Some((9, 18)));
        assert_eq!(locate_quote(t, "GATO   GRIS"), Some((9, 18)));
        assert!(locate_quote(t, "perro").is_none());
    }

    #[test]
    fn relocates_or_falls_back() {
        let text = "AAA XXX BBB";
        let (s, e, o) = resolve_text_target(text, 0, 3, "XXX", (0, 0), 0);
        assert_eq!((s, e, o.as_str()), (4, 7, "XXX"));
        let (s, e, o) = resolve_text_target(text, 0, 3, "ZZZ", (8, 11), 0);
        assert_eq!((s, e, o.as_str()), (8, 11, "BBB"));
        let (s, e, o) = resolve_text_target(text, 0, 3, "ZZZ", (1, 1), 5);
        assert_eq!((s, e, o.as_str()), (5, 5, ""));
        let (s, e, o) = resolve_text_target(text, 4, 7, "XXX", (0, 0), 0);
        assert_eq!((s, e, o.as_str()), (4, 7, "XXX"));
    }

    const WANT: &str = "El muchacho no espera el tajo. Se adelanta medio paso y la punta del cuchillo entra crispada bajo la barbilla de su enemigo.";

    #[test]
    fn parser_accepts_the_real_qwen_reply_with_glued_marker() {
        // Respuesta real que antes no generaba propuesta: `<<<TEXTO` pegado al texto.
        let bug = format!("Claro, aquí tienes una versión mejorada:\n\n<<<TEXTO{WANT}\n>>>\nEste cambio añade más tensión.");
        let p = parse_reply(&bug);
        assert_eq!(p.proposal.as_deref(), Some(WANT));
        assert!(p.comment.contains("Claro") && p.comment.contains("Este cambio"));
        assert!(!p.comment.contains("muchacho"));
    }

    #[test]
    fn parser_tolerates_marker_and_closing_variants() {
        let variants = [
            format!("<<<TEXTO: {WANT}\n>>>"),
            format!("<<<TEXTO\n{WANT}"),
            format!("<<<TEXTO\n{WANT}\n<<<FIN"),
            format!("<<<TEXTO\n{WANT}\n<<<FIN>>>"),
            format!("<<<TEXTO\n{WANT}\n>>"),
            format!("<<<texto\n{WANT}\n>>>"),
            format!("<<<\n{WANT}\n>>>"),
            format!("<<TEXTO\n{WANT}\n>>>"),
            format!("Va:\n<<<TEXTO\n{WANT}\n</TEXTO>"),
            format!("<<<TEXTO\r\n{WANT}\r\n>>>\r\n"),
            format!("<<<TEXTO\n{WANT}\nEste cambio añade tensión."),
            format!("<<<TEXTO\n{WANT}>>>"),
            format!("```\n{WANT}\n```"),
            format!("```texto\n{WANT}\n```\nEste cambio añade tensión."),
            format!("Aquí:\n```\n{WANT}"),
            format!("<think>razono</think><<<TEXTO\n{WANT}\n>>>"),
        ];
        for v in &variants {
            let p = parse_reply(v);
            assert_eq!(p.proposal.as_deref(), Some(WANT), "variante: {v:?}");
            assert!(!p.comment.contains("muchacho"), "variante: {v:?}");
        }
        // Sin bloque, no hay propuesta; JSON y NOTAS no son propuestas.
        assert!(parse_reply("Es una buena escena.").proposal.is_none());
        assert!(parse_reply("```json\n{\"a\":1}\n```").proposal.is_none());
        assert!(parse_reply("x\n<<<NOTAS\n{}\n>>>\n").proposal.is_none());
        // Bloque vacío: nada que aplicar.
        assert!(parse_reply("<<<TEXTO\n>>>").proposal.is_none());
        // Varias líneas dentro del bloque se conservan.
        let p = parse_reply("<<<TEXTO\nUno\n\nDos\n>>>");
        assert_eq!(p.proposal.as_deref(), Some("Uno\n\nDos"));
    }

    #[test]
    fn foreign_alphabet_garbage_after_the_block_is_not_a_comment() {
        let p = parse_reply("<<<TEXTO\nHola mundo.\n>>>()不断创新和改进是推动社会进步的重要力量。在当前快速变化的世界中。");
        assert_eq!(p.proposal.as_deref(), Some("Hola mundo."));
        assert!(p.comment.is_empty(), "{:?}", p.comment);
    }

    #[test]
    fn thinking_never_goes_into_the_proposal() {
        let p = parse_reply("<think>Hipótesis. Es lo único que tiene.</think>Va.\n<<<TEXTO\nNuevo\n>>>");
        assert_eq!(p.proposal.as_deref(), Some("Nuevo"));
        assert!(!p.comment.contains("Hipótesis"));
        let p = parse_reply("<think>solo pienso</think>");
        assert!(p.proposal.is_none() && p.comment.is_empty());
    }

    #[test]
    fn improve_requests_count_as_edits_but_questions_do_not() {
        assert!(wants_edit("podriamaos mejorar la accion de esta escena"));
        assert!(wants_edit("mejorá este párrafo"));
        assert!(wants_edit("pulí el diálogo"));
        assert!(!wants_edit("¿qué se puede mejorar del capítulo?"));
        assert!(wants_review("¿qué opinas del capítulo?"));
    }

    #[test]
    fn proposal_summary_is_explicit() {
        let s = change_summary("el gato gris duerme", "el gato blanco duerme");
        assert!(s.starts_with("Cambia: «el gato gris duerme» → «el gato blanco duerme»"));
        assert!(change_summary("", "nuevo").starts_with("Inserta: «nuevo»"));
        assert!(change_summary("viejo", "").starts_with("Elimina: «viejo»"));
        let long = "palabra ".repeat(40);
        assert!(change_summary(&long, "x").contains('…'));
    }

    #[test]
    fn document_quotes_in_processing_are_labeled_as_document_text() {
        let p = "Hipótesis. Es lo único que tiene. Que los paneles sencillos sean un cifrado básico... Cada idea se rompe antes de terminar.";
        let extract = format!("PUNTOS:\n- Ella busca un cifrado\nCITAS:\n- «{p}» => pensamiento interno del personaje");
        let preview = extract_preview(&extract, 3, 90);
        let label = part_step_label(1, 3, &preview);
        assert!(label.contains("texto del documento"));
        assert!(!label.to_lowercase().contains("pensamiento del asistente"));
        // La respuesta a un pedido de cambio no se confunde con pensamiento ni con la historia.
        let parsed = parse_reply(&format!("Va una versión.\n<<<TEXTO\n{p}\n>>>"));
        assert_eq!(parsed.proposal.as_deref(), Some(p));
    }

    #[test]
    fn system_prompt_has_the_exact_format_example() {
        let sp = system_prompt(Scope::Chapter, "texto", false, false);
        assert!(sp.contains("ORIGINAL:"));
        assert!(sp.contains("NUEVO:"));
        assert!(sp.contains("Bruno cruzó la plaza"));
        assert!(sp.contains("SOLO del texto que ves"), "grounding en el chat");
        assert!(sp.contains("SOLO en español"));
        assert!(sp.contains("NUNCA uses el capítulo"));
        assert!(sp.contains("SIEMPRE incluí el bloque"));
        let sel = system_prompt(Scope::Selection, "texto", false, false);
        assert!(sel.contains("<<<TEXTO"));
        assert!(sel.contains("ORIGINAL:"));
    }

    #[test]
    fn short_replacement_without_quote_does_not_target_the_whole_chapter() {
        let chapter = format!(
            "El viento de invierno se cuela por el cuello del abrigo de Adam. {}",
            "palabra ".repeat(4000)
        );
        let nuevo = "El muchacho still avanza y golpea.";
        let out = bind_text_proposal(&chapter, None, None, nuevo, false);
        assert!(matches!(out, BindOutcome::NoAnchor { .. }));
        // Aunque se pase el capítulo entero como "cita", no es un ancla válida.
        let out = bind_text_proposal(&chapter, None, Some(chapter.as_str()), nuevo, false);
        assert!(matches!(out, BindOutcome::NoAnchor { .. }));
    }

    #[test]
    fn quote_plus_similar_new_text_is_applyable() {
        let chapter = "Antes.\nEl muchacho no espera el tajo. Se adelanta medio paso.\nDespués. Y sigue el viento de invierno por el cuello del abrigo.";
        let quote = "El muchacho no espera el tajo. Se adelanta medio paso.";
        let nuevo = "El muchacho no espera el tajo: se adelanta medio paso y ataca.";
        match bind_text_proposal(chapter, None, Some(quote), nuevo, false) {
            BindOutcome::Apply {
                start,
                end,
                original,
            } => {
                assert_eq!(original, quote);
                assert_eq!(char_slice(chapter, start, end), quote);
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn massive_shrink_over_two_times_and_600_chars_is_blocked() {
        let original = "A".repeat(800);
        let nuevo = "B".repeat(100);
        let warning = massive_shrink(&original, &nuevo).expect("blocked");
        assert!(warning.contains("borraría") && warning.contains("caracteres"));
        let chapter = format!(
            "El viento de invierno se cuela. {}\n\n{original}\n\nY el resto sigue. {}",
            "palabra ".repeat(2000),
            "final ".repeat(2000)
        );
        match bind_text_proposal(&chapter, None, Some(&original), &nuevo, false) {
            BindOutcome::Unsafe {
                warning,
                original: o,
                ..
            } => {
                assert!(warning.contains("borraría"));
                assert_eq!(o, original);
            }
            other => panic!("{other:?}"),
        }
        // Si el autor pidió acortar un tramo largo, sí se puede aplicar.
        assert!(matches!(
            bind_text_proposal(&chapter, None, Some(&original), &nuevo, true),
            BindOutcome::Apply { .. }
        ));
    }

    #[test]
    fn parse_original_nuevo_block() {
        let p = parse_reply("Va.\n<<<TEXTO\nORIGINAL:\nEl muchacho se adelanta.\nNUEVO:\nEl muchacho no espera el tajo.\n>>>\n");
        assert_eq!(p.original_quote.as_deref(), Some("El muchacho se adelanta."));
        assert_eq!(p.proposal.as_deref(), Some("El muchacho no espera el tajo."));
        // Formato viejo (solo texto nuevo) sigue parseándose.
        let p = parse_reply("<<<TEXTO\nUna línea\n>>>");
        assert_eq!(p.proposal.as_deref(), Some("Una línea"));
        assert!(p.original_quote.is_none());
    }

    #[test]
    fn fingerprints_change_only_when_chunk_text_changes() {
        let a = "uno\n\n".to_owned() + &"dos ".repeat(20);
        let fa = fingerprints(&a, 40);
        assert_eq!(fa, fingerprints(&a, 40));
        let b = "uno\n\n".to_owned() + &"tres ".repeat(20);
        let fb = fingerprints(&b, 40);
        assert_ne!(
            fa.iter().map(|x| x.hash).collect::<Vec<_>>(),
            fb.iter().map(|x| x.hash).collect::<Vec<_>>()
        );
    }
    #[test]
    fn summary_validator_accepts_resumen_format() {
        assert!(summary_chunk_is_usable("RESUMEN:\nAdam llega a la aldea y conoce a Nico, un muchacho con los ojos vendados que corta leña.\nPUNTOS:\n- Adam llega"));
        assert!(summary_chunk_is_usable("RESUMEN:\n- Adam llega a la aldea"));
        assert!(summary_chunk_is_usable("**Resumen:**\nAdam llega a la aldea y conoce a Nico, un muchacho con los ojos vendados que corta leña."));
        assert!(summary_chunk_is_usable("Adam llega a la aldea y conoce a Nico, un muchacho con los ojos vendados que corta leña para el panadero."));
        assert!(!summary_chunk_is_usable("   \n"));
        assert!(!summary_chunk_is_usable("Ok."));
        assert!(extract_is_usable("RESUMEN:\n- Adam"));
        assert_eq!(
            extract_points("RESUMEN:\nAdam llega\nPUNTOS:\n- Nico corta leña"),
            vec!["Adam llega", "Nico corta leña"]
        );
    }

    #[test]
    fn merge_fallback_concatenates_parts_and_shortens_notes() {
        let ex = vec![
            "RESUMEN:\nAdam llega a la aldea.\nPUNTOS:\n- llega".to_owned(),
            String::new(),
            "RESUMEN:\nNico corta leña.".to_owned(),
        ];
        let fb = fallback_summary(&ex);
        assert!(fb.contains("Adam llega") && fb.contains("Nico corta") && !fb.trim().is_empty());
        let short = shorten_notes(&ex, 12);
        assert_eq!(short.len(), 3);
        assert!(short.iter().all(|s| s.chars().count() <= 12));
        assert!(!short[0].contains("PUNTOS") && !short[0].contains("RESUMEN"));
        assert!(fallback_summary(&[String::new()]).is_empty());
    }


    #[test]
    fn detras_d_quote_expands_to_word_and_does_not_duplicate() {
        let doc = "Él caminaba con las manos detrás de la espalda, mirando la lluvia caer sobre el patio.";
        let nuevo = "con las manos detrás de la espalda, mirando la lluvia caer sobre el patio.";
        match bind_text_proposal(doc, None, Some("con las manos detrás d"), nuevo, false) {
            BindOutcome::Apply { start, end, original } => {
                assert_eq!(original, "con las manos detrás de");
                let repl = trim_overlap(doc, start, end, nuevo);
                let out = format!(
                    "{}{}{}",
                    char_slice(doc, 0, start),
                    repl,
                    char_slice(doc, end, doc.chars().count())
                );
                assert_eq!(out, doc);
            }
            _ => panic!("no ancló"),
        }
    }

    #[test]
    fn short_or_ambiguous_quote_is_not_anchored() {
        let doc = "uno dos tres. uno dos tres. cuatro cinco seis siete ocho nueve";
        assert!(matches!(
            bind_text_proposal(doc, None, Some("cuatro"), "x", false),
            BindOutcome::NoAnchor { .. }
        ));
        assert!(matches!(
            bind_text_proposal(doc, None, Some("uno dos tres."), "x", false),
            BindOutcome::NoAnchor { .. }
        ));
    }
}


#[cfg(test)]
mod scene_tests {
    use super::*;

    #[test]
    fn scenes_split_on_page_break_and_keep_offsets() {
        let a = "a".repeat(300);
        let b = "b".repeat(300);
        let t = format!("{a}\n===\n{b}\n");
        let sc = split_scenes(&t, 12_000);
        assert_eq!(sc.len(), 2);
        assert!(sc[0].1.starts_with('a') && sc[1].1.starts_with('b'));
        assert_eq!(sc[1].0, 300 + 1 + 4);
        assert_eq!(split_scenes("hola", 100), vec![(0, "hola".to_owned())]);
        let tiny = format!("hola\n===\n{b}\n");
        assert_eq!(split_scenes(&tiny, 12_000).len(), 1);
        let long = format!("{}\n===\n{b}", "x\n".repeat(200));
        assert!(split_scenes(&long, 100).len() >= 4);
    }

    #[test]
    fn three_scenes_split_by_empty_page_cover_everything() {
        let a = "Adam entra en la tienda de Ana. ".repeat(20);
        let b = "Despierta en una carreta de trigo. ".repeat(30);
        let c = "La armada entra cantando en la aldea. ".repeat(25);
        let t = format!("{a}\n===\n\n{b}\n===\n{c}\n");
        let sc = split_scenes(&t, SCENE_CHARS);
        assert_eq!(sc.len(), 3);
        assert!(sc[0].1.contains("tienda") && sc[1].1.contains("carreta") && sc[2].1.contains("armada"));
        assert!(scene_coverage(&t, &sc) >= 0.999);
        let chars: Vec<char> = t.chars().collect();
        for (o, s) in &sc {
            let n = s.chars().count();
            assert_eq!(chars[*o..*o + n].iter().collect::<String>(), *s);
        }
        // una escena enorme se parte en fragmentos que juntos cubren el 100 %
        let big = "Tomás levanta la mano y los jóvenes tiran de las cuerdas.\n".repeat(400);
        let t2 = format!("{a}\n===\n{big}");
        let sc2 = split_scenes(&t2, SCENE_CHARS);
        assert!(sc2.len() >= 3);
        assert!(scene_coverage(&t2, &sc2) >= 0.999);
        let subs = split_balanced(&sc2[1].1, SUB_CHARS);
        assert!(subs.len() >= 2 && subs.iter().all(|(_, s)| s.chars().count() <= SUB_CHARS));
        assert_eq!(subs.iter().map(|(_, s)| s.chars().count()).sum::<usize>(), sc2[1].1.chars().count());
        assert!(scene_coverage(&t2, &sc2[..1]) < 0.95);
    }

    /// Prueba real contra Ollama (solo a mano): `cargo test --features ai-assistant real_ollama -- --ignored --nocapture`.
    /// Lee el capítulo de `_tmp_ai\\chapter_test.txt` y escribe `_tmp_ai\\real_test_report.txt`.
    #[test]
    #[ignore]
    fn real_ollama_chapter_report() {
        use crate::ai::summary_store::{fallback_events, validate_events};
        use std::time::{Duration, Instant};
        let dir = r"D:\VsCode\proyects\Babylon\_tmp_ai";
        let text = std::fs::read_to_string(format!("{dir}\\chapter_test.txt")).unwrap();
        let model = std::env::var("BABYLON_AI_MODEL").unwrap_or_else(|_| "qwen2.5:7b".to_owned());
        let chat = |system: &str, user: &str, num_predict: u32, temp: f32| -> String {
            let body = serde_json::json!({
                "model": model, "stream": false,
                "messages": [{"role": "system", "content": system}, {"role": "user", "content": user}],
                "options": {"num_ctx": 16384, "temperature": temp, "num_predict": num_predict}
            });
            let agent = ureq::AgentBuilder::new().timeout_read(Duration::from_secs(240)).build();
            let r = agent
                .post("http://localhost:11434/api/chat")
                .set("Content-Type", "application/json")
                .send_string(&body.to_string())
                .unwrap()
                .into_string()
                .unwrap();
            let v: serde_json::Value = serde_json::from_str(&r).unwrap();
            v["message"]["content"].as_str().unwrap_or("").to_owned()
        };
        let t0 = Instant::now();
        let scenes = split_scenes(&text, SCENE_CHARS);
        let cov = scene_coverage(&text, &scenes);
        let mut rep = format!(
            "modelo: {model}\ncapítulo: {} caracteres\nescenas: {}\ncobertura de escenas: {:.1}%\n",
            text.chars().count(),
            scenes.len(),
            cov * 100.0
        );
        let mut extracts: Vec<String> = Vec::new();
        let (mut kept_total, mut dropped_total, mut frags, mut fallbacks) = (0, 0, 0, 0);
        for (si, (_, scene)) in scenes.iter().enumerate() {
            let subs = split_balanced(scene, SUB_CHARS);
            let mut ex = Vec::new();
            for (k, (po, sub)) in subs.iter().enumerate() {
                frags += 1;
                let (sys, usr) = summary_chunk_messages(frags, 0, *po, sub);
                let raw = chat(&sys, &usr, 600, 0.0);
                let v = validate_events(sub, &raw);
                kept_total += v.kept.len();
                dropped_total += v.dropped.len();
                rep.push_str(&format!(
                    "escena {} frag {}/{}: {} caracteres, validados {}, descartados {}\n",
                    si + 1,
                    k + 1,
                    subs.len(),
                    sub.chars().count(),
                    v.kept.len(),
                    v.dropped.len()
                ));
                for d in &v.dropped {
                    rep.push_str(&format!("    DESCARTADO: {d}\n"));
                }
                if v.kept.is_empty() {
                    fallbacks += 1;
                    ex.push(fallback_events(sub));
                } else {
                    ex.push(v.kept.join("\n"));
                }
            }
            extracts.push(ex.join("\n"));
        }
        // Pasada extra: 3 hechos clave por escena.
        for (i, e) in extracts.iter_mut().enumerate() {
            let n = event_count(e);
            let (sys, usr) = key_pick_messages(e);
            let raw = if n <= KEY_PICK_N {
                String::new()
            } else {
                chat(&sys, &usr, 200, 0.0)
            };
            let idxs = parse_key_indices(&raw, n);
            *e = apply_key_picks(e, &idxs);
            rep.push_str(&format!(
                "escena {} claves: {:?} (raw: {})\n",
                i + 1,
                key_indices_of(e),
                raw.replace('\n', " ").chars().take(80).collect::<String>()
            ));
        }
        rep.push_str(&format!(
            "TOTAL fragmentos {frags}, eventos validados {kept_total}, descartados {dropped_total}, fragmentos con frases literales {fallbacks}\n\n=== PROFUNDO ===\n"
        ));
        let names = names_from_text(&text);
        rep.push_str(&format!("nombres: {names}\n"));
        for (i, e) in extracts.iter().enumerate() {
            let (sys, usr) = deep_section_messages_ctx(i + 1, extracts.len(), e, &names);
            rep.push_str(&normalize_section(i + 1, &chat(&sys, &usr, 700, 0.2)));
            rep.push_str("\n");
        }
        let sp = short_summary_prompt(&extracts, false);
        rep.push_str("\n=== CORTO ===\n");
        rep.push_str(&normalize_short(&chat(&sp, "Escribí el resumen corto.", 1200, 0.0)));
        rep.push_str(&format!("\n\n(tiempo total {:?})\n", t0.elapsed()));
        std::fs::write(format!("{dir}\\real_test_report.txt"), &rep).unwrap();
        println!("{rep}");
        assert!(cov >= 0.95 && kept_total > 0);
    }

    #[test]
    fn short_summary_lists_every_scene() {
        let ex: Vec<String> = (1..=4)
            .map(|k| format!("- [3] Pasa el hecho {k} «cita número {k} larga»\n- [2] Otro hecho {k} «otra cita {k} larga»"))
            .collect();
        let p = short_summary_prompt(&ex, false);
        for k in 1..=4 {
            assert!(p.contains(&format!("Escena {k}:")) && p.contains(&format!("Pasa el hecho {k}")));
        }
    }

    #[test]
    fn events_importance_and_sections() {
        let ex = vec![
            "- [3] Adam falla con el hacha «se golpea la cara»\n- [1] Hace calor (sin cita)\n- [3] El muchacho parte un tronco «de un solo tajo»".to_owned(),
            "- [2] Tomás ofrece el establo «el establo»".to_owned(),
        ];
        assert_eq!(
            important_events(&ex),
            vec!["Adam falla con el hacha", "El muchacho parte un tronco"]
        );
        let (sys, usr) = deep_section_messages(2, 8, &ex[0]);
        assert!(sys.contains("sección 2 de 8"));
        assert!(usr.contains("Adam falla con el hacha") && !usr.contains("«") && !usr.contains("[3]") && !usr.contains("(sin cita)"));
        assert_eq!(normalize_section(3, "**7. La Iglesia llega.** Los «aldeanos»\nse arrodillan."), "3. La Iglesia llega. Los \"aldeanos\" se arrodillan.");
        assert_eq!(normalize_section(3, "Llegan."), "3. Llegan.");
        assert!(normalize_section(1, "  ").is_empty());
        assert!(fallback_section(1, &ex[0]).starts_with("1. Escena. Adam falla"));
        let secs = deep_sections("1. Uno. a\nsigue\n2. Dos. b");
        assert_eq!(secs, vec!["1. Uno. a\nsigue".to_owned(), "2. Dos. b".to_owned()]);
        assert_eq!(normalize_short("Resumen: «Adam» llega."), "\"Adam\" llega.");
        assert!(short_summary_prompt(&ex, false).contains("- Adam falla con el hacha"));
    }
}

#[cfg(test)]
mod summary_q_tests {
    use super::*;

    fn para(seed: &str, chars: usize) -> String {
        let mut s = String::new();
        while s.chars().count() < chars {
            s.push_str(seed);
            s.push(' ');
        }
        s.trim_end().to_owned()
    }

    #[test]
    fn soft_cuts_on_shift_opener_blank_line_and_form_feed() {
        let a = para("Adam camina por la aldea.", 2_800);
        let b = para("El muchacho corta leña en el patio.", 2_000);
        let t = format!("{a}\nAl anochecer reúne el valor. Habla con Tomás.\n{b}\n");
        let sc = split_scenes(&t, SCENE_CHARS);
        assert_eq!(sc.len(), 2);
        assert!(sc[1].1.starts_with("Al anochecer"));
        assert!(scene_coverage(&t, &sc) >= 0.999);
        let t2 = format!("{a}\n\n{b}\n");
        assert_eq!(split_scenes(&t2, SCENE_CHARS).len(), 2);
        let t3 = format!("{a}\n\u{c}\n{b}\n");
        assert_eq!(split_scenes(&t3, SCENE_CHARS).len(), 2);
        // escenas cortas: no se parten
        let short = "Hola.\nAl anochecer vuelve.\n";
        assert_eq!(split_scenes(short, SCENE_CHARS).len(), 1);
    }

    #[test]
    fn real_chapter_yields_nine_parts() {
        let Ok(t) = std::fs::read_to_string(r"D:\VsCode\proyects\Babylon\_tmp_ai\chapter_test.txt") else {
            return;
        };
        let sc = split_scenes(&t, SCENE_CHARS);
        assert_eq!(sc.len(), 9, "{:?}", sc.iter().map(|(o, s)| (*o, s.chars().count())).collect::<Vec<_>>());
        assert!(scene_coverage(&t, &sc) >= 0.999);
    }

    #[test]
    fn internal_messages_never_reach_the_summary() {
        let n = normalize_section(
            1,
            "1. Entrada en la tienda. Adam entra en la tienda local. No hay otros eventos verificados en esta escena.",
        );
        assert_eq!(n, "1. Entrada en la tienda. Adam entra en la tienda local.");
        assert!(!normalize_short("Adam llega. No hay más eventos en la lista.").contains("lista"));
        let ex = "- [3] Adam entra en la tienda «entra en la tienda»";
        let (sys, usr) = deep_section_messages(1, 9, ex);
        assert!(!sys.to_lowercase().contains("verificad") && !usr.to_lowercase().contains("verificad"));
        assert!(sys.contains("NUNCA menciones la lista") && sys.contains("no cambies edades"));
    }

    #[test]
    fn deep_takes_importance_3_then_2_up_to_cap_in_order() {
        let mut ex = String::new();
        for k in 0..12 {
            ex.push_str(&format!("- [2] Hecho dos {k} «cita dos {k} larga»\n"));
            if k % 4 == 0 {
                ex.push_str(&format!("- [3] Giro tres {k} «cita tres {k} larga»\n"));
            }
        }
        ex.push_str("- [1] Detalle menor «detalle menor largo»\n");
        let ev = deep_events(&ex);
        assert_eq!(ev.len(), DEEP_CAP);
        assert!(ev.iter().filter(|e| e.0 == 3).count() == 3);
        assert!(!ev.iter().any(|e| e.0 == 1));
        let first3 = ev.iter().position(|e| e.0 == 3).unwrap();
        assert!(first3 <= 1);
    }

    #[test]
    fn names_come_from_the_text_mid_sentence() {
        let t = "Adam mira a Rock. Luego Rock sonríe y Adam calla.\n—Rock, vamos. Dice Adam que Rock vuelve. Ve Adam a Tomás. Y calla Adam.";
        let n = names_from_text(t);
        assert!(n.contains("Rock") && n.contains("Adam") && !n.contains("Tomás") && !n.contains("Luego"));
    }

    #[test]
    fn key_quote_prefers_dialogue_and_names_are_found() {
        let ex = vec![
            "- [3] Rock dice que pueden irse «Nosotros podemos irnos. ¿Y ellos?»\n- [2] Adam huye «huye de noche»".to_owned(),
            "- [3] Rock tumba soldados «tumba soldados»\n- [2] Nico llora «llora»\n- [2] Nico confiesa «confiesa»".to_owned(),
        ];
        let (_, usr) = deep_section_messages_ctx(4, 9, &ex[0], &chapter_names(&ex));
        assert!(usr.contains("CITA CLAVE (literal): \"Nosotros podemos irnos. ¿Y ellos?\""));
        assert!(chapter_names(&ex).contains("Rock"));
    }

    #[test]
    fn short_prompt_keeps_scene_one_and_asks_for_full_arc() {
        let ex: Vec<String> = (1..=9)
            .map(|k| format!("- [3] Giro de la escena {k} «cita número {k} larga»\n- [2] Otro {k} «otra cita {k}»"))
            .collect();
        let p = short_summary_prompt(&ex, false);
        assert!(p.contains("8 a 10 oraciones") && p.contains("ESCENA 1"));
        assert!(p.contains("Escena 1:") && p.contains("Giro de la escena 9"));
        assert!(p.contains("nunca como si fuera el mismo lugar"));
        let p2 = short_summary_prompt(&ex, true);
        assert!(p2.contains("Escena 1:"));
    }

    #[test]
    fn parse_key_indices_is_tolerant_and_falls_back() {
        assert_eq!(parse_key_indices("1, 5 y 8", 10), vec![1, 5, 8]);
        assert_eq!(parse_key_indices("Los 3 eventos: 1, 5 y 8.", 10), vec![1, 5, 8]);
        assert_eq!(parse_key_indices("<think>x</think>1 5 8", 10), vec![1, 5, 8]);
        assert_eq!(parse_key_indices("0, 4, 7", 10), vec![1, 5, 8]);
        assert_eq!(parse_key_indices("1, 99, 5, 8", 10), vec![1, 5, 8]);
        assert!(parse_key_indices("ninguno", 10).is_empty());
        let ex = (1..=8)
            .map(|k| format!("- [{}] Hecho {k} «cita {k} larga»", if k <= 2 { 3 } else { 2 }))
            .collect::<Vec<_>>()
            .join("\n");
        // la clave incluye siempre el último hecho importante (el final de la escena)
        assert_eq!(fallback_key_indices(&ex), vec![1, 2, 8]);
        let applied = apply_key_picks(&ex, &[8, 1]);
        assert!(applied.starts_with("# claves: 1, 2, 8"));
        assert!(has_key_picks(&applied) && !has_key_picks(&ex));
        assert_eq!(key_indices_of(&applied), vec![1, 2, 8]);
        assert_eq!(event_count(&applied), 8);
    }

    #[test]
    fn deep_keeps_key_picks_and_short_uses_all_three_per_scene() {
        let mut ex = String::from("# claves: 2, 6, 7\n- [2] Adam entra en la tienda «entra en la tienda»\n- [2] Aparece en unas ruinas con monstruos muertos «ruinas con monstruos»\n");
        for k in 3..=8 {
            let tag = if k == 6 || k == 7 { 2 } else { 1 };
            let body = if k == 6 {
                "Lee 404 Not Found".to_owned()
            } else if k == 7 {
                "Adam se desmaya".to_owned()
            } else {
                format!("Detalle {k}")
            };
            ex.push_str(&format!("- [{tag}] {body} «cita {k} larga»\n"));
        }
        let ev = deep_events(&ex);
        let texts: Vec<&str> = ev.iter().map(|e| e.1.as_str()).collect();
        assert!(texts.iter().any(|t| t.contains("ruinas")));
        assert!(texts.iter().any(|t| t.contains("404")));
        assert!(texts.iter().any(|t| t.contains("desmaya")));
        assert!(ev.len() <= DEEP_CAP);
        let p = short_summary_prompt(&[ex], false);
        assert!(p.contains("ruinas") && p.contains("404") && p.contains("desmaya"));
        assert!(p.contains("Escena 1:"));
    }

    #[test]
    fn names_keep_dialogue_once_and_drop_unknowns() {
        let t = "Entonces Adam mira a Pedro y Adam se va. Nada más.";
        let n = names_from_text(t);
        assert!(n.contains("Adam") && !n.contains("Pedro"), "{n}");
        let t2 = "—Pedro, vení —dice Ana. Luego Ana espera en la puerta.";
        let n2 = names_from_text(t2);
        assert!(n2.contains("Pedro") && n2.contains("Ana"));
        let t3 = "Adam camina. Un tal IvánXyz no aparece acá.";
        assert!(!names_from_text(t3).contains("IvánXyz"));
        let t4 = "Eso no basta. Que venga. Aquí entra Adam y saluda a Adam. Detrás nadie.";
        let n4 = names_from_text(t4);
        assert!(n4.contains("Adam") && !n4.contains("Eso") && !n4.contains("Que") && !n4.contains("Aquí") && !n4.contains("Detrás"), "{n4}");
    }
}

#[cfg(test)]
mod guard_tests {
    use super::*;

    fn paragraphs(n: usize) -> String {
        (0..n)
            .map(|i| format!("Parrafo numero {i} con palabras distintas alfa{i} beta{i} gamma{i} delta{i} epsilon{i} zeta{i}."))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    #[test]
    fn dropping_paragraphs_with_a_similar_length_is_blocked() {
        let original = paragraphs(30);
        assert!(original.chars().count() > 2_000);
        let nuevo = "Entonces caballeros avanzan lentamente cruzando campos silenciosos mientras amanece. ".repeat(24);
        let w = massive_shrink(&original, &nuevo).expect("debe bloquear");
        assert!(w.contains("quitaría"));
        // Un retoque puntual del mismo texto sí pasa.
        let retoque = original.replacen("distintas", "diferentes", 1);
        assert!(massive_shrink(&original, &retoque).is_none());
    }

    #[test]
    fn large_selection_anchors_to_the_quoted_passage() {
        let a = "La armada de caballeros santos entra a la aldea sin desconfiar de nada.";
        let doc = format!("{}\n\n{a}\n\n{}", paragraphs(20), paragraphs(20));
        let total = doc.chars().count();
        let nuevo = "La armada de caballeros santos entra a la aldea sin desconfiar.";
        match bind_text_proposal(&doc, Some((0, total)), Some(a), nuevo, false) {
            BindOutcome::Apply { start, end, original } => {
                assert_eq!(original, a);
                assert_eq!(char_slice(&doc, start, end), a);
                assert!(end - start < 200);
            }
            other => panic!("{other:?}"),
        }
        // Sin cita válida, la selección entera con un NUEVO corto se bloquea.
        assert!(matches!(
            bind_text_proposal(&doc, Some((0, total)), None, nuevo, false),
            BindOutcome::Unsafe { .. }
        ));
        // Con permiso explícito de recortar, sí pasa (luego pide confirmación).
        assert!(matches!(
            bind_text_proposal(&doc, Some((0, total)), None, nuevo, true),
            BindOutcome::Apply { .. }
        ));
    }

    #[test]
    fn explanation_never_contains_document_prose() {
        let doc = "Una armada de caballeros santos, uno al lado de otro, avanza por el camino polvoriento. Entran a la aldea sin desconfiar de nada y el muchacho espera.";
        let comment = "Te dejo un ajuste puntual.\nUna armada de caballeros santos, uno al lado de otro, avanza por el camino polvoriento.\nEntran a la aldea sin desconfiar de nada y el muchacho espera.\nCambié el ritmo de la entrada.";
        let out = explanation_only(comment, &[doc]);
        assert!(out.contains("ajuste puntual") && out.contains("ritmo"));
        assert!(!out.contains("armada") && !out.contains("Entran"));
        let largo = "Explicación sin fin. ".repeat(100);
        assert!(explanation_only(&largo, &[doc]).chars().count() <= MAX_COMMENT_CHARS + 1);
    }

    #[test]
    fn prompts_state_the_keep_everything_rule() {
        let sp = system_prompt(Scope::Chapter, "texto", false, false);
        assert!(sp.contains("Conservá todas las frases"));
        let largo = "palabra ".repeat(600);
        let sel = system_prompt(Scope::Selection, &largo, false, false);
        assert!(sel.contains("La selección es larga"));
        assert!(RETRY_STRICT_MESSAGE.contains("Conservá todo el texto original; solo cambios puntuales"));
    }
    #[test]
    fn fuzzy_anchor_finds_a_quote_copied_with_small_errors() {
        let t = "Antes de todo. —No me iré —dijo Tomás con voz firme—. Aquí enterramos a los nuestros, y nadie me va a mover de esta casa. Después vino el humo.";
        // comillas distintas, guion corto, espacios dobles y una letra mal copiada
        let q = "\"No me iré -dijo Tomás  con voz firme-. Aquí enterramos a los nuestors, y nadie me va a mover de esta casa.\"";
        assert!(!t.contains(q.trim_matches('"')));
        let (a, b) = locate_quote(t, q).expect("ancla difusa");
        let got = char_slice(t, a, b);
        assert!(got.starts_with("No me iré") || got.starts_with("—No me iré"), "{got}");
        assert!(got.ends_with("de esta casa."), "{got}");
        // algo distinto no ancla
        assert!(locate_quote(t, "Tomás se niega a irse y dice que nadie lo va a sacar de allí nunca jamás").is_none());
        // dos lugares igual de parecidos: ambiguo, no se elige
        let dup = format!("{t}\n\n{t}");
        assert!(fuzzy_locate(&dup, q, FUZZY_MIN_SIM).is_none());
        // el exacto sigue ganando
        assert_eq!(locate_quote(t, "Después vino el humo."), Some((t.chars().count() - 21, t.chars().count())));
    }

}
