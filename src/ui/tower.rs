//! Vista "Pizarra": un espacio blanco donde se apilan los papeles del
//! proyecto. Cada papel lleva un pin rojo y una hebra de hilo los cose
//! todos en orden. La cámara solo se mueve al seleccionar un papel (viaje
//! espacial); la rueda del ratón acerca o aleja en profundidad (Z).
//!
//! No usa un motor 3D: proyecta puntos con una cámara en perspectiva y dibuja
//! los papeles como billboards (siempre de cara a la cámara).

use crate::{
    document::{plain_line, PAGE_BREAK},
    settings::{ViewSettings, WorkbenchSection},
};
use eframe::egui::{
    self, Align2, Color32, Context, FontId, Id, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Vec2,
};
use std::f32::consts::{PI, TAU};

// --- Constantes de la escena ------------------------------------------------

/// Tamaño de un papel en unidades del mundo.
const PAPER_W: f32 = 2.35;
const PAPER_H: f32 = 3.15;
/// Separación vertical entre papeles de una misma columna.
const STACK_STEP: f32 = 3.55;
/// Giro en espiral de cada papel respecto al anterior.
const SPIRAL: f32 = 0.30;
/// Radio de la columna que forma cada sección.
const STRAND_RADIUS: f32 = 9.5;
/// Pequeño desfase vertical entre secciones para que no coincidan en altura.
const SECTION_STAGGER: f32 = 0.9;
/// Fondo del espacio (blanco cálido).
const BG: Color32 = Color32::from_rgb(250, 249, 247);
const FOV_Y: f32 = 60.0 * PI / 180.0;
/// Distancia a la que la cámara se detiene delante de un papel.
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
    let center =
        viewport.center() + Vec2::new(rel.dot(right) * scale, -rel.dot(up) * scale);
    Some(Projected {
        center,
        depth,
        scale,
    })
}

// --- Contenido de la torre --------------------------------------------------

struct Paper<'a> {
    section: WorkbenchSection,
    index: usize,
    center: Vec3,
    title: String,
    text: &'a str,
}

fn section_angle(section: WorkbenchSection) -> f32 {
    // Las tres columnas miran de frente: centro, izquierda y derecha.
    let base = PI * 0.5;
    match section {
        WorkbenchSection::Story => base,
        WorkbenchSection::Characters => base + TAU / 3.0,
        WorkbenchSection::Worldbuilding => base + 2.0 * TAU / 3.0,
    }
}

fn section_ordinal(section: WorkbenchSection) -> usize {
    match section {
        WorkbenchSection::Story => 0,
        WorkbenchSection::Characters => 1,
        WorkbenchSection::Worldbuilding => 2,
    }
}

fn section_name(section: WorkbenchSection) -> &'static str {
    match section {
        WorkbenchSection::Story => "Story",
        WorkbenchSection::Characters => "Characters",
        WorkbenchSection::Worldbuilding => "Worldbuilding",
    }
}

fn section_color(section: WorkbenchSection) -> Color32 {
    match section {
        WorkbenchSection::Story => Color32::from_rgb(122, 101, 201),
        WorkbenchSection::Characters => Color32::from_rgb(68, 148, 157),
        WorkbenchSection::Worldbuilding => Color32::from_rgb(190, 142, 74),
    }
}

fn add_strand<'a>(
    papers: &mut Vec<Paper<'a>>,
    view: &'a ViewSettings,
    section: WorkbenchSection,
) {
    let base = section_angle(section);
    let stagger = section_ordinal(section) as f32 * SECTION_STAGGER;
    let count = match section {
        WorkbenchSection::Story => view.chapters.len(),
        WorkbenchSection::Characters => view.characters.len(),
        WorkbenchSection::Worldbuilding => view.worldbuilding.len(),
    };
    for index in 0..count {
        let (title, text) = match section {
            WorkbenchSection::Story => (
                view.chapters[index].display_name(),
                view.chapters[index].text.as_str(),
            ),
            WorkbenchSection::Characters => (
                view.characters[index].display_name(),
                view.characters[index].text.as_str(),
            ),
            WorkbenchSection::Worldbuilding => (
                view.worldbuilding[index].display_name(),
                view.worldbuilding[index].text.as_str(),
            ),
        };
        let angle = base + index as f32 * SPIRAL;
        let radius = STRAND_RADIUS + index as f32 * 0.03;
        papers.push(Paper {
            section,
            index,
            center: Vec3::new(
                angle.cos() * radius,
                -(index as f32) * STACK_STEP - stagger,
                angle.sin() * radius,
            ),
            title,
            text,
        });
    }
}

