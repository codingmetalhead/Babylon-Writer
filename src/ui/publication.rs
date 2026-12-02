//! Vista previa de publicación: portada, portadilla, índice, capítulos y
//! contraportada, con los datos del libro editables al costado.

use crate::{
    document::{Document, PAGE_BREAK},
    i18n::Language,
    settings::{ViewMode, ViewSettings},
    theme::color,
};
use eframe::egui::{
    self, Align, Color32, Context, FontId, Frame, Key, Margin, RichText, ScrollArea, Sense, Stroke,
    UiBuilder, Vec2,
};

const PAPER: Color32 = Color32::from_rgb(247, 241, 228);
const PAPER_EDGE: Color32 = Color32::from_rgb(224, 214, 194);
const INK: Color32 = Color32::from_rgb(38, 32, 26);
const INK_SOFT: Color32 = Color32::from_rgb(92, 82, 70);
const INK_MUTED: Color32 = Color32::from_rgb(140, 128, 112);

fn t(lang: Language, es: &'static str, en: &'static str, pt: &'static str) -> &'static str {
    match lang {
        Language::Spanish => es,
        Language::English => en,
        Language::Portuguese => pt,
    }
}

fn page_state() -> egui::Id {
    egui::Id::new("publication_page")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PageKind {
    Cover,
    TitlePage,
    Index,
    Chapter(usize),
    BackCover,
}

fn page_kind(page: usize, chapters: usize) -> PageKind {
    match page {
        0 => PageKind::Cover,
        1 => PageKind::TitlePage,
        2 => PageKind::Index,
        p if p < 3 + chapters => PageKind::Chapter(p - 3),
        _ => PageKind::BackCover,
    }
}

fn clean_line(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed == PAGE_BREAK || trimmed.starts_with("![") {
        return None;
    }
    let mut out = trimmed
        .trim_start_matches('#')
        .trim_start_matches('>')
        .trim()
        .to_owned();
    for mark in ["**", "//", "__", "~~"] {
        out = out.replace(mark, "");
    }
    if out.is_empty() {
        None
    } else {
        Some(out)
    }
}

fn chapter_name(view: &ViewSettings, chapter: &crate::settings::ChapterItem) -> String {
    if chapter.title.trim().is_empty() {
        format!("{} {}", view.language.chapter_label(), chapter.index)
    } else {
        chapter.title.clone()
    }
}

/// Pinta un degradado vertical aproximado con franjas horizontales.
fn paint_gradient(painter: &egui::Painter, rect: egui::Rect, top: Color32, bottom: Color32) {
    let strips = 48;
    for i in 0..strips {
        let t0 = i as f32 / strips as f32;
        let t1 = (i + 1) as f32 / strips as f32;
        let color = top.lerp_to_gamma(bottom, (t0 + t1) * 0.5);
        let y0 = rect.top() + rect.height() * t0;
        let y1 = rect.top() + rect.height() * t1;
        painter.rect_filled(
            egui::Rect::from_min_max(egui::pos2(rect.left(), y0), egui::pos2(rect.right(), y1)),
            0.0,
            color,
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn cover_texture(ctx: &Context, path: &std::path::Path) -> Option<egui::TextureHandle> {
    let id = egui::Id::new(("book_cover_texture", path.to_string_lossy().to_string()));
    if let Some(tex) = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(tex);
    }
    let dyn_img = image::open(path).ok()?;
    let img = dyn_img.thumbnail(1400, 1400).to_rgba8();
    let (w, h) = img.dimensions();
    let color_img = egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &img);
    let tex = ctx.load_texture(
        format!("book_cover_{}", path.display()),
        color_img,
        egui::TextureOptions::LINEAR,
    );
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    Some(tex)
}

#[cfg(target_arch = "wasm32")]
fn cover_texture(_ctx: &Context, _path: &std::path::Path) -> Option<egui::TextureHandle> {
    None
}

fn paint_cover_image(painter: &egui::Painter, texture: &egui::TextureHandle, rect: egui::Rect) {
    let size = texture.size_vec2();
    if size.x <= 0.0 || size.y <= 0.0 {
        return;
    }
    let scale = (rect.width() / size.x).max(rect.height() / size.y);
    let draw = size * scale;
    let dx = (draw.x - rect.width()) / (2.0 * draw.x);
    let dy = (draw.y - rect.height()) / (2.0 * draw.y);
    let uv = egui::Rect::from_min_max(egui::pos2(dx, dy), egui::pos2(1.0 - dx, 1.0 - dy));
    painter.image(texture.id(), rect, uv, Color32::WHITE);
}

fn card_shadow(painter: &egui::Painter, card: egui::Rect) {
    for i in 1..=8 {
        let grow = i as f32 * 1.5;
        let alpha = 42u8.saturating_sub(i as u8 * 4);
        painter.rect_filled(
            card.translate(Vec2::new(2.0, 4.0)).expand(grow),
            6.0 + grow * 0.4,
            Color32::from_black_alpha(alpha),
        );
    }
}

/// Datos que necesita cada página.
struct BookInfo<'a> {
    title: &'a str,
    author: &'a str,
    synopsis: &'a str,
    tagline: &'a str,
    publisher: &'a str,
    year: &'a str,
    chapters: &'a [(String, String)],
    cover: Option<egui::TextureHandle>,
    back_cover: Option<egui::TextureHandle>,
}

/// Selector de una imagen de `resources` para portada/contraportada.
fn image_combo(
    ui: &mut egui::Ui,
    id: &str,
    current: &mut Option<String>,
    resources: &[crate::settings::ResourceItem],
    lang: Language,
) -> bool {
    let mut changed = false;
    let selected = current
        .as_ref()
        .and_then(|file| {
            resources
                .iter()
                .find(|r| &r.file_name == file)
                .map(|r| r.display_name())
        })
        .unwrap_or_else(|| t(lang, "(Sin imagen)", "(No image)", "(Sem imagem)").to_owned());
    egui::ComboBox::from_id_salt(id)
        .selected_text(selected)
        .width(ui.available_width())
        .show_ui(ui, |ui| {
            let none = current.is_none();
            if ui
                .selectable_label(none, t(lang, "(Sin imagen)", "(No image)", "(Sem imagem)"))
                .clicked()
            {
                *current = None;
                changed = true;
            }
            for res in resources.iter().filter(|r| r.is_image) {
                let is_current = current.as_deref() == Some(res.file_name.as_str());
                if ui.selectable_label(is_current, res.display_name()).clicked() {
                    *current = Some(res.file_name.clone());
                    changed = true;
                }
            }
        });
    changed
}

fn field_label(ui: &mut egui::Ui, text: &str, muted: Color32) {
    ui.label(RichText::new(text).size(10.5).color(muted));
}

pub fn show(ctx: &Context, doc: &mut Document, view: &mut ViewSettings) {
    let lang = view.language;
    let theme = view.theme;

    // Capítulos a mostrar: los del proyecto o, si no hay, el documento abierto.
    let mut chapters: Vec<(String, String)> = view
        .chapters
        .iter()
        .map(|c| (chapter_name(view, c), c.text.clone()))
        .collect();
    if chapters.is_empty() {
        chapters.push((doc.title(), doc.text.clone()));
    }

    let total = 3 + chapters.len() + 1;
    let mut page = ctx
        .data(|d| d.get_temp::<usize>(page_state()))
        .unwrap_or(0)
        .min(total - 1);

    if !ctx.wants_keyboard_input() {
        if ctx.input(|i| i.key_pressed(Key::ArrowRight) || i.key_pressed(Key::PageDown)) {
            page = (page + 1).min(total - 1);
        }
        if ctx.input(|i| i.key_pressed(Key::ArrowLeft) || i.key_pressed(Key::PageUp)) {
            page = page.saturating_sub(1);
        }
    }
    ctx.data_mut(|d| d.insert_temp(page_state(), page));

    let title = doc.title();
    let author = view.book_author.trim().to_owned();
    let synopsis = view.book_synopsis.trim().to_owned();
    let tagline = view.book_tagline.trim().to_owned();
    let publisher = view.book_publisher.trim().to_owned();
    let year = view.book_year.trim().to_owned();
    let cover_tex = view.book_cover.as_ref().and_then(|file| {
        let path = doc.resources_dir().join(file);
        cover_texture(ctx, &path)
    });
    let back_tex = view.book_back_cover.as_ref().and_then(|file| {
        let path = doc.resources_dir().join(file);
        cover_texture(ctx, &path)
    });

    // ----- Panel de datos de publicación -----
    let mut meta_changed = false;
    egui::SidePanel::right("publication_meta")
        .resizable(true)
        .default_width(292.0)
        .min_width(240.0)
        .frame(
            Frame::new()
                .fill(color(theme.panel))
                .inner_margin(Margin::symmetric(14, 12)),
        )
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t(
                        lang,
                        "Datos de publicación",
                        "Publication details",
                        "Dados de publicação",
                    ))
                    .size(13.5)
                    .strong()
                    .color(color(theme.text)),
                );
            });
            ui.add_space(2.0);
            ui.label(
                RichText::new(t(
                    lang,
                    "Se guardan dentro del .novel.",
                    "Saved inside the .novel file.",
                    "Salvos dentro do .novel.",
                ))
                .size(10.5)
                .color(color(theme.muted)),
            );
            ui.add_space(10.0);

            field_label(
                ui,
                t(lang, "Título del proyecto", "Project title", "Título do projeto"),
                color(theme.muted),
            );
            ui.label(
                RichText::new(&title)
                    .size(14.0)
                    .strong()
                    .color(color(theme.text)),
            );
            ui.add_space(10.0);

            let muted = color(theme.muted);
            egui::CollapsingHeader::new(
                RichText::new(t(lang, "Portada", "Front cover", "Capa"))
                    .size(12.0)
                    .strong()
                    .color(color(theme.text)),
            )
            .default_open(true)
            .show(ui, |ui| {
                field_label(ui, t(lang, "Imagen de portada", "Cover image", "Imagem da capa"), muted);
                if image_combo(ui, "book_cover_pick", &mut view.book_cover, &view.resources, lang) {
                    meta_changed = true;
                }
                ui.add_space(6.0);
                field_label(ui, t(lang, "Frase de portada", "Cover tagline", "Frase da capa"), muted);
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut view.book_tagline)
                            .hint_text(t(
                                lang,
                                "Una frase que enganche…",
                                "A hook line…",
                                "Uma frase de impacto…",
                            ))
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    meta_changed = true;
                }
            });

            egui::CollapsingHeader::new(
                RichText::new(t(lang, "Contraportada", "Back cover", "Contracapa"))
                    .size(12.0)
                    .strong()
                    .color(color(theme.text)),
            )
            .default_open(true)
            .show(ui, |ui| {
                field_label(
                    ui,
                    t(lang, "Sinopsis / texto trasero", "Synopsis / back text", "Sinopse / texto traseiro"),
                    muted,
                );
                if ui
                    .add(
                        egui::TextEdit::multiline(&mut view.book_synopsis)
                            .hint_text(t(
                                lang,
                                "Texto de la contraportada…",
                                "Back cover text…",
                                "Texto da contracapa…",
                            ))
                            .desired_rows(5)
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    meta_changed = true;
                }
                ui.add_space(6.0);
                field_label(
                    ui,
                    t(lang, "Imagen trasera", "Back image", "Imagem traseira"),
                    muted,
                );
                if image_combo(ui, "book_back_cover_pick", &mut view.book_back_cover, &view.resources, lang)
                {
                    meta_changed = true;
                }
            });

            egui::CollapsingHeader::new(
                RichText::new(t(lang, "Libro", "Book", "Livro"))
                    .size(12.0)
                    .strong()
                    .color(color(theme.text)),
            )
            .default_open(true)
            .show(ui, |ui| {
                field_label(ui, t(lang, "Autor", "Author", "Autor"), muted);
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut view.book_author)
                            .hint_text(t(lang, "Tu nombre", "Your name", "Seu nome"))
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    meta_changed = true;
                }
                ui.add_space(6.0);
                field_label(ui, t(lang, "Editorial / sello", "Publisher / imprint", "Editora / selo"), muted);
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut view.book_publisher)
                            .hint_text(t(lang, "Babylon Studio", "Babylon Studio", "Babylon Studio"))
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    meta_changed = true;
                }
                ui.add_space(6.0);
                field_label(ui, t(lang, "Año / edición", "Year / edition", "Ano / edição"), muted);
                if ui
                    .add(
                        egui::TextEdit::singleline(&mut view.book_year)
                            .hint_text("2026")
                            .desired_width(f32::INFINITY),
                    )
                    .changed()
                {
                    meta_changed = true;
                }
                ui.add_space(4.0);
                if view.resources.iter().all(|r| !r.is_image) {
                    ui.label(
                        RichText::new(t(
                            lang,
                            "Agregá imágenes en la categoría Recursos para usarlas de portada.",
                            "Add images in the Resources category to use as covers.",
                            "Adicione imagens na categoria Recursos para usá-las como capas.",
                        ))
                        .size(10.0)
                        .color(muted),
                    );
                }
            });

            ui.add_space(16.0);
            ui.separator();
            ui.add_space(8.0);
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(t(
                            lang,
                            "← Volver al editor",
                            "← Back to editor",
                            "← Voltar ao editor",
                        ))
                        .size(12.0),
                    )
                    .fill(color(theme.card))
                    .min_size(Vec2::new(ui.available_width(), 30.0)),
                )
                .clicked()
            {
                view.view_mode = ViewMode::Workspace;
            }
            ui.add_space(4.0);
            ui.label(
                RichText::new(t(
                    lang,
                    "Esc también vuelve al editor.",
                    "Esc also returns to the editor.",
                    "Esc também volta ao editor.",
                ))
                .size(10.0)
                .color(color(theme.muted)),
            );
        });

    if meta_changed {
        doc.dirty = true;
    }

    // ----- Lienzo central -----
    let bg = color(theme.tab_bar);
    let accent = color(theme.accent);
    egui::CentralPanel::default()
        .frame(Frame::new().fill(bg).inner_margin(Margin::symmetric(18, 12)))
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(t(
                        lang,
                        "Vista previa de publicación",
                        "Publication preview",
                        "Pré-visualização de publicação",
                    ))
                    .size(13.5)
                    .strong()
                    .color(color(theme.text)),
                );
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!(
                        "{} {} / {}",
                        t(lang, "Página", "Page", "Página"),
                        page + 1,
                        total
                    ))
                    .size(11.0)
                    .color(color(theme.muted)),
                );
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new(t(lang, "Cerrar", "Close", "Fechar")).size(11.5),
                            )
                            .fill(color(theme.card)),
                        )
                        .clicked()
                    {
                        view.view_mode = ViewMode::Workspace;
                    }
                });
            });
            ui.add_space(6.0);

            // Tamaño de la hoja según el espacio disponible (deja lugar a las flechas).
            let avail = ui.available_size();
            let max_h = (avail.y - 14.0).max(220.0);
            let max_w = (avail.x - 120.0).max(180.0);
            let card_h = max_h.min(max_w / 0.70).clamp(220.0, 820.0);
            let card_w = card_h * 0.70;

            let slot = egui::Rect::from_min_size(
                ui.cursor().min,
                Vec2::new(avail.x.max(card_w), card_h + 12.0),
            );
            ui.allocate_rect(slot, Sense::hover());
            let card = egui::Rect::from_center_size(
                egui::pos2(slot.center().x, slot.top() + card_h * 0.5),
                Vec2::new(card_w, card_h),
            );

            let painter = ui.painter().clone();
            card_shadow(&painter, card);

            let info = BookInfo {
                title: &title,
                author: &author,
                synopsis: &synopsis,
                tagline: &tagline,
                publisher: &publisher,
                year: &year,
                chapters: &chapters,
                cover: cover_tex.clone(),
                back_cover: back_tex.clone(),
            };

            match page_kind(page, chapters.len()) {
                PageKind::Cover => {
                    draw_cover(ui, card, &info, accent);
                }
                PageKind::TitlePage => {
                    draw_title_page(ui, card, &info, accent, lang);
                }
                PageKind::Index => {
                    draw_index(ui, card, &info, accent, lang);
                }
                PageKind::Chapter(i) => {
                    draw_chapter(ui, card, i, &info, lang);
                }
                PageKind::BackCover => {
                    draw_back_cover(ui, card, &info, accent, lang);
                }
            }

            // Flechas grandes a los costados de la hoja.
            let arrow_rect = |cx: f32| {
                egui::Rect::from_center_size(
                    egui::pos2(cx, card.center().y),
                    Vec2::new(46.0, 84.0),
                )
            };
            let prev_rect = arrow_rect(card.left() - 32.0);
            let next_rect = arrow_rect(card.right() + 32.0);

            let prev_resp = ui.interact(prev_rect, egui::Id::new("pub_prev_arrow"), Sense::click());
            let next_resp = ui.interact(next_rect, egui::Id::new("pub_next_arrow"), Sense::click());
            let can_prev = page > 0;
            let can_next = page + 1 < total;

            for (resp, can, left) in [
                (&prev_resp, can_prev, true),
                (&next_resp, can_next, false),
            ] {
                let color_arrow = if !can {
                    color(theme.muted).gamma_multiply(0.25)
                } else if resp.hovered() {
                    color(theme.text)
                } else {
                    color(theme.muted)
                };
                if resp.hovered() && can {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter().circle_filled(
                        resp.rect.center(),
                        21.0,
                        color(theme.active).gamma_multiply(0.7),
                    );
                }
                let c = resp.rect.center();
                let dx = if left { -5.0 } else { 5.0 };
                let stroke = Stroke::new(2.6_f32, color_arrow);
                ui.painter().line_segment(
                    [
                        egui::pos2(c.x + dx, c.y - 13.0),
                        egui::pos2(c.x - dx, c.y),
                    ],
                    stroke,
                );
                ui.painter().line_segment(
                    [
                        egui::pos2(c.x - dx, c.y),
                        egui::pos2(c.x + dx, c.y + 13.0),
                    ],
                    stroke,
                );
            }

            if prev_resp.clicked() && can_prev {
                page = page.saturating_sub(1);
            }
            if next_resp.clicked() && can_next {
                page = (page + 1).min(total - 1);
            }
        });

    ctx.data_mut(|d| d.insert_temp(page_state(), page));
}

