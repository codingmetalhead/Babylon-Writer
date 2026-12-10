//! Vista "Pizarra": un tablón de madera medieval donde se cuelgan las hojas del
//! proyecto como si fueran encargos. Cada hoja conserva el aspecto de la página
//! real (papel crema, título, descripción y texto), lleva un pin y una hebra de
//! hilo las cose en orden. La cámara solo se mueve al seleccionar una hoja
//! (viaje espacial); la rueda del ratón acerca o aleja en profundidad (Z).
//!
//! No usa un motor 3D: proyecta puntos con una cámara en perspectiva y dibuja
//! las hojas como billboards (siempre de cara a la cámara).

use crate::{
    document::{plain_line, PAGE_BREAK},
    settings::{PageFormat, ViewSettings, WorkbenchSection},
};
use eframe::egui::{
    self, pos2, Align2, Color32, Context, FontId, Id, Pos2, Rect, Sense, Shape, Stroke, StrokeKind,
    Vec2,
};
use std::f32::consts::PI;

// --- Constantes de la escena ------------------------------------------------

/// Tamaño de una hoja en unidades del mundo (el alto; el ancho sale de la hoja).
const PAPER_H: f32 = 3.15;
/// Madera base del tablón.
const BG: Color32 = Color32::from_rgb(58, 38, 24);
const WOOD_GRAIN: Color32 = Color32::from_rgba_premultiplied(28, 16, 8, 40);
const METAL: Color32 = Color32::from_rgb(72, 64, 54);
const METAL_HI: Color32 = Color32::from_rgb(126, 114, 96);
const GOLD: Color32 = Color32::from_rgb(232, 206, 152);
/// Pared de ladrillos detrás del tablón (tonos grises de piedra).
const WALL_MORTAR: Color32 = Color32::from_rgb(30, 29, 28);
const WALL_BRICK: Color32 = Color32::from_rgb(82, 80, 78);
const WALL_BRICK_HI: Color32 = Color32::from_rgb(124, 121, 116);
const FOV_Y: f32 = 60.0 * PI / 180.0;
/// Distancia a la que la cámara se detiene delante de una hoja.
const FOCUS_DISTANCE: f32 = 7.6;

// Hilo de tejer y pines.
const YARN: Color32 = Color32::from_rgb(178, 52, 52);
const YARN_SHADOW: Color32 = Color32::from_rgba_premultiplied(70, 20, 20, 55);
const YARN_LIGHT: Color32 = Color32::from_rgba_premultiplied(120, 50, 45, 110);
const PIN: Color32 = Color32::from_rgb(224, 58, 55);
const PIN_DARK: Color32 = Color32::from_rgb(120, 26, 26);
const PIN_SHINE: Color32 = Color32::from_rgb(255, 214, 208);

// --- Vector 3D mínimo -------------------------------------------------------

#[derive(Clone, Copy, Default, PartialEq)]
struct Vec3 {
    x: f32,
    y: f32,
    z: f32,
}

impl Vec3 {
    const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    const UP: Vec3 = Vec3::new(0.0, 1.0, 0.0);

    fn add(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    fn sub(self, o: Vec3) -> Vec3 {
        Vec3::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }

    fn mul(self, s: f32) -> Vec3 {
        Vec3::new(self.x * s, self.y * s, self.z * s)
    }

    fn dot(self, o: Vec3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    fn cross(self, o: Vec3) -> Vec3 {
        Vec3::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    fn len(self) -> f32 {
        self.dot(self).sqrt()
    }

    fn normalized(self) -> Vec3 {
        let len = self.len();
        if len > 1e-5 {
            self.mul(1.0 / len)
        } else {
            Vec3::new(0.0, 0.0, 1.0)
        }
    }

    fn lerp(self, o: Vec3, t: f32) -> Vec3 {
        Vec3::new(
            self.x + (o.x - self.x) * t,
            self.y + (o.y - self.y) * t,
            self.z + (o.z - self.z) * t,
        )
    }
}

// --- Cámara y proyección ----------------------------------------------------

#[derive(Clone, Copy, Default)]
struct Camera {
    pos: Vec3,
    target: Vec3,
}

#[derive(Clone, Copy)]
struct Projected {
    center: Pos2,
    depth: f32,
    scale: f32,
}

fn project(p: Vec3, cam: &Camera, viewport: Rect) -> Option<Projected> {
    let forward = cam.target.sub(cam.pos).normalized();
    let right = forward.cross(Vec3::UP).normalized();
    let up = right.cross(forward);
    let rel = p.sub(cam.pos);
    let depth = rel.dot(forward);
    if depth <= 0.2 {
        return None;
    }
    let focal = (viewport.height() * 0.5) / (FOV_Y * 0.5).tan();
    let scale = focal / depth;
    let center = viewport.center() + Vec2::new(rel.dot(right) * scale, -rel.dot(up) * scale);
    Some(Projected {
        center,
        depth,
        scale,
    })
}

// --- Contenido de la pizarra ------------------------------------------------

struct Paper<'a> {
    section: WorkbenchSection,
    index: usize,
    center: Vec3,
    title: String,
    text: &'a str,
}

/// Formas de repartir las hojas sobre el tablón.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum LayoutMode {
    /// Anillos alrededor de la primera hoja.
    #[default]
    Rings,
    /// Cuadrícula regular.
    Grid,
    /// Tres columnas por tipo de contenido.
    Sections,
    /// Reparto libre (desordenado).
    Loose,
}

impl LayoutMode {
    const ALL: [Self; 3] = [Self::Rings, Self::Grid, Self::Sections];

