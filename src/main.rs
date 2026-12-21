#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod app;
mod cursor;
mod doc;
mod engine;
mod ffi;
#[cfg(target_os = "macos")]
mod mac;
mod marks;
#[cfg_attr(not(windows), path = "print_unix.rs")]
mod print;
#[cfg_attr(not(windows), path = "single_unix.rs")]
mod single;
mod theme;
#[cfg(feature = "uitest")]
mod script;

use eframe::egui;

/// Icono de la ventana. El del .exe lo incrusta build.rs desde assets/icono.ico.
fn icon() -> egui::IconData {
    eframe::icon_data::from_png_bytes(include_bytes!("../assets/icono.png")).expect("assets/icono.png")
}

/// Espera al siguiente refresco de la pantalla. Sustituye al vsync de OpenGL: con
/// algunos controladores ese espera dando vueltas y gasta un nucleo entero.
#[cfg(windows)]
pub fn wait_screen() {
    let t = std::time::Instant::now();
    let ok = unsafe { windows_sys::Win32::Graphics::Dwm::DwmFlush() } == 0;
    // Si Windows no puede esperar, al menos no redibujar sin freno.
    if !ok { std::thread::sleep(std::time::Duration::from_millis(15).saturating_sub(t.elapsed())); }
}

/// En Linux y macOS espera el propio vsync de OpenGL.
#[cfg(not(windows))]
pub fn wait_screen() {}

fn main() -> eframe::Result {
    let paths: Vec<_> = std::env::args_os().skip(1).map(std::path::PathBuf::from).map(|p| std::path::absolute(&p).unwrap_or(p)).collect();
    let Some(incoming) = single::start(&paths) else { return Ok(()) };
    let viewport = egui::ViewportBuilder::default()
        .with_title("visorPdf")
        .with_app_id("visorpdf")
        .with_icon(icon())
        .with_inner_size([1280.0, 860.0])
        .with_min_inner_size([480.0, 320.0])
        .with_drag_and_drop(true);
    eframe::run_native("visorPdf", eframe::NativeOptions { viewport, vsync: cfg!(not(windows)), ..Default::default() }, Box::new(move |cc| Ok(Box::new(app::App::new(cc, paths, incoming)))))
}
