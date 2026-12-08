//! Propuestas por tramos para una selección grande (más de 2500 caracteres).
//!
//! Un modelo de 7B no reproduce citas exactas de un texto largo, así que acá el código parte la
//! selección en párrafos numerados y en tramos de ~1300–1500 caracteres. Por cada tramo se le pide
//! al modelo (de a uno, nunca en paralelo) que elija UN párrafo por su número y lo reescriba. El
//! texto original sale siempre del código, anclado por posición: no hay citas que copiar.
//! Nada acá toca el documento: las propuestas son pendientes y solo `apply_proposal` (clic en
//! Aplicar) cambia el texto.

use super::*;

pub(super) const CHUNK_TARGET: usize = 1_350;
pub(super) const CHUNK_MAX: usize = 1_500;
const MAX_CHUNKS: usize = 14;
const MAX_UNIT_CHARS: usize = 900;
const SHORT_LINE: usize = 120;
const MERGE_MAX: usize = 600;
/// La reescritura no puede perder más del 40 % del párrafo (salvo que el autor pida recortar).
const KEEP_RATIO_PCT: usize = 60;
const MAX_PROPOSALS: usize = 14;
const CANCELLED: &str = "Pedido cancelado.";

/// Un párrafo de la selección (posiciones de carácter en el documento) y su texto original.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Unit {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) text: String,
}

fn split_long(chars: &[char], mut a: usize, b: usize, out: &mut Vec<(usize, usize)>) {
    while b - a > MAX_UNIT_CHARS {
        let limit = a + MAX_UNIT_CHARS;
        let lo = a + MAX_UNIT_CHARS / 2;
        let mut cut = None;
        let mut k = limit;
        while k > lo {
            let c = chars[k - 1];
            if matches!(c, '.' | '!' | '?' | '…' | '»' | '"' | '”') && chars.get(k).map_or(true, |n| n.is_whitespace()) {
                cut = Some(k);
                break;
            }
            k -= 1;
        }
        let cut = cut
            .or_else(|| (lo..limit).rev().find(|&k| chars[k].is_whitespace()))
            .unwrap_or(limit);
        let mut e = cut;
        while e > a && chars[e - 1].is_whitespace() {
            e -= 1;
        }
        out.push((a, e));
        a = cut;
        while a < b && chars[a].is_whitespace() {
            a += 1;
        }
    }
    if a < b {
        out.push((a, b));
    }
}

/// Párrafos de `text` (una línea no vacía = un párrafo). Las líneas muy largas se parten en
/// fin de oración y las líneas cortas seguidas (diálogo) se juntan. `base` es la posición del
/// inicio de `text` en el documento.
pub(super) fn split_units(text: &str, base: usize) -> Vec<Unit> {
    let chars: Vec<char> = text.chars().collect();
    let mut lines: Vec<(usize, usize)> = Vec::new();
    let mut start = 0usize;
    for i in 0..=chars.len() {
        if i == chars.len() || chars[i] == '\n' {
            let (mut a, mut b) = (start, i);
            while a < b && chars[a].is_whitespace() {
                a += 1;
            }
            while b > a && chars[b - 1].is_whitespace() {
                b -= 1;
            }
            if a < b {
                lines.push((a, b));
            }
            start = i + 1;
        }
    }
    let mut pieces: Vec<(usize, usize)> = Vec::new();
    for (a, b) in lines {
        split_long(&chars, a, b, &mut pieces);
    }
    let mut merged: Vec<(usize, usize)> = Vec::new();
    for (a, b) in pieces {
        if let Some(last) = merged.last_mut() {
            if last.1 - last.0 < SHORT_LINE && b - a < SHORT_LINE && b - last.0 <= MERGE_MAX {
                last.1 = b;
                continue;
            }
        }
        merged.push((a, b));
    }
    merged
        .into_iter()
        .map(|(a, b)| Unit {
            start: base + a,
            end: base + b,
            text: chars[a..b].iter().collect(),
        })
        .collect()
}

fn len_of(u: &Unit) -> usize {
    u.end - u.start
}

/// Agrupa párrafos seguidos en tramos de ~1300–1500 caracteres (nunca parte un párrafo). Con una
/// selección enorme el tramo crece para no pasar de `MAX_CHUNKS` llamadas.
pub(super) fn plan_chunks(units: &[Unit]) -> Vec<Vec<Unit>> {
    let total: usize = units.iter().map(len_of).sum();
    let max = CHUNK_MAX.max(total / MAX_CHUNKS + 200).min(2_600);
    let target = if max > CHUNK_MAX { max - 150 } else { CHUNK_TARGET };
    let mut out: Vec<Vec<Unit>> = Vec::new();
    let mut cur: Vec<Unit> = Vec::new();
    let mut cur_len = 0usize;
    for u in units {
        let l = len_of(u);
        if !cur.is_empty() && (cur_len + l > max || cur_len >= target) {
            out.push(std::mem::take(&mut cur));
            cur_len = 0;
        }
        cur.push(u.clone());
        cur_len += l;
    }
    if !cur.is_empty() {
        let prev_len = out.last().map_or(0, |p| p.iter().map(len_of).sum::<usize>());
        if cur_len < 400 && !out.is_empty() && prev_len + cur_len <= max {
            if let Some(p) = out.last_mut() {
                p.extend(cur);
            }
        } else {
            out.push(cur);
        }
    }
    out
}

pub(super) fn chunk_system_prompt(bold: bool) -> String {
    let tail = if bold {
        "Tenés que reescribir uno: no respondas SIN CAMBIO."
    } else {
        "Si el tramo ya es muy fuerte, respondé solo: SIN CAMBIO."
    };
    format!(
        "Eres un editor de novelas ligeras. Respondes siempre en español.\n\
Te paso un TRAMO de una escena con los párrafos numerados entre corchetes: [1], [2]… Elegí UN solo párrafo, el que más gane con el pedido del autor, y reescribilo de forma sustancial: más vívido, verbos fuertes, ritmo variado (frases cortas y largas), sin sumar hechos nuevos.\n\
Reglas:\n\
- Conservá los hechos, quién hace qué, el orden de las acciones, el tiempo verbal y la voz del texto.\n\
- Los objetos, armas, nombres y lugares salen SOLO del texto que ves: no inventes ninguno.\n\
- Conservá cómo el autor nombra a cada quien (si dice «el de en medio», no lo cambies por «soldado central»).\n\
- Conservá el vocabulario y el estilo terso del autor: no agregues relleno genérico («el metal chisporrotea», «un vacío de sonidos»).\n\
- No borres información: el párrafo nuevo puede ser más largo. Si el párrafo tiene varias líneas (diálogo), conservá los saltos de línea.\n\
- No devuelvas el párrafo igual: el cambio tiene que notarse.\n\
- NUEVO es SOLO el párrafo que elegiste: ni una frase del párrafo anterior ni del siguiente, ni del bloque marcado NO REESCRIBIR. Sin el número [n] y sin comentarios.\n\
{tail}\n\
Formato EXACTO:\n\
PARRAFO: <número>\n\
MOTIVO: <una línea: qué mejora>\n\
NUEVO:\n\
<el párrafo reescrito>"
    )
}