fn draw_cover(ui: &mut egui::Ui, card: egui::Rect, info: &BookInfo, accent: Color32) {
    let top = Color32::from_rgb(30, 26, 42).lerp_to_gamma(accent, 0.55);
    let bottom = Color32::from_rgb(16, 14, 24);
    let painter = ui.painter().clone();
    painter.rect_filled(card, 4.0, PAPER_EDGE);

    ui.scope_builder(
        UiBuilder::new().max_rect(card).id_salt("pub_cover"),
        |ui| {
            ui.set_clip_rect(card.shrink(1.0));
            paint_gradient(ui.painter(), card.shrink(1.0), top, bottom);
            if let Some(tex) = &info.cover {
                paint_cover_image(ui.painter(), tex, card.shrink(1.0));
                ui.painter().rect_filled(
                    card.shrink(1.0),
                    0.0,
                    Color32::from_black_alpha(90),
                );
            }

            // Marco decorativo.
            ui.painter().rect_stroke(
                card.shrink(10.0),
                2.0,
                Stroke::new(1.2_f32, Color32::from_white_alpha(90)),
                egui::StrokeKind::Inside,
            );
            ui.painter().rect_stroke(
                card.shrink(14.0),
                1.0,
                Stroke::new(0.8_f32, Color32::from_white_alpha(45)),
                egui::StrokeKind::Inside,
            );

            let w = card.width() * 0.8;
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - w) * 0.5);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.add_space(card.height() * 0.16);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("NOVELA")
                                .size(11.0)
                                .strong()
                                .color(Color32::from_white_alpha(170)),
                        );
                        ui.add_space(14.0);
                        ui.label(
                            RichText::new(info.title)
                                .font(FontId::proportional((card.width() * 0.105).clamp(22.0, 46.0)))
                                .color(Color32::WHITE),
                        );
                        if !info.tagline.is_empty() {
                            ui.add_space(8.0);
                            ui.label(
                                RichText::new(info.tagline)
                                    .size((card.width() * 0.032).clamp(10.0, 14.0))
                                    .italics()
                                    .color(Color32::from_white_alpha(210)),
                            );
                        }
                        ui.add_space(14.0);
                        let r = ui.available_rect_before_wrap();
                        ui.painter().line_segment(
                            [
                                egui::pos2(r.center().x - 40.0, r.top()),
                                egui::pos2(r.center().x + 40.0, r.top()),
                            ],
                            Stroke::new(1.4_f32, Color32::from_white_alpha(150)),
                        );
                        if !info.author.is_empty() {
                            ui.add_space(16.0);
                            ui.label(
                                RichText::new(info.author)
                                    .size((card.width() * 0.045).clamp(12.0, 18.0))
                                    .color(Color32::from_white_alpha(220)),
                            );
                        }
                    });
                });
            });
        },
    );
}

