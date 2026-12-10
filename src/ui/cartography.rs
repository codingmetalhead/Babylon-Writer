//! Vista de cartografía: un pergamino editable con pincel de terreno,
//! sellos de montañas, bosques, reinos y etiquetas caligráficas.

use crate::{
    cartography::{
        CartoTool, CartographyMap, CartographyState, Dirty, ElementKind, InkKind, LabelFrame,
        LabelStyle, MapElement, MapTemplate, SheetFormat, StampMode,
    },
    cartography_render::LiveMap,
    i18n::Language,
    settings::{ViewMode, ViewSettings},
    theme::{color, Palette},
};
use eframe::egui::epaint::text::{LayoutJob, TextFormat};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, Context, FontFamily, FontId, Frame, Id, Key, Modifiers, Pos2,
    Rect, RichText, Sense, Shape, Stroke, TextureOptions, Ui, UiBuilder, Vec2,
};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

#[path = "cartography_art.rs"]
pub mod art;
use art::Icon;

const DESK: Color32 = Color32::from_rgb(57, 45, 34);
const PAPER_EDGE: Color32 = Color32::from_rgb(183, 148, 108);
/// Tinta de los dibujos y textos: contorno oscuro, sin rellenos de color.
const INK: Color32 = Color32::from_rgb(43, 33, 23);
const INK_SOFT: Color32 = Color32::from_rgb(96, 76, 54);
/// Distancia mínima (fracción del ancho del mapa) a la costa para poder
/// colocar un barco: debe quedar mar adentro, no pegado a la orilla.
const SHIP_OFFSHORE: f32 = 0.02;
/// Borde de la tierra firme #785c44.
#[allow(dead_code)]
const COAST: Color32 = Color32::from_rgb(120, 92, 68);

fn t(lang: Language, es: &'static str, en: &'static str, pt: &'static str) -> &'static str {
    match lang {
        Language::Spanish => es,
        Language::English => en,
        Language::Portuguese => pt,
    }
}

fn element_name(kind: ElementKind, lang: Language) -> &'static str {
    match kind {
        ElementKind::Mountain => t(lang, "Montaña", "Mountain", "Montanha"),
        ElementKind::MountainRange => t(lang, "Cordillera", "Range", "Cordilheira"),
        ElementKind::Hill => t(lang, "Colina", "Hill", "Colina"),
        ElementKind::Tree => t(lang, "Árbol", "Tree", "Árvore"),
        ElementKind::Forest => t(lang, "Bosque", "Forest", "Floresta"),
        ElementKind::Castle => t(lang, "Castillo", "Castle", "Castelo"),
        ElementKind::Tower => t(lang, "Torre", "Tower", "Torre"),
        ElementKind::Town => t(lang, "Pueblo", "Town", "Vila"),
        ElementKind::Crown => t(lang, "Reino", "Kingdom", "Reino"),
        ElementKind::Banner => t(lang, "Territorio", "Territory", "Território"),
        ElementKind::Skull => t(lang, "Ruinas", "Ruins", "Ruínas"),
        ElementKind::Ship => t(lang, "Puerto", "Harbor", "Porto"),
        ElementKind::Compass => t(lang, "Compás", "Compass", "Bússola"),
        ElementKind::Label => t(lang, "Rótulo", "Label", "Rótulo"),
    }
}

fn label_style_name(s: LabelStyle, lang: Language) -> &'static str {
    match s {
        LabelStyle::Title => t(lang, "Título del mapa", "Map title", "Título do mapa"),
        LabelStyle::Region => t(lang, "Región", "Region", "Região"),
        LabelStyle::Place => t(lang, "Lugar", "Place", "Lugar"),
        LabelStyle::Sea => t(lang, "Mar", "Sea", "Mar"),
    }
}

fn label_frame_name(f: LabelFrame, lang: Language) -> &'static str {
    match f {
        LabelFrame::Plain => t(lang, "Sin marco", "No frame", "Sem moldura"),
        LabelFrame::Cartouche => t(lang, "Cartela", "Cartouche", "Cartela"),
        LabelFrame::Ribbon => t(lang, "Cinta", "Ribbon", "Fita"),
        LabelFrame::Scroll => t(lang, "Rollo", "Scroll", "Rolo"),
    }
}

fn sheet_name(f: SheetFormat, lang: Language) -> &'static str {
    match f {
        SheetFormat::Portrait => t(lang, "Vertical", "Portrait", "Vertical"),
        SheetFormat::Landscape => t(lang, "Horizontal", "Landscape", "Horizontal"),
        SheetFormat::LandscapeLarge => t(lang, "Horizontal grande", "Large landscape", "Horizontal grande"),
        SheetFormat::PortraitLarge => t(lang, "Vertical grande", "Large portrait", "Vertical grande"),
    }
}

#[derive(Clone)]
struct CachedMap {
    revision: u64,
    live: Arc<Mutex<LiveMap>>,
    texture: egui::TextureHandle,
}

/// Textura cacheada. Siempre a resolución completa: cuando el pincel o los
/// sellos cambian una zona, solo se recalcula ese rectángulo (más el margen
/// que alcanzan el ruido, el contorno y las ondas) y se sube como
/// actualización parcial de la textura. Los demás cambios (estilo, formato de
/// hoja, deshacer, carga) regeneran la imagen completa.
fn map_cache(ctx: &Context, st: &mut CartographyState) -> CachedMap {
    let id = Id::new("cartography_map_cache");
    let prev = ctx.data(|d| d.get_temp::<CachedMap>(id));
    if let Some(c) = &prev {
        if c.revision == st.revision {
            return c.clone();
        }
    }
    let dirty = st.take_dirty();
    if let (Some(c), Dirty::Partial { cells, stamps }) = (prev.as_ref(), dirty) {
        let mut live = c.live.lock().unwrap_or_else(|e| e.into_inner());
        let mut rects = Vec::new();
        let mut ok = true;
        if let Some(r) = cells {
            match live.update_cells(&st.map, r) {
                Some(b) => rects.push(b),
                None => ok = false,
            }
        }
        if ok {
            if let Some(r) = stamps {
                match live.update_stamps(&st.map, r) {
                    Some(b) => rects.push(b),
                    None => ok = false,
                }
            }
        }
        if ok {
            let mut texture = c.texture.clone();
            for b in rects {
                if b.2 > b.0 && b.3 > b.1 {
                    texture.set_partial([b.0, b.1], live.region(b), TextureOptions::LINEAR);
                }
            }
            drop(live);
            let cached = CachedMap {
                revision: st.revision,
                live: c.live.clone(),
                texture,
            };
            ctx.data_mut(|d| d.insert_temp(id, cached.clone()));
            return cached;
        }
    }
    let live = LiveMap::new(&st.map);
    let image = live.image().clone();
    let texture = match prev {
        Some(c) => {
            let mut tex = c.texture;
            tex.set(image, TextureOptions::LINEAR);
            tex
        }
        None => ctx.load_texture("cartography_map", image, TextureOptions::LINEAR),
    };
    let cached = CachedMap {
        revision: st.revision,
        live: Arc::new(Mutex::new(live)),
        texture,
    };
    ctx.data_mut(|d| d.insert_temp(id, cached.clone()));
    cached
}

/// Devuelve `true` si el mapa cambió y hay que guardar el proyecto.
pub fn show(ctx: &Context, view: &mut ViewSettings) -> bool {
    let lang = view.language;
    let theme = view.theme;
    view.cartography.ensure_valid();
    let mut changed = false;
    let has_map = view.cartography.active.is_some();
    let multi = view.cartography.multi_view;

    // Deshacer/rehacer del mapa. Los atajos del documento quedan desactivados
    // en este modo para no tocar el texto del proyecto.
    if has_map && !multi && !ctx.wants_keyboard_input() {
        let redo = ctx.input_mut(|i| {
            i.consume_key(Modifiers::COMMAND | Modifiers::SHIFT, Key::Z)
                || i.consume_key(Modifiers::COMMAND, Key::Y)
        });
        let undo = ctx.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Z));
        if redo && view.cartography.redo() {
            changed = true;
        }
        if undo && view.cartography.undo() {
            changed = true;
        }
        // Suprimir borra el rótulo seleccionado.
        let del = ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete));
        if del {
            if let Some(idx) = view.cartography.selected {
                if idx < view.cartography.map.elements.len() {
                    view.cartography.push_undo();
                    view.cartography.map.elements.remove(idx);
                    view.cartography.bump();
                    changed = true;
                }
            }
        }
    }

    // Solo el mapa activo tiene textura a resolución completa.
    if !has_map {
        ctx.data_mut(|d| d.remove::<CachedMap>(Id::new("cartography_map_cache")));
    }
    let thumbs = thumbnails(ctx, &view.cartography);

    let panel_bg = crate::theme::color_a(
        theme.panel,
        view.surface_alpha(crate::settings::Surface::Panels),
    );
    let chrome_bg = crate::theme::color_a(
        theme.panel,
        view.surface_alpha(crate::settings::Surface::Chrome),
    );
    egui::TopBottomPanel::top("cartography_viewbar")
        .frame(Frame::new().fill(chrome_bg).inner_margin(7.0))
        .show(ctx, |ui| {
            view_bar(ui, &mut view.cartography, lang, theme);
        });

    egui::SidePanel::left("cartography_workbench")
        .resizable(false)
        .exact_width(216.0)
        .frame(Frame::new().fill(panel_bg).inner_margin(10.0))
        .show(ctx, |ui| {
            changed |= workbench(ui, &mut view.cartography, lang, theme, &thumbs);
        });

    if multi {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(DESK))
            .show(ctx, |ui| {
                ctx.data_mut(|d| d.insert_temp(Id::new("cartography_center_rect"), ui.max_rect()));
                multi_view(ui, &mut view.cartography, lang, &thumbs);
            });
    } else if has_map {
        egui::SidePanel::right("cartography_tools")
            .resizable(false)
            .exact_width(292.0)
            .frame(
                Frame::new()
                    .fill(panel_bg)
                    .inner_margin(12.0),
            )
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        changed |= tools_panel(ui, &mut view.cartography, lang, theme);
                    });
            });

        egui::CentralPanel::default()
            .frame(Frame::new().fill(DESK))
            .show(ctx, |ui| {
                ctx.data_mut(|d| d.insert_temp(Id::new("cartography_center_rect"), ui.max_rect()));
                changed |= canvas(ui, &mut view.cartography, theme, lang);
            });
    } else {
        egui::CentralPanel::default()
            .frame(Frame::new().fill(DESK))
            .show(ctx, |ui| {
                ctx.data_mut(|d| d.insert_temp(Id::new("cartography_center_rect"), ui.max_rect()));
                empty_hint(ui, &mut view.cartography, lang, theme);
            });
    }

    changed |= new_map_dialog(ctx, &mut view.cartography, lang, theme);

    if changed {
        ctx.request_repaint();
    }
    changed
}

fn template_name(t: MapTemplate, lang: Language) -> &'static str {
    match t {
        MapTemplate::Empty => t_(lang, "Vacío", "Empty", "Vazio"),
        MapTemplate::Island => t_(lang, "Isla", "Island", "Ilha"),
        MapTemplate::Continent => t_(lang, "Continente", "Continent", "Continente"),
        MapTemplate::Archipelago => t_(lang, "Archipiélago", "Archipelago", "Arquipélago"),
    }
}

