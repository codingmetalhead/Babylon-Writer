//! Sellos de tinta estilo viñeta antigua: montañas, colinas y árboles.
//!
//! Cada sello es geometría vectorial (contorno, sombreado y trazos de suelo)
//! generada de forma determinista a partir de su semilla. Se rasteriza dentro
//! de la textura cacheada del mapa, con un relleno de pergamino debajo para
//! que tape a los sellos que tiene detrás.

use crate::cartography::{InkKind, InkStamp};
use std::f32::consts::{PI, TAU};

pub type P = [f32; 2];

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub pts: Vec<P>,
    /// Grosor relativo al trazo base del sello.
    pub w: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// Polígono que se rellena con pergamino limpio (oclusión).
    pub fill: Vec<P>,
    pub lines: Vec<Line>,
}

/// Generador pseudoaleatorio pequeño y determinista.
#[derive(Clone, Copy, Debug)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Rng(seed ^ 0x9E37_79B9)
    }
    pub fn next_u32(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(747_796_405).wrapping_add(2_891_336_453);
        let mut x = self.0;
        x ^= x >> 16;
        x = x.wrapping_mul(0x7feb_352d);
        x ^= x >> 15;
        x = x.wrapping_mul(0x846c_a68b);
        x ^= x >> 16;
        x
    }
    pub fn f(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }
}

fn lerp(a: P, b: P, t: f32) -> P {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
}

fn norm(v: P) -> P {
    let l = (v[0] * v[0] + v[1] * v[1]).sqrt().max(1e-6);
    [v[0] / l, v[1] / l]
}

/// Geometría del sello en unidades del sello: el ancla (0,0) es el pie,
/// y crece hacia arriba (y negativa). La luz viene de la izquierda, así que
/// el sombreado va a la derecha.
pub fn geometry(st: &InkStamp) -> Vec<Part> {
    let mut r = Rng::new(st.seed);
    match st.kind {
        InkKind::Mountain => mountain(&mut r),
        InkKind::Hill => vec![hill(&mut r)],
        InkKind::Tree => vec![tree(&mut r)],
        InkKind::Castle => castle(&mut r),
        InkKind::Tower => tower(&mut r),
        InkKind::Town => town(&mut r),
        InkKind::Crown => crown(&mut r),
        InkKind::Banner => banner(&mut r),
        InkKind::Skull => skull(&mut r),
        InkKind::Ship => ship(&mut r),
    }
}

// ------------------------------------------------- construcciones y símbolos

fn wob(r: &mut Rng, p: P, a: f32) -> P {
    [p[0] + r.range(-a, a), p[1] + r.range(-a, a)]
}

fn closed(pts: &[P], w: f32) -> Line {
    let mut v = pts.to_vec();
    v.push(pts[0]);
    Line { pts: v, w }
}

fn seg(a: P, b: P, w: f32) -> Line {
    Line { pts: vec![a, b], w }
}

fn circle(c: P, rad: f32, n: usize, w: f32) -> Line {
    let pts: Vec<P> = (0..=n)
        .map(|i| {
            let th = TAU * i as f32 / n as f32;
            [c[0] + rad * th.cos(), c[1] + rad * th.sin()]
        })
        .collect();
    Line { pts, w }
}

/// Trazos de suelo a ambos lados de la base, como en las montañas.
fn ground(x0: f32, x1: f32, y: f32) -> [Line; 2] {
    [
        seg([x0 - 0.2, y], [x0 + 0.1, y + 0.012], 0.62),
        seg([x1 - 0.1, y], [x1 + 0.22, y + 0.012], 0.62),
    ]
}

/// Almenas de `x0` a `x1` sobre la línea `y`: `n` merlones de alto `h`.
fn battlements(x0: f32, x1: f32, y: f32, n: usize, h: f32) -> Vec<P> {
    let wd = (x1 - x0) / (2 * n - 1) as f32;
    let mut pts = Vec::with_capacity(n * 4);
    for i in 0..n {
        let xa = x0 + 2.0 * i as f32 * wd;
        let xb = xa + wd;
        pts.push([xa, y]);
        pts.push([xa, y - h]);
        pts.push([xb, y - h]);
        pts.push([xb, y]);
    }
    pts
}

/// Trazos paralelos de sombra (luz desde la izquierda) dentro de un rectángulo.
fn hatch(r: &mut Rng, x0: f32, y0: f32, x1: f32, y1: f32, n: usize, out: &mut Vec<Line>) {
    let d = norm([-0.5, 1.0]);
    for j in 0..n {
        let sx = x0 + (x1 - x0) * (j as f32 + 0.5) / n as f32;
        let sy = y0 + r.range(0.0, 0.06);
        let mut len = (y1 - sy) * r.range(0.55, 0.9);
        let room = (sx - x0) / (-d[0]).max(0.1);
        len = len.min(room.max(0.05));
        if len > 0.04 {
            out.push(seg([sx, sy], [sx + d[0] * len, sy + d[1] * len], 0.55));
        }
    }
}

