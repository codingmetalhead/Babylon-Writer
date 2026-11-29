//! Canal de compilación: oficial o de pruebas.
//!
//! Las builds oficiales y las de pruebas comparten el mismo código. El canal se
//! elige al compilar con `--features dev-channel`; las builds oficiales no
//! activan esa feature. Por eso, lo que pruebes en "Babylon Dev" se promueve a
//! oficial simplemente recompilando sin el canal dev: no hay que tocar código.

/// `true` si esta build es la de pruebas.
pub const IS_DEV: bool = cfg!(feature = "dev-channel");

/// Nombre visible de la aplicación.
pub const APP_NAME: &'static str = if IS_DEV { "Babylon Dev" } else { "Babylon" };

/// Carpeta en %LOCALAPPDATA% que usa el instalador para sus datos.
pub const DATA_DIR: &'static str = if IS_DEV { "BabylonDev" } else { "Babylon" };

/// Marca que se añade a algunos textos para distinguir la build de pruebas.
pub const BADGE: &'static str = if IS_DEV { " · DEV" } else { "" };