    fn label(self, tr: &crate::i18n::Translations) -> &'static str {
        match self {
            Self::Rings => tr.tower_layout_rings,
            Self::Grid => tr.tower_layout_grid,
            Self::Sections => tr.tower_layout_sections,
            Self::Loose => tr.tower_shuffle,
        }
    }
}

/// Ruido determinista 0..1 con semilla, para desordenar de forma repetible.
fn hash_seed(seed: u64, i: usize, salt: u64) -> f32 {
    let mut x = seed
        .wrapping_mul(0x9E37_79B1_85EB_CA87)
        .wrapping_add((i as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
        .wrapping_add(salt.wrapping_mul(0x1656_67B1_9E37_79F9));
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    (x & 0xFFFF_FFFF) as f32 / 4_294_967_295.0
}

fn section_color(section: WorkbenchSection) -> Color32 {
    match section {
        WorkbenchSection::Story => Color32::from_rgb(122, 101, 201),
        WorkbenchSection::Characters => Color32::from_rgb(68, 148, 157),
        WorkbenchSection::Worldbuilding => Color32::from_rgb(190, 142, 74),
        WorkbenchSection::Drafts => Color32::from_rgb(180, 120, 92),
        WorkbenchSection::Outline => Color32::from_rgb(120, 150, 100),
        WorkbenchSection::Notes => Color32::from_rgb(196, 168, 86),
        WorkbenchSection::Resources => Color32::from_rgb(140, 130, 120),
    }
}

/// Coloca cada hoja en anillos (capas) alrededor de la primera. El anillo 0 es
/// el centro; cada anillo siguiente tiene seis hojas más y un radio mayor, así
/// se van creando alrededor de las anteriores sin amontonarse.
fn spiral_pos(i: usize) -> Vec3 {
    let mut ring = 0usize;
    let mut first = 0usize;
    let mut count = 1usize;
    while i >= first + count {
        first += count;
        ring += 1;
        count = (ring * 6).max(1);
    }
    if ring == 0 {
        return Vec3::new(0.0, 0.0, 0.0);
    }
    let slot = i - first;
    let angle = (slot as f32 / count as f32) * 2.0 * PI + ring as f32 * 0.5;
    let radius = ring as f32 * 4.4;
    Vec3::new(
        angle.cos() * radius,
        angle.sin() * radius * 0.8,
        (i % 3) as f32 * 0.5,
    )
}

/// Posición de una hoja según el modo de reparto.
fn mode_pos(
    mode: LayoutMode,
    seed: u64,
    i: usize,
    section: WorkbenchSection,
    index: usize,
    count: usize,
    size: Vec2,
) -> Vec3 {
    match mode {
        LayoutMode::Rings => spiral_pos(i),
        LayoutMode::Grid => {
            let cols = (count as f32).sqrt().ceil().max(1.0) as usize;
            let rows = count.div_ceil(cols).max(1);
            let col = (i % cols) as f32;
            let row = (i / cols) as f32;
            Vec3::new(
                (col - (cols as f32 - 1.0) * 0.5) * (size.x + 1.2),
                ((rows as f32 - 1.0) * 0.5 - row) * (size.y + 1.0),
                (i % 3) as f32 * 0.35,
            )
        }
        LayoutMode::Sections => {
            let x = match section {
                WorkbenchSection::Story => 0.0,
                WorkbenchSection::Characters => -(size.x + 3.0),
                WorkbenchSection::Worldbuilding => size.x + 3.0,
                WorkbenchSection::Drafts => -(size.x + 3.0),
                WorkbenchSection::Outline => size.x + 3.0,
                WorkbenchSection::Notes => 0.0,
                WorkbenchSection::Resources => 0.0,
            };
            Vec3::new(x, -(index as f32) * (size.y + 0.9), 0.0)
        }
        LayoutMode::Loose => {
            let grow = (count as f32).sqrt();
            let spread_x = size.x * 1.8 + 5.0 + grow * 2.6;
            let spread_y = size.y * 1.6 + 5.0 + grow * 2.6;
            Vec3::new(
                (hash_seed(seed, i, 1) - 0.5) * spread_x * 2.0,
                (hash_seed(seed, i, 2) - 0.5) * spread_y * 2.0,
                hash_seed(seed, i, 3) * 1.6,
            )
        }
    }
}

fn add_strand<'a>(
    papers: &mut Vec<Paper<'a>>,
    view: &'a ViewSettings,
    section: WorkbenchSection,
) {
    let count = match section {
        WorkbenchSection::Story => view.chapters.len(),
        WorkbenchSection::Characters => view.characters.len(),
        WorkbenchSection::Worldbuilding => view.worldbuilding.len(),
        WorkbenchSection::Drafts => view.drafts.len(),
        WorkbenchSection::Outline => view.outline.len(),
        WorkbenchSection::Notes => view.notes.len(),
        WorkbenchSection::Resources => 0,
    };
    for index in 0..count {
        let (title, text) = match section {
            WorkbenchSection::Story => (
                view.chapters[index].display_name(view.language),
                view.chapters[index].text.as_str(),
            ),
            WorkbenchSection::Characters => (
                view.characters[index].display_name(view.language),
                view.characters[index].text.as_str(),
            ),
            WorkbenchSection::Worldbuilding => (
                view.worldbuilding[index].display_name(view.language),
                view.worldbuilding[index].text.as_str(),
            ),
            WorkbenchSection::Drafts => (
                view.drafts[index].display_name(view.language),
                view.drafts[index].text.as_str(),
            ),
            WorkbenchSection::Outline => (
                view.outline[index].display_name(view.language),
                view.outline[index].text.as_str(),
            ),
            WorkbenchSection::Notes => (
                view.notes[index].display_name(view.language),
                view.notes[index].text.as_str(),
            ),
            WorkbenchSection::Resources => unreachable!(),
        };
        papers.push(Paper {
            section,
            index,
            center: Vec3::default(),
            title,
            text,
        });
    }
}

fn build_papers(
    view: &ViewSettings,
    mode: LayoutMode,
    seed: u64,
    size: Vec2,
) -> Vec<Paper<'_>> {
    // El orden del vector es también el orden de la hebra: recorre las
    // categorías visibles del workbench.
    let mut papers = Vec::new();
    for &section in &view.categories {
        add_strand(&mut papers, view, section);
    }

    let count = papers.len();
    for (i, paper) in papers.iter_mut().enumerate() {
        paper.center = mode_pos(mode, seed, i, paper.section, paper.index, count, size);
    }
    papers
}

