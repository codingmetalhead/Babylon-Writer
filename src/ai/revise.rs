//! «Pedir cambio» sobre una propuesta, varias propuestas por respuesta y chequeo de objetos
//! inventados. Nada acá toca el documento: el texto solo cambia por `apply_proposal` (clic en
//! Aplicar). Estas funciones solo reemplazan o agregan propuestas pendientes.

use super::*;
use std::collections::BTreeSet;

/// Contexto (caracteres) a cada lado del pasaje del que pueden salir objetos y nombres.
const GROUND_CONTEXT: usize = 1_200;
/// Contexto que se le muestra al modelo al pedir un cambio.
const REVISE_CONTEXT: usize = 600;
const MAX_REVISE_COMMENT: usize = 500;
const MAX_PROPOSALS: usize = 6;
const MAX_HISTORY: usize = 5;

/// Armas y objetos que el modelo tiende a inventar. «lanza» (verbo) queda afuera a propósito.
const OBJECT_WORDS: &[&str] = &[
    "cuchillo", "cuchilla", "daga", "punal", "puñal", "espada", "sable", "hacha", "lanzas", "arco", "flecha",
    "ballesta", "escudo", "maza", "martillo", "garrote", "baston", "latigo", "pistola", "rifle", "fusil",
    "escopeta", "bomba", "antorcha", "hoz", "guadana", "tridente", "machete", "navaja", "alabarda", "yelmo",
    "llave", "anillo", "collar", "mapa", "corona", "amuleto", "cofre", "linterna", "farol", "moneda",
    "espejo", "baculo", "cetro",
];

fn object_hits(text: &str) -> BTreeSet<&'static str> {
    let f = prompt::fold_key(text);
    let mut out = BTreeSet::new();
    for w in f.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() >= 3) {
        let cands = [w, w.strip_suffix('s').unwrap_or(w), w.strip_suffix("es").unwrap_or(w)];
        for c in cands {
            if let Some(o) = OBJECT_WORDS.iter().find(|o| **o == c) {
                out.insert(*o);
            }
        }
    }
    out
}

/// Armas u objetos que `replacement` nombra y que no están en `source` (el fragmento y lo que lo
/// rodea) ni en lo que el autor pidió (`allowed`: su pedido o su comentario).
pub(super) fn invented_objects(source: &str, replacement: &str, allowed: &[&str]) -> Vec<String> {
    let mut ok = object_hits(source);
    for a in allowed {
        ok.extend(object_hits(a));
    }
    object_hits(replacement)
        .into_iter()
        .filter(|o| !ok.contains(o))
        .map(str::to_owned)
        .collect()
}

/// El pasaje anclado más el texto que lo rodea.
pub(super) fn grounding_source(doc_text: &str, start: usize, end: usize) -> String {
    let len = doc_text.chars().count();
    let a = start.saturating_sub(GROUND_CONTEXT).min(len);
    let b = (end + GROUND_CONTEXT).min(len).max(a);
    prompt::char_slice(doc_text, a, b)
}

/// Lo último que pidió el autor (hasta 3 mensajes): de ahí salen los objetos permitidos.
pub(super) fn recent_user_text(st: &AiState) -> String {
    st.messages
        .iter()
        .rev()
        .filter(|m| m.role == Role::User)
        .take(3)
        .map(|m| m.text.as_str())
        .collect::<Vec<_>>()
        .join("\n")
}

pub(super) fn grounding_message(words: &[String]) -> String {
    format!(
        "Tu propuesta introduce {}, que no aparece en el texto. Los objetos, armas, nombres y lugares de los personajes salen SOLO del texto: conservá la palabra original del fragmento y no agregues objetos nuevos. Respondé SOLO con este formato, en español:\n<<<TEXTO\nORIGINAL:\n(el pasaje exacto, tal cual está en el documento)\nNUEVO:\n(ese mismo pasaje con el cambio, sin objetos nuevos)\n>>>",
        words.iter().map(|w| format!("«{w}»")).collect::<Vec<_>>().join(", ")
    )
}

/// Propuesta con un objeto inventado: se pide de nuevo una vez y, si repite, se descarta.
pub(super) fn discard_invented(st: &mut AiState, words: Vec<String>, retried: bool) -> Retry {
    if !retried {
        st.ground_words = words.join(", ");
        return Retry::Grounded;
    }
    st.pending_edit = None;
    let msg = format!(
        "La propuesta introducía «{}», que no está en el texto, y se descartó.",
        words.join(", ")
    );
    push_assistant(st, msg.clone());
    st.notice = Some(msg);
    Retry::No
}

// ───────────────────────── prompts ─────────────────────────

/// ¿Hay un verbo de recorte (acortar, borrar, resumir…)? «mejorá toda la pelea» no lo es.
pub(super) fn asks_to_cut(text: &str) -> bool {
    let t = prompt::fold_key(text);
    ["acort", "recort", "reduc", "condens", "resum", "achic", "borr", "elimin", "corta", "quita"]
        .iter()
        .any(|k| t.contains(k))
}

/// ¿Pide mejorar, pulir, reescribir o hacer un pasaje más intenso, épico o emocionante?
pub(super) fn wants_improve(text: &str) -> bool {
    let t = prompt::fold_key(text);
    // «¿qué se puede mejorar?» es opinión, no un pedido de reescritura.
    let opinion = t.contains('?')
        && (t.contains("que se puede")
            || t.contains("que mejorar")
            || t.contains("que te parece")
            || t.contains("que opin")
            || t.contains("cual "))
        && !t.contains("como ");
    if opinion {
        return false;
    }
    const KEYS: &[&str] = &[
        "mejor",
        "pulir",
        "puli ",
        "pule ",
        "reescri",
        "reformul",
        "parafrase",
        "epico",
        "epica",
        "frenetic",
        "emocionan",
        "intens",
        "dramati",
        "dinamico",
        "dinamica",
        "mas ritmo",
        "mas tension",
        "mas fuerza",
        "mas vivo",
        "mas viva",
        "mas cambios",
        "mas propuestas",
        "mas sugerencias",
        "pocos cambios",
        "poco cambio",
        "no mejoramos",
        "no mejoraste",
    ];
    if KEYS.iter().any(|k| t.contains(k)) {
        return true;
    }
    let how = t.contains("como ")
        || t.contains("como podria")
        || t.contains("como hacemos")
        || t.contains("como hago")
        || t.contains("como puedo")
        || t.contains("de que forma");
    how && (t.contains("mas ") || t.contains("esto") || t.contains("haga") || t.contains("hagamos"))
}

