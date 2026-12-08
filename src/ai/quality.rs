//! Calidad del resumen (ronda x): hechos elegidos por cuánto cambian la situación, nombres
//! unificados, citas literales, frases sin interpretación y un corto armado desde el profundo.
//! Lógica pura: no toca el documento ni llama a Ollama.

use super::prompt::{char_slice, fold_key, locate_quote, parse_event_line, truncate_chars, STYLE_SHORT};
use std::collections::HashSet;

/// Raíces (prefijo de palabra) de hechos que CAMBIAN la situación: revelación, decisión, traición,
/// amenaza, trato, muerte, llegada, plan, resultado de la batalla.
const TURN_STEMS: &[&str] = &[
    "revel", "descubr", "decid", "decisi", "acept", "propon", "trato", "traicion", "denunci", "delat",
    "nombra", "amenaz", "muer", "mata", "captur", "llegan", "llega", "aparec", "ejercit", "armada",
    "atac", "batall", "venc", "derrot", "hereji", "magia", "prohib", "ofrec", "promet", "jura",
    "silenci", "huy", "escap", "senal", "ordena", "culp", "confies", "desmay", "desaparec", "herid",
    "incendi", "quema", "evacu", "condena", "arrest", "espadachin", "rescat", "secreto", "verdad",
    "prision", "mienti", "sacrific", "abandon", "arrodill",
];
/// Palabras exactas (para no confundir «plan» con «planta»).
const TURN_EXACT: &[&str] = &["plan", "planes", "planea"];
/// Gestos y acciones físicas de relleno.
const FILLER: &[&str] = &[
    "sonrie", "sonrisa", "se sienta", "se levanta", "mira ", "asiente", "se apoya", "camina", "respira",
    "suspira", "come ", "bebe", "parpadea", "se encoge", "cruza los brazos", "se limpia", "recoge",
    "coge ", "carga el", "apila", "acarrea", "se rasca",
];

/// Cuánto cambia la situación un hecho: +2 por cada raíz de giro, −1 por cada gesto de relleno.
pub fn change_score(text: &str) -> i32 {
    let f = fold_key(text);
    let words: Vec<&str> = f.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    let turns = TURN_STEMS
        .iter()
        .filter(|s| words.iter().any(|w| w.starts_with(**s)))
        .count()
        + TURN_EXACT.iter().filter(|s| words.iter().any(|w| w == *s)).count();
    let filler = FILLER.iter().filter(|s| f.contains(**s)).count();
    turns.min(4) as i32 * 2 - filler.min(2) as i32
}

/// Índices (0-based) de los eventos, del que más cambia la situación al que menos:
/// primero la importancia que dio el modelo, luego el puntaje de giro, luego el orden del texto.
pub fn ranked(ev: &[(u8, String)]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..ev.len()).collect();
    idx.sort_by_key(|&i| (std::cmp::Reverse(ev[i].0 as i32 * 10 + change_score(&ev[i].1)), i));
    idx
}

/// Último evento importante de la escena (importancia ≥ 2) o, si no hay, el último.
pub fn last_important(ev: &[(u8, String)]) -> usize {
    ev.iter().rposition(|e| e.0 >= 2).unwrap_or(ev.len().saturating_sub(1))
}

/// Hechos clave (índices 1-based, en orden del texto): el último evento importante de la escena
/// (así el final nunca falta) y los que más cambian la situación.
pub fn pick_key(ev: &[(u8, String)], n: usize) -> Vec<usize> {
    if ev.is_empty() || n == 0 {
        return Vec::new();
    }
    if ev.len() <= n {
        return (1..=ev.len()).collect();
    }
    let last = last_important(ev);
    let mut pick = vec![last];
    for i in ranked(ev) {
        if pick.len() >= n {
            break;
        }
        if i != last {
            pick.push(i);
        }
    }
    let mut out: Vec<usize> = pick.into_iter().map(|i| i + 1).collect();
    out.sort_unstable();
    out
}

// ───────────────────────── sin interpretación ─────────────────────────

