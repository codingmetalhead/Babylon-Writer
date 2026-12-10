//! Render de pergamino antiguo para el mapa: costa fractal, tinta, ondas,
//! grunge y viñeta, y encima los sellos de tinta. Todo determinista (semilla
//! guardada en el `.novel`).
//!
//! Siempre se renderiza a resolución completa. Para editar sin bajar la
//! calidad, [`LiveMap`] conserva las capas intermedias y, cuando el pincel o
//! los sellos cambian una zona, recalcula solo ese rectángulo (más el margen
//! que alcanzan el ruido, el contorno y las ondas) sobre la imagen existente.

use crate::cartography::{CartographyMap, CellRect, InkStamp, NormRect, LAND_LEVEL};
use eframe::egui::{Color32, ColorImage};
use std::sync::{Arc, Mutex};

/// Píxeles de render por celda del mapa.
pub(crate) const SCALE: f32 = 3.0;
const OCTAVES: u32 = 5;

const LAND: [f32; 3] = [205.0, 177.0, 135.0];
const LAND_SHADE: [f32; 3] = [150.0, 112.0, 74.0];
const SEA: [f32; 3] = [152.0, 114.0, 73.0];
const SEA_HALO: [f32; 3] = [112.0, 80.0, 48.0];
const INK: [f32; 3] = [50.0, 34.0, 21.0];
const RIPPLE: [f32; 3] = [72.0, 52.0, 34.0];
const VIG: [f32; 3] = [30.0, 18.0, 9.0];
const RIPPLE_OPACITY: [f32; 4] = [0.50, 0.36, 0.24, 0.15];
/// Tinta de los sellos (marrón casi negro).
const STAMP_INK: [f32; 3] = [52.0, 36.0, 23.0];
/// Islas y lagos generados por el ruido por debajo de esta fracción del
/// área del mapa se eliminan (evita el "polvo" alrededor de la costa).
pub(crate) const MIN_AREA: f32 = 0.0015;
/// Mínimo para lo que dibujó la persona a mano (pinceladas pequeñas).
pub(crate) const MIN_CORE_AREA: f32 = 0.0003;
const DISP: f32 = 5.5;

// ---------------------------------------------------------------- ruido

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    smooth(((x - a) / (b - a)).clamp(0.0, 1.0))
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2d)
        ^ (y as u32).wrapping_mul(0x1656_67b1)
        ^ seed.wrapping_mul(0x9e37_79b1);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    (h & 0x00ff_ffff) as f32 / 16_777_215.0
}

fn vnoise(x: f32, y: f32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let xf = smooth(x - x.floor());
    let yf = smooth(y - y.floor());
    let a = hash(xi, yi, seed);
    let b = hash(xi + 1, yi, seed);
    let c = hash(xi, yi + 1, seed);
    let d = hash(xi + 1, yi + 1, seed);
    let top = a + (b - a) * xf;
    let bottom = c + (d - c) * xf;
    top + (bottom - top) * yf
}

fn fbm(x: f32, y: f32, seed: u32, octaves: u32, gain: f32) -> f32 {
    let mut sum = 0.0;
    let mut amp = 1.0;
    let mut norm = 0.0;
    let mut f = 1.0;
    for k in 0..octaves {
        let o = k as f32;
        sum += vnoise(x * f + o * 31.7, y * f + o * 47.3, seed.wrapping_add(k.wrapping_mul(977))) * amp;
        norm += amp;
        amp *= gain;
        f *= 2.07;
    }
    sum / norm
}

// ------------------------------------------------------------ utilidades

fn par_rows<T: Send, F: Fn(usize, &mut [T]) + Sync>(buf: &mut [T], row_len: usize, f: F) {
    let rows = buf.len() / row_len.max(1);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let threads = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
            .min(8)
            .min(rows.max(1));
        if threads > 1 && rows >= 16 {
            let per = rows.div_ceil(threads);
            std::thread::scope(|s| {
                for (ci, chunk) in buf.chunks_mut(per * row_len).enumerate() {
                    let f = &f;
                    s.spawn(move || {
                        for (ri, row) in chunk.chunks_mut(row_len).enumerate() {
                            f(ci * per + ri, row);
                        }
                    });
                }
            });
            return;
        }
    }
    for (y, row) in buf.chunks_mut(row_len.max(1)).enumerate() {
        f(y, row);
    }
}

fn sample(g: &[f32], w: usize, h: usize, x: f32, y: f32) -> f32 {
    let x = x.clamp(0.0, (w - 1) as f32);
    let y = y.clamp(0.0, (h - 1) as f32);
    let x0 = x.floor() as usize;
    let y0 = y.floor() as usize;
    let x1 = (x0 + 1).min(w - 1);
    let y1 = (y0 + 1).min(h - 1);
    let fx = smooth(x - x0 as f32);
    let fy = smooth(y - y0 as f32);
    let a = g[y0 * w + x0];
    let b = g[y0 * w + x1];
    let c = g[y1 * w + x0];
    let d = g[y1 * w + x1];
    let top = a + (b - a) * fx;
    let bot = c + (d - c) * fx;
    top + (bot - top) * fy
}

fn blur_line(line: &mut [f32], tmp: &mut [f32], r: usize) {
    let n = line.len();
    let ni = n as isize;
    let ri = r as isize;
    let idx = |i: isize| i.clamp(0, ni - 1) as usize;
    let inv = 1.0 / (2 * r + 1) as f32;
    let mut sum = 0.0f32;
    for i in -ri..=ri {
        sum += line[idx(i)];
    }
    for i in 0..ni {
        tmp[i as usize] = sum * inv;
        sum += line[idx(i + ri + 1)] - line[idx(i - ri)];
    }
    line.copy_from_slice(&tmp[..n]);
}

fn box_blur(g: &mut [f32], w: usize, h: usize, r: usize, passes: usize) {
    let mut tmp = vec![0.0f32; w.max(h)];
    let mut col = vec![0.0f32; h];
    for _ in 0..passes {
        for y in 0..h {
            blur_line(&mut g[y * w..(y + 1) * w], &mut tmp, r);
        }
        for x in 0..w {
            for y in 0..h {
                col[y] = g[y * w + x];
            }
            blur_line(&mut col, &mut tmp, r);
            for y in 0..h {
                g[y * w + x] = col[y];
            }
        }
    }
}

/// Transformada de distancia euclídea 1D (Felzenszwalb), valores al cuadrado.
fn edt_1d(f: &[f32], d: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in 1..n {
        let s = loop {
            let p = v[k];
            let s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32))
                / (2.0 * (q as f32 - p as f32));
            if s <= z[k] {
                k -= 1;
            } else {
                break s;
            }
        };
        k += 1;
        v[k] = q;
        z[k] = s;
        z[k + 1] = f32::INFINITY;
    }
    k = 0;
    for q in 0..n {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let p = v[k];
        let dq = q as f32 - p as f32;
        d[q] = dq * dq + f[p];
    }
}

/// Distancia (en píxeles) de cada celda al píxel `feat` más cercano.
fn edt(feat: &[bool], w: usize, h: usize) -> Vec<f32> {
    let big = 1e9f32;
    let mut g = vec![0.0f32; w * h];
    par_rows(&mut g, w, |y, row| {
        let f: Vec<f32> = (0..w).map(|x| if feat[y * w + x] { 0.0 } else { big }).collect();
        let mut v = vec![0usize; w];
        let mut z = vec![0.0f32; w + 1];
        edt_1d(&f, row, &mut v, &mut z);
    });
    let mut t = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            t[x * h + y] = g[y * w + x];
        }
    }
    let mut o = vec![0.0f32; w * h];
    par_rows(&mut o, h, |x, row| {
        let f = &t[x * h..(x + 1) * h];
        let mut v = vec![0usize; h];
        let mut z = vec![0.0f32; h + 1];
        edt_1d(f, row, &mut v, &mut z);
    });
    let mut out = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            out[y * w + x] = o[x * h + y].sqrt();
        }
    }
    out
}

