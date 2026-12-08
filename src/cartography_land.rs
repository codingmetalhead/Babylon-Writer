//! Tierra de las plantillas de mapa nuevo (Isla, Continente, Archipielago).
//!
//! Cada plantilla genera primero una mascara de tierra (campo con caida
//! radial + ruido fractal con deformacion de dominio, umbral por cuantil para
//! acertar la fraccion de tierra), la limpia (una sola masa principal, sin
//! agujeros salvo lagos intencionales) y despues la convierte en alturas con
//! una rampa suave en la costa. Todo es determinista segun la semilla y la
//! rejilla resultante alimenta tal cual al render fractal de costa.

use crate::cartography::{MapTemplate, LAND_LEVEL};
use crate::cartography_stamps::Rng;

fn mix(a: u32, b: u32) -> u32 {
    let mut h = a ^ b.rotate_left(13) ^ 0x2545_F491;
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^ (h >> 16)
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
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
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let a = hash(xi, yi, seed);
    let b = hash(xi + 1, yi, seed);
    let c = hash(xi, yi + 1, seed);
    let d = hash(xi + 1, yi + 1, seed);
    let top = a + (b - a) * sx;
    let bottom = c + (d - c) * sx;
    top + (bottom - top) * sy
}

/// Ruido fractal en 0..1.
fn fbm(x: f32, y: f32, seed: u32, octaves: u32) -> f32 {
    let (mut sum, mut amp, mut norm, mut f) = (0.0, 1.0, 0.0, 1.0);
    for k in 0..octaves {
        let o = k as f32;
        sum += vnoise(x * f + o * 31.7, y * f + o * 47.3, seed.wrapping_add(k.wrapping_mul(977))) * amp;
        norm += amp;
        amp *= 0.5;
        f *= 2.03;
    }
    sum / norm
}

// ------------------------------------------------------------- mascaras

/// Etiqueta las componentes 4-conexas de celdas iguales a `val`.
/// `labels[i] == 0` si la celda no es `val`; los ids empiezan en 1.
fn label(mask: &[bool], w: usize, h: usize, val: bool) -> (Vec<u32>, Vec<usize>) {
    let mut labels = vec![0u32; w * h];
    let mut areas: Vec<usize> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for s in 0..w * h {
        if mask[s] != val || labels[s] != 0 {
            continue;
        }
        let id = areas.len() as u32 + 1;
        labels[s] = id;
        stack.push(s);
        let mut area = 0usize;
        while let Some(i) = stack.pop() {
            area += 1;
            let (x, y) = (i % w, i / w);
            let mut visit = |j: usize| {
                if mask[j] == val && labels[j] == 0 {
                    labels[j] = id;
                    stack.push(j);
                }
            };
            if x > 0 {
                visit(i - 1);
            }
            if x + 1 < w {
                visit(i + 1);
            }
            if y > 0 {
                visit(i - w);
            }
            if y + 1 < h {
                visit(i + w);
            }
        }
        areas.push(area);
    }
    (labels, areas)
}

/// Areas de las masas de tierra (de mayor a menor) y cantidad de agujeros
/// (agua rodeada de tierra que no toca el borde de la hoja).
pub fn mask_stats(mask: &[bool], w: usize, h: usize) -> (Vec<usize>, usize) {
    let (_, mut land) = label(mask, w, h, true);
    land.sort_unstable_by(|a, b| b.cmp(a));
    let (labels, water) = label(mask, w, h, false);
    let mut sea = vec![false; water.len()];
    for x in 0..w {
        for y in [0, h - 1] {
            let l = labels[y * w + x];
            if l > 0 {
                sea[l as usize - 1] = true;
            }
        }
    }
    for y in 0..h {
        for x in [0, w - 1] {
            let l = labels[y * w + x];
            if l > 0 {
                sea[l as usize - 1] = true;
            }
        }
    }
    (land, sea.iter().filter(|s| !**s).count())
}

fn keep_largest(mask: &mut [bool], w: usize, h: usize) {
    let (labels, areas) = label(mask, w, h, true);
    let Some((best, _)) = areas.iter().enumerate().max_by_key(|(_, a)| **a) else {
        return;
    };
    let best = best as u32 + 1;
    for (m, l) in mask.iter_mut().zip(&labels) {
        *m = *l == best;
    }
}

fn remove_small(mask: &mut [bool], w: usize, h: usize, min_area: usize) {
    let (labels, areas) = label(mask, w, h, true);
    for (m, l) in mask.iter_mut().zip(&labels) {
        if *l > 0 && areas[*l as usize - 1] < min_area {
            *m = false;
        }
    }
}

