//! Dibujo procedural de la vista de cartografia: iconos vectoriales (no
//! dependen de ninguna fuente, asi que nunca salen como cuadrados) y el rollo
//! de pergamino del titulo del mapa.

use crate::cartography::TitleScroll;
use eframe::egui::{
    emath::Rot2, epaint::Mesh, pos2, vec2, Color32, FontFamily, FontId, Painter, Pos2, Rect, Response,
    Shape, Stroke, Ui, Vec2,
};
use std::f32::consts::PI;

// ---------------------------------------------------------------- iconos

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Icon {
    Map,
    Plus,
    Brush,
    Mountain,
    Text,
    Move,
    Undo,
    Redo,
}

/// Relleno que se antepone al texto de un boton para dejar sitio al icono.
pub const PAD: &str = "      ";

/// Dibuja un icono de linea centrado en `c`, de `size` px de lado.
pub fn paint_icon(p: &Painter, icon: Icon, c: Pos2, size: f32, col: Color32) {
    let s = size * 0.5;
    let w = (size * 0.1).clamp(1.2, 2.2);
    let st = Stroke::new(w, col);
    let pt = |x: f32, y: f32| pos2(c.x + x * s, c.y + y * s);
    match icon {
        Icon::Plus => {
            p.line_segment([pt(-0.8, 0.0), pt(0.8, 0.0)], st);
            p.line_segment([pt(0.0, -0.8), pt(0.0, 0.8)], st);
        }
        Icon::Map => {
            let outline = vec![
                pt(-1.0, -0.7),
                pt(-0.33, -0.45),
                pt(0.33, -0.7),
                pt(1.0, -0.45),
                pt(1.0, 0.7),
                pt(0.33, 0.45),
                pt(-0.33, 0.7),
                pt(-1.0, 0.45),
            ];
            p.add(Shape::closed_line(outline, st));
            p.line_segment([pt(-0.33, -0.45), pt(-0.33, 0.7)], st);
            p.line_segment([pt(0.33, -0.7), pt(0.33, 0.45)], st);
        }
        Icon::Brush => {
            p.line_segment([pt(0.9, -0.9), pt(-0.1, 0.1)], Stroke::new(w * 1.4, col));
            p.line_segment([pt(-0.1, 0.1), pt(-0.45, 0.45)], st);
            p.circle_filled(pt(-0.55, 0.58), s * 0.34, col);
        }
        Icon::Mountain => {
            p.add(Shape::line(
                vec![pt(-1.0, 0.7), pt(-0.2, -0.85), pt(0.3, 0.05), pt(0.6, -0.3), pt(1.0, 0.7)],
                st,
            ));
            p.line_segment([pt(-1.0, 0.7), pt(1.0, 0.7)], st);
            p.line_segment([pt(-0.2, -0.85), pt(-0.05, -0.1)], Stroke::new(w * 0.8, col));
        }
        Icon::Text => {
            p.line_segment([pt(-0.75, -0.75), pt(0.75, -0.75)], st);
            p.line_segment([pt(0.0, -0.75), pt(0.0, 0.8)], st);
            p.line_segment([pt(-0.3, 0.8), pt(0.3, 0.8)], st);
            p.line_segment([pt(-0.75, -0.75), pt(-0.75, -0.4)], st);
            p.line_segment([pt(0.75, -0.75), pt(0.75, -0.4)], st);
        }
        Icon::Move => {
            p.line_segment([pt(-0.85, 0.0), pt(0.85, 0.0)], st);
            p.line_segment([pt(0.0, -0.85), pt(0.0, 0.85)], st);
            for (dx, dy) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                let tip = pt(dx * 1.0, dy * 1.0);
                let back = pt(dx * 0.62, dy * 0.62);
                let (px, py) = (-dy * 0.28 * s, dx * 0.28 * s);
                p.add(Shape::convex_polygon(
                    vec![tip, pos2(back.x + px, back.y + py), pos2(back.x - px, back.y - py)],
                    col,
                    Stroke::NONE,
                ));
            }
        }
        Icon::Undo | Icon::Redo => {
            let flip = if icon == Icon::Redo { -1.0 } else { 1.0 };
            let (cx, cy, r) = (0.0f32, 0.2f32, 0.7f32);
            let at = |th: f32| pt(flip * (cx + r * th.cos()), cy - r * th.sin());
            let pts: Vec<Pos2> = (0..=16)
                .map(|k| at(10f32.to_radians() + (190f32.to_radians()) * k as f32 / 16.0))
                .collect();
            let end = *pts.last().unwrap_or(&pt(0.0, 0.0));
            p.add(Shape::line(pts, st));
            let end_th = 200f32.to_radians();
            let dir = vec2(flip * -end_th.sin(), -end_th.cos()).normalized();
            let perp = vec2(-dir.y, dir.x);
            let tip = end + dir * s * 0.32;
            p.add(Shape::convex_polygon(
                vec![tip, end + perp * s * 0.3, end - perp * s * 0.3],
                col,
                Stroke::NONE,
            ));
        }
    }
}