// ------------------------------------------------------------- pergamino

type Parch = Arc<Vec<[f32; 3]>>;
type ParchKey = (usize, usize, u32);
static PARCH: Mutex<Option<(ParchKey, Parch)>> = Mutex::new(None);

/// Textura de pergamino (brillo, calidez, ruido de borde). Solo depende del
/// tamaño y la semilla, así que se cachea entre regeneraciones.
fn parchment(ow: usize, oh: usize, s: f32, seed: u32) -> Parch {
    let key = (ow, oh, seed);
    {
        let guard = PARCH.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((k, p)) = guard.as_ref() {
            if *k == key {
                return p.clone();
            }
        }
    }
    let mut data = vec![[1.0f32, 0.0, 0.5]; ow * oh];
    par_rows(&mut data, ow, |y, row| {
        let cy = (y as f32 + 0.5) / s;
        for (x, out) in row.iter_mut().enumerate() {
            let cx = (x as f32 + 0.5) / s;
            let low = fbm(cx * 0.018, cy * 0.018, seed.wrapping_add(301), 4, 0.55);
            let mid = fbm(cx * 0.07, cy * 0.07, seed.wrapping_add(313), 3, 0.5);
            let blot = (low - 0.5) * 0.30 + (mid - 0.5) * 0.07;
            let st = fbm(cx * 0.028 + 9.0, cy * 0.028, seed.wrapping_add(331), 3, 0.5);
            let stain = smoothstep(0.58, 0.66, st);
            let ring = (1.0 - ((st - 0.62).abs() * 30.0).min(1.0)) * 0.5;
            let fib = vnoise(cx * 1.2, cy * 0.07, seed.wrapping_add(341)) - 0.5;
            let fib2 = vnoise(cx * 0.08, cy * 1.1, seed.wrapping_add(347)) - 0.5;
            let grain = hash(x as i32, y as i32, seed.wrapping_add(353)) - 0.5;
            // Manchas suaves y sin puntos oscuros: nada que se lea como suciedad.
            let l = 1.0 + blot - 0.06 * stain - 0.035 * ring + (fib + fib2) * 0.04 + grain * 0.022;
            let warm = (low - 0.5) * 1.5 + stain * 0.8;
            let edge = fbm(cx * 0.05, cy * 0.05, seed.wrapping_add(361), 3, 0.5);
            *out = [l.clamp(0.78, 1.18), warm, edge];
        }
    });
    let p = Arc::new(data);
    *PARCH.lock().unwrap_or_else(|e| e.into_inner()) = Some((key, p.clone()));
    p
}

// ----------------------------------------------------------------- costa

/// Rectángulo de píxeles `(x0, y0, x1, y1)`, extremo final exclusivo.
pub(crate) type PxRect = (usize, usize, usize, usize);

fn rect_w(r: PxRect) -> usize {
    r.2 - r.0
}

fn rect_h(r: PxRect) -> usize {
    r.3 - r.1
}

fn expand(r: PxRect, m: usize, ow: usize, oh: usize) -> PxRect {
    (
        r.0.saturating_sub(m),
        r.1.saturating_sub(m),
        (r.2 + m).min(ow),
        (r.3 + m).min(oh),
    )
}

struct CoastParams {
    /// Rejilla del mapa (celdas) y tamaño de render.
    w: usize,
    h: usize,
    s: f32,
    ow: usize,
    oh: usize,
    use_isl: bool,
    amp: f32,
    gain: f32,
    warp: f32,
    oct: u32,
    seed: u32,
    thr: f32,
}

fn coast_params(map: &CartographyMap) -> CoastParams {
    let w = map.width.max(2);
    let h = map.height.max(2);
    let s = SCALE;
    let st = &map.style;
    let rough = st.roughness.clamp(0.0, 1.0);
    CoastParams {
        w,
        h,
        s,
        ow: ((w as f32 * s).round() as usize).max(2),
        oh: ((h as f32 * s).round() as usize).max(2),
        use_isl: st.islets > 0.001,
        // Rugosidad a escala grande/media (fiordos, penínsulas); poca energía
        // en las octavas altas para que la costa quede limpia a nivel de píxel.
        amp: 0.12 + 0.26 * rough,
        gain: 0.5 + 0.1 * rough,
        warp: 8.0 + 26.0 * rough,
        oct: OCTAVES,
        seed: st.seed,
        thr: 0.80 - 0.14 * st.islets.clamp(0.0, 1.0),
    }
}

/// Parte de la rejilla de celdas con su origen global, para muestrear con las
/// mismas coordenadas que la rejilla completa.
struct CellWin {
    data: Vec<f32>,
    ww: usize,
    wh: usize,
    ox: usize,
    oy: usize,
    mw: usize,
    mh: usize,
}

impl CellWin {
    fn new(cells: &[f32], mw: usize, mh: usize, x0: usize, y0: usize, x1: usize, y1: usize, f: impl Fn(f32) -> f32) -> Self {
        let (ww, wh) = (x1 - x0, y1 - y0);
        let mut data = Vec::with_capacity(ww * wh);
        for y in y0..y1 {
            for x in x0..x1 {
                data.push(f(cells[y * mw + x]));
            }
        }
        Self { data, ww, wh, ox: x0, oy: y0, mw, mh }
    }

    fn empty() -> Self {
        Self { data: Vec::new(), ww: 1, wh: 1, ox: 0, oy: 0, mw: 1, mh: 1 }
    }

    fn blur(&mut self, r: usize, passes: usize) {
        box_blur(&mut self.data, self.ww, self.wh, r, passes);
    }

    fn at(&self, gx: usize, gy: usize) -> f32 {
        let x = gx.clamp(self.ox, self.ox + self.ww - 1) - self.ox;
        let y = gy.clamp(self.oy, self.oy + self.wh - 1) - self.oy;
        self.data[y * self.ww + x]
    }

    /// Igual que `sample` sobre la rejilla completa.
    fn sample(&self, x: f32, y: f32) -> f32 {
        let x = x.clamp(0.0, (self.mw - 1) as f32);
        let y = y.clamp(0.0, (self.mh - 1) as f32);
        let x0 = x.floor() as usize;
        let y0 = y.floor() as usize;
        let x1 = (x0 + 1).min(self.mw - 1);
        let y1 = (y0 + 1).min(self.mh - 1);
        let fx = smooth(x - x0 as f32);
        let fy = smooth(y - y0 as f32);
        let a = self.at(x0, y0);
        let b = self.at(x1, y0);
        let c = self.at(x0, y1);
        let d = self.at(x1, y1);
        let top = a + (b - a) * fx;
        let bot = c + (d - c) * fx;
        top + (bot - top) * fy
    }
}