/// Rellena toda el agua que no se conecta con el borde de la hoja.
fn fill_holes(mask: &mut [bool], w: usize, h: usize) {
    let (labels, areas) = label(mask, w, h, false);
    let mut sea = vec![false; areas.len()];
    for x in 0..w {
        for y in [0, h - 1] {
            let l = labels[y * w + x];
            if l > 0 {
                sea[l as usize - 1] = true;
            }
        }
    }
    for y in 0..h {
        for x in [0, w - 1] {
            let l = labels[y * w + x];
            if l > 0 {
                sea[l as usize - 1] = true;
            }
        }
    }
    for (m, l) in mask.iter_mut().zip(&labels) {
        if *l > 0 && !sea[*l as usize - 1] {
            *m = true;
        }
    }
}

/// Distancia (celdas) de cada celda a la celda mas cercana con `mask == target`.
fn dist_to(mask: &[bool], w: usize, h: usize, target: bool) -> Vec<f32> {
    let mut d: Vec<f32> = mask.iter().map(|&m| if m == target { 0.0 } else { 1e9 }).collect();
    for y in 0..h {
        for x in 0..w {
            let i = y * w + x;
            let mut v = d[i];
            if x > 0 {
                v = v.min(d[i - 1] + 1.0);
            }
            if y > 0 {
                v = v.min(d[i - w] + 1.0);
                if x > 0 {
                    v = v.min(d[i - w - 1] + 1.414);
                }
                if x + 1 < w {
                    v = v.min(d[i - w + 1] + 1.414);
                }
            }
            d[i] = v;
        }
    }
    for y in (0..h).rev() {
        for x in (0..w).rev() {
            let i = y * w + x;
            let mut v = d[i];
            if x + 1 < w {
                v = v.min(d[i + 1] + 1.0);
            }
            if y + 1 < h {
                v = v.min(d[i + w] + 1.0);
                if x + 1 < w {
                    v = v.min(d[i + w + 1] + 1.414);
                }
                if x > 0 {
                    v = v.min(d[i + w - 1] + 1.414);
                }
            }
            d[i] = v;
        }
    }
    d
}

/// Umbral por cuantil: la fraccion `frac` de las celdas con mayor valor es tierra.
fn threshold_mask(vals: &[f32], frac: f32) -> Vec<bool> {
    let mut s = vals.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let idx = (((1.0 - frac) * s.len() as f32) as usize).min(s.len() - 1);
    let thr = s[idx];
    vals.iter().map(|&v| v > thr).collect()
}

/// Coordenadas de la celda: hoja entera en -1..1 o, con `square`, ejes
/// proporcionales (la forma queda redonda aunque la hoja sea apaisada).
fn coords(i: usize, w: usize, h: usize, square: bool) -> (f32, f32) {
    let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
    if square {
        let s = w.min(h) as f32 * 0.5;
        ((x - w as f32 * 0.5) / s, (y - h as f32 * 0.5) / s)
    } else {
        (x / w as f32 * 2.0 - 1.0, y / h as f32 * 2.0 - 1.0)
    }
}

/// Penalizacion en el borde de la hoja (6..8 % de cada lado, en celdas).
/// No usa ejes estirados: el margen es uniforme en unidades de mundo.
fn border_penalty(i: usize, w: usize, h: usize) -> f32 {
    let (x, y) = ((i % w) as f32 + 0.5, (i / w) as f32 + 0.5);
    let mx = (x / w as f32).min(1.0 - x / w as f32);
    let my = (y / h as f32).min(1.0 - y / h as f32);
    smoothstep(0.08, 0.05, mx.min(my)) * 3.0
}

/// Peninsula (amp > 0) o bahia (amp < 0): gaussiana alargada en la direccion
/// radial `(dx, dy)`.
struct Lobe {
    cx: f32,
    cy: f32,
    dx: f32,
    dy: f32,
    sr: f32,
    st: f32,
    amp: f32,
}

impl Lobe {
    fn at_edge(r: &mut Rng, dist: f32, sr: f32, st: f32, amp: f32) -> Self {
        let a = r.range(0.0, std::f32::consts::TAU);
        let (dx, dy) = (a.cos(), a.sin());
        Lobe { cx: dx * dist, cy: dy * dist, dx, dy, sr, st, amp }
    }

    fn value(&self, u: f32, v: f32) -> f32 {
        let (px, py) = (u - self.cx, v - self.cy);
        let dr = px * self.dx + py * self.dy;
        let dt = -px * self.dy + py * self.dx;
        self.amp * (-(dr * dr / (self.sr * self.sr) + dt * dt / (self.st * self.st))).exp()
    }
}