fn t_(lang: Language, es: &'static str, en: &'static str, pt: &'static str) -> &'static str {
    t(lang, es, en, pt)
}

/// Miniaturas cacheadas por id de mapa. Solo se rehacen cuando cambia la
/// revisión de su mapa (el activo, además, espera a que se suelte el pincel).
#[derive(Clone, Default)]
struct ThumbCache(HashMap<u64, (u64, egui::TextureHandle)>);

fn thumbnails(ctx: &Context, st: &CartographyState) -> HashMap<usize, egui::TextureHandle> {
    let id = Id::new("cartography_thumbs");
    let mut cache = ctx.data(|d| d.get_temp::<ThumbCache>(id)).unwrap_or_default();
    let painting = ctx.input(|i| i.pointer.primary_down());
    let mut out = HashMap::new();
    let mut touched = false;
    for (i, e) in st.maps.iter().enumerate() {
        let rev = st.thumb_rev(i);
        if let Some((r, tex)) = cache.0.get(&e.id) {
            if *r == rev || (painting && st.active == Some(i)) {
                out.insert(i, tex.clone());
                continue;
            }
        }
        let map = if st.active == Some(i) { &st.map } else { &e.map };
        let img = crate::cartography_render::thumbnail(map, 240);
        let tex = match cache.0.get_mut(&e.id) {
            Some((r, t)) => {
                t.set(img, TextureOptions::LINEAR);
                *r = rev;
                t.clone()
            }
            None => {
                let t = ctx.load_texture(format!("cartography_thumb_{}", e.id), img, TextureOptions::LINEAR);
                cache.0.insert(e.id, (rev, t.clone()));
                t
            }
        };
        touched = true;
        out.insert(i, tex);
    }
    if cache.0.len() > st.maps.len() {
        cache.0.retain(|k, _| st.maps.iter().any(|m| m.id == *k));
        touched = true;
    }
    if touched {
        ctx.data_mut(|d| d.insert_temp(id, cache));
    }
    out
}

fn view_bar(ui: &mut Ui, st: &mut CartographyState, lang: Language, theme: Palette) {
    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
        art::paint_icon(ui.painter(), Icon::Map, icon_rect.center(), 17.0, color(theme.accent));
        ui.label(
            RichText::new(t(lang, "Cartografía", "Cartography", "Cartografia"))
                .size(13.0)
                .strong()
                .color(color(theme.text)),
        );
        ui.add_space(12.0);
        let mut multi = st.multi_view;
        chip_row(
            ui,
            &[
                (false, t(lang, "Normal", "Normal", "Normal")),
                (true, t(lang, "Vista múltiple", "Multiple view", "Vista múltipla")),
            ],
            &mut multi,
            theme,
        );
        st.multi_view = multi;
        if let Some(e) = st.active.and_then(|i| st.maps.get(i)) {
            ui.add_space(12.0);
            ui.label(RichText::new(&e.title).size(12.0).italics().color(color(theme.muted)));
        }
    });
}

enum BenchAction {
    Select(usize),
    Rename(usize),
    Duplicate(usize),
    AskDelete(usize),
}

fn workbench(
    ui: &mut Ui,
    st: &mut CartographyState,
    lang: Language,
    theme: Palette,
    thumbs: &HashMap<usize, egui::TextureHandle>,
) -> bool {
    let mut changed = false;
    let text = color(theme.text);
    let muted = color(theme.muted);
    let accent = color(theme.accent);
    let card = color(theme.card);
    let border = color(theme.border);
    ui.label(RichText::new(t(lang, "MESA DE TRABAJO", "WORKBENCH", "MESA DE TRABALHO")).size(10.0).strong().color(muted));
    ui.add_space(4.0);
    let new_label = format!("{}{}", art::PAD, t(lang, "Nuevo mapa", "New map", "Novo mapa"));
    let new_resp = ui.add_sized(
        [ui.available_width(), 28.0],
        egui::Button::new(RichText::new(new_label.clone()).size(12.0).color(text))
            .fill(accent)
            .stroke(Stroke::new(1.0_f32, accent)),
    );
    art::icon_on_button(ui, &new_resp, Icon::Plus, &new_label, 12.0, text);
    if new_resp.clicked() {
        open_new_dialog(st, lang);
    }
    ui.add_space(8.0);
    if st.maps.is_empty() {
        ui.label(
            RichText::new(t(
                lang,
                "Todavía no hay mapas en este proyecto.",
                "No maps in this project yet.",
                "Ainda não há mapas neste projeto.",
            ))
            .size(10.5)
            .color(muted),
        );
        return false;
    }
    let mut action = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        for i in 0..st.maps.len() {
            let selected = st.active == Some(i) && !st.multi_view;
            let renaming = st.renaming.as_ref().is_some_and(|r| r.0 == i);
            let inner = Frame::new()
                .fill(card)
                .stroke(Stroke::new(if selected { 1.6_f32 } else { 1.0_f32 }, if selected { accent } else { border }))
                .corner_radius(4.0)
                .inner_margin(6.0)
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    let w = ui.available_width();
                    let e = &st.maps[i];
                    let (mw, mh) = e.map.format.cells();
                    let sc = if st.active == Some(i) { &st.map.scroll } else { &e.map.scroll };
                    let asp = mw as f32 / mh as f32;
                    let th = (w / asp).min(110.0);
                    let band = art::scroll_band(th * asp, sc);
                    let (rect, _) = ui.allocate_exact_size(vec2(w, th + band), Sense::hover());
                    let img = art::fit_sheet(rect, asp, sc);
                    if let Some(tex) = thumbs.get(&i) {
                        ui.painter().image(tex.id(), img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    art::paint_title_scroll(&ui.painter().with_clip_rect(rect), img, sc, &e.title, INK);
                    ui.painter().rect_stroke(img, 0.0, Stroke::new(0.8_f32, INK.gamma_multiply(0.7)), egui::StrokeKind::Inside);
                    ui.add_space(3.0);
                    if renaming {
                        let mut done = false;
                        let mut cancel = false;
                        if let Some((_, buf)) = st.renaming.as_mut() {
                            let r = ui.add(egui::TextEdit::singleline(buf).desired_width(f32::INFINITY));
                            if !r.has_focus() && !r.lost_focus() {
                                r.request_focus();
                            }
                            if r.lost_focus() {
                                if ui.input(|i| i.key_pressed(Key::Escape)) {
                                    cancel = true;
                                } else {
                                    done = true;
                                }
                            }
                        }
                        if done {
                            if let Some((idx, buf)) = st.renaming.take() {
                                st.rename_map(idx, &buf);
                                changed = true;
                            }
                        } else if cancel {
                            st.renaming = None;
                        }
                    } else {
                        ui.label(RichText::new(&st.maps[i].title).size(12.0).strong().color(text));
                    }
                    ui.label(RichText::new(sheet_name(st.maps[i].map.format, lang)).size(9.5).color(muted));
                });
            if !renaming {
                let resp = ui.interact(inner.response.rect, Id::new(("cartography_bench_card", st.maps[i].id)), Sense::click());
                if resp.double_clicked() {
                    action = Some(BenchAction::Rename(i));
                } else if resp.clicked() {
                    action = Some(BenchAction::Select(i));
                }
                resp.context_menu(|ui| {
                    if ui.button(t(lang, "Renombrar", "Rename", "Renomear")).clicked() {
                        action = Some(BenchAction::Rename(i));
                        ui.close_menu();
                    }
                    if ui.button(t(lang, "Duplicar", "Duplicate", "Duplicar")).clicked() {
                        action = Some(BenchAction::Duplicate(i));
                        ui.close_menu();
                    }
                    if ui.button(t(lang, "Borrar…", "Delete…", "Apagar…")).clicked() {
                        action = Some(BenchAction::AskDelete(i));
                        ui.close_menu();
                    }
                });
            }
            if st.confirm_delete == Some(i) {
                ui.label(
                    RichText::new(format!(
                        "{} «{}»?",
                        t(lang, "¿Borrar", "Delete", "Apagar"),
                        st.maps[i].title
                    ))
                    .size(10.5)
                    .color(text),
                );
                let mut deleted = false;
                ui.horizontal(|ui| {
                    if ui
                        .add(egui::Button::new(RichText::new(t(lang, "Borrar", "Delete", "Apagar")).size(10.5).color(Color32::WHITE)).fill(Color32::from_rgb(158, 78, 58)))
                        .clicked()
                    {
                        st.delete_map(i);
                        changed = true;
                        deleted = true;
                    }
                    if ui.button(RichText::new(t(lang, "Cancelar", "Cancel", "Cancelar")).size(10.5)).clicked() {
                        st.confirm_delete = None;
                    }
                });
                // La lista se acortó: un `continue`/bucle con el rango viejo
                // terminaría indexando `st.maps[i]` fuera de rango. Se corta
                // aquí y se vuelve a dibujar en el próximo frame.
                if deleted {
                    break;
                }
            } else if selected {
                ui.horizontal(|ui| {
                    let small = |ui: &mut Ui, s: &str| ui.add(egui::Button::new(RichText::new(s).size(10.0).color(text)).fill(card).stroke(Stroke::new(1.0_f32, border))).clicked();
                    if small(ui, t(lang, "Renombrar", "Rename", "Renomear")) {
                        action = Some(BenchAction::Rename(i));
                    }
                    if small(ui, t(lang, "Duplicar", "Duplicate", "Duplicar")) {
                        action = Some(BenchAction::Duplicate(i));
                    }
                    if small(ui, t(lang, "Borrar", "Delete", "Apagar")) {
                        action = Some(BenchAction::AskDelete(i));
                    }
                });
            }
            ui.add_space(6.0);
        }
    });
    match action {
        Some(BenchAction::Select(i)) => {
            st.select(i);
            st.multi_view = false;
        }
        Some(BenchAction::Rename(i)) => {
            st.renaming = st.maps.get(i).map(|e| (i, e.title.clone()));
        }
        Some(BenchAction::Duplicate(i)) => {
            st.duplicate_map(i);
            changed = true;
        }
        Some(BenchAction::AskDelete(i)) => st.confirm_delete = Some(i),
        None => {}
    }
    changed
}

/// Vista previa de la tierra de la plantilla elegida en "Nuevo mapa".
#[derive(Clone)]
struct TemplatePreview {
    key: (MapTemplate, SheetFormat, u32),
    tex: egui::TextureHandle,
}

fn template_preview(ctx: &Context, t: MapTemplate, f: SheetFormat, seed: u32) -> egui::TextureHandle {
    let id = Id::new("cartography_template_preview");
    let key = (t, f, seed);
    let prev = ctx.data(|d| d.get_temp::<TemplatePreview>(id));
    if let Some(p) = &prev {
        if p.key == key {
            return p.tex.clone();
        }
    }
    let (w, h) = f.cells();
    let cells = crate::cartography_land::template_cells(t, w, h, seed);
    let (pw, ph) = (w / 2, h / 2);
    let sea = Color32::from_rgb(152, 114, 73);
    let land = Color32::from_rgb(222, 198, 156);
    let ink = Color32::from_rgb(70, 48, 30);
    let is_land = |x: usize, y: usize| cells[(y * 2).min(h - 1) * w + (x * 2).min(w - 1)] >= crate::cartography::LAND_LEVEL;
    let mut pixels = Vec::with_capacity(pw * ph);
    for y in 0..ph {
        for x in 0..pw {
            let l = is_land(x, y);
            let edge = l != is_land((x + 1).min(pw - 1), y) || l != is_land(x, (y + 1).min(ph - 1));
            pixels.push(if edge {
                ink
            } else if l {
                land
            } else {
                sea
            });
        }
    }
    let img = egui::ColorImage { size: [pw, ph], pixels };
    let tex = match prev {
        Some(p) => {
            let mut tex = p.tex;
            tex.set(img, TextureOptions::LINEAR);
            tex
        }
        None => ctx.load_texture("cartography_template_preview", img, TextureOptions::LINEAR),
    };
    ctx.data_mut(|d| d.insert_temp(id, TemplatePreview { key, tex: tex.clone() }));
    tex
}

fn open_new_dialog(st: &mut CartographyState, lang: Language) {
    let n = st.maps.len() + 1;
    let base = t(lang, "Mapa", "Map", "Mapa");
    st.new_dialog = Some((format!("{base} {n}"), MapTemplate::Island, SheetFormat::Landscape));
    st.new_seed = st.next_seed();
}