/// Varias propuestas: mejora, estilo o reescritura sobre un alcance largo (>2500).
pub(super) fn wants_multi(text: &str, scope_chars: usize) -> bool {
    scope_chars > prompt::LARGE_SELECTION_CHARS && (wants_improve(text) || wants_broad(text))
}

pub(super) fn wants_broad(text: &str) -> bool {
    let t = prompt::fold_key(text);
    let section = [
        "toda la", "todo el", "toda esta", "todo este", "la escena", "esta escena", "la pelea", "esta pelea",
        "la seccion", "esta seccion", "el pasaje", "el capitulo", "las partes", "varias partes",
    ]
    .iter()
    .any(|k| t.contains(k));
    section && (prompt::wants_edit(text) || wants_improve(text) || t.contains("mejor"))
}

/// ¿Retoma el trabajo anterior? («no mejoramos la escena», «más cambios», «de nuevo», «seguí»…)
pub(super) fn is_followup(text: &str) -> bool {
    let t = prompt::fold_key(text);
    [
        "mas cambios", "mas propuestas", "mas sugerencias", "mas partes", "pocos cambios", "poco cambio",
        "unos pocos", "no mejoramos", "no mejoraste", "no cambiaste", "solo cambiaste", "solo hiciste",
        "solo unos", "otra vez", "de nuevo", "segui con", "segui mejorando", "mas profund", "mas ambicios",
        "mas a fondo", "mas todavia", "la misma escena", "el mismo pasaje", "la misma seleccion",
        "la misma parte", "esa escena", "esa parte", "ese pasaje", "esta bien pero",
    ]
    .iter()
    .any(|k| t.contains(k))
}

/// Dónde está hoy la selección que el autor tenía antes (puede haber cambiado por dentro si aplicó
/// propuestas). `None` si no se la puede ubicar con seguridad.
pub(super) fn resolve_scope(doc_text: &str, mem: &Target) -> Option<(usize, usize)> {
    let len = doc_text.chars().count();
    if mem.end > mem.start && mem.end <= len && prompt::char_slice(doc_text, mem.start, mem.end) == mem.original {
        return Some((mem.start, mem.end));
    }
    let n = mem.original.chars().count();
    if n < 200 {
        return None;
    }
    let char_pos = |byte: usize| doc_text[..byte].chars().count();
    if let Some(byte) = doc_text.find(&mem.original) {
        let a = char_pos(byte);
        return Some((a, a + n));
    }
    // El texto cambió por dentro: se busca por el principio y el final.
    let head: String = mem.original.chars().take(100).collect();
    let tail: String = {
        let v: Vec<char> = mem.original.chars().rev().take(100).collect();
        v.into_iter().rev().collect()
    };
    let a = if doc_text.matches(&head).count() == 1 {
        doc_text.find(&head).map(char_pos)
    } else {
        None
    }
    .or_else(|| (mem.start < len).then_some(mem.start))?;
    let b = if doc_text.matches(&tail).count() == 1 {
        doc_text.rfind(&tail).map(|byte| char_pos(byte) + tail.chars().count())
    } else {
        None
    }?;
    (b > a && b - a >= n / 2 && b - a <= n * 2).then_some((a, b))
}

/// Selección a reutilizar: solo si no hay una selección actual, el mensaje retoma el trabajo
/// anterior y la selección recordada se puede ubicar.
pub(super) fn scope_for_followup(
    mem: Option<&Target>,
    doc_text: &str,
    current: (usize, usize),
    user: &str,
) -> Option<(usize, usize)> {
    if current.0 < current.1 || !is_followup(user) {
        return None;
    }
    resolve_scope(doc_text, mem?)
}

pub(super) const RETRY_SPREAD_MESSAGE: &str = "El alcance es largo y solo devolviste un cambio. Necesito entre 3 y 6 bloques <<<TEXTO … >>> en pasajes DISTINTOS (principio, medio y final). Cada ORIGINAL es una cita exacta de una frase o un párrafo corto; cada NUEVO lo reescribe de forma sustancial, no un ajuste de tres palabras. Antes de cada bloque, una línea «Motivo: …». Respondé SOLO con esos bloques.";

/// Un solo bloque (o ninguno) en un alcance largo: se pide de nuevo una vez, con más cambios repartidos.
pub(super) fn needs_spread_retry(user: &str, scope_chars: usize, n_blocks: usize, retried: bool) -> bool {
    !retried && n_blocks <= 1 && wants_multi(user, scope_chars)
}

pub(super) fn apply_tighten(start: usize, end: usize, original: String, replacement: String) -> (usize, usize, String, String) {
    let (pre, suf, o, r) = super::diffview::tighten_edit(&original, &replacement);
    if o.trim().is_empty() && r.trim().is_empty() {
        return (start, end, original, replacement);
    }
    let new_start = start + pre;
    let new_end = end.saturating_sub(suf);
    if new_end < new_start {
        return (start, end, original, replacement);
    }
    (new_start, new_end, o, r)
}

/// Una propuesta es sustancial si reescribe una frase o un párrafo, no un ajuste de tres palabras.
pub(super) fn is_substantive(original: &str, replacement: &str) -> bool {
    let (_, _, o, r) = super::diffview::tighten_edit(original, replacement);
    let del = o.split_whitespace().count();
    let ins = r.split_whitespace().count();
    if o.chars().count() < 60 && del <= 5 && ins <= 6 {
        return false;
    }
    o.chars().count() >= 40 || r.chars().count() >= 40
}

/// Refuerzo del prompt cuando el pedido abarca un alcance largo.
pub(super) fn with_hint(system: String, user: &str, scope_chars: usize) -> String {
    if wants_multi(user, scope_chars) {
        format!(
            "{system}\nEl autor pidió mejorar un alcance largo: devolvé entre 3 y 6 bloques <<<TEXTO … >>> seguidos, en pasajes DISTINTOS del principio, el medio y el final. Cada ORIGINAL es una cita exacta (una frase o un párrafo corto, sin superponerse). Cada NUEVO reescribe ese pasaje de forma sustancial, no un ajuste de tres palabras. Antes de cada bloque, una línea «Motivo: …». No devuelvas un solo bloque."
        )
    } else {
        system
    }
}