fn overview_camera(papers: &[Paper], zoom: f32, size: Vec2) -> Camera {
    let (target, world) = board_layout(papers, size);
    // Se encuadra el tablón completo dejando pared alrededor en los cuatro lados.
    let fit = world.y.max(world.x * 0.62) * 1.45 + 5.0;
    let distance = fit.max(17.0);
    let lift = world.y * 0.08 + 2.0;
    let offset = Vec3::new(0.0, lift, distance).mul(zoom);

    Camera {
        pos: target.add(offset),
        target,
    }
}

/// Centro y tamaño del tablón en unidades del mundo. El tablón envuelve todas
/// las hojas con un margen, así al alejarse se ve la pared alrededor.
fn board_layout(papers: &[Paper], size: Vec2) -> (Vec3, Vec2) {
    if papers.is_empty() {
        return (Vec3::new(0.0, 0.0, 0.0), Vec2::new(12.0, 7.0));
    }
    let (mut min_x, mut max_x) = (f32::MAX, f32::MIN);
    let (mut min_y, mut max_y) = (f32::MAX, f32::MIN);
    for paper in papers {
        min_x = min_x.min(paper.center.x - size.x * 0.5);
        max_x = max_x.max(paper.center.x + size.x * 0.5);
        min_y = min_y.min(paper.center.y - size.y * 0.5);
        max_y = max_y.max(paper.center.y + size.y * 0.5);
    }
    let pad = 1.6;
    let center = Vec3::new((min_x + max_x) * 0.5, (min_y + max_y) * 0.5, 0.0);
    let world_size = Vec2::new(max_x - min_x + pad * 2.0, max_y - min_y + pad * 2.0);
    (center, world_size)
}

// --- Dibujo ----------------------------------------------------------------

fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t) as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}

/// Cuánto se difumina un objeto según su distancia (0 = cerca, 0.35 = lejos).
fn fog(depth: f32) -> f32 {
    ((depth - 7.0) / 90.0).clamp(0.0, 0.35)
}

fn paper_rect(pr: Projected, size: Vec2) -> Rect {
    Rect::from_center_size(
        pr.center,
        Vec2::new(
            (size.x * pr.scale).max(2.0),
            (size.y * pr.scale).max(2.0),
        ),
    )
}

fn pin_radius(pr: Projected, size: Vec2) -> f32 {
    (paper_rect(pr, size).width() * 0.055).clamp(1.5, 6.5)
}

/// El pin está en la esquina superior izquierda de cada hoja.
fn pin_pos(pr: Projected, size: Vec2) -> Pos2 {
    let rect = paper_rect(pr, size);
    let r = pin_radius(pr, size);
    Pos2::new(rect.left() + r * 1.8, rect.top() + r * 1.8)
}

fn clip_title(title: &str, max_chars: usize) -> String {
    let mut out: String = title.chars().take(max_chars).collect();
    if title.chars().count() > max_chars {
        out.push('…');
    }
    out
}

/// Primeras líneas visibles del texto de una hoja (sin marcas de formato).
fn paper_lines(text: &str, max: usize) -> Vec<String> {
    let mut lines = Vec::new();
    if max == 0 {
        return lines;
    }
    for raw in text.split('\n') {
        let body = plain_line(raw);
        let trimmed = body.trim();
        if trimmed.is_empty() || trimmed == PAGE_BREAK {
            continue;
        }
        lines.push(trimmed.to_owned());
        if lines.len() >= max {
            break;
        }
    }
    lines
}