/// Regulariza la costa: cierra los canales de agua mas angostos que ~6 celdas
/// (si no, el suavizado de la rejilla los convierte en agujeros) y quita los
/// istmos de tierra mas finos que ~5 celdas (si no, el suavizado parte la masa).
fn regularize(mask: &mut [bool], w: usize, h: usize) {
    let n = w * h;
    // 1) Agua: solo sobreviven las zonas conectadas con el mar abierto.
    let to_land = dist_to(mask, w, h, true);
    let core: Vec<bool> = (0..n).map(|i| !mask[i] && to_land[i] >= 3.0).collect();
    let (labels, areas) = label(&core, w, h, true);
    let mut open = vec![false; areas.len()];
    for x in 0..w {
        for y in [0, h - 1] {
            let l = labels[y * w + x];
            if l > 0 {
                open[l as usize - 1] = true;
            }
        }
    }
    for y in 0..h {
        for x in [0, w - 1] {
            let l = labels[y * w + x];
            if l > 0 {
                open[l as usize - 1] = true;
            }
        }
    }
    let open_core: Vec<bool> = labels.iter().map(|&l| l > 0 && open[l as usize - 1]).collect();
    let d_open = dist_to(&open_core, w, h, true);
    for i in 0..n {
        if !mask[i] && d_open[i] > 3.5 {
            mask[i] = true;
        }
    }
    // 2) Tierra: se queda lo que esta cerca del nucleo grueso de la masa principal.
    let to_water = dist_to(mask, w, h, false);
    let mut core: Vec<bool> = (0..n).map(|i| mask[i] && to_water[i] >= 2.5).collect();
    keep_largest(&mut core, w, h);
    let d_core = dist_to(&core, w, h, true);
    for i in 0..n {
        if mask[i] && d_core[i] > 3.2 {
            mask[i] = false;
        }
    }
    keep_largest(mask, w, h);
    fill_holes(mask, w, h);
}

// ----------------------------------------------------------- continente

fn continent_attempt(w: usize, h: usize, seed: u32) -> (Vec<bool>, f32) {
    let mut r = Rng::new(mix(seed, 0xC047_1E57));
    let s: Vec<u32> = (0..4).map(|_| r.next_u32() % 100_000).collect();
    let o: Vec<f32> = (0..6).map(|_| r.range(0.0, 50.0)).collect();
    let frac = r.range(0.46, 0.52);
    let mut lobes = Vec::new();
    for _ in 0..(3 + (r.f() * 3.0) as usize) {
        lobes.push(Lobe::at_edge(&mut r, 0.66, 0.20, 0.09, 0.40));
    }
    for _ in 0..(2 + (r.f() * 2.0) as usize) {
        lobes.push(Lobe::at_edge(&mut r, 0.70, 0.30, 0.08, -0.70));
    }
    let (cu, cv) = (r.range(-0.06, 0.06), r.range(-0.06, 0.06));
    let vals: Vec<f32> = (0..w * h)
        .map(|i| {
            let (u, v) = coords(i, w, h, true);
            let wu = (fbm(u * 1.5 + o[0], v * 1.5 + o[1], s[0], 4) - 0.5) * 1.5;
            let wv = (fbm(u * 1.5 + o[2], v * 1.5 + o[3], s[1], 4) - 0.5) * 1.5;
            let (pu, pv) = (u + wu, v + wv);
            let rr = (((pu - cu) / 0.95).powi(2) + ((pv - cv) / 1.0).powi(2)).sqrt();
            let base = 1.0 - rr.powf(1.05);
            let big = fbm(pu * 1.6 + o[4], pv * 1.6 + o[5], s[2], 5) - 0.5;
            let fine = fbm(pu * 5.5, pv * 5.5, s[3], 4) - 0.5;
            let feat: f32 = lobes.iter().map(|l| l.value(pu, pv)).sum();
            base + 0.50 * big + 0.13 * fine + feat - border_penalty(i, w, h)
        })
        .collect();
    let mut mask = threshold_mask(&vals, frac + 0.04);
    keep_largest(&mut mask, w, h);
    fill_holes(&mut mask, w, h);
    regularize(&mut mask, w, h);
    let f = mask.iter().filter(|m| **m).count() as f32 / (w * h) as f32;
    (mask, f)
}