/// Dibuja `icon` a la izquierda de la etiqueta de un boton cuyo texto empieza
/// con [`PAD`] (el texto queda centrado y el icono pegado a su izquierda).
pub fn icon_on_button(ui: &Ui, resp: &Response, icon: Icon, padded: &str, font_size: f32, col: Color32) {
    let font = FontId::proportional(font_size);
    let full = ui.painter().layout_no_wrap(padded.to_owned(), font.clone(), col).size().x;
    let pad_n = padded.chars().take_while(|c| *c == ' ').count();
    let pad_w = ui.painter().layout_no_wrap(" ".repeat(pad_n), font, col).size().x;
    let x = resp.rect.center().x - full * 0.5 + pad_w * 0.45;
    paint_icon(ui.painter(), icon, pos2(x, resp.rect.center().y), font_size * 1.15, col);
}

// ----------------------------------------------------------------- rollo

/// Medidas del rollo (px). `half_w`/`half_h`: mitad de la hoja desenrollada;
/// `curl`: mitad del ancho de cada cilindro enrollado (centrado en el borde).
#[derive(Clone, Copy, Debug)]
pub struct ScrollGeom {
    pub half_w: f32,
    pub half_h: f32,
    pub curl: f32,
}

impl ScrollGeom {
    /// Mitad del tamano total (con los cilindros).
    pub fn outer(&self) -> Vec2 {
        vec2(self.half_w + self.curl, self.half_h * 1.18 + self.curl * 0.42)
    }
}

/// Medidas del rollo del titulo segun el ancho de la hoja y su escala.
/// Todo es lineal en `scale`.
pub fn scroll_geom(paper_w: f32, scale: f32, subtitle: bool) -> ScrollGeom {
    let half_w = paper_w * 0.22 * scale;
    let half_h = half_w * if subtitle { 0.21 } else { 0.16 };
    ScrollGeom { half_w, half_h, curl: half_h * 0.62 }
}

pub fn scroll_hit(g: &ScrollGeom, center: Pos2, p: Pos2) -> bool {
    let d = p - center;
    let o = g.outer();
    d.x.abs() <= o.x && d.y.abs() <= o.y.max(6.0)
}

pub fn handle_pos(g: &ScrollGeom, center: Pos2) -> Pos2 {
    pos2(center.x + g.outer().x + 8.0, center.y)
}

pub fn handle_hit(g: &ScrollGeom, center: Pos2, p: Pos2) -> bool {
    (p - handle_pos(g, center)).length() <= 10.0
}

fn tone(base: [f32; 3], f: f32) -> Color32 {
    let c = |v: f32| (v * f).clamp(0.0, 255.0) as u8;
    Color32::from_rgb(c(base[0]), c(base[1]), c(base[2]))
}

/// Malla de colores por vertice: `rows[r][c]`, triangulada como rejilla.
fn grid_mesh(p: &Painter, rows: &[Vec<(Pos2, Color32)>]) {
    let n = rows.first().map_or(0, |r| r.len());
    if n < 2 || rows.len() < 2 {
        return;
    }
    let mut mesh = Mesh::default();
    for row in rows {
        for &(pos, col) in row {
            mesh.colored_vertex(pos, col);
        }
    }
    for r in 0..rows.len() - 1 {
        for c in 0..n - 1 {
            let a = (r * n + c) as u32;
            let (b, cc, d) = (a + 1, a + n as u32, a + n as u32 + 1);
            mesh.add_triangle(a, b, cc);
            mesh.add_triangle(b, d, cc);
        }
    }
    p.add(Shape::mesh(mesh));
}

