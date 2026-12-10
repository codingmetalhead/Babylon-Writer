//! Datos del mapa cartográfico: altura del terreno, sellos y etiquetas.
//!
//! El mapa se guarda como una rejilla de alturas (0 = agua profunda,
//! 1 = tierra alta). El pincel no dibuja trazos: modifica esa rejilla y la
//! suaviza, de modo que las costas nacen como formas orgánicas.

use eframe::egui::{pos2, ColorImage, Pos2};
use serde::{Deserialize, Serialize};

pub const MAP_W: usize = 384;
pub const MAP_H: usize = 288;
pub const LAND_LEVEL: f32 = 0.5;

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum ElementKind {
    Mountain,
    MountainRange,
    Hill,
    Tree,
    Forest,
    Castle,
    Tower,
    Crown,
    Banner,
    Skull,
    Ship,
    /// Solo existe en mapas antiguos: al cargar se descarta (la rosa de los
    /// vientos es una opción del mapa, no un sello).
    Compass,
    Label,
    Town,
}

impl ElementKind {
    pub const STAMPS: [ElementKind; 12] = [
        ElementKind::Mountain,
        ElementKind::MountainRange,
        ElementKind::Hill,
        ElementKind::Tree,
        ElementKind::Forest,
        ElementKind::Castle,
        ElementKind::Tower,
        ElementKind::Town,
        ElementKind::Crown,
        ElementKind::Banner,
        ElementKind::Skull,
        ElementKind::Ship,
    ];

    /// Sello de tinta que se dibuja dentro de la textura del mapa.
    pub fn is_ink(self) -> bool {
        !matches!(self, ElementKind::Compass | ElementKind::Label)
    }

    /// Tipo de sello individual (los grupos usan el de sus miembros).
    pub fn ink_kind(self) -> Option<InkKind> {
        Some(match self {
            ElementKind::Mountain | ElementKind::MountainRange => InkKind::Mountain,
            ElementKind::Hill => InkKind::Hill,
            ElementKind::Tree | ElementKind::Forest => InkKind::Tree,
            ElementKind::Castle => InkKind::Castle,
            ElementKind::Tower => InkKind::Tower,
            ElementKind::Town => InkKind::Town,
            ElementKind::Crown => InkKind::Crown,
            ElementKind::Banner => InkKind::Banner,
            ElementKind::Skull => InkKind::Skull,
            ElementKind::Ship => InkKind::Ship,
            ElementKind::Compass | ElementKind::Label => return None,
        })
    }
}

/// Tipo de sello de tinta (estilo viñeta antigua).
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub enum InkKind {
    Mountain,
    Hill,
    Tree,
    Castle,
    Tower,
    Town,
    Crown,
    Banner,
    Skull,
    Ship,
}

impl InkKind {
    #[allow(dead_code)]
    pub const ALL: [InkKind; 10] = [
        InkKind::Mountain,
        InkKind::Hill,
        InkKind::Tree,
        InkKind::Castle,
        InkKind::Tower,
        InkKind::Town,
        InkKind::Crown,
        InkKind::Banner,
        InkKind::Skull,
        InkKind::Ship,
    ];

    /// Tamaño base, como fracción del ancho del mapa.
    pub fn base_size(self) -> f32 {
        match self {
            InkKind::Mountain => 0.024,
            InkKind::Hill => 0.022,
            InkKind::Tree => 0.0125,
            InkKind::Castle => 0.034,
            InkKind::Tower => 0.028,
            InkKind::Town => 0.034,
            InkKind::Crown => 0.026,
            InkKind::Banner => 0.028,
            InkKind::Skull => 0.024,
            InkKind::Ship => 0.032,
        }
    }
    /// Separación mínima entre sellos, relativa al tamaño.
    fn spacing(self) -> f32 {
        match self {
            InkKind::Mountain => 0.9,
            InkKind::Hill => 1.0,
            InkKind::Tree => 0.62,
            _ => 1.2,
        }
    }
}

/// Sello de tinta: tipo, pie (coordenadas normalizadas), tamaño (fracción
/// del ancho) y semilla de su forma.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
pub struct InkStamp {
    pub kind: InkKind,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub seed: u32,
}

/// Modo de la herramienta de sellos.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StampMode {
    Click,
    Scatter,
    Erase,
}

/// Celdas del mapa, esquinas inclusivas: `(x0, y0, x1, y1)`.
pub type CellRect = (i32, i32, i32, i32);
/// Rectángulo en coordenadas normalizadas (0..1): `(x0, y0, x1, y1)`.
pub type NormRect = (f32, f32, f32, f32);

fn union_cells(a: Option<CellRect>, b: CellRect) -> CellRect {
    match a {
        None => b,
        Some(a) => (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)),
    }
}

fn union_norm(a: Option<NormRect>, b: NormRect) -> NormRect {
    match a {
        None => b,
        Some(a) => (a.0.min(b.0), a.1.min(b.1), a.2.max(b.2), a.3.max(b.3)),
    }
}

/// Formato de la hoja. Define el tamaño de la rejilla (y por tanto de la
/// imagen a resolución completa: 3 píxeles por celda).
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum SheetFormat {
    /// Vertical (864 × 1152).
    Portrait,
    /// Horizontal (1152 × 864).
    #[default]
    Landscape,
    /// Horizontal grande (1728 × 1152).
    LandscapeLarge,
    /// Vertical grande (1152 × 1728).
    PortraitLarge,
}

impl SheetFormat {
    pub const ALL: [SheetFormat; 4] = [
        SheetFormat::Portrait,
        SheetFormat::Landscape,
        SheetFormat::LandscapeLarge,
        SheetFormat::PortraitLarge,
    ];

    /// Rejilla `(ancho, alto)` en celdas.
    pub fn cells(self) -> (usize, usize) {
        match self {
            SheetFormat::Portrait => (288, 384),
            SheetFormat::Landscape => (MAP_W, MAP_H),
            SheetFormat::LandscapeLarge => (576, 384),
            SheetFormat::PortraitLarge => (384, 576),
        }
    }

    /// Tamaño de la imagen a resolución completa.
    pub fn pixels(self) -> (usize, usize) {
        let (w, h) = self.cells();
        (w * 3, h * 3)
    }
}

/// Estilo de un rótulo.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum LabelStyle {
    /// Título del mapa: grande y decorativo.
    Title,
    /// Región: mayúsculas espaciadas, en tinta.
    Region,
    /// Lugar: pequeño.
    #[default]
    Place,
    /// Mar: cursiva espaciada.
    Sea,
}

impl LabelStyle {
    pub const ALL: [LabelStyle; 4] = [LabelStyle::Title, LabelStyle::Region, LabelStyle::Place, LabelStyle::Sea];
}

/// Marco de un rótulo.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug, Default)]
pub enum LabelFrame {
    #[default]
    Plain,
    /// Cartela de doble línea con esquinas cortadas.
    Cartouche,
    /// Cinta con colas.
    Ribbon,
    /// Rollo de pergamino con los extremos enrollados.
    Scroll,
}

impl LabelFrame {
    pub const ALL: [LabelFrame; 4] = [LabelFrame::Plain, LabelFrame::Cartouche, LabelFrame::Ribbon, LabelFrame::Scroll];
}

pub const MAX_STAMPS: usize = 20_000;

fn mix_seed(a: u32, b: u32) -> u32 {
    let mut h = a ^ b.rotate_left(13) ^ 0x2545_F491;
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^ (h >> 16)
}

#[derive(Clone, Serialize, Deserialize)]
pub struct MapElement {
    pub kind: ElementKind,
    /// Coordenadas normalizadas (0..1) dentro del mapa.
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    #[serde(default)]
    pub text: String,
    /// Estilo del rótulo (solo para `Label`).
    #[serde(default)]
    pub style: LabelStyle,
    #[serde(default)]
    pub frame: LabelFrame,
    /// Giro en grados (se limita a ±45).
    #[serde(default)]
    pub angle: f32,
}

impl MapElement {
    pub fn label(x: f32, y: f32, text: String, style: LabelStyle, frame: LabelFrame, scale: f32, angle: f32) -> Self {
        Self {
            kind: ElementKind::Label,
            x,
            y,
            scale,
            text,
            style,
            frame,
            angle,
        }
    }
}

/// Estilo de render del mapa. Se guarda en el `.novel`; los mapas antiguos
/// (sin estos campos) cargan con los valores por defecto.
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct MapStyle {
    /// Semilla del ruido de la costa y del pergamino.
    pub seed: u32,
    /// Rugosidad de la costa (0–1).
    pub roughness: f32,
    /// Islotes junto a la costa (0–1).
    pub islets: f32,
    /// Líneas de onda en el mar (0–4).
    pub ripples: u8,
    /// Intensidad de la viñeta (0–1).
    pub vignette: f32,
    /// Líneas de rumbo desde la rosa de los vientos.
    pub rhumb: bool,
    /// 32 rumbos en vez de 16.
    pub rhumb32: bool,
}

impl Default for MapStyle {
    fn default() -> Self {
        Self {
            seed: 0x5EED_1A7D,
            roughness: 0.6,
            islets: 0.2,
            ripples: 3,
            vignette: 0.6,
            rhumb: true,
            rhumb32: false,
        }
    }
}

impl MapStyle {
    pub fn sanitize(&mut self) {
        let d = Self::default();
        if !self.roughness.is_finite() {
            self.roughness = d.roughness;
        }
        if !self.islets.is_finite() {
            self.islets = d.islets;
        }
        if !self.vignette.is_finite() {
            self.vignette = d.vignette;
        }
        self.roughness = self.roughness.clamp(0.0, 1.0);
        self.islets = self.islets.clamp(0.0, 1.0);
        self.vignette = self.vignette.clamp(0.0, 1.0);
        self.ripples = self.ripples.min(4);
    }
}