fn draw_title_page(
    ui: &mut egui::Ui,
    card: egui::Rect,
    info: &BookInfo,
    accent: Color32,
    lang: Language,
) {
    ui.painter().rect_filled(card, 4.0, PAPER);
    ui.painter().rect_stroke(
        card,
        4.0,
        Stroke::new(1.0_f32, PAPER_EDGE),
        egui::StrokeKind::Inside,
    );
    ui.scope_builder(
        UiBuilder::new().max_rect(card).id_salt("pub_title"),
        |ui| {
            ui.set_clip_rect(card.shrink(2.0));
            let w = card.width() * 0.74;
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - w) * 0.5);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.add_space(card.height() * 0.24);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(t(
                                lang,
                                "NOVELA LIGERA",
                                "LIGHT NOVEL",
                                "LIGHT NOVEL",
                            ))
                            .size(10.5)
                            .strong()
                            .color(INK_MUTED),
                        );
                        ui.add_space(18.0);
                        ui.label(
                            RichText::new(info.title)
                                .font(FontId::proportional(
                                    (card.width() * 0.085).clamp(20.0, 36.0),
                                ))
                                .color(INK),
                        );
                        ui.add_space(12.0);
                        let r = ui.available_rect_before_wrap();
                        ui.painter().line_segment(
                            [
                                egui::pos2(r.center().x - 34.0, r.top()),
                                egui::pos2(r.center().x + 34.0, r.top()),
                            ],
                            Stroke::new(1.6_f32, accent),
                        );
                        if !info.author.is_empty() {
                            ui.add_space(14.0);
                            ui.label(
                                RichText::new(info.author)
                                    .size((card.width() * 0.04).clamp(11.0, 16.0))
                                    .color(INK_SOFT),
                            );
                        }
                        if !info.synopsis.is_empty() {
                            ui.add_space(card.height() * 0.12);
                            ui.add(
                                egui::Label::new(
                                    RichText::new(info.synopsis)
                                        .size((card.width() * 0.03).clamp(10.0, 13.0))
                                        .color(INK_SOFT),
                                )
                                .wrap(),
                            );
                        }
                        ui.add_space(card.height() * 0.16);
                        let imprint = match (info.publisher.is_empty(), info.year.is_empty()) {
                            (true, true) => t(
                                lang,
                                "Edición digital",
                                "Digital edition",
                                "Edição digital",
                            )
                            .to_owned(),
                            (false, true) => info.publisher.to_owned(),
                            (true, false) => info.year.to_owned(),
                            (false, false) => format!("{} · {}", info.publisher, info.year),
                        };
                        ui.label(RichText::new(imprint).size(9.5).color(INK_MUTED));
                    });
                });
            });
        },
    );
}