pub(super) fn revise_system_prompt() -> String {
    "Eres un asistente de escritura para un editor de novelas ligeras. Respondes siempre en español.\n\
Te paso UN fragmento ORIGINAL del documento, la PROPUESTA ACTUAL que lo reemplaza y el COMENTARIO del autor. Revisá SOLO esa propuesta según el comentario y conservá todo lo demás igual: mismas frases, mismo orden, mismo estilo y tiempo verbal; cambiá únicamente lo que el comentario pide.\n\
Reglas:\n\
- Los objetos, armas, nombres y lugares de los personajes salen SOLO del texto que ves (ORIGINAL y CONTEXTO). Si no estás seguro, conservá la palabra original. No introduzcas objetos ni armas nuevos, salvo que el comentario del autor los pida.\n\
- Nunca borres ni resumas texto que el autor no pidió borrar.\n\
- NUEVO es la propuesta completa ya revisada (reemplaza al ORIGINAL), solo en español.\n\
- No expliques. Respondé SOLO con este formato exacto (la línea <<<TEXTO va sola y la línea >>> va sola al final):\n\
<<<TEXTO\nORIGINAL:\n(el mismo pasaje ORIGINAL, tal cual)\nNUEVO:\n(la propuesta revisada)\n>>>"
        .to_owned()
}

pub(super) fn revise_user_message(before: &str, original: &str, current: &str, comment: &str, after: &str) -> String {
    format!(
        "CONTEXTO ANTES (no lo reescribas):\n{before}\n\n--- ORIGINAL ---\n{original}\n--- PROPUESTA ACTUAL ---\n{current}\n--- CONTEXTO DESPUÉS (no lo reescribas) ---\n{after}\n--- COMENTARIO DEL AUTOR ---\n{comment}\n--- FIN ---\nDevolvé SOLO el bloque con la propuesta revisada."
    )
}

// ───────────────────────── estado de las tarjetas ─────────────────────────

/// Número y motivo de una de varias propuestas de la misma respuesta.
#[derive(Clone)]
pub(super) struct CardMeta {
    pub(super) index: usize,
    pub(super) total: usize,
    pub(super) reason: String,
}

/// Revisión en curso de una propuesta (la tarjeta se identifica por su pasaje original).
pub(super) struct ReviseJob {
    pub(super) key: String,
    pub(super) comment: String,
    pub(super) retried: bool,
    /// Pasaje original y lo que lo rodea: de acá salen los objetos permitidos.
    pub(super) source: String,
}

pub(super) fn find_text_change(st: &AiState, key: &str) -> Option<usize> {
    st.changes
        .iter()
        .position(|c| matches!(c, ChangeKind::Text { target, .. } if target.original == key))
}

pub(super) fn input_for<'a>(inputs: &'a mut Vec<(String, String)>, key: &str) -> &'a mut String {
    let pos = inputs.iter().position(|(k, _)| k == key).unwrap_or_else(|| {
        inputs.push((key.to_owned(), String::new()));
        inputs.len() - 1
    });
    &mut inputs[pos].1
}

pub(super) fn meta_for<'a>(metas: &'a [(String, CardMeta)], key: &str) -> Option<&'a CardMeta> {
    metas.iter().find(|(k, _)| k == key).map(|(_, m)| m)
}

pub(super) fn history_len(hist: &[(String, Vec<String>)], key: &str) -> usize {
    hist.iter().find(|(k, _)| k == key).map_or(0, |(_, v)| v.len())
}

fn push_hist(hist: &mut Vec<(String, Vec<String>)>, key: &str, old: String) {
    let pos = hist.iter().position(|(k, _)| k == key).unwrap_or_else(|| {
        hist.push((key.to_owned(), Vec::new()));
        hist.len() - 1
    });
    let v = &mut hist[pos].1;
    v.push(old);
    if v.len() > MAX_HISTORY {
        v.remove(0);
    }
}

/// Olvida números, historial y textos de tarjetas que ya no existen (aplicadas o descartadas).
pub(super) fn prune(st: &mut AiState) {
    let changes = &st.changes;
    let alive = |k: &String| {
        changes
            .iter()
            .any(|c| matches!(c, ChangeKind::Text { target, .. } if &target.original == k))
    };
    st.card_meta.retain(|(k, _)| alive(k));
    st.revise_hist.retain(|(k, _)| alive(k));
    st.revise_inputs.retain(|(k, _)| alive(k));
}

// ───────────────────────── varias propuestas por respuesta ─────────────────────────