/// Hebra de hilo entre dos pines, con caída de catenaria.
/// Se dibuja por delante de los papeles para que siempre se vea.
fn draw_yarn(painter: &egui::Painter, a: Pos2, b: Pos2, width: f32) {
    let sag = (a.distance(b) * 0.07 + 5.0).min(90.0);
    let mid = Pos2::new((a.x + b.x) * 0.5, (a.y + b.y) * 0.5 + sag);
    let points: Vec<Pos2> = (0..=24)
        .map(|i| {
            let t = i as f32 / 24.0;
            let u = 1.0 - t;
            Pos2::new(
                a.x * u * u + mid.x * 2.0 * u * t + b.x * t * t,
                a.y * u * u + mid.y * 2.0 * u * t + b.y * t * t,
            )
        })
        .collect();

    painter.add(Shape::line(
        points.clone(),
        Stroke::new(width + 1.8, YARN_SHADOW),
    ));
    painter.add(Shape::line(points.clone(), Stroke::new(width, YARN)));
    let shine: Vec<Pos2> = points
        .iter()
        .map(|p| Pos2::new(p.x - width * 0.18, p.y - width * 0.28))
        .collect();
    painter.add(Shape::line(
        shine,
        Stroke::new((width * 0.32).max(0.6), YARN_LIGHT),
    ));
}

fn draw_pin(painter: &egui::Painter, center: Pos2, radius: f32) {
    painter.circle_filled(
        center + Vec2::new(0.7, 1.1),
        radius * 1.2,
        Color32::from_rgba_unmultiplied(40, 25, 25, 60),
    );
    painter.circle_filled(center, radius, PIN);
    painter.circle_stroke(center, radius, Stroke::new(1.0_f32, PIN_DARK));
    painter.circle_filled(
        center + Vec2::new(-radius * 0.32, -radius * 0.34),
        (radius * 0.34).max(0.6),
        PIN_SHINE,
    );
}

/// Ruido determinista (0..1) para variar vetas y tablones sin parpadear.
fn hash01(i: usize, salt: usize) -> f32 {
    let mut x = (i as u32)
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add((salt as u32).wrapping_mul(0x85EB_CA77));
    x ^= x >> 13;
    x = x.wrapping_mul(0xC2B2_AE3D);
    x ^= x >> 16;
    (x & 0xFFFF) as f32 / 65_535.0
}

/// Pared de ladrillos del calabozo, dibujada en espacio de pantalla. Se ve
/// cuando la cámara se aleja y el tablón queda como un objeto flotante.
fn draw_brick_wall(painter: &egui::Painter, area: Rect) {
    painter.rect_filled(area, 0.0, WALL_MORTAR);

    let bw = 78.0_f32;
    let bh = 32.0_f32;
    let gap = 3.0_f32;
    let x0 = area.left() - bw;
    let y0 = area.top() - bh;
    let rows = (area.height() / bh).ceil() as i32 + 2;
    let cols = (area.width() / bw).ceil() as i32 + 3;

    for r in 0..rows {
        let offset = if r % 2 == 0 { 0.0 } else { bw * 0.5 };
        for c in 0..cols {
            let x = x0 + c as f32 * bw + offset;
            let y = y0 + r as f32 * bh;
            let rect = Rect::from_min_size(
                pos2(x + gap * 0.5, y + gap * 0.5),
                Vec2::new(bw - gap, bh - gap),
            );
            let t = hash01((r.wrapping_mul(131) + c) as usize, 7);
            let col = mix(WALL_BRICK, WALL_BRICK_HI, t * 0.75);
            painter.rect_filled(rect, 1.5, col);
            // Luz arriba y sombra abajo de cada ladrillo.
            painter.line_segment(
                [rect.left_top(), rect.right_top()],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(210, 160, 130, 20)),
            );
            painter.line_segment(
                [rect.left_bottom(), rect.right_bottom()],
                Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 48)),
            );
        }
    }

    // Viñeta: la pared se oscurece hacia los bordes.
    for i in 0..10 {
        let s = area.shrink(4.0 + i as f32 * 9.0);
        painter.rect_stroke(
            s,
            0.0,
            Stroke::new(10.0_f32, Color32::from_rgba_unmultiplied(0, 0, 0, 9)),
            StrokeKind::Outside,
        );
    }
}