/// Puerta o ventana en arco (base abierta).
fn arch(cx: f32, y: f32, hw: f32, h: f32, w: f32) -> Line {
    let mut pts = vec![[cx - hw, y]];
    let top = y - h + hw;
    for i in 0..=5 {
        let th = PI + PI * i as f32 / 5.0;
        pts.push([cx + hw * th.cos(), top + hw * th.sin()]);
    }
    pts.push([cx + hw, y]);
    Line { pts, w }
}

fn conic_tower(r: &mut Rng, cx: f32, hw: f32, base_y: f32, body_h: f32, roof_h: f32, merlon: bool) -> Part {
    let top = base_y - body_h;
    let mut outline: Vec<P> = vec![wob(r, [cx - hw, base_y], 0.01), wob(r, [cx - hw, top], 0.01)];
    if merlon {
        outline.push([cx - hw - 0.06, top]);
        outline.push([cx - hw - 0.06, top - 0.06]);
        outline.extend(battlements(cx - hw - 0.06, cx + hw + 0.06, top - 0.06, 3, 0.1));
        outline.push([cx + hw + 0.06, top]);
    } else {
        outline.push([cx - hw - 0.05, top]);
        let tipx = cx + r.range(-0.03, 0.03);
        outline.push(wob(r, [tipx, top - roof_h], 0.01));
        outline.push([cx + hw + 0.05, top]);
    }
    outline.push(wob(r, [cx + hw, top], 0.01));
    outline.push(wob(r, [cx + hw, base_y], 0.01));
    let fill = outline.clone();
    let mut lines = vec![Line { pts: outline, w: r.range(0.9, 1.1) }];
    // Ventana en arco, ladrillos en la cara en sombra.
    lines.push(arch(cx - hw * 0.1, top + body_h * 0.45, hw * 0.2, body_h * 0.22, 0.55));
    hatch(r, cx + hw * 0.15, top + 0.06, cx + hw * 0.95, base_y - 0.04, 3, &mut lines);
    if !merlon {
        // Tejas: un par de trazos en la cara derecha del tejado.
        let ry = top - roof_h * 0.45;
        lines.push(seg([cx + hw * 0.1, ry], [cx + hw * 0.55, top - 0.03], 0.5));
    }
    Part { fill, lines }
}

fn castle(r: &mut Rng) -> Vec<Part> {
    let mut parts = Vec::new();
    // Torre del homenaje, al fondo.
    let kx = r.range(-0.04, 0.04);
    parts.push(conic_tower(r, kx, 0.21, -0.35, 0.78, 0.5, false));
    // Muro con almenas y puerta.
    let (x0, x1, y1) = (-0.56, 0.56, -0.5);
    let mut wall: Vec<P> = vec![[x0, 0.0], [x0, y1]];
    wall.extend(battlements(x0, x1, y1, 5, 0.1));
    wall.push([x1, y1]);
    wall.push([x1, 0.0]);
    let fill = wall.clone();
    let mut lines = vec![Line { pts: wall, w: r.range(0.9, 1.1) }];
    lines.push(arch(0.0, 0.0, 0.11, 0.3, 0.8));
    lines.push(seg([-0.04, -0.28], [-0.04, -0.02], 0.45));
    lines.push(seg([0.04, -0.28], [0.04, -0.02], 0.45));
    lines.push(seg([x0 + 0.06, -0.3], [x0 + 0.06 + 0.2, -0.3], 0.45));
    hatch(r, 0.2, y1 + 0.08, x1 - 0.03, -0.04, 4, &mut lines);
    lines.extend(ground(x0, x1, 0.0));
    parts.push(Part { fill, lines });
    // Torres laterales, al frente.
    for side in [-1.0f32, 1.0] {
        let hw = r.range(0.14, 0.17);
        let h = r.range(0.78, 0.95);
        let merlon = r.f() < 0.35;
        parts.push(conic_tower(r, side * 0.62, hw, 0.02, h, 0.42, merlon));
    }
    parts
}

fn tower(r: &mut Rng) -> Vec<Part> {
    let merlon = r.f() < 0.4;
    let hw = r.range(0.23, 0.29);
    let th = r.range(0.95, 1.15);
    let mut part = conic_tower(r, 0.0, hw, 0.0, th, 0.62, merlon);
    // Puerta y cornisas.
    part.lines.push(arch(0.0, 0.0, 0.07, 0.22, 0.7));
    part.lines.push(seg([-hw, -0.5], [hw, -0.5], 0.45));
    part.lines.extend(ground(-hw, hw, 0.0));
    vec![part]
}

fn house(r: &mut Rng, cx: f32, by: f32, hw: f32, h: f32, roof: f32) -> Part {
    let eave = 0.05;
    let apex = [cx + r.range(-0.02, 0.02), by - h - roof];
    let outline: Vec<P> = vec![
        wob(r, [cx - hw, by], 0.008),
        wob(r, [cx - hw, by - h], 0.008),
        [cx - hw - eave, by - h],
        apex,
        [cx + hw + eave, by - h],
        wob(r, [cx + hw, by - h], 0.008),
        wob(r, [cx + hw, by], 0.008),
    ];
    let fill = outline.clone();
    let mut lines = vec![Line { pts: outline, w: r.range(0.9, 1.05) }];
    lines.push(seg([cx - hw, by - h], [cx + hw, by - h], 0.5));
    lines.push(arch(cx - hw * 0.35, by, hw * 0.16, h * 0.6, 0.5));
    hatch(r, cx + hw * 0.25, by - h - roof * 0.7, cx + hw * 0.95, by - 0.02, 2, &mut lines);
    Part { fill, lines }
}