#[derive(Clone, Serialize, Deserialize)]
pub struct CartographyMap {
    pub width: usize,
    pub height: usize,
    /// Altura de cada celda, de 0 (agua) a 1 (tierra alta).
    pub cells: Vec<f32>,
    #[serde(default)]
    pub elements: Vec<MapElement>,
    #[serde(default)]
    pub style: MapStyle,
    /// Sellos de tinta (montañas, colinas, árboles) dibujados en la textura.
    #[serde(default)]
    pub stamps: Vec<InkStamp>,
    /// Formato de la hoja. Los mapas antiguos cargan como horizontal.
    #[serde(default)]
    pub format: SheetFormat,
    /// Contenido fuera de la hoja actual (al achicar el formato). Los mapas
    /// antiguos cargan sin esto.
    #[serde(default, skip_serializing_if = "OffSheet::is_empty")]
    pub off: OffSheet,
    /// Titulo del mapa en un rollo de pergamino. Los mapas antiguos cargan
    /// sin rollo; los nuevos lo traen activado.
    #[serde(default = "TitleScroll::off")]
    pub scroll: TitleScroll,
    /// Plantilla con la que se creo el mapa (para regenerar su tierra).
    #[serde(default)]
    pub template: Option<TemplateInfo>,
}

/// Lo que queda fuera de la hoja, en coordenadas de mundo (celdas relativas
/// al centro). `*_slots` guarda la posición de cada uno en la lista completa
/// para que el orden de dibujo no cambie al volver.
#[derive(Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct OffSheet {
    pub w: usize,
    pub h: usize,
    /// Lienzo completo del mundo (centrado), solo si hay tierra afuera.
    pub cells: Vec<f32>,
    pub stamps: Vec<InkStamp>,
    pub stamp_slots: Vec<u32>,
    pub elements: Vec<MapElement>,
    pub element_slots: Vec<u32>,
}

impl OffSheet {
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty() && self.stamps.is_empty() && self.elements.is_empty()
    }

    fn sanitize(&mut self) {
        if self.cells.len() != self.w.saturating_mul(self.h) || self.w == 0 || self.h == 0 {
            self.cells.clear();
            self.w = 0;
            self.h = 0;
        }
        for c in &mut self.cells {
            *c = if c.is_finite() { c.clamp(0.0, 1.0) } else { 0.0 };
        }
        let ok = |s: &InkStamp| s.x.is_finite() && s.y.is_finite() && s.size.is_finite();
        if self.stamp_slots.len() != self.stamps.len() || self.stamps.iter().any(|s| !ok(s)) {
            self.stamps.retain(ok);
            self.stamp_slots = vec![u32::MAX; self.stamps.len()];
        }
        let ok_e = |e: &MapElement| e.x.is_finite() && e.y.is_finite() && e.scale.is_finite();
        if self.element_slots.len() != self.elements.len() || self.elements.iter().any(|e| !ok_e(e)) {
            self.elements.retain(ok_e);
            self.element_slots = vec![u32::MAX; self.elements.len()];
        }
    }
}

/// Mezcla la lista de la hoja con la de afuera respetando la posición
/// guardada de cada elemento de afuera.
fn merge_slots<T>(sheet: Vec<T>, off: Vec<T>, slots: &[u32]) -> Vec<T> {
    let n = sheet.len() + off.len();
    let mut out = Vec::with_capacity(n);
    let mut si = sheet.into_iter().peekable();
    let mut oi = off.into_iter().zip(slots.iter().copied().chain(std::iter::repeat(u32::MAX))).peekable();
    for i in 0..n {
        let take_off = match oi.peek() {
            Some(&(_, slot)) => slot as usize <= i || si.peek().is_none(),
            None => false,
        };
        if take_off {
            out.push(oi.next().unwrap().0);
        } else if let Some(v) = si.next() {
            out.push(v);
        }
    }
    out
}

fn blit_centered(src: &[f32], sw: usize, sh: usize, dst: &mut [f32], dw: usize, dh: usize) {
    let (ox, oy) = ((dw - sw.min(dw)) / 2, (dh - sh.min(dh)) / 2);
    for y in 0..sh.min(dh) {
        let d = (oy + y) * dw + ox;
        dst[d..d + sw.min(dw)].copy_from_slice(&src[y * sw..y * sw + sw.min(dw)]);
    }
}

fn crop_centered(src: &[f32], sw: usize, sh: usize, dst: &mut [f32], dw: usize, dh: usize) {
    // `src` siempre cubre a `dst` (el lienzo es la unión de las hojas).
    let (ox, oy) = ((sw - dw) / 2, (sh - dh) / 2);
    for y in 0..dh {
        let s = (oy + y) * sw + ox;
        dst[y * dw..y * dw + dw].copy_from_slice(&src[s..s + dw]);
    }
}

impl Default for CartographyMap {
    fn default() -> Self {
        Self::new()
    }
}

impl CartographyMap {
    pub fn new() -> Self {
        Self::new_with(SheetFormat::default())
    }

    pub fn new_with(format: SheetFormat) -> Self {
        let (width, height) = format.cells();
        Self {
            width,
            height,
            cells: vec![0.0; width * height],
            elements: Vec::new(),
            style: MapStyle::default(),
            stamps: Vec::new(),
            format,
            off: OffSheet::default(),
            scroll: TitleScroll::default(),
            template: None,
        }
    }

    /// Cambia el formato de la hoja sin reescalar nada: el contenido vive en
    /// un sistema de mundo fijo (1 unidad = 1 celda, centrado en el centro de
    /// la hoja) y la hoja solo define cuánto se ve alrededor. Al pasar a una
    /// hoja más chica, lo que queda afuera se guarda en [`OffSheet`] y vuelve
    /// intacto al agrandarla: A→B→A deja el mapa igual. La rejilla nunca se
    /// remuestrea (solo se copia y se recorta).
    pub fn set_format(&mut self, f: SheetFormat) {
        let (nw, nh) = f.cells();
        let (w, h) = (self.width.max(1), self.height.max(1));
        if self.width == nw && self.height == nh {
            self.format = f;
            return;
        }
        if self.cells.len() != w * h {
            self.cells = vec![0.0; w * h];
        }
        let off = std::mem::take(&mut self.off);
        let off_ok = off.w > 0 && off.h > 0 && off.cells.len() == off.w * off.h;
        // 1. Lienzo del mundo: lo guardado afuera + la hoja actual encima.
        let cw = w.max(nw).max(if off_ok { off.w } else { 0 });
        let ch = h.max(nh).max(if off_ok { off.h } else { 0 });
        let mut canvas = vec![0.0f32; cw * ch];
        if off_ok {
            blit_centered(&off.cells, off.w, off.h, &mut canvas, cw, ch);
        }
        blit_centered(&self.cells, w, h, &mut canvas, cw, ch);
        // 2. Sellos y rótulos en coordenadas de mundo, en su orden original.
        let sheet_st: Vec<InkStamp> = self
            .stamps
            .drain(..)
            .map(|s| InkStamp {
                x: (s.x - 0.5) * w as f32,
                y: (s.y - 0.5) * h as f32,
                size: s.size * w as f32,
                ..s
            })
            .collect();
        let stamps = merge_slots(sheet_st, off.stamps, &off.stamp_slots);
        let sheet_el: Vec<MapElement> = self
            .elements
            .drain(..)
            .map(|mut e| {
                e.x = (e.x - 0.5) * w as f32;
                e.y = (e.y - 0.5) * h as f32;
                e.scale *= w as f32;
                e
            })
            .collect();
        let elements = merge_slots(sheet_el, off.elements, &off.element_slots);
        // 3. Hoja nueva: recorte centrado del lienzo.
        let mut cells = vec![0.0f32; nw * nh];
        crop_centered(&canvas, cw, ch, &mut cells, nw, nh);
        let (fw, fh) = (nw as f32, nh as f32);
        let mut out = OffSheet::default();
        for (i, s) in stamps.into_iter().enumerate() {
            let x = s.x / fw + 0.5;
            let y = s.y / fh + 0.5;
            if (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) {
                self.stamps.push(InkStamp { x, y, size: s.size / fw, ..s });
            } else {
                out.stamp_slots.push(i as u32);
                out.stamps.push(s);
            }
        }
        for (i, mut e) in elements.into_iter().enumerate() {
            let x = e.x / fw + 0.5;
            let y = e.y / fh + 0.5;
            if (0.0..=1.0).contains(&x) && (0.0..=1.0).contains(&y) {
                e.x = x;
                e.y = y;
                e.scale /= fw;
                self.elements.push(e);
            } else {
                out.element_slots.push(i as u32);
                out.elements.push(e);
            }
        }
        // Solo se guarda el lienzo si hay tierra fuera de la hoja nueva.
        let (ox0, oy0) = ((cw - nw) / 2, (ch - nh) / 2);
        let outside_land = (0..ch).any(|y| {
            (0..cw).any(|x| {
                let inside = x >= ox0 && x < ox0 + nw && y >= oy0 && y < oy0 + nh;
                !inside && canvas[y * cw + x] > 0.01
            })
        });
        if outside_land {
            out.w = cw;
            out.h = ch;
            out.cells = canvas;
        }
        self.off = out;
        self.width = nw;
        self.height = nh;
        self.cells = cells;
        self.format = f;
        if self.scroll.is_centered() {
            self.scroll.x = 0.5;
            self.scroll.centered = true;
        }
    }