pub(super) fn numbered(chunk: &[Unit]) -> String {
    chunk
        .iter()
        .enumerate()
        .map(|(i, u)| format!("[{}] {}", i + 1, u.text))
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub(super) fn chunk_user_message(
    request: &str,
    before: &str,
    chunk: &[Unit],
    after: &str,
    k: usize,
    n: usize,
) -> String {
    let before_block = if before.trim().is_empty() {
        String::new()
    } else {
        format!("CONTEXTO ANTERIOR (NO REESCRIBIR):\n{before}\n\n")
    };
    let after_block = if after.trim().is_empty() {
        String::new()
    } else {
        format!("\n\nCONTEXTO SIGUIENTE (NO REESCRIBIR):\n{after}")
    };
    format!(
        "PEDIDO DEL AUTOR: {request}\n\n{before_block}--- TRAMO {k}/{n} ---\n{}\n--- FIN DEL TRAMO ---{after_block}\n\nElegí UN párrafo del tramo (por su número) y reescribí SOLO ese. NUEVO no debe incluir frases del contexto ni de los párrafos de al lado.",
        numbered(chunk)
    )
}

// ───────────────────────── lectura de la respuesta ─────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Pick {
    NoChange,
    /// `index` es el número de párrafo del tramo (1 = el primero).
    Rewrite { index: usize, reason: String, text: String },
    Invalid,
}

fn after_colon(t: &str) -> String {
    t.split_once(':')
        .map(|x| x.1)
        .unwrap_or("")
        .trim()
        .trim_matches('*')
        .trim()
        .to_owned()
}

fn strip_marker(body: &str) -> String {
    let b = body.trim();
    if let Some(rest) = b.strip_prefix('[') {
        let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 && rest[digits..].starts_with(']') {
            return rest[digits + 1..].trim().to_owned();
        }
    }
    b.to_owned()
}

/// Lee `PARRAFO / MOTIVO / NUEVO` (o `SIN CAMBIO`). Quita el razonamiento `<think>` si el modelo lo escribió.
pub(super) fn parse_pick(reply: &str, n_units: usize) -> Pick {
    let clean = ollama::strip_think_blocks(reply);
    let first = clean.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("");
    if prompt::fold_key(first.trim_start_matches(['*', '#', '-', '>', ' '])).starts_with("sin cambio") {
        return Pick::NoChange;
    }
    let mut index: Option<usize> = None;
    let mut reason = String::new();
    let mut text: Vec<String> = Vec::new();
    let mut in_text = false;
    let mut saw_new = false;
    for raw in clean.lines() {
        let line = raw.trim();
        if in_text {
            if line.starts_with("```") || line == ">>>" || line == "<<<" {
                continue;
            }
            text.push(raw.trim_end().to_owned());
            continue;
        }
        let t = line.trim_start_matches(['*', '#', '-', '>', ' ']);
        let f = prompt::fold_key(t);
        if f.starts_with("parrafo") {
            let digits: String = t
                .chars()
                .skip_while(|c| !c.is_ascii_digit())
                .take_while(|c| c.is_ascii_digit())
                .collect();
            index = digits.parse::<usize>().ok();
        } else if f.starts_with("motivo") {
            reason = after_colon(t);
        } else if f.starts_with("nuevo") {
            in_text = true;
            saw_new = true;
            let rest = after_colon(t);
            if !rest.is_empty() {
                text.push(rest);
            }
        }
    }
    let body = strip_marker(&text.join("\n"));
    if !saw_new || body.is_empty() {
        return if prompt::fold_key(&clean).contains("sin cambio") && body.is_empty() {
            Pick::NoChange
        } else {
            Pick::Invalid
        };
    }
    let index = match index {
        Some(i) if i >= 1 && i <= n_units => i,
        None if n_units == 1 => 1,
        _ => return Pick::Invalid,
    };
    Pick::Rewrite { index, reason, text: body }
}

// ───────────────────────── guardas por propuesta ─────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Reject {
    Empty,
    Same,
    Shrink,
    TooLong,
    Invented(Vec<String>),
    Weak,
    /// Una frase del resultado arranca con las mismas 3+ palabras que otra.
    Repeat,
    /// Todavía copia o reescribe un vecino sin poder anclar el tramo.
    Echo,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Accepted {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) original: String,
    pub(super) replacement: String,
    pub(super) ref_start: usize,
    pub(super) ref_end: usize,
    pub(super) ref_text: String,
    pub(super) full_replacement: String,
    pub(super) trimmed: bool,
}

