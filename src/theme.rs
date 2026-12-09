//! Colores de la interfaz. Se guardan en `preferences.json` junto al ejecutable.

use crate::i18n::Language;
use eframe::egui::{self, Color32, Stroke};
use serde::{Deserialize, Serialize};
use std::{env, fs, path::PathBuf};

const PREFERENCES_FILE: &str = "preferences.json";

type Rgb = [u8; 3];

pub fn color([r, g, b]: Rgb) -> Color32 {
    Color32::from_rgb(r, g, b)
}

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Palette {
    pub background: Rgb,
    pub panel: Rgb,
    pub tab_bar: Rgb,
    pub editor: Rgb,
    pub card: Rgb,
    pub active: Rgb,
    pub border: Rgb,
    pub accent: Rgb,
    pub text: Rgb,
    pub muted: Rgb,
}

impl Default for Palette {
    fn default() -> Self {
        Self::BABYLON
    }
}

impl Palette {
    pub const DARK: Palette = Palette {
        background: [28, 26, 30],
        panel: [28, 26, 30],
        tab_bar: [22, 20, 24],
        editor: [38, 36, 40],
        card: [38, 36, 40],
        active: [44, 41, 49],
        border: [95, 90, 106],
        accent: [110, 90, 160],
        text: [235, 232, 240],
        muted: [165, 160, 172],
    };

    pub const MIDNIGHT: Palette = Palette {
        background: [14, 18, 30],
        panel: [18, 23, 38],
        tab_bar: [12, 15, 26],
        editor: [24, 30, 48],
        card: [24, 30, 48],
        active: [36, 46, 74],
        border: [70, 84, 125],
        accent: [64, 110, 190],
        text: [228, 234, 248],
        muted: [145, 158, 190],
    };

    pub const LIGHT: Palette = Palette {
        background: [236, 233, 228],
        panel: [246, 244, 240],
        tab_bar: [226, 222, 216],
        editor: [214, 210, 204],
        card: [250, 249, 246],
        active: [218, 211, 230],
        border: [170, 163, 178],
        accent: [170, 145, 220],
        text: [35, 32, 40],
        muted: [95, 88, 105],
    };

    /// Crema, oro viejo y lapislázuli pastel: pergamino de fantasía con aire
    /// babilónico. Es el tema por defecto.
    pub const BABYLON: Palette = Palette {
        background: [233, 219, 197],
        panel: [244, 234, 216],
        tab_bar: [237, 224, 204],
        editor: [224, 210, 189],
        card: [250, 245, 233],
        active: [224, 207, 179],
        border: [186, 156, 110],
        accent: [150, 163, 201],
        text: [74, 58, 43],
        muted: [133, 111, 86],
    };

    pub const PRESETS: [(&'static str, Palette); 4] = [
        ("Babilonia", Self::BABYLON),
        ("Oscuro", Self::DARK),
        ("Medianoche", Self::MIDNIGHT),
        ("Claro", Self::LIGHT),
    ];

    pub fn preset_name(lang: Language, index: usize) -> &'static str {
        match (lang, index) {
            (Language::Spanish, 0) => "Babilonia",
            (Language::Spanish, 1) => "Oscuro",
            (Language::Spanish, 2) => "Medianoche",
            (Language::Spanish, 3) => "Claro",

            (Language::English, 0) => "Babylon",
            (Language::English, 1) => "Dark",
            (Language::English, 2) => "Midnight",
            (Language::English, 3) => "Light",

            (Language::Portuguese, 0) => "Babilônia",
            (Language::Portuguese, 1) => "Escuro",
            (Language::Portuguese, 2) => "Meia-noite",
            (Language::Portuguese, 3) => "Claro",

            (_, _) => Self::PRESETS.get(index).map_or("Tema", |p| p.0),
        }
    }

