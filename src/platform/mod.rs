//! Diferencias de plataforma.
//!
//! Cada build (web, Android, escritorio) tiene su propio archivo con las
//! capacidades que le corresponden. El resto del código pregunta por estas
//! constantes en vez de repetir `cfg(target_arch = ...)` por todas partes.

#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_arch = "wasm32")]
pub use web::*;

#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "android")]
pub use android::*;

#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
mod desktop;
#[cfg(all(not(target_arch = "wasm32"), not(target_os = "android")))]
pub use desktop::*;