    pub fn sanitize(&mut self) {
        let valid = self.width > 8
            && self.height > 8
            && self.cells.len() == self.width.saturating_mul(self.height);
        if !valid {
            let style = self.style;
            let stamps = std::mem::take(&mut self.stamps);
            let off = std::mem::take(&mut self.off);
            let scroll = std::mem::take(&mut self.scroll);
            let template = self.template.take();
            *self = Self::new_with(self.format);
            self.style = style;
            self.stamps = stamps;
            self.off = off;
            self.scroll = scroll;
            self.template = template;
        }
        self.off.sanitize();
        self.scroll.sanitize();
        // Los sellos viejos (montañas, árboles, castillos…) pasan a sellos de
        // tinta; el sello de compás ya no existe y se descarta.
        if self.elements.iter().any(|e| e.kind != ElementKind::Label) {
            let old = std::mem::take(&mut self.elements);
            for e in old {
                if e.kind == ElementKind::Label {
                    self.elements.push(e);
                } else if e.kind.is_ink() {
                    let x = if e.x.is_finite() { e.x.clamp(0.0, 1.0) } else { 0.5 };
                    let y = if e.y.is_finite() { e.y.clamp(0.0, 1.0) } else { 0.5 };
                    let seed = mix_seed(x.to_bits(), y.to_bits());
                    let scale = if e.scale.is_finite() { e.scale.clamp(0.2, 6.0) } else { 1.0 };
                    self.place_ink(e.kind, x, y, scale, seed);
                    // Un castillo con nombre conserva el nombre como rótulo.
                    if !e.text.trim().is_empty() {
                        self.elements.push(MapElement::label(
                            x,
                            (y + 0.035).min(1.0),
                            e.text,
                            LabelStyle::Place,
                            LabelFrame::Plain,
                            1.0,
                            0.0,
                        ));
                    }
                }
            }
        }
        self.stamps
            .retain(|s| s.x.is_finite() && s.y.is_finite() && s.size.is_finite());
        for s in &mut self.stamps {
            s.x = s.x.clamp(0.0, 1.0);
            s.y = s.y.clamp(0.0, 1.0);
            s.size = s.size.clamp(0.002, 0.2);
        }
        self.stamps.truncate(MAX_STAMPS);
        self.style.sanitize();
        for h in &mut self.cells {
            if !h.is_finite() {
                *h = 0.0;
            }
            *h = h.clamp(0.0, 1.0);
        }
        self.elements.retain(|e| e.kind != ElementKind::Label || !e.text.trim().is_empty());
        for e in &mut self.elements {
            e.x = e.x.clamp(0.0, 1.0);
            e.y = e.y.clamp(0.0, 1.0);
            if !e.scale.is_finite() {
                e.scale = 1.0;
            }
            e.scale = e.scale.clamp(0.2, 6.0);
            if !e.angle.is_finite() {
                e.angle = 0.0;
            }
            e.angle = e.angle.clamp(-45.0, 45.0);
        }
    }

    /// Un mapa sin tierra ni sellos no hace falta guardarlo en el `.novel`.
    pub fn is_pristine(&self) -> bool {
        self.elements.is_empty()
            && self.stamps.is_empty()
            && self.format == SheetFormat::default()
            && self.off.is_empty()
            && self.scroll == TitleScroll::default()
            && !self.cells.iter().any(|&h| h >= LAND_LEVEL)
    }

    fn aspect(&self) -> f32 {
        self.height.max(1) as f32 / self.width.max(1) as f32
    }

    /// Coloca con un clic un sello de tinta (`kind` debe ser de tinta).
    /// Cordillera y bosque generan un grupo. Devuelve cuántos agregó.
    pub fn place_ink(&mut self, kind: ElementKind, nx: f32, ny: f32, scale: f32, seed: u32) -> usize {
        let mut r = crate::cartography_stamps::Rng::new(seed);
        let asp = self.aspect();
        let before = self.stamps.len();
        let push = |stamps: &mut Vec<InkStamp>, k: InkKind, x: f32, y: f32, size: f32, sd: u32| {
            if stamps.len() < MAX_STAMPS {
                stamps.push(InkStamp {
                    kind: k,
                    x: x.clamp(0.0, 1.0),
                    y: y.clamp(0.0, 1.0),
                    size,
                    seed: sd,
                });
            }
        };
        match kind {
            ElementKind::MountainRange => {
                let base = InkKind::Mountain.base_size() * scale;
                let n = 3 + (r.f() * 3.0) as usize;
                for i in 0..n {
                    let f = i as f32 / (n - 1) as f32 - 0.5;
                    let x = nx + f * base * 0.95 * n as f32 + r.range(-0.15, 0.15) * base;
                    let y = ny + r.range(-0.35, 0.35) * base / asp;
                    let size = base * r.range(0.8, 1.15) * (1.0 - f.abs() * 0.4);
                    push(&mut self.stamps, InkKind::Mountain, x, y, size, r.next_u32());
                }
            }
            ElementKind::Forest => {
                let base = InkKind::Tree.base_size() * scale;
                let rad = base * 2.6;
                let min_d = base * 0.62;
                let mut pts: Vec<(f32, f32)> = Vec::new();
                for _ in 0..80 {
                    if pts.len() >= 12 {
                        break;
                    }
                    let a = r.range(0.0, std::f32::consts::TAU);
                    let d = rad * r.f().sqrt();
                    let (dx, dy) = (a.cos() * d, a.sin() * d * 0.7);
                    if pts
                        .iter()
                        .all(|&(px, py)| ((px - dx).powi(2) + (py - dy).powi(2)).sqrt() >= min_d)
                    {
                        pts.push((dx, dy));
                    }
                }
                for (dx, dy) in pts {
                    let size = base * r.range(0.85, 1.15);
                    push(&mut self.stamps, InkKind::Tree, nx + dx, ny + dy / asp, size, r.next_u32());
                }
            }
            ElementKind::Compass | ElementKind::Label => {}
            _ => {
                let Some(k) = kind.ink_kind() else {
                    return 0;
                };
                let size = k.base_size() * scale * r.range(0.92, 1.08);
                push(&mut self.stamps, k, nx, ny, size, r.next_u32());
            }
        }
        self.stamps.len() - before
    }

    /// Pincel de dispersión: agrega sellos alrededor de `(nx, ny)` con
    /// separación tipo Poisson, solo donde `fits(x, y, size)` lo permite.
    #[allow(clippy::too_many_arguments)]
    pub fn scatter_stamps(
        &mut self,
        kind: InkKind,
        nx: f32,
        ny: f32,
        radius: f32,
        size_mult: f32,
        density: f32,
        rng: &mut u32,
        fits: &dyn Fn(f32, f32, f32) -> bool,
    ) -> usize {
        let density = density.clamp(0.05, 1.0);
        let asp = self.aspect();
        *rng = mix_seed(*rng, 0x51ED_27A3);
        let mut r = crate::cartography_stamps::Rng::new(*rng);
        let spacing = kind.spacing() * (1.4 - 0.7 * density);
        let tries = 4 + (density * 10.0) as usize;
        let mut added = 0;
        for _ in 0..tries {
            if added >= 3 || self.stamps.len() >= MAX_STAMPS {
                break;
            }
            let a = r.range(0.0, std::f32::consts::TAU);
            let d = radius * r.f().sqrt();
            let x = nx + a.cos() * d;
            let y = ny + a.sin() * d / asp;
            if !(0.0..=1.0).contains(&x) || !(0.0..=1.0).contains(&y) {
                continue;
            }
            let size = kind.base_size() * size_mult * r.range(0.82, 1.18);
            let ok = self.stamps.iter().all(|o| {
                let dx = o.x - x;
                let dy = (o.y - y) * asp;
                let min_d = (size + o.size) * 0.5 * spacing;
                dx * dx + dy * dy >= min_d * min_d
            });
            if ok && fits(x, y, size) {
                self.stamps.push(InkStamp {
                    kind,
                    x,
                    y,
                    size,
                    seed: r.next_u32(),
                });
                added += 1;
            }
        }
        added
    }

    /// Borra los sellos de tinta cuyo pie cae dentro del radio.
    #[allow(dead_code)]
    pub fn erase_stamps(&mut self, nx: f32, ny: f32, radius: f32) -> usize {
        self.erase_stamps_rect(nx, ny, radius).0
    }

    /// Como [`Self::erase_stamps`], y además devuelve la zona (normalizada)
    /// que ocupaban los sellos borrados, para refrescar solo esa parte.
    pub fn erase_stamps_rect(&mut self, nx: f32, ny: f32, radius: f32) -> (usize, Option<NormRect>) {
        let asp = self.aspect();
        let aw = 1.0 / asp.max(1e-3);
        let mut rect: Option<NormRect> = None;
        let mut gone = 0;
        self.stamps.retain(|s| {
            let dx = s.x - nx;
            let dy = (s.y - ny) * asp;
            let keep = dx * dx + dy * dy > radius * radius;
            if !keep {
                gone += 1;
                rect = Some(union_norm(rect, crate::cartography_stamps::norm_extent(s, aw)));
            }
            keep
        });
        (gone, rect)
    }

    /// Zona (normalizada) que ocupan los sellos `stamps[from..]`.
    pub fn stamps_rect(&self, from: usize) -> Option<NormRect> {
        let aw = self.width.max(1) as f32 / self.height.max(1) as f32;
        let mut rect = None;
        for s in self.stamps.iter().skip(from) {
            rect = Some(union_norm(rect, crate::cartography_stamps::norm_extent(s, aw)));
        }
        rect
    }

    fn cell(&self, x: i32, y: i32) -> f32 {
        let x = x.clamp(0, self.width as i32 - 1) as usize;
        let y = y.clamp(0, self.height as i32 - 1) as usize;
        self.cells[y * self.width + x]
    }

    /// Pinta tierra (`add`) o la resta con un pincel redondo y ruidoso.
    /// Devuelve las celdas modificadas (esquinas inclusivas).
    pub fn paint(&mut self, nx: f32, ny: f32, radius: f32, strength: f32, add: bool) -> Option<CellRect> {
        if self.width < 2 || self.height < 2 {
            return None;
        }
        let cx = nx.clamp(0.0, 1.0) * self.width as f32;
        let cy = ny.clamp(0.0, 1.0) * self.height as f32;
        let r = (radius.clamp(0.004, 0.3) * self.width as f32).max(2.0);
        let x0 = (cx - r).floor().max(0.0) as i32;
        let x1 = (cx + r).ceil().min(self.width as f32 - 1.0) as i32;
        let y0 = (cy - r).floor().max(0.0) as i32;
        let y1 = (cy + r).ceil().min(self.height as f32 - 1.0) as i32;
        let inv_r = 1.0 / r;
        let strength = strength.clamp(0.05, 1.0);

        for y in y0..=y1 {
            for x in x0..=x1 {
                let dx = (x as f32 + 0.5 - cx) * inv_r;
                let dy = (y as f32 + 0.5 - cy) * inv_r;
                let n = fbm(x as f32 * 0.085, y as f32 * 0.085, 101) - 0.5;
                let d = (dx * dx + dy * dy).sqrt() + n * 0.34;
                if d >= 1.0 {
                    continue;
                }
                let falloff = (1.0 - d * d).max(0.0).powf(1.55);
                let amount = (falloff * strength * 1.8).clamp(0.0, 1.0);
                let i = y as usize * self.width + x as usize;
                if add {
                    self.cells[i] = (self.cells[i] + amount * (1.0 - self.cells[i])).clamp(0.0, 1.0);
                } else {
                    self.cells[i] = (self.cells[i] - amount).clamp(0.0, 1.0);
                }
            }
        }

        // Suavizado: convierte el círculo del pincel en una costa irregular.
        self.smooth_region(x0 - 2, y0 - 2, x1 + 2, y1 + 2, 2);

        // Un poco de ruido solo en la franja de costa para que no sea redonda.
        for y in y0..=y1 {
            for x in x0..=x1 {
                let i = y as usize * self.width + x as usize;
                let c = self.cells[i];
                if c > 0.18 && c < 0.82 {
                    let n = fbm(x as f32 * 0.21, y as f32 * 0.21, 37) - 0.5;
                    self.cells[i] = (c + n * 0.055).clamp(0.0, 1.0);
                }
            }
        }
        let (mw, mh) = (self.width as i32 - 1, self.height as i32 - 1);
        Some(((x0 - 2).clamp(0, mw), (y0 - 2).clamp(0, mh), (x1 + 2).clamp(0, mw), (y1 + 2).clamp(0, mh)))
    }

