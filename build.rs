// Copia pdfium.dll junto al ejecutable e incrusta el icono.
use std::{env, fs, path::PathBuf};
fn main() {
    println!("cargo:rerun-if-changed=vendor/pdfium.dll");
    // OUT_DIR = target/<perfil>/build/.../out
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let build = out.ancestors().find(|p| p.file_name().is_some_and(|n| n == "build")).expect("OUT_DIR inesperado");
    let dst = build.with_file_name("pdfium.dll");
    let len = |p: &std::path::Path| fs::metadata(p).map(|m| m.len()).ok();
    if len(&dst) != len("vendor/pdfium.dll".as_ref()) {
        fs::copy("vendor/pdfium.dll", &dst).expect("no se pudo copiar pdfium.dll");
    }
    println!("cargo:rerun-if-changed=assets/icono.ico");
    winresource::WindowsResource::new().set_icon("assets/icono.ico").set("FileDescription", "visorPdf").set("ProductName", "visorPdf").compile().expect("no se pudo incrustar el icono");
}