/// Varios bloques anclados (pedido de una sección entera): cada uno pasa por el ancla, el chequeo de
/// solapes, la guarda de borrado y el de objetos inventados. Los que fallan se descartan y se informa
/// cuántos. Devuelve `false` solo si la selección es corta (entonces sigue el camino de una sola propuesta).
pub(super) fn commit_multi(st: &mut AiState, doc_text: &str, target: &Target, blocks: Vec<prompt::Block>) -> bool {
    let sel_len = target.end.saturating_sub(target.start);
    if target.from_selection && sel_len <= prompt::LARGE_SELECTION_CHARS {
        return false;
    }
    let selection = target.from_selection.then_some((target.start, target.end));
    let user = last_user_text(st);
    let allow_cut = prompt::wants_large_cut(&user) && asks_to_cut(&user);
    let recent = recent_user_text(st);
    let total = blocks.len();
    // (inicio, fin, original, reemplazo, motivo)
    let mut ok: Vec<(usize, usize, String, String, String)> = Vec::new();
    let (mut no_anchor, mut overlap, mut shrink, mut invented, mut same, mut extra, mut weak) = (0, 0, 0, 0, 0, 0, 0);
    for b in blocks {
        match prompt::bind_text_proposal(doc_text, selection, b.quote.as_deref(), &b.proposal, allow_cut) {
            prompt::BindOutcome::Apply { start, end, original } => {
                if selection == Some((start, end)) {
                    no_anchor += 1;
                    continue;
                }
                if ok.iter().any(|a| start < a.1 && a.0 < end) {
                    overlap += 1;
                    continue;
                }
                let replacement = prompt::trim_overlap(doc_text, start, end, &b.proposal);
                if !allow_cut && prompt::massive_shrink(&original, &replacement).is_some() {
                    shrink += 1;
                    continue;
                }
                let src = grounding_source(doc_text, start, end);
                if !invented_objects(&src, &replacement, &[&recent]).is_empty() {
                    invented += 1;
                    continue;
                }
                if replacement.trim() == original.trim() {
                    same += 1;
                    continue;
                }
                let (start, end, original, replacement) =
                    apply_tighten(start, end, original, replacement);
                if replacement.trim() == original.trim() {
                    same += 1;
                    continue;
                }
                if !is_substantive(&original, &replacement) {
                    weak += 1;
                    continue;
                }
                if ok.len() >= MAX_PROPOSALS {
                    extra += 1;
                    continue;
                }
                ok.push((start, end, original, replacement, b.reason));
            }
            _ => no_anchor += 1,
        }
    }
    if ok.is_empty() {
        let msg = format!(
            "No pude armar propuestas aplicables: se descartaron las {total} (sin ancla exacta, superpuestas, que borraban de más o que inventaban objetos). Pedime un cambio más puntual o seleccioná el pasaje."
        );
        st.pending_edit = None;
        push_assistant(st, msg.clone());
        st.notice = Some(msg);
        return true;
    }
    ok.sort_by_key(|a| a.0);
    let n = ok.len();
    let dropped = total - n;
    let note = (dropped > 0).then(|| {
        let mut why: Vec<String> = Vec::new();
        for (c, t) in [
            (no_anchor, "sin ancla exacta"),
            (overlap, "superpuestas"),
            (shrink, "borraban de más"),
            (invented, "inventaban objetos"),
            (same, "sin cambios"),
            (weak, "eran un ajuste mínimo"),
            (extra, "pasaban el máximo"),
        ] {
            if c > 0 {
                why.push(format!("{c} {t}"));
            }
        }
        format!("Se descartaron {dropped} de {total} propuestas ({}).", why.join(", "))
    });
    publish_multi(st, doc_text, target, ok, note)
}

/// Deja las propuestas ya validadas como tarjetas 1/N (ordenadas por posición). No toca el documento.
pub(super) fn publish_multi(
    st: &mut AiState,
    doc_text: &str,
    target: &Target,
    mut ok: Vec<(usize, usize, String, String, String)>,
    note: Option<String>,
) -> bool {
    ok.sort_by_key(|a| a.0);
    let n = ok.len();
    st.pending_edit = None;
    st.card_meta.clear();
    let first = st.changes.len();
    let mut msg = if n > 1 {
        let mut lines = vec![format!(
            "Te dejo {n} propuestas sobre pasajes distintos de la sección:"
        )];
        for (i, (_, _, original, replacement, reason)) in ok.iter().enumerate() {
            let reason = prompt::explanation_only(reason, &[doc_text, replacement]);
            let bit = if reason.is_empty() {
                prompt::change_summary(original, replacement)
            } else {
                reason
            };
            lines.push(format!("Propuesta {}: {bit}", i + 1));
        }
        lines.push(
            "En cada tarjeta elegí Aplicar, Pedir cambio o Descartar; o usá Aplicar todas. Nada se modifica hasta que lo confirmes."
                .to_owned(),
        );
        lines.join("\n")
    } else {
        "Te dejo una propuesta. Revisala en la vista doble y elegí Aplicar o Descartar.".to_owned()
    };
    for (i, (start, end, original, replacement, reason)) in ok.into_iter().enumerate() {
        if n > 1 {
            st.card_meta.push((
                original.clone(),
                CardMeta {
                    index: i + 1,
                    total: n,
                    reason: prompt::explanation_only(&reason, &[doc_text, &replacement]),
                },
            ));
        }
        st.changes.push(ChangeKind::Text {
            target: Target {
                tab: target.tab,
                pane: target.pane,
                start,
                end,
                original,
                from_selection: false,
            },
            replacement,
            blocked: None,
        });
    }
    if let Some(note) = note.as_ref() {
        msg.push_str("\n\n");
        msg.push_str(note);
    }
    push_assistant(st, msg);
    st.notice = note;
    st.diff_open = Some(first);
    st.diff_center = true;
    true
}

// ───────────────────────── «Pedir cambio» ─────────────────────────

pub(super) enum Eval {
    Accept { idx: usize, text: String, comment: String },
    Retry { label: String, ask: String },
    Drop(String),
}

/// Decide qué hacer con la respuesta del modelo a un pedido de cambio. Pura: no toca el estado.
pub(super) fn evaluate(st: &AiState, job: &ReviseJob, doc_text: &str, reply: &str) -> Eval {
    if reply.trim().is_empty() {
        return Eval::Drop("No llegó una revisión; la propuesta quedó como estaba.".into());
    }
    let parsed = prompt::parse_reply(reply);
    let Some(text) = parsed.proposal.filter(|t| !t.trim().is_empty()) else {
        return if job.retried {
            Eval::Drop("El modelo no devolvió la propuesta revisada; quedó como estaba.".into())
        } else {
            Eval::Retry {
                label: "El modelo no marcó el bloque; se lo pido de nuevo…".into(),
                ask: prompt::RETRY_BLOCK_MESSAGE.to_owned(),
            }
        };
    };
    let Some(idx) = find_text_change(st, &job.key) else {
        return Eval::Drop("Esa propuesta ya no está; no cambié nada.".into());
    };
    let ChangeKind::Text { target, replacement: old, .. } = &st.changes[idx] else {
        return Eval::Drop("Esa propuesta ya no está; no cambié nada.".into());
    };
    let allow_cut = (prompt::wants_large_cut(&job.comment) && asks_to_cut(&job.comment))
        || prompt::massive_shrink(&target.original, old).is_some();
    let (s0, e0, found) = prompt::resolve_text_target(doc_text, target.start, target.end, &target.original, (0, 0), target.start);
    let text = if !target.original.is_empty() && found == target.original {
        prompt::trim_overlap(doc_text, s0, e0, &text)
    } else {
        text
    };
    if !allow_cut && prompt::massive_shrink(&target.original, &text).is_some() {
        return if job.retried {
            Eval::Drop(format!("{DISCARDED_NOTE} La propuesta quedó como estaba."))
        } else {
            Eval::Retry {
                label: "La revisión borraba demasiado texto; la pido de nuevo con cambios puntuales…".into(),
                ask: prompt::RETRY_STRICT_MESSAGE.to_owned(),
            }
        };
    }
    let recent = recent_user_text(st);
    let inv = invented_objects(&job.source, &text, &[&job.comment, &recent]);
    if !inv.is_empty() {
        let words = inv.join(", ");
        return if job.retried {
            Eval::Drop(format!(
                "La revisión introducía «{words}», que no está en el texto; la propuesta quedó como estaba."
            ))
        } else {
            Eval::Retry {
                label: format!("La revisión introducía «{words}», que no está en el texto; la pido de nuevo…"),
                ask: grounding_message(&inv),
            }
        };
    }
    if text.trim() == old.trim() {
        return Eval::Drop("La revisión no cambió nada respecto de la propuesta actual.".into());
    }
    let comment = prompt::explanation_only(&parsed.comment, &[doc_text, &text]);
    Eval::Accept { idx, text, comment }
}

