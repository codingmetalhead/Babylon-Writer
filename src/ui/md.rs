//! Markdown en vivo (estilo Obsidian): detección de bloques y marcas en línea.
//! Solo decide estilos; el texto se guarda tal cual en el documento.

use std::ops::Range;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Block {
    Plain,
    Heading(u8),
    Rule,
    Quote(u8),
    Bullet { indent: u8 },
    Ordered { indent: u8 },
    Table,
    TableSep,
}

/// Bloque de una línea, bytes del prefijo de sintaxis y espacios iniciales.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Prefix {
    pub block: Block,
    pub marker: usize,
    pub lead: usize,
}

fn is_rule(t: &str) -> bool {
    let Some(c) = t.chars().next() else {
        return false;
    };
    matches!(c, '-' | '*' | '_') && t.len() >= 3 && t.chars().all(|x| x == c)
}

fn is_table_sep(t: &str) -> bool {
    let inner = t.trim_matches('|');
    !inner.is_empty()
        && inner.split('|').all(|c| {
            let c = c.trim();
            !c.is_empty() && c.contains('-') && c.chars().all(|x| x == '-' || x == ':')
        })
}

pub fn prefix(line: &str) -> Prefix {
    let plain = Prefix { block: Block::Plain, marker: 0, lead: 0 };
    if let Some(l) = crate::document::heading_level(line) {
        return Prefix { block: Block::Heading(l), marker: l as usize + 1, lead: 0 };
    }
    let t = line.trim();
    if is_rule(t) {
        return Prefix { block: Block::Rule, marker: line.len(), lead: 0 };
    }
    if t.starts_with('|') {
        let block = if is_table_sep(t) { Block::TableSep } else { Block::Table };
        return Prefix { block, marker: 0, lead: 0 };
    }
    let b = line.as_bytes();
    if b.first() == Some(&b'>') {
        let (mut depth, mut i) = (0u8, 0usize);
        while i < b.len() {
            if b[i] == b'>' {
                depth = depth.saturating_add(1);
                i += 1;
                if b.get(i) == Some(&b' ') {
                    i += 1;
                }
            } else {
                break;
            }
        }
        return Prefix { block: Block::Quote(depth.min(6)), marker: i, lead: 0 };
    }
    let sp = b.iter().take_while(|&&c| c == b' ' || c == b'\t').count();
    let rb = &b[sp..];
    let indent = (sp / 2).min(8) as u8;
    if rb.len() >= 2 && matches!(rb[0], b'-' | b'*' | b'+') && rb[1] == b' ' {
        return Prefix { block: Block::Bullet { indent }, marker: sp + 2, lead: sp };
    }
    let digits = rb.iter().take_while(|c| c.is_ascii_digit()).count();
    if (1..=3).contains(&digits)
        && rb.len() > digits + 1
        && matches!(rb[digits], b'.' | b')')
        && rb[digits + 1] == b' '
    {
        return Prefix { block: Block::Ordered { indent }, marker: sp + digits + 2, lead: sp };
    }
    plain
}

/// Posiciones (bytes) de los `|` de una fila de tabla.
pub fn pipes(s: &str) -> Vec<usize> {
    let b = s.as_bytes();
    (0..b.len())
        .filter(|&i| b[i] == b'|' && (i == 0 || b[i - 1] != b'\\'))
        .collect()
}