fn ellipse(tf: &dyn Fn(f32, f32) -> Pos2, cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32, n: usize) -> Vec<Pos2> {
    (0..=n)
        .map(|k| {
            let a = a0 + (a1 - a0) * k as f32 / n as f32;
            tf(cx + rx * a.cos(), cy + ry * a.sin())
        })
        .collect()
}

/// Dibuja la hoja desenrollada con los dos cilindros enrollados, el borde
/// ondulado, contorno de tinta y sombra. `center` es el centro del rollo.
pub fn paint_scroll_shape(p: &Painter, center: Pos2, g: &ScrollGeom, angle: f32, ink: Color32, shadow: bool) {
    let rot = Rot2::from_angle(angle);
    let tf = move |x: f32, y: f32| center + rot * vec2(x, y);
    let (hw, hh, c) = (g.half_w, g.half_h, g.curl);
    if hw < 3.0 || hh < 1.5 {
        return;
    }
    let amp = hh * 0.07;
    let top = |x: f32| -hh + amp * ((x / hw) * PI * 2.3 + 0.6).sin() + amp * 0.5 * ((x / hw) * PI * 5.1).sin();
    let bot = |x: f32| hh + amp * ((x / hw) * PI * 2.1 + 2.0).sin() + amp * 0.5 * ((x / hw) * PI * 4.3 + 1.0).sin();
    let cyl_h = hh * 1.18;
    let line_w = (hh * 0.055).clamp(0.7, 2.4);
    let stroke = Stroke::new(line_w, ink);
    let hair = Stroke::new((line_w * 0.55).max(0.5), ink.gamma_multiply(0.65));
    let paper = [232.0, 214.0, 176.0];
    let n = 40usize;
    let xs: Vec<f32> = (0..=n).map(|k| -hw + 2.0 * hw * k as f32 / n as f32).collect();

    // Sombra suave debajo (hoja y cilindros).
    if shadow {
        let off = vec2(hh * 0.16, hh * 0.28);
        let sh = Color32::from_black_alpha(58);
        let rows: Vec<Vec<(Pos2, Color32)>> = [0.0f32, 1.0]
            .iter()
            .map(|&t| xs.iter().map(|&x| (tf(x, top(x) + (bot(x) - top(x)) * t) + off, sh)).collect())
            .collect();
        grid_mesh(p, &rows);
        for sgn in [-1.0f32, 1.0] {
            let cx = sgn * hw;
            let poly = vec![tf(cx - c, -cyl_h) + off, tf(cx + c, -cyl_h) + off, tf(cx + c, cyl_h) + off, tf(cx - c, cyl_h) + off];
            p.add(Shape::convex_polygon(poly, sh, Stroke::NONE));
        }
    }

    // Hoja: tres filas (borde alto, centro, borde bajo) con sombreado suave.
    let rows: Vec<Vec<(Pos2, Color32)>> = [(0.0f32, 0.88f32), (0.5, 1.0), (1.0, 0.86)]
        .iter()
        .map(|&(t, f)| {
            xs.iter()
                .map(|&x| {
                    let e = (x.abs() / hw).powi(4);
                    let wob = 1.0 + 0.018 * (x * 0.37 / hh.max(1.0)).sin();
                    (tf(x, top(x) + (bot(x) - top(x)) * t), tone(paper, f * (1.0 - 0.14 * e) * wob))
                })
                .collect()
        })
        .collect();
    grid_mesh(p, &rows);

    // Sombra proyectada por los cilindros sobre la hoja.
    for sgn in [-1.0f32, 1.0] {
        let x_edge = sgn * (hw - c);
        let x_far = sgn * (hw - c * 1.9);
        let strip: Vec<Vec<(Pos2, Color32)>> = [0.0f32, 1.0]
            .iter()
            .map(|&t| {
                [(x_far, 0u8), (x_edge, 70u8)]
                    .iter()
                    .map(|&(x, a)| (tf(x, top(x) + (bot(x) - top(x)) * t), Color32::from_black_alpha(a)))
                    .collect()
            })
            .collect();
        grid_mesh(p, &strip);
    }

    // Contorno de tinta del borde ondulado y filete interior.
    let upper: Vec<Pos2> = xs.iter().map(|&x| tf(x, top(x))).collect();
    let lower: Vec<Pos2> = xs.iter().map(|&x| tf(x, bot(x))).collect();
    p.add(Shape::line(upper, stroke));
    p.add(Shape::line(lower, stroke));
    let inner: Vec<f32> = xs.iter().copied().filter(|x| x.abs() < hw - c * 1.5).collect();
    if inner.len() > 2 {
        p.add(Shape::line(inner.iter().map(|&x| tf(x, top(x) + hh * 0.2)).collect(), hair));
        p.add(Shape::line(inner.iter().map(|&x| tf(x, bot(x) - hh * 0.2)).collect(), hair));
    }
    // Rombos de adorno a los lados del texto.
    let d = hh * 0.13;
    for sgn in [-1.0f32, 1.0] {
        let x = sgn * (hw - c * 1.95);
        p.add(Shape::convex_polygon(
            vec![tf(x, -d), tf(x + d, 0.0), tf(x, d), tf(x - d, 0.0)],
            ink,
            Stroke::NONE,
        ));
    }

    // Cilindros enrollados a cada lado.
    let ry = c * 0.42;
    for sgn in [-1.0f32, 1.0] {
        let cx = sgn * hw;
        // Fondo del cilindro (tapa inferior).
        let bottom_cap = ellipse(&tf, cx, cyl_h, c, ry, 0.0, 2.0 * PI, 24);
        p.add(Shape::convex_polygon(bottom_cap, tone(paper, 0.66), Stroke::NONE));
        // Cuerpo con luz desde arriba a la izquierda.
        let cols = 9usize;
        let rows: Vec<Vec<(Pos2, Color32)>> = [-cyl_h, cyl_h]
            .iter()
            .map(|&y| {
                (0..=cols)
                    .map(|k| {
                        let t = k as f32 / cols as f32;
                        let light = 0.60 + 0.52 * (-((t - 0.33) / 0.27).powi(2)).exp() - 0.10 * t;
                        (tf(cx - c + 2.0 * c * t, y), tone(paper, light.clamp(0.5, 1.12)))
                    })
                    .collect()
            })
            .collect();
        grid_mesh(p, &rows);
        // Bordes laterales y arco inferior en tinta.
        p.line_segment([tf(cx - c, -cyl_h), tf(cx - c, cyl_h)], stroke);
        p.line_segment([tf(cx + c, -cyl_h), tf(cx + c, cyl_h)], stroke);
        p.add(Shape::line(ellipse(&tf, cx, cyl_h, c, ry, 0.0, PI, 18), stroke));
        // Tapa superior con el espiral del pergamino enrollado.
        let cap = ellipse(&tf, cx, -cyl_h, c, ry, 0.0, 2.0 * PI, 24);
        p.add(Shape::convex_polygon(cap, tone(paper, 1.04), stroke));
        p.add(Shape::line(ellipse(&tf, cx + c * 0.06, -cyl_h, c * 0.70, ry * 0.70, 0.0, 2.0 * PI, 20), hair));
        p.add(Shape::line(ellipse(&tf, cx + c * 0.12, -cyl_h, c * 0.40, ry * 0.40, 0.2, 2.0 * PI - 0.5, 16), hair));
        p.circle_filled(tf(cx + c * 0.16, -cyl_h), (line_w * 0.7).max(0.8), ink.gamma_multiply(0.8));
    }
}

