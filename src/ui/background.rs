//! Fondo personalizado de la app: imagen, GIF o video animado.
//!
//! Se pinta dentro de `LayerId::background()`, la misma capa donde egui crea
//! los paneles, pero antes que ellos en el mismo frame. Así queda siempre
//! detrás de toda la interfaz (los paneles se dibujan encima con su relleno
//! semitransparente) y nunca por encima.
//!
//! Los videos (WebM/MP4) se decodifican con `ffmpeg` a fotogramas JPEG en
//! memoria: poco peso y animación fluida sin depender de un decoder nativo.

use crate::{settings::ViewSettings, theme::BgFit};
use eframe::egui::{
    self, Color32, ColorImage, Context, Id, Rect, TextureHandle, TextureOptions, Vec2,
};
use std::sync::Arc;

/// Máximo de píxeles por lado para imágenes fijas.
const MAX_SIDE: u32 = 2560;
/// Lado máximo de los fotogramas de GIF (se guardan comprimidos).
const GIF_MAX_SIDE: u32 = 1280;
/// Lado máximo de los fotogramas de video.
const VIDEO_MAX_SIDE: u32 = 960;
/// Fotogramas por segundo de los videos (suficiente para un fondo).
const VIDEO_FPS: u32 = 12;
/// Segundos de video que se cargan como máximo.
const VIDEO_SECS: u32 = 12;
/// Tope de fotogramas animados.
const MAX_FRAMES: usize = 180;

/// Un fotograma: listo en RGBA o comprimido en JPEG para ahorrar memoria.
#[derive(Clone)]
enum Frame {
    Rgba(ColorImage),
    Jpeg(Arc<Vec<u8>>),
}

impl Frame {
    fn decode(&self) -> Option<ColorImage> {
        match self {
            Frame::Rgba(img) => Some(img.clone()),
            Frame::Jpeg(bytes) => {
                let img = image::load_from_memory(bytes).ok()?.to_rgba8();
                Some(ColorImage::from_rgba_unmultiplied(
                    [img.width() as usize, img.height() as usize],
                    img.as_raw(),
                ))
            }
        }
    }
}

/// Fondo cargado. Se guarda detrás de un `Arc` para que leerlo cada frame no
/// copie los fotogramas.
#[derive(Clone)]
struct Media {
    key: String,
    size: [usize; 2],
    frames: Arc<Vec<Frame>>,
    delays: Arc<Vec<f32>>,
    texture: TextureHandle,
}

/// Estado de reproducción (barato de copiar).
#[derive(Clone, Copy, Default)]
struct Playback {
    index: usize,
    elapsed: f32,
    last_time: f64,
}

fn media_id() -> Id {
    Id::new("app_background_media")
}

fn playback_id() -> Id {
    Id::new("app_background_playback")
}

fn file_key(path: &str) -> String {
    let modified = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis())
        .unwrap_or(0);
    format!("{path}|{modified}")
}

fn to_color(img: &image::RgbaImage) -> ColorImage {
    ColorImage::from_rgba_unmultiplied(
        [img.width() as usize, img.height() as usize],
        img.as_raw(),
    )
}

/// Reduce la imagen si excede `max_side`, conservando la proporción.
fn fit_size(img: image::RgbaImage, max_side: u32) -> image::RgbaImage {
    let (w, h) = (img.width(), img.height());
    let longest = w.max(h);
    if longest <= max_side {
        return img;
    }
    let k = max_side as f32 / longest as f32;
    let nw = (w as f32 * k).round().max(1.0) as u32;
    let nh = (h as f32 * k).round().max(1.0) as u32;
    image::imageops::resize(&img, nw, nh, image::imageops::FilterType::Triangle)
}

/// Comprime un fotograma en JPEG (sin alfa: el fondo no la necesita).
fn to_jpeg(img: &ColorImage) -> Option<Vec<u8>> {
    let (w, h) = (img.size[0] as u32, img.size[1] as u32);
    if w == 0 || h == 0 {
        return None;
    }
    let rgba = image::RgbaImage::from_raw(w, h, img.as_raw().to_vec())?;
    let rgb = image::DynamicImage::ImageRgba8(rgba).to_rgb8();
    let mut out = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88);
    enc.encode_image(&image::DynamicImage::ImageRgb8(rgb)).ok()?;
    Some(out)
}