fn add_islands(mask: &mut [bool], w: usize, h: usize, seed: u32) {
    let unit = w.min(h) as f32;
    let mut r = Rng::new(mix(seed, 0x0151_A4D5));
    let want = 3 + (r.f() * 3.0) as usize;
    let dist = dist_to(mask, w, h, true);
    let mut placed: Vec<(f32, f32, f32)> = Vec::new();
    for k in 0..want {
        for _ in 0..80 {
            let rad = unit * r.range(0.032, 0.05);
            let cx = r.range(rad * 1.6 + 6.0, w as f32 - rad * 1.6 - 6.0);
            let cy = r.range(rad * 1.6 + 6.0, h as f32 - rad * 1.6 - 6.0);
            if dist[cy as usize * w + cx as usize] < unit * 0.07 + rad * 1.4 {
                continue;
            }
            if placed
                .iter()
                .any(|&(px, py, pr)| ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() < (pr + rad) * 1.6 + 4.0)
            {
                continue;
            }
            let ns = mix(seed, 0x600D + k as u32);
            let (x0, x1) = ((cx - rad * 1.6).max(0.0) as usize, ((cx + rad * 1.6) as usize).min(w - 1));
            let (y0, y1) = ((cy - rad * 1.6).max(0.0) as usize, ((cy + rad * 1.6) as usize).min(h - 1));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                    let lim = rad * (1.0 + 0.38 * (fbm(x as f32 * 0.13, y as f32 * 0.13, ns, 3) - 0.5) * 2.0);
                    if d < lim {
                        mask[y * w + x] = true;
                    }
                }
            }
            placed.push((cx, cy, rad));
            break;
        }
    }
}

/// 0 a 2 lagos interiores, lo bastante grandes para sobrevivir a la limpieza
/// de areas minimas del render.
fn add_lakes(mask: &mut [bool], w: usize, h: usize, seed: u32) {
    let unit = w.min(h) as f32;
    let mut r = Rng::new(mix(seed, 0x1A4E_5001));
    let n = (r.next_u32() % 3) as usize;
    let dl = dist_to(mask, w, h, false);
    let mut lakes: Vec<(f32, f32, f32)> = Vec::new();
    for k in 0..n {
        for _ in 0..200 {
            let rad = unit * r.range(0.045, 0.065);
            let cx = r.range(rad * 1.6 + 6.0, w as f32 - rad * 1.6 - 6.0);
            let cy = r.range(rad * 1.6 + 6.0, h as f32 - rad * 1.6 - 6.0);
            if dl[cy as usize * w + cx as usize] < rad * 1.8 + unit * 0.04 {
                continue;
            }
            if lakes
                .iter()
                .any(|&(px, py, pr)| ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() < (pr + rad) * 2.0)
            {
                continue;
            }
            let ns = mix(seed, 0x7A4E + k as u32);
            let (x0, x1) = ((cx - rad * 1.5).max(0.0) as usize, ((cx + rad * 1.5) as usize).min(w - 1));
            let (y0, y1) = ((cy - rad * 1.5).max(0.0) as usize, ((cy + rad * 1.5) as usize).min(h - 1));
            for y in y0..=y1 {
                for x in x0..=x1 {
                    let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                    let lim = rad * (1.0 + 0.3 * (fbm(x as f32 * 0.11, y as f32 * 0.11, ns, 3) - 0.5) * 2.0);
                    if d < lim {
                        mask[y * w + x] = false;
                    }
                }
            }
            lakes.push((cx, cy, rad));
            break;
        }
    }
}

fn continent_mask(w: usize, h: usize, seed: u32) -> Vec<bool> {
    let mut best: Option<(Vec<bool>, f32)> = None;
    for attempt in 0..24u32 {
        let (m, f) = continent_attempt(w, h, mix(seed, attempt));
        let err = if f < 0.45 {
            0.45 - f
        } else if f > 0.58 {
            f - 0.58
        } else {
            0.0
        };
        let better = best.as_ref().map_or(true, |(_, e)| err < *e);
        if better {
            best = Some((m, err));
        }
        if err == 0.0 {
            break;
        }
    }
    let mut mask = best.map(|b| b.0).unwrap_or_else(|| vec![false; w * h]);
    add_islands(&mut mask, w, h, seed);
    add_lakes(&mut mask, w, h, seed);
    mask
}

// ----------------------------------------------------------------- isla