/// Texto del rollo: titulo en la caligrafica del mapa (ajustado al ancho) y
/// un subtitulo opcional en cursiva debajo.
pub fn paint_scroll_text(p: &Painter, center: Pos2, g: &ScrollGeom, title: &str, subtitle: &str, ink: Color32) {
    let title = title.trim();
    if title.is_empty() {
        return;
    }
    let sub = subtitle.trim();
    let inner = ((g.half_w - g.curl * 2.5) * 2.0).max(8.0);
    let size = g.half_h * if sub.is_empty() { 1.35 } else { 1.05 };
    if size < 4.0 {
        return;
    }
    let fam = FontFamily::Name("Cartografia".into());
    let mut galley = p.layout_no_wrap(title.to_owned(), FontId::new(size, fam.clone()), ink);
    if galley.size().x > inner {
        let s = (size * inner / galley.size().x).max(4.0);
        galley = p.layout_no_wrap(title.to_owned(), FontId::new(s, fam), ink);
    }
    let dy = if sub.is_empty() { 0.0 } else { -g.half_h * 0.24 };
    p.galley(galley_centered(center, &galley, dy), galley, ink);
    if !sub.is_empty() {
        let fam = FontFamily::Name("CartografiaItalica".into());
        let s0 = g.half_h * 0.5;
        let mut sg = p.layout_no_wrap(sub.to_owned(), FontId::new(s0, fam.clone()), ink.gamma_multiply(0.85));
        if sg.size().x > inner {
            let s = (s0 * inner / sg.size().x).max(3.5);
            sg = p.layout_no_wrap(sub.to_owned(), FontId::new(s, fam), ink.gamma_multiply(0.85));
        }
        p.galley(galley_centered(center, &sg, g.half_h * 0.50), sg, ink);
    }
}