    fn smooth_region(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, passes: usize) {
        let w = self.width as i32;
        let h = self.height as i32;
        let x0 = x0.clamp(0, w - 1);
        let y0 = y0.clamp(0, h - 1);
        let x1 = x1.clamp(0, w - 1);
        let y1 = y1.clamp(0, h - 1);
        let rw = (x1 - x0 + 1) as usize;
        let rh = (y1 - y0 + 1) as usize;
        if rw < 3 || rh < 3 {
            return;
        }
        let mut buf = vec![0.0f32; rw * rh];
        for _ in 0..passes {
            for yy in 0..rh {
                for xx in 0..rw {
                    let gx = x0 + xx as i32;
                    let gy = y0 + yy as i32;
                    let mut sum = 0.0;
                    for oy in -1..=1 {
                        for ox in -1..=1 {
                            sum += self.cell(gx + ox, gy + oy);
                        }
                    }
                    buf[yy * rw + xx] = sum / 9.0;
                }
            }
            for yy in 0..rh {
                for xx in 0..rw {
                    let gx = (x0 + xx as i32) as usize;
                    let gy = (y0 + yy as i32) as usize;
                    self.cells[gy * self.width + gx] = buf[yy * rw + xx];
                }
            }
        }
    }

    #[allow(dead_code)]
    /// Segmentos de costa normalizados, para dibujar la línea de tinta.
    pub fn coast_segments(&self) -> Vec<(Pos2, Pos2)> {
        let mut out = Vec::new();
        if self.width < 2 || self.height < 2 {
            return out;
        }
        let w = self.width;
        let h = self.height;
        let inv = eframe::egui::vec2(1.0 / w as f32, 1.0 / h as f32);
        for y in 0..h - 1 {
            for x in 0..w - 1 {
                let h0 = self.cells[y * w + x];
                let h1 = self.cells[y * w + x + 1];
                let h2 = self.cells[(y + 1) * w + x + 1];
                let h3 = self.cells[(y + 1) * w + x];
                let p0 = pos2(x as f32, y as f32);
                let p1 = pos2(x as f32 + 1.0, y as f32);
                let p2 = pos2(x as f32 + 1.0, y as f32 + 1.0);
                let p3 = pos2(x as f32, y as f32 + 1.0);
                let mut pts: [Option<Pos2>; 4] = [None; 4];
                let mut n = 0usize;
                let mut edge = |a: Pos2, ha: f32, b: Pos2, hb: f32, pts: &mut [Option<Pos2>; 4]| {
                    if (ha < LAND_LEVEL) != (hb < LAND_LEVEL) {
                        let t = ((LAND_LEVEL - ha) / (hb - ha)).clamp(0.0, 1.0);
                        pts[n] = Some(a + (b - a) * t);
                        n += 1;
                    }
                };
                edge(p0, h0, p1, h1, &mut pts);
                edge(p1, h1, p2, h2, &mut pts);
                edge(p2, h2, p3, h3, &mut pts);
                edge(p3, h3, p0, h0, &mut pts);
                // Costa a mano: desplazamos cada punto con ruido suave para
                // que la línea no salga recta ni geométrica.
                let norm = |p: Pos2| {
                    let p = pos2(p.x * inv.x, p.y * inv.y);
                    let dx = value_noise(p.x * 17.0, p.y * 17.0, 71) - 0.5;
                    let dy = value_noise(p.x * 17.0, p.y * 17.0, 131) - 0.5;
                    let fx = value_noise(p.x * 83.0, p.y * 83.0, 17) - 0.5;
                    let fy = value_noise(p.x * 83.0, p.y * 83.0, 53) - 0.5;
                    pos2(
                        p.x + dx * 0.0050 + fx * 0.0013,
                        p.y + dy * 0.0050 + fy * 0.0013,
                    )
                };
                if n == 2 {
                    if let (Some(a), Some(b)) = (pts[0], pts[1]) {
                        out.push((norm(a), norm(b)));
                    }
                } else if n == 4 {
                    for k in [0usize, 2] {
                        if let (Some(a), Some(b)) = (pts[k], pts[k + 1]) {
                            out.push((norm(a), norm(b)));
                        }
                    }
                }
            }
        }
        out
    }

    /// Convierte la rejilla de alturas en la textura de pergamino (calidad completa).
    pub fn render(&self) -> ColorImage {
        crate::cartography_render::render_map(self)
    }
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn hash_noise(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32)
        .wrapping_mul(0x27d4_eb2d)
        ^ (y as u32).wrapping_mul(0x1656_67b1)
        ^ seed.wrapping_mul(0x9e37_79b1);
    h ^= h >> 15;
    h = h.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 13;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 16;
    (h & 0x00ff_ffff) as f32 / 16_777_215.0
}

fn value_noise(x: f32, y: f32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let xf = smooth(x - x.floor());
    let yf = smooth(y - y.floor());
    let a = hash_noise(xi, yi, seed);
    let b = hash_noise(xi + 1, yi, seed);
    let c = hash_noise(xi, yi + 1, seed);
    let d = hash_noise(xi + 1, yi + 1, seed);
    let top = a + (b - a) * xf;
    let bottom = c + (d - c) * xf;
    top + (bottom - top) * yf
}

fn fbm(x: f32, y: f32, seed: u32) -> f32 {
    let mut v = 0.0;
    let mut amp = 0.5;
    let mut f = 1.0;
    for k in 0..4 {
        v += value_noise(x * f, y * f, seed + k) * amp;
        f *= 2.03;
        amp *= 0.5;
    }
    v / 0.9375
}

/// Plantilla de mapa nuevo: semilla procedural para la máscara de tierra.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum MapTemplate {
    #[default]
    Empty,
    Island,
    Continent,
    Archipelago,
}

impl MapTemplate {
    pub const ALL: [MapTemplate; 4] = [
        MapTemplate::Empty,
        MapTemplate::Island,
        MapTemplate::Continent,
        MapTemplate::Archipelago,
    ];
}

impl CartographyMap {
    /// Mapa nuevo a partir de una plantilla (determinista según `seed`).
    pub fn from_template(t: MapTemplate, format: SheetFormat, seed: u32) -> Self {
        let mut m = Self::new_with(format);
        m.style.seed = seed;
        if t == MapTemplate::Empty {
            return m;
        }
        let (w, h) = (m.width, m.height);
        m.cells = crate::cartography_land::template_cells(t, w, h, seed);
        m.smooth_region(0, 0, w as i32 - 1, h as i32 - 1, 2);
        m.clear_frame();
        m.template = Some(TemplateInfo { kind: t, seed });
        m
    }

    /// Agua en el borde del marco, para que la tierra no lo toque.
    fn clear_frame(&mut self) {
        let (w, h) = (self.width, self.height);
        if w < 2 || h < 2 || self.cells.len() != w * h {
            return;
        }
        for x in 0..w {
            self.cells[x] = 0.0;
            self.cells[(h - 1) * w + x] = 0.0;
        }
        for y in 0..h {
            self.cells[y * w] = 0.0;
            self.cells[y * w + w - 1] = 0.0;
        }
    }
}

/// Plantilla y semilla con las que se genero la tierra del mapa.
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Debug)]
pub struct TemplateInfo {
    pub kind: MapTemplate,
    pub seed: u32,
}

impl CartographyMap {
    /// Vuelve a generar la tierra de la plantilla con otra semilla. Devuelve
    /// `false` si el mapa no viene de una plantilla.
    pub fn regenerate_land(&mut self, seed: u32) -> bool {
        let Some(info) = self.template.filter(|i| i.kind != MapTemplate::Empty) else {
            return false;
        };
        let (w, h) = (self.width, self.height);
        self.cells = crate::cartography_land::template_cells(info.kind, w, h, seed);
        self.smooth_region(0, 0, w as i32 - 1, h as i32 - 1, 2);
        self.clear_frame();
        self.style.seed = seed;
        self.template = Some(TemplateInfo { kind: info.kind, seed });
        true
    }
}

/// Rollo de pergamino con el titulo del mapa, dibujado centrado justo
/// encima de la hoja (nunca adentro). `x` e `y` se guardan por compatibilidad
/// y se ignoran al dibujar. El texto sale del titulo del mapa en la mesa
/// de trabajo.
#[derive(Clone, PartialEq, Serialize, Deserialize, Debug)]
#[serde(default)]
pub struct TitleScroll {
    pub enabled: bool,
    pub x: f32,
    pub y: f32,
    pub scale: f32,
    /// Linea pequena opcional debajo del titulo.
    pub subtitle: String,
    /// Si es verdadero, el rollo queda en el centro horizontal de la hoja
    /// aunque cambie el formato. Los mapas antiguos sin este campo se
    /// consideran centrados si `x` esta en 0.5.
    #[serde(default)]
    pub centered: bool,
}