fn new_map_dialog(ctx: &Context, st: &mut CartographyState, lang: Language, theme: Palette) -> bool {
    let Some((mut title, mut template, mut format)) = st.new_dialog.clone() else {
        return false;
    };
    let mut create = false;
    let mut cancel = false;
    let mut seed = st.new_seed;
    // La web repinta solo bajo demanda; con repintado continuo el modal se
    // recoloca centrado en cuanto conoce su tamaño real.
    ctx.request_repaint();
    let screen = ctx.screen_rect();
    // El diálogo se centra en el lienzo (sin el panel de herramientas), para
    // que el texto de fondo quede tapado y no asome por un costado.
    let canvas = ctx
        .data(|d| d.get_temp::<Rect>(Id::new("cartography_center_rect")))
        .unwrap_or(screen)
        .intersect(screen);
    let offset = canvas.center() - screen.center();
    // En la web el alto de la ventana puede ser pequeño: limitamos el ancho y
    // dejamos que el contenido se desplace para que el diálogo quede centrado.
    let max_w = (canvas.width() - 48.0).clamp(240.0, 340.0);
    let max_h = (canvas.height() - 88.0).max(180.0);
    let id = Id::new("new_map_dialog");
    let area = egui::Modal::default_area(id).anchor(Align2::CENTER_CENTER, offset);
    let modal = egui::Modal::new(id)
        .area(area)
        .backdrop_color(Color32::from_black_alpha(150))
        .frame(Frame::window(&ctx.style()))
        .show(ctx, |ui| {
            ui.set_max_width(max_w);
            egui::ScrollArea::vertical()
                .max_height(max_h)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.label(
                        RichText::new(t(lang, "Nuevo mapa", "New map", "Novo mapa"))
                            .size(14.0)
                            .strong()
                            .color(color(theme.text)),
                    );
                    ui.add_space(6.0);
                    ui.label(RichText::new(t(lang, "Título", "Title", "Título")).size(10.5).color(color(theme.muted)));
                    let r = ui.add(egui::TextEdit::singleline(&mut title).desired_width(f32::INFINITY));
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                        create = true;
                    }
                    ui.add_space(6.0);
                    ui.label(RichText::new(t(lang, "Plantilla", "Template", "Modelo")).size(10.5).color(color(theme.muted)));
                    let items: Vec<(MapTemplate, &str)> = MapTemplate::ALL.iter().map(|&m| (m, template_name(m, lang))).collect();
                    chip_row(ui, &items, &mut template, theme);
                    if template != MapTemplate::Empty {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if ui
                                .button(RichText::new(t(lang, "Nueva semilla", "New seed", "Nova semente")).size(11.0))
                                .clicked()
                            {
                                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                            }
                            ui.label(RichText::new(format!("#{:05}", seed % 100_000)).size(10.0).color(color(theme.muted)));
                        });
                    }
                    ui.add_space(4.0);
                    let tex = template_preview(ui.ctx(), template, format, seed);
                    let (mw, mh) = format.cells();
                    let ratio = mh as f32 / mw as f32;
                    // La vista previa se adapta al alto disponible de la pantalla.
                    let prev_h = (screen.height() * 0.30).clamp(90.0, 200.0);
                    let prev_w = (prev_h / ratio).min(max_w - 32.0).max(90.0);
                    ui.add(egui::Image::new((tex.id(), vec2(prev_w, prev_w * ratio))));
                    ui.add_space(6.0);
                    ui.label(RichText::new(t(lang, "Hoja", "Sheet", "Folha")).size(10.5).color(color(theme.muted)));
                    let items: Vec<(SheetFormat, &str)> = SheetFormat::ALL.iter().map(|&f| (f, sheet_name(f, lang))).collect();
                    chip_row(ui, &items, &mut format, theme);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::Button::new(RichText::new(t(lang, "Crear", "Create", "Criar")).color(color(theme.text))).fill(color(theme.accent)))
                            .clicked()
                        {
                            create = true;
                        }
                        if ui.button(t(lang, "Cancelar", "Cancel", "Cancelar")).clicked() {
                            cancel = true;
                        }
                    });
                });
        });
    if modal.should_close() {
        cancel = true;
    }
    st.new_seed = seed;
    if create {
        st.new_dialog = None;
        st.create_map_seeded(&title, template, format, seed);
        st.multi_view = false;
        return true;
    }
    st.new_dialog = if cancel { None } else { Some((title, template, format)) };
    false
}

fn empty_hint(ui: &mut Ui, st: &mut CartographyState, lang: Language, theme: Palette) {
    let desk = ui.max_rect();
    ui.painter().rect_filled(desk, 0.0, DESK);
    let c = desk.center();
    ui.painter().text(
        c - vec2(0.0, 24.0),
        egui::Align2::CENTER_CENTER,
        t(
            lang,
            "Elige un mapa en la mesa de trabajo o crea uno nuevo.",
            "Pick a map on the workbench or create a new one.",
            "Escolha um mapa na mesa de trabalho ou crie um novo.",
        ),
        FontId::new(17.0, FontFamily::Name("CartografiaSerif".into())),
        PAPER_EDGE,
    );
    let r = Rect::from_center_size(c + vec2(0.0, 16.0), vec2(160.0, 30.0));
    let new_label = format!("{}{}", art::PAD, t(lang, "Nuevo mapa", "New map", "Novo mapa"));
    let new_resp = ui.put(
        r,
        egui::Button::new(RichText::new(new_label.clone()).color(color(theme.text))).fill(color(theme.accent)),
    );
    art::icon_on_button(ui, &new_resp, Icon::Plus, &new_label, 14.0, color(theme.text));
    if new_resp.clicked() {
        open_new_dialog(st, lang);
    }
}

/// Vista múltiple: cada mapa en una lámina de papel enmarcada.
fn multi_view(ui: &mut Ui, st: &mut CartographyState, lang: Language, thumbs: &HashMap<usize, egui::TextureHandle>) {
    let desk = ui.max_rect();
    ui.painter().rect_filled(desk, 0.0, DESK);
    if st.maps.is_empty() {
        ui.painter().text(
            desk.center(),
            egui::Align2::CENTER_CENTER,
            t(lang, "Todavía no hay mapas. Crea uno con «Nuevo mapa».", "No maps yet. Create one with “New map”.", "Ainda não há mapas. Crie um com «Novo mapa»."),
            FontId::new(17.0, FontFamily::Name("CartografiaSerif".into())),
            PAPER_EDGE,
        );
        return;
    }
    let mut pick = None;
    egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
        let gap = 26.0;
        let margin = 24.0;
        let avail = (ui.available_width() - margin * 2.0).max(200.0);
        let cols = ((avail + gap) / (260.0 + gap)).floor().max(1.0) as usize;
        let card_w = ((avail - gap * (cols as f32 - 1.0)) / cols as f32).min(420.0);
        let thumb_h = card_w * 0.72;
        let card_h = thumb_h + 78.0;
        ui.add_space(margin);
        for row in (0..st.maps.len()).collect::<Vec<_>>().chunks(cols) {
            ui.horizontal(|ui| {
                ui.add_space(margin);
                for &i in row {
                    let (rect, resp) = ui.allocate_exact_size(vec2(card_w, card_h), Sense::click());
                    if ui.is_rect_visible(rect) {
                        let scroll = if st.active == Some(i) { &st.map.scroll } else { &st.maps[i].map.scroll };
                        paint_plate(ui.painter(), rect, thumb_h, &st.maps[i], scroll, thumbs.get(&i), resp.hovered(), lang);
                    }
                    if resp.clicked() {
                        pick = Some(i);
                    }
                    ui.add_space(gap);
                }
            });
            ui.add_space(gap);
        }
    });
    if let Some(i) = pick {
        st.select(i);
        st.multi_view = false;
    }
}