fn town(r: &mut Rng) -> Vec<Part> {
    let mut parts = Vec::new();
    // Fondo: iglesia con aguja y dos casas.
    let ch = r.range(0.52, 0.66);
    let cxo = r.range(-0.05, 0.05);
    parts.push(house(r, cxo, -0.2, 0.14, ch, 0.5));
    let (x, h) = (-0.58 + r.range(-0.04, 0.04), r.range(0.24, 0.3));
    parts.push(house(r, x, -0.18, 0.22, h, 0.22));
    let (x, h) = (0.58 + r.range(-0.04, 0.04), r.range(0.22, 0.3));
    parts.push(house(r, x, -0.2, 0.2, h, 0.22));
    // Frente.
    let (x, h) = (-0.28 + r.range(-0.04, 0.04), r.range(0.26, 0.34));
    parts.push(house(r, x, 0.0, 0.24, h, 0.24));
    let (x, h) = (0.32 + r.range(-0.04, 0.04), r.range(0.22, 0.3));
    parts.push(house(r, x, 0.03, 0.27, h, 0.25));
    if let Some(last) = parts.last_mut() {
        last.lines.extend(ground(-0.6, 0.6, 0.03));
    }
    parts
}

fn crown(r: &mut Rng) -> Vec<Part> {
    let tips = [-0.5f32, 0.0, 0.5];
    let h0 = r.range(0.74, 0.84);
    let hc = r.range(0.9, 1.0);
    let outline: Vec<P> = vec![
        [-0.5, 0.0],
        wob(r, [-0.5, -h0], 0.01),
        wob(r, [-0.25, -0.5], 0.01),
        wob(r, [0.0, -hc], 0.01),
        wob(r, [0.25, -0.5], 0.01),
        wob(r, [0.5, -h0], 0.01),
        [0.5, 0.0],
    ];
    let fill = outline.clone();
    let mut lines = vec![closed(&outline, r.range(0.95, 1.1))];
    lines.push(seg([-0.5, -0.2], [0.5, -0.2], 0.6));
    // Joyas en las puntas y rombos en la banda.
    for (i, x) in tips.iter().enumerate() {
        let y = if i == 1 { -hc - 0.09 } else { -h0 - 0.08 };
        lines.push(circle([*x, y], 0.065, 9, 0.6));
    }
    for x in [-0.3f32, 0.0, 0.3] {
        lines.push(closed(&[[x, -0.16], [x + 0.05, -0.1], [x, -0.04], [x - 0.05, -0.1]], 0.5));
    }
    hatch(r, 0.12, -0.7, 0.46, -0.24, 3, &mut lines);
    lines.extend(ground(-0.5, 0.5, 0.0));
    vec![Part { fill, lines }]
}

fn banner(r: &mut Rng) -> Vec<Part> {
    let top = -r.range(1.15, 1.3);
    let fl = r.range(0.8, 0.95);
    let fh = r.range(0.42, 0.5);
    let flag: Vec<P> = vec![
        [0.03, top + 0.04],
        wob(r, [fl * 0.5, top + 0.0], 0.02),
        wob(r, [fl, top + 0.05], 0.015),
        wob(r, [fl * 0.78, top + 0.04 + fh * 0.5], 0.015),
        wob(r, [fl, top + 0.04 + fh], 0.015),
        wob(r, [fl * 0.5, top + 0.04 + fh - 0.05], 0.02),
        [0.03, top + 0.04 + fh],
    ];
    let mut lines = vec![closed(&flag, r.range(0.9, 1.05))];
    hatch(r, fl * 0.3, top + 0.08, fl * 0.7, top + fh * 0.9, 3, &mut lines);
    lines.push(circle([0.0, top - 0.05], 0.05, 8, 0.7));
    let pole = Part {
        fill: Vec::new(),
        lines: vec![seg([0.0, 0.0], [0.0, top], 1.0)],
    };
    let flag_part = Part { fill: flag, lines };
    // Montículo en la base.
    let mound: Vec<P> = vec![[-0.34, 0.0], [-0.18, -0.07], [0.0, -0.1], [0.18, -0.07], [0.34, 0.0]];
    let mut mlines = vec![Line { pts: mound.clone(), w: 0.8 }];
    mlines.extend(ground(-0.34, 0.34, 0.0));
    let mfill = mound;
    vec![pole, Part { fill: mfill, lines: mlines }, flag_part]
}

