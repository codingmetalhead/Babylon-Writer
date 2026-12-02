use eframe::egui::{self, FontData, FontDefinitions, FontFamily};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::Arc,
};

/// Busca la carpeta `fonts` en el directorio actual o junto al .exe.
fn find_fonts_dir() -> Option<PathBuf> {
    let mut candidates = vec![PathBuf::from("fonts")];
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("fonts"));
        }
    }
    candidates.into_iter().find(|p| p.is_dir())
}

fn is_font_file(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_lowercase())
            .as_deref(),
        Some("ttf") | Some("otf")
    )
}

/// Registra todas las fuentes de `./fonts` (cada una como su propia familia)
/// y devuelve sus nombres para el selector del menú.
pub fn setup_fonts(ctx: &egui::Context) -> Vec<String> {
    let mut fonts = FontDefinitions::default();

    // Fallback CJK del sistema (Windows) para que los caracteres japoneses se vean
    // aunque la fuente elegida no los tenga.
    let system_cjk = [
        r"C:\Windows\Fonts\YuGothM.ttc",
        r"C:\Windows\Fonts\meiryo.ttc",
        r"C:\Windows\Fonts\msgothic.ttc",
    ];
    for path in system_cjk {
        if let Ok(bytes) = fs::read(path) {
            fonts.font_data.insert(
                "system_cjk".to_owned(),
                Arc::new(FontData::from_owned(bytes)),
            );
            fonts
                .families
                .get_mut(&FontFamily::Proportional)
                .unwrap()
                .push("system_cjk".to_owned());
            break;
        }
    }

    let fallback = fonts.families[&FontFamily::Proportional].clone();
    let mut names = Vec::new();

    if let Some(dir) = find_fonts_dir() {
        let mut files: Vec<PathBuf> = fs::read_dir(dir)
            .map(|rd| rd.filter_map(|e| e.ok()).map(|e| e.path()).collect())
            .unwrap_or_default();
        files.sort();

        for path in files {
            if !is_font_file(&path) {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
                continue;
            };
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };

            fonts
                .font_data
                .insert(stem.to_owned(), Arc::new(FontData::from_owned(bytes)));

            let mut chain = vec![stem.to_owned()];
            chain.extend(fallback.iter().cloned());
            fonts.families.insert(FontFamily::Name(stem.into()), chain);
            names.push(stem.to_owned());
        }
    }

    // Iconos vectoriales Remix Icon como último recurso de la familia. El texto
    // normal conserva prioridad; los glifos de icono caen aquí.
    fonts.font_data.insert(
        "remix_icons".to_owned(),
        Arc::new(FontData::from_owned(egui_remixicon::FONT.to_vec())),
    );
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        if let Some(chain) = fonts.families.get_mut(&family) {
            chain.push("remix_icons".to_owned());
        }
    }

    ctx.set_fonts(fonts);
    names
}
