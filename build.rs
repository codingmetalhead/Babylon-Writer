//! En Windows pone `source/babylon.ico` como icono del .exe.

fn main() {
    const ICON: &str = "source/babylon.ico";
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=source");

    let windows = std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows");
    if windows && std::path::Path::new(ICON).is_file() {
        let mut res = winresource::WindowsResource::new();
        res.set_icon(ICON);
        if let Err(e) = res.compile() {
            println!("cargo:warning=No se pudo incrustar el icono: {e}");
        }
    }
}