/// Tablón de madera con vetas, marco y esquinas de hierro, ajustado al
/// rectángulo proyectado del tablón.
fn draw_wood_board(painter: &egui::Painter, board: Rect) {
    if board.width() < 4.0 || board.height() < 4.0 {
        return;
    }
    // Sombra proyectada sobre la pared.
    painter.rect_filled(
        board.translate(Vec2::new(4.0, 7.0)).expand(2.0),
        5.0,
        Color32::from_rgba_unmultiplied(0, 0, 0, 90),
    );

    painter.rect_filled(board, 3.0, BG);

    let planks = ((board.width() / 130.0).round() as usize).clamp(4, 20);
    let pw = board.width().max(1.0) / planks as f32;
    for i in 0..planks {
        let x = board.left() + i as f32 * pw;
        let t = hash01(i, 1);
        let col = mix(BG, Color32::from_rgb(102, 70, 44), 0.16 + 0.34 * t);
        let plank = Rect::from_min_max(
            pos2(x, board.top()),
            pos2((x + pw).min(board.right()), board.bottom()),
        );
        painter.rect_filled(plank, 0.0, col);

        // Junta entre tablones: sombra a la derecha y brillo a la izquierda.
        painter.line_segment(
            [pos2(x + pw - 1.0, board.top()), pos2(x + pw - 1.0, board.bottom())],
            Stroke::new(2.0_f32, Color32::from_rgba_unmultiplied(18, 10, 4, 140)),
        );
        painter.line_segment(
            [pos2(x + 0.5, board.top()), pos2(x + 0.5, board.bottom())],
            Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(150, 110, 68, 35)),
        );

        // Vetas verticales onduladas.
        for g in 0..4 {
            let gt = hash01(i, g + 2);
            let gx = x + pw * (0.16 + 0.21 * g as f32 + gt * 0.1);
            let steps = 12;
            let points: Vec<Pos2> = (0..=steps)
                .map(|s| {
                    let y = board.top() + board.height() * s as f32 / steps as f32;
                    let wobble = ((s as f32 * 0.8 + gt * 6.0).sin()) * pw * 0.022;
                    pos2(gx + wobble, y)
                })
                .collect();
            painter.add(Shape::line(points, Stroke::new(1.0_f32, WOOD_GRAIN)));
        }

        // Nudo ocasional.
        if hash01(i, 11) > 0.72 {
            let kx = x + pw * (0.3 + hash01(i, 12) * 0.4);
            let ky = board.top() + board.height() * (0.2 + hash01(i, 13) * 0.6);
            for r in 1..=3 {
                painter.circle_stroke(
                    pos2(kx, ky),
                    r as f32 * pw * 0.035,
                    Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(20, 10, 4, 70)),
                );
            }
        }
    }

    // Marco grueso de madera oscura.
    let frame = 16.0_f32.min(board.width().min(board.height()) * 0.07);
    painter.rect_stroke(
        board.shrink(1.0),
        5.0,
        Stroke::new(frame, Color32::from_rgb(40, 23, 12)),
        StrokeKind::Inside,
    );
    painter.rect_stroke(
        board.shrink(frame * 0.55),
        3.0,
        Stroke::new(1.5_f32, Color32::from_rgba_unmultiplied(160, 118, 76, 80)),
        StrokeKind::Inside,
    );

    // Esquinas de hierro.
    let len = (board.width().min(board.height()) * 0.11).clamp(18.0, 70.0);
    let inset = frame * 0.7 + 3.0;
    let corners = [
        (pos2(board.left() + inset, board.top() + inset), 1.0, 1.0),
        (pos2(board.right() - inset, board.top() + inset), -1.0, 1.0),
        (pos2(board.left() + inset, board.bottom() - inset), 1.0, -1.0),
        (pos2(board.right() - inset, board.bottom() - inset), -1.0, -1.0),
    ];
    for (corner, sx, sy) in corners {
        let a = pos2(corner.x, corner.y + sy * len);
        let b = corner;
        let c = pos2(corner.x + sx * len, corner.y);
        let arm = [a, b, c];
        painter.add(Shape::line(arm.to_vec(), Stroke::new(8.0_f32, METAL)));
        painter.add(Shape::line(arm.to_vec(), Stroke::new(2.0_f32, METAL_HI)));
        painter.circle_filled(
            pos2(corner.x + sx * 10.0, corner.y + sy * 10.0),
            3.5,
            METAL_HI,
        );
    }

    // Cuerdas y anillas que cuelgan el tablón de la pared.
    let rope_drop = (board.height() * 0.16).clamp(14.0, 90.0);
    for (x, dir) in [(board.left() + board.width() * 0.16, -1.0_f32), (board.right() - board.width() * 0.16, 1.0_f32)] {
        let anchor = pos2(x, board.top() + rope_drop * 0.25);
        let top = pos2(x + dir * 12.0, board.top() - rope_drop);
        painter.line_segment(
            [anchor, top],
            Stroke::new(3.5_f32, Color32::from_rgb(96, 78, 52)),
        );
        painter.line_segment(
            [anchor, top],
            Stroke::new(1.2_f32, Color32::from_rgb(140, 118, 82)),
        );
        painter.circle_stroke(top, 4.0, Stroke::new(2.0_f32, METAL_HI));
        painter.circle_stroke(anchor, 3.0, Stroke::new(2.0_f32, METAL));
    }
}

/// Parte una línea en trozos que quepan en el ancho de la hoja.
fn wrap_line(text: &str, max_chars: usize) -> Vec<String> {
    if max_chars == 0 {
        return vec![text.to_owned()];
    }
    let mut out = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        let word_len = word.chars().count();
        let extra = if current.is_empty() {
            word_len
        } else {
            word_len + 1
        };
        if !current.is_empty() && current.chars().count() + extra > max_chars {
            out.push(std::mem::take(&mut current));
        }
        if !current.is_empty() {
            current.push(' ');
        }
        current.push_str(word);
    }
    if !current.is_empty() {
        out.push(current);
    }
    out
}