fn gif_frames(bytes: &[u8]) -> Option<(Vec<Frame>, Vec<f32>)> {
    use image::AnimationDecoder;
    let decoder = image::codecs::gif::GifDecoder::new(std::io::Cursor::new(bytes)).ok()?;
    let decoded: Vec<image::Frame> = decoder.into_frames().collect::<Result<_, _>>().ok()?;
    let mut frames = Vec::new();
    let mut delays = Vec::new();
    for frame in decoded.into_iter().take(MAX_FRAMES) {
        let (num, den) = frame.delay().numer_denom_ms();
        let secs = if den == 0 {
            0.1
        } else {
            (num as f32 / den as f32 / 1000.0).clamp(0.02, 2.0)
        };
        let buffer = fit_size(frame.into_buffer(), GIF_MAX_SIDE);
        let color = to_color(&buffer);
        let stored = match to_jpeg(&color) {
            Some(jpeg) => Frame::Jpeg(Arc::new(jpeg)),
            None => Frame::Rgba(color),
        };
        frames.push(stored);
        delays.push(secs);
    }
    if frames.is_empty() {
        None
    } else {
        Some((frames, delays))
    }
}

fn still_frame(bytes: &[u8]) -> Option<(Vec<Frame>, Vec<f32>)> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = fit_size(img.to_rgba8(), MAX_SIDE);
    Some((vec![Frame::Rgba(to_color(&rgba))], vec![0.0]))
}

fn is_video(path: &str) -> bool {
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    matches!(ext.as_str(), "webm" | "mp4" | "m4v" | "mkv" | "mov" | "avi")
}

/// Decodifica un WebM/MP4 con `ffmpeg` (concatenando JPEG en la salida).
#[cfg(not(target_arch = "wasm32"))]
fn video_frames(path: &str) -> Option<(Vec<Frame>, Vec<f32>)> {
    use std::process::{Command, Stdio};
    let filter = format!(
        "fps={VIDEO_FPS},scale='min({VIDEO_MAX_SIDE},iw)':-2"
    );
    let out = Command::new("ffmpeg")
        .arg("-v")
        .arg("error")
        .arg("-i")
        .arg(path)
        .arg("-an")
        .arg("-t")
        .arg(VIDEO_SECS.to_string())
        .arg("-vf")
        .arg(&filter)
        .arg("-frames:v")
        .arg((VIDEO_FPS * VIDEO_SECS).min(MAX_FRAMES as u32).to_string())
        .arg("-f")
        .arg("mjpeg")
        .arg("-q:v")
        .arg("4")
        .arg("-")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() || out.stdout.is_empty() {
        return None;
    }
    let frames: Vec<Frame> = split_jpeg(&out.stdout)
        .into_iter()
        .take(MAX_FRAMES)
        .map(|j| Frame::Jpeg(Arc::new(j)))
        .collect();
    if frames.is_empty() {
        return None;
    }
    let delay = 1.0 / VIDEO_FPS as f32;
    let delays = vec![delay; frames.len()];
    Some((frames, delays))
}

#[cfg(target_arch = "wasm32")]
fn video_frames(_path: &str) -> Option<(Vec<Frame>, Vec<f32>)> {
    None
}

/// Separa los JPEG que ffmpeg escribe uno tras otro en stdout.
fn split_jpeg(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] == 0xFF && bytes[i + 1] == 0xD8 {
            let start = i;
            let mut j = i + 2;
            while j + 1 < bytes.len() {
                if bytes[j] == 0xFF && bytes[j + 1] == 0xD9 {
                    out.push(bytes[start..j + 2].to_vec());
                    i = j + 2;
                    break;
                }
                j += 1;
            }
            if j + 1 >= bytes.len() {
                break;
            }
        } else {
            i += 1;
        }
    }
    out
}