/// Reemplaza la propuesta `idx` por la revisada (guarda la anterior en el historial). Sigue sin
/// aplicarse: el documento no se toca.
pub(super) fn apply_revision(st: &mut AiState, idx: usize, key: &str, text: String, comment: String) {
    let ChangeKind::Text { target, replacement: old, .. } = st.changes[idx].clone() else {
        return;
    };
    push_hist(&mut st.revise_hist, key, old);
    st.changes[idx] = ChangeKind::Text {
        target,
        replacement: text,
        blocked: None,
    };
    st.cut_confirm = None;
    st.diff_cache = None;
    st.error = None;
    st.notice = Some("Propuesta revisada. Todavía no se aplicó nada.".into());
    push_assistant(
        st,
        if comment.is_empty() {
            "Revisé la propuesta según tu comentario. Sigue sin aplicarse: revisala y elegí Aplicar o Descartar.".to_owned()
        } else {
            comment
        },
    );
    if st.diff_open == Some(idx) {
        st.diff_center = true;
    }
}

/// «Deshacer cambio de propuesta»: vuelve a la versión anterior de esa propuesta.
pub(super) fn undo_revision(st: &mut AiState, key: &str) {
    let Some(prev) = st
        .revise_hist
        .iter_mut()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| v.pop())
    else {
        return;
    };
    let Some(idx) = find_text_change(st, key) else {
        return;
    };
    if let ChangeKind::Text { replacement, blocked, .. } = &mut st.changes[idx] {
        *replacement = prev;
        *blocked = None;
    }
    st.cut_confirm = None;
    st.diff_cache = None;
    st.notice = Some("Volví a la versión anterior de la propuesta.".into());
    if st.diff_open == Some(idx) {
        st.diff_center = true;
    }
}

/// Pide al modelo revisar SOLO la propuesta `key` según el comentario escrito en su tarjeta.
pub(super) fn start_revision(ctx: &Context, st: &mut AiState, doc: &Document, key: &str) {
    if st.stream.is_some() || st.revise.is_some() {
        st.notice = Some("Esperá a que termine el pedido en curso.".into());
        return;
    }
    let comment: String = input_for(&mut st.revise_inputs, key)
        .trim()
        .chars()
        .take(MAX_REVISE_COMMENT)
        .collect();
    if comment.is_empty() {
        return;
    }
    if st.settings.model.is_empty() {
        st.error = Some("Elegí un modelo de Ollama.".to_owned());
        return;
    }
    let Some(idx) = find_text_change(st, key) else {
        return;
    };
    let ChangeKind::Text { target, replacement, .. } = st.changes[idx].clone() else {
        return;
    };
    let len = doc.text.chars().count();
    let (s0, e0, found) = prompt::resolve_text_target(&doc.text, target.start, target.end, &target.original, (0, 0), target.start);
    let (s, e) = if !target.original.is_empty() && found == target.original {
        (s0, e0)
    } else {
        (target.start.min(len), target.end.min(len))
    };
    let before = prompt::char_slice(&doc.text, s.saturating_sub(REVISE_CONTEXT), s);
    let after = prompt::char_slice(&doc.text, e, (e + REVISE_CONTEXT).min(len));
    let source = grounding_source(&doc.text, s, e);
    let system = revise_system_prompt();
    let user = revise_user_message(&before, &target.original, &replacement, &comment, &after);
    st.error = None;
    st.notice = None;
    st.steps.clear();
    st.thinking.clear();
    st.messages.push(ChatMsg {
        role: Role::User,
        text: format!("Pedir cambio a la propuesta: {comment}"),
    });
    input_for(&mut st.revise_inputs, key).clear();
    step(st, "Reviso solo esa propuesta según tu comentario…");
    background::chat_started();
    st.cold_next = true;
    let host = st.settings.host.clone();
    let model = st.settings.model.clone();
    restart_stream(
        ctx,
        st,
        host,
        model,
        vec![("system", system), ("user", user)],
        prompt::CTX_SMALL,
        false,
        target,
        String::new(),
        0,
        true,
        None,
        None,
    );
    st.revise = Some(ReviseJob {
        key: key.to_owned(),
        comment,
        retried: false,
        source,
    });
}