fn skull(r: &mut Rng) -> Vec<Part> {
    let mut parts = Vec::new();
    // Huesos cruzados, detrás.
    let mut bones = Vec::new();
    for side in [-1.0f32, 1.0] {
        let a = [-0.5 * side, 0.0 + 0.02];
        let b = [0.5 * side, 0.2];
        bones.push(seg(a, b, 1.2));
        for e in [a, b] {
            bones.push(circle([e[0] - 0.03, e[1] - 0.04], 0.055, 8, 0.6));
            bones.push(circle([e[0] + 0.03, e[1] + 0.04], 0.055, 8, 0.6));
        }
    }
    parts.push(Part { fill: Vec::new(), lines: bones });
    // Cráneo.
    let (cy, rx, ry) = (-0.62f32, r.range(0.34, 0.39), r.range(0.36, 0.4));
    let mut outline: Vec<P> = (0..=14)
        .map(|i| {
            let th = PI - PI * i as f32 / 14.0;
            [rx * th.cos(), cy - ry * th.sin()]
        })
        .collect();
    outline.extend_from_slice(&[[rx * 0.82, cy + 0.2], [0.22, -0.2], [0.14, -0.13], [-0.14, -0.13], [-0.22, -0.2], [-rx * 0.82, cy + 0.2]]);
    let fill = outline.clone();
    let mut lines = vec![closed(&outline, r.range(0.95, 1.1))];
    for x in [-0.15f32, 0.15] {
        lines.push(circle([x, cy + 0.02], 0.1, 10, 0.7));
        lines.push(circle([x, cy + 0.03], 0.055, 8, 0.8));
    }
    lines.push(closed(&[[0.0, cy + 0.2], [-0.05, cy + 0.3], [0.05, cy + 0.3]], 0.6));
    for x in [-0.08f32, 0.0, 0.08] {
        lines.push(seg([x, -0.24], [x, -0.14], 0.5));
    }
    lines.push(seg([-0.13, -0.24], [0.13, -0.24], 0.5));
    hatch(r, 0.2, cy - 0.3, rx * 0.95, cy + 0.12, 3, &mut lines);
    parts.push(Part { fill, lines });
    parts
}

fn ship(r: &mut Rng) -> Vec<Part> {
    let mut parts = Vec::new();
    // Mástil y jarcia.
    let mast = -r.range(1.35, 1.5);
    parts.push(Part {
        fill: Vec::new(),
        lines: vec![
            seg([0.0, -0.3], [0.0, mast], 1.0),
            seg([0.0, mast + 0.05], [0.84, -0.38], 0.4),
            seg([0.0, mast + 0.05], [-0.8, -0.34], 0.4),
            closed(&[[0.0, mast], [0.3, mast + 0.08], [0.0, mast + 0.16]], 0.6),
        ],
    });
    // Vela mayor y vela de gavia.
    let sway = r.range(0.04, 0.09);
    let main_sail: Vec<P> = vec![
        [-0.5, -1.12],
        [0.5, -1.12],
        wob(r, [0.46 + sway, -0.82], 0.01),
        [0.44, -0.54],
        wob(r, [0.0, -0.5 + sway], 0.01),
        [-0.44, -0.54],
        wob(r, [-0.46 + sway, -0.82], 0.01),
    ];
    let mut lines = vec![closed(&main_sail, r.range(0.9, 1.05))];
    hatch(r, 0.0, -1.06, 0.42, -0.58, 4, &mut lines);
    parts.push(Part { fill: main_sail, lines });
    let top_sail: Vec<P> = vec![[-0.3, mast + 0.2], [0.3, mast + 0.2], [0.27 + sway, -1.28], [-0.27 + sway, -1.28]];
    let mut lines = vec![closed(&top_sail, 0.9)];
    hatch(r, 0.0, mast + 0.24, 0.26, -1.3, 2, &mut lines);
    parts.push(Part { fill: top_sail, lines });
    // Casco y castillo de popa.
    let hull: Vec<P> = vec![
        [-0.8, -0.34],
        wob(r, [-0.62, -0.1], 0.01),
        [-0.35, 0.0],
        [0.4, 0.0],
        wob(r, [0.7, -0.12], 0.01),
        [0.86, -0.4],
        [0.0, -0.3],
    ];
    let fill = hull.clone();
    let mut lines = vec![closed(&hull, r.range(0.95, 1.1))];
    lines.push(seg([-0.58, -0.14], [0.62, -0.14], 0.45));
    lines.push(seg([-0.72, -0.24], [0.76, -0.25], 0.45));
    lines.push(closed(&[[-0.8, -0.34], [-0.8, -0.52], [-0.5, -0.52], [-0.5, -0.31]], 0.8));
    hatch(r, 0.2, -0.3, 0.7, -0.02, 4, &mut lines);
    parts.push(Part { fill, lines });
    // Olas bajo el casco.
    let mut waves = Vec::new();
    for (i, x) in [-0.85f32, -0.2, 0.45].iter().enumerate() {
        let y = 0.08 + 0.02 * (i % 2) as f32;
        waves.push(Line {
            pts: vec![[*x, y], [x + 0.14, y - 0.035], [x + 0.28, y], [x + 0.42, y - 0.035]],
            w: 0.55,
        });
    }
    parts.push(Part { fill: Vec::new(), lines: waves });
    parts
}

fn flank(r: &mut Rng, a: P, b: P, jit: f32) -> Vec<P> {
    let n = norm([-(b[1] - a[1]), b[0] - a[0]]);
    let mut pts = vec![a];
    for k in 1..3 {
        let t = k as f32 / 3.0 + r.range(-0.06, 0.06);
        let p = lerp(a, b, t);
        let j = r.range(-jit, jit);
        pts.push([p[0] + n[0] * j, p[1] + n[1] * j]);
    }
    pts.push(b);
    pts
}