fn draw_index(
    ui: &mut egui::Ui,
    card: egui::Rect,
    info: &BookInfo,
    accent: Color32,
    lang: Language,
) {
    ui.painter().rect_filled(card, 4.0, PAPER);
    ui.painter().rect_stroke(
        card,
        4.0,
        Stroke::new(1.0_f32, PAPER_EDGE),
        egui::StrokeKind::Inside,
    );
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(card.shrink2(Vec2::new(card.width() * 0.12, card.height() * 0.1)))
            .id_salt("pub_index"),
        |ui| {
            ui.set_clip_rect(card.shrink(6.0));
            ui.vertical(|ui| {
                ui.label(
                    RichText::new(t(lang, "Índice", "Contents", "Índice"))
                        .font(FontId::proportional((card.width() * 0.062).clamp(16.0, 26.0)))
                        .color(INK),
                );
                ui.add_space(4.0);
                let r = ui.available_rect_before_wrap();
                ui.painter().line_segment(
                    [
                        egui::pos2(r.left(), r.top()),
                        egui::pos2(r.left() + 36.0, r.top()),
                    ],
                    Stroke::new(2.0_f32, accent),
                );
                ui.add_space(18.0);

                ScrollArea::vertical()
                    .id_salt("pub_index_scroll")
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for (i, (name, _)) in info.chapters.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(
                                    RichText::new(format!("{:02}", i + 1))
                                        .size(10.5)
                                        .color(INK_MUTED),
                                );
                                ui.add_space(6.0);
                                ui.label(RichText::new(name).size(13.0).color(INK));
                                ui.with_layout(
                                    egui::Layout::right_to_left(Align::Center),
                                    |ui| {
                                        ui.label(
                                            RichText::new(format!("{}", i + 4))
                                                .size(10.5)
                                                .color(INK_MUTED),
                                        );
                                    },
                                );
                            });
                            ui.add_space(6.0);
                            let r = ui.available_rect_before_wrap();
                            ui.painter().line_segment(
                                [
                                    egui::pos2(r.left(), r.top()),
                                    egui::pos2(r.right(), r.top()),
                                ],
                                Stroke::new(0.7_f32, PAPER_EDGE),
                            );
                            ui.add_space(8.0);
                        }
                    });
            });
        },
    );
}