fn build_papers(view: &ViewSettings) -> Vec<Paper<'_>> {
    // El orden del vector es también el orden de la hebra: Story, Characters,
    // Worldbuilding.
    let mut papers = Vec::new();
    add_strand(&mut papers, view, WorkbenchSection::Story);
    add_strand(&mut papers, view, WorkbenchSection::Characters);
    add_strand(&mut papers, view, WorkbenchSection::Worldbuilding);
    papers
}

fn overview_camera(papers: &[Paper], zoom: f32) -> Camera {
    let mut top = 0.0f32;
    let mut bottom = 0.0f32;
    if let Some(first) = papers.first() {
        top = first.center.y;
        bottom = first.center.y;
    }
    for paper in papers {
        top = top.max(paper.center.y);
        bottom = bottom.min(paper.center.y);
    }

    let mid_y = (top + bottom) * 0.5;
    let height = (top - bottom) + PAPER_H * 1.4;
    let target = Vec3::new(0.0, mid_y, 0.0);
    let distance = (height * 1.05 + 8.0).max(17.0);
    let lift = height * 0.16 + 3.0;
    let offset = Vec3::new(0.0, lift, distance).mul(zoom);

    Camera {
        pos: target.add(offset),
        target,
    }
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

fn paper_rect(pr: Projected) -> Rect {
    Rect::from_center_size(
        pr.center,
        Vec2::new(
            (PAPER_W * pr.scale).max(2.0),
            (PAPER_H * pr.scale).max(2.0),
        ),
    )
}

fn pin_radius(pr: Projected) -> f32 {
    (paper_rect(pr).width() * 0.055).clamp(1.5, 6.5)
}

/// El pin está en la esquina superior izquierda de cada hoja.
fn pin_pos(pr: Projected) -> Pos2 {
    let rect = paper_rect(pr);
    let r = pin_radius(pr);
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

    // Sombra suave, cuerpo del hilo y brillo desplazado (hebra torcida).
    painter.add(Shape::line(
        points.clone(),
        Stroke::new(width + 1.8, YARN_SHADOW),
    ));
    painter.add(Shape::line(
        points.clone(),
        Stroke::new(width, YARN),
    ));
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
    // Sombra y base.
    painter.circle_filled(
        center + Vec2::new(0.7, 1.1),
        radius * 1.2,
        Color32::from_rgba_unmultiplied(40, 25, 25, 60),
    );
    painter.circle_filled(center, radius, PIN);
    painter.circle_stroke(center, radius, Stroke::new(1.0_f32, PIN_DARK));
    // Brillo de la cabeza del pin.
    painter.circle_filled(
        center + Vec2::new(-radius * 0.32, -radius * 0.34),
        (radius * 0.34).max(0.6),
        PIN_SHINE,
    );
}

fn draw_paper(
    painter: &egui::Painter,
    area: Rect,
    paper: &Paper,
    pr: Projected,
    selected: bool,
    hovered: bool,
) {
    let rect = paper_rect(pr);
    if !area.intersects(rect) {
        return;
    }

    let h = rect.height();
    let w = rect.width();
    let f = fog(pr.depth);
    let accent = section_color(paper.section);

    // Sombra suave para separar el papel del fondo blanco.
    if h > 8.0 {
        let shadow = rect.translate(Vec2::new(1.5, 2.5 + h * 0.012));
        let alpha = (28.0 * (1.0 - f)).clamp(0.0, 28.0) as u8;
        painter.rect_filled(
            shadow,
            3.0,
            Color32::from_rgba_unmultiplied(20, 18, 16, alpha),
        );
    }

    let fill = mix(Color32::from_rgb(255, 255, 255), BG, f * 0.6);
    let border = mix(Color32::from_rgb(206, 200, 190), BG, f);
    painter.rect_filled(rect, 2.0, fill);
    painter.rect_stroke(rect, 2.0, Stroke::new(1.0_f32, border), StrokeKind::Inside);

    // Lomo superior con el color de la sección.
    let band = Rect::from_min_size(rect.min, Vec2::new(w, (h * 0.045).max(1.5)));
    painter.rect_filled(band, 1.0, accent);

    if h > 30.0 {
        let ink = mix(Color32::from_rgb(48, 44, 52), BG, f * 0.8);
        let margin = (w * 0.085).max(2.0);
        let title_size = (h * 0.052).clamp(6.0, 16.0);
        let clip = painter.with_clip_rect(rect.shrink(1.5));

        clip.text(
            Pos2::new(rect.center().x, rect.top() + band.height() + h * 0.035),
            Align2::CENTER_TOP,
            clip_title(&paper.title, 40),
            FontId::proportional(title_size),
            ink,
        );

        // Contenido real de la hoja, recortado al papel.
        if h > 44.0 {
            let body_size = (h * 0.043).clamp(4.5, 15.0);
            let line_h = body_size * 1.55;
            let body_top = rect.top() + h * 0.20;
            let body_bottom = rect.bottom() - h * 0.05;
            let max_lines = (((body_bottom - body_top) / line_h) as usize).clamp(1, 40);
            let body_ink = mix(Color32::from_rgb(72, 68, 74), BG, f * 0.8);

            for (i, line) in paper_lines(paper.text, max_lines).iter().enumerate() {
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
struct TowerState {
    cam: Camera,
    selected: Option<(WorkbenchSection, usize)>,
    /// Dirección desde el papel seleccionado hacia la cámara.
    focus_dir: Vec3,
    /// Multiplicador de distancia: la rueda mueve la cámara en Z.
    zoom: f32,
    initialized: bool,
}

impl Default for TowerState {
    fn default() -> Self {
        Self {
            cam: Camera::default(),
            selected: None,
            focus_dir: Vec3::new(0.0, 0.0, 1.0),
            zoom: 1.0,
            initialized: false,
        }
    }
}

fn state_id() -> Id {
    Id::new("tower_state")
}

fn desired_camera(papers: &[Paper], state: &TowerState) -> Camera {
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
    overview_camera(papers, state.zoom)
}

// --- Punto de entrada -------------------------------------------------------

/// Dibuja la torre 3D. Devuelve el papel que el usuario quiere abrir en el
/// editor, si ha pulsado "Abrir en el editor".
pub fn show(ctx: &Context, view: &ViewSettings) -> Option<(WorkbenchSection, usize)> {
    let papers = build_papers(view);
    let mut state = ctx
        .data(|d| d.get_temp::<TowerState>(state_id()))
        .unwrap_or_default();
    let mut open_request = None;

    // Si el papel seleccionado ya no existe (proyecto nuevo, sección reiniciada…).
    if let Some((section, index)) = state.selected {
        let count = match section {
            WorkbenchSection::Story => view.chapters.len(),
            WorkbenchSection::Characters => view.characters.len(),
            WorkbenchSection::Worldbuilding => view.worldbuilding.len(),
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
            painter.rect_filled(area, 0.0, BG);

            // Rueda: dolly en Z (acercar / alejar la cámara).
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

            let desired = desired_camera(&papers, &state);

            // Primera vez: entrar volando desde lejos.
            if !state.initialized {
                state.cam = Camera {
                    pos: desired.pos.add(Vec3::new(0.0, 5.0, 24.0)),
                    target: desired.target,
                };
                state.initialized = true;
            }

            // Viaje suave con suavizado exponencial (rápido al salir, lento al llegar).
            let dt = ui.input(|i| i.stable_dt).clamp(0.0, 0.1);
            let t = 1.0 - (-dt * 3.0).exp();
            state.cam.pos = state.cam.pos.lerp(desired.pos, t);
            state.cam.target = state.cam.target.lerp(desired.target, t);

            let settled = state.cam.pos.sub(desired.pos).len() < 0.02
                && state.cam.target.sub(desired.target).len() < 0.02;
            if !settled {
                ctx.request_repaint();
            }

            // Proyección y orden de dibujo (de lejos a cerca).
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

            // Papel bajo el cursor: se queda el más cercano (el último de la lista).
            let pointer = ui.input(|i| i.pointer.hover_pos());
            let mut hovered: Option<usize> = None;
            if let Some(pos) = pointer {
                if area.contains(pos) {
                    for &i in &order {
                        if let Some(pr) = projected[i] {
                            if paper_rect(pr).contains(pos) {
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
                        // Se acerca desde la dirección en la que está la cámara ahora.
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

            // Doble clic: seleccionar y abrir directamente en el editor.
            if response.double_clicked() {
                if let Some(i) = hovered {
                    open_request = Some((papers[i].section, papers[i].index));
                }
            }

            if hovered.is_some() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }

            // 1. Papeles (de lejos a cerca).
            for &i in &order {
                let Some(pr) = projected[i] else { continue };
                let paper = &papers[i];
                let selected = state.selected == Some((paper.section, paper.index));
                draw_paper(&painter, area, paper, pr, selected, hovered == Some(i));
            }

            // 2. La hebra de hilo: cose todos los papeles en orden, por delante.
            for i in 0..papers.len().saturating_sub(1) {
                let (Some(pa), Some(pb)) = (projected[i], projected[i + 1]) else {
                    continue;
                };
                let scale = (pa.scale + pb.scale) * 0.5;
                let width = (scale * 0.045).clamp(1.6, 5.0);
                draw_yarn(&painter, pin_pos(pa), pin_pos(pb), width);
            }

            // 3. Pines rojos encima de todo, para que el hilo parezca cosido.
            for &i in &order {
                let Some(pr) = projected[i] else { continue };
                draw_pin(&painter, pin_pos(pr), pin_radius(pr));
            }

            // Título y ayuda, discretos sobre el blanco.
            painter.text(
                Pos2::new(area.center().x, area.top() + 22.0),
                Align2::CENTER_TOP,
                "PIZARRA",
                FontId::proportional(11.0),
                Color32::from_rgb(192, 187, 180),
            );

            if papers.is_empty() {
                painter.text(
                    Pos2::new(area.center().x, area.center().y - 12.0),
                    Align2::CENTER_BOTTOM,
                    "Aún no hay papeles",
                    FontId::proportional(16.0),
                    Color32::from_rgb(120, 115, 108),
                );
                painter.text(
                    Pos2::new(area.center().x, area.center().y + 8.0),
                    Align2::CENTER_TOP,
                    "Crea capítulos, personajes o entradas de worldbuilding para ver la pizarra",
                    FontId::proportional(12.5),
                    Color32::from_rgb(160, 154, 146),
                );
            } else {
                let hint = if state.selected.is_some() {
                    "Rueda: acercar / alejar · Esc: vista general"
                } else {
                    "Haz clic en un papel para viajar · Rueda: acercar / alejar"
                };
                painter.text(
                    Pos2::new(area.center().x, area.bottom() - 26.0),
                    Align2::CENTER_BOTTOM,
                    hint,
                    FontId::proportional(12.5),
                    Color32::from_rgb(165, 160, 152),
                );
            }

            // Tarjeta del papel seleccionado.
            if let Some((section, index)) = state.selected {
                let title = papers
                    .iter()
                    .find(|p| p.section == section && p.index == index)
                    .map(|p| p.title.clone())
                    .unwrap_or_default();
                let accent = section_color(section);
                let dark = Color32::from_rgb(45, 42, 48);
                let gray = Color32::from_rgb(120, 115, 108);

                egui::Area::new(Id::new("tower_card"))
                    .anchor(Align2::LEFT_BOTTOM, Vec2::new(64.0, -22.0))
                    .show(ctx, |ui| {
                        egui::Frame::new()
                            .fill(Color32::WHITE)
                            .stroke(Stroke::new(1.0_f32, Color32::from_rgb(214, 209, 200)))
                            .corner_radius(10.0)
                            .inner_margin(egui::Margin::symmetric(14, 12))
                            .show(ui, |ui| {
                                ui.set_max_width(280.0);
                                ui.label(
                                    egui::RichText::new(&title)
                                        .size(14.0)
                                        .strong()
                                        .color(dark),
                                );
                                ui.label(
                                    egui::RichText::new(format!(
                                        "{} · papel {}",
                                        section_name(section),
                                        index + 1
                                    ))
                                    .size(11.5)
                                    .color(gray),
                                );
                                ui.add_space(8.0);
                                ui.horizontal(|ui| {
                                    let open = egui::Button::new(
                                        egui::RichText::new("Abrir en el editor")
                                            .size(12.5)
                                            .color(Color32::WHITE),
                                    )
                                    .fill(accent)
                                    .corner_radius(6.0);
                                    if ui.add(open).clicked() {
                                        open_request = Some((section, index));
                                    }

                                    let back = egui::Button::new(
                                        egui::RichText::new("Vista general")
                                            .size(12.5)
                                            .color(dark),
                                    )
                                    .fill(Color32::from_rgb(240, 238, 233))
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