fn mountain(r: &mut Rng) -> Vec<Part> {
    let v = r.f();
    let extra = if v < 0.55 { 0 } else if v < 0.88 { 1 } else { 2 };
    let mut parts = Vec::new();
    let first_side = if r.f() < 0.5 { -1.0 } else { 1.0 };
    for i in 0..extra {
        let side = if i == 0 { first_side } else { -first_side };
        let dx = side * r.range(0.45, 0.75);
        let sc = r.range(0.55, 0.75);
        let dy = -r.range(0.04, 0.12);
        parts.push(peak(r, dx, dy, sc));
    }
    parts.push(peak(r, 0.0, 0.0, 1.0));
    parts
}

fn peak(r: &mut Rng, ox: f32, oy: f32, sc: f32) -> Part {
    let h = r.range(0.95, 1.3) * sc;
    let hw = r.range(0.6, 0.85) * sc;
    let ax = ox + r.range(-0.12, 0.12) * sc;
    let apex = [ax, oy - h];
    let bl = [ox - hw, oy];
    let br = [ox + hw, oy];
    let left = flank(r, bl, apex, 0.05 * sc);
    let right = flank(r, apex, br, 0.05 * sc);
    let mut outline = left;
    outline.extend_from_slice(&right[1..]);
    let mut fill = outline.clone();
    fill.push([br[0], oy + 0.05 * sc]);
    fill.push([bl[0], oy + 0.05 * sc]);

    let mut lines = vec![Line {
        pts: outline,
        w: r.range(0.9, 1.1),
    }];

    // Lomo: separa la cara iluminada de la cara en sombra.
    let sp_end = [ax + hw * r.range(0.12, 0.3), oy - h * r.range(0.22, 0.4)];
    let sp_mid = [
        (ax + sp_end[0]) * 0.5 + r.range(-0.03, 0.03) * sc,
        (apex[1] + sp_end[1]) * 0.5,
    ];
    lines.push(Line {
        pts: vec![[ax, apex[1] + 0.04 * sc], sp_mid, sp_end],
        w: 0.7,
    });

    // Sombreado: trazos paralelos al flanco izquierdo, en la cara derecha.
    let d = norm([bl[0] - apex[0], bl[1] - apex[1]]);
    let n = 4 + (r.f() * 3.5 * sc.max(0.6)) as usize;
    for j in 0..n {
        let t = 0.14 + 0.78 * (j as f32 + 0.5) / n as f32 + r.range(-0.03, 0.03);
        let p = lerp(apex, br, t);
        let p = [p[0] - 0.035 * sc, p[1] + 0.01 * sc];
        // x del lomo a esa altura
        let spine_x = if p[1] <= sp_end[1] {
            let u = ((p[1] - apex[1]) / (sp_end[1] - apex[1]).max(1e-4)).clamp(0.0, 1.0);
            ax + (sp_end[0] - ax) * u
        } else {
            sp_end[0] - 0.1 * sc
        };
        let gap = (p[0] - spine_x).max(0.05 * sc);
        let mut len = gap * r.range(0.55, 0.9) / d[0].abs().max(0.2);
        let max_y = oy - 0.03 * sc;
        if p[1] + d[1] * len > max_y {
            len = ((max_y - p[1]) / d[1].max(1e-3)).max(0.0);
        }
        if len > 0.04 * sc {
            lines.push(Line {
                pts: vec![p, [p[0] + d[0] * len, p[1] + d[1] * len]],
                w: 0.6,
            });
        }
    }

    // Trazos de suelo en la base abierta.
    lines.push(Line {
        pts: vec![[bl[0] - 0.22 * sc, oy], [bl[0] + 0.08 * sc, oy + 0.01 * sc]],
        w: 0.65,
    });
    lines.push(Line {
        pts: vec![[br[0] - 0.06 * sc, oy], [br[0] + 0.24 * sc, oy + 0.01 * sc]],
        w: 0.65,
    });
    if r.f() < 0.5 {
        let x = ox + r.range(0.1, 0.4) * hw;
        lines.push(Line {
            pts: vec![[x, oy + 0.07 * sc], [x + 0.22 * sc, oy + 0.07 * sc]],
            w: 0.5,
        });
    }
    Part { fill, lines }
}

fn hill(r: &mut Rng) -> Part {
    let hw = r.range(0.8, 1.1);
    let h = r.range(0.32, 0.5);
    let pk = r.range(-0.2, 0.2);
    let curve = |u: f32| -> f32 {
        let uu = if u < pk { (u - pk) / (1.0 + pk) } else { (u - pk) / (1.0 - pk) };
        -h * (1.0 - uu * uu).max(0.0).powf(0.7)
    };
    let n = 12;
    let mut outline = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let u = i as f32 / n as f32 * 2.0 - 1.0;
        let jit = if i == 0 || i == n { 0.0 } else { r.range(-0.015, 0.015) };
        outline.push([u * hw, curve(u) + jit]);
    }
    let mut fill = outline.clone();
    fill.push([hw, 0.05]);
    fill.push([-hw, 0.05]);
    let mut lines = vec![Line {
        pts: outline,
        w: r.range(0.9, 1.1),
    }];
    let d = norm([-0.55, 1.0]);
    let m = 2 + (r.f() * 2.5) as usize;
    for j in 0..m {
        let u = pk + (1.0 - pk) * (0.18 + 0.6 * (j as f32 + 0.5) / m as f32);
        let y = curve(u);
        let p = [u * hw - 0.03, y + 0.05];
        let len = ((-y) * r.range(0.45, 0.7) / d[1]).max(0.0);
        if len > 0.05 {
            lines.push(Line {
                pts: vec![p, [p[0] + d[0] * len, p[1] + d[1] * len]],
                w: 0.6,
            });
        }
    }
    lines.push(Line {
        pts: vec![[-hw - 0.18, 0.0], [-hw + 0.12, 0.01]],
        w: 0.6,
    });
    lines.push(Line {
        pts: vec![[hw - 0.1, 0.0], [hw + 0.2, 0.01]],
        w: 0.6,
    });
    Part { fill, lines }
}