fn draw_paper(
    painter: &egui::Painter,
    area: Rect,
    paper: &Paper,
    pr: Projected,
    size: Vec2,
    pal: (Color32, Color32),
    selected: bool,
    hovered: bool,
) {
    let rect = paper_rect(pr, size);
    if !area.intersects(rect) {
        return;
    }

    let h = rect.height();
    let w = rect.width();
    let f = fog(pr.depth);
    let accent = section_color(paper.section);
    let (sheet, ink) = pal;

    if h > 8.0 {
        let shadow = rect.translate(Vec2::new(1.5, 2.5 + h * 0.012));
        let alpha = (46.0 * (1.0 - f)).clamp(0.0, 46.0) as u8;
        painter.rect_filled(
            shadow,
            3.0,
            Color32::from_rgba_unmultiplied(10, 6, 3, alpha),
        );
    }

    // La hoja es la misma que se usa en el editor: papel crema e tinta cálida.
    let fill = mix(sheet, BG, f * 0.55);
    let border = mix(Color32::from_rgb(158, 136, 102), BG, f * 0.5);
    painter.rect_filled(rect, 2.0, fill);
    painter.rect_stroke(
        rect,
        2.0,
        Stroke::new(1.0_f32, border),
        StrokeKind::Inside,
    );

    // Fibras tenues del papel.
    if h > 40.0 {
        let fiber = Color32::from_rgba_unmultiplied(122, 100, 68, 12);
        for i in 0..6 {
            let y = rect.top() + h * (0.12 + 0.14 * i as f32);
            painter.line_segment(
                [
                    pos2(rect.left() + w * 0.08, y),
                    pos2(rect.right() - w * 0.08, y + (i as f32 * 1.7).sin()),
                ],
                Stroke::new(1.0_f32, fiber),
            );
        }
    }

    if h > 34.0 {
        let clip = painter.with_clip_rect(rect.shrink(1.5));
        let ink_soft = mix(ink, BG, 0.28 + f * 0.5);
        let margin = (w * 0.11).max(2.0);
        let title_size = (h * 0.036).clamp(6.0, 18.0);

        clip.text(
            Pos2::new(rect.center().x, rect.top() + h * 0.055),
            Align2::CENTER_TOP,
            clip_title(&paper.title, 42),
            FontId::proportional(title_size),
            mix(ink, BG, f * 0.7),
        );

        let div_y = rect.top() + h * 0.115;
        clip.line_segment(
            [
                pos2(rect.left() + margin, div_y),
                pos2(rect.right() - margin, div_y),
            ],
            Stroke::new(1.0_f32, mix(border, BG, f * 0.4)),
        );

        if h > 70.0 {
            let sub_size = (h * 0.024).clamp(5.0, 12.0);
            clip.text(
                Pos2::new(rect.center().x, div_y + h * 0.016),
                Align2::CENTER_TOP,
                paper.section.icon(),
                FontId::proportional(sub_size),
                ink_soft,
            );
        }

        if h > 50.0 {
            let body_size = (h * 0.021).clamp(4.0, 12.0);
            let line_h = body_size * 1.55;
            let body_top = rect.top() + h * 0.165;
            let body_bottom = rect.bottom() - h * 0.045;
            let max_lines =
                (((body_bottom - body_top) / line_h) as usize).clamp(1, 60);
            let usable = (w - margin * 2.0).max(10.0);
            let max_chars = ((usable / (body_size * 0.52)) as usize).max(6);

            let mut lines: Vec<String> = Vec::new();
            'outer: for raw in paper_lines(paper.text, 400) {
                for piece in wrap_line(&raw, max_chars) {
                    lines.push(piece);
                    if lines.len() >= max_lines {
                        break 'outer;
                    }
                }
            }

            let body_ink = mix(ink, BG, 0.2 + f * 0.55);
            for (i, line) in lines.iter().enumerate() {
                clip.text(
                    Pos2::new(rect.left() + margin, body_top + i as f32 * line_h),
                    Align2::LEFT_TOP,
                    line,
                    FontId::proportional(body_size),
                    body_ink,
                );
            }
        }
    }

    if selected || hovered {
        let glow_alpha = if selected { 90 } else { 40 };
        painter.rect_stroke(
            rect.expand(2.0),
            4.0,
            Stroke::new(
                2.5_f32,
                Color32::from_rgba_unmultiplied(
                    accent.r(),
                    accent.g(),
                    accent.b(),
                    glow_alpha,
                ),
            ),
            StrokeKind::Outside,
        );
        painter.rect_stroke(
            rect.expand(2.0),
            4.0,
            Stroke::new(1.5_f32, accent),
            StrokeKind::Outside,
        );
    }
}

// --- Estado persistente entre frames ---------------------------------------

#[derive(Clone)]
struct BoardState {
    cam: Camera,
    selected: Option<(WorkbenchSection, usize)>,
    focus_dir: Vec3,
    zoom: f32,
    initialized: bool,
    layout: LayoutMode,
    shuffle_seed: u64,
}

impl Default for BoardState {
    fn default() -> Self {
        Self {
            cam: Camera::default(),
            selected: None,
            focus_dir: Vec3::new(0.0, 0.0, 1.0),
            zoom: 1.0,
            initialized: false,
            layout: LayoutMode::Rings,
            shuffle_seed: 0x51ED_2C3B_9A71_0F05,
        }
    }
}

fn state_id() -> Id {
    Id::new("board_state")
}

fn desired_camera(papers: &[Paper], state: &BoardState, size: Vec2) -> Camera {
    if let Some((section, index)) = state.selected {
        if let Some(paper) = papers
            .iter()
            .find(|p| p.section == section && p.index == index)
        {
            let distance = FOCUS_DISTANCE * state.zoom;
            return Camera {
                pos: paper.center.add(state.focus_dir.mul(distance)),
                target: paper.center,
            };
        }
    }
    overview_camera(papers, state.zoom, size)
}

// --- Punto de entrada -------------------------------------------------------