impl Default for TitleScroll {
    fn default() -> Self {
        Self {
            enabled: true,
            x: 0.5,
            y: 0.105,
            scale: 1.0,
            subtitle: String::new(),
            centered: true,
        }
    }
}

impl TitleScroll {
    /// Valor de los mapas guardados antes de que existiera el rollo.
    pub fn off() -> Self {
        Self { enabled: false, ..Self::default() }
    }

    /// Anclado al centro horizontal: flag o posicion por defecto.
    pub fn is_centered(&self) -> bool {
        // Si x no es el centro, el usuario (o un mapa viejo) lo movio: no reanclar.
        (self.x - 0.5).abs() <= 0.001
    }

    /// Coordenada X normalizada de anclaje (0.5 si esta centrado).
    pub fn anchor_x(&self) -> f32 {
        if self.is_centered() { 0.5 } else { self.x.clamp(0.0, 1.0) }
    }

    pub fn sanitize(&mut self) {
        let d = Self::default();
        if !self.x.is_finite() {
            self.x = d.x;
        }
        if !self.y.is_finite() {
            self.y = d.y;
        }
        self.x = self.x.clamp(0.0, 1.0);
        self.y = self.y.clamp(0.0, 1.0);
        self.scale = if self.scale.is_finite() { self.scale.clamp(0.3, 3.0) } else { d.scale };
        if self.subtitle.chars().count() > 120 {
            self.subtitle = self.subtitle.chars().take(120).collect();
        }
        if (self.x - 0.5).abs() <= 0.001 {
            self.x = 0.5;
            self.centered = true;
        } else {
            self.centered = false;
        }
    }
}

/// Un mapa del proyecto, con su título. Se guardan todos en el `.novel`.
#[derive(Clone, Serialize, Deserialize)]
pub struct MapEntry {
    #[serde(default)]
    pub id: u64,
    #[serde(default)]
    pub title: String,
    pub map: CartographyMap,
    /// Estantería de Mundo a la que pertenece el mapa. `None` = a la vista.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shelf: Option<String>,
    /// Cambia cuando el mapa cambia (para la miniatura). No se guarda.
    #[serde(skip)]
    pub rev: u64,
}

/// Lista de mapas al abrir un proyecto: los `.novel` con un solo mapa
/// (campo `cartography`) pasan a una lista con "Mapa 1".
pub fn migrate_maps(legacy: Option<CartographyMap>, mut maps: Vec<MapEntry>) -> Vec<MapEntry> {
    if maps.is_empty() {
        if let Some(map) = legacy {
            maps.push(MapEntry { id: 1, title: "Mapa 1".into(), map, shelf: None, rev: 0 });
        }
    }
    let mut used = std::collections::HashSet::new();
    let mut next = maps.iter().map(|m| m.id).max().unwrap_or(0) + 1;
    for (i, m) in maps.iter_mut().enumerate() {
        if m.id == 0 || !used.insert(m.id) {
            m.id = next;
            used.insert(next);
            next += 1;
        }
        if m.title.trim().is_empty() {
            m.title = format!("Mapa {}", i + 1);
        }
        m.map.sanitize();
    }
    maps
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CartoTool {
    Brush,
    Stamp,
    Text,
    Select,
}

/// Qué parte de la textura hay que rehacer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dirty {
    Full,
    Partial {
        cells: Option<CellRect>,
        stamps: Option<NormRect>,
    },
}

/// Estado de edición de la vista de cartografía.
#[derive(Clone)]
pub struct CartographyState {
    pub map: CartographyMap,
    pub tool: CartoTool,
    pub brush_add: bool,
    pub brush_radius: f32,
    pub brush_strength: f32,
    pub stamp: ElementKind,
    pub stamp_scale: f32,
    pub stamp_mode: StampMode,
    pub scatter_kind: InkKind,
    pub scatter_radius: f32,
    pub scatter_density: f32,
    pub scatter_size: f32,
    pub rng: u32,
    pub label_text: String,
    pub label_scale: f32,
    pub selected: Option<usize>,
    pub show_compass: bool,
    pub show_frame: bool,
    pub show_graticule: bool,
    /// Borrador de rótulo para la herramienta de texto.
    pub label_style: LabelStyle,
    pub label_frame: LabelFrame,
    pub label_angle: f32,
    /// Rótulo que se está editando (doble clic).
    pub editing: Option<usize>,
    /// Qué hay que redibujar en la textura (ver [`Dirty`]).
    pub dirty_full: bool,
    pub dirty_cells: Option<CellRect>,
    pub dirty_stamps: Option<NormRect>,
    pub undo: Vec<CartographyMap>,
    pub redo: Vec<CartographyMap>,
    /// Cambia en cada edición o carga; se usa para refrescar la textura.
    pub revision: u64,
    /// Todos los mapas del proyecto. El activo se edita en `map` (su copia en
    /// la lista se actualiza al cambiar de mapa o al guardar).
    pub maps: Vec<MapEntry>,
    pub active: Option<usize>,
    /// Vista múltiple (todos los mapas en tarjetas) en vez de la normal.
    pub multi_view: bool,
    /// Diálogo "Nuevo mapa" abierto: (título, plantilla, formato).
    pub new_dialog: Option<(String, MapTemplate, SheetFormat)>,
    /// Semilla de la plantilla del diálogo "Nuevo mapa".
    pub new_seed: u32,
    /// El rollo del título está seleccionado (Mover / editar).
    pub scroll_selected: bool,
    /// Renombrando el mapa i.
    pub renaming: Option<(usize, String)>,
    /// Pidiendo confirmación para borrar el mapa i.
    pub confirm_delete: Option<usize>,
    /// Instante del último intento de poner un barco en tierra (aviso breve).
    pub ship_blocked_at: Option<f64>,
}

impl Default for CartographyState {
    fn default() -> Self {
        Self {
            map: CartographyMap::new(),
            tool: CartoTool::Brush,
            brush_add: true,
            brush_radius: 0.045,
            brush_strength: 0.72,
            stamp: ElementKind::Mountain,
            stamp_scale: 1.0,
            stamp_mode: StampMode::Click,
            scatter_kind: InkKind::Mountain,
            scatter_radius: 0.05,
            scatter_density: 0.6,
            scatter_size: 1.0,
            rng: 0x1234_5677,
            label_text: String::new(),
            label_scale: 1.0,
            selected: None,
            show_compass: true,
            show_frame: true,
            show_graticule: false,
            label_style: LabelStyle::Place,
            label_frame: LabelFrame::Plain,
            label_angle: 0.0,
            editing: None,
            dirty_full: true,
            dirty_cells: None,
            dirty_stamps: None,
            undo: Vec::new(),
            redo: Vec::new(),
            revision: 1,
            maps: Vec::new(),
            active: None,
            multi_view: false,
            new_dialog: None,
            new_seed: 0x5EED_0001,
            scroll_selected: false,
            renaming: None,
            confirm_delete: None,
            ship_blocked_at: None,
        }
    }
}

impl CartographyState {
    pub fn ensure_valid(&mut self) {
        let before = (self.map.cells.len(), self.map.stamps.len(), self.map.elements.len());
        self.map.sanitize();
        if before != (self.map.cells.len(), self.map.stamps.len(), self.map.elements.len()) {
            self.bump();
        }
        if self.selected.is_some_and(|i| i >= self.map.elements.len()) {
            self.selected = None;
        self.editing = None;
        self.scroll_selected = false;
        }
        if self.editing.is_some_and(|i| i >= self.map.elements.len()) {
            self.editing = None;
        }
    }

    /// Semilla nueva para un sello colocado con clic.
    pub fn next_seed(&mut self) -> u32 {
        self.rng = mix_seed(self.rng, 0x7F4A_7C15);
        self.rng
    }

    /// Cambio general: la textura se regenera completa.
    pub fn bump(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.dirty_full = true;
    }

    /// El terreno cambió solo en estas celdas (pincel).
    pub fn bump_cells(&mut self, r: CellRect) {
        self.revision = self.revision.wrapping_add(1);
        self.dirty_cells = Some(union_cells(self.dirty_cells, r));
    }

    /// Cambiaron solo los sellos de esta zona normalizada.
    pub fn bump_stamps(&mut self, r: NormRect) {
        self.revision = self.revision.wrapping_add(1);
        self.dirty_stamps = Some(union_norm(self.dirty_stamps, r));
    }

    /// Recoge lo pendiente de redibujar y lo deja en blanco.
    pub fn take_dirty(&mut self) -> Dirty {
        let d = if self.dirty_full {
            Dirty::Full
        } else {
            Dirty::Partial {
                cells: self.dirty_cells,
                stamps: self.dirty_stamps,
            }
        };
        self.dirty_full = false;
        self.dirty_cells = None;
        self.dirty_stamps = None;
        d
    }