const INTERPRETIVE: &[&str] = &[
    "sin saber", "sin darse cuenta", "sin imaginar", "sin sospechar", "sin que supiera", "ignorando que",
    "revelara", "revelaria", "como si", "parece que", "parecia que", "quiza", "tal vez", "seguramente",
    "probablemente", "da a entender", "dando a entender", "lo que demuestra", "lo que revela",
    "esto revela", "esto demuestra", "simboliza", "como un recordatorio", "evidentemente",
];

/// Quita las oraciones interpretativas o especulativas («sin saber…», «revelará…», «como si…»).
pub fn scrub_interpretation(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, out: &mut String| {
        let f = fold_key(cur);
        if !INTERPRETIVE.iter().any(|m| f.contains(m)) {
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
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ───────────────────────── nombres ─────────────────────────

const COMMON_CAPS: &[&str] = &[
    "era", "esa", "ese", "eso", "una", "uno", "los", "las", "con", "por", "sin", "sus", "mas", "muy", "pero",
    "como", "cuando", "donde", "pese", "ante", "tras", "hoy", "ayer", "alli", "aqui", "ahora", "luego",
    "antes", "cada", "todo", "toda", "otro", "otra", "dos", "tres",
];

fn canon_word(w: &str, longs: &[String], known: &HashSet<String>) -> String {
    let n = w.chars().count();
    if n < 3 || !w.chars().next().is_some_and(|c| c.is_uppercase()) {
        return w.to_owned();
    }
    let fw = fold_key(w);
    if known.contains(&fw) || COMMON_CAPS.contains(&fw.as_str()) {
        return w.to_owned();
    }
    for l in longs {
        let ln = l.chars().count();
        if ln > n && ln - n <= 3 && fold_key(l).starts_with(&fw) {
            return l.clone();
        }
    }
    w.to_owned()
}

/// Unifica los nombres: «Tom» pasa a «Tomás» cuando el texto usa la forma larga y la corta
/// no figura como nombre aparte. `names` es la lista «A, B, C» de los nombres del texto.
pub fn canonical_names(text: &str, names: &str) -> String {
    let longs: Vec<String> = names
        .split(',')
        .map(|s| s.trim().to_owned())
        .filter(|s| s.chars().count() >= 4)
        .collect();
    if longs.is_empty() {
        return text.to_owned();
    }
    let known: HashSet<String> = names.split(',').map(|s| fold_key(s.trim())).collect();
    let mut out = String::with_capacity(text.len() + 8);
    let mut word = String::new();
    for c in text.chars() {
        if c.is_alphabetic() {
            word.push(c);
        } else {
            if !word.is_empty() {
                out.push_str(&canon_word(&word, &longs, &known));
                word.clear();
            }
            out.push(c);
        }
    }
    if !word.is_empty() {
        out.push_str(&canon_word(&word, &longs, &known));
    }
    out
}

/// Igual, sobre cada evento de un apunte, sin tocar la cita literal («…»).
pub fn canonical_in_events(extract: &str, names: &str) -> String {
    extract
        .lines()
        .map(|l| match l.find(" «") {
            Some(i) => format!("{}{}", canonical_names(&l[..i], names), &l[i..]),
            None => canonical_names(l, names),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

// ───────────────────────── citas literales ─────────────────────────

fn word_key(w: &str) -> String {
    fold_key(w).chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Palabras (inicio y fin en bytes, clave normalizada) de un texto.
fn word_spans(s: &str) -> Vec<(usize, usize, String)> {
    let mut v = Vec::new();
    let mut start: Option<usize> = None;
    for (i, c) in s.char_indices() {
        if c.is_alphanumeric() {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(a) = start.take() {
            v.push((a, i, word_key(&s[a..i])));
        }
    }
    if let Some(a) = start {
        v.push((a, s.len(), word_key(&s[a..])));
    }
    v
}

/// El tramo del texto cuyas letras y cifras coinciden con las de `q` (sin importar la puntuación ni
/// los espacios de `q`: «letr,ero» → «letrero»), tal como está escrito en el texto. Los espacios y
/// saltos de línea del tramo quedan en uno solo.
pub fn exact_span(chunk: &str, q: &str) -> Option<String> {
    let qj = word_key(q);
    if qj.is_empty() {
        return None;
    }
    let hay = word_spans(chunk);
    for i in 0..hay.len() {
        let mut acc = String::new();
        for j in i..hay.len() {
            acc.push_str(&hay[j].2);
            if acc.len() >= qj.len() {
                if acc == qj {
                    let span = &chunk[hay[i].0..hay[j].1];
                    return Some(span.split_whitespace().collect::<Vec<_>>().join(" "));
                }
                break;
            }
            if !qj.starts_with(&acc) {
                break;
            }
        }
    }
    None
}

/// Un trozo con una coma, punto o dos puntos pegado entre letras («letr,ero») que no está así en el texto.
fn has_mangled_punct(frag: &str, chunk: &str) -> bool {
    let c: Vec<char> = frag.chars().collect();
    c.windows(3).any(|w| {
        w[0].is_alphabetic()
            && matches!(w[1], ',' | ';' | ':' | '.' | '!' | '?')
            && w[2].is_alphabetic()
            && !chunk.contains(&w.iter().collect::<String>())
    })
}

/// La cita queda tal cual está en el texto: si aparece literal se deja; si solo coincide por
/// palabras se reemplaza por el tramo exacto del texto; si trae puntuación rota se descarta.
pub fn verbatim_quote(chunk: &str, q: &str) -> Option<String> {
    let q = q.trim();
    if q.is_empty() {
        return None;
    }
    if chunk.contains(q) {
        return Some(q.to_owned());
    }
    let frags: Vec<&str> = q
        .split('…')
        .flat_map(|p| p.split("..."))
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    let mut rebuilt: Vec<String> = Vec::new();
    for f in &frags {
        if chunk.contains(*f) {
            rebuilt.push((*f).to_owned());
        } else if let Some(s) = exact_span(chunk, f) {
            rebuilt.push(s);
        } else {
            // Cita partida por saltos del texto («404 / Not Found»): vale si no tiene puntuación rota.
            return if has_mangled_punct(q, chunk) { None } else { Some(q.to_owned()) };
        }
    }
    if rebuilt.is_empty() {
        None
    } else {
        Some(rebuilt.join(" … "))
    }
}

fn quoted_spans(s: &str) -> Vec<(usize, usize)> {
    let mut v = Vec::new();
    let mut open: Option<usize> = None;
    for (i, c) in s.char_indices() {
        if c == '"' {
            match open.take() {
                Some(a) => v.push((a, i)),
                None => open = Some(i),
            }
        }
    }
    v
}

fn flat(s: &str) -> String {
    s.chars()
        .filter(|c| !matches!(c, '"' | '«' | '»' | '\u{201c}' | '\u{201d}'))
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase()
}

/// Límites (bytes) de la oración que contiene la cita entre comillas `a..=b`.
fn sentence_bounds(s: &str, a: usize, b: usize) -> (usize, usize) {
    let s0 = s[..a].rfind(['.', '!', '?']).map(|i| i + 1).unwrap_or(0);
    let s1 = s[b + 1..]
        .find(['.', '!', '?'])
        .map(|i| b + 1 + i + 1)
        .unwrap_or(s.len());
    (s0, s1)
}

/// Cada cita entre comillas de la sección (de 3 palabras o más) debe estar literal en la escena:
/// si solo coincide por palabras se corrige a lo escrito; si no está, se quita esa oración.
pub fn verify_quotes(section: &str, scene: &str) -> String {
    let flat_scene = flat(scene);
    let mut result = section.to_owned();
    for (a, b) in quoted_spans(section).into_iter().rev() {
        let inner = &section[a + 1..b];
        if inner.split_whitespace().count() < 3 && inner.chars().count() < 12 {
            continue;
        }
        if flat_scene.contains(&flat(inner)) {
            continue;
        }
        if let Some(sp) = exact_span(scene, inner) {
            result.replace_range(a + 1..b, &sp);
            continue;
        }
        let (s0, s1) = sentence_bounds(&result, a, b);
        result.replace_range(s0..s1, "");
    }
    result.split_whitespace().collect::<Vec<_>>().join(" ")
}

// ───────────────────────── soporte de la cita (panel, letrero…) ─────────────────────────

const CARRIERS: &[&str] = &["panel", "letrero", "cartel", "rotulo", "mensaje"];

fn nearest_carrier(before: &str) -> Option<&'static str> {
    let f = fold_key(before);
    let words: Vec<&str> = f.split(|c: char| !c.is_alphanumeric()).collect();
    words
        .iter()
        .rev()
        .find_map(|w| CARRIERS.iter().find(|c| **c == *w).copied())
}

fn swap_carriers(sent: &str, src: &str) -> String {
    let mut out = String::with_capacity(sent.len());
    let mut word = String::new();
    let flush = |word: &mut String, out: &mut String| {
        if word.is_empty() {
            return;
        }
        let f = fold_key(word);
        if f != src && CARRIERS.contains(&f.as_str()) {
            let cap = word.chars().next().is_some_and(|c| c.is_uppercase());
            if cap {
                let mut cs = src.chars();
                if let Some(h) = cs.next() {
                    out.extend(h.to_uppercase());
                    out.push_str(cs.as_str());
                }
            } else {
                out.push_str(src);
            }
        } else {
            out.push_str(word);
        }
        word.clear();
    };
    for c in sent.chars() {
        if c.is_alphabetic() {
            word.push(c);
        } else {
            flush(&mut word, &mut out);
            out.push(c);
        }
    }
    flush(&mut word, &mut out);
    out
}

/// Una cita escrita (p. ej. «404 Not Found») queda atada a su soporte del texto: si el texto dice
/// «panel» y la sección dice «letrero», se corrige a «panel».
pub fn fix_carriers(section: &str, scene: &str) -> String {
    let mut out = section.to_owned();
    for (a, b) in quoted_spans(section) {
        let inner = &section[a + 1..b];
        let Some((qs, _)) = locate_quote(scene, inner) else {
            continue;
        };
        let before = char_slice(scene, qs.saturating_sub(300), qs);
        let Some(src) = nearest_carrier(&before) else {
            continue;
        };
        let (s0, s1) = sentence_bounds(section, a, b);
        let sent = &section[s0..s1];
        let fixed = swap_carriers(sent, src);
        if fixed != sent {
            out = out.replacen(sent, &fixed, 1);
        }
    }
    out
}

/// Limpieza completa de un texto de resumen (sección o corto) contra el texto fuente.
pub fn polish(text: &str, source: &str, names: &str) -> String {
    let t = scrub_interpretation(text);
    let t = verify_quotes(&t, source);
    let t = fix_carriers(&t, source);
    canonical_names(&t, names)
}

// ───────────────────────── final de cada fragmento ─────────────────────────

/// Si queda texto sin cubrir después de la última cita, no se leyó hasta el final.
const TAIL_MIN: usize = 450;

/// Cola del fragmento que los eventos no cubren: (offset de carácter, texto). `None` si el último
/// evento ya llega casi al final.
pub fn uncovered_tail(chunk: &str, kept: &str) -> Option<(usize, String)> {
    let total = chunk.chars().count();
    let mut last_end: Option<usize> = None;
    for (_, _, q) in kept.lines().filter_map(parse_event_line) {
        let Some(q) = q else { continue };
        if let Some((_, e)) = locate_quote(chunk, &q) {
            last_end = Some(last_end.map_or(e, |x| x.max(e)));
        }
    }
    let end = last_end?;
    if total.saturating_sub(end) < TAIL_MIN {
        return None;
    }
    let rest: Vec<char> = char_slice(chunk, end, total).chars().collect();
    let skip = rest
        .iter()
        .take(300)
        .position(|c| matches!(c, '.' | '!' | '?' | '…' | '\n'))
        .map_or(0, |k| k + 1);
    let start = end + skip;
    let tail = char_slice(chunk, start, total);
    if tail.trim().chars().count() < 200 {
        return None;
    }
    Some((start, tail))
}

/// Suma a los eventos ya validados los de la cola cuya cita aún no estaba (hasta 5).
pub fn merge_tail(kept: &str, extra: &[String]) -> String {
    let have: HashSet<String> = kept
        .lines()
        .filter_map(parse_event_line)
        .filter_map(|(_, _, q)| q)
        .map(|q| word_key(&q))
        .collect();
    let mut out = kept.to_owned();
    let mut added = 0;
    for l in extra {
        let q = parse_event_line(l).and_then(|e| e.2).map(|q| word_key(&q));
        if q.as_ref().is_some_and(|k| have.contains(k)) {
            continue;
        }
        if added >= 5 {
            break;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(l);
        added += 1;
    }
    out
}

// ───────────────────────── corto desde el profundo ─────────────────────────

/// Frases de un texto (corta en . ! ? seguidos de espacio o fin).
pub fn sentences(s: &str) -> Vec<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut cur = String::new();
    for (i, &c) in chars.iter().enumerate() {
        cur.push(c);
        if matches!(c, '.' | '!' | '?') && chars.get(i + 1).map_or(true, |n| n.is_whitespace()) {
            let t = cur.trim().to_owned();
            if !t.is_empty() {
                out.push(t);
            }
            cur.clear();
        }
    }
    let t = cur.trim().to_owned();
    if !t.is_empty() {
        out.push(t);
    }
    out
}

/// Cuerpo de una sección profunda: sin el número ni el título («3. El trato.»).
pub fn section_body(sec: &str) -> String {
    let t = sec.trim();
    let d = t.chars().take_while(|c| c.is_ascii_digit()).count();
    let t = if d > 0 && t[d..].starts_with('.') { t[d + 1..].trim() } else { t };
    match t.find('.') {
        Some(i) if t[..i].chars().count() <= 40 => t[i + 1..].trim().to_owned(),
        _ => t.to_owned(),
    }
}

/// Acorta una sección conservando sus primeras frases y siempre la última (el desenlace).
fn squeeze(sec: &str, budget: usize) -> String {
    if sec.chars().count() <= budget {
        return sec.to_owned();
    }
    let ss = sentences(sec);
    if ss.len() <= 2 {
        return truncate_chars(sec, budget);
    }
    let last = ss[ss.len() - 1].clone();
    let room = budget.saturating_sub(last.chars().count() + 1);
    let mut out = String::new();
    for s in &ss[..ss.len() - 1] {
        if out.chars().count() + s.chars().count() + 1 > room {
            break;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(s);
    }
    if out.is_empty() {
        return truncate_chars(sec, budget);
    }
    format!("{out} {last}")
}

/// Prompt del resumen CORTO armado desde el PROFUNDO ya terminado: 8 a 10 oraciones que unen
/// causa y consecuencia y cubren todas las escenas, incluido el final.
pub fn short_from_deep_prompt(sections: &[String], shorter: bool) -> String {
    let total = if shorter { 3_500 } else { 7_000 };
    let budget = (total / sections.len().max(1)).max(240);
    let body = sections
        .iter()
        .map(|s| squeeze(s.trim(), budget))
        .collect::<Vec<_>>()
        .join("\n");
    format!(
        "Sos un editor de resúmenes de novela. Te paso el RESUMEN PROFUNDO de un capítulo, escena por escena. Escribí el resumen CORTO: UN solo párrafo de 8 a 10 oraciones, en prosa y en orden cronológico.\n\
Reglas:\n\
- Conectá causa y consecuencia («porque», «por eso», «así que», «para que»): que se entienda por qué pasa cada cosa y qué está en juego (por qué pelean, qué arriesgan).\n\
- Cubrí TODAS las escenas, de la primera a la última, y terminá con cómo acaba el capítulo (el desenlace de la última escena).\n\
- Priorizá los giros: revelaciones, decisiones, traiciones, amenazas, tratos, muertes, llegadas, planes y el resultado de la batalla. Nada de gestos de relleno.\n\
- Usá SOLO hechos del profundo. No interpretes ni especules (nada de «sin saber», «como si», «parece que», «revelará»). No inventes objetos, nombres ni números. Usá siempre la forma más larga de cada nombre propio.\n\
- Si aparece un texto escrito (panel, letrero), nombralo con la misma palabra que usa el profundo.\n\
- Sin título, sin numeración y sin comentarios. Solo el párrafo, en español.\n\
Ejemplo de estilo (una sola escena de otro capítulo; el tuyo debe cubrir todas las escenas):\n{STYLE_SHORT}\n\n\
--- RESUMEN PROFUNDO ---\n{body}\n--- FIN ---"
    )
}

/// Corto de emergencia desde el profundo: la primera frase de cada escena y la última del final.
pub fn fallback_short_from_deep(sections: &[String]) -> String {
    let mut parts: Vec<String> = Vec::new();
    for sec in sections {
        if let Some(f) = sentences(&section_body(sec)).into_iter().next() {
            parts.push(f);
        }
    }
    if let Some(l) = sections.last().and_then(|s| sentences(&section_body(s)).pop()) {
        if !parts.contains(&l) {
            parts.push(l);
        }
    }
    truncate_chars(&parts.join(" "), 1_400)
}

fn content_words(s: &str) -> HashSet<String> {
    fold_key(s)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 6)
        .map(str::to_owned)
        .collect()
}

/// El corto tiene que llegar al final: si casi no comparte palabras con la última escena, se le
/// agrega la última frase de esa escena.
pub fn ensure_ending(short: &str, sections: &[String]) -> String {
    let Some(last) = sections.last() else {
        return short.to_owned();
    };
    let body = section_body(last);
    let words = content_words(&body);
    let have = content_words(short);
    if words.iter().filter(|w| have.contains(*w)).count() >= 3 {
        return short.to_owned();
    }
    match sentences(&body).pop() {
        Some(l) if !short.contains(&l) => format!("{} {l}", short.trim_end()),
        _ => short.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(v: &[(u8, &str)]) -> Vec<(u8, String)> {
        v.iter().map(|(i, t)| (*i, (*t).to_owned())).collect()
    }

    #[test]
    fn turns_beat_physical_filler_and_the_ending_is_always_kept() {
        let e = ev(&[
            (2, "Adam coge un hacha y la levanta"),
            (2, "Nico denuncia a Marta ante el panadero y los caballeros se la llevan"),
            (2, "Adam se sienta sobre un montón de paja"),
            (2, "El muchacho acepta ser el espadachín de Adam"),
            (2, "Adam mira el camino y camina hasta el establo"),
            (2, "Adam sonríe y recoge un haz de paja"),
        ]);
        assert!(change_score(&e[1].1) > change_score(&e[0].1));
        let k = pick_key(&e, 3);
        assert!(k.contains(&2), "la denuncia entra: {k:?}");
        assert!(k.contains(&4), "el trato entra: {k:?}");
        assert!(k.contains(&6), "el último evento importante entra: {k:?}");
        assert_eq!(k.len(), 3);
        assert!(!k.contains(&3) && !k.contains(&1), "el relleno no entra: {k:?}");
    }

    #[test]
    fn importance_still_dominates_and_short_lists_keep_everything() {
        let e = ev(&[(1, "Adam camina"), (3, "Adam descubre el panel"), (2, "Ana habla"), (1, "Ana come")]);
        assert_eq!(pick_key(&e, 3), vec![2, 3, 4]);
        assert_eq!(pick_key(&ev(&[(2, "a b c d")]), 3), vec![1]);
        assert!(pick_key(&[], 3).is_empty());
    }

    #[test]
    fn interpretive_sentences_are_dropped() {
        let t = "3. El trato. Adam pregunta cuánto dinero tiene el muchacho, sin saber que su pregunta revelará su desconocimiento. El muchacho responde que no tiene nada. Todo ocurre como si fuera un sueño.";
        let s = scrub_interpretation(t);
        assert!(!s.contains("sin saber") && !s.contains("como si"), "{s}");
        assert!(s.starts_with("3. El trato.") && s.contains("responde que no tiene nada"));
    }

    #[test]
    fn short_names_become_the_longest_form_seen() {
        let names = "Adam, Tomás, Marta";
        let s = canonical_names("Tom les ofrece el establo y Tom da dos hogazas. Era tarde.", names);
        assert_eq!(s, "Tomás les ofrece el establo y Tomás da dos hogazas. Era tarde.");
        // una forma corta que es otro nombre (figura en la lista) no se toca
        assert_eq!(canonical_names("Ana saluda a Anabel", "Ana, Anabel"), "Ana saluda a Anabel");
    }

    #[test]
    fn mangled_quotes_are_replaced_by_the_literal_text_or_dropped() {
        let chunk = "Adam ve un letrero viejo que dice «Panadería» sobre la puerta.";
        assert_eq!(verbatim_quote(chunk, "letr,ero viejo").as_deref(), Some("letrero viejo"));
        assert_eq!(verbatim_quote(chunk, "letrero viejo").as_deref(), Some("letrero viejo"));
        assert_eq!(verbatim_quote(chunk, "Panadería").as_deref(), Some("Panadería"));
        // «404 / Not Found» partido en líneas sigue valiendo, pero con puntuación rota no
        let split = "Solo hay un 404\nDebajo, casi borrado:\nNot Found y nada más.";
        assert!(verbatim_quote(split, "404 Not Found").is_some());
        assert!(verbatim_quote(split, "404 Not, Fo.und").is_none());
    }

    #[test]
    fn section_quotes_must_be_literal() {
        let scene = "Se acerca. —Otra vez —admite él, y por primera vez se le escapa una sonrisa—. Ana asiente.";
        let ok = "1. Tienda. Adam dice \"Otra vez —admite él, y por primera vez se le escapa una sonrisa\". Ana asiente.";
        assert_eq!(verify_quotes(ok, scene), ok);
        let bad = "1. Tienda. Adam grita \"nunca volveré a esta tienda maldita\" y se va. Ana asiente.";
        let v = verify_quotes(bad, scene);
        assert!(!v.contains("maldita") && v.contains("Ana asiente"), "{v}");
    }

    #[test]
    fn a_written_quote_stays_tied_to_its_carrier() {
        let scene = "Sobre la cabeza del chico flota un panel negro. En el panel, solo legible: 404 Not Found. Nada más.";
        let sec = "1. Ruinas. Adam ve un letrero que dice \"404 Not Found\" sobre el chico. Se desmaya.";
        let f = fix_carriers(sec, scene);
        assert!(f.contains("un panel que dice \"404 Not Found\"") && !f.contains("letrero"), "{f}");
        // sin soporte en el texto no toca nada
        let other = "Un cartel que dice 404 Not Found";
        assert_eq!(fix_carriers("1. X. Hay un letrero que dice \"404 Not Found\".", other), "1. X. Hay un cartel que dice \"404 Not Found\".");
    }

    #[test]
    fn the_uncovered_end_of_a_chunk_is_detected() {
        let body: String = (0..30).map(|i| format!("Frase número {i} de la escena, con bastante texto de relleno para medir. ")).collect();
        let chunk = format!("{body}Al final el oficial cae muerto y los soldados huyen sin volver la vista atrás.");
        let kept = "- [2] Pasa algo temprano «Frase número 2 de la escena»";
        let (off, tail) = uncovered_tail(&chunk, kept).expect("hay cola");
        assert!(tail.contains("el oficial cae muerto"));
        assert!(off > 0);
        // si la última cita llega al final no hay cola
        let kept2 = "- [3] El oficial cae «el oficial cae muerto y los soldados huyen»";
        assert!(uncovered_tail(&chunk, kept2).is_none());
        let merged = merge_tail(kept, &["- [3] El oficial muere «el oficial cae muerto»".into(), "- [2] repetido «Frase número 2 de la escena»".into()]);
        assert!(merged.contains("oficial muere") && !merged.contains("repetido"));
    }

    #[test]
    fn short_prompt_is_built_from_the_deep_and_keeps_the_ending() {
        let mut secs: Vec<String> = (1..=8).map(|n| format!("{n}. Escena {n}. Adam hace algo importante por una razón número {n}. Luego pasa otra cosa distinta y larga. {}", "Relleno largo del texto. ".repeat(40))).collect();
        secs.push("9. La batalla. Tomás levanta la mano. El oficial cae muerto y el muchacho alza la mano hacia Adam.".to_owned());
        let p = short_from_deep_prompt(&secs, false);
        assert!(p.contains("8 a 10 oraciones") && p.contains("causa y consecuencia") && p.contains("TODAS las escenas"));
        assert!(p.contains("El oficial cae muerto y el muchacho alza la mano hacia Adam."));
        assert!(p.contains("No interpretes"));
        let short = "Adam llega a la aldea. Tomás les ofrece el establo.";
        let e = ensure_ending(short, &secs);
        assert!(e.ends_with("alza la mano hacia Adam."), "{e}");
        let covered = "El oficial cae muerto, Tomás levanta la mano y el muchacho alza la mano hacia Adam.";
        assert_eq!(ensure_ending(covered, &secs), covered);
        assert!(fallback_short_from_deep(&secs).contains("hacia Adam"));
    }
}