    /// Aplica la paleta a los widgets de egui (botones, ventanas, textos…).
    pub fn apply(&self, ctx: &egui::Context) {
        let [r, g, b] = self.background.map(u32::from);
        let light = r * 299 + g * 587 + b * 114 > 128_000;
        let (theme, mut v) = if light {
            (egui::Theme::Light, egui::Visuals::light())
        } else {
            (egui::Theme::Dark, egui::Visuals::dark())
        };
        v.panel_fill = color(self.panel);
        v.window_fill = color(self.card);
        v.faint_bg_color = color(self.panel);
        v.extreme_bg_color = color(self.background);
        v.window_stroke = Stroke::new(1.0_f32, color(self.border));
        v.window_corner_radius = egui::CornerRadius::same(12);
        v.menu_corner_radius = egui::CornerRadius::same(10);
        v.selection.bg_fill = color(self.accent);
        v.selection.stroke.color = color(self.text);
        v.override_text_color = Some(color(self.text));

        // Bordes dorados suaves y esquinas redondeadas: aire de libro antiguo.
        let radius = egui::CornerRadius::same(7);
        let thin = Stroke::new(1.0_f32, color(self.border));
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.open,
            &mut v.widgets.noninteractive,
        ] {
            w.corner_radius = radius;
            w.bg_stroke = thin;
        }
        for w in [&mut v.widgets.inactive, &mut v.widgets.open] {
            w.weak_bg_fill = color(self.active);
            w.bg_fill = color(self.active);
        }
        for w in [
            &mut v.widgets.hovered,
            &mut v.widgets.active,
        ] {
            w.corner_radius = radius;
            w.bg_stroke = Stroke::new(1.0_f32, color(self.border));
        }
        v.widgets.hovered.weak_bg_fill = color(self.accent);
        v.widgets.hovered.bg_fill = color(self.accent);
        v.widgets.active.weak_bg_fill = color(self.border);
        ctx.set_theme(theme);
        ctx.set_visuals(v);
    }

    pub fn load() -> Self {
        Preferences::load().palette
    }

    /// Guarda solo la paleta, conservando el resto de `preferences.json`.
    pub fn save(&self) -> std::io::Result<()> {
        let mut prefs = Preferences::load();
        prefs.palette = *self;
        prefs.save()
    }
}

fn default_true() -> bool {
    true
}

/// Ritmo de fotogramas. El objetivo en cualquier PC es 60 estables.
/// 100+ fps solo es posible con `Uncapped` (vsync apagado) o un monitor de 120/144 Hz.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FramePace {
    /// Vsync encendido. En un monitor de 60 Hz el techo es 60.
    #[default]
    Vsync,
    /// Tope de 60 fps (vsync apagado al iniciar).
    Cap60,
    /// Tope de 120 fps (vsync apagado al iniciar).
    Cap120,
    /// Sin tope y vsync apagado. Puede haber tearing y más uso de GPU.
    Uncapped,
}

impl FramePace {
    pub const ALL: [Self; 4] = [Self::Vsync, Self::Cap60, Self::Cap120, Self::Uncapped];

    /// Si al arrancar hay que pedir vsync al compositor.
    pub fn uses_vsync(self) -> bool {
        matches!(self, Self::Vsync)
    }
}

/// Preferencias persistentes: paleta, idioma y aviso de actualizaciones.
/// El `flatten` de la paleta mantiene compatibilidad con el JSON anterior.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Preferences {
    #[serde(flatten)]
    pub palette: Palette,
    #[serde(default)]
    pub language: Language,
    #[serde(default = "default_true")]
    pub check_updates: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignored_update: Option<String>,
    #[serde(default)]
    pub show_fps: bool,
    #[serde(default)]
    pub frame_pace: FramePace,
    /// Colapsa las líneas vacías entre párrafos (activado por defecto).
    #[serde(default = "default_true")]
    pub collapse_blank_lines: bool,
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            palette: Palette::default(),
            language: Language::default(),
            check_updates: true,
            ignored_update: None,
            show_fps: false,
            frame_pace: FramePace::Vsync,
            collapse_blank_lines: true,
        }
    }
}

impl Preferences {
    fn path() -> PathBuf {
        env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|d| d.join(PREFERENCES_FILE)))
            .unwrap_or_else(|| PathBuf::from(PREFERENCES_FILE))
    }

    pub fn load() -> Self {
        let Ok(s) = fs::read_to_string(Self::path()) else {
            return Self::default();
        };
        serde_json::from_str(&s).unwrap_or_else(|_| {
            serde_json::from_str::<Palette>(&s)
                .map(|palette| Self {
                    palette,
                    ..Self::default()
                })
                .unwrap_or_default()
        })
    }

    pub fn save(&self) -> std::io::Result<()> {
        fs::write(Self::path(), serde_json::to_string_pretty(self)?)
    }
}