fn draw_chapter(
    ui: &mut egui::Ui,
    card: egui::Rect,
    index: usize,
    info: &BookInfo,
    lang: Language,
) {
    ui.painter().rect_filled(card, 4.0, PAPER);
    ui.painter().rect_stroke(
        card,
        4.0,
        Stroke::new(1.0_f32, PAPER_EDGE),
        egui::StrokeKind::Inside,
    );
    let inner = card.shrink2(Vec2::new(card.width() * 0.11, card.height() * 0.075));
    ui.scope_builder(
        UiBuilder::new().max_rect(inner).id_salt(("pub_chapter", index)),
        |ui| {
            ui.set_clip_rect(card.shrink(3.0));
            ui.vertical(|ui| {
                let (name, text) = &info.chapters[index];
                ui.label(
                    RichText::new(format!(
                        "{} {}",
                        t(lang, "Capítulo", "Chapter", "Capítulo"),
                        index + 1
                    ))
                    .size(9.5)
                    .strong()
                    .color(INK_MUTED),
                );
                ui.add_space(4.0);
                ui.label(
                    RichText::new(name)
                        .font(FontId::proportional((card.width() * 0.06).clamp(15.0, 24.0)))
                        .color(INK),
                );
                ui.add_space(10.0);
                ScrollArea::vertical()
                    .id_salt(("pub_chapter_scroll", index))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        for raw in text.lines() {
                            if raw.trim() == PAGE_BREAK {
                                ui.add_space(8.0);
                                let r = ui.available_rect_before_wrap();
                                ui.painter().circle_filled(
                                    egui::pos2(r.center().x, r.top()),
                                    2.0,
                                    INK_MUTED,
                                );
                                ui.add_space(12.0);
                                continue;
                            }
                            if let Some(line) = clean_line(raw) {
                                ui.add(
                                    egui::Label::new(
                                        RichText::new(line)
                                            .font(FontId::proportional(
                                                (card.width() * 0.034).clamp(10.0, 15.0),
                                            ))
                                            .color(INK),
                                    )
                                    .wrap(),
                                );
                                ui.add_space(7.0);
                            } else {
                                ui.add_space(5.0);
                            }
                        }
                        ui.add_space(12.0);
                    });
            });
        },
    );
}