/// Campo de costa (sin el suavizado final de 1 px) sobre el rectángulo `r`.
fn coast_raw(map: &CartographyMap, p: &CoastParams, r: PxRect) -> Vec<f32> {
    let (rw, rh) = (rect_w(r), rect_h(r));
    // Celdas que hacen falta: lo que muestrea el rectángulo más el alcance de
    // los desenfoques (4×2 para la tierra, 10×3 para la cercanía de islotes).
    let sup = if p.use_isl { 32 } else { 9 };
    let cx0 = ((r.0 as f32 / p.s).floor() as usize).saturating_sub(sup + 1);
    let cy0 = ((r.1 as f32 / p.s).floor() as usize).saturating_sub(sup + 1);
    let cx1 = ((r.2 as f32 / p.s).ceil() as usize + sup + 2).min(p.w);
    let cy1 = ((r.3 as f32 / p.s).ceil() as usize + sup + 2).min(p.h);
    let zeros;
    let cells: &[f32] = if map.cells.len() == p.w * p.h {
        &map.cells
    } else {
        zeros = vec![0.0f32; p.w * p.h];
        &zeros
    };
    let mut soft = CellWin::new(cells, p.w, p.h, cx0, cy0, cx1, cy1, |c| c.clamp(0.0, 1.0));
    let mut prox = if p.use_isl {
        CellWin::new(cells, p.w, p.h, cx0, cy0, cx1, cy1, |c| smoothstep(0.35, 0.65, c.clamp(0.0, 1.0)))
    } else {
        CellWin::empty()
    };
    soft.blur(4, 2);
    if p.use_isl {
        prox.blur(10, 3);
    }

    let (s, use_isl) = (p.s, p.use_isl);
    let (amp, gain, warp, oct, seed, thr) = (p.amp, p.gain, p.warp, p.oct, p.seed, p.thr);
    let mut val = vec![0.0f32; rw * rh];
    par_rows(&mut val, rw, |yi, row| {
        let cy = ((r.1 + yi) as f32 + 0.5) / s;
        for (xi, out) in row.iter_mut().enumerate() {
            let cx = ((r.0 + xi) as f32 + 0.5) / s;
            let f = soft.sample(cx - 0.5, cy - 0.5);
            let px = if use_isl { prox.sample(cx - 0.5, cy - 0.5) } else { 0.0 };
            if (f < 0.05 && px < 0.012) || f > 0.93 {
                *out = f;
                continue;
            }
            let wx = (fbm(cx * 0.035, cy * 0.035, seed.wrapping_add(11), 2, 0.5) - 0.5) * 2.0 * warp;
            let wy = (fbm(cx * 0.035 + 7.0, cy * 0.035, seed.wrapping_add(23), 2, 0.5) - 0.5) * 2.0 * warp;
            let qx = cx + wx;
            let qy = cy + wy;
            let base = fbm(qx * 0.03, qy * 0.03, seed.wrapping_add(101), oct, gain);
            let ridge = 1.0 - (2.0 * fbm(qx * 0.05, qy * 0.05, seed.wrapping_add(211), 2, 0.45) - 1.0).abs();
            let n = 0.75 * base + 0.25 * ridge;
            let d = ((n - 0.5) * DISP * amp).clamp(-0.46, 0.46);
            let mut boost = 0.0;
            if use_isl {
                let wgt = smoothstep(0.012, 0.09, px) * (1.0 - smoothstep(0.45, 0.8, px));
                if wgt > 0.0 {
                    // Pocas islas grandes cerca de la costa, no polvo.
                    let ni = fbm(qx * 0.045 + 5.0, qy * 0.045, seed.wrapping_add(401), 3, 0.45);
                    boost = smoothstep(thr, thr + 0.05, ni) * wgt * 0.7;
                }
            }
            *out = f + d + boost;
        }
    });
    val
}

/// Campo de costa con el suavizado mínimo (quita el serrucho de píxel sin
/// perder los fiordos) sobre `r`. Es exacto: no depende de qué rectángulo se
/// pida salvo por redondeos de coma flotante.
fn coast_blurred(map: &CartographyMap, p: &CoastParams, r: PxRect) -> Vec<f32> {
    let r1 = expand(r, 1, p.ow, p.oh);
    let mut v = coast_raw(map, p, r1);
    let (w1, h1) = (rect_w(r1), rect_h(r1));
    box_blur(&mut v, w1, h1, 1, 1);
    if r1 == r {
        return v;
    }
    let (rw, rh) = (rect_w(r), rect_h(r));
    let mut out = Vec::with_capacity(rw * rh);
    for y in r.1..r.3 {
        let o = (y - r1.1) * w1 + (r.0 - r1.0);
        out.extend_from_slice(&v[o..o + rw]);
    }
    out
}

/// Campo de altura con la costa fractal ya aplicada: tierra donde
/// `valor >= LAND_LEVEL`. Devuelve `(valores, ancho, alto)` en píxeles de render.
#[allow(dead_code)]
pub fn coast_field(map: &CartographyMap) -> (Vec<f32>, usize, usize) {
    let p = coast_params(map);
    let v = coast_blurred(map, &p, (0, 0, p.ow, p.oh));
    (v, p.ow, p.oh)
}

// --------------------------------------------------------------- limpieza

/// Quita componentes conexas (4-vecinos) de `mask == target` con menos de
/// `min_area` píxeles. Si la mayoría de la componente es `core` (dibujada a
/// mano) alcanza con `min_core`. Con `keep_border`, las que tocan el borde
/// se conservan (mar abierto). Devuelve cuántas componentes quitó.
#[allow(clippy::too_many_arguments)]
pub(crate) fn filter_small(
    mask: &mut [bool],
    w: usize,
    h: usize,
    target: bool,
    min_area: usize,
    min_core: usize,
    core: &[bool],
    keep_border: bool,
) -> usize {
    filter_small_ex(mask, w, h, target, min_area, min_core, core, [keep_border; 4])
}

/// Como [`filter_small`], pero `keep` dice por cada lado (izquierda, arriba,
/// derecha, abajo) si las componentes que lo tocan se conservan.
#[allow(clippy::too_many_arguments)]
pub(crate) fn filter_small_ex(
    mask: &mut [bool],
    w: usize,
    h: usize,
    target: bool,
    min_area: usize,
    min_core: usize,
    core: &[bool],
    keep: [bool; 4],
) -> usize {
    let mut seen = vec![false; w * h];
    let mut stack = Vec::new();
    let mut comp = Vec::new();
    let mut removed = 0;
    for start in 0..w * h {
        if seen[start] || mask[start] != target {
            continue;
        }
        seen[start] = true;
        stack.push(start);
        comp.clear();
        let mut border = false;
        let mut cores = 0usize;
        while let Some(i) = stack.pop() {
            comp.push(i);
            if core.get(i).copied().unwrap_or(false) {
                cores += 1;
            }
            let x = i % w;
            let y = i / w;
            if (x == 0 && keep[0]) || (y == 0 && keep[1]) || (x + 1 == w && keep[2]) || (y + 1 == h && keep[3]) {
                border = true;
            }
            let mut nb = [usize::MAX; 4];
            if x > 0 {
                nb[0] = i - 1;
            }
            if x + 1 < w {
                nb[1] = i + 1;
            }
            if y > 0 {
                nb[2] = i - w;
            }
            if y + 1 < h {
                nb[3] = i + w;
            }
            for j in nb {
                if j != usize::MAX && !seen[j] && mask[j] == target {
                    seen[j] = true;
                    stack.push(j);
                }
            }
        }
        let area = comp.len();
        let need = if cores * 2 >= area { min_core } else { min_area };
        if area < need && !border {
            for &i in &comp {
                mask[i] = !target;
            }
            removed += 1;
        }
    }
    removed
}

