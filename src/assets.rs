//! Imágenes de la aplicación: icono y banner.

use eframe::egui::{ColorImage, IconData};
use std::{env, fs, path::PathBuf};

/// El banner va incluido dentro del ejecutable.
const BANNER: &[u8] = include_bytes!("../source/babylon-banner.png");

/// El icono de ventana también va embebido; si falla la lectura, se busca en disco.
const ICON: &[u8] = include_bytes!("../source/babylon.ico");

/// Ancho máximo de textura: algunas GPU no admiten imágenes más grandes.
const BANNER_MAX_WIDTH: u32 = 1600;

/// Busca `source/babylon.ico` en el directorio actual o junto al .exe (recurso de respaldo).
fn find_icon() -> Option<PathBuf> {
    let mut candidates = vec![PathBuf::from("source/babylon.ico")];
    if let Some(dir) = env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(PathBuf::from))
    {
        candidates.push(dir.join("source/babylon.ico"));
        candidates.push(dir.join("babylon.ico"));
    }
    candidates.into_iter().find(|p| p.is_file())
}

fn icon_from_bytes(bytes: &[u8]) -> Option<IconData> {
    let rgba = image::load_from_memory_with_format(bytes, image::ImageFormat::Ico)
        .ok()?
        .into_rgba8();
    let (width, height) = rgba.dimensions();
    Some(IconData {
        rgba: rgba.into_raw(),
        width,
        height,
    })
}

/// Icono de la ventana y la barra de tareas. `None` si no se puede leer ninguno.
pub fn window_icon() -> Option<IconData> {
    if let Some(icon) = icon_from_bytes(ICON) {
        return Some(icon);
    }
    let bytes = fs::read(find_icon()?).ok()?;
    icon_from_bytes(&bytes)
}

pub fn banner() -> Option<ColorImage> {
    let mut img = image::load_from_memory_with_format(BANNER, image::ImageFormat::Png).ok()?;
    if img.width() > BANNER_MAX_WIDTH {
        img = img.resize(
            BANNER_MAX_WIDTH,
            u32::MAX / 2,
            image::imageops::FilterType::Triangle,
        );
    }
    let rgba = img.into_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}