/// Dibuja la pizarra 3D. Devuelve el papel que el usuario quiere abrir en el
/// editor, si ha pulsado "Abrir en el editor".
pub fn show(
    ctx: &Context,
    view: &ViewSettings,
    format: &PageFormat,
) -> Option<(WorkbenchSection, usize)> {
    let lang = view.language;
    let tr = lang.tr();

    // La hoja del tablón usa la misma proporción y los mismos colores que la
    // hoja real del editor, así lo que se ve aquí es idéntico a la página.
    let aspect = if format.height > 1.0 {
        format.width / format.height
    } else {
        0.707
    };
    let size = Vec2::new(PAPER_H * aspect.clamp(0.4, 2.5), PAPER_H);
    let pal = view.paper_colors();
    let mut state = ctx
        .data(|d| d.get_temp::<BoardState>(state_id()))
        .unwrap_or_default();
    let papers = build_papers(view, state.layout, state.shuffle_seed, size);
    let mut open_request = None;

    if let Some((section, index)) = state.selected {
        let count = match section {
            WorkbenchSection::Story => view.chapters.len(),
            WorkbenchSection::Characters => view.characters.len(),
            WorkbenchSection::Worldbuilding => view.worldbuilding.len(),
            WorkbenchSection::Drafts => view.drafts.len(),
            WorkbenchSection::Outline => view.outline.len(),
            WorkbenchSection::Notes => view.notes.len(),
            WorkbenchSection::Resources => 0,
        };
        if index >= count {
            state.selected = None;
        }
    }

    egui::CentralPanel::default()
        .frame(egui::Frame::new().fill(BG))
        .show(ctx, |ui| {
            let (area, response) = ui.allocate_exact_size(ui.available_size(), Sense::click());
            let painter = ui.painter_at(area);

            let scroll = ui.input(|i| i.raw_scroll_delta.y);
            let pointer_over = ui
                .input(|i| i.pointer.hover_pos())
                .is_some_and(|p| area.contains(p));
            if pointer_over && scroll.abs() > 0.01 {
                state.zoom = (state.zoom * (1.0 - scroll * 0.0015)).clamp(0.35, 3.0);
                ctx.request_repaint();
            }

            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                state.selected = None;
            }

            let desired = desired_camera(&papers, &state, size);

            if !state.initialized {
                state.cam = Camera {
                    pos: desired.pos.add(Vec3::new(0.0, 5.0, 24.0)),
                    target: desired.target,
                };
                state.initialized = true;
            }

            let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.1);
            let t = 1.0 - (-dt * 3.0).exp();
            state.cam.pos = state.cam.pos.lerp(desired.pos, t);
            state.cam.target = state.cam.target.lerp(desired.target, t);

            let settled = state.cam.pos.sub(desired.pos).len() < 0.02
                && state.cam.target.sub(desired.target).len() < 0.02;
            if !settled {
                ctx.request_repaint();
            }

            let projected: Vec<Option<Projected>> = papers
                .iter()
                .map(|paper| project(paper.center, &state.cam, area))
                .collect();
            let mut order: Vec<usize> = (0..papers.len())
                .filter(|&i| projected[i].is_some())
                .collect();
            order.sort_by(|&a, &b| {
                let da = projected[a].map_or(0.0, |p| p.depth);
                let db = projected[b].map_or(0.0, |p| p.depth);
                db.partial_cmp(&da).unwrap_or(std::cmp::Ordering::Equal)
            });

            // Pared de ladrillos y tablón de madera. El tablón se proyecta como
            // un billboard, así al alejarse se ve la pared alrededor y las hojas
            // quedan siempre dentro de sus bordes.
            let (board_center, board_size) = board_layout(&papers, size);
            let board_rect = project(board_center, &state.cam, area)
                .map(|pr| {
                    Rect::from_center_size(
                        pr.center,
                        Vec2::new(
                            (board_size.x * pr.scale).max(1.0),
                            (board_size.y * pr.scale).max(1.0),
                        ),
                    )
                })
                .unwrap_or_else(|| {
                    Rect::from_center_size(area.center(), Vec2::new(1.0, 1.0))
                });
            draw_brick_wall(&painter, area);
            draw_wood_board(&painter, board_rect);
            let board_painter = painter.with_clip_rect(board_rect.intersect(area));

            let pointer = ui.input(|i| i.pointer.hover_pos());
            let mut hovered: Option<usize> = None;
            if let Some(pos) = pointer {
                if area.contains(pos) {
                    for &i in &order {
                        if let Some(pr) = projected[i] {
                            if paper_rect(pr, size).contains(pos) {
                                hovered = Some(i);
                            }
                        }
                    }
                }
            }

            if response.clicked() {
                match hovered {
                    Some(i) => {
                        let paper = &papers[i];
                        state.selected = Some((paper.section, paper.index));
                        let mut dir = state.cam.pos.sub(paper.center);
                        if dir.len() < 1.0 {
                            dir = Vec3::new(0.0, 0.15, 1.0);
                        }
                        state.focus_dir = dir.normalized();
                        state.zoom = 1.0;
                    }
                    None => state.selected = None,
                }
            }

            if response.double_clicked() {
                if let Some(i) = hovered {
                    open_request = Some((papers[i].section, papers[i].index));
                }
            }

            if hovered.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }

            for &i in &order {
                let Some(pr) = projected[i] else { continue };
                let paper = &papers[i];
                let selected = state.selected == Some((paper.section, paper.index));
                draw_paper(
                    &board_painter,
                    area,
                    paper,
                    pr,
                    size,
                    pal,
                    selected,
                    hovered == Some(i),
                );
            }

            for i in 0..papers.len().saturating_sub(1) {
                let (Some(pa), Some(pb)) = (projected[i], projected[i + 1]) else {
                    continue;
                };
                let scale = (pa.scale + pb.scale) * 0.5;
                let width = (scale * 0.045).clamp(1.6, 5.0);
                draw_yarn(&board_painter, pin_pos(pa, size), pin_pos(pb, size), width);
            }

            for &i in &order {
                let Some(pr) = projected[i] else { continue };
                draw_pin(&board_painter, pin_pos(pr, size), pin_radius(pr, size));
            }

            // Botones para cambiar el reparto de las hojas o desordenarlas.
            egui::Area::new(Id::new("board_layout"))
                .anchor(Align2::RIGHT_TOP, Vec2::new(-20.0, 16.0))
                .show(ctx, |ui| {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(46, 30, 18))
                        .stroke(Stroke::new(1.0_f32, Color32::from_rgb(150, 118, 76)))
                        .corner_radius(8.0)
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| {
                            ui.horizontal(|ui| {
                                for mode in LayoutMode::ALL {
                                    let active = state.layout == mode;
                                    let text = egui::RichText::new(mode.label(&tr))
                                        .size(12.0)
                                        .color(if active {
                                            Color32::from_rgb(40, 26, 14)
                                        } else {
                                            Color32::from_rgb(232, 214, 178)
                                        });
                                    let btn = egui::Button::new(text)
                                        .fill(if active {
                                            GOLD
                                        } else {
                                            Color32::from_rgb(76, 52, 32)
                                        })
                                        .corner_radius(6.0);
                                    if ui.add(btn).clicked() {
                                        state.layout = mode;
                                        state.selected = None;
                                    }
                                }
                                let shuffle = egui::Button::new(
                                    egui::RichText::new(tr.tower_shuffle)
                                        .size(12.0)
                                        .color(Color32::from_rgb(232, 214, 178)),
                                )
                                .fill(Color32::from_rgb(76, 52, 32))
                                .corner_radius(6.0);
                                if ui.add(shuffle).clicked() {
                                    state.layout = LayoutMode::Loose;
                                    state.shuffle_seed = state
                                        .shuffle_seed
                                        .wrapping_add(0x9E37_79B9_7F4A_7C15);
                                    state.selected = None;
                                }
                            });
                        });
                });

            painter.text(
                Pos2::new(area.center().x, area.top() + 22.0),
                Align2::CENTER_TOP,
                tr.tower_title,
                FontId::proportional(11.0),
                GOLD,
            );

            if papers.is_empty() {
                painter.text(
                    Pos2::new(area.center().x, area.center().y - 12.0),
                    Align2::CENTER_BOTTOM,
                    tr.tower_empty_title,
                    FontId::proportional(16.0),
                    Color32::from_rgb(226, 203, 158),
                );
                painter.text(
                    Pos2::new(area.center().x, area.center().y + 8.0),
                    Align2::CENTER_TOP,
                    tr.tower_empty_subtitle,
                    FontId::proportional(12.5),
                    Color32::from_rgb(190, 168, 132),
                );
            } else {
                let hint = if state.selected.is_some() {
                    tr.tower_hint_selected
                } else {
                    tr.tower_hint_overview
                };
                painter.text(
                    Pos2::new(area.center().x, area.bottom() - 26.0),
                    Align2::CENTER_BOTTOM,
                    hint,
                    FontId::proportional(12.5),
                    Color32::from_rgb(196, 176, 142),
                );
            }

            if let Some((section, index)) = state.selected {
                let title = papers
                    .iter()
                    .find(|p| p.section == section && p.index == index)
                    .map(|p| p.title.clone())
                    .unwrap_or_default();
                let accent = section_color(section);
                let ink = Color32::from_rgb(46, 32, 20);
                let gray = Color32::from_rgb(110, 88, 62);

                egui::Area::new(Id::new("board_card"))
                    .anchor(Align2::LEFT_BOTTOM, Vec2::new(64.0, -22.0))
                    .show(ctx, |ui| {
                        egui::Frame::new()
                            .fill(Color32::from_rgb(244, 234, 210))
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(150, 122, 82)))
                            .corner_radius(6.0)
                            .inner_margin(egui::Margin::symmetric(14, 12))
                            .show(ui, |ui| {
                                ui.set_max_width(280.0);
                                ui.label(
                                    egui::RichText::new(format!("{} {}", section.icon(), title))
                                        .size(14.0)
                                        .strong()
                                        .color(ink),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} {} · {} {}",
                                        section.icon(),
                                        lang.tower_section_name(section),
                                        tr.tower_paper_label,
                                        index + 1
                                    ))
                                    .size(11.5)
                                    .color(gray),
                                );
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    let open = egui::Button::new(
                                        egui::RichText::new(tr.tower_open_editor)
                                            .size(12.5)
                                            .color(Color32::WHITE),
                                    )
                                    .fill(accent)
                                    .corner_radius(6.0);
                                    if ui.add(open).clicked() {
                                        open_request = Some((section, index));
                                    }

                                    let back = egui::Button::new(
                                        egui::RichText::new(tr.tower_overview_btn)
                                            .size(12.5)
                                            .color(ink),
                                    )
                                    .fill(Color32::from_rgb(228, 214, 186))
                                    .corner_radius(6.0);
                                    if ui.add(back).clicked() {
                                        state.selected = None;
                                    }
                                });
                            });
                    });
            }
        });

    ctx.data_mut(|d| d.insert_temp(state_id(), state));
    open_request
}