/// Máscara de tierra limpia (sin islotes ni lagos diminutos) en `a`, a partir
/// de los valores `val_a` de esa zona. `land` es la máscara de toda la imagen:
/// fuera de `a` se conserva (y sirve de contexto en el borde); dentro se
/// reescribe. Con `a` = imagen completa equivale a la limpieza global.
fn clean_land_win(map: &CartographyMap, p: &CoastParams, a: PxRect, val_a: &[f32], land: &mut [bool]) {
    let (ow, oh) = (p.ow, p.oh);
    let w = expand(a, 1, ow, oh);
    let (ww, wh) = (rect_w(w), rect_h(w));
    let aw = rect_w(a);
    let mut mask = vec![false; ww * wh];
    for y in w.1..w.3 {
        for x in w.0..w.2 {
            let inside = x >= a.0 && x < a.2 && y >= a.1 && y < a.3;
            mask[(y - w.1) * ww + (x - w.0)] = if inside {
                val_a[(y - a.1) * aw + (x - a.0)] >= LAND_LEVEL
            } else {
                land[y * ow + x]
            };
        }
    }
    // Núcleo dibujado a mano: la rejilla original, sin ruido de costa.
    let mut core = vec![false; ww * wh];
    if map.cells.len() == p.w * p.h {
        for y in w.1..w.3 {
            let cy = (y as f32 + 0.5) / p.s - 0.5;
            for x in w.0..w.2 {
                let cx = (x as f32 + 0.5) / p.s - 0.5;
                core[(y - w.1) * ww + (x - w.0)] = sample(&map.cells, p.w, p.h, cx, cy) >= LAND_LEVEL;
            }
        }
    }
    let total = (ow * oh) as f32;
    let min_area = (total * MIN_AREA) as usize;
    let min_core = (total * MIN_CORE_AREA) as usize;
    // Lo que toca un lado interior de la ventana puede ser más grande de lo
    // que se ve: se conserva. El borde del mapa cuenta como en el global.
    let edge = [w.0 > 0, w.1 > 0, w.2 < ow, w.3 < oh];
    filter_small_ex(&mut mask, ww, wh, true, min_area, min_core, &core, edge);
    for c in core.iter_mut() {
        *c = !*c;
    }
    filter_small_ex(&mut mask, ww, wh, false, min_area, min_core, &core, [true; 4]);
    for y in a.1..a.3 {
        for x in a.0..a.2 {
            land[y * ow + x] = mask[(y - w.1) * ww + (x - w.0)];
        }
    }
}

// ------------------------------------------------------------ capa base

/// Render sin sellos: color antes de la viñeta (`[r, g, b, viñeta]`),
/// distancia con signo a la costa y las capas intermedias que hacen falta
/// para recalcular solo una zona.
#[derive(Clone)]
pub(crate) struct Base {
    pub ow: usize,
    pub oh: usize,
    pub s: f32,
    pub k: f32,
    seed: u32,
    ripples: usize,
    vignette: f32,
    pub col: Vec<[f32; 4]>,
    pub sd: Vec<f32>,
    /// Campo de costa (ya suavizado) y máscara de tierra limpia.
    val: Vec<f32>,
    land: Vec<bool>,
    parch: Parch,
}

fn build_base(map: &CartographyMap) -> Base {
    let p = coast_params(map);
    let (ow, oh) = (p.ow, p.oh);
    let full = (0, 0, ow, oh);
    let val = coast_blurred(map, &p, full);
    let mut land = vec![false; ow * oh];
    clean_land_win(map, &p, full, &val, &mut land);
    let st = map.style;
    let parch = parchment(ow, oh, p.s, st.seed);
    let mut base = Base {
        ow,
        oh,
        s: p.s,
        k: p.s / 3.0,
        seed: st.seed,
        ripples: (st.ripples as usize).min(4),
        vignette: st.vignette.clamp(0.0, 1.0),
        col: vec![[0.0; 4]; ow * oh],
        sd: vec![0.0; ow * oh],
        val,
        land,
        parch,
    };
    shade_rect(&mut base, full, full);
    base
}

/// Recalcula distancia a la costa y color base en `b`. La distancia se
/// obtiene sobre la ventana `c` (⊇ `b`): lo que queda a más de `c − b`
/// píxeles de la ventana no se ve, así que alcanza con que el margen cubra
/// el alcance de las ondas, el contorno y el sombreado.
fn shade_rect(base: &mut Base, b: PxRect, c: PxRect) {
    let (ow, oh, s, k) = (base.ow, base.oh, base.s, base.k);
    let (cw, ch) = (rect_w(c), rect_h(c));
    let mut land_w = Vec::with_capacity(cw * ch);
    for y in c.1..c.3 {
        land_w.extend_from_slice(&base.land[y * ow + c.0..y * ow + c.2]);
    }
    let sea_w: Vec<bool> = land_w.iter().map(|&v| !v).collect();
    let dl = edt(&land_w, cw, ch);
    let ds = edt(&sea_w, cw, ch);
    drop((land_w, sea_w));

    let (bw, bh) = (rect_w(b), rect_h(b));
    // Distancia con signo a la costa (positiva en tierra), con ajuste subpíxel.
    let mut sdv = vec![0.0f32; bw * bh];
    {
        let (land, val) = (&base.land, &base.val);
        par_rows(&mut sdv, bw, |yi, row| {
            let y = b.1 + yi;
            for (xi, out) in row.iter_mut().enumerate() {
                let x = b.0 + xi;
                let i = y * ow + x;
                let wi = (y - c.1) * cw + (x - c.0);
                let is_land = land[i];
                let mut sd = if is_land { ds[wi] - 0.5 } else { -(dl[wi] - 0.5) };
                if sd.abs() < 1.6 {
                    let xm = x.saturating_sub(1);
                    let xp = (x + 1).min(ow - 1);
                    let ym = y.saturating_sub(1);
                    let yp = (y + 1).min(oh - 1);
                    let gx = (val[y * ow + xp] - val[y * ow + xm]) * 0.5;
                    let gy = (val[yp * ow + x] - val[ym * ow + x]) * 0.5;
                    let g = (gx * gx + gy * gy).sqrt();
                    if g > 1e-5 {
                        let sr = (val[i] - LAND_LEVEL) / g;
                        if (sr >= 0.0) == is_land && sr.abs() < 1.5 {
                            sd = sr;
                        }
                    }
                }
                *out = sd;
            }
        });
    }

    let (seed, ripples, vignette) = (base.seed, base.ripples, base.vignette);
    let parch = base.parch.clone();
    let mut px = vec![[0.0f32; 4]; bw * bh];
    par_rows(&mut px, bw, |yi, row| {
        let y = b.1 + yi;
        let cy = (y as f32 + 0.5) / s;
        for (xi, out) in row.iter_mut().enumerate() {
            let x = b.0 + xi;
            let sd = sdv[yi * bw + xi];
            let [l, warm, edge_n] = parch[y * ow + x];
            let cx = (x as f32 + 0.5) / s;

            let mut col;
            if sd >= 0.0 {
                let e = sd / k;
                let shade = 0.5 * (-e / 4.0).exp() + 0.5 * (-e / 16.0).exp();
                col = lerp3(LAND, LAND_SHADE, shade * 0.85);
            } else {
                let e = -sd / k;
                col = lerp3(SEA, SEA_HALO, (-e / 9.0).exp() * 0.65);
            }
            col = [col[0] * l * (1.0 + 0.05 * warm), col[1] * l, col[2] * l * (1.0 - 0.10 * warm)];

            if sd < 0.0 && ripples > 0 {
                let e = -sd;
                let rmax = (8.0 + 9.5 * (ripples - 1) as f32) * k + 6.0 * k;
                if e < rmax {
                    let wob = (vnoise(cx * 0.15, cy * 0.15, seed.wrapping_add(7)) - 0.5) * 4.0 * k;
                    let e2 = e + wob;
                    let lw = (0.9 * k).max(0.8);
                    for n in 0..ripples {
                        let r = (8.0 + 9.5 * n as f32) * k;
                        let a = (0.5 * lw + 0.5 - (e2 - r).abs()).clamp(0.0, 1.0);
                        if a > 0.0 {
                            let m = 0.55
                                + 0.45
                                    * smoothstep(
                                        0.3,
                                        0.6,
                                        vnoise(cx * 0.08 + n as f32 * 3.1, cy * 0.08, seed.wrapping_add(13)),
                                    );
                            col = lerp3(col, RIPPLE, a * RIPPLE_OPACITY[n] * m);
                        }
                    }
                }
            }

            // Contorno de tinta nítido: grosor que varía solo a gran escala.
            if sd.abs() < 4.0 * k + 3.0 {
                let wi = (1.6 * k).max(1.0) * (0.9 + 0.2 * vnoise(cx * 0.06, cy * 0.06, seed.wrapping_add(19)));
                let a = (0.5 * wi + 0.5 - sd.abs()).clamp(0.0, 1.0);
                if a > 0.0 {
                    col = lerp3(col, INK, a * 0.97);
                }
            }

            let mut vg = 0.0;
            if vignette > 0.0 {
                let nx = (x as f32 + 0.5) / ow as f32 * 2.0 - 1.0;
                let ny = (y as f32 + 0.5) / oh as f32 * 2.0 - 1.0;
                let rr = ((nx * nx + ny * ny) * 0.5).sqrt() + (edge_n - 0.5) * 0.16;
                vg = vignette * smoothstep(0.38, 1.0, rr).powf(1.25);
            }
            *out = [col[0], col[1], col[2], vg];
        }
    });

    for yi in 0..bh {
        let o = (b.1 + yi) * ow + b.0;
        base.sd[o..o + bw].copy_from_slice(&sdv[yi * bw..(yi + 1) * bw]);
        base.col[o..o + bw].copy_from_slice(&px[yi * bw..(yi + 1) * bw]);
    }
}

