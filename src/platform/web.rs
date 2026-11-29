//! Build web: sin ventanas flotantes nativas ni actualizaciones de escritorio.

/// Los paneles workbench/formato solo se acoplan a los lados en la web.
pub const FLOATING_PANELS: bool = false;
/// La web no comprueba actualizaciones del ejecutable de Windows.
pub const DESKTOP_UPDATES: bool = false;