fn decode_media(path: &str) -> Option<(Vec<Frame>, Vec<f32>)> {
    if is_video(path) {
        return video_frames(path);
    }
    let bytes = std::fs::read(path).ok()?;
    let ext = std::path::Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if ext == "gif" {
        gif_frames(&bytes)
    } else {
        still_frame(&bytes)
    }
}

fn media_for(ctx: &Context, path: &str) -> Option<Media> {
    let key = file_key(path);
    if let Some(media) = ctx.data(|d| d.get_temp::<Media>(media_id())) {
        if media.key == key {
            return Some(media);
        }
    }
    let (frames, delays) = decode_media(path)?;
    let first = frames.first()?.decode()?;
    let size = first.size;
    let texture = ctx.load_texture("app_background_tex", first, TextureOptions::LINEAR);
    let media = Media {
        key,
        size,
        frames: Arc::new(frames),
        delays: Arc::new(delays),
        texture,
    };
    ctx.data_mut(|d| d.insert_temp(media_id(), media.clone()));
    ctx.data_mut(|d| d.remove_temp::<Playback>(playback_id()));
    Some(media)
}

fn dest_rect(screen: Rect, size: [usize; 2], fit: BgFit) -> Rect {
    let iw = size[0] as f32;
    let ih = size[1] as f32;
    if iw <= 0.0 || ih <= 0.0 {
        return screen;
    }
    let (sx, sy) = match fit {
        BgFit::Stretch => (screen.width() / iw, screen.height() / ih),
        BgFit::Contain => {
            let s = (screen.width() / iw).min(screen.height() / ih);
            (s, s)
        }
        BgFit::Cover => {
            let s = (screen.width() / iw).max(screen.height() / ih);
            (s, s)
        }
    };
    Rect::from_center_size(screen.center(), Vec2::new(iw * sx, ih * sy))
}

/// Pinta el fondo del frame actual. No hace nada si no hay archivo elegido.
pub fn show(ctx: &Context, view: &ViewSettings) {
    let Some(path) = view.background.path.as_deref() else {
        return;
    };
    let Some(mut media) = media_for(ctx, path) else {
        return;
    };

    let now = ctx.input(|i| i.time);
    let count = media.frames.len().max(1);
    let mut play = ctx
        .data(|d| d.get_temp::<Playback>(playback_id()))
        .unwrap_or(Playback {
            index: 0,
            elapsed: 0.0,
            last_time: now,
        });

    if count > 1 {
        let delay = media.delays.get(play.index).copied().unwrap_or(0.1).max(0.02);
        let dt = (now - play.last_time).clamp(0.0, 0.5) as f32;
        play.elapsed += dt;
        if play.elapsed >= delay {
            while play.elapsed >= delay {
                play.elapsed -= delay;
                play.index = (play.index + 1) % count;
            }
            if let Some(img) = media.frames[play.index].decode() {
                media.texture.set(img, TextureOptions::LINEAR);
            }
        }
        play.last_time = now;
        ctx.data_mut(|d| d.insert_temp(playback_id(), play));
        ctx.request_repaint_after(std::time::Duration::from_secs_f32(delay));
    } else if play.index != 0 {
        play.index = 0;
        play.last_time = now;
        ctx.data_mut(|d| d.insert_temp(playback_id(), play));
    }

    let screen = ctx.screen_rect();
    // La misma capa que usan los paneles (`LayerId::background()`), pero
    // agregada antes que ellos en este frame: el fondo queda debajo y los
    // paneles lo tapan con su relleno (semitransparente si hay opacidad).
    let painter = ctx
        .layer_painter(egui::LayerId::background())
        .with_clip_rect(screen);
    let dest = dest_rect(screen, media.size, view.background.fit);
    painter.image(
        media.texture.id(),
        dest,
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        Color32::WHITE,
    );
}

/// Abre el selector de archivo y devuelve la ruta elegida.
#[cfg(not(target_arch = "wasm32"))]
pub fn pick_file() -> Option<String> {
    rfd::FileDialog::new()
        .add_filter(
            "Imagen, GIF o video",
            &[
                "png", "jpg", "jpeg", "webp", "gif", "apng", "webm", "mp4", "m4v", "mkv", "mov",
            ],
        )
        .pick_file()
        .map(|p| p.to_string_lossy().into_owned())
}
