#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(all(feature = "ai-assistant", not(target_arch = "wasm32")))]
mod ai;
mod ai_sidecar;
mod app;
mod assets;
mod cartography;
mod cartography_land;
mod cartography_render;
mod cartography_stamps;
mod channel;
mod document;
mod fonts;
mod i18n;
mod novel_format;
mod platform;
mod settings;
mod theme;
mod ui;
mod update;

pub const SPLASH_SIZE: [f32; 2] = [520.0, 320.0];
pub const NORMAL_SIZE: [f32; 2] = [1100.0, 760.0];

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result<()> {
    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_title(channel::APP_NAME)
        .with_inner_size(SPLASH_SIZE)
        .with_min_inner_size([640.0, 420.0])
        .with_transparent(true)
        .with_decorations(false);
    if let Some(icon) = assets::window_icon() {
        viewport = viewport.with_icon(icon);
    }
    let prefs = theme::Preferences::load();
    let options = eframe::NativeOptions {
        viewport,
        // Vsync por defecto (60 en un monitor de 60 Hz). Sin límite o 100+
        // requiere vsync apagado o un monitor de 120/144 Hz.
        vsync: prefs.frame_pace.uses_vsync(),
        ..Default::default()
    };

    eframe::run_native(
        channel::APP_NAME,
        options,
        Box::new(|cc| Ok(Box::new(app::NovelEditor::new(cc)))),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;

    console_error_panic_hook::set_once();
    let web_options = eframe::WebOptions::default();

    wasm_bindgen_futures::spawn_local(async {
        let document = web_sys::window()
            .and_then(|w| w.document())
            .expect("no window document");
        let canvas = document
            .get_element_by_id("babylon_canvas")
            .expect("missing #babylon_canvas")
            .dyn_into::<web_sys::HtmlCanvasElement>()
            .expect("element is not a canvas");

        let _ = eframe::WebRunner::new()
            .start(
                canvas,
                web_options,
                Box::new(|cc| Ok(Box::new(app::NovelEditor::new(cc)))),
            )
            .await;
    });
}