    pub fn push_undo(&mut self) {
        self.undo.push(self.map.clone());
        if self.undo.len() > 18 {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.selected = None;
        self.editing = None;
        self.scroll_selected = false;
    }

    pub fn undo(&mut self) -> bool {
        let Some(mut prev) = self.undo.pop() else {
            return false;
        };
        prev.sanitize();
        self.redo.push(std::mem::replace(&mut self.map, prev));
        if self.redo.len() > 18 {
            self.redo.remove(0);
        }
        self.selected = None;
        self.editing = None;
        self.scroll_selected = false;
        self.bump();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(mut next) = self.redo.pop() else {
            return false;
        };
        next.sanitize();
        self.undo.push(std::mem::replace(&mut self.map, next));
        if self.undo.len() > 18 {
            self.undo.remove(0);
        }
        self.selected = None;
        self.editing = None;
        self.scroll_selected = false;
        self.bump();
        true
    }

    pub fn replace_map(&mut self, mut map: CartographyMap) {
        map.sanitize();
        self.map = map;
        self.undo.clear();
        self.redo.clear();
        self.selected = None;
        self.editing = None;
        self.scroll_selected = false;
        self.bump();
    }

    /// Carga los mapas de un proyecto. Al abrir no queda ninguno elegido.
    pub fn load_maps(&mut self, maps: Vec<MapEntry>) {
        self.replace_map(CartographyMap::new());
        self.active = None;
        self.multi_view = false;
        self.new_dialog = None;
        self.renaming = None;
        self.confirm_delete = None;
        self.maps = maps;
        for m in &mut self.maps {
            m.rev = self.revision;
        }
    }

    /// Copia el mapa activo a la lista.
    pub fn commit_active(&mut self) {
        if let Some(e) = self.active.and_then(|i| self.maps.get_mut(i)) {
            e.map = self.map.clone();
            e.rev = self.revision;
        }
    }

    /// Mapas para guardar en el `.novel` (con el activo al día).
    pub fn project_maps(&self) -> Vec<MapEntry> {
        let mut out = self.maps.clone();
        if let Some(e) = self.active.and_then(|i| out.get_mut(i)) {
            e.map = self.map.clone();
        }
        out
    }

    /// Revisión que identifica la miniatura del mapa `i`.
    pub fn thumb_rev(&self, i: usize) -> u64 {
        if self.active == Some(i) {
            self.revision
        } else {
            self.maps.get(i).map_or(0, |e| e.rev)
        }
    }

    pub fn select(&mut self, i: usize) {
        if i >= self.maps.len() || self.active == Some(i) {
            return;
        }
        self.commit_active();
        self.active = Some(i);
        let map = self.maps[i].map.clone();
        self.replace_map(map);
    }

    fn next_id(&self) -> u64 {
        self.maps.iter().map(|m| m.id).max().unwrap_or(0) + 1
    }

    /// Crea un mapa nuevo y lo deja elegido (semilla aleatoria).
    pub fn create_map(&mut self, title: &str, t: MapTemplate, f: SheetFormat) -> usize {
        let id = self.next_id();
        let seed = mix_seed(self.next_seed(), id as u32);
        self.create_map_seeded(title, t, f, seed)
    }

    /// Como [`Self::create_map`] con la semilla de la plantilla indicada.
    pub fn create_map_seeded(&mut self, title: &str, t: MapTemplate, f: SheetFormat, seed: u32) -> usize {
        self.commit_active();
        let id = self.next_id();
        let title = if title.trim().is_empty() {
            format!("Mapa {}", self.maps.len() + 1)
        } else {
            title.trim().to_owned()
        };
        self.maps.push(MapEntry { id, title, map: CartographyMap::from_template(t, f, seed), shelf: None, rev: 0 });
        let i = self.maps.len() - 1;
        self.select(i);
        i
    }

    pub fn duplicate_map(&mut self, i: usize) -> Option<usize> {
        self.commit_active();
        let mut e = self.maps.get(i)?.clone();
        e.id = self.next_id();
        e.title = format!("{} (copia)", e.title);
        self.bump();
        e.rev = self.revision;
        self.maps.insert(i + 1, e);
        if let Some(a) = self.active {
            if a > i {
                self.active = Some(a + 1);
            }
        }
        Some(i + 1)
    }

    /// Saca un mapa de la lista (para mandarlo a la papelera) y ajusta el activo.
    pub fn take_map(&mut self, i: usize) -> Option<MapEntry> {
        if i >= self.maps.len() {
            return None;
        }
        let entry = self.maps.remove(i);
        match self.active {
            Some(a) if a == i => {
                self.active = None;
                self.replace_map(CartographyMap::new());
            }
            Some(a) if a > i => self.active = Some(a - 1),
            _ => {}
        }
        self.renaming = None;
        self.confirm_delete = None;
        Some(entry)
    }

    /// Devuelve un mapa de la papelera a la lista, al final y con id único.
    pub fn push_restored_map(&mut self, mut entry: MapEntry) {
        let mut used = std::collections::HashSet::new();
        for m in &self.maps {
            used.insert(m.id);
        }
        if entry.id == 0 || !used.insert(entry.id) {
            entry.id = self.maps.iter().map(|m| m.id).max().unwrap_or(0) + 1;
        }
        self.maps.push(entry);
    }

    pub fn delete_map(&mut self, i: usize) {
        if i >= self.maps.len() {
            return;
        }
        self.maps.remove(i);
        match self.active {
            Some(a) if a == i => {
                self.active = None;
                self.replace_map(CartographyMap::new());
            }
            Some(a) if a > i => self.active = Some(a - 1),
            _ => {}
        }
        self.renaming = None;
        self.confirm_delete = None;
    }

    pub fn rename_map(&mut self, i: usize, title: &str) {
        if let Some(e) = self.maps.get_mut(i) {
            if !title.trim().is_empty() {
                e.title = title.trim().to_owned();
            }
        }
    }

    /// Abre el dialogo de mapa nuevo y deja la vista normal.
    pub fn open_new_map_dialog(&mut self, title_base: &str) {
        let n = self.maps.len() + 1;
        let base = if title_base.trim().is_empty() { "Mapa" } else { title_base.trim() };
        self.new_dialog = Some((format!("{base} {n}"), MapTemplate::Island, SheetFormat::Landscape));
        self.new_seed = self.next_seed();
        self.multi_view = false;
    }

    /// Elige un mapa y entra en la vista normal.
    pub fn open_map_in_normal_view(&mut self, i: usize) {
        self.select(i);
        self.multi_view = false;
    }

    /// Titulos de los mapas del `.novel`, en el orden de la mesa de trabajo.
    pub fn world_map_titles(&self) -> Vec<(usize, String)> {
        self.maps.iter().enumerate().map(|(i, e)| (i, e.title.clone())).collect()
    }

    /// Estantería de Mundo a la que pertenece un mapa (`None` = a la vista).
    pub fn map_shelf(&self, i: usize) -> Option<String> {
        self.maps
            .get(i)
            .and_then(|e| e.shelf.clone())
            .filter(|s| !s.trim().is_empty())
    }

    /// Asigna (o quita, con `None`) la estantería de un mapa.
    pub fn set_map_shelf(&mut self, i: usize, shelf: Option<String>) {
        if let Some(e) = self.maps.get_mut(i) {
            e.shelf = shelf
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_map_without_style_loads_with_defaults() {
        let json = r#"{"width":4,"height":3,"cells":[0,0,0,0,0,1,1,0,0,0,0,0]}"#;
        let mut m: CartographyMap = serde_json::from_str(json).expect("mapa antiguo");
        m.sanitize();
        assert_eq!(m.style, MapStyle::default());
        assert!(m.elements.is_empty());
    }

    #[test]
    fn style_roundtrips_and_clamps() {
        let mut m = CartographyMap::new();
        m.style.seed = 42;
        m.style.ripples = 9;
        m.style.roughness = 5.0;
        m.sanitize();
        assert_eq!(m.style.ripples, 4);
        assert_eq!(m.style.roughness, 1.0);
        let back: CartographyMap = serde_json::from_str(&serde_json::to_string(&m).unwrap()).unwrap();
        assert_eq!(back.style.seed, 42);
    }

    #[test]
    fn stamps_roundtrip_in_novel_json() {
        let mut m = CartographyMap::new();
        m.place_ink(ElementKind::Mountain, 0.3, 0.4, 1.0, 9);
        m.place_ink(ElementKind::Forest, 0.6, 0.5, 1.0, 11);
        m.place_ink(ElementKind::Hill, 0.2, 0.7, 1.4, 12);
        assert!(m.stamps.len() >= 4);
        let json = serde_json::to_string(&m).unwrap();
        let mut back: CartographyMap = serde_json::from_str(&json).unwrap();
        back.sanitize();
        assert_eq!(back.stamps, m.stamps);
        assert!(!back.is_pristine());
    }

    #[test]
    fn old_map_with_old_stamps_migrates_to_ink() {
        let cells = vec!["0"; 12 * 10].join(",");
        let json = format!(
            r#"{{"width":12,"height":10,"cells":[{cells}],
            "elements":[{{"kind":"Mountain","x":0.5,"y":0.5,"scale":1.0}},
                        {{"kind":"Forest","x":0.2,"y":0.3,"scale":1.0}},
                        {{"kind":"Castle","x":0.7,"y":0.2,"scale":1.0,"text":""}}]}}"#
        );
        let mut m: CartographyMap = serde_json::from_str(&json).expect("mapa antiguo");
        m.sanitize();
        assert!(m.elements.is_empty(), "el castillo pasa a sello de tinta");
        assert!(m.stamps.iter().any(|s| s.kind == InkKind::Castle));
        assert!(m.stamps.iter().any(|s| s.kind == InkKind::Mountain));
        assert!(m.stamps.iter().filter(|s| s.kind == InkKind::Tree).count() >= 3);
        let snapshot = m.stamps.clone();
        m.sanitize();
        assert_eq!(m.stamps, snapshot, "migración idempotente");
    }

    #[test]
    fn click_stamps_are_deterministic() {
        let mut a = CartographyMap::new();
        let mut b = CartographyMap::new();
        a.place_ink(ElementKind::MountainRange, 0.5, 0.5, 1.0, 77);
        b.place_ink(ElementKind::MountainRange, 0.5, 0.5, 1.0, 77);
        assert_eq!(a.stamps, b.stamps);
        let mut c = CartographyMap::new();
        c.place_ink(ElementKind::MountainRange, 0.5, 0.5, 1.0, 78);
        assert_ne!(a.stamps, c.stamps);
    }

    #[test]
    fn scatter_respects_land_and_spacing() {
        let mut m = CartographyMap::new();
        let mut rng = 5u32;
        let land = |x: f32, _y: f32, _s: f32| x < 0.5;
        for i in 0..200 {
            let x = 0.3 + (i % 20) as f32 * 0.02;
            m.scatter_stamps(InkKind::Tree, x, 0.5, 0.06, 1.0, 1.0, &mut rng, &land);
        }
        assert!(m.stamps.len() > 10);
        assert!(m.stamps.iter().all(|s| s.x < 0.5));
        let asp = m.height as f32 / m.width as f32;
        for (i, a) in m.stamps.iter().enumerate() {
            for b in &m.stamps[i + 1..] {
                let d = ((a.x - b.x).powi(2) + ((a.y - b.y) * asp).powi(2)).sqrt();
                assert!(d > (a.size + b.size) * 0.5 * 0.4, "sellos demasiado encimados");
            }
        }
        let n = m.stamps.len();
        let gone = m.erase_stamps(0.35, 0.5, 0.05);
        assert!(gone > 0 && m.stamps.len() == n - gone);
    }

    #[test]
    fn old_map_defaults_to_landscape_sheet() {
        let json = r#"{"width":384,"height":288,"cells":[]}"#;
        let m: CartographyMap = serde_json::from_str(json).expect("mapa antiguo");
        assert_eq!(m.format, SheetFormat::Landscape);
        assert_eq!(SheetFormat::Landscape.pixels(), (1152, 864));
        let sizes: Vec<_> = SheetFormat::ALL.iter().map(|f| f.pixels()).collect();
        assert_eq!(sizes, vec![(864, 1152), (1152, 864), (1728, 1152), (1152, 1728)]);
    }

    #[test]
    fn sheet_format_serde_roundtrip() {
        for f in SheetFormat::ALL {
            let m = CartographyMap::new_with(f);
            let json = serde_json::to_string(&m).unwrap();
            let mut back: CartographyMap = serde_json::from_str(&json).unwrap();
            back.sanitize();
            assert_eq!(back.format, f);
            assert_eq!((back.width, back.height), f.cells());
            assert_eq!(back.cells.len(), back.width * back.height);
        }
    }

    fn blob_map() -> CartographyMap {
        let mut m = CartographyMap::new();
        for i in 0..6 {
            m.paint(0.3 + i as f32 * 0.08, 0.5, 0.06, 1.0, true);
        }
        m.paint(0.05, 0.1, 0.05, 1.0, true);
        m.place_ink(ElementKind::Mountain, 0.5, 0.5, 1.0, 3);
        m.place_ink(ElementKind::Castle, 0.04, 0.08, 1.0, 4);
        m.place_ink(ElementKind::Forest, 0.7, 0.45, 1.0, 5);
        m.elements.push(MapElement::label(0.95, 0.9, "Cabo".into(), LabelStyle::Place, LabelFrame::Plain, 1.0, 0.0));
        m
    }

    fn land_bbox(m: &CartographyMap) -> Option<(usize, usize)> {
        let (mut x0, mut y0, mut x1, mut y1) = (usize::MAX, usize::MAX, 0, 0);
        for y in 0..m.height {
            for x in 0..m.width {
                if m.cells[y * m.width + x] >= LAND_LEVEL {
                    x0 = x0.min(x);
                    y0 = y0.min(y);
                    x1 = x1.max(x);
                    y1 = y1.max(y);
                }
            }
        }
        (x0 != usize::MAX).then(|| (x1 - x0, y1 - y0))
    }

    /// Posición de cada sello en celdas relativas al centro (mundo).
    fn world_stamps(m: &CartographyMap) -> Vec<(f32, f32, f32)> {
        m.stamps
            .iter()
            .map(|s| ((s.x - 0.5) * m.width as f32, (s.y - 0.5) * m.height as f32, s.size * m.width as f32))
            .collect()
    }

    #[test]
    fn set_format_keeps_scale_and_content() {
        let m = blob_map();
        let bbox = land_bbox(&m).unwrap();
        let world = world_stamps(&m);
        // A una hoja más grande: misma escala, todo a la vista.
        for f in [SheetFormat::LandscapeLarge, SheetFormat::PortraitLarge] {
            let mut a = m.clone();
            a.set_format(f);
            assert_eq!((a.width, a.height), f.cells());
            assert_eq!(land_bbox(&a).unwrap(), bbox, "{f:?}: la tierra no cambia de tamaño");
            assert_eq!(a.stamps.len(), m.stamps.len());
            for (p, q) in world_stamps(&a).iter().zip(&world) {
                assert!((p.0 - q.0).abs() < 1e-3 && (p.1 - q.1).abs() < 1e-3 && (p.2 - q.2).abs() < 1e-3);
            }
        }
        // A una más chica: lo que no entra se guarda afuera y vuelve igual.
        let mut b = m.clone();
        b.set_format(SheetFormat::Portrait);
        assert!(b.stamps.len() < m.stamps.len());
        assert!(!b.off.is_empty());
        b.set_format(SheetFormat::Landscape);
        assert_eq!(b.cells, m.cells, "A→B→A deja la tierra exactamente igual");
        assert_eq!(b.stamps.len(), m.stamps.len());
        assert!(b.off.is_empty() || b.off.stamps.is_empty());
        for (p, q) in b.stamps.iter().zip(&m.stamps) {
            assert_eq!((p.kind, p.seed), (q.kind, q.seed), "mismo orden");
            assert!((p.x - q.x).abs() < 1e-5 && (p.y - q.y).abs() < 1e-5 && (p.size - q.size).abs() < 1e-6);
        }
        assert_eq!(b.elements.len(), 1);
        assert!((b.elements[0].x - 0.95).abs() < 1e-5 && (b.elements[0].scale - 1.0).abs() < 1e-5);
    }

    #[test]
    fn switching_formats_ten_times_is_idempotent() {
        let m = blob_map();
        let bbox = land_bbox(&m).unwrap();
        let mut a = m.clone();
        let seq = [
            SheetFormat::Portrait,
            SheetFormat::LandscapeLarge,
            SheetFormat::Landscape,
            SheetFormat::PortraitLarge,
            SheetFormat::Portrait,
            SheetFormat::Landscape,
            SheetFormat::LandscapeLarge,
            SheetFormat::PortraitLarge,
            SheetFormat::Portrait,
            SheetFormat::Landscape,
        ];
        for f in seq {
            a.set_format(f);
            // Serializar en el medio no cambia nada.
            a = serde_json::from_str(&serde_json::to_string(&a).unwrap()).unwrap();
            a.sanitize();
        }
        assert_eq!(a.format, SheetFormat::Landscape);
        assert_eq!(a.cells, m.cells);
        assert_eq!(land_bbox(&a).unwrap(), bbox);
        assert_eq!(a.stamps.len(), m.stamps.len());
        for (p, q) in a.stamps.iter().zip(&m.stamps) {
            assert!((p.x - q.x).abs() < 1e-4 && (p.y - q.y).abs() < 1e-4 && (p.size - q.size).abs() < 1e-5);
        }
    }

    #[test]
    fn templates_make_land_except_empty() {
        for t in MapTemplate::ALL {
            let m = CartographyMap::from_template(t, SheetFormat::Landscape, 7);
            let land = m.cells.iter().filter(|&&c| c >= LAND_LEVEL).count();
            assert_eq!(t == MapTemplate::Empty, land == 0, "{t:?}");
        }
        let a = CartographyMap::from_template(MapTemplate::Archipelago, SheetFormat::Portrait, 9);
        let b = CartographyMap::from_template(MapTemplate::Archipelago, SheetFormat::Portrait, 9);
        assert_eq!(a.cells, b.cells);
    }

    #[test]
    fn multi_map_serde_roundtrip() {
        let mut st = CartographyState::default();
        st.create_map("Norte", MapTemplate::Island, SheetFormat::Portrait);
        st.map.place_ink(ElementKind::Mountain, 0.5, 0.5, 1.0, 1);
        st.create_map("", MapTemplate::Empty, SheetFormat::LandscapeLarge);
        let maps = st.project_maps();
        assert_eq!(maps.len(), 2);
        assert_eq!(maps[1].title, "Mapa 2");
        let json = serde_json::to_string(&maps).unwrap();
        let back = migrate_maps(None, serde_json::from_str(&json).unwrap());
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].title, "Norte");
        assert_eq!(back[0].map.format, SheetFormat::Portrait);
        assert_eq!(back[0].map.stamps.len(), 1, "el activo anterior se guardó al cambiar");
        assert_eq!(back[1].map.format, SheetFormat::LandscapeLarge);
        assert_ne!(back[0].id, back[1].id);
        let mut st2 = CartographyState::default();
        st2.load_maps(back);
        assert_eq!(st2.active, None, "al abrir no hay mapa elegido");
        st2.select(1);
        assert_eq!(st2.map.format, SheetFormat::LandscapeLarge);
        let dup = st2.duplicate_map(0).unwrap();
        assert_eq!(st2.maps[dup].title, "Norte (copia)");
        assert_eq!(st2.active, Some(2));
        st2.delete_map(2);
        assert_eq!(st2.active, None);
        st2.rename_map(0, "  Sur ");
        assert_eq!(st2.maps[0].title, "Sur");
    }

    #[test]
    fn old_single_map_migrates_to_list() {
        let cells = vec!["1"; 12 * 10].join(",");
        let json = format!(r#"{{"width":12,"height":10,"cells":[{cells}]}}"#);
        let old: CartographyMap = serde_json::from_str(&json).unwrap();
        let maps = migrate_maps(Some(old), Vec::new());
        assert_eq!(maps.len(), 1);
        assert_eq!(maps[0].title, "Mapa 1");
        assert!(maps[0].id > 0);
        assert!(maps[0].map.cells.iter().all(|&c| c == 1.0));
        // Si ya hay lista, el campo viejo se ignora.
        let again = migrate_maps(Some(CartographyMap::new()), maps.clone());
        assert_eq!(again.len(), 1);
        assert!(migrate_maps(None, Vec::new()).is_empty());
    }

    #[test]
    fn thumbnail_rev_changes_only_with_its_map() {
        let mut st = CartographyState::default();
        st.create_map("A", MapTemplate::Island, SheetFormat::Landscape);
        st.create_map("B", MapTemplate::Empty, SheetFormat::Landscape);
        st.select(0);
        let a0 = st.thumb_rev(0);
        let b0 = st.thumb_rev(1);
        st.push_undo();
        st.map.place_ink(ElementKind::Hill, 0.4, 0.4, 1.0, 2);
        st.bump();
        assert_ne!(st.thumb_rev(0), a0, "editar el activo invalida su miniatura");
        assert_eq!(st.thumb_rev(1), b0, "los demás no cambian");
        let a1 = st.thumb_rev(0);
        st.select(1);
        assert_eq!(st.thumb_rev(0), a1, "al salir, la miniatura queda igual");
    }

    #[test]
    fn compass_elements_are_dropped_on_load() {
        let cells = vec!["0"; 12 * 10].join(",");
        let json = format!(
            r#"{{"width":12,"height":10,"cells":[{cells}],
            "elements":[{{"kind":"Compass","x":0.8,"y":0.8,"scale":1.0}},
                        {{"kind":"Label","x":0.2,"y":0.3,"scale":1.0,"text":"Mar"}}]}}"#
        );
        let mut m: CartographyMap = serde_json::from_str(&json).unwrap();
        m.sanitize();
        assert_eq!(m.elements.len(), 1);
        assert_eq!(m.elements[0].kind, ElementKind::Label);
        assert!(m.stamps.is_empty());
        assert!(!ElementKind::STAMPS.contains(&ElementKind::Compass));
    }

    #[test]
    fn labels_roundtrip_and_old_labels_default() {
        let mut m = CartographyMap::new();
        m.elements.push(MapElement::label(0.3, 0.2, "Mar de Eldoria".into(), LabelStyle::Sea, LabelFrame::Ribbon, 1.4, -12.0));
        m.elements.push(MapElement::label(0.5, 0.1, "Reino".into(), LabelStyle::Title, LabelFrame::Cartouche, 1.0, 99.0));
        let json = serde_json::to_string(&m).unwrap();
        let mut back: CartographyMap = serde_json::from_str(&json).unwrap();
        back.sanitize();
        assert_eq!(back.elements.len(), 2);
        assert_eq!(back.elements[0].style, LabelStyle::Sea);
        assert_eq!(back.elements[0].frame, LabelFrame::Ribbon);
        assert_eq!(back.elements[0].angle, -12.0);
        assert_eq!(back.elements[1].angle, 45.0, "el giro se limita");
        assert!(!back.is_pristine());
        // Un rótulo guardado antes de los estilos carga con valores por defecto.
        let cells = vec!["0"; 12 * 10].join(",");
        let old = format!(
            r#"{{"width":12,"height":10,"cells":[{cells}],
            "elements":[{{"kind":"Label","x":0.2,"y":0.3,"scale":1.0,"text":"Norte"}}]}}"#
        );
        let mut m: CartographyMap = serde_json::from_str(&old).unwrap();
        m.sanitize();
        let e = &m.elements[0];
        assert_eq!((e.style, e.frame, e.angle), (LabelStyle::Place, LabelFrame::Plain, 0.0));
    }

    #[test]
    fn new_stamp_kinds_place_as_ink() {
        for kind in [
            ElementKind::Castle,
            ElementKind::Tower,
            ElementKind::Town,
            ElementKind::Crown,
            ElementKind::Banner,
            ElementKind::Skull,
            ElementKind::Ship,
        ] {
            let mut m = CartographyMap::new();
            assert_eq!(m.place_ink(kind, 0.4, 0.5, 1.0, 8), 1, "{kind:?}");
            assert_eq!(m.stamps[0].kind, kind.ink_kind().unwrap());
            assert!(m.elements.is_empty());
        }
    }

    #[test]
    fn title_scroll_defaults_and_old_maps() {
        let json = r#"{"width":4,"height":3,"cells":[0,0,0,0,0,1,1,0,0,0,0,0]}"#;
        let old: CartographyMap = serde_json::from_str(json).unwrap();
        assert!(!old.scroll.enabled, "los mapas antiguos no muestran rollo");
        assert!(old.template.is_none());
        let m = CartographyMap::new();
        assert!(m.scroll.enabled);
        assert!((m.scroll.x - 0.5).abs() < 1e-6, "x historico al centro (se ignora al dibujar)");
        let mut m2 = m.clone();
        m2.scroll.subtitle = "Primera edición".into();
        m2.scroll.scale = f32::NAN;
        m2.scroll.x = 7.0;
        m2.sanitize();
        assert_eq!(m2.scroll.scale, 1.0);
        assert!(m2.scroll.x <= 1.0);
        let back: CartographyMap = serde_json::from_str(&serde_json::to_string(&m2).unwrap()).unwrap();
        assert!(back.scroll.enabled);
        assert_eq!(back.scroll.subtitle, "Primera edición");
    }

    #[test]
    fn scroll_survives_format_changes_and_label_frame_roundtrips() {
        let mut m = CartographyMap::new();
        m.scroll.x = 0.3;
        m.scroll.y = 0.2;
        m.set_format(SheetFormat::Portrait);
        m.set_format(SheetFormat::Landscape);
        assert!((m.scroll.x - 0.3).abs() < 1e-6 && (m.scroll.y - 0.2).abs() < 1e-6);
        let j = serde_json::to_string(&LabelFrame::Scroll).unwrap();
        assert_eq!(serde_json::from_str::<LabelFrame>(&j).unwrap(), LabelFrame::Scroll);
    }

    #[test]
    fn templates_remember_their_seed_and_regenerate() {
        let m = CartographyMap::from_template(MapTemplate::Island, SheetFormat::Landscape, 3);
        assert_eq!(m.template, Some(TemplateInfo { kind: MapTemplate::Island, seed: 3 }));
        assert!(m.scroll.enabled);
        let mut m2 = m.clone();
        assert!(m2.regenerate_land(9));
        assert_ne!(m.cells, m2.cells);
        assert_eq!(m2.template.unwrap().seed, 9);
        let mut e = CartographyMap::from_template(MapTemplate::Empty, SheetFormat::Landscape, 1);
        assert!(!e.regenerate_land(2));
        let json = serde_json::to_string(&m2).unwrap();
        let back: CartographyMap = serde_json::from_str(&json).unwrap();
        assert_eq!(back.template, m2.template);
    }

    #[test]
    fn dirty_tracking_merges_and_resets() {
        let mut st = CartographyState::default();
        assert_eq!(st.take_dirty(), Dirty::Full);
        st.bump_cells((10, 10, 20, 20));
        st.bump_cells((5, 15, 12, 30));
        match st.take_dirty() {
            Dirty::Partial { cells, stamps } => {
                assert_eq!(cells, Some((5, 10, 20, 30)));
                assert!(stamps.is_none());
            }
            d => panic!("{d:?}"),
        }
        st.bump_cells((1, 1, 2, 2));
        st.bump();
        assert_eq!(st.take_dirty(), Dirty::Full);
        assert!(matches!(st.take_dirty(), Dirty::Partial { cells: None, stamps: None }));
    }

    fn circle_blob(format: SheetFormat, radius: f32) -> CartographyMap {
        let mut m = CartographyMap::new_with(format);
        let (w, h) = (m.width, m.height);
        let (cx, cy) = (w as f32 * 0.5, h as f32 * 0.5);
        for y in 0..h {
            for x in 0..w {
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                if dx * dx + dy * dy <= radius * radius {
                    m.cells[y * w + x] = 1.0;
                }
            }
        }
        m.stamps.push(InkStamp {
            kind: InkKind::Mountain,
            x: 0.5,
            y: 0.5,
            size: 0.08,
            seed: 1,
        });
        m
    }

    fn bbox_ratio(m: &CartographyMap) -> f32 {
        let (bw, bh) = land_bbox(m).expect("tierra");
        bw as f32 / bh.max(1) as f32
    }

    #[test]
    fn circle_blob_keeps_aspect_across_format_switches() {
        let mut m = circle_blob(SheetFormat::Landscape, 40.0);
        let r0 = bbox_ratio(&m);
        assert!((r0 - 1.0).abs() < 0.08, "circulo inicial {r0}");
        let stamp0 = world_stamps(&m)[0];
        assert!((stamp0.2 - stamp0.2).abs() < 1e-6);
        for f in [
            SheetFormat::Portrait,
            SheetFormat::LandscapeLarge,
            SheetFormat::PortraitLarge,
            SheetFormat::Landscape,
        ] {
            m.set_format(f);
            let r = bbox_ratio(&m);
            assert!((r - r0).abs() < 0.08, "{f:?}: ratio {r} vs {r0}");
            let s = world_stamps(&m)[0];
            // El sello se mide en celdas de mundo (1:1): size*width es el radio.
            assert!((s.2 - stamp0.2).abs() < 0.6, "{f:?}: sello {s:?} vs {stamp0:?}");
        }
    }

    #[test]
    fn title_scroll_stays_centered_across_formats() {
        let mut m = CartographyMap::from_template(MapTemplate::Continent, SheetFormat::Landscape, 4);
        assert!(m.scroll.enabled && m.scroll.is_centered());
        assert!((m.scroll.anchor_x() - 0.5).abs() < 1e-6);
        for f in SheetFormat::ALL {
            m.set_format(f);
            assert!(m.scroll.is_centered(), "{f:?}");
            assert!((m.scroll.anchor_x() - 0.5).abs() < 1e-6, "{f:?} x={}", m.scroll.anchor_x());
        }
        m.scroll.centered = false;
        m.scroll.x = 0.3;
        m.scroll.y = 0.2;
        m.set_format(SheetFormat::Portrait);
        m.set_format(SheetFormat::Landscape);
        assert!((m.scroll.x - 0.3).abs() < 1e-6 && (m.scroll.y - 0.2).abs() < 1e-6);
        assert!(!m.scroll.is_centered());
        // Los mapas viejos sin el flag, con x=0.5, se tratan como centrados.
        let json = r#"{"enabled":true,"x":0.5,"y":0.105,"scale":1.0,"subtitle":""}"#;
        let mut old: TitleScroll = serde_json::from_str(json).unwrap();
        old.sanitize();
        assert!(old.is_centered() && old.centered && (old.anchor_x() - 0.5).abs() < 1e-6);
    }

    #[test]
    fn workbench_lists_maps_from_the_project() {
        let mut st = CartographyState::default();
        assert!(st.world_map_titles().is_empty());
        st.create_map("Goty", MapTemplate::Continent, SheetFormat::Landscape);
        st.create_map("Islas", MapTemplate::Archipelago, SheetFormat::Portrait);
        assert_eq!(
            st.world_map_titles(),
            vec![(0, "Goty".into()), (1, "Islas".into())]
        );
        st.rename_map(0, "Goty II");
        st.duplicate_map(1);
        st.delete_map(1);
        let titles: Vec<String> = st.world_map_titles().into_iter().map(|(_, n)| n).collect();
        assert_eq!(titles, vec!["Goty II".to_string(), "Islas (copia)".to_string()]);
    }
}