fn island_mask(w: usize, h: usize, seed: u32) -> Vec<bool> {
    let mut r = Rng::new(mix(seed, 0x1514_A2D0));
    let s: Vec<u32> = (0..4).map(|_| r.next_u32() % 100_000).collect();
    let o: Vec<f32> = (0..6).map(|_| r.range(0.0, 50.0)).collect();
    let frac = r.range(0.15, 0.21);
    let mut lobes = Vec::new();
    for _ in 0..(1 + (r.f() * 2.0) as usize) {
        lobes.push(Lobe::at_edge(&mut r, 0.55, 0.20, 0.10, 0.35));
    }
    lobes.push(Lobe::at_edge(&mut r, 0.55, 0.26, 0.08, -0.55));
    let (cu, cv) = (r.range(-0.10, 0.10), r.range(-0.10, 0.10));
    let vals: Vec<f32> = (0..w * h)
        .map(|i| {
            let (u, v) = coords(i, w, h, true);
            let wu = fbm(u * 1.5 + o[0], v * 1.5 + o[1], s[0], 4) - 0.5;
            let wv = fbm(u * 1.5 + o[2], v * 1.5 + o[3], s[1], 4) - 0.5;
            let (pu, pv) = (u + wu * 0.9, v + wv * 0.9);
            let rr = ((pu - cu).powi(2) + (pv - cv).powi(2)).sqrt();
            let base = 1.0 - rr.powf(1.3);
            let big = fbm(pu * 2.2 + o[4], pv * 2.2 + o[5], s[2], 5) - 0.5;
            let fine = fbm(pu * 6.0, pv * 6.0, s[3], 4) - 0.5;
            let feat: f32 = lobes.iter().map(|l| l.value(pu, pv)).sum();
            base + 0.50 * big + 0.14 * fine + feat - border_penalty(i, w, h)
        })
        .collect();
    let mut mask = threshold_mask(&vals, frac + 0.02);
    keep_largest(&mut mask, w, h);
    fill_holes(&mut mask, w, h);
    regularize(&mut mask, w, h);
    mask
}

// --------------------------------------------------------- archipielago

fn archipelago_attempt(w: usize, h: usize, seed: u32, clustered: bool) -> Vec<bool> {
    let unit = w.min(h) as f32;
    let mut r = Rng::new(mix(seed, 0xA4C1_0001));
    let n = 5 + (r.f() * 8.0) as usize;
    let k = 2 + (r.f() * 2.0) as usize;
    let centers: Vec<(f32, f32)> = (0..k)
        .map(|_| (w as f32 * r.range(0.25, 0.75), h as f32 * r.range(0.25, 0.75)))
        .collect();
    let mut islands: Vec<(f32, f32, f32)> = Vec::new();
    for _ in 0..n {
        for _ in 0..80 {
            let rad = unit * (0.035 + 0.075 * r.f().powf(1.8));
            let (cx, cy) = if clustered {
                let c = centers[(r.next_u32() as usize) % centers.len()];
                let jx = (r.f() + r.f() - 1.0) * unit * 0.34;
                let jy = (r.f() + r.f() - 1.0) * unit * 0.30;
                (c.0 + jx, c.1 + jy)
            } else {
                (r.range(0.1, 0.9) * w as f32, r.range(0.1, 0.9) * h as f32)
            };
            let m = rad * 1.7 + 8.0;
            if cx < m || cy < m || cx > w as f32 - m || cy > h as f32 - m {
                continue;
            }
            if islands
                .iter()
                .any(|&(px, py, pr)| ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() < (pr + rad) * 1.45 + 6.0)
            {
                continue;
            }
            islands.push((cx, cy, rad));
            break;
        }
    }
    let mut mask = vec![false; w * h];
    for (k, &(cx, cy, rad)) in islands.iter().enumerate() {
        let ns = mix(seed, 0x15A0 + k as u32);
        let reach = rad * 1.5;
        let (x0, x1) = ((cx - reach).max(0.0) as usize, ((cx + reach) as usize).min(w - 1));
        let (y0, y1) = ((cy - reach).max(0.0) as usize, ((cy + reach) as usize).min(h - 1));
        for y in y0..=y1 {
            for x in x0..=x1 {
                let d = ((x as f32 - cx).powi(2) + (y as f32 - cy).powi(2)).sqrt();
                let lim = rad * (1.0 + 0.35 * (fbm(x as f32 * 0.09, y as f32 * 0.09, ns, 3) - 0.5) * 2.0);
                if d < lim {
                    mask[y * w + x] = true;
                }
            }
        }
    }
    fill_holes(&mut mask, w, h);
    remove_small(&mut mask, w, h, ((w * h) as f32 * 0.0025) as usize);
    mask
}

fn archipelago_mask(w: usize, h: usize, seed: u32) -> Vec<bool> {
    let mut last = vec![false; w * h];
    for attempt in 0..40u32 {
        let m = archipelago_attempt(w, h, mix(seed, attempt), attempt < 30);
        let (areas, _) = mask_stats(&m, w, h);
        if (5..=12).contains(&areas.len()) {
            return m;
        }
        last = m;
    }
    last
}