fn draw_back_cover(
    ui: &mut egui::Ui,
    card: egui::Rect,
    info: &BookInfo,
    accent: Color32,
    lang: Language,
) {
    let top = Color32::from_rgb(24, 21, 32);
    let bottom = accent.gamma_multiply(0.55);
    ui.painter().rect_filled(card, 4.0, PAPER_EDGE);
    ui.scope_builder(
        UiBuilder::new().max_rect(card).id_salt("pub_back"),
        |ui| {
            ui.set_clip_rect(card.shrink(1.0));
            paint_gradient(ui.painter(), card.shrink(1.0), top, bottom);
            if let Some(tex) = &info.back_cover {
                paint_cover_image(ui.painter(), tex, card.shrink(1.0));
                ui.painter().rect_filled(
                    card.shrink(1.0),
                    0.0,
                    Color32::from_black_alpha(100),
                );
            }
            ui.painter().rect_stroke(
                card.shrink(12.0),
                2.0,
                Stroke::new(1.0_f32, Color32::from_white_alpha(70)),
                egui::StrokeKind::Inside,
            );

            let w = card.width() * 0.76;
            ui.horizontal(|ui| {
                ui.add_space((ui.available_width() - w) * 0.5);
                ui.vertical(|ui| {
                    ui.set_width(w);
                    ui.add_space(card.height() * 0.12);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new("FIN")
                                .size(12.0)
                                .strong()
                                .color(Color32::from_white_alpha(170)),
                        );
                        ui.add_space(16.0);
                        ui.label(
                            RichText::new(info.title)
                                .font(FontId::proportional(
                                    (card.width() * 0.055).clamp(15.0, 24.0),
                                ))
                                .color(Color32::WHITE),
                        );
                        if !info.tagline.is_empty() {
                            ui.add_space(6.0);
                            ui.label(
                                RichText::new(info.tagline)
                                    .size((card.width() * 0.03).clamp(9.0, 13.0))
                                    .italics()
                                    .color(Color32::from_white_alpha(200)),
                            );
                        }
                    });
                    ui.add_space(20.0);
                    if info.synopsis.is_empty() {
                        ui.vertical_centered(|ui| {
                            ui.label(
                                RichText::new(t(
                                    lang,
                                    "Agregá una sinopsis en el panel derecho.",
                                    "Add a synopsis in the right panel.",
                                    "Adicione uma sinopse no painel direito.",
                                ))
                                .size(11.0)
                                .italics()
                                .color(Color32::from_white_alpha(150)),
                            );
                        });
                    } else {
                        ui.add(
                            egui::Label::new(
                                RichText::new(info.synopsis)
                                    .font(FontId::proportional(
                                        (card.width() * 0.034).clamp(10.0, 14.0),
                                    ))
                                    .color(Color32::from_white_alpha(225)),
                            )
                            .wrap(),
                        );
                    }

                    ui.add_space(card.height() * 0.14);
                    ui.vertical_centered(|ui| {
                        if !info.author.is_empty() {
                            ui.label(
                                RichText::new(info.author)
                                    .size(12.0)
                                    .color(Color32::from_white_alpha(220)),
                            );
                            ui.add_space(6.0);
                        }
                        ui.label(
                            RichText::new("BABYLON · NOVEL STUDIO")
                                .size(8.5)
                                .color(Color32::from_white_alpha(150)),
                        );
                    });

                    // Código de barras decorativo.
                    ui.add_space(14.0);
                    ui.vertical_centered(|ui| {
                        let bar_w = (card.width() * 0.42).min(170.0);
                        let h = 34.0;
                        let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, h), Sense::hover());
                        ui.painter()
                            .rect_filled(rect.shrink(2.0), 2.0, Color32::from_white_alpha(235));
                        let mut x = rect.left() + 6.0;
                        let mut i = 0;
                        while x < rect.right() - 6.0 {
                            let w = if i % 3 == 0 { 2.4 } else { 1.2 };
                            ui.painter().rect_filled(
                                egui::Rect::from_min_size(
                                    egui::pos2(x, rect.top() + 5.0),
                                    Vec2::new(w, h - 10.0),
                                ),
                                0.0,
                                Color32::from_rgb(22, 20, 26),
                            );
                            x += w + if i % 2 == 0 { 2.6 } else { 1.6 };
                            i += 1;
                        }
                    });
                    ui.add_space(8.0);
                    ui.vertical_centered(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "ISBN 978-0-00-000000-{}",
                                (info.chapters.len() % 9) + 1
                            ))
                            .size(7.5)
                            .color(Color32::from_white_alpha(140)),
                        );
                    });
                });
            });
        },
    );
}