fn tree(r: &mut Rng) -> Part {
    if r.f() < 0.3 {
        conifer(r)
    } else {
        round_tree(r)
    }
}

fn round_tree(r: &mut Rng) -> Part {
    let rr = r.range(0.3, 0.38);
    let c = [r.range(-0.03, 0.03), -(0.26 + rr)];
    let bumps = 5.0 + (r.f() * 3.0).floor();
    let phi = r.range(0.0, TAU);
    let mut pts = Vec::with_capacity(25);
    for i in 0..24 {
        let th = TAU * i as f32 / 24.0;
        let rad = rr * (0.9 + 0.14 * (bumps * th * 0.5 + phi).sin().abs());
        pts.push([c[0] + rad * th.cos(), c[1] + rad * th.sin() * 0.95]);
    }
    let fill = pts.clone();
    let mut outline = pts;
    outline.push(outline[0]);
    let mut lines = vec![
        Line {
            pts: outline,
            w: r.range(0.9, 1.1),
        },
        Line {
            pts: vec![[c[0], c[1] + rr * 0.88], [c[0] * 0.5, 0.0]],
            w: 0.85,
        },
    ];
    // Sombra: arco en la parte inferior derecha de la copa.
    let ar = rr * r.range(0.55, 0.68);
    let arc: Vec<P> = (0..5)
        .map(|i| {
            let th = 0.1 + 1.1 * i as f32 / 4.0;
            [c[0] + ar * th.cos(), c[1] + ar * th.sin()]
        })
        .collect();
    lines.push(Line { pts: arc, w: 0.55 });
    if r.f() < 0.5 {
        lines.push(Line {
            pts: vec![[-0.14, 0.0], [0.16, 0.01]],
            w: 0.55,
        });
    }
    Part { fill, lines }
}

fn conifer(r: &mut Rng) -> Part {
    let apex = [r.range(-0.02, 0.02), -r.range(1.0, 1.15)];
    let base_y = -0.22;
    let hw = r.range(0.26, 0.34);
    let mut left = vec![apex];
    let mut ys = Vec::new();
    for i in 1..=3 {
        let f = i as f32 / 3.0;
        let y = apex[1] + (base_y - apex[1]) * f;
        let w = hw * (0.45 + 0.55 * f);
        ys.push((y, w));
        left.push([-w, y]);
        if i < 3 {
            left.push([-w * 0.5, y - 0.02]);
        }
    }
    let right: Vec<P> = left[1..]
        .iter()
        .rev()
        .map(|p| [-p[0] + r.range(-0.015, 0.015), p[1]])
        .collect();
    let mut fill = left.clone();
    fill.extend_from_slice(&right);
    let mut outline = fill.clone();
    outline.push(apex);
    let mut lines = vec![
        Line {
            pts: outline,
            w: r.range(0.9, 1.1),
        },
        Line {
            pts: vec![[0.0, base_y], [0.0, 0.0]],
            w: 0.85,
        },
    ];
    for &(y, w) in &ys[1..] {
        lines.push(Line {
            pts: vec![[0.05, y - 0.06], [w * 0.62, y - 0.015]],
            w: 0.55,
        });
    }
    Part { fill, lines }
}

// ------------------------------------------------------------ raster

/// Píxeles tocados por un sello: `(x0, y0, x1, y1)` exclusivo.
pub type Bbox = (usize, usize, usize, usize);

fn bbox_union(a: Option<Bbox>, b: Bbox) -> Option<Bbox> {
    Some(match a {
        None => b,
        Some(a) => (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)),
    })
}

fn clamp_box(x0: f32, y0: f32, x1: f32, y1: f32, w: usize, h: usize) -> Option<Bbox> {
    let bx0 = x0.floor().max(0.0) as usize;
    let by0 = y0.floor().max(0.0) as usize;
    let bx1 = (x1.ceil().max(0.0) as usize).min(w);
    let by1 = (y1.ceil().max(0.0) as usize).min(h);
    (bx0 < bx1 && by0 < by1).then_some((bx0, by0, bx1, by1))
}