fn paint_plate(
    p: &egui::Painter,
    rect: Rect,
    thumb_h: f32,
    e: &crate::cartography::MapEntry,
    scroll: &crate::cartography::TitleScroll,
    tex: Option<&egui::TextureHandle>,
    hover: bool,
    lang: Language,
) {
    let lift = if hover { 2.0 } else { 0.0 };
    let r = rect.translate(vec2(0.0, -lift));
    p.rect_filled(r.translate(vec2(6.0, 8.0 + lift)), 3.0, Color32::from_black_alpha(70));
    p.rect_filled(r.translate(vec2(2.0, 3.0)), 3.0, Color32::from_black_alpha(55));
    let paper = Color32::from_rgb(234, 218, 183);
    p.rect_filled(r, 2.5, paper);
    // Mancha suave del papel hacia los bordes.
    p.rect_stroke(r.shrink(1.0), 2.0, Stroke::new(3.0_f32, Color32::from_rgba_unmultiplied(150, 112, 70, 40)), egui::StrokeKind::Inside);
    // Doble filete de tinta con adornos en las esquinas.
    let ink = if hover { Color32::from_rgb(110, 62, 30) } else { INK };
    let o = r.shrink(7.0);
    let inn = r.shrink(10.5);
    p.rect_stroke(o, 0.0, Stroke::new(1.2_f32, ink), egui::StrokeKind::Middle);
    p.rect_stroke(inn, 0.0, Stroke::new(0.6_f32, ink.gamma_multiply(0.8)), egui::StrokeKind::Middle);
    for c in [o.left_top(), o.right_top(), o.left_bottom(), o.right_bottom()] {
        let d = 4.5;
        p.add(Shape::convex_polygon(
            vec![c + vec2(0.0, -d), c + vec2(d, 0.0), c + vec2(0.0, d), c + vec2(-d, 0.0)],
            paper,
            Stroke::new(1.0_f32, ink),
        ));
        p.circle_filled(c, 1.3, ink);
    }
    // Lámina: la miniatura con su propio filete.
    let area = Rect::from_min_size(inn.min + vec2(8.0, 8.0), vec2(inn.width() - 16.0, thumb_h - 10.0));
    let (mw, mh) = e.map.format.cells();
    let asp = mw as f32 / mh as f32;
    let img = art::fit_sheet(area, asp, scroll);
    p.rect_filled(img.translate(vec2(1.5, 2.0)), 0.0, Color32::from_black_alpha(40));
    if let Some(tex) = tex {
        p.image(tex.id(), img, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
    art::paint_title_scroll(&p.with_clip_rect(r), img, scroll, &e.title, INK);
    p.rect_stroke(img, 0.0, Stroke::new(0.9_f32, ink), egui::StrokeKind::Outside);
    // Título en serif decorativa, con filetes y rombo a los lados.
    let ty = area.bottom() + 24.0;
    let galley = p.layout_no_wrap(
        e.title.clone(),
        FontId::new(19.0, FontFamily::Name("Cartografia".into())),
        ink,
    );
    let gw = galley.size().x.min(inn.width() - 40.0);
    p.galley(pos2(r.center().x - galley.size().x * 0.5, ty - galley.size().y * 0.5), galley, ink);
    let half = gw * 0.5 + 10.0;
    let line_w = ((inn.width() * 0.5) - half - 14.0).max(0.0);
    if line_w > 6.0 {
        for s in [-1.0f32, 1.0] {
            let a = pos2(r.center().x + s * half, ty);
            let b = pos2(r.center().x + s * (half + line_w), ty);
            p.line_segment([a, b], Stroke::new(0.8_f32, ink.gamma_multiply(0.8)));
            let d = 2.6;
            p.add(Shape::convex_polygon(
                vec![b + vec2(0.0, -d), b + vec2(d, 0.0), b + vec2(0.0, d), b + vec2(-d, 0.0)],
                ink,
                Stroke::NONE,
            ));
        }
    }
    p.text(
        pos2(r.center().x, ty + 19.0),
        egui::Align2::CENTER_CENTER,
        sheet_name(e.map.format, lang),
        FontId::new(11.5, FontFamily::Name("CartografiaItalica".into())),
        ink.gamma_multiply(0.75),
    );
}

fn tools_panel(
    ui: &mut Ui,
    st: &mut CartographyState,
    lang: Language,
    theme: Palette,
) -> bool {
    let mut changed = false;
    let accent = color(theme.accent);
    let card = color(theme.card);
    let border = color(theme.border);
    let text = color(theme.text);
    let muted = color(theme.muted);

    ui.horizontal(|ui| {
        let (icon_rect, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
        art::paint_icon(ui.painter(), Icon::Map, icon_rect.center(), 20.0, accent);
        ui.label(
            RichText::new(t(lang, "Cartografía", "Cartography", "Cartografia"))
                .size(16.0)
                .strong()
                .color(text),
        );
    });
    ui.label(
        RichText::new(t(
            lang,
            "Pincel de terreno, sellos y textos de pergamino.",
            "Terrain brush, stamps and parchment labels.",
            "Pincel de terreno, selos e textos de pergaminho.",
        ))
        .size(10.5)
        .color(muted),
    );
    ui.add_space(8.0);

    let tool_button = |ui: &mut Ui, selected: bool, icon: Icon, label: &str| -> bool {
        let padded = format!("{}{}", art::PAD, label);
        let resp = ui.add_sized(
            [ui.available_width(), 28.0],
            egui::Button::new(RichText::new(padded.clone()).size(12.0).color(text))
                .fill(if selected { accent } else { card })
                .stroke(Stroke::new(1.0_f32, if selected { accent } else { border })),
        );
        art::icon_on_button(ui, &resp, icon, &padded, 12.0, text);
        resp.clicked()
    };

    if tool_button(ui, st.tool == CartoTool::Brush, Icon::Brush, t(lang, "Pincel", "Brush", "Pincel")) {
        st.tool = CartoTool::Brush;
    }
    if tool_button(ui, st.tool == CartoTool::Stamp, Icon::Mountain, t(lang, "Sellos", "Stamps", "Selos")) {
        st.tool = CartoTool::Stamp;
    }
    if tool_button(ui, st.tool == CartoTool::Text, Icon::Text, t(lang, "Texto", "Text", "Texto")) {
        st.tool = CartoTool::Text;
    }
    if tool_button(ui, st.tool == CartoTool::Select, Icon::Move, t(lang, "Mover / editar", "Move / edit", "Mover / editar")) {
        st.tool = CartoTool::Select;
    }

    ui.add_space(10.0);
    ui.separator();

    match st.tool {
        CartoTool::Brush => {
            ui.add_space(6.0);
            ui.label(RichText::new(t(lang, "TIERRA", "LAND", "TERRA")).size(10.0).strong().color(muted));
            ui.horizontal(|ui| {
                let gap = ui.spacing().item_spacing.x;
                let half = ((ui.available_width() - gap) * 0.5).max(60.0);
                let add = egui::Button::new(
                    RichText::new(t(lang, "Añadir", "Add", "Adicionar"))
                        .size(11.5)
                        .color(text),
                )
                .fill(if st.brush_add { accent } else { card })
                .stroke(Stroke::new(1.0_f32, border));
                let sub = egui::Button::new(
                    RichText::new(t(lang, "Restar", "Subtract", "Subtrair"))
                        .size(11.5)
                        .color(text),
                )
                .fill(if !st.brush_add { accent } else { card })
                .stroke(Stroke::new(1.0_f32, border));
                if ui.add_sized([half, 26.0], add).clicked() {
                    st.brush_add = true;
                }
                if ui.add_sized([half, 26.0], sub).clicked() {
                    st.brush_add = false;
                }
            });
            ui.add_space(4.0);
            ui.add(
                egui::Slider::new(&mut st.brush_radius, 0.010..=0.150)
                    .text(t(lang, "Tamaño", "Size", "Tamanho")),
            );
            ui.add(
                egui::Slider::new(&mut st.brush_strength, 0.10..=1.0)
                    .text(t(lang, "Fuerza", "Strength", "Força")),
            );
            ui.label(
                RichText::new(t(
                    lang,
                    "Arrastra para esculpir la costa. Cada trazo genera terreno nuevo.",
                    "Drag to sculpt the coast. Each stroke grows new terrain.",
                    "Arraste para esculpir a costa. Cada traço gera terreno novo.",
                ))
                .size(10.0)
                .color(muted),
            );
        }
        CartoTool::Stamp => {
            ui.add_space(6.0);
            ui.label(RichText::new(t(lang, "SELLOS", "STAMPS", "SELOS")).size(10.0).strong().color(muted));
            // Modo: clic, pincel de dispersión o borrador de sellos.
            ui.horizontal(|ui| {
                let gap = ui.spacing().item_spacing.x;
                let third = ((ui.available_width() - gap * 2.0) / 3.0).max(50.0);
                for (mode, label) in [
                    (StampMode::Click, t(lang, "Clic", "Click", "Clique")),
                    (StampMode::Scatter, t(lang, "Dispersión", "Scatter", "Dispersão")),
                    (StampMode::Erase, t(lang, "Borrador", "Eraser", "Borracha")),
                ] {
                    let b = egui::Button::new(RichText::new(label).size(10.5).color(text))
                        .fill(if st.stamp_mode == mode { accent } else { card })
                        .stroke(Stroke::new(1.0_f32, border));
                    if ui.add_sized([third, 25.0], b).clicked() {
                        st.stamp_mode = mode;
                    }
                }
            });
            ui.add_space(4.0);
            match st.stamp_mode {
                StampMode::Click => {
                    let gap = 6.0;
                    let width = ((ui.available_width() - gap) * 0.5).max(70.0);
                    egui::Grid::new("cartography_stamps")
                        .num_columns(2)
                        .spacing([gap, 5.0])
                        .show(ui, |ui| {
                            for (i, kind) in ElementKind::STAMPS.iter().copied().enumerate() {
                                let selected = st.stamp == kind;
                                let resp = ui.add_sized(
                                    [width, 27.0],
                                    egui::Button::new(
                                        RichText::new(element_name(kind, lang)).size(10.5).color(text),
                                    )
                                    .fill(if selected { accent } else { card })
                                    .stroke(Stroke::new(1.0_f32, border)),
                                );
                                if resp.clicked() {
                                    st.stamp = kind;
                                    st.tool = CartoTool::Stamp;
                                }
                                if i % 2 == 1 {
                                    ui.end_row();
                                }
                            }
                        });
                    ui.add_space(3.0);
                    ui.add(
                        egui::Slider::new(&mut st.stamp_scale, 0.4..=3.0)
                            .text(t(lang, "Tamaño", "Size", "Tamanho")),
                    );
                    ui.label(
                        RichText::new(t(
                            lang,
                            "Haz clic en el mapa para colocar el sello.",
                            "Click the map to place the stamp.",
                            "Clique no mapa para colocar o selo.",
                        ))
                        .size(10.0)
                        .color(muted),
                    );
                    if let Some(t0) = st.ship_blocked_at {
                        if ui.input(|i| i.time) - t0 < 2.5 {
                            ui.label(
                                RichText::new(t(
                                    lang,
                                    "Los barcos solo se colocan en el mar.",
                                    "Ships can only be placed at sea.",
                                    "Os barcos só podem ser colocados no mar.",
                                ))
                                .size(10.0)
                                .color(Color32::from_rgb(176, 72, 56)),
                            );
                        }
                    }
                }
                StampMode::Scatter => {
                    ui.label(
                        RichText::new(t(lang, "PINCEL DE DISPERSIÓN", "SCATTER BRUSH", "PINCEL DE DISPERSÃO"))
                            .size(10.0)
                            .strong()
                            .color(muted),
                    );
                    ui.horizontal(|ui| {
                        let gap = ui.spacing().item_spacing.x;
                        let third = ((ui.available_width() - gap * 2.0) / 3.0).max(50.0);
                        for (kind, label) in [
                            (InkKind::Mountain, t(lang, "Montañas", "Mountains", "Montanhas")),
                            (InkKind::Hill, t(lang, "Colinas", "Hills", "Colinas")),
                            (InkKind::Tree, t(lang, "Bosque", "Forest", "Floresta")),
                        ] {
                            let b = egui::Button::new(RichText::new(label).size(10.5).color(text))
                                .fill(if st.scatter_kind == kind { accent } else { card })
                                .stroke(Stroke::new(1.0_f32, border));
                            if ui.add_sized([third, 25.0], b).clicked() {
                                st.scatter_kind = kind;
                            }
                        }
                    });
                    ui.add(
                        egui::Slider::new(&mut st.scatter_density, 0.1..=1.0)
                            .text(t(lang, "Densidad", "Density", "Densidade")),
                    );
                    ui.add(
                        egui::Slider::new(&mut st.scatter_size, 0.4..=2.5)
                            .text(t(lang, "Tamaño", "Size", "Tamanho")),
                    );
                    ui.add(
                        egui::Slider::new(&mut st.scatter_radius, 0.015..=0.15)
                            .text(t(lang, "Radio", "Radius", "Raio")),
                    );
                    ui.label(
                        RichText::new(t(
                            lang,
                            "Arrastra sobre tierra firme: los sellos se reparten sin encimarse.",
                            "Drag over land: stamps spread out without piling up.",
                            "Arraste sobre a terra: os selos se espalham sem se amontoar.",
                        ))
                        .size(10.0)
                        .color(muted),
                    );
                }
                StampMode::Erase => {
                    ui.add(
                        egui::Slider::new(&mut st.scatter_radius, 0.015..=0.15)
                            .text(t(lang, "Radio", "Radius", "Raio")),
                    );
                    ui.label(
                        RichText::new(t(
                            lang,
                            "Arrastra para borrar montañas, colinas y árboles.",
                            "Drag to erase mountains, hills and trees.",
                            "Arraste para apagar montanhas, colinas e árvores.",
                        ))
                        .size(10.0)
                        .color(muted),
                    );
                }
            }
        }
        CartoTool::Text => {
            ui.add_space(6.0);
            ui.label(RichText::new(t(lang, "RÓTULO", "LABEL", "RÓTULO")).size(10.0).strong().color(muted));
            ui.add(
                egui::TextEdit::singleline(&mut st.label_text)
                    .hint_text(t(lang, "Reino de Eldoria…", "Kingdom of Eldoria…", "Reino de Eldoria…")),
            );
            ui.label(RichText::new(t(lang, "Estilo", "Style", "Estilo")).size(10.0).color(muted));
            let styles: Vec<_> = LabelStyle::ALL.iter().map(|&s| (s, label_style_name(s, lang))).collect();
            chip_row(ui, &styles, &mut st.label_style, theme);
            ui.label(RichText::new(t(lang, "Marco", "Frame", "Moldura")).size(10.0).color(muted));
            let frames: Vec<_> = LabelFrame::ALL.iter().map(|&f| (f, label_frame_name(f, lang))).collect();
            chip_row(ui, &frames, &mut st.label_frame, theme);
            ui.add(
                egui::Slider::new(&mut st.label_scale, 0.5..=3.0)
                    .text(t(lang, "Tamaño", "Size", "Tamanho")),
            );
            ui.add(
                egui::Slider::new(&mut st.label_angle, -30.0..=30.0)
                    .text(t(lang, "Giro", "Tilt", "Giro")),
            );
            ui.label(
                RichText::new(t(
                    lang,
                    "Escribe el texto y haz clic en el mapa. Con Mover / editar: arrastra para mover y doble clic para editar.",
                    "Type the text and click the map. With Move / edit: drag to move, double-click to edit.",
                    "Escreva o texto e clique no mapa. Com Mover / editar: arraste para mover e clique duas vezes para editar.",
                ))
                .size(10.0)
                .color(muted),
            );
        }
        CartoTool::Select => {
            ui.add_space(6.0);
            ui.label(
                RichText::new(t(
                    lang,
                    "Haz clic en un sello o texto para seleccionarlo y arrástralo.",
                    "Click a stamp or label to select and drag it.",
                    "Clique em um selo ou texto para selecionar e arrastar.",
                ))
                .size(10.5)
                .color(muted),
            );
            if st.map.scroll.enabled {
                ui.add_space(8.0);
                ui.label(RichText::new(t(lang, "ROLLO DEL TÍTULO", "TITLE SCROLL", "ROLO DO TÍTULO")).size(10.0).strong().color(muted));
                let resp = ui.push_id("scroll_size_select", |ui| {
                    ui.add(
                        egui::Slider::new(&mut st.map.scroll.scale, 0.4..=2.2)
                            .text(t(lang, "Tamaño", "Size", "Tamanho")),
                    )
                }).inner;
                changed |= resp.changed();
            }
        }
    }

    ui.add_space(10.0);
    ui.separator();

    if let Some(idx) = st.selected {
        if idx < st.map.elements.len() {
            ui.add_space(6.0);
            ui.label(RichText::new(t(lang, "SELECCIONADO", "SELECTED", "SELECIONADO")).size(10.0).strong().color(muted));
            let mut delete = false;
            if let Some(el) = st.map.elements.get_mut(idx) {
                ui.label(RichText::new(element_name(el.kind, lang)).size(11.5).color(text));
                if el.kind == ElementKind::Label {
                    let resp = ui.add(
                        egui::TextEdit::singleline(&mut el.text)
                            .hint_text(t(lang, "Texto…", "Text…", "Texto…")),
                    );
                    changed |= resp.changed();
                    let styles: Vec<_> = LabelStyle::ALL.iter().map(|&s| (s, label_style_name(s, lang))).collect();
                    changed |= chip_row(ui, &styles, &mut el.style, theme);
                    let frames: Vec<_> = LabelFrame::ALL.iter().map(|&f| (f, label_frame_name(f, lang))).collect();
                    changed |= chip_row(ui, &frames, &mut el.frame, theme);
                    let resp = ui.add(
                        egui::Slider::new(&mut el.angle, -45.0..=45.0)
                            .text(t(lang, "Giro", "Tilt", "Giro")),
                    );
                    changed |= resp.changed();
                }
                let resp = ui.add(
                    egui::Slider::new(&mut el.scale, 0.3..=4.0)
                        .text(t(lang, "Escala", "Scale", "Escala")),
                );
                changed |= resp.changed();
                if ui
                    .add_sized(
                        [ui.available_width(), 26.0],
                        egui::Button::new(
                            RichText::new(t(lang, "Borrar rótulo", "Delete label", "Excluir rótulo"))
                                .size(11.0)
                                .color(text),
                        )
                        .fill(card)
                        .stroke(Stroke::new(1.0_f32, border)),
                    )
                    .clicked()
                {
                    delete = true;
                }
            }
            if delete {
                st.push_undo();
                st.map.elements.remove(idx);
                st.selected = None;
                st.bump();
                changed = true;
            }
            ui.add_space(6.0);
            ui.separator();
        }
    }

    ui.add_space(6.0);
    ui.label(RichText::new(t(lang, "HOJA", "SHEET", "FOLHA")).size(10.0).strong().color(muted));
    {
        let gap = 6.0;
        let width = ((ui.available_width() - gap) * 0.5).max(70.0);
        let current = st.map.format;
        let mut pick = None;
        egui::Grid::new("cartography_sheet")
            .num_columns(2)
            .spacing([gap, 5.0])
            .show(ui, |ui| {
                for (i, f) in SheetFormat::ALL.iter().copied().enumerate() {
                    let (pw, ph) = f.pixels();
                    let selected = current == f;
                    let resp = ui.add_sized(
                        [width, 38.0],
                        egui::Button::new(
                            RichText::new(format!("{}\n{pw}×{ph}", sheet_name(f, lang)))
                                .size(10.0)
                                .color(text),
                        )
                        .fill(if selected { accent } else { card })
                        .stroke(Stroke::new(1.0_f32, border)),
                    );
                    if resp.clicked() && !selected {
                        pick = Some(f);
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
        if let Some(f) = pick {
            st.push_undo();
            st.map.set_format(f);
            st.bump();
            changed = true;
        }
        ui.label(
            RichText::new(t(
                lang,
                "Al cambiar de hoja se agrega o se recorta espacio alrededor; el dibujo mantiene su escala y lo recortado vuelve al agrandar la hoja.",
                "Changing sheet adds or crops space around the drawing; its scale stays the same and cropped parts come back with a larger sheet.",
                "Ao trocar de folha o espaço ao redor é ampliado ou recortado; o desenho mantém a escala e o recortado volta com uma folha maior.",
            ))
            .size(9.5)
            .color(muted),
        );
    }
    ui.add_space(6.0);
    ui.separator();

    ui.add_space(6.0);
    ui.label(
        RichText::new(t(lang, "COSTA Y PERGAMINO", "COAST AND PARCHMENT", "COSTA E PERGAMINHO"))
            .size(10.0)
            .strong()
            .color(muted),
    );
    {
        let mut style = st.map.style;
        ui.add(
            egui::Slider::new(&mut style.roughness, 0.0..=1.0)
                .text(t(lang, "Rugosidad de costa", "Coast roughness", "Rugosidade da costa")),
        );
        ui.add(
            egui::Slider::new(&mut style.islets, 0.0..=1.0)
                .text(t(lang, "Islotes", "Islets", "Ilhotas")),
        );
        let mut rip = style.ripples as i32;
        ui.add(
            egui::Slider::new(&mut rip, 0..=4)
                .text(t(lang, "Ondas del mar", "Sea ripples", "Ondas do mar")),
        );
        style.ripples = rip.clamp(0, 4) as u8;
        ui.add(
            egui::Slider::new(&mut style.vignette, 0.0..=1.0)
                .text(t(lang, "Viñeta", "Vignette", "Vinheta")),
        );
        ui.checkbox(
            &mut style.rhumb,
            RichText::new(t(lang, "Líneas de rumbo", "Rhumb lines", "Linhas de rumo")).size(11.0),
        );
        if style.rhumb {
            ui.checkbox(
                &mut style.rhumb32,
                RichText::new(t(lang, "32 rumbos", "32 rhumbs", "32 rumos")).size(11.0),
            );
        }
        if ui
            .button(RichText::new(t(lang, "Nueva semilla de costa", "New coast seed", "Nova semente")).size(11.0))
            .clicked()
        {
            style.seed = style.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        }
        if style != st.map.style {
            st.map.style = style;
            st.map.style.sanitize();
            st.bump();
            changed = true;
        }
    }
    if st.map.template.is_some_and(|i| i.kind != MapTemplate::Empty) {
        if ui
            .button(RichText::new(t(lang, "Nueva semilla de plantilla", "New template seed", "Nova semente do modelo")).size(11.0))
            .on_hover_text(t(
                lang,
                "Regenera la tierra de la plantilla (reemplaza la tierra actual).",
                "Regenerates the template land (replaces the current land).",
                "Gera de novo a terra do modelo (substitui a atual).",
            ))
            .clicked()
        {
            let seed = st.next_seed();
            st.push_undo();
            if st.map.regenerate_land(seed) {
                st.bump();
                changed = true;
            }
        }
    }

    ui.add_space(6.0);
    ui.label(RichText::new(t(lang, "OPCIONES", "OPTIONS", "OPÇÕES")).size(10.0).strong().color(muted));
    ui.checkbox(
        &mut st.show_frame,
        RichText::new(t(lang, "Marco antiguo", "Old frame", "Moldura antiga")).size(11.0),
    );
    ui.checkbox(
        &mut st.show_compass,
        RichText::new(t(lang, "Rosa de los vientos", "Compass rose", "Rosa dos ventos")).size(11.0),
    );
    ui.checkbox(
        &mut st.show_graticule,
        RichText::new(t(lang, "Cuadrícula náutica", "Nautical grid", "Grade náutica")).size(11.0),
    );
    let mut scroll_on = st.map.scroll.enabled;
    if ui
        .checkbox(
            &mut scroll_on,
            RichText::new(t(lang, "Título en pergamino", "Title scroll", "Título em pergaminho")).size(11.0),
        )
        .changed()
    {
        st.push_undo();
        st.map.scroll.enabled = scroll_on;
        changed = true;
    }
    if st.map.scroll.enabled {
        ui.label(
            RichText::new(t(lang, "Subtítulo (opcional)", "Subtitle (optional)", "Subtítulo (opcional)"))
                .size(10.0)
                .color(muted),
        );
        let resp = ui.add(egui::TextEdit::singleline(&mut st.map.scroll.subtitle).desired_width(f32::INFINITY));
        changed |= resp.changed();
        let resp = ui.push_id("scroll_size_options", |ui| {
            ui.horizontal(|ui| {
                let r = ui.add(
                    egui::Slider::new(&mut st.map.scroll.scale, 0.4..=2.2)
                        .text(t(lang, "Tamaño del rollo", "Scroll size", "Tamanho do rolo")),
                );
                let d = ui.add(
                    egui::DragValue::new(&mut st.map.scroll.scale)
                        .speed(0.01)
                        .range(0.4..=2.2),
                );
                r.changed() || d.changed()
            }).inner
        }).inner;
        changed |= resp;    }

    ui.add_space(10.0);
    ui.horizontal(|ui| {
        let can_undo = !st.undo.is_empty();
        let undo = egui::Button::new(RichText::new("    ").size(14.0))
            .fill(card)
            .stroke(Stroke::new(1.0_f32, border));
        let r = ui
            .add_enabled(can_undo, undo)
            .on_hover_text(t(lang, "Deshacer", "Undo", "Desfazer"));
        art::paint_icon(ui.painter(), Icon::Undo, r.rect.center(), 14.0, if can_undo { text } else { muted });
        if r.clicked() {
            changed |= st.undo();
        }
        let can_redo = !st.redo.is_empty();
        let redo = egui::Button::new(RichText::new("    ").size(14.0))
            .fill(card)
            .stroke(Stroke::new(1.0_f32, border));
        let r = ui
            .add_enabled(can_redo, redo)
            .on_hover_text(t(lang, "Rehacer", "Redo", "Refazer"));
        art::paint_icon(ui.painter(), Icon::Redo, r.rect.center(), 14.0, if can_redo { text } else { muted });
        if r.clicked() {
            changed |= st.redo();
        }
    });

    ui.add_space(6.0);
    clear_button(ui, st, lang, theme, &mut changed);

    ui.add_space(8.0);
    ui.label(
        RichText::new(t(
            lang,
            "El mapa se guarda dentro del proyecto .novel.",
            "The map is saved inside the .novel project.",
            "O mapa é salvo dentro do projeto .novel.",
        ))
        .size(9.5)
        .color(muted),
    );

    changed
}

fn clear_button(
    ui: &mut Ui,
    st: &mut CartographyState,
    lang: Language,
    theme: Palette,
    changed: &mut bool,
) {
    let id = Id::new("cartography_clear_armed");
    let armed = ui.data(|d| d.get_temp::<bool>(id).unwrap_or(false));
    let label = if armed {
        t(lang, "Confirmar vaciado", "Confirm clear", "Confirmar limpeza")
    } else {
        t(lang, "Vaciar mapa", "Clear map", "Limpar mapa")
    };
    let resp = ui.add_sized(
        [ui.available_width(), 26.0],
        egui::Button::new(RichText::new(label).size(11.0).color(color(theme.text)))
            .fill(if armed {
                Color32::from_rgb(158, 78, 58)
            } else {
                color(theme.card)
            })
            .stroke(Stroke::new(1.0_f32, color(theme.border))),
    );
    if resp.clicked() {
        if armed {
            st.push_undo();
            let style = st.map.style;
            let scroll = st.map.scroll.clone();
            st.map = CartographyMap::new_with(st.map.format);
            st.map.style = style;
            st.map.scroll = scroll;
            st.selected = None;
            st.bump();
            *changed = true;
            ui.data_mut(|d| d.insert_temp(id, false));
        } else {
            ui.data_mut(|d| d.insert_temp(id, true));
        }
    }
}

fn canvas(ui: &mut Ui, st: &mut CartographyState, theme: Palette, lang: Language) -> bool {
    let mut changed = false;
    let painter = ui.painter().clone();
    let desk = ui.max_rect();
    painter.rect_filled(desk, 0.0, DESK);

    // Veta de madera muy tenue en el escritorio.
    for i in 0..12 {
        let y = desk.top() + desk.height() * (i as f32 + 0.5) / 12.0;
        painter.line_segment(
            [pos2(desk.left(), y), pos2(desk.right(), y + 3.0)],
            Stroke::new(1.0_f32, Color32::from_black_alpha(10)),
        );
    }

    let area = desk.shrink(18.0);
    let map_aspect = st.map.width as f32 / st.map.height.max(1) as f32;
    let paper = art::fit_sheet(area, map_aspect, &st.map.scroll);

    painter.rect_filled(
        paper.translate(vec2(8.0, 9.0)),
        2.0,
        Color32::from_black_alpha(95),
    );
    painter.rect_filled(
        paper.translate(vec2(3.0, 4.0)),
        2.0,
        Color32::from_black_alpha(65),
    );
    painter.rect_filled(paper, 1.5, PAPER_EDGE);

    let cached = map_cache(ui.ctx(), st);
    painter.image(
        cached.texture.id(),
        paper,
        Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
        Color32::WHITE,
    );

    if st.show_graticule {
        for i in 1..8 {
            let f = i as f32 / 8.0;
            let faint = Stroke::new(0.8_f32, INK.gamma_multiply(0.16));
            painter.line_segment(
                [
                    pos2(paper.left() + paper.width() * f, paper.top()),
                    pos2(paper.left() + paper.width() * f, paper.bottom()),
                ],
                faint,
            );
            painter.line_segment(
                [
                    pos2(paper.left(), paper.top() + paper.height() * f),
                    pos2(paper.right(), paper.top() + paper.height() * f),
                ],
                faint,
            );
        }
    }

    // Líneas de rumbo desde la rosa de los vientos (la costa ya va en la textura).
    let compass_c = pos2(
        paper.left() + paper.width() * 0.87,
        paper.top() + paper.height() * 0.84,
    );
    if st.map.style.rhumb {
        let n: usize = if st.map.style.rhumb32 { 32 } else { 16 };
        let len = paper.width() + paper.height();
        let clip = painter.with_clip_rect(paper);
        for i in 0..n {
            let a = std::f32::consts::TAU * i as f32 / n as f32;
            let dir = vec2(a.sin(), -a.cos());
            let main = i % (n / 4) == 0;
            let alpha = if main {
                0.26
            } else if i % (n / 8) == 0 {
                0.17
            } else {
                0.10
            };
            let w = if main { 0.9_f32 } else { 0.7_f32 };
            clip.line_segment(
                [compass_c, compass_c + dir * len],
                Stroke::new(w, INK.gamma_multiply(alpha)),
            );
        }
    }

    let scroll_title = st
        .active
        .and_then(|i| st.maps.get(i))
        .map(|e| e.title.clone())
        .unwrap_or_default();
    art::paint_title_scroll(&painter.with_clip_rect(desk), paper, &st.map.scroll, &scroll_title, INK);

    let base = paper.width() * 0.032;
    {
        let lp = painter.with_clip_rect(paper);
        for (i, el) in st.map.elements.iter().enumerate() {
            if el.kind != ElementKind::Label {
                continue;
            }
            let center = paper.min + vec2(el.x * paper.width(), el.y * paper.height());
            let Some(g) = label_geom(ui, el, paper.width(), INK) else {
                continue;
            };
            paint_label(&lp, &g, center, el, INK);
            if st.selected == Some(i) {
                paint_label_outline(&lp, &g, center, el.angle, Stroke::new(1.4_f32, color(theme.accent)));
            }
        }
    }

    if st.show_frame {
        paint_frame(&painter, paper);
    }
    if st.show_compass {
        let s = base * 2.1;
        draw_compass(
            &painter,
            compass_c,
            s,
            Stroke::new((s * 0.085).clamp(0.8, 2.4), INK),
            Stroke::new((s * 0.05).clamp(0.6, 1.5), INK_SOFT),
        );
    }

    // Interacción sobre el pergamino.
    let resp = ui.interact(paper, Id::new("cartography_canvas"), Sense::click_and_drag());
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let pressed = ui.input(|i| i.pointer.primary_pressed());
    let down = ui.input(|i| i.pointer.primary_down());
    let released = ui.input(|i| i.pointer.primary_released());
    let drag_id = Id::new("cartography_drag_index");

    let to_map = |p: Pos2| {
        (
            ((p.x - paper.left()) / paper.width()).clamp(0.0, 1.0),
            ((p.y - paper.top()) / paper.height()).clamp(0.0, 1.0),
        )
    };
    let water_at = |nx: f32, ny: f32| {
        cached
            .live
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .probe()
            .is_open_water(nx, ny, SHIP_OFFSHORE)
    };

    if let Some(p) = pointer.filter(|p| paper.contains(*p)) {
        let (nx, ny) = to_map(p);
        match st.tool {
            CartoTool::Brush => {
                if pressed {
                    st.push_undo();
                }
                if pressed || down {
                    if let Some(r) = st
                        .map
                        .paint(nx, ny, st.brush_radius, st.brush_strength, st.brush_add)
                    {
                        st.bump_cells(r);
                        changed = true;
                    }
                }
            }
            CartoTool::Stamp if st.stamp_mode != StampMode::Click => {
                if pressed {
                    st.push_undo();
                }
                if down {
                    let before = st.map.stamps.len();
                    let (n, rect) = if st.stamp_mode == StampMode::Scatter {
                        let probe = cached.live.lock().unwrap_or_else(|e| e.into_inner()).probe();
                        let fits = |x: f32, y: f32, size: f32| probe.fits(x, y, size);
                        let n = st.map.scatter_stamps(
                            st.scatter_kind,
                            nx,
                            ny,
                            st.scatter_radius,
                            st.scatter_size,
                            st.scatter_density,
                            &mut st.rng,
                            &fits,
                        );
                        (n, st.map.stamps_rect(before))
                    } else {
                        st.map.erase_stamps_rect(nx, ny, st.scatter_radius)
                    };
                    if n > 0 {
                        match rect {
                            Some(r) => st.bump_stamps(r),
                            None => st.bump(),
                        }
                        changed = true;
                    }
                }
            }
            CartoTool::Select => {
                if pressed {
                    if let Some(i) = hit_label(ui, st, paper, p) {
                        st.push_undo();
                        st.selected = Some(i);
                        st.scroll_selected = false;
                        ui.data_mut(|d| d.insert_temp(drag_id, i));
                    } else {
                        st.selected = None;
                        st.scroll_selected = false;
                    }
                }
                if down {
                    if let Some(i) = ui.data(|d| d.get_temp::<usize>(drag_id)) {
                        if let Some(el) = st.map.elements.get_mut(i) {
                            el.x = nx;
                            el.y = ny;
                            changed = true;
                        }
                    }
                }
            }
            _ => {}
        }
    }

    if resp.double_clicked() && st.tool == CartoTool::Select {
        if let Some(p) = pointer.filter(|p| paper.contains(*p)) {
            if let Some(i) = hit_label(ui, st, paper, p) {
                st.push_undo();
                st.selected = Some(i);
                st.editing = Some(i);
                ui.data_mut(|d| d.remove::<usize>(drag_id));
            }
        }
    }

    if resp.clicked() {
        if let Some(p) = pointer.filter(|p| paper.contains(*p)) {
            let (nx, ny) = to_map(p);
            match st.tool {
                CartoTool::Stamp if st.stamp_mode == StampMode::Click && st.stamp.is_ink() => {
                    if st.stamp.ink_kind() == Some(InkKind::Ship) && !water_at(nx, ny) {
                        // Un barco solo tiene sentido en el mar: en tierra no
                        // se coloca y se avisa brevemente en el panel.
                        st.ship_blocked_at = Some(ui.input(|i| i.time));
                        ui.ctx().request_repaint();
                    } else {
                        st.push_undo();
                        let seed = st.next_seed();
                        let before = st.map.stamps.len();
                        st.map.place_ink(st.stamp, nx, ny, st.stamp_scale, seed);
                        match st.map.stamps_rect(before) {
                            Some(r) => st.bump_stamps(r),
                            None => st.bump(),
                        }
                        changed = true;
                    }
                }
                CartoTool::Text => {
                    let text = st.label_text.trim().to_owned();
                    if !text.is_empty() {
                        st.push_undo();
                        st.map.elements.push(MapElement::label(
                            nx,
                            ny,
                            text,
                            st.label_style,
                            st.label_frame,
                            st.label_scale,
                            st.label_angle,
                        ));
                        changed = true;
                    }
                }
                _ => {}
            }
        }
    }

    if released {
        ui.data_mut(|d| d.remove::<usize>(drag_id));
    }

    // Cursor de herramienta.
    if let Some(p) = pointer.filter(|p| paper.contains(*p)) {
        match st.tool {
            CartoTool::Brush => {
                let r = st.brush_radius * paper.width();
                painter.circle_filled(p, 2.2, INK);
                painter.circle_stroke(p, r, Stroke::new(1.4_f32, INK));
                painter.circle_stroke(p, r + 2.0, Stroke::new(0.7_f32, INK.gamma_multiply(0.4)));
            }
            CartoTool::Stamp if st.stamp_mode != StampMode::Click => {
                let r = st.scatter_radius * paper.width();
                let c = if st.stamp_mode == StampMode::Erase {
                    Color32::from_rgb(150, 52, 40)
                } else {
                    INK
                };
                painter.circle_stroke(p, r, Stroke::new(1.2_f32, c));
                painter.circle_filled(p, 1.8, c);
            }
            CartoTool::Stamp => {
                let r = base * st.stamp_scale * 1.15;
                let (nx, ny) = to_map(p);
                if st.stamp.ink_kind() == Some(InkKind::Ship) && !water_at(nx, ny) {
                    // El barco no se puede poner en tierra: cursor rojo con X.
                    let c = Color32::from_rgb(176, 72, 56);
                    painter.circle_stroke(p, r, Stroke::new(1.4_f32, c));
                    let d = r * 0.55;
                    painter.line_segment([p + vec2(-d, -d), p + vec2(d, d)], Stroke::new(1.6_f32, c));
                    painter.line_segment([p + vec2(d, -d), p + vec2(-d, d)], Stroke::new(1.6_f32, c));
                    painter.text(
                        p + vec2(0.0, -r - 8.0),
                        Align2::CENTER_BOTTOM,
                        t(lang, "Solo en el mar", "Sea only", "Só no mar"),
                        FontId::proportional(11.0),
                        c,
                    );
                } else {
                    painter.circle_stroke(p, r, Stroke::new(1.1_f32, INK.gamma_multiply(0.65)));
                    painter.circle_filled(p, 1.8, INK);
                }
            }
            CartoTool::Text => {
                let preview = st.label_text.trim();
                if !preview.is_empty() {
                    let el = MapElement::label(
                        0.0,
                        0.0,
                        preview.to_owned(),
                        st.label_style,
                        st.label_frame,
                        st.label_scale,
                        st.label_angle,
                    );
                    let ghost = INK.gamma_multiply(0.55);
                    if let Some(g) = label_geom(ui, &el, paper.width(), ghost) {
                        paint_label(&painter.with_clip_rect(paper), &g, p, &el, ghost);
                    }
                } else {
                    painter.circle_filled(p, 2.0, INK);
                }
            }
            CartoTool::Select => {}
        }
    }

    if st.editing.is_some() {
        changed |= label_editor(ui, st, paper, lang, theme);
    }

    changed
}

// ---------------------------------------------------------------- rótulos

/// Tamaño base de cada estilo, como fracción del ancho del pergamino.
fn style_factor(s: LabelStyle) -> f32 {
    match s {
        LabelStyle::Title => 0.050,
        LabelStyle::Region => 0.030,
        LabelStyle::Place => 0.0185,
        LabelStyle::Sea => 0.0235,
    }
}

/// Fuente de cada estilo. `CartografiaSerif` es la serif antigua incluida
/// (Crimson Text, OFL); el título usa la caligráfica del sistema si existe y,
/// si no, la misma serif; el mar usa la cursiva (Palatino cursiva en Windows).
fn label_font(s: LabelStyle) -> FontFamily {
    match s {
        LabelStyle::Title => FontFamily::Name("Cartografia".into()),
        LabelStyle::Region | LabelStyle::Place => FontFamily::Name("CartografiaSerif".into()),
        LabelStyle::Sea => FontFamily::Name("CartografiaItalica".into()),
    }
}

struct LabelGeom {
    galley: Arc<egui::Galley>,
    /// Mitad del tamaño del texto.
    half: Vec2,
    /// Relleno entre el texto y el marco.
    pad: Vec2,
    /// Lo que sobresalen las colas de la cinta a cada lado.
    tail: f32,
    size: f32,
    /// Corrección de centrado por el espaciado final de las letras.
    shift: f32,
}

impl LabelGeom {
    fn outer(&self) -> Vec2 {
        vec2(self.half.x + self.pad.x + self.tail, self.half.y + self.pad.y)
    }
}

fn label_geom(ui: &Ui, el: &MapElement, paper_w: f32, color: Color32) -> Option<LabelGeom> {
    let text = el.text.trim();
    if text.is_empty() {
        return None;
    }
    let size = (paper_w * style_factor(el.style) * el.scale).clamp(9.0, 160.0);
    let (spacing, upper) = match el.style {
        LabelStyle::Title => (0.04, false),
        LabelStyle::Region => (0.34, true),
        LabelStyle::Place => (0.015, false),
        LabelStyle::Sea => (0.16, false),
    };
    let shown = if upper { text.to_uppercase() } else { text.to_owned() };
    let mut job = LayoutJob::default();
    job.append(
        &shown,
        0.0,
        TextFormat {
            font_id: FontId::new(size, label_font(el.style)),
            color,
            extra_letter_spacing: size * spacing,
            ..Default::default()
        },
    );
    let galley = ui.fonts(|f| f.layout_job(job));
    let half = galley.size() * 0.5;
    let (pad, tail) = match el.frame {
        LabelFrame::Plain => (vec2(size * 0.12, size * 0.08), 0.0),
        LabelFrame::Cartouche => (vec2(size * 0.75, size * 0.4), 0.0),
        LabelFrame::Ribbon => (vec2(size * 0.9, size * 0.3), size * 1.4),
        LabelFrame::Scroll => (vec2(size * 0.95, size * 0.55), size * 0.62),
    };
    Some(LabelGeom {
        galley,
        half,
        pad,
        tail,
        size,
        shift: size * spacing * 0.5,
    })
}

/// Rellena y traza un polígono convexo con orientación consistente.
fn fill_poly(painter: &egui::Painter, mut pts: Vec<Pos2>, fill: Color32, stroke: Stroke) {
    let mut area = 0.0;
    for i in 0..pts.len() {
        let (a, b) = (pts[i], pts[(i + 1) % pts.len()]);
        area += a.x * b.y - b.x * a.y;
    }
    if area < 0.0 {
        pts.reverse();
    }
    painter.add(Shape::convex_polygon(pts, fill, stroke));
}

/// Dibuja el rótulo (texto y marco) centrado en `center`, girado `el.angle`.
fn paint_label(painter: &egui::Painter, g: &LabelGeom, center: Pos2, el: &MapElement, ink: Color32) {
    let ang = el.angle.to_radians();
    let rot = egui::emath::Rot2::from_angle(ang);
    let tf = |x: f32, y: f32| center + rot * vec2(x, y);
    let thin = Stroke::new((g.size * 0.045).clamp(0.7, 2.0), ink);
    let hair = Stroke::new((g.size * 0.025).clamp(0.5, 1.2), ink.gamma_multiply(0.75));
    let fill = Color32::from_rgba_unmultiplied(224, 199, 158, 225);
    let (hx, hy) = (g.half.x + g.pad.x, g.half.y + g.pad.y);
    match el.frame {
        LabelFrame::Plain => {
            if el.style == LabelStyle::Title {
                // Adorno: raya con punto a cada lado del título.
                let gap = g.half.x + g.size * 0.35;
                let len = g.size * 1.3;
                for sgn in [-1.0f32, 1.0] {
                    painter.line_segment([tf(sgn * gap, 0.0), tf(sgn * (gap + len), 0.0)], hair);
                    painter.circle_filled(tf(sgn * gap, 0.0), g.size * 0.06, ink);
                }
            }
        }
        LabelFrame::Cartouche => {
            let oct = |hx: f32, hy: f32, c: f32| {
                vec![
                    tf(-hx + c, -hy),
                    tf(hx - c, -hy),
                    tf(hx, -hy + c),
                    tf(hx, hy - c),
                    tf(hx - c, hy),
                    tf(-hx + c, hy),
                    tf(-hx, hy - c),
                    tf(-hx, -hy + c),
                ]
            };
            let c = hy * 0.42;
            fill_poly(painter, oct(hx, hy, c), fill, thin);
            let d = (g.size * 0.13).max(3.0);
            painter.add(Shape::closed_line(oct(hx - d, hy - d, c * 0.8), hair));
            for sgn in [-1.0f32, 1.0] {
                painter.circle_filled(tf(sgn * (hx + g.size * 0.12), 0.0), g.size * 0.06, ink);
            }
        }
        LabelFrame::Ribbon => {
            let off = hy * 0.55;
            let fold = hy * 0.55;
            let notch = hy * 0.6;
            let tail_fill = fill.gamma_multiply(0.92);
            for sgn in [-1.0f32, 1.0] {
                let x_in = sgn * (hx - fold * 0.2);
                let x_out = sgn * (hx + g.tail);
                let x_n = sgn * (hx + g.tail - notch);
                let (top, bot) = (-hy + off, hy + off);
                fill_poly(
                    painter,
                    vec![tf(x_in, top), tf(x_out, top), tf(x_n, off), tf(x_in, off)],
                    tail_fill,
                    Stroke::NONE,
                );
                fill_poly(
                    painter,
                    vec![tf(x_in, off), tf(x_n, off), tf(x_out, bot), tf(x_in, bot)],
                    tail_fill,
                    Stroke::NONE,
                );
                painter.add(Shape::line(
                    vec![tf(x_in, top), tf(x_out, top), tf(x_n, off), tf(x_out, bot), tf(x_in, bot)],
                    thin,
                ));
                // Pliegue oscuro donde la cinta se dobla hacia atrás.
                fill_poly(
                    painter,
                    vec![tf(sgn * hx, hy), tf(x_in, hy + off), tf(x_in, hy)],
                    ink.gamma_multiply(0.35),
                    thin,
                );
            }
            fill_poly(painter, vec![tf(-hx, -hy), tf(hx, -hy), tf(hx, hy), tf(-hx, hy)], fill, thin);
            let d = (g.size * 0.1).max(2.5);
            for y in [-hy + d, hy - d] {
                painter.line_segment([tf(-hx, y), tf(hx, y)], hair);
            }
        }
        LabelFrame::Scroll => {
            let geom = art::ScrollGeom { half_w: hx, half_h: hy, curl: g.tail };
            art::paint_scroll_shape(painter, center, &geom, ang, ink, true);
        }
    }
    let pos = tf(-g.half.x + g.shift, -g.half.y);
    painter.add(egui::epaint::TextShape::new(pos, g.galley.clone(), ink).with_angle(ang));
}

fn paint_label_outline(painter: &egui::Painter, g: &LabelGeom, center: Pos2, angle_deg: f32, stroke: Stroke) {
    let rot = egui::emath::Rot2::from_angle(angle_deg.to_radians());
    let o = g.outer() + vec2(3.0, 3.0);
    let pts = [vec2(-o.x, -o.y), vec2(o.x, -o.y), vec2(o.x, o.y), vec2(-o.x, o.y)]
        .iter()
        .map(|v| center + rot * *v)
        .collect::<Vec<_>>();
    painter.add(Shape::closed_line(pts, stroke));
}

/// ¿Cae `p` dentro del rótulo (texto y marco, con su giro)?
fn label_hit(g: &LabelGeom, center: Pos2, angle_deg: f32, p: Pos2) -> bool {
    let rot = egui::emath::Rot2::from_angle(-angle_deg.to_radians());
    let local = rot * (p - center);
    let o = g.outer();
    local.x.abs() <= o.x.max(8.0) && local.y.abs() <= o.y.max(8.0)
}

fn hit_label(ui: &Ui, st: &CartographyState, paper: Rect, p: Pos2) -> Option<usize> {
    st.map
        .elements
        .iter()
        .enumerate()
        .rev()
        .find(|(_, el)| {
            if el.kind != ElementKind::Label {
                return false;
            }
            let c = paper.min + vec2(el.x * paper.width(), el.y * paper.height());
            label_geom(ui, el, paper.width(), INK)
                .map(|g| label_hit(&g, c, el.angle, p))
                .unwrap_or(false)
        })
        .map(|(i, _)| i)
}

/// Selector de opciones en fila (botones que saltan de línea).
fn chip_row<T: Copy + PartialEq>(ui: &mut Ui, items: &[(T, &str)], cur: &mut T, theme: Palette) -> bool {
    let mut changed = false;
    ui.horizontal_wrapped(|ui| {
        for (v, label) in items {
            let sel = *cur == *v;
            let b = egui::Button::new(RichText::new(*label).size(10.5).color(color(theme.text)))
                .fill(if sel { color(theme.accent) } else { color(theme.card) })
                .stroke(Stroke::new(1.0_f32, color(theme.border)));
            if ui.add(b).clicked() && !sel {
                *cur = *v;
                changed = true;
            }
        }
    });
    changed
}

/// Editor emergente del rótulo (doble clic). Se cierra con Enter, Escape,
/// «Listo» o un clic fuera. Devuelve `true` si cambió algo.
fn label_editor(ui: &mut Ui, st: &mut CartographyState, paper: Rect, lang: Language, theme: Palette) -> bool {
    let Some(i) = st.editing else {
        return false;
    };
    let Some(el) = st.map.elements.get(i) else {
        st.editing = None;
        return false;
    };
    let center = paper.min + vec2(el.x * paper.width(), el.y * paper.height());
    let pos = pos2(
        (center.x - 150.0).clamp(paper.left(), (paper.right() - 300.0).max(paper.left())),
        (center.y + 30.0).clamp(paper.top(), (paper.bottom() - 170.0).max(paper.top())),
    );
    let mut changed = false;
    let mut close = false;
    let mut delete = false;
    let focus_id = Id::new("cartography_editor_focus");
    let area = egui::Area::new(Id::new("cartography_label_editor"))
        .order(egui::Order::Foreground)
        .fixed_pos(pos)
        .show(ui.ctx(), |ui| {
            Frame::popup(ui.style()).show(ui, |ui| {
                ui.set_width(290.0);
                let Some(el) = st.map.elements.get_mut(i) else {
                    return;
                };
                let te = ui.add(egui::TextEdit::singleline(&mut el.text).desired_width(f32::INFINITY));
                if ui.data(|d| d.get_temp::<usize>(focus_id)) != Some(i) {
                    te.request_focus();
                    ui.data_mut(|d| d.insert_temp(focus_id, i));
                }
                changed |= te.changed();
                if te.lost_focus() && ui.input(|inp| inp.key_pressed(Key::Enter)) {
                    close = true;
                }
                let styles: Vec<_> = LabelStyle::ALL.iter().map(|&s| (s, label_style_name(s, lang))).collect();
                changed |= chip_row(ui, &styles, &mut el.style, theme);
                let frames: Vec<_> = LabelFrame::ALL.iter().map(|&f| (f, label_frame_name(f, lang))).collect();
                changed |= chip_row(ui, &frames, &mut el.frame, theme);
                changed |= ui
                    .add(egui::Slider::new(&mut el.angle, -45.0..=45.0).text(t(lang, "Giro", "Tilt", "Giro")))
                    .changed();
                changed |= ui
                    .add(egui::Slider::new(&mut el.scale, 0.3..=4.0).text(t(lang, "Escala", "Scale", "Escala")))
                    .changed();
                ui.horizontal(|ui| {
                    if ui.button(t(lang, "Listo", "Done", "Pronto")).clicked() {
                        close = true;
                    }
                    if ui.button(t(lang, "Borrar", "Delete", "Excluir")).clicked() {
                        delete = true;
                    }
                });
            });
        });
    let outside = ui.input(|inp| {
        inp.pointer.any_pressed()
            && inp
                .pointer
                .interact_pos()
                .is_some_and(|p| !area.response.rect.contains(p))
    });
    if close || outside || ui.input(|inp| inp.key_pressed(Key::Escape)) {
        st.editing = None;
        ui.data_mut(|d| d.remove::<usize>(focus_id));
        changed = true;
        if st.map.elements.get(i).is_some_and(|e| e.text.trim().is_empty()) {
            delete = true;
        }
    }
    if delete {
        if i < st.map.elements.len() {
            st.map.elements.remove(i);
        }
        st.selected = None;
        st.editing = None;
        ui.data_mut(|d| d.remove::<usize>(focus_id));
        changed = true;
    }
    changed
}

/// Línea ligeramente ondulada, como trazada a mano sobre pergamino.
fn wavy_line(painter: &egui::Painter, a: Pos2, b: Pos2, stroke: Stroke, seed: f32) {
    let dir = b - a;
    let len = dir.length();
    if len <= 0.1 {
        return;
    }
    let normal = vec2(-dir.y, dir.x) / len;
    let steps = (len / 14.0).clamp(10.0, 90.0) as usize;
    let amp = (len * 0.0016).clamp(0.4, 1.8);
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let wobble = ((t * 17.0 + seed).sin() * 0.6
            + (t * 41.0 + seed * 2.3).sin() * 0.3
            + (t * 7.0 + seed * 0.7).sin() * 0.1)
            * amp;
        points.push(a + dir * t + normal * wobble);
    }
    painter.add(Shape::line(points, stroke));
}

fn paint_frame(painter: &egui::Painter, paper: Rect) {
    let outer = paper.shrink(7.0);
    let inner = paper.shrink(12.0);
    let outer_stroke = Stroke::new(2.2_f32, INK);
    let inner_stroke = Stroke::new(0.8_f32, INK.gamma_multiply(0.6));
    let sides = |r: Rect| {
        [
            (r.left_top(), r.right_top()),
            (r.right_top(), r.right_bottom()),
            (r.right_bottom(), r.left_bottom()),
            (r.left_bottom(), r.left_top()),
        ]
    };
    for (i, (a, b)) in sides(outer).into_iter().enumerate() {
        wavy_line(painter, a, b, outer_stroke, i as f32 * 3.1);
    }
    for (i, (a, b)) in sides(inner).into_iter().enumerate() {
        wavy_line(painter, a, b, inner_stroke, i as f32 * 5.7 + 1.3);
    }
    for c in [
        outer.left_top(),
        outer.right_top(),
        outer.left_bottom(),
        outer.right_bottom(),
    ] {
        painter.circle_filled(c, 2.6, INK);
    }
}

fn draw_compass(p: &egui::Painter, c: Pos2, s: f32, ink: Stroke, soft: Stroke) {
    use std::f32::consts::TAU;
    let ring = s * 0.66;
    p.circle_stroke(c, ring * 1.08, soft);
    p.circle_stroke(c, ring, ink);
    p.circle_stroke(c, ring * 0.92, soft);
    p.circle_stroke(c, ring * 0.76, soft);
    for i in 0..64 {
        let a = TAU * i as f32 / 64.0;
        let d = vec2(a.sin(), -a.cos());
        let len = if i % 4 == 0 { 0.16 } else { 0.07 };
        p.line_segment([c + d * ring * 0.92, c + d * ring * (0.92 - len)], soft);
    }
    let light = Color32::from_rgba_unmultiplied(214, 186, 144, 235);
    // 16 puntas: primero las menores, luego las intercardinales y al final las cardinales.
    for want in [2u8, 1, 0] {
        for idx in 0..16 {
            let tier = if idx % 4 == 0 {
                0u8
            } else if idx % 2 == 0 {
                1
            } else {
                2
            };
            if tier != want {
                continue;
            }
            let (tip_r, half_w) = match tier {
                0 => (1.0, 0.13),
                1 => (0.78, 0.10),
                _ => (0.52, 0.07),
            };
            let a = TAU * idx as f32 / 16.0;
            let d = vec2(a.sin(), -a.cos());
            let perp = vec2(-d.y, d.x);
            let tip = c + d * s * tip_r;
            let bl = c + perp * s * half_w;
            let br = c - perp * s * half_w;
            if tier < 2 {
                p.add(Shape::convex_polygon(vec![tip, c, br], light, ink));
                p.add(Shape::convex_polygon(vec![tip, bl, c], INK.gamma_multiply(0.85), ink));
            } else {
                p.add(Shape::closed_line(vec![tip, bl, br], soft));
            }
        }
    }
    p.circle_filled(c + vec2(0.0, -s * 1.07), s * 0.04, INK);
    p.circle_stroke(c, s * 0.14, ink);
    p.circle_filled(c, s * 0.05, INK);
}

/// Vista previa de solo lectura en el espacio de trabajo. No cambia de pestaña.
/// Devuelve `true` si se dibujó la vista previa.
pub fn show_workspace_preview(ctx: &Context, view: &mut ViewSettings) -> bool {
    let Some(idx) = view.preview_map else {
        return false;
    };
    if idx >= view.cartography.maps.len() {
        view.preview_map = None;
        return false;
    }

    let lang = view.language;
    let theme = view.theme;
    let title = view.cartography.maps[idx].title.clone();
    let (map_w, map_h, scroll, elements, rhumb, rhumb32) = {
        let map = if view.cartography.active == Some(idx) {
            &view.cartography.map
        } else {
            &view.cartography.maps[idx].map
        };
        (
            map.width,
            map.height,
            map.scroll.clone(),
            map.elements.clone(),
            map.style.rhumb,
            map.style.rhumb32,
        )
    };
    let Some(tex) = preview_texture(ctx, &view.cartography, idx) else {
        view.preview_map = None;
        return false;
    };

    let mut edit = false;
    egui::CentralPanel::default()
        .frame(Frame::new().fill(DESK))
        .show(ctx, |ui| {
            let full = ui.max_rect();
            let header_h = 36.0;
            let header = Rect::from_min_size(full.min, vec2(full.width(), header_h));
            let body = Rect::from_min_max(pos2(full.left(), header.bottom()), full.max);
            ui.painter().rect_filled(header, 0.0, color(theme.panel));
            ui.painter().line_segment(
                [
                    pos2(header.left(), header.bottom() - 0.5),
                    pos2(header.right(), header.bottom() - 0.5),
                ],
                Stroke::new(1.0_f32, color(theme.border)),
            );
            ui.painter().text(
                pos2(header.left() + 14.0, header.center().y),
                Align2::LEFT_CENTER,
                &title,
                FontId::proportional(15.0),
                color(theme.text),
            );
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(header)
                    .id_salt("workspace_map_preview_header"),
                |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.add_space(10.0);
                        let label = t(
                            lang,
                            "Editar en Cartografía",
                            "Edit in Cartography",
                            "Editar na Cartografia",
                        );
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(label).size(12.0).color(color(theme.text)),
                                )
                                .fill(color(theme.active))
                                .stroke(Stroke::new(1.0_f32, color(theme.border))),
                            )
                            .clicked()
                        {
                            edit = true;
                        }
                    });
                },
            );

            let painter = ui.painter().with_clip_rect(body);
            painter.rect_filled(body, 0.0, DESK);
            for i in 0..12 {
                let y = body.top() + body.height() * (i as f32 + 0.5) / 12.0;
                painter.line_segment(
                    [pos2(body.left(), y), pos2(body.right(), y + 3.0)],
                    Stroke::new(1.0_f32, Color32::from_black_alpha(10)),
                );
            }

            let area = body.shrink(22.0);
            let map_aspect = map_w as f32 / map_h.max(1) as f32;
            let paper = art::fit_sheet(area, map_aspect, &scroll);
            painter.rect_filled(
                paper.translate(vec2(8.0, 9.0)),
                2.0,
                Color32::from_black_alpha(95),
            );
            painter.rect_filled(
                paper.translate(vec2(3.0, 4.0)),
                2.0,
                Color32::from_black_alpha(65),
            );
            painter.rect_filled(paper, 1.5, PAPER_EDGE);
            painter.image(
                tex.id(),
                paper,
                Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
                Color32::WHITE,
            );

            if rhumb {
                let compass_c = pos2(
                    paper.left() + paper.width() * 0.87,
                    paper.top() + paper.height() * 0.84,
                );
                let n: usize = if rhumb32 { 32 } else { 16 };
                let len = paper.width() + paper.height();
                let clip = painter.with_clip_rect(paper);
                for i in 0..n {
                    let a = std::f32::consts::TAU * i as f32 / n as f32;
                    let dir = vec2(a.sin(), -a.cos());
                    let main = i % (n / 4) == 0;
                    let alpha = if main {
                        0.26
                    } else if i % (n / 8) == 0 {
                        0.17
                    } else {
                        0.10
                    };
                    let w = if main { 0.9_f32 } else { 0.7_f32 };
                    clip.line_segment(
                        [compass_c, compass_c + dir * len],
                        Stroke::new(w, INK.gamma_multiply(alpha)),
                    );
                }
            }

            art::paint_title_scroll(&painter.with_clip_rect(body), paper, &scroll, &title, INK);
            let lp = painter.with_clip_rect(paper);
            for el in &elements {
                if el.kind != ElementKind::Label {
                    continue;
                }
                let center = paper.min + vec2(el.x * paper.width(), el.y * paper.height());
                let Some(g) = label_geom(ui, el, paper.width(), INK) else {
                    continue;
                };
                paint_label(&lp, &g, center, el, INK);
            }
        });

    if edit {
        view.view_mode = ViewMode::Cartography;
        view.cartography.open_map_in_normal_view(idx);
    }
    true
}

#[derive(Clone)]
struct PreviewCache {
    key: (u64, u64),
    tex: egui::TextureHandle,
}

fn preview_texture(ctx: &Context, st: &CartographyState, i: usize) -> Option<egui::TextureHandle> {
    let e = st.maps.get(i)?;
    let key = (e.id, st.thumb_rev(i));
    let id = Id::new("cartography_workspace_preview");
    if let Some(c) = ctx.data(|d| d.get_temp::<PreviewCache>(id)) {
        if c.key == key {
            return Some(c.tex);
        }
    }
    let map = if st.active == Some(i) { &st.map } else { &e.map };
    let img = crate::cartography_render::render_map(map);
    let tex = if let Some(c) = ctx.data(|d| d.get_temp::<PreviewCache>(id)) {
        let mut t = c.tex;
        t.set(img, TextureOptions::LINEAR);
        t
    } else {
        ctx.load_texture(
            format!("cartography_preview_{}", e.id),
            img,
            TextureOptions::LINEAR,
        )
    };
    ctx.data_mut(|d| d.insert_temp(id, PreviewCache { key, tex: tex.clone() }));
    Some(tex)
}