fn finish(c: [f32; 4]) -> Color32 {
    let mut col = [c[0], c[1], c[2]];
    let vg = c[3];
    if vg > 0.0 {
        col = lerp3(col, VIG, (vg * 1.25).min(0.95));
        let dark = 1.0 - 0.22 * vg;
        col = [col[0] * dark, col[1] * dark, col[2] * dark];
    }
    Color32::from_rgb(
        col[0].clamp(0.0, 255.0) as u8,
        col[1].clamp(0.0, 255.0) as u8,
        col[2].clamp(0.0, 255.0) as u8,
    )
}

// ---------------------------------------------------------------- sellos

fn stamp_line_width(st: &InkStamp, k: f32) -> f32 {
    ((0.7 + 9.0 * st.size) * k).max(0.6)
}

fn stamp_touches(st: &InkStamp, base: &Base, win: PxRect) -> bool {
    let (x0, y0, x1, y1) =
        crate::cartography_stamps::pixel_extent(st, base.ow, base.oh, stamp_line_width(st, base.k));
    x1 > win.0 as f32 && x0 < win.2 as f32 && y1 > win.1 as f32 && y0 < win.3 as f32
}

/// Compone sobre la capa base los sellos que tocan `win` (de atrás hacia
/// adelante, ordenados por `y`) y devuelve los píxeles finales de esa ventana.
fn compose_win(map: &CartographyMap, base: &Base, win: PxRect) -> Vec<Color32> {
    let ow = base.ow;
    let (ww, wh) = (rect_w(win), rect_h(win));
    let owned;
    let under: &[[f32; 4]] = if win == (0, 0, ow, base.oh) {
        &base.col
    } else {
        let mut v = Vec::with_capacity(ww * wh);
        for y in win.1..win.3 {
            v.extend_from_slice(&base.col[y * ow + win.0..y * ow + win.2]);
        }
        owned = v;
        &owned
    };
    let mut out = under.to_vec();
    let mut order: Vec<usize> = (0..map.stamps.len())
        .filter(|&i| stamp_touches(&map.stamps[i], base, win))
        .collect();
    order.sort_by(|&a, &b| {
        map.stamps[a]
            .y
            .partial_cmp(&map.stamps[b].y)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    for i in order {
        let st = &map.stamps[i];
        crate::cartography_stamps::rasterize_win(
            st,
            ow,
            base.oh,
            win,
            stamp_line_width(st, base.k),
            under,
            &mut out,
            STAMP_INK,
        );
    }
    let mut px = vec![Color32::BLACK; ww * wh];
    par_rows(&mut px, ww, |y, row| {
        for (x, o) in row.iter_mut().enumerate() {
            *o = finish(out[y * ww + x]);
        }
    });
    px
}

/// Renderiza el mapa completo (pergamino, costa, tinta, ondas, sellos, viñeta).
pub fn render_map(map: &CartographyMap) -> ColorImage {
    let base = build_base(map);
    let win = (0, 0, base.ow, base.oh);
    ColorImage {
        size: [base.ow, base.oh],
        pixels: compose_win(map, &base, win),
    }
}

// ------------------------------------------------------------ miniatura

/// Miniatura barata (pocos ms) para la mesa de trabajo y la vista múltiple:
/// pergamino, tierra con contorno de tinta, sellos como trazos y viñeta.
/// No usa el render completo; se cachea y solo se rehace si el mapa cambia.
pub fn thumbnail(map: &CartographyMap, max_w: usize) -> ColorImage {
    let (w, h) = (map.width.max(2), map.height.max(2));
    let tw = max_w.clamp(16, 512);
    let th = ((tw as f32 * h as f32 / w as f32).round() as usize).max(8);
    let ok = map.cells.len() == w * h;
    let land_at = |px: usize, py: usize| -> bool {
        if !ok {
            return false;
        }
        let x = (px as f32 + 0.5) / tw as f32 * w as f32 - 0.5;
        let y = (py as f32 + 0.5) / th as f32 * h as f32 - 0.5;
        sample(&map.cells, w, h, x, y) >= LAND_LEVEL
    };
    let mut land = vec![false; tw * th];
    for y in 0..th {
        for x in 0..tw {
            land[y * tw + x] = land_at(x, y);
        }
    }
    let mut px = vec![Color32::BLACK; tw * th];
    let seed = map.style.seed;
    let vig = map.style.vignette.clamp(0.0, 1.0);
    for y in 0..th {
        for x in 0..tw {
            let i = y * tw + x;
            let l = land[i];
            let edge = [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)].iter().any(|&(dx, dy)| {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                nx >= 0 && ny >= 0 && (nx as usize) < tw && (ny as usize) < th && land[ny as usize * tw + nx as usize] != l
            });
            let n = vnoise(x as f32 * 0.09, y as f32 * 0.09, seed) - 0.5;
            let mut c = if l { LAND } else { SEA };
            for k in &mut c {
                *k *= 1.0 + n * 0.12;
            }
            if edge {
                c = if l { INK } else { SEA_HALO };
            }
            let u = x as f32 / tw as f32 - 0.5;
            let v = y as f32 / th as f32 - 0.5;
            let d = ((u * u + v * v).sqrt() * 1.6).min(1.0);
            let t = (d * d * vig * 0.8).clamp(0.0, 1.0);
            c = lerp3(c, VIG, t);
            px[i] = Color32::from_rgb(c[0].clamp(0.0, 255.0) as u8, c[1].clamp(0.0, 255.0) as u8, c[2].clamp(0.0, 255.0) as u8);
        }
    }
    let ink = Color32::from_rgb(STAMP_INK[0] as u8, STAMP_INK[1] as u8, STAMP_INK[2] as u8);
    for st in &map.stamps {
        let cx = st.x * tw as f32;
        let cy = st.y * th as f32;
        let r = (st.size * tw as f32 * 1.6).max(1.0);
        // Triángulo/pico de tinta muy simple.
        let steps = (r * 2.0).ceil() as i32;
        for k in -steps..=steps {
            let f = k as f32 / steps.max(1) as f32;
            let x = (cx + f * r).round() as i32;
            let y = (cy - (1.0 - f.abs()) * r * 1.4).round() as i32;
            if x >= 0 && y >= 0 && (x as usize) < tw && (y as usize) < th {
                px[y as usize * tw + x as usize] = ink;
            }
        }
    }
    ColorImage { size: [tw, th], pixels: px }
}

// ------------------------------------------------------------ render vivo

fn style_sig(map: &CartographyMap) -> u64 {
    let st = &map.style;
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut eat = |v: u64| h = (h ^ v).wrapping_mul(0x0100_0000_01b3);
    eat(map.width as u64);
    eat(map.height as u64);
    eat(st.seed as u64);
    eat(st.roughness.to_bits() as u64);
    eat(st.islets.to_bits() as u64);
    eat(st.ripples as u64);
    eat(st.vignette.to_bits() as u64);
    h
}

/// Margen (px) alrededor de la zona de tierra modificada donde puede cambiar
/// la distancia a la costa de forma visible (ondas ≈ 43 px, sombreado ≈ 64 px).
const DIST_MARGIN: usize = 64;

/// Imagen del mapa a resolución completa más las capas necesarias para
/// actualizar una zona sin rehacer todo.
pub struct LiveMap {
    base: Arc<Base>,
    image: ColorImage,
    sig: u64,
}

impl LiveMap {
    pub fn new(map: &CartographyMap) -> Self {
        let base = Arc::new(build_base(map));
        let win = (0, 0, base.ow, base.oh);
        let image = ColorImage {
            size: [base.ow, base.oh],
            pixels: compose_win(map, &base, win),
        };
        Self {
            base,
            image,
            sig: style_sig(map),
        }
    }

    pub fn image(&self) -> &ColorImage {
        &self.image
    }

    /// Copia de un rectángulo de la imagen, para subirlo a la textura.
    pub fn region(&self, r: (usize, usize, usize, usize)) -> ColorImage {
        let w = self.image.size[0];
        let (rw, rh) = (rect_w(r), rect_h(r));
        let mut pixels = Vec::with_capacity(rw * rh);
        for y in r.1..r.3 {
            pixels.extend_from_slice(&self.image.pixels[y * w + r.0..y * w + r.2]);
        }
        ColorImage { size: [rw, rh], pixels }
    }

    /// Consulta de tierra para el pincel de dispersión.
    pub fn probe(&self) -> LandProbe {
        LandProbe(self.base.clone())
    }

    fn compatible(&self, map: &CartographyMap) -> bool {
        self.sig == style_sig(map) && map.cells.len() == map.width * map.height
    }

    fn recompose(&mut self, map: &CartographyMap, win: PxRect) {
        let ow = self.base.ow;
        let px = compose_win(map, &self.base, win);
        let ww = rect_w(win);
        for (yi, row) in px.chunks(ww).enumerate() {
            let o = (win.1 + yi) * ow + win.0;
            self.image.pixels[o..o + ww].copy_from_slice(row);
        }
    }

    /// El terreno cambió dentro de `cells` (esquinas inclusivas). Recalcula
    /// la costa en esa zona más lo que alcanzan los desenfoques, y el color y
    /// la distancia con un margen de [`DIST_MARGIN`] px. Devuelve el
    /// rectángulo de píxeles actualizado, o `None` si hay que rehacer todo
    /// (cambió el estilo o el tamaño).
    pub fn update_cells(&mut self, map: &CartographyMap, cells: CellRect) -> Option<(usize, usize, usize, usize)> {
        if !self.compatible(map) {
            return None;
        }
        let p = coast_params(map);
        if (p.ow, p.oh) != (self.base.ow, self.base.oh) {
            return None;
        }
        let (ow, oh) = (p.ow, p.oh);
        // Alcance del cambio en celdas: 4×2 de la tierra, 10×3 de los islotes.
        let mg: i32 = if p.use_isl { 33 } else { 10 };
        let cx0 = (cells.0 - mg).clamp(0, p.w as i32) as usize;
        let cy0 = (cells.1 - mg).clamp(0, p.h as i32) as usize;
        let cx1 = (cells.2 + 1 + mg).clamp(0, p.w as i32) as usize;
        let cy1 = (cells.3 + 1 + mg).clamp(0, p.h as i32) as usize;
        if cx0 >= cx1 || cy0 >= cy1 {
            return None;
        }
        let a: PxRect = (
            ((cx0 as f32 * p.s).floor() as usize).min(ow),
            ((cy0 as f32 * p.s).floor() as usize).min(oh),
            ((cx1 as f32 * p.s).ceil() as usize).min(ow),
            ((cy1 as f32 * p.s).ceil() as usize).min(oh),
        );
        let val_a = coast_blurred(map, &p, a);
        let base = Arc::make_mut(&mut self.base);
        let aw = rect_w(a);
        // Zona donde el campo de costa cambió de verdad (el margen `a` es solo
        // el alcance posible de los desenfoques). Casi siempre es mucho menor.
        let mut changed: Option<PxRect> = None;
        let mut mark = |x: usize, y: usize, ch: &mut Option<PxRect>| {
            *ch = Some(match *ch {
                None => (x, y, x + 1, y + 1),
                Some(r) => (r.0.min(x), r.1.min(y), r.2.max(x + 1), r.3.max(y + 1)),
            });
        };
        for (yi, row) in val_a.chunks(aw).enumerate() {
            let o = (a.1 + yi) * ow + a.0;
            for (xi, (&new, old)) in row.iter().zip(&mut base.val[o..o + aw]).enumerate() {
                if (new - *old).abs() > 1e-6 {
                    mark(a.0 + xi, a.1 + yi, &mut changed);
                }
                *old = new;
            }
        }
        let mut before = Vec::with_capacity(aw * rect_h(a));
        for y in a.1..a.3 {
            before.extend_from_slice(&base.land[y * ow + a.0..y * ow + a.2]);
        }
        clean_land_win(map, &p, a, &val_a, &mut base.land);
        for y in a.1..a.3 {
            let row = &base.land[y * ow + a.0..y * ow + a.2];
            let old = &before[(y - a.1) * aw..(y - a.1 + 1) * aw];
            if row != old {
                for (xi, (n, o)) in row.iter().zip(old).enumerate() {
                    if n != o {
                        mark(a.0 + xi, y, &mut changed);
                    }
                }
            }
        }
        let Some(d) = changed else {
            return Some((0, 0, 0, 0));
        };
        // Distancia, color y sombreado cambian hasta `DIST_MARGIN` px de la
        // zona modificada; la distancia se calcula con otro margen igual.
        let b = expand(d, DIST_MARGIN + 2, ow, oh);
        let c = expand(b, DIST_MARGIN, ow, oh);
        shade_rect(base, b, c);
        self.recompose(map, b);
        Some(b)
    }

    /// Cambiaron los sellos dentro de `rect` (coordenadas normalizadas).
    pub fn update_stamps(&mut self, map: &CartographyMap, rect: NormRect) -> Option<(usize, usize, usize, usize)> {
        if !self.compatible(map) {
            return None;
        }
        let (ow, oh) = (self.base.ow, self.base.oh);
        let x0 = (rect.0.clamp(0.0, 1.0) * ow as f32).floor() as usize;
        let y0 = (rect.1.clamp(0.0, 1.0) * oh as f32).floor() as usize;
        let x1 = ((rect.2.clamp(0.0, 1.0) * ow as f32).ceil() as usize).min(ow);
        let y1 = ((rect.3.clamp(0.0, 1.0) * oh as f32).ceil() as usize).min(oh);
        if x0 >= x1 || y0 >= y1 {
            return Some((0, 0, 0, 0));
        }
        let win = (x0, y0, x1, y1);
        self.recompose(map, win);
        Some(win)
    }
}

/// Consulta de tierra para el pincel de dispersión (usa la capa base del
/// render vivo: no recalcula nada si el terreno no cambió).
pub struct LandProbe(Arc<Base>);

#[allow(dead_code)]
pub fn land_probe(map: &CartographyMap) -> LandProbe {
    LandProbe(Arc::new(build_base(map)))
}

impl LandProbe {
    /// Distancia a la costa en píxeles de render (positiva en tierra).
    fn depth(&self, nx: f32, ny: f32) -> f32 {
        let b = &self.0;
        let x = ((nx * b.ow as f32) as isize).clamp(0, b.ow as isize - 1) as usize;
        let y = ((ny * b.oh as f32) as isize).clamp(0, b.oh as isize - 1) as usize;
        b.sd[y * b.ow + x]
    }

    /// `true` si un sello de tamaño `size` (fracción del ancho) con el pie en
    /// `(nx, ny)` cae entero sobre tierra.
    pub fn fits(&self, nx: f32, ny: f32, size: f32) -> bool {
        let margin = 1.5 * self.0.k;
        let dx = size * 0.75;
        let up = size * 0.6 * self.0.ow as f32 / self.0.oh as f32;
        [(nx, ny), (nx - dx, ny), (nx + dx, ny), (nx, ny - up)]
            .iter()
            .all(|&(x, y)| self.depth(x, y) > margin)
    }

    /// `true` si el punto cae en el mar (fuera de la costa).
    pub fn is_water(&self, nx: f32, ny: f32) -> bool {
        self.depth(nx, ny) <= 0.0
    }

    /// `true` si el punto está en el mar a al menos `min_frac` (fracción del
    /// ancho del mapa) de la costa.
    pub fn is_open_water(&self, nx: f32, ny: f32, min_frac: f32) -> bool {
        self.depth(nx, ny) <= -(min_frac * self.0.ow as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blob() -> CartographyMap {
        let mut m = CartographyMap::new();
        m.width = 48;
        m.height = 36;
        m.cells = vec![0.0; 48 * 36];
        m.paint(0.5, 0.5, 0.15, 0.9, true);
        m
    }

    #[test]
    fn coast_is_deterministic_and_seeded() {
        let m = blob();
        let a = coast_field(&m);
        let b = coast_field(&m);
        assert_eq!(a.0, b.0);
        assert!(a.0.iter().any(|v| *v >= LAND_LEVEL));
        let mut m2 = m.clone();
        m2.style.seed ^= 0xABCD;
        assert_ne!(a.0, coast_field(&m2).0);
    }

    #[test]
    fn render_is_deterministic() {
        let m = blob();
        let a = render_map(&m);
        let b = render_map(&m);
        assert_eq!(a.pixels, b.pixels);
    }

    #[test]
    fn min_area_filter_drops_specks_and_fills_holes() {
        let (w, h) = (100usize, 80usize);
        let mut mask = vec![false; w * h];
        let set = |x0: usize, y0: usize, x1: usize, y1: usize, v: bool, m: &mut Vec<bool>| {
            for y in y0..y1 {
                for x in x0..x1 {
                    m[y * w + x] = v;
                }
            }
        };
        set(20, 20, 70, 60, true, &mut mask); // continente
        set(40, 38, 42, 40, false, &mut mask); // lago de ruido (4 px)
        set(80, 10, 82, 12, true, &mut mask); // islote de ruido (4 px)
        set(85, 50, 95, 60, true, &mut mask); // isla grande (100 px)
        set(5, 70, 7, 72, true, &mut mask); // pincelada chica pero dibujada a mano
        let mut core = vec![false; w * h];
        set(5, 70, 7, 72, true, &mut core);
        let min_area = 20;
        let removed = filter_small(&mut mask, w, h, true, min_area, 2, &core, false);
        assert_eq!(removed, 1);
        assert!(!mask[10 * w + 80], "islote de ruido eliminado");
        assert!(mask[55 * w + 90], "isla grande conservada");
        assert!(mask[70 * w + 5], "pincelada a mano conservada");
        let core_sea = vec![false; w * h];
        let filled = filter_small(&mut mask, w, h, false, min_area, 2, &core_sea, true);
        assert_eq!(filled, 1);
        assert!(mask[38 * w + 40], "lago diminuto rellenado");
        assert!(!mask[0], "el mar abierto (borde) se conserva");
    }

    #[test]
    fn rendered_land_has_no_tiny_components() {
        let mut m = blob();
        m.style.islets = 1.0;
        m.style.roughness = 1.0;
        let p = coast_params(&m);
        let (ow, oh) = (p.ow, p.oh);
        let val = coast_blurred(&m, &p, (0, 0, ow, oh));
        let mut land = vec![false; ow * oh];
        clean_land_win(&m, &p, (0, 0, ow, oh), &val, &mut land);
        let mut copy = land.clone();
        let min = ((ow * oh) as f32 * MIN_CORE_AREA) as usize;
        let none = vec![false; ow * oh];
        assert_eq!(filter_small(&mut copy, ow, oh, true, min, min, &none, false), 0);
    }

    #[test]
    fn stamps_render_deterministic_and_visible() {
        let mut m = blob();
        m.place_ink(crate::cartography::ElementKind::MountainRange, 0.5, 0.55, 1.5, 3);
        m.place_ink(crate::cartography::ElementKind::Forest, 0.45, 0.5, 1.5, 4);
        let a = render_map(&m);
        let b = render_map(&m);
        assert_eq!(a.pixels, b.pixels);
        let mut bare = m.clone();
        bare.stamps.clear();
        assert_ne!(a.pixels, render_map(&bare).pixels);
    }

    #[test]
    fn land_probe_only_accepts_land() {
        let mut m = blob();
        for _ in 0..3 {
            m.paint(0.5, 0.5, 0.25, 1.0, true);
        }
        let probe = LiveMap::new(&m).probe();
        assert!(probe.fits(0.5, 0.5, 0.01));
        assert!(!probe.fits(0.05, 0.05, 0.01));
    }

    #[test]
    fn ship_probe_only_accepts_water() {
        let mut m = blob();
        for _ in 0..3 {
            m.paint(0.5, 0.5, 0.25, 1.0, true);
        }
        let probe = LiveMap::new(&m).probe();
        assert!(!probe.is_water(0.5, 0.5), "el centro es tierra");
        assert!(probe.is_water(0.05, 0.05), "la esquina es mar");
        // El barco exige además una franja de mar lejos de la costa.
        assert!(probe.is_open_water(0.05, 0.05, 0.02));
        assert!(!probe.is_open_water(0.5, 0.5, 0.02), "en tierra no vale");
    }

    /// Diferencia máxima por canal y cantidad de píxeles distintos.
    fn diff(a: &ColorImage, b: &ColorImage) -> (u8, usize) {
        assert_eq!(a.size, b.size);
        let mut max = 0u8;
        let mut n = 0usize;
        for (p, q) in a.pixels.iter().zip(&b.pixels) {
            let d = p[0].abs_diff(q[0]).max(p[1].abs_diff(q[1])).max(p[2].abs_diff(q[2]));
            if d > 0 {
                n += 1;
            }
            max = max.max(d);
        }
        (max, n)
    }

    fn big_blob() -> CartographyMap {
        let mut m = CartographyMap::new();
        m.width = 96;
        m.height = 72;
        m.cells = vec![0.0; 96 * 72];
        for i in 0..6 {
            m.paint(0.3 + i as f32 * 0.03, 0.45, 0.07, 0.9, true);
        }
        m.place_ink(crate::cartography::ElementKind::MountainRange, 0.38, 0.45, 1.0, 5);
        m.place_ink(crate::cartography::ElementKind::Castle, 0.33, 0.5, 1.0, 6);
        m
    }

    #[test]
    fn dirty_rect_brush_matches_full_render() {
        let mut m = big_blob();
        let mut live = LiveMap::new(&m);
        assert_eq!(diff(live.image(), &render_map(&m)).1, 0, "el render vivo inicial es el completo");
        // Pinceladas encadenadas: añadir, añadir más lejos, restar.
        let dabs = [(0.55, 0.5, true), (0.62, 0.55, true), (0.45, 0.42, false), (0.7, 0.3, true)];
        for (x, y, add) in dabs {
            let r = m.paint(x, y, 0.06, 0.9, add).expect("celdas");
            let b = live.update_cells(&m, r).expect("rect");
            assert!(b.0 < b.2 && b.1 < b.3);
            let full = render_map(&m);
            let (max, n) = diff(live.image(), &full);
            let total = full.pixels.len();
            // Idéntico salvo redondeos de coma flotante (±1 en algún canal).
            assert!(max <= 2, "dif máxima {max} tras ({x},{y})");
            assert!(n * 1000 < total, "{n} de {total} píxeles distintos");
        }
    }

    #[test]
    fn dirty_rect_only_touches_the_neighborhood() {
        let mut m = CartographyMap::new();
        m.width = 192;
        m.height = 144;
        m.cells = vec![0.0; 192 * 144];
        m.style.islets = 0.0;
        for i in 0..6 {
            m.paint(0.3 + i as f32 * 0.03, 0.45, 0.04, 0.9, true);
        }
        let mut live = LiveMap::new(&m);
        let before = live.image().clone();
        let r = m.paint(0.8, 0.8, 0.03, 0.9, true).expect("celdas");
        let b = live.update_cells(&m, r).expect("rect");
        let (ow, oh) = (live.image().size[0], live.image().size[1]);
        assert!(rect_w(b) < ow && rect_h(b) < oh, "no es una regeneración completa");
        // Fuera del rectángulo no cambia ni un píxel.
        for y in 0..oh {
            for x in 0..ow {
                if x < b.0 || x >= b.2 || y < b.1 || y >= b.3 {
                    assert_eq!(live.image().pixels[y * ow + x], before.pixels[y * ow + x]);
                }
            }
        }
        let region = live.region(b);
        assert_eq!(region.size, [rect_w(b), rect_h(b)]);
    }

    #[test]
    fn dirty_rect_stamps_match_full_render() {
        let mut m = big_blob();
        let mut live = LiveMap::new(&m);
        use crate::cartography::{ElementKind, InkKind};
        let n0 = m.stamps.len();
        m.place_ink(ElementKind::Ship, 0.15, 0.2, 1.2, 4);
        m.place_ink(ElementKind::Town, 0.36, 0.52, 1.0, 9);
        let r = m.stamps_rect(n0).expect("zona");
        live.update_stamps(&m, r).expect("rect");
        assert!(diff(live.image(), &render_map(&m)).0 == 0);
        let (gone, rect) = m.erase_stamps_rect(0.36, 0.52, 0.04);
        assert!(gone > 0);
        live.update_stamps(&m, rect.expect("zona")).expect("rect");
        assert!(diff(live.image(), &render_map(&m)).0 == 0);
        assert!(m.stamps.iter().any(|s| s.kind == InkKind::Ship));
    }

    #[test]
    fn live_map_asks_for_full_rebuild_when_style_changes() {
        let mut m = big_blob();
        let mut live = LiveMap::new(&m);
        m.style.roughness = 0.1;
        assert!(live.update_cells(&m, (10, 10, 20, 20)).is_none());
        assert!(live.update_stamps(&m, (0.0, 0.0, 0.2, 0.2)).is_none());
    }

    #[test]
    fn every_sheet_format_renders_at_its_size() {
        for f in crate::cartography::SheetFormat::ALL {
            let mut m = CartographyMap::new_with(f);
            // Rejilla reducida: el tamaño de render sigue la rejilla (×3).
            m.set_format(f);
            let (w, h) = f.pixels();
            assert_eq!((m.width * 3, m.height * 3), (w, h));
        }
        let m = CartographyMap::new_with(crate::cartography::SheetFormat::Portrait);
        let p = coast_params(&m);
        assert_eq!((p.ow, p.oh), (864, 1152));
    }

    /// Mide cuánto tarda una pincelada con el tamaño real de la hoja
    /// (`cargo test --release timing -- --ignored --nocapture`).
    #[test]
    #[ignore]
    fn timing_dirty_rect_dab() {
        use std::time::Instant;
        for f in crate::cartography::SheetFormat::ALL {
            let mut m = CartographyMap::new_with(f);
            for i in 0..8 {
                m.paint(0.3 + i as f32 * 0.04, 0.45, 0.06, 0.9, true);
            }
            m.place_ink(crate::cartography::ElementKind::Forest, 0.4, 0.45, 2.0, 5);
            let t0 = Instant::now();
            let mut live = LiveMap::new(&m);
            println!("{f:?}: render completo {:?}", t0.elapsed());
            for (i, islets) in [0.2f32, 0.0].into_iter().enumerate() {
                m.style.islets = islets;
                live = LiveMap::new(&m);
                let mut worst = std::time::Duration::ZERO;
                let mut total = std::time::Duration::ZERO;
                for k in 0..20 {
                    let r = m.paint(0.45 + k as f32 * 0.01, 0.5, 0.045, 0.7, true).unwrap();
                    let t = Instant::now();
                    live.update_cells(&m, r).unwrap();
                    let d = t.elapsed();
                    worst = worst.max(d);
                    total += d;
                }
                println!("{f:?} islets={islets} (#{i}): pincelada media {:?}, peor {:?}", total / 20, worst);
            }
            let n0 = m.stamps.len();
            let mut total = std::time::Duration::ZERO;
            for k in 0..20 {
                let mut rng = 7u32 + k;
                m.scatter_stamps(crate::cartography::InkKind::Tree, 0.45, 0.5, 0.05, 1.0, 1.0, &mut rng, &|_, _, _| true);
                let r = m.stamps_rect(n0).unwrap();
                let t = Instant::now();
                live.update_stamps(&m, r).unwrap();
                total += t.elapsed();
            }
            println!("{f:?}: dispersión media {:?}", total / 20);
        }
    }

    #[test]
    fn thumbnail_is_small_and_deterministic() {
        let m = big_blob();
        let a = thumbnail(&m, 160);
        let b = thumbnail(&m, 160);
        assert_eq!(a.size[0], 160);
        assert_eq!(a.pixels, b.pixels);
    }
}