// --------------------------------------------------------------- salida

/// El rollo del titulo vive fuera de la hoja: solo queda el margen minimo
/// del 6 %, igual que en los otros lados.
pub fn title_scroll_clearance(_w: usize, _h: usize) -> f32 {
    0.06
}

/// Traslada (y, si hace falta, escala de forma uniforme) la tierra para
/// centrarla en la hoja, con un margen minimo del 6 %. Las islas
/// acompanían a la masa principal y se
/// recortan si se salen del marco. `group_all` centra el conjunto (archipielago).
pub fn center_template_mask(mask: &mut [bool], w: usize, h: usize, top_frac: f32, group_all: bool) {
    if w < 8 || h < 8 || mask.len() != w * h {
        return;
    }
    let (labels, areas) = label(mask, w, h, true);
    if areas.is_empty() {
        return;
    }
    let main_id = areas
        .iter()
        .enumerate()
        .max_by_key(|(_, a)| *a)
        .map(|(i, _)| i as u32 + 1)
        .unwrap_or(1);
    let is_anchor = |i: usize| if group_all { mask[i] } else { labels[i] == main_id };
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (w, h, 0usize, 0usize);
    for i in 0..w * h {
        if !is_anchor(i) {
            continue;
        }
        let (x, y) = (i % w, i / w);
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    if min_x > max_x || min_y > max_y {
        return;
    }
    let bw = (max_x + 1 - min_x) as f32;
    let bh = (max_y + 1 - min_y) as f32;
    let cx = min_x as f32 + bw * 0.5;
    let cy = min_y as f32 + bh * 0.5;
    let side = 0.06;
    let top = top_frac.max(side);
    let m6x0 = side * w as f32;
    let m6x1 = (1.0 - side) * w as f32;
    let m6y0 = side * h as f32;
    let m6y1 = (1.0 - side) * h as f32;
    let scale = ((m6x1 - m6x0) / bw.max(1.0)).min((m6y1 - m6y0) / bh.max(1.0)).min(1.0);
    let sbw = bw * scale;
    let sbh = bh * scale;
    let mut tx = (m6x0 + m6x1) * 0.5;
    let mut ty = (top * h as f32 + (1.0 - side) * h as f32) * 0.5;
    let half_w = sbw * 0.5;
    let half_h = sbh * 0.5;
    tx = tx.clamp(m6x0 + half_w, m6x1 - half_w);
    ty = ty.clamp(m6y0 + half_h, m6y1 - half_h);
    if sbh + 1.0 <= ((1.0 - side) * h as f32 - top * h as f32) {
        ty = ty.clamp(top * h as f32 + half_h, m6y1 - half_h);
    }
    let src = mask.to_vec();
    mask.fill(false);
    let inv = if scale > 1e-6 { 1.0 / scale } else { 1.0 };
    for y in 0..h {
        for x in 0..w {
            let sx = cx + (x as f32 + 0.5 - tx) * inv;
            let sy = cy + (y as f32 + 0.5 - ty) * inv;
            let ix = sx.floor() as i32;
            let iy = sy.floor() as i32;
            if ix >= 0 && iy >= 0 && (ix as usize) < w && (iy as usize) < h && src[iy as usize * w + ix as usize] {
                mask[y * w + x] = true;
            }
        }
    }
}

/// Mascara de tierra de la plantilla (`true` = tierra).
pub fn template_mask(t: MapTemplate, w: usize, h: usize, seed: u32) -> Vec<bool> {
    let mut mask = match t {
        MapTemplate::Empty => vec![false; w * h],
        MapTemplate::Island => island_mask(w, h, seed),
        MapTemplate::Continent => continent_mask(w, h, seed),
        MapTemplate::Archipelago => archipelago_mask(w, h, seed),
    };
    if t != MapTemplate::Empty {
        center_template_mask(
            &mut mask,
            w,
            h,
            title_scroll_clearance(w, h),
            t == MapTemplate::Archipelago,
        );
    }
    mask
}

/// Alturas de la plantilla: `LAND_LEVEL` exactamente en la costa y una rampa
/// suave hacia tierra alta / mar profundo.
pub fn template_cells(t: MapTemplate, w: usize, h: usize, seed: u32) -> Vec<f32> {
    if t == MapTemplate::Empty {
        return vec![0.0; w * h];
    }
    let mask = template_mask(t, w, h, seed);
    let to_water = dist_to(&mask, w, h, false);
    let to_land = dist_to(&mask, w, h, true);
    let ramp = (w.min(h) as f32 * 0.05).max(4.0);
    (0..w * h)
        .map(|i| {
            let sd = if mask[i] { to_water[i] - 0.5 } else { -(to_land[i] - 0.5) };
            (LAND_LEVEL + (sd / ramp).clamp(-1.0, 1.0) * 0.5).clamp(0.0, 1.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cartography::{CartographyMap, SheetFormat};

    fn land_mask(m: &CartographyMap) -> Vec<bool> {
        m.cells.iter().map(|&c| c >= LAND_LEVEL).collect()
    }

    const FORMATS: [SheetFormat; 3] = [SheetFormat::Landscape, SheetFormat::Portrait, SheetFormat::LandscapeLarge];

    fn ascii(m: &CartographyMap) -> String {
        let mask = land_mask(m);
        let (sx, sy) = (m.width / 96, m.height / 36);
        let mut s = String::new();
        for y in 0..36 {
            for x in 0..96 {
                s.push(if mask[(y * sy) * m.width + x * sx] { '#' } else { '.' });
            }
            s.push('\n');
        }
        s
    }

    #[test]
    fn continent_is_one_big_mass_with_few_holes() {
        for f in FORMATS {
            for seed in 1..=16u32 {
                let m = CartographyMap::from_template(MapTemplate::Continent, f, seed.wrapping_mul(2_654_435_761));
                let (w, h) = (m.width, m.height);
                let (areas, holes) = mask_stats(&land_mask(&m), w, h);
                let total = (w * h) as f32;
                let main = areas[0] as f32 / total;
                let land: usize = areas.iter().sum();
                assert!((0.40..=0.64).contains(&main), "{f:?} #{seed}: masa principal {main}");
                assert!(areas[0] as f32 >= land as f32 * 0.88, "{f:?} #{seed}: una sola masa principal");
                assert!(areas.len() <= 9, "{f:?} #{seed}: {} masas", areas.len());
                assert!(holes <= 2, "{f:?} #{seed}: {holes} agujeros");
            }
        }
    }

    #[test]
    fn continent_has_offshore_islands_and_is_not_swiss_cheese() {
        let m = CartographyMap::from_template(MapTemplate::Continent, SheetFormat::Landscape, 11);
        println!("{}", ascii(&m));
        let (areas, holes) = mask_stats(&land_mask(&m), m.width, m.height);
        assert!(areas.len() >= 2, "debe haber islas cerca de la costa");
        assert!(holes <= 2);
    }

    #[test]
    fn island_is_single_without_holes() {
        for f in FORMATS {
            for seed in 1..=12u32 {
                let m = CartographyMap::from_template(MapTemplate::Island, f, seed.wrapping_mul(40_503));
                let (areas, holes) = mask_stats(&land_mask(&m), m.width, m.height);
                let frac = areas[0] as f32 / (m.width * m.height) as f32;
                assert_eq!(areas.len(), 1, "{f:?} #{seed}");
                assert_eq!(holes, 0, "{f:?} #{seed}");
                assert!((0.08..=0.30).contains(&frac), "{f:?} #{seed}: fraccion {frac}");
            }
        }
    }

    #[test]
    fn archipelago_has_5_to_12_islands_without_holes() {
        for f in FORMATS {
            for seed in 1..=16u32 {
                let m = CartographyMap::from_template(MapTemplate::Archipelago, f, seed.wrapping_mul(2_246_822_519));
                let (areas, holes) = mask_stats(&land_mask(&m), m.width, m.height);
                assert!((5..=12).contains(&areas.len()), "{f:?} #{seed}: {} islas", areas.len());
                assert_eq!(holes, 0, "{f:?} #{seed}");
            }
        }
    }

    fn main_bbox(mask: &[bool], w: usize, h: usize) -> Option<(usize, usize, usize, usize, f32, f32)> {
        let (labels, areas) = super::label(mask, w, h, true);
        if areas.is_empty() {
            return None;
        }
        let id = areas.iter().enumerate().max_by_key(|(_, a)| *a).map(|(i, _)| i as u32 + 1).unwrap();
        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
        let (mut sx, mut sy, mut n) = (0.0f32, 0.0f32, 0.0f32);
        for i in 0..w * h {
            if labels[i] != id {
                continue;
            }
            let (x, y) = (i % w, i / w);
            x0 = x0.min(x);
            y0 = y0.min(y);
            x1 = x1.max(x);
            y1 = y1.max(y);
            sx += x as f32 + 0.5;
            sy += y as f32 + 0.5;
            n += 1.0;
        }
        (n > 0.0).then_some((x0, y0, x1, y1, sx / n, sy / n))
    }

    #[test]
    fn template_land_is_centered_with_margins() {
        for t in [MapTemplate::Island, MapTemplate::Continent, MapTemplate::Archipelago] {
            for f in SheetFormat::ALL {
                for seed in [1u32, 7, 11, 21] {
                    let m = CartographyMap::from_template(t, f, seed);
                    let (w, h) = (m.width, m.height);
                    let mask = land_mask(&m);
                    assert!(mask.iter().any(|&v| v), "{t:?} {f:?} #{seed}: sin tierra");
                    // Nada de tierra toca el marco.
                    for x in 0..w {
                        assert!(!mask[x] && !mask[(h - 1) * w + x], "{t:?} {f:?} #{seed}: toca el borde");
                    }
                    for y in 0..h {
                        assert!(!mask[y * w] && !mask[y * w + w - 1], "{t:?} {f:?} #{seed}: toca el borde");
                    }
                    let group = t == MapTemplate::Archipelago;
                    let (x0, y0, x1, y1, cx, cy) = if group {
                        let (mut x0, mut y0, mut x1, mut y1) = (w, h, 0usize, 0usize);
                        let (mut sx, mut sy, mut n) = (0.0f32, 0.0f32, 0.0f32);
                        for i in 0..w * h {
                            if !mask[i] {
                                continue;
                            }
                            let (x, y) = (i % w, i / w);
                            x0 = x0.min(x);
                            y0 = y0.min(y);
                            x1 = x1.max(x);
                            y1 = y1.max(y);
                            sx += x as f32 + 0.5;
                            sy += y as f32 + 0.5;
                            n += 1.0;
                        }
                        (x0, y0, x1, y1, sx / n, sy / n)
                    } else {
                        main_bbox(&mask, w, h).expect("masa")
                    };
                    let side = 0.06;
                    let top = title_scroll_clearance(w, h).max(side);
                    let tol = 4.0;
                    let bh = (y1 + 1 - y0) as f32;
                    let can_clear_scroll = bh + 1.0 <= ((1.0 - side) - top) * h as f32;
                    let want_top = if can_clear_scroll { top } else { side };
                    assert!((x0 as f32) + tol >= side * w as f32, "{t:?} {f:?} #{seed}: margen izq {x0}");
                    assert!((y0 as f32) + tol >= want_top * h as f32, "{t:?} {f:?} #{seed}: margen sup {y0} (top {want_top})");
                    assert!((x1 as f32) + 1.0 <= (1.0 - side) * w as f32 + tol, "{t:?} {f:?} #{seed}: margen der {x1}");
                    assert!((y1 as f32) + 1.0 <= (1.0 - side) * h as f32 + tol, "{t:?} {f:?} #{seed}: margen inf {y1}");
                    let tx = 0.5 * w as f32;
                    let box_cx = x0 as f32 + (x1 + 1 - x0) as f32 * 0.5;
                    assert!((box_cx - tx).abs() <= w as f32 * 0.05, "{t:?} {f:?} #{seed}: box_cx {box_cx} vs {tx}");
                    let _ = (cx, cy, top);
                }
            }
        }
    }

    #[test]
    fn templates_are_deterministic_and_seeded() {
        for t in [MapTemplate::Island, MapTemplate::Continent, MapTemplate::Archipelago] {
            let a = template_cells(t, 192, 144, 5);
            let b = template_cells(t, 192, 144, 5);
            let c = template_cells(t, 192, 144, 6);
            assert_eq!(a, b, "{t:?}");
            assert_ne!(a, c, "{t:?}");
        }
    }

    #[test]
    #[ignore]
    fn print_template_previews() {
        let show = |t: MapTemplate, f: SheetFormat, seed: u32| {
            let m = CartographyMap::from_template(t, f, seed);
            let mask = land_mask(&m);
            let (areas, holes) = mask_stats(&mask, m.width, m.height);
            println!("{t:?} {f:?} seed {seed}: masas {} principal {:.2} agujeros {holes}", areas.len(), areas[0] as f32 / (m.width * m.height) as f32);
            let (sx, sy) = (m.width / 64, m.height / 24);
            for y in 0..24 {
                let row: String = (0..64).map(|x| if mask[(y * sy) * m.width + x * sx] { '#' } else { '.' }).collect();
                println!("{row}");
            }
        };
        for s in [11u32, 12, 13] {
            show(MapTemplate::Continent, SheetFormat::Landscape, s);
        }
        show(MapTemplate::Continent, SheetFormat::Portrait, 5);
        show(MapTemplate::Island, SheetFormat::Landscape, 4);
        show(MapTemplate::Archipelago, SheetFormat::Landscape, 4);
    }
}