fn words(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    for c in s.chars() {
        if c.is_alphanumeric() {
            for x in c.to_lowercase() {
                cur.push(x);
            }
        } else if !cur.is_empty() {
            out.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn first_words(s: &str, n: usize) -> Option<Vec<String>> {
    let w = words(s);
    (w.len() >= n).then(|| w[..n].to_vec())
}

fn same_start(a: &str, b: &str, n: usize) -> bool {
    matches!((first_words(a, n), first_words(b, n)), (Some(x), Some(y)) if x == y)
}

fn normalize(s: &str) -> String {
    words(s).join(" ")
}

fn split_sents(s: &str) -> Vec<String> {
    quality::sentences(s)
}

fn near_dup(a: &str, b: &str) -> bool {
    let aw = words(a);
    let bw = words(b);
    if aw.is_empty() || bw.is_empty() {
        return false;
    }
    if aw == bw {
        return true;
    }
    if same_start(a, b, 4) {
        return true;
    }
    let (short, long) = if aw.len() <= bw.len() { (&aw, &bw) } else { (&bw, &aw) };
    short.len() >= 4 && long.windows(short.len()).any(|w| w == short.as_slice())
}

fn neighbor_sents(text: &str) -> Vec<String> {
    let mut v = split_sents(text);
    if v.is_empty() && !text.trim().is_empty() {
        v.push(text.trim().to_owned());
    }
    v
}

fn echoes_sent(sent: &str, neighbors: &[String], min_start: usize) -> bool {
    neighbors.iter().any(|n| near_dup(sent, n) || same_start(sent, n, min_start))
}

/// Recorta frases iniciales o finales que copian (o arrancan igual que) un párrafo vecino.
pub(super) fn trim_neighbor_echo(rep: &str, prev: Option<&str>, next: Option<&str>) -> (String, bool) {
    let mut sents = split_sents(rep);
    if sents.is_empty() {
        return (rep.trim().to_owned(), false);
    }
    let prev_s = prev.map(neighbor_sents).unwrap_or_default();
    let next_s = next.map(neighbor_sents).unwrap_or_default();
    let orig_n = sents.len();
    while sents.first().is_some_and(|s| echoes_sent(s, &prev_s, 3)) {
        sents.remove(0);
    }
    while sents.last().is_some_and(|s| echoes_sent(s, &next_s, 3)) {
        sents.pop();
    }
    (sents.join(" "), sents.len() != orig_n)
}

pub(super) fn has_repeated_starts(text: &str) -> bool {
    let sents = split_sents(text);
    for i in 0..sents.len() {
        for j in 0..i {
            if same_start(&sents[i], &sents[j], 3) {
                return true;
            }
        }
    }
    false
}

fn content_words(s: &str) -> Vec<String> {
    words(s).into_iter().filter(|w| w.chars().count() >= 4).collect()
}

fn coverage(rep: &str, src: &str) -> f32 {
    let aw: std::collections::HashSet<String> = content_words(rep).into_iter().collect();
    let bw = content_words(src);
    if bw.is_empty() {
        return 0.0;
    }
    bw.iter().filter(|w| aw.contains(*w)).count() as f32 / bw.len() as f32
}

fn looks_like_merge(rep: &str, unit: &str, neighbor: &str) -> bool {
    let rc = rep.chars().count();
    let oc = unit.chars().count();
    if rc < oc.saturating_add(80) && rc * 10 < oc * 16 {
        return false;
    }
    coverage(rep, neighbor) >= 0.30 && content_words(neighbor).len() >= 5
}

fn still_echoes(rep: &str, prev: Option<&str>, next: Option<&str>) -> bool {
    let sents = split_sents(rep);
    let Some(first) = sents.first() else {
        return false;
    };
    let last = sents.last().unwrap();
    if let Some(p) = prev {
        if echoes_sent(first, &neighbor_sents(p), 3) {
            return true;
        }
    }
    if let Some(n) = next {
        if echoes_sent(last, &neighbor_sents(n), 3) {
            return true;
        }
    }
    false
}

fn overlaps(a0: usize, a1: usize, b0: usize, b1: usize) -> bool {
    a0 < b1 && b0 < a1
}

fn neighbor_units(chunks: &[Vec<Unit>], chunk_i: usize, unit_i: usize) -> (Option<&Unit>, Option<&Unit>) {
    let prev = if unit_i > 0 {
        Some(&chunks[chunk_i][unit_i - 1])
    } else {
        chunk_i.checked_sub(1).and_then(|i| chunks.get(i)).and_then(|c| c.last())
    };
    let next = if unit_i + 1 < chunks[chunk_i].len() {
        Some(&chunks[chunk_i][unit_i + 1])
    } else {
        chunks.get(chunk_i + 1).and_then(|c| c.first())
    };
    (prev, next)
}

fn context_around(chunks: &[Vec<Unit>], chunk_i: usize) -> (String, String) {
    let before = chunk_i
        .checked_sub(1)
        .and_then(|i| chunks.get(i))
        .and_then(|c| c.last())
        .map(|u| u.text.clone())
        .unwrap_or_default();
    let after = chunks.get(chunk_i + 1).and_then(|c| c.first()).map(|u| u.text.clone()).unwrap_or_default();
    (before, after)
}

fn span_text(source: Option<(&str, usize)>, start: usize, end: usize) -> Option<String> {
    let (src, base) = source?;
    let a = start.checked_sub(base)?;
    let b = end.checked_sub(base)?;
    if a > b || b > src.chars().count() {
        return None;
    }
    Some(prompt::char_slice(src, a, b))
}

fn combined_original(source: Option<(&str, usize)>, start: usize, end: usize, left: &str, right: &str) -> Option<String> {
    if let Some(s) = span_text(source, start, end) {
        if !s.trim().is_empty() {
            return Some(s);
        }
    }
    // Sin el documento, solo si el hueco típico encaja en las posiciones.
    for gap in ["\n\n", "\n", " "] {
        let s = format!("{left}{gap}{right}");
        if s.chars().count() == end.saturating_sub(start) {
            return Some(s);
        }
    }
    None
}

fn is_duplicate(
    refs: &[(usize, usize, String)],
    fulls: &[String],
    ref_start: usize,
    ref_end: usize,
    full_replacement: &str,
) -> bool {
    let n = normalize(full_replacement);
    refs.iter().any(|(s, e, _)| overlaps(*s, *e, ref_start, ref_end))
        || fulls.iter().any(|r| normalize(r) == n)
}

pub(super) fn dedupe_keep_first(
    ok: Vec<(usize, usize, String, String, String)>,
    refs: Vec<(usize, usize, String)>,
) -> (Vec<(usize, usize, String, String, String)>, Vec<(usize, usize, String)>, usize) {
    let mut kept_ok = Vec::new();
    let mut kept_refs = Vec::new();
    let mut dropped = 0usize;
    for (p, r) in ok.into_iter().zip(refs) {
        if kept_refs.iter().any(|(s, e, _)| overlaps(*s, *e, r.0, r.1)) {
            dropped += 1;
        } else {
            kept_ok.push(p);
            kept_refs.push(r);
        }
    }
    (kept_ok, kept_refs, dropped)
}

/// Guardas de una reescritura contra SU párrafo: no perder más del 40 % (salvo recorte pedido),
/// no inventar objetos (los permitidos salen de `grounding`, toda la selección y su entorno, o del
/// pedido del autor) y ser un cambio de verdad. El rango se ajusta al tramo que cambia.
#[allow(dead_code)]
pub(super) fn check_rewrite(
    unit: &Unit,
    replacement: &str,
    allow_cut: bool,
    grounding: &str,
    allowed: &[&str],
) -> Result<Accepted, Reject> {
    check_rewrite_ctx(unit, replacement, allow_cut, grounding, allowed, None, None, None)
}

/// Como `check_rewrite`, recortando ecos de los párrafos vecinos y, si el modelo juntó dos
/// párrafos en una sola reescritura, anclando el tramo a los dos (si se puede leer el original).
pub(super) fn check_rewrite_ctx(
    unit: &Unit,
    replacement: &str,
    allow_cut: bool,
    grounding: &str,
    allowed: &[&str],
    prev: Option<&Unit>,
    next: Option<&Unit>,
    source: Option<(&str, usize)>,
) -> Result<Accepted, Reject> {
    let (trimmed, was_trimmed) = trim_neighbor_echo(
        replacement.trim(),
        prev.map(|u| u.text.as_str()),
        next.map(|u| u.text.as_str()),
    );
    if trimmed.is_empty() {
        return Err(Reject::Empty);
    }
    if has_repeated_starts(&trimmed) {
        return Err(Reject::Repeat);
    }
    if still_echoes(&trimmed, prev.map(|u| u.text.as_str()), next.map(|u| u.text.as_str())) {
        return Err(Reject::Echo);
    }

    let mut start = unit.start;
    let mut end = unit.end;
    let mut original = unit.text.clone();
    let merge_prev = prev.filter(|p| looks_like_merge(&trimmed, &unit.text, &p.text));
    let merge_next = next.filter(|n| looks_like_merge(&trimmed, &unit.text, &n.text));
    match (merge_prev, merge_next) {
        (Some(_), Some(_)) => return Err(Reject::Echo),
        (Some(p), None) => {
            start = p.start;
            end = unit.end;
            original = combined_original(source, start, end, &p.text, &unit.text).ok_or(Reject::Echo)?;
        }
        (None, Some(n)) => {
            start = unit.start;
            end = n.end;
            original = combined_original(source, start, end, &unit.text, &n.text).ok_or(Reject::Echo)?;
        }
        (None, None) => {}
    }

    let orig = original.trim();
    let rep = trimmed.as_str();
    if rep == orig {
        return Err(Reject::Same);
    }
    let (oc, rc) = (orig.chars().count(), rep.chars().count());
    if !allow_cut && rc * 100 < oc * KEEP_RATIO_PCT {
        return Err(Reject::Shrink);
    }
    if rc > oc * 4 + 300 {
        return Err(Reject::TooLong);
    }
    let inv = revise::invented_objects(grounding, rep, allowed);
    if !inv.is_empty() {
        return Err(Reject::Invented(inv));
    }
    let (t_start, t_end, t_orig, t_rep) = revise::apply_tighten(start, end, original.clone(), rep.to_owned());
    if t_rep.trim() == t_orig.trim() {
        return Err(Reject::Same);
    }
    if !revise::is_substantive(&t_orig, &t_rep) {
        return Err(Reject::Weak);
    }
    Ok(Accepted {
        start: t_start,
        end: t_end,
        original: t_orig,
        replacement: t_rep,
        ref_start: start,
        ref_end: end,
        ref_text: original,
        full_replacement: rep.to_owned(),
        trimmed: was_trimmed,
    })
}

// ───────────────────────── trabajo por tramos ─────────────────────────

#[derive(Default, Debug)]
pub(super) struct Tally {
    pub(super) no_change: usize,
    pub(super) invalid: usize,
    pub(super) shrink: usize,
    pub(super) invented: usize,
    pub(super) same: usize,
    pub(super) weak: usize,
    pub(super) too_long: usize,
    pub(super) stale: usize,
    pub(super) repeat: usize,
    pub(super) echo: usize,
    pub(super) duplicate: usize,
    pub(super) trimmed: usize,
}

pub(super) struct MultiJob {
    pub(super) chunks: Vec<Vec<Unit>>,
    pub(super) index: usize,
    pub(super) retried: bool,
    pub(super) request: String,
    pub(super) bold: bool,
    pub(super) allow_cut: bool,
    pub(super) grounding: String,
    pub(super) allowed: String,
    pub(super) target: Target,
    pub(super) host: String,
    pub(super) model: String,
    pub(super) num_ctx: u32,
    /// (inicio, fin, original, reemplazo, motivo)
    pub(super) ok: Vec<(usize, usize, String, String, String)>,
    /// Párrafo completo (inicio, fin, texto) de cada propuesta de `ok`, para detectar que el texto cambió.
    pub(super) refs: Vec<(usize, usize, String)>,
    pub(super) tally: Tally,
    pub(super) msgs: Vec<(&'static str, String)>,
    pub(super) source: String,
    pub(super) source_base: usize,
    pub(super) fulls: Vec<String>,
}

impl MultiJob {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        chunks: Vec<Vec<Unit>>,
        request: String,
        bold: bool,
        allow_cut: bool,
        grounding: String,
        allowed: String,
        target: Target,
        host: String,
        model: String,
        num_ctx: u32,
        source: String,
        source_base: usize,
    ) -> Self {
        Self {
            chunks,
            index: 0,
            retried: false,
            request,
            bold,
            allow_cut,
            grounding,
            allowed,
            target,
            host,
            model,
            num_ctx,
            ok: Vec::new(),
            refs: Vec::new(),
            tally: Tally::default(),
            msgs: Vec::new(),
            source,
            source_base,
            fulls: Vec::new(),
        }
    }

    pub(super) fn messages(&self) -> Vec<(&'static str, String)> {
        let chunk = &self.chunks[self.index];
        let (before, after) = context_around(&self.chunks, self.index);
        vec![
            ("system", chunk_system_prompt(self.bold)),
            (
                "user",
                chunk_user_message(&self.request, &before, chunk, &after, self.index + 1, self.chunks.len()),
            ),
        ]
    }
}

fn retry_ask(r: &Reject) -> String {
    const FORMAT: &str = "Mismo formato: PARRAFO / MOTIVO / NUEVO.";
    match r {
        Reject::Shrink => format!("Tu párrafo nuevo es mucho más corto que el original y perdería información. Reescribilo conservando TODOS los hechos y detalles (puede ser más largo). {FORMAT}"),
        Reject::TooLong => format!("Tu párrafo nuevo se pasó de largo. Reescribí el mismo párrafo con una extensión parecida, sin sumar escenas. {FORMAT}"),
        Reject::Invented(words) => format!(
            "Tu párrafo introduce {}, que no aparece en el texto. No agregues objetos, armas ni nombres nuevos: usá solo los del texto. {FORMAT}",
            words.iter().map(|w| format!("«{w}»")).collect::<Vec<_>>().join(", ")
        ),
        Reject::Repeat => format!("Tu párrafo nuevo repite el arranque de una frase (dos frases que empiezan igual). Reescribí sin frases que empiecen con las mismas palabras y sin copiar el párrafo de al lado. {FORMAT}"),
        Reject::Echo => format!("Tu reescritura incluye frases del párrafo anterior o del siguiente. NUEVO tiene que ser SOLO el párrafo que elegiste, sin copiar ni reescribir los de al lado. {FORMAT}"),
        _ => format!("El cambio es mínimo o igual al original. Reescribí el párrafo de forma sustancial: imágenes más vivas, ritmo más variado, mismos hechos. {FORMAT}"),
    }
}

const FORMAT_ASK: &str = "No respetaste el formato. Respondé SOLO con:\nPARRAFO: <número>\nMOTIVO: <una línea>\nNUEVO:\n<el párrafo reescrito>\n(o SIN CAMBIO).";
const BOLD_ASK: &str = "Tenés que reescribir uno: elegí el párrafo más flojo del tramo y reescribilo de forma sustancial. Formato: PARRAFO / MOTIVO / NUEVO.";

/// Evalúa la respuesta del tramo en curso. Devuelve `Some(pedido)` si hay que repreguntar (una
/// sola vez por tramo); si no, anota el resultado y pasa al tramo siguiente.
pub(super) fn judge(job: &mut MultiJob, reply: &str) -> Option<String> {
    let unit_count = job.chunks[job.index].len();
    let mut ask: Option<String> = None;
    match parse_pick(reply, unit_count) {
        Pick::NoChange => {
            if job.bold && !job.retried {
                ask = Some(BOLD_ASK.to_owned());
            } else {
                job.tally.no_change += 1;
            }
        }
        Pick::Invalid => {
            if !job.retried {
                ask = Some(FORMAT_ASK.to_owned());
            } else {
                job.tally.invalid += 1;
            }
        }
        Pick::Rewrite { index, reason, text } => {
            let unit = job.chunks[job.index][index - 1].clone();
            let (prev, next) = neighbor_units(&job.chunks, job.index, index - 1);
            let prev_u = prev.cloned();
            let next_u = next.cloned();
            let allowed = [job.allowed.as_str()];
            let source = Some((job.source.as_str(), job.source_base));
            match check_rewrite_ctx(
                &unit,
                &text,
                job.allow_cut,
                &job.grounding,
                &allowed,
                prev_u.as_ref(),
                next_u.as_ref(),
                source,
            ) {
                Ok(a) => {
                    if is_duplicate(&job.refs, &job.fulls, a.ref_start, a.ref_end, &a.full_replacement) {
                        job.tally.duplicate += 1;
                    } else {
                        if a.trimmed {
                            job.tally.trimmed += 1;
                        }
                        job.ok.push((a.start, a.end, a.original, a.replacement, reason));
                        job.refs.push((a.ref_start, a.ref_end, a.ref_text));
                        job.fulls.push(a.full_replacement);
                    }
                }
                Err(r) => {
                    if !job.retried {
                        ask = Some(retry_ask(&r));
                    } else {
                        match r {
                            Reject::Shrink => job.tally.shrink += 1,
                            Reject::TooLong => job.tally.too_long += 1,
                            Reject::Invented(_) => job.tally.invented += 1,
                            Reject::Weak => job.tally.weak += 1,
                            Reject::Empty => job.tally.invalid += 1,
                            Reject::Same => job.tally.same += 1,
                            Reject::Repeat => job.tally.repeat += 1,
                            Reject::Echo => job.tally.echo += 1,
                        }
                    }
                }
            }
        }
    }
    if ask.is_some() {
        job.retried = true;
    } else {
        job.retried = false;
        job.index += 1;
    }
    ask
}

fn send_messages(ctx: &Context, st: &mut AiState, job: &MultiJob, msgs: Vec<(&'static str, String)>) {
    restart_stream(
        ctx,
        st,
        job.host.clone(),
        job.model.clone(),
        msgs,
        job.num_ctx,
        false,
        job.target.clone(),
        String::new(),
        0,
        true,
        None,
        None,
    );
}

fn send_chunk(ctx: &Context, st: &mut AiState, job: &mut MultiJob) {
    let msgs = job.messages();
    job.msgs = msgs.clone();
    let progress = format!("Tramo {}/{}…", job.index + 1, job.chunks.len());
    step(st, progress.clone());
    st.notice = Some(progress);
    send_messages(ctx, st, job, msgs);
}

/// Arranca el trabajo por tramos sobre la selección. `false` si no corresponde (pocos párrafos).
pub(super) fn start(ctx: &Context, st: &mut AiState, doc_text: &str, p: &PendingAnswer) -> bool {
    let (sel_s, sel_e) = (p.target.start, p.target.end);
    if sel_e <= sel_s {
        return false;
    }
    let sel_text = prompt::char_slice(doc_text, sel_s, sel_e);
    let units = split_units(&sel_text, sel_s);
    let chunks = plan_chunks(&units);
    if units.len() < 3 || chunks.len() < 2 {
        return false;
    }
    let allow_cut = prompt::wants_large_cut(&p.user_text) && revise::asks_to_cut(&p.user_text);
    let mut job = MultiJob::new(
        chunks,
        p.user_text.clone(),
        revise::is_followup(&p.user_text),
        allow_cut,
        revise::grounding_source(doc_text, sel_s, sel_e),
        revise::recent_user_text(st),
        p.target.clone(),
        p.host.clone(),
        p.model.clone(),
        p.num_ctx,
        sel_text,
        sel_s,
    );
    st.pending_edit = None;
    step(
        st,
        format!(
            "Selección de {} caracteres: la divido en {} tramos y reescribo un párrafo por tramo, de a uno.",
            p.source_chars,
            job.chunks.len()
        ),
    );
    send_chunk(ctx, st, &mut job);
    st.multi = Some(job);
    true
}

/// Respuesta (o error / cancelación) del tramo en curso.
pub(super) fn on_reply(ctx: &Context, st: &mut AiState, buf: String, err: Option<String>, doc_text: &str) {
    let Some(mut job) = st.multi.take() else {
        return;
    };
    if let Some(e) = err {
        let cancelled = e == CANCELLED;
        if !cancelled {
            push_error(st, e);
        }
        finalize(st, job, doc_text, if cancelled { Ending::Cancelled } else { Ending::Failed });
        return;
    }
    let reply = buf.trim().to_owned();
    if let Some(ask) = judge(&mut job, &reply) {
        step(st, format!("Tramo {}/{}: lo pido de nuevo…", job.index + 1, job.chunks.len()));
        let mut msgs = job.msgs.clone();
        msgs.push(("assistant", reply));
        msgs.push(("user", ask));
        send_messages(ctx, st, &job, msgs);
        st.multi = Some(job);
        return;
    }
    if job.index >= job.chunks.len() || job.ok.len() >= MAX_PROPOSALS {
        finalize(st, job, doc_text, Ending::Done);
        return;
    }
    send_chunk(ctx, st, &mut job);
    st.multi = Some(job);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Ending {
    Done,
    Cancelled,
    Failed,
}

fn why(t: &Tally) -> String {
    let mut v: Vec<String> = Vec::new();
    for (c, s) in [
        (t.no_change, "sin cambio (ya estaban bien)"),
        (t.invalid, "sin formato válido"),
        (t.shrink, "borraban de más"),
        (t.invented, "inventaban objetos"),
        (t.same, "iguales al original"),
        (t.weak, "cambio mínimo"),
        (t.too_long, "demasiado largas"),
        (t.stale, "el texto cambió mientras tanto"),
        (t.repeat, "repetían el arranque de una frase"),
        (t.echo, "copiaban el párrafo de al lado"),
        (t.duplicate, "duplicadas o superpuestas"),
    ] {
        if c > 0 {
            v.push(format!("{c} {s}"));
        }
    }
    v.join(", ")
}

/// Publica las propuestas listas como tarjetas (ordenadas por posición). Nunca modifica el documento.
pub(super) fn finalize(st: &mut AiState, job: MultiJob, doc_text: &str, ending: Ending) {
    let total = job.chunks.len();
    let done = job.index.min(total);
    let MultiJob { ok, refs, mut tally, target, .. } = job;
    let (ok, refs, dropped) = dedupe_keep_first(ok, refs);
    tally.duplicate += dropped;
    let mut fresh = Vec::new();
    for (p, r) in ok.into_iter().zip(refs) {
        // El párrafo entero tiene que seguir en su lugar (una inserción pura no deja nada que comparar).
        if prompt::char_slice(doc_text, p.0, p.1) == p.2 && prompt::char_slice(doc_text, r.0, r.1) == r.2 {
            fresh.push(p);
        } else {
            tally.stale += 1;
        }
    }
    let head = match ending {
        Ending::Done => format!("Revisé {total} tramos."),
        Ending::Cancelled => format!("Cancelaste: revisé {done} de {total} tramos."),
        Ending::Failed => format!("Se cortó: revisé {done} de {total} tramos."),
    };
    let reasons = why(&tally);
    let tail = if reasons.is_empty() {
        String::new()
    } else {
        format!(" Tramos sin propuesta: {reasons}.")
    };
    if fresh.is_empty() {
        let msg = format!("{head} No salieron propuestas aplicables.{tail} Probá con un pasaje más corto o pedí algo más concreto.");
        st.pending_edit = None;
        push_assistant(st, msg.clone());
        st.notice = Some(msg);
        return;
    }
    let note = Some(format!("{head}{tail}"));
    revise::publish_multi(st, doc_text, &target, fresh, note);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paras(n: usize) -> String {
        (0..n)
            .map(|i| format!("Parrafo {i}: el muchacho del vendaje aprieta el mango del hacha mientras el jinete {i} carga entre el humo y los gritos de los aldeanos, y nadie se atreve a respirar."))
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    fn target_of(d: &str) -> Target {
        Target {
            tab: None,
            pane: 0,
            start: 0,
            end: d.chars().count(),
            original: d.to_owned(),
            from_selection: true,
        }
    }

    fn job_for(d: &str, user: &str, bold: bool) -> MultiJob {
        let units = split_units(d, 0);
        MultiJob::new(
            plan_chunks(&units),
            user.to_owned(),
            bold,
            false,
            d.to_owned(),
            user.to_owned(),
            target_of(d),
            "http://localhost:11434".into(),
            "qwen2.5:7b".into(),
            16384,
            d.to_owned(),
            0,
        )
    }

    fn reply(n: usize, reason: &str, new: &str) -> String {
        format!("PARRAFO: {n}\nMOTIVO: {reason}\nNUEVO:\n{new}")
    }

    #[test]
    fn paragraphs_keep_their_exact_offsets() {
        let d = format!("  Primera línea corta.\n—No —dice.\n—Sí —dice él.\n\n{}\n", "x".repeat(2_000));
        let base = 40;
        let units = split_units(&d, base);
        assert!(!units.is_empty());
        for u in &units {
            assert_eq!(u.text, prompt::char_slice(&d, u.start - base, u.end - base));
            assert!(u.text.chars().count() <= MAX_UNIT_CHARS, "unidad de {}", u.text.chars().count());
            assert_eq!(u.text, u.text.trim());
        }
        // las tres líneas cortas seguidas se juntan; los 2000 caracteres se parten
        assert!(units[0].text.contains("Primera") && units[0].text.contains("dice él"));
        assert!(units.len() >= 3);
    }

    #[test]
    fn nine_thousand_chars_split_into_chunks_of_about_1400() {
        let d = paras(55);
        assert!(d.chars().count() > 9_000);
        let units = split_units(&d, 0);
        assert_eq!(units.len(), 55);
        let chunks = plan_chunks(&units);
        assert!((6..=8).contains(&chunks.len()), "{} tramos", chunks.len());
        let mut seen = 0;
        for (i, c) in chunks.iter().enumerate() {
            let len: usize = c.iter().map(len_of).sum();
            assert!(len <= CHUNK_MAX, "tramo {i}: {len}");
            if i + 1 < chunks.len() {
                assert!(len >= 1_000, "tramo {i}: {len}");
            }
            // cortan siempre en límite de párrafo y en orden
            assert_eq!(c[0].start, units[seen].start);
            seen += c.len();
        }
        assert_eq!(seen, units.len());
        // una selección enorme no pasa de MAX_CHUNKS llamadas
        let big = split_units(&paras(120), 0);
        assert!(plan_chunks(&big).len() <= MAX_CHUNKS + 1);
    }

    #[test]
    fn parses_the_three_part_answer_with_noise() {
        let p = parse_pick("PARRAFO: 2\nMOTIVO: más ritmo\nNUEVO:\nEl hacha cae.\nY otra vez.", 4);
        assert_eq!(
            p,
            Pick::Rewrite { index: 2, reason: "más ritmo".into(), text: "El hacha cae.\nY otra vez.".into() }
        );
        let p = parse_pick("**PÁRRAFO:** [3]\n**MOTIVO:** tensión\n**NUEVO:** [3] El hacha cae.\n```", 4);
        assert_eq!(p, Pick::Rewrite { index: 3, reason: "tensión".into(), text: "El hacha cae.".into() });
        assert_eq!(parse_pick("SIN CAMBIO", 4), Pick::NoChange);
        assert_eq!(parse_pick("sin cambio.", 4), Pick::NoChange);
        assert_eq!(parse_pick("PARRAFO: 9\nMOTIVO: x\nNUEVO:\nalgo", 4), Pick::Invalid);
        assert_eq!(parse_pick("no sé qué hacer", 4), Pick::Invalid);
        // qwen3: el razonamiento no es parte de la respuesta
        let p = parse_pick("<think>\npienso mucho\n</think>\n\nPARRAFO: 1\nMOTIVO: m\nNUEVO:\nTexto nuevo.", 2);
        assert_eq!(p, Pick::Rewrite { index: 1, reason: "m".into(), text: "Texto nuevo.".into() });
    }

    #[test]
    fn a_rewrite_is_anchored_by_paragraph_number_and_the_original_comes_from_code() {
        let d = paras(55);
        let mut job = job_for(&d, "como mejoro la pelea?", false);
        let unit = job.chunks[0][1].clone();
        let new = unit.text.replace(
            "aprieta el mango del hacha",
            "cierra los dedos sobre el mango astillado del hacha, con los nudillos blancos",
        );
        assert!(judge(&mut job, &reply(2, "más tensión", &new)).is_none());
        assert_eq!(job.index, 1);
        assert_eq!(job.ok.len(), 1);
        let (s, e, orig, repl, why) = job.ok[0].clone();
        assert_eq!(orig, prompt::char_slice(&d, s, e), "el original sale del documento por posición");
        assert!(unit.text.contains(&orig) && s >= unit.start && e <= unit.end);
        assert!(repl.contains("nudillos") && why == "más tensión");
    }

    #[test]
    fn guards_apply_per_paragraph() {
        let d = paras(55);
        let job = job_for(&d, "mejorá la pelea", false);
        let unit = job.chunks[0][0].clone();
        let g = d.as_str();
        // pierde más del 40 %
        let short: String = unit.text.chars().take(unit.text.chars().count() / 3).collect();
        assert_eq!(check_rewrite(&unit, &short, false, g, &[]), Err(Reject::Shrink));
        // lo permite si el autor pidió recortar
        assert!(check_rewrite(&unit, &short, true, g, &[]).is_ok() || check_rewrite(&unit, &short, true, g, &[]) == Err(Reject::Weak));
        // más largo está bien
        let longer = format!("{} Un golpe sordo sacude el suelo y el polvo se alza entre los dos.", unit.text);
        assert!(check_rewrite(&unit, &longer, false, g, &[]).is_ok());
        // objeto inventado
        let inv = unit.text.replace(
            "aprieta el mango del hacha",
            "cierra los dedos sobre el mango de la espada, con los nudillos blancos",
        );
        assert_eq!(check_rewrite(&unit, &inv, false, g, &[]), Err(Reject::Invented(vec!["espada".into()])));
        // un objeto que está en otro lugar de la selección sí vale
        let ground = format!("{g}\nTomás guarda una espada vieja bajo la cama.");
        assert!(check_rewrite(&unit, &inv, false, &ground, &[]).is_ok());
        // o si el autor lo pidió
        assert!(check_rewrite(&unit, &inv, false, g, &["en vez de hacha, espada"]).is_ok());
        assert_eq!(check_rewrite(&unit, &unit.text, false, g, &[]), Err(Reject::Same));
        assert_eq!(check_rewrite(&unit, "  ", false, g, &[]), Err(Reject::Empty));
    }

    #[test]
    fn bad_answers_are_retried_once_and_then_counted() {
        let d = paras(55);
        let mut job = job_for(&d, "mejorá la pelea", false);
        let unit = job.chunks[0][0].clone();
        let inv = unit.text.replace(
            "aprieta el mango del hacha",
            "cierra los dedos sobre el mango de la espada, con los nudillos blancos",
        );
        let ask = judge(&mut job, &reply(1, "m", &inv)).expect("reintenta una vez");
        assert!(ask.contains("espada") && job.index == 0 && job.retried);
        assert!(judge(&mut job, &reply(1, "m", &inv)).is_none());
        assert_eq!((job.index, job.tally.invented, job.ok.len(), job.retried), (1, 1, 0, false));
        // SIN CAMBIO es válido salvo que el autor pida más cambios
        assert!(judge(&mut job, "SIN CAMBIO").is_none());
        assert_eq!(job.tally.no_change, 1);
        let mut bold = job_for(&d, "no mejoramos la pelea, solo unos pocos cambios", true);
        assert!(judge(&mut bold, "SIN CAMBIO").is_some());
        assert!(judge(&mut bold, "SIN CAMBIO").is_none());
        assert_eq!(bold.tally.no_change, 1);
    }

    #[test]
    fn nine_thousand_chars_give_a_proposal_per_chunk_spread_over_the_section() {
        let d = paras(55);
        let mut job = job_for(&d, "como mejoro la pelea?", false);
        let n = job.chunks.len();
        for k in 0..n {
            let unit = job.chunks[k][job.chunks[k].len() / 2].clone();
            let pos = job.chunks[k].len() / 2 + 1;
            let new = format!("{} El aire huele a hierro y a humo, y cada latido le golpea las sienes.", unit.text);
            assert!(judge(&mut job, &reply(pos, "más sensorial", &new)).is_none());
        }
        assert_eq!((job.index, job.ok.len()), (n, n));
        assert!(job.ok.len() >= 6);
        let mut st = AiState::new();
        st.messages.push(ChatMsg { role: Role::User, text: "como mejoro la pelea?".into() });
        let before = d.clone();
        finalize(&mut st, job, &d, Ending::Done);
        assert_eq!(st.changes.len(), n);
        assert_eq!(st.card_meta.len(), n);
        assert_eq!(d, before, "nada toca el documento");
        let starts: Vec<usize> = st
            .changes
            .iter()
            .filter_map(|c| match c {
                ChangeKind::Text { target, .. } => Some(target.start),
                _ => None,
            })
            .collect();
        assert!(starts.windows(2).all(|w| w[0] < w[1]));
        assert!(starts[n - 1] > d.chars().count() * 3 / 4, "llega hasta el final");
    }

    #[test]
    fn cancelling_keeps_the_finished_proposals_and_a_changed_text_drops_stale_ones() {
        let d = paras(55);
        let mut job = job_for(&d, "mejorá la pelea", false);
        let unit = job.chunks[0][1].clone();
        let new = format!("{} Un trueno seco rueda sobre el valle y todos contienen el aliento.", unit.text);
        assert!(judge(&mut job, &reply(2, "m", &new)).is_none());
        let mut st = AiState::new();
        let doc_changed = d.replacen("Parrafo 1:", "Párrafo uno:", 1);
        finalize(&mut st, job, &doc_changed, Ending::Cancelled);
        assert!(st.changes.is_empty());
        let msg = st.notice.clone().unwrap_or_default();
        assert!(msg.contains("Cancelaste") && msg.contains("el texto cambió"), "{msg}");

        let mut job = job_for(&d, "mejorá la pelea", false);
        assert!(judge(&mut job, &reply(2, "m", &new)).is_none());
        let mut st = AiState::new();
        finalize(&mut st, job, &d, Ending::Cancelled);
        assert_eq!(st.changes.len(), 1);
        assert!(st.notice.clone().unwrap_or_default().contains("Cancelaste: revisé 1 de"));
    }

    fn fight_units() -> (String, Unit, Unit) {
        let prev_t = "Retrocede un paso para que los tres entren en fila.";
        let next_t = "Gira medio cuerpo y suelta el hacha con todo el brazo. Entera, con el hierro todavía firme en el mango. Da una vuelta en el aire, dos, y se entierra en el pecho del de en medio, por encima del borde del escudo.";
        let d = format!("{prev_t}\n\n{next_t}");
        let units = split_units(&d, 0);
        assert_eq!(units.len(), 2);
        (d, units[0].clone(), units[1].clone())
    }

    fn axe_rewrite_with_echo() -> &'static str {
        "Retrocede un paso para que los tres entren en fila. Retrocede un paso, dándole a los tres enemigos un frente más amplio. Girando la cadera, lanza el hacha con toda la fuerza de su brazo. El hierro vira en el aire, dos vueltas completas, antes de clavarse en el pecho del de en medio, justo por encima del escudo. El metal chisporrotea al entrar con fuerza."
    }

    #[test]
    fn trims_leading_sentences_copied_from_the_neighbor() {
        let (d, prev, unit) = fight_units();
        let got = check_rewrite_ctx(
            &unit,
            axe_rewrite_with_echo(),
            false,
            &d,
            &[],
            Some(&prev),
            None,
            Some((&d, 0)),
        )
        .expect("queda la reescritura del hacha");
        assert!(got.trimmed);
        assert!(!got.replacement.to_lowercase().contains("retrocede"), "{}", got.replacement);
        assert!(got.replacement.contains("hacha") || got.replacement.contains("hierro"));
        assert_eq!((got.ref_start, got.ref_end), (unit.start, unit.end));
        let (t, did) = trim_neighbor_echo(axe_rewrite_with_echo(), Some(&prev.text), None);
        assert!(did && !t.to_lowercase().contains("retrocede"));
    }

    #[test]
    fn rejects_a_rewrite_whose_sentences_share_a_three_word_start() {
        let (_d, prev, _next) = fight_units();
        let new = "Retrocede un paso para que los tres entren en fila. Retrocede un paso, dándole a los tres enemigos un frente más amplio y un golpe más limpio.";
        assert_eq!(
            check_rewrite_ctx(&prev, new, false, new, &[], None, None, None),
            Err(Reject::Repeat)
        );
        assert!(has_repeated_starts(new));
    }

    #[test]
    fn a_merge_of_two_paragraphs_is_anchored_to_both() {
        let (d, prev, next) = fight_units();
        // Sin repetición interna: reescribe el corto y el del hacha como un solo tramo.
        let new = "Retrocede un paso, dándole a los tres un frente más amplio. Girando la cadera, lanza el hacha con toda la fuerza de su brazo. El hierro vira en el aire, dos vueltas, y se clava en el pecho del de en medio, por encima del borde del escudo.";
        let got = check_rewrite_ctx(&prev, new, false, &d, &[], None, Some(&next), Some((&d, 0)))
            .expect("un tramo que cubre los dos párrafos");
        assert_eq!((got.ref_start, got.ref_end), (prev.start, next.end));
        assert_eq!(got.ref_text, d);
        assert!(got.ref_text.contains("Retrocede") && got.ref_text.contains("Gira medio"));
    }

    #[test]
    fn dedupes_identical_and_overlapping_proposals() {
        let d = paras(55);
        let mut job = job_for(&d, "mejorá la pelea", false);
        let unit = job.chunks[0][1].clone();
        let new = format!("{} El aire huele a hierro y a humo, y cada latido le golpea las sienes.", unit.text);
        assert!(judge(&mut job, &reply(2, "a", &new)).is_none());
        assert_eq!(job.ok.len(), 1);
        job.index = 0;
        job.retried = false;
        // mismo párrafo, otro texto: se solapa, se queda la primera
        let other = format!("{} Un trueno rueda por el valle y todos se agachan contra el barro.", unit.text);
        assert!(judge(&mut job, &reply(2, "b", &other)).is_none());
        assert_eq!((job.ok.len(), job.tally.duplicate), (1, 1));
        // mismo texto normalizado, otro párrafo del mismo tramo
        job.index = 0;
        job.retried = false;
        // el texto nuevo es el de la primera propuesta (normalizado igual)
        assert!(judge(&mut job, &reply(1, "c", &new)).is_none());
        assert_eq!((job.ok.len(), job.tally.duplicate), (1, 2));
        // dedupe de lista: dos entradas idénticas, se queda la primera
        let a = job.ok[0].clone();
        let r = job.refs[0].clone();
        let (kept, refs, dropped) = dedupe_keep_first(vec![a.clone(), a.clone()], vec![r.clone(), r.clone()]);
        assert_eq!((kept.len(), refs.len(), dropped), (1, 1, 1));
    }

    #[test]
    fn neighbor_paragraphs_are_read_only_in_the_prompt() {
        let d = paras(55);
        let job = job_for(&d, "mejorá la pelea", false);
        // segundo tramo: el anterior y el siguiente van marcados
        let mut job = job;
        job.index = 1;
        let msgs = job.messages();
        let user = &msgs[1].1;
        assert!(user.contains("NO REESCRIBIR"), "{user}");
        let before = job.chunks[0].last().unwrap();
        let after = job.chunks[2].first().unwrap();
        assert!(user.contains("CONTEXTO ANTERIOR (NO REESCRIBIR)"));
        assert!(user.contains("CONTEXTO SIGUIENTE (NO REESCRIBIR)"));
        assert!(user.contains(&before.text));
        assert!(user.contains(&after.text));
        assert!(user.contains("NUEVO no debe incluir frases del contexto"));
    }

    /// Prueba en vivo con Ollama (qwen2.5:7b) sobre ~9000 caracteres del final del capítulo de prueba.
    /// `cargo test --features ai-assistant live_chunked -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn live_chunked_battle_with_qwen25_7b() {
        let path = r"D:\VsCode\proyects\Babylon\_tmp_ai\chapter_test.txt";
        let full = std::fs::read_to_string(path).expect("capítulo de prueba");
        let chars: Vec<char> = full.chars().collect();
        let mut a = chars.len().saturating_sub(9_000);
        while a < chars.len() && chars[a - 1] != '\n' {
            a += 1;
        }
        let sel: String = chars[a..].iter().collect();
        println!("selección: {} caracteres", sel.chars().count());
        let user = std::env::var("BABYLON_LIVE_ASK")
            .unwrap_or_else(|_| "como mejoro la pelea entre el vendado y la iglesia?".to_owned());
        let model = std::env::var("BABYLON_LIVE_MODEL").unwrap_or_else(|_| "qwen2.5:7b".to_owned());
        let units = split_units(&sel, 0);
        let mut job = MultiJob::new(
            plan_chunks(&units),
            user.clone(),
            revise::is_followup(&user),
            false,
            sel.clone(),
            user.clone(),
            target_of(&sel),
            "http://localhost:11434".into(),
            model.clone(),
            16384,
            sel.clone(),
            0,
        );
        println!("{} párrafos, {} tramos", units.len(), job.chunks.len());
        let ask = |msgs: &[(&'static str, String)]| -> String {
            let body = serde_json::json!({
                "model": model, "stream": false, "think": false, "keep_alive": "10m",
                "options": {"num_ctx": 16384, "temperature": 0.7, "num_predict": 1200},
                "messages": msgs.iter().map(|(r, c)| serde_json::json!({"role": r, "content": c})).collect::<Vec<_>>(),
            });
            let agent = ureq::AgentBuilder::new().timeout_read(std::time::Duration::from_secs(600)).build();
            let resp = agent
                .post("http://localhost:11434/api/chat")
                .set("Content-Type", "application/json")
                .send_string(&body.to_string())
                .expect("ollama");
            let v: serde_json::Value = serde_json::from_reader(resp.into_reader()).expect("json");
            v["message"]["content"].as_str().unwrap_or("").to_owned()
        };
        let t0 = std::time::Instant::now();
        let mut calls = 0;
        while job.index < job.chunks.len() {
            let k = job.index;
            let base = job.messages();
            let mut msgs = base.clone();
            loop {
                let r = ask(&msgs);
                calls += 1;
                let before = job.ok.len();
                match judge(&mut job, &r) {
                    Some(q) => {
                        msgs.push(("assistant", r));
                        msgs.push(("user", q));
                    }
                    None => {
                        println!("tramo {}/{}: {}", k + 1, job.chunks.len(), if job.ok.len() > before { "propuesta" } else { "sin propuesta" });
                        break;
                    }
                }
            }
        }
        println!("{} propuestas, recortadas: {}, descartes: {:?}, {} llamadas, {:.0} s", job.ok.len(), job.tally.trimmed, job.tally, calls, t0.elapsed().as_secs_f32());
        for (s, e, o, r, why) in &job.ok {
            println!("--- [{s}..{e}] {why}\nANTES: {o}\nDESPUES: {r}");
        }
        assert!(!job.ok.is_empty());
    }
}