/// Posicion de dibujo para que el bloque visual (no el origen del glifo)
/// quede centrado en `center`, con un desplazamiento vertical `dy`.
fn galley_centered(center: Pos2, g: &eframe::egui::Galley, dy: f32) -> Pos2 {
    let b = g.mesh_bounds;
    pos2(center.x - b.center().x, center.y + dy - b.center().y)
}

/// Hueco entre el borde inferior del rollo y el borde superior de la hoja.
pub const SCROLL_GAP: f32 = 8.0;

/// Alto de la franja reservada encima de la hoja. Cero si el rollo esta apagado.
pub fn scroll_band(paper_w: f32, s: &TitleScroll) -> f32 {
    if !s.enabled {
        return 0.0;
    }
    let g = scroll_geom(paper_w, s.scale, !s.subtitle.trim().is_empty());
    g.outer().y * 2.0 + SCROLL_GAP
}

/// Encaja la hoja (con su aspecto) y, si el rollo esta activo, la franja
/// superior dentro de `area`. El bloque queda centrado; el rollo no cubre la hoja.
pub fn fit_sheet(area: Rect, aspect: f32, scroll: &TitleScroll) -> Rect {
    let aspect = aspect.max(0.01);
    let (k, gap) = if scroll.enabled {
        let unit = scroll_geom(1.0, scroll.scale, !scroll.subtitle.trim().is_empty());
        (unit.outer().y * 2.0, SCROLL_GAP)
    } else {
        (0.0, 0.0)
    };
    let mut ph = ((area.height() - gap).max(1.0) / (1.0 + aspect * k)).min(area.width() / aspect);
    let mut pw = ph * aspect;
    if pw < 80.0 {
        pw = 80.0;
        ph = pw / aspect;
    }
    if ph < 60.0 {
        ph = 60.0;
        pw = ph * aspect;
    }
    let band = if scroll.enabled { scroll_band(pw, scroll) } else { 0.0 };
    let block = Rect::from_center_size(area.center(), vec2(pw, ph + band));
    Rect::from_min_max(pos2(block.left(), block.top() + band), block.max)
}

/// Centro del rollo: eje horizontal de la hoja, justo por encima de su
/// borde superior. Ignora los desplazamientos guardados (`x`, `y`).
pub fn scroll_center(paper: Rect, s: &TitleScroll) -> Pos2 {
    let g = scroll_geom(paper.width(), s.scale, !s.subtitle.trim().is_empty());
    pos2(paper.center().x, paper.top() - SCROLL_GAP - g.outer().y)
}

/// Rollo del titulo del mapa, centrado justo encima de la hoja `paper`.
/// El pintor no debe recortar a `paper` (si no, se corta el rollo).
pub fn paint_title_scroll(p: &Painter, paper: Rect, s: &TitleScroll, title: &str, ink: Color32) {
    if !s.enabled {
        return;
    }
    let g = scroll_geom(paper.width(), s.scale, !s.subtitle.trim().is_empty());
    let c = scroll_center(paper, s);
    paint_scroll_shape(p, c, &g, 0.0, ink, true);
    paint_scroll_text(p, c, &g, title, &s.subtitle, ink);
}

/// Marco de seleccion y tirador para cambiar el tamano.
pub fn paint_scroll_selection(p: &Painter, center: Pos2, g: &ScrollGeom, col: Color32) {
    let o = g.outer() + vec2(4.0, 4.0);
    let rect = Rect::from_center_size(center, o * 2.0);
    p.rect_stroke(rect, 2.0, Stroke::new(1.4_f32, col), eframe::egui::StrokeKind::Outside);
    let h = handle_pos(g, center);
    p.line_segment([pos2(rect.right(), center.y), h], Stroke::new(1.0_f32, col));
    p.circle_filled(h, 5.0, col);
    p.circle_stroke(h, 5.0, Stroke::new(1.0_f32, Color32::WHITE));
}