/// Celdas (rangos recortados) entre `|`; la celda `i` va entre el pipe `i` y el `i+1`.
pub fn table_cells(s: &str) -> Vec<Range<usize>> {
    let ps = pipes(s);
    let mut out = Vec::new();
    for (k, &p) in ps.iter().enumerate() {
        let a = p + 1;
        let b = ps.get(k + 1).copied().unwrap_or(s.len());
        let seg = &s[a..b];
        if ps.get(k + 1).is_none() && seg.trim().is_empty() {
            break;
        }
        let ts = seg.len() - seg.trim_start().len();
        let te = seg.trim_end().len().max(ts);
        out.push(a + ts..a + te);
    }
    out
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Style {
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Piece {
    pub range: Range<usize>,
    pub marker: bool,
    pub style: Style,
}

fn alnum_before(s: &str, i: usize) -> bool {
    s[..i].chars().next_back().is_some_and(char::is_alphanumeric)
}

fn alnum_at(s: &str, i: usize) -> bool {
    s[i..].chars().next().is_some_and(char::is_alphanumeric)
}

/// Parte una línea en texto y marcas: `**negrita**`, `*cursiva*`, `_cursiva_`,
/// `***ambas***`, `~~tachado~~`, `` `código` ``, `[texto](url)`, más las marcas
/// propias `//cursiva//` y `__subrayado__`. Una marca solo abre si cierra después.
pub fn inline(s: &str) -> Vec<Piece> {
    let mut out = Vec::new();
    let mut st = Style::default();
    let (mut i, mut seg) = (0usize, 0usize);
    let mut link_close: Option<Range<usize>> = None;
    let flush = |out: &mut Vec<Piece>, a: usize, b: usize, st: Style| {
        if a < b {
            out.push(Piece { range: a..b, marker: false, style: st });
        }
    };
    while i < s.len() {
        let rest = &s[i..];
        if let Some(lc) = link_close.clone() {
            if lc.start == i {
                flush(&mut out, seg, i, st);
                out.push(Piece { range: lc.clone(), marker: true, style: st });
                i = lc.end;
                seg = i;
                link_close = None;
                continue;
            }
        }
        let mut tok: Option<(usize, fn(&mut Style))> = None;
        if rest.starts_with('`') {
            if st.code || rest[1..].contains('`') {
                tok = Some((1, |s| s.code = !s.code));
            }
        } else if !st.code {
            if rest.starts_with('[') && link_close.is_none() {
                if let Some(mid) = rest.find("](") {
                    if let Some(close) = rest[mid + 2..].find(')') {
                        link_close = Some(i + mid..i + mid + 2 + close + 1);
                        flush(&mut out, seg, i, st);
                        out.push(Piece { range: i..i + 1, marker: true, style: st });
                        i += 1;
                        seg = i;
                        continue;
                    }
                }
            }
            let opens = |t: &str| rest[t.len()..].contains(t);
            if rest.starts_with("***") && ((st.bold && st.italic) || (!st.bold && !st.italic && opens("***"))) {
                tok = Some((3, |s| {
                    s.bold = !s.bold;
                    s.italic = !s.italic;
                }));
            } else if rest.starts_with("**") && (st.bold || opens("**")) {
                tok = Some((2, |s| s.bold = !s.bold));
            } else if rest.starts_with("__") && (st.underline || opens("__")) {
                tok = Some((2, |s| s.underline = !s.underline));
            } else if rest.starts_with("~~") && (st.strike || opens("~~")) {
                tok = Some((2, |s| s.strike = !s.strike));
            } else if rest.starts_with("//") && (st.italic || opens("//")) {
                tok = Some((2, |s| s.italic = !s.italic));
            } else if rest.starts_with('*')
                && (st.italic || (opens("*") && !rest[1..].starts_with(' ')))
            {
                tok = Some((1, |s| s.italic = !s.italic));
            } else if rest.starts_with('_')
                && ((st.italic && !alnum_at(s, i + 1)) || (!st.italic && !alnum_before(s, i) && opens("_")))
            {
                tok = Some((1, |s| s.italic = !s.italic));
            }
        }
        if let Some((len, f)) = tok {
            flush(&mut out, seg, i, st);
            f(&mut st);
            out.push(Piece { range: i..i + len, marker: true, style: st });
            i += len;
            seg = i;
        } else {
            i += rest.chars().next().map_or(1, char::len_utf8);
        }
    }
    flush(&mut out, seg, s.len(), st);
    out
}

/// Texto visible sin marcas.
pub fn plain(s: &str) -> String {
    inline(s)
        .into_iter()
        .filter(|p| !p.marker)
        .map(|p| &s[p.range])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(s: &str) -> Vec<(String, bool, Style)> {
        inline(s)
            .into_iter()
            .map(|p| (s[p.range].to_owned(), p.marker, p.style))
            .collect()
    }

    #[test]
    fn inline_bold_italic_code_link() {
        assert_eq!(plain("**hola**"), "hola");
        assert!(texts("**hola**")[1].2.bold);
        assert!(texts("*hola*")[1].2.italic);
        assert!(texts("_hola_")[1].2.italic);
        let bi = texts("***hola***");
        assert!(bi[1].2.bold && bi[1].2.italic);
        assert!(texts("~~x~~")[1].2.strike);
        assert!(texts("`a*b*`")[1].2.code);
        assert_eq!(plain("`a*b*`"), "a*b*");
        assert_eq!(plain("ver [texto](http://x.com) ya"), "ver texto ya");
        assert_eq!(plain("snake_case_name"), "snake_case_name");
        assert_eq!(plain("2 * 3"), "2 * 3");
        assert_eq!(plain("http://x"), "http://x");
        assert_eq!(plain("a **b** c *d*"), "a b c d");
    }

    #[test]
    fn blocks() {
        assert_eq!(prefix("# T").block, Block::Heading(1));
        assert_eq!(prefix("###### T").block, Block::Heading(6));
        assert_eq!(prefix("---").block, Block::Rule);
        assert_eq!(prefix("***").block, Block::Rule);
        assert_eq!(prefix("> hola"), Prefix { block: Block::Quote(1), marker: 2, lead: 0 });
        assert_eq!(prefix(">> x").block, Block::Quote(2));
        assert_eq!(prefix("- item"), Prefix { block: Block::Bullet { indent: 0 }, marker: 2, lead: 0 });
        assert_eq!(prefix("  * item").block, Block::Bullet { indent: 1 });
        assert_eq!(prefix("1. uno"), Prefix { block: Block::Ordered { indent: 0 }, marker: 3, lead: 0 });
        assert_eq!(prefix("| a | b |").block, Block::Table);
        assert_eq!(prefix("|---|:---:|").block, Block::TableSep);
        assert_eq!(prefix("texto").block, Block::Plain);
        assert_eq!(prefix("-no").block, Block::Plain);
    }

    #[test]
    fn table_cells_ranges() {
        let row = "| Nombre | Cargo |";
        let c = table_cells(row);
        assert_eq!(c.len(), 2);
        assert_eq!(&row[c[0].clone()], "Nombre");
        assert_eq!(&row[c[1].clone()], "Cargo");
        assert_eq!(pipes(row).len(), 3);
    }
}
