// Copia PDFium junto al ejecutable e incrusta el icono.
use std::{env, fs, path::PathBuf};
fn main() {
    let os = env::var("CARGO_CFG_TARGET_OS").unwrap();
    let lib = match os.as_str() { "windows" => "pdfium.dll", "macos" => "libpdfium.dylib", _ => "libpdfium.so" };
    let src = format!("vendor/{lib}");
    println!("cargo:rerun-if-changed={src}");
    // OUT_DIR = target/<perfil>/build/.../out
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let build = out.ancestors().find(|p| p.file_name().is_some_and(|n| n == "build")).expect("OUT_DIR inesperado");
    let dst = build.with_file_name(lib);
    let len = |p: &std::path::Path| fs::metadata(p).map(|m| m.len()).ok();
    if len(&dst) != len(src.as_ref()) {
        fs::copy(&src, &dst).unwrap_or_else(|e| panic!("no se pudo copiar {src} (en Linux y macOS: sh vendor/get-pdfium.sh): {e}"));
    }
    if os != "windows" { return; }
    println!("cargo:rerun-if-changed=assets/icono.ico");
    winresource::WindowsResource::new().set_icon("assets/icono.ico").set("FileDescription", "visorPdf").set("ProductName", "visorPdf").compile().expect("no se pudo incrustar el icono");
}