/// Rellena el polígono copiando el pergamino limpio (`under`) sobre `out`.
fn fill_poly(poly: &[P], under: &[[f32; 4]], out: &mut [[f32; 4]], w: usize, h: usize) -> Option<Bbox> {
    if poly.len() < 3 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for p in poly {
        x0 = x0.min(p[0]);
        y0 = y0.min(p[1]);
        x1 = x1.max(p[0]);
        y1 = y1.max(p[1]);
    }
    let bb = clamp_box(x0, y0, x1, y1, w, h)?;
    let mut xs: Vec<f32> = Vec::with_capacity(8);
    for y in bb.1..bb.3 {
        let yc = y as f32 + 0.5;
        xs.clear();
        for k in 0..poly.len() {
            let a = poly[k];
            let b = poly[(k + 1) % poly.len()];
            if (a[1] <= yc) != (b[1] <= yc) {
                xs.push(a[0] + (yc - a[1]) * (b[0] - a[0]) / (b[1] - a[1]));
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        for pair in xs.chunks(2) {
            if pair.len() < 2 {
                break;
            }
            let xa = (pair[0] - 0.5).ceil().max(0.0) as usize;
            let xb = ((pair[1] - 0.5).floor() + 1.0).max(0.0) as usize;
            for x in xa..xb.min(w) {
                let i = y * w + x;
                out[i] = under[i];
            }
        }
    }
    Some(bb)
}

fn seg_cov(a: P, b: P, wd: f32, cov: &mut [f32], bb: Bbox) {
    let bw = bb.2 - bb.0;
    let r = wd * 0.5 + 1.0;
    let Some(sb) = clamp_box(
        a[0].min(b[0]) - r,
        a[1].min(b[1]) - r,
        a[0].max(b[0]) + r,
        a[1].max(b[1]) + r,
        bb.2,
        bb.3,
    ) else {
        return;
    };
    let ab = [b[0] - a[0], b[1] - a[1]];
    let l2 = (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-6);
    let peak = wd.min(1.0);
    for y in sb.1.max(bb.1)..sb.3 {
        for x in sb.0.max(bb.0)..sb.2 {
            let pc = [x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]];
            let t = ((pc[0] * ab[0] + pc[1] * ab[1]) / l2).clamp(0.0, 1.0);
            let dx = pc[0] - ab[0] * t;
            let dy = pc[1] - ab[1] * t;
            let d = (dx * dx + dy * dy).sqrt();
            let c = ((wd.max(1.0) * 0.5 + 0.5 - d).clamp(0.0, 1.0)) * peak.max(0.55);
            let i = (y - bb.1) * bw + (x - bb.0);
            if c > cov[i] {
                cov[i] = c;
            }
        }
    }
}

/// Caja de píxeles (conservadora) que puede tocar un sello: `(x0, y0, x1, y1)`.
/// La geometría de todos los sellos cabe en ±2.8 unidades de ancho, 3.4 hacia
/// arriba y 1.0 hacia abajo (más el grosor del trazo).
pub fn pixel_extent(st: &InkStamp, w: usize, h: usize, lw: f32) -> (f32, f32, f32, f32) {
    let s = st.size * w as f32;
    let (ax, ay) = (st.x * w as f32, st.y * h as f32);
    let pad = lw * 3.0 + 4.0;
    (ax - 2.8 * s - pad, ay - 3.4 * s - pad, ax + 2.8 * s + pad, ay + 1.0 * s + pad)
}

/// Lo mismo en coordenadas normalizadas (0..1) del mapa; `aspect` = ancho/alto.
pub fn norm_extent(st: &InkStamp, aspect: f32) -> (f32, f32, f32, f32) {
    let ya = st.size * aspect;
    let pad = 0.012;
    (
        st.x - 2.8 * st.size - pad,
        st.y - 3.4 * ya - pad,
        st.x + 2.8 * st.size + pad,
        st.y + 1.0 * ya + pad,
    )
}

/// Dibuja un sello en `out` (píxeles del render). `lw` es el grosor base
/// del trazo en píxeles. Devuelve la caja de píxeles tocados.
pub fn rasterize(
    st: &InkStamp,
    w: usize,
    h: usize,
    lw: f32,
    under: &[[f32; 4]],
    out: &mut [[f32; 4]],
    ink: [f32; 3],
) -> Option<Bbox> {
    rasterize_win(st, w, h, (0, 0, w, h), lw, under, out, ink)
}

/// Como [`rasterize`], pero `under` y `out` son solo la ventana `win` del
/// render (`(x0, y0, x1, y1)` exclusivo, índices locales a la ventana). El
/// resultado en cada píxel es idéntico al de dibujar sobre la imagen completa.
#[allow(clippy::too_many_arguments)]
pub fn rasterize_win(
    st: &InkStamp,
    w: usize,
    h: usize,
    win: Bbox,
    lw: f32,
    under: &[[f32; 4]],
    out: &mut [[f32; 4]],
    ink: [f32; 3],
) -> Option<Bbox> {
    let s = st.size * w as f32;
    if !(s > 0.5) {
        return None;
    }
    let (ww, wh) = (win.2 - win.0, win.3 - win.1);
    let ax = st.x * w as f32 - win.0 as f32;
    let ay = st.y * h as f32 - win.1 as f32;
    let tr = |p: &P| [ax + p[0] * s, ay + p[1] * s];
    let mut touched = None;
    for part in geometry(st) {
        let poly: Vec<P> = part.fill.iter().map(tr).collect();
        if let Some(bb) = fill_poly(&poly, under, out, ww, wh) {
            touched = bbox_union(touched, bb);
        }
        let lines: Vec<(Vec<P>, f32)> = part
            .lines
            .iter()
            .map(|l| (l.pts.iter().map(tr).collect(), l.w * lw))
            .collect();
        let (mut x0, mut y0, mut x1, mut y1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
        let mut maxw = 0.0f32;
        for (pts, wd) in &lines {
            maxw = maxw.max(*wd);
            for p in pts {
                x0 = x0.min(p[0]);
                y0 = y0.min(p[1]);
                x1 = x1.max(p[0]);
                y1 = y1.max(p[1]);
            }
        }
        let pad = maxw * 0.5 + 2.0;
        let Some(bb) = clamp_box(x0 - pad, y0 - pad, x1 + pad, y1 + pad, ww, wh) else {
            continue;
        };
        let bw = bb.2 - bb.0;
        let mut cov = vec![0.0f32; bw * (bb.3 - bb.1)];
        for (pts, wd) in &lines {
            let segs = pts.len().saturating_sub(1);
            for j in 0..segs {
                let t = (j as f32 + 0.5) / segs as f32;
                let taper = if segs > 1 { 0.72 + 0.28 * (PI * t).sin() } else { 1.0 };
                seg_cov(pts[j], pts[j + 1], wd * taper, &mut cov, bb);
            }
        }
        for y in bb.1..bb.3 {
            for x in bb.0..bb.2 {
                let c = cov[(y - bb.1) * bw + (x - bb.0)];
                if c > 0.0 {
                    let o = &mut out[y * ww + x];
                    let a = c * 0.94;
                    o[0] += (ink[0] - o[0]) * a;
                    o[1] += (ink[1] - o[1]) * a;
                    o[2] += (ink[2] - o[2]) * a;
                }
            }
        }
        touched = bbox_union(touched, bb);
    }
    touched
}

#[cfg(test)]
mod tests {
    use super::*;

    fn st(kind: InkKind, seed: u32) -> InkStamp {
        InkStamp {
            kind,
            x: 0.5,
            y: 0.6,
            size: 0.05,
            seed,
        }
    }

    #[test]
    fn stamp_geometry_is_deterministic_and_seeded() {
        for kind in InkKind::ALL {
            let a = geometry(&st(kind, 7));
            assert_eq!(a, geometry(&st(kind, 7)));
            assert!(a.iter().any(|p| p.fill.len() >= 3), "{kind:?} sin relleno");
            assert!(a.iter().all(|p| p.fill.len() >= 3 || !p.lines.is_empty()));
            let differs = (8..16).any(|s| geometry(&st(kind, s)) != a);
            assert!(differs);
        }
    }

    #[test]
    fn rasterize_draws_ink_and_occludes() {
        let (w, h) = (120usize, 90usize);
        let under = vec![[200.0f32, 180.0, 140.0, 0.0]; w * h];
        let mut out = under.clone();
        // Algo "detrás" que el relleno debe tapar.
        for p in out.iter_mut() {
            p[0] = 10.0;
        }
        let mut s = st(InkKind::Mountain, 3);
        s.size = 0.2;
        let bb = rasterize(&s, w, h, 1.0, &under, &mut out, [40.0, 30.0, 20.0]).expect("bbox");
        assert!(bb.0 < bb.2 && bb.1 < bb.3);
        let inked = out.iter().filter(|p| p[1] < 120.0).count();
        assert!(inked > 20);
        let restored = out.iter().filter(|p| p[0] > 100.0).count();
        assert!(restored > 50);
    }

    #[test]
    fn windowed_raster_matches_full() {
        let (w, h) = (200usize, 150usize);
        let under = vec![[200.0f32, 180.0, 140.0, 0.0]; w * h];
        for kind in InkKind::ALL {
            let mut s = st(kind, 5);
            s.size = 0.12;
            s.x = 0.45;
            s.y = 0.7;
            let mut full = under.clone();
            rasterize(&s, w, h, 1.2, &under, &mut full, [40.0, 30.0, 20.0]);
            let win = (50usize, 40usize, 150usize, 120usize);
            let (ww, wh) = (win.2 - win.0, win.3 - win.1);
            let mut u = Vec::new();
            for y in win.1..win.3 {
                u.extend_from_slice(&under[y * w + win.0..y * w + win.2]);
            }
            let mut o = u.clone();
            rasterize_win(&s, w, h, win, 1.2, &u, &mut o, [40.0, 30.0, 20.0]);
            for y in 0..wh {
                for x in 0..ww {
                    let (a, b) = (o[y * ww + x], full[(y + win.1) * w + x + win.0]);
                    for c in 0..4 {
                        assert!((a[c] - b[c]).abs() < 0.05, "{kind:?} {a:?} {b:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn geometry_fits_in_declared_extent() {
        for kind in InkKind::ALL {
            for seed in 0..12 {
                let s = st(kind, seed);
                for part in geometry(&s) {
                    for p in part.fill.iter().chain(part.lines.iter().flat_map(|l| l.pts.iter())) {
                        assert!(p[0].abs() <= 2.8 && p[1] >= -3.4 && p[1] <= 1.0, "{kind:?} {p:?}");
                    }
                }
            }
        }
    }
}