/// Respuesta del modelo a un pedido de cambio: reemplaza la tarjeta (sin aplicar), reintenta una
/// vez o deja la propuesta como estaba.
pub(super) fn finish_revision(ctx: &Context, st: &mut AiState, s: Streaming, reply: String, doc_text: &str) {
    let Some(mut job) = st.revise.take() else {
        return;
    };
    if st.error.is_some() {
        return;
    }
    match evaluate(st, &job, doc_text, &reply) {
        Eval::Accept { idx, text, comment } => apply_revision(st, idx, &job.key, text, comment),
        Eval::Drop(msg) => {
            st.notice = Some(msg.clone());
            push_assistant(st, msg);
        }
        Eval::Retry { label, ask } => {
            job.retried = true;
            step(st, label);
            let mut msgs = s.messages.clone();
            msgs.push(("assistant", reply));
            msgs.push(("user", ask));
            st.cold_next = true;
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
                true,
                None,
                None,
            );
            st.revise = Some(job);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc() -> String {
        [
            "Adam cruza el patio de la aldea con paso lento y la cabeza gacha, sin hablar con nadie.",
            "El muchacho levanta el hacha con las dos manos y la deja caer sobre el tronco de roble.",
            "Tomás cierra la puerta del establo y apaga la lámpara sin decir nada más esa noche.",
        ]
        .join("\n\n")
    }

    fn whole(d: &str) -> Target {
        Target {
            tab: None,
            pane: 0,
            start: 0,
            end: d.chars().count(),
            original: d.to_owned(),
            from_selection: false,
        }
    }

    fn state(user: &str) -> AiState {
        let mut st = AiState::new();
        st.messages.push(ChatMsg {
            role: Role::User,
            text: user.to_owned(),
        });
        st
    }

    fn block(original: &str, nuevo: &str, reason: &str) -> String {
        format!("Motivo: {reason}\n<<<TEXTO\nORIGINAL:\n{original}\nNUEVO:\n{nuevo}\n>>>\n")
    }

    #[test]
    fn invented_weapons_are_flagged_unless_the_author_asked() {
        let src = "El muchacho levanta el hacha con las dos manos.";
        assert_eq!(
            invented_objects(src, "El muchacho levanta el cuchillo con las dos manos.", &[]),
            vec!["cuchillo".to_owned()]
        );
        assert!(invented_objects(src, "El muchacho levanta las hachas.", &[]).is_empty());
        assert!(invented_objects(src, "El muchacho levanta la espada.", &["en vez de hacha, espada"]).is_empty());
        assert!(invented_objects(src, "Lanza un grito y corre.", &[]).is_empty(), "el verbo no es un arma");
    }

    #[test]
    fn grounding_rules_are_in_the_chat_and_revision_prompts_and_no_example_weapon() {
        let sys = prompt::system_prompt(Scope::Chapter, "texto", false, false);
        assert!(sys.contains("salen SOLO del texto"));
        assert!(sys.contains("Motivo:") && sys.contains("entre 3 y 6 bloques"));
        assert!(!sys.to_lowercase().contains("cuchillo"), "el ejemplo del prompt no puede traer armas");
        assert!(revise_system_prompt().contains("No introduzcas objetos ni armas nuevos"));
        assert!(with_hint("S".into(), "¿cómo mejorar toda la pelea?", 9_154).contains("3 y 6 bloques"));
        assert_eq!(with_hint("S".into(), "cambiá el nombre de Ana", 9_154), "S");
    }

    #[test]
    fn several_blocks_are_parsed_with_their_reasons() {
        let reply = format!(
            "Te dejo varios ajustes.\n{}{}{}",
            block("El muchacho levanta el hacha con las dos manos", "El muchacho alza el hacha", "el golpe no tiene peso."),
            block("Tomás cierra la puerta del establo", "Tomás cierra de un golpe la puerta del establo", "falta tensión."),
            block("Adam cruza el patio de la aldea", "Adam cruza el patio de la aldea, rígido", "el miedo no se ve."),
        );
        let bs = prompt::parse_blocks(&reply);
        assert_eq!(bs.len(), 3, "{bs:?}", bs = bs.iter().map(|b| b.proposal.clone()).collect::<Vec<_>>());
        assert_eq!(bs[0].reason, "el golpe no tiene peso.");
        assert_eq!(bs[1].quote.as_deref(), Some("Tomás cierra la puerta del establo"));
        assert!(bs[2].proposal.contains("rígido"));
        // una sola respuesta de un bloque sigue siendo uno
        assert_eq!(prompt::parse_blocks("Va.\n<<<TEXTO\nORIGINAL:\nabc def ghi jkl mno pqr\nNUEVO:\nxyz\n>>>").len(), 1);
    }

    #[test]
    fn broad_answer_becomes_separate_numbered_cards_and_drops_the_bad_ones() {
        let d = doc();
        let mut st = state("¿cómo mejorar toda la pelea? mejorala");
        let blocks = prompt::parse_blocks(&format!(
            "{}{}{}{}{}",
            block("El muchacho levanta el hacha con las dos manos", "El muchacho alza el hacha con las dos manos y la descarga", "dale peso al golpe"),
            block("levanta el hacha con las dos manos y la deja caer", "levanta el hacha y la deja caer de un tirón", "se pisa con la anterior"),
            block("Tomás cierra la puerta del establo", "Tomás cierra la puerta del establo y empuña un cuchillo", "agrega amenaza"),
            block("este pasaje no existe en el documento jamás", "otro texto cualquiera para reemplazar", "no ancla"),
            block("Adam cruza el patio de la aldea con paso lento", "Adam cruza el patio de la aldea con paso lento, arrastrando los pies y midiendo cada sombra", "muestra cansancio"),
        ));
        assert_eq!(blocks.len(), 5);
        assert!(commit_multi(&mut st, &d, &whole(&d), blocks));
        assert_eq!(st.changes.len(), 2, "quedan 2 de 5");
        assert_eq!(st.card_meta.len(), 2);
        assert_eq!((st.card_meta[0].1.index, st.card_meta[0].1.total), (1, 2));
        assert_eq!((st.card_meta[1].1.index, st.card_meta[1].1.total), (2, 2));
        // en orden del documento
        let ChangeKind::Text { target: t0, .. } = &st.changes[0] else { panic!() };
        let ChangeKind::Text { target: t1, .. } = &st.changes[1] else { panic!() };
        // Tras recortar prefijo/sufijo comun, el ancla puede ser solo el tramo que cambia.
        let around = |t: &Target| prompt::char_slice(&d, t.start.saturating_sub(80), (t.end + 80).min(d.chars().count()));
        assert!(around(t0).contains("Adam"), "primera: {}", around(t0));
        assert!(around(t1).contains("muchacho") || around(t1).contains("hacha"), "segunda: {}", around(t1));
        assert!(t0.end <= t1.start, "sin solapes");
        let n = st.notice.clone().unwrap_or_default();
        assert!(n.contains("Se descartaron 3 de 5"), "{n}");
        assert!(st.diff_open.is_some() && st.pending_edit.is_none());
        // cada tarjeta se aplica sola por apply_proposal: acá nada toca el documento
        assert_eq!(d, doc());
    }

    #[test]
    fn multi_reports_when_every_block_is_dropped_and_short_selection_uses_single_flow() {
        let d = doc();
        let mut st = state("mejorá toda la escena");
        let blocks = prompt::parse_blocks(&format!(
            "{}{}",
            block("no existe uno en el texto del documento", "x x x x x x", "a"),
            block("tampoco existe este otro en el texto", "y y y y y y", "b"),
        ));
        assert!(commit_multi(&mut st, &d, &whole(&d), blocks), "informa el descarte total");
        assert!(st.changes.is_empty());
        // una selección corta no admite varias propuestas
        let mut sel = whole(&d);
        sel.from_selection = true;
        sel.end = 50;
        let b2 = prompt::parse_blocks(&format!(
            "{}{}",
            block("Adam cruza el patio de la aldea", "Adam cruza el patio", "a"),
            block("El muchacho levanta el hacha", "El muchacho alza el hacha", "b")
        ));
        assert!(!commit_multi(&mut st, &d, &sel, b2));
    }

    #[test]
    fn improve_and_how_questions_trigger_multi_on_a_large_scope() {
        let large = 9_154;
        let fight = "como podria hacer que la escena de la pelea del chico con la venda y los jinetes sea mas epica y emocionante para el lector?";
        let follow = "como hacemos esto mas epico y frenetico?";
        assert!(wants_improve(fight));
        assert!(wants_improve(follow));
        assert!(wants_multi(fight, large));
        assert!(wants_multi(follow, large));
        assert!(!wants_multi(follow, 200), "alcance corto: una sola propuesta");
        assert!(!wants_multi("cambiá el nombre de Ana", large));
        assert!(!wants_improve("¿qué se puede mejorar del capítulo?"));
        assert!(with_hint("S".into(), follow, large).contains("3 y 6 bloques"));
        assert!(with_hint("S".into(), follow, large).contains("principio, el medio y el final"));
        assert_eq!(with_hint("S".into(), "cambiá el nombre de Ana", large), "S");
        assert!(needs_spread_retry(follow, large, 1, false));
        assert!(needs_spread_retry(follow, large, 0, false));
        assert!(!needs_spread_retry(follow, large, 1, true), "un solo reintento");
        assert!(!needs_spread_retry(follow, large, 3, false));
        assert!(!needs_spread_retry(follow, 200, 1, false));
    }

    #[test]
    fn tiny_tweak_is_not_substantive_but_a_sentence_rewrite_is() {
        assert!(!is_substantive(
            "La espada sube y corta",
            "Con un rápido movimiento, la espada corta",
        ));
        let paragraph = "El muchacho no espera el tajo. Se adelanta medio paso, gira el hacha y la descarga contra el jinete con toda la fuerza que le queda.";
        let rewritten = "El muchacho no espera el tajo: se lanza medio paso, gira el hacha y la descarga contra el jinete con un golpe que parte el aire.";
        assert!(is_substantive(paragraph, rewritten));
    }

    #[test]
    fn multi_chat_reply_names_each_proposal() {
        let d = doc();
        let mut st = state("cómo hacemos esto más épico y trepidante?");
        let blocks = prompt::parse_blocks(&format!(
            "{}{}",
            block(
                "El muchacho levanta el hacha con las dos manos",
                "El muchacho alza el hacha con las dos manos, toma aire y la descarga con todo el cuerpo",
                "el golpe gana peso",
            ),
            block(
                "Adam cruza el patio de la aldea con paso lento",
                "Adam cruza el patio de la aldea con paso lento, arrastrando los pies y midiendo cada sombra entre las casas",
                "se siente el peligro",
            ),
        ));
        assert!(commit_multi(&mut st, &d, &whole(&d), blocks));
        let msg = st
            .messages
            .iter()
            .rev()
            .find(|m| m.role == Role::Assistant)
            .map(|m| m.text.as_str())
            .unwrap_or("");
        assert!(msg.contains("Propuesta 1:"), "{msg}");
        assert!(msg.contains("Propuesta 2:"), "{msg}");
    }

    fn st_with_proposal(d: &str, comment_user: &str) -> (AiState, String) {
        let mut st = state(comment_user);
        let original = "El muchacho levanta el hacha con las dos manos".to_owned();
        let start = d.find(&original).map(|b| d[..b].chars().count()).unwrap();
        st.changes.push(ChangeKind::Text {
            target: Target {
                tab: None,
                pane: 0,
                start,
                end: start + original.chars().count(),
                original: original.clone(),
                from_selection: false,
            },
            replacement: "El muchacho alza el hacha con las dos manos".to_owned(),
            blocked: None,
        });
        (st, original)
    }

    fn job(d: &str, key: &str, comment: &str, retried: bool) -> ReviseJob {
        let start = d.find(key).map(|b| d[..b].chars().count()).unwrap();
        ReviseJob {
            key: key.to_owned(),
            comment: comment.to_owned(),
            retried,
            source: grounding_source(d, start, start + key.chars().count()),
        }
    }

    fn reply(original: &str, nuevo: &str) -> String {
        format!("Listo.\n<<<TEXTO\nORIGINAL:\n{original}\nNUEVO:\n{nuevo}\n>>>")
    }

    #[test]
    fn revision_with_the_authors_object_is_accepted_replaces_the_card_and_can_be_undone() {
        let d = doc();
        let (mut st, key) = st_with_proposal(&d, "mejorá la pelea");
        let j = job(&d, &key, "en vez de hacha, espada", false);
        let r = reply(&key, "El muchacho alza la espada con las dos manos");
        let Eval::Accept { idx, text, comment } = evaluate(&st, &j, &d, &r) else {
            panic!("debía aceptarse")
        };
        apply_revision(&mut st, idx, &key, text, comment);
        let ChangeKind::Text { replacement, blocked, .. } = &st.changes[0] else { panic!() };
        assert!(replacement.contains("espada") && blocked.is_none());
        assert_eq!(history_len(&st.revise_hist, &key), 1);
        assert_eq!(st.changes.len(), 1, "reemplaza la tarjeta, no agrega otra");
        undo_revision(&mut st, &key);
        let ChangeKind::Text { replacement, .. } = &st.changes[0] else { panic!() };
        assert_eq!(replacement, "El muchacho alza el hacha con las dos manos");
        assert_eq!(history_len(&st.revise_hist, &key), 0);
        assert_eq!(d, doc(), "el documento no se toca");
    }

    #[test]
    fn revision_that_invents_a_weapon_retries_once_then_keeps_the_old_proposal() {
        let d = doc();
        let (st, key) = st_with_proposal(&d, "mejorá la pelea");
        let r = reply(&key, "El muchacho alza el cuchillo con las dos manos");
        match evaluate(&st, &job(&d, &key, "más dramático", false), &d, &r) {
            Eval::Retry { label, ask } => {
                assert!(label.contains("cuchillo") && ask.contains("«cuchillo»") && ask.contains("SOLO del texto"));
            }
            _ => panic!("debía reintentar"),
        }
        assert!(matches!(
            evaluate(&st, &job(&d, &key, "más dramático", true), &d, &r),
            Eval::Drop(m) if m.contains("cuchillo") && m.contains("quedó como estaba")
        ));
    }

    #[test]
    fn revision_that_deletes_too_much_keeps_the_deletion_guard() {
        let long: String = (0..30)
            .map(|i| format!("Frase {i}: el muchacho avanza entre los jinetes sin soltar el hacha ni mirar atrás."))
            .collect::<Vec<_>>()
            .join(" ");
        let d = format!("Inicio de la escena en la aldea.\n\n{long}\n\nFin de la escena en la aldea.");
        let mut st = state("mejorá la pelea");
        let start = d.find(&long).map(|b| d[..b].chars().count()).unwrap();
        st.changes.push(ChangeKind::Text {
            target: Target {
                tab: None,
                pane: 0,
                start,
                end: start + long.chars().count(),
                original: long.clone(),
                from_selection: false,
            },
            replacement: format!("{long} Y sigue."),
            blocked: None,
        });
        let r = reply(&long, "El muchacho avanza.");
        assert!(matches!(evaluate(&st, &job(&d, &long, "más corto", false), &d, &r), Eval::Retry { .. }));
        assert!(matches!(evaluate(&st, &job(&d, &long, "más corto", true), &d, &r), Eval::Drop(_)));
        // si el autor pidió recortar, pasa (después Aplicar pedirá la confirmación)
        assert!(matches!(
            evaluate(&st, &job(&d, &long, "recortá toda la escena, achicala", true), &d, &r),
            Eval::Accept { .. }
        ));
    }

    #[test]
    fn chat_proposal_with_an_invented_object_is_retried_then_discarded_unless_requested() {
        let d = doc();
        let quote = "El muchacho levanta el hacha con las dos manos";
        let nuevo = "El muchacho levanta el cuchillo con las dos manos".to_owned();
        let mut st = state("mejorá la pelea del chico");
        let r1 = commit_text_proposal(&mut st, &d, whole(&d), Some(quote), nuevo.clone(), String::new(), false);
        assert_eq!(r1, Retry::Grounded);
        assert!(st.ground_words.contains("cuchillo"));
        assert!(st.changes.is_empty());
        let r2 = commit_text_proposal(&mut st, &d, whole(&d), Some(quote), nuevo.clone(), String::new(), true);
        assert_eq!(r2, Retry::No);
        assert!(st.changes.is_empty() && st.pending_edit.is_none());
        // si el autor lo pide, entra
        let mut st2 = state("en vez de hacha, cuchillo");
        let r3 = commit_text_proposal(&mut st2, &d, whole(&d), Some(quote), nuevo, String::new(), false);
        assert_eq!(r3, Retry::No);
        assert_eq!(st2.changes.len(), 1);
    }

    #[test]
    fn stale_card_state_is_pruned() {
        let d = doc();
        let (mut st, key) = st_with_proposal(&d, "x");
        st.card_meta.push((key.clone(), CardMeta { index: 1, total: 2, reason: String::new() }));
        *input_for(&mut st.revise_inputs, &key) = "algo".into();
        st.card_meta.push(("otra".into(), CardMeta { index: 2, total: 2, reason: String::new() }));
        prune(&mut st);
        assert_eq!(st.card_meta.len(), 1);
        st.changes.clear();
        prune(&mut st);
        assert!(st.card_meta.is_empty() && st.revise_inputs.is_empty());
    }
    #[test]
    fn followup_reuses_the_previous_selection_text_not_just_the_summary() {
        let d: String = (0..40)
            .map(|i| format!("Parrafo {i}: el muchacho del vendaje aprieta el mango del hacha mientras el jinete {i} carga entre el humo."))
            .collect::<Vec<_>>()
            .join("\n\n");
        let len = d.chars().count();
        let mem = Target { tab: None, pane: 0, start: 500, end: 3_500, original: prompt::char_slice(&d, 500, 3_500), from_selection: true };
        let ask = "esta bien pero no mejoramos la escena de la pelea solo unos pocos cambios hiciste";
        assert!(is_followup(ask));
        assert!(is_followup("dame más cambios"));
        assert!(!is_followup("¿quién es Adam?"));
        assert!(wants_multi(ask, 3_000), "sigue en modo varias propuestas");
        assert!(wants_multi("más cambios por favor", 3_000));
        // sin selección actual: se retoma la anterior
        assert_eq!(scope_for_followup(Some(&mem), &d, (7, 7), ask), Some((500, 3_500)));
        // con selección nueva, o si no es un seguimiento, o sin memoria: no se toca
        assert_eq!(scope_for_followup(Some(&mem), &d, (10, 90), ask), None);
        assert_eq!(scope_for_followup(Some(&mem), &d, (7, 7), "¿quién es Adam?"), None);
        assert_eq!(scope_for_followup(None, &d, (7, 7), ask), None);
        // el texto se corrió (se escribió antes): se encuentra igual
        let shifted = format!("Una línea nueva al principio.\n\n{d}");
        let off = "Una línea nueva al principio.\n\n".chars().count();
        assert_eq!(scope_for_followup(Some(&mem), &shifted, (0, 0), ask), Some((500 + off, 3_500 + off)));
        // se aplicó una propuesta adentro: se ubica por el principio y el final
        let edited = d.replacen("Parrafo 10:", "Parrafo diez, reescrito con mas detalle y mas ritmo:", 1);
        let (a, b) = scope_for_followup(Some(&mem), &edited, (0, 0), ask).expect("ubicada");
        assert_eq!(a, 500);
        assert!(b > 3_500 && b < len + 100);
        // si el texto ya no está, no se inventa un rango
        assert_eq!(scope_for_followup(Some(&mem), "otro capítulo", (0, 0), ask), None);
    }

}