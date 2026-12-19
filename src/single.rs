//! Una sola ventana: si ya hay un visor abierto, se le pasan los PDF para que
//! los abra como pestañas en vez de abrir otra ventana.
use eframe::egui;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::mem::ManuallyDrop;
use std::os::windows::io::{FromRawHandle, RawHandle};
use std::path::PathBuf;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::mpsc::{channel, Receiver};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{HWND, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND};
use windows_sys::Win32::System::Pipes::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

/// Ventana a la que avisar cuando llega un PDF.
pub static CTX: OnceLock<egui::Context> = OnceLock::new();
pub static HWND_MAIN: AtomicIsize = AtomicIsize::new(0);

fn pipe_name() -> String {
    // Las pruebas usan su propio nombre para no tocar el visor del usuario.
    let who = std::env::var("VISOR_PIPE").or_else(|_| std::env::var("USERNAME")).unwrap_or_default();
    format!(r"\\.\pipe\visorPdf-{who}")
}

fn forward(paths: &[PathBuf]) -> bool {
    let Ok(mut f) = OpenOptions::new().write(true).open(pipe_name()) else { return false };
    let text: String = paths.iter().map(|p| format!("{}\n", p.display())).collect();
    unsafe { AllowSetForegroundWindow(u32::MAX) };
    f.write_all(text.as_bytes()).and_then(|_| f.sync_all()).is_ok()
}

fn create() -> Option<usize> {
    let name: Vec<u16> = pipe_name().encode_utf16().chain([0]).collect();
    let h = unsafe { CreateNamedPipeW(name.as_ptr(), PIPE_ACCESS_INBOUND | FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS, 1, 0, 65536, 0, null()) };
    (h != INVALID_HANDLE_VALUE).then_some(h as usize)
}

/// None: otra ventana se ha hecho cargo de los PDF y hay que salir.
pub fn start(paths: &[PathBuf]) -> Option<Receiver<PathBuf>> {
    let mut pipe = create();
    let t = Instant::now();
    // Al abrir varios PDF a la vez arrancan varios procesos: uno gana y el resto insiste.
    while pipe.is_none() && !paths.is_empty() && t.elapsed() < Duration::from_secs(5) {
        if forward(paths) { return None; }
        std::thread::sleep(Duration::from_millis(40));
        pipe = create();
    }
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        // Si la ventana principal se cierra, esta ocupa su lugar.
        let h = loop {
            if let Some(h) = pipe.take().or_else(create) { break h };
            std::thread::sleep(Duration::from_secs(2));
        };
        loop {
            let mut text = vec![];
            unsafe {
                ConnectNamedPipe(h as _, null_mut());
                let f = ManuallyDrop::new(File::from_raw_handle(h as RawHandle));
                let _ = (&*f).take(1 << 20).read_to_end(&mut text);
                DisconnectNamedPipe(h as _);
            }
            let mut any = false;
            for l in String::from_utf8_lossy(&text).lines().filter(|l| !l.is_empty()) {
                any = true;
                if tx.send(l.into()).is_err() { return; }
            }
            if !any { std::thread::sleep(Duration::from_millis(20)); continue; }
            let w = HWND_MAIN.load(Ordering::Relaxed) as HWND;
            if !w.is_null() {
                unsafe {
                    if IsIconic(w) != 0 { ShowWindow(w, SW_RESTORE); }
                    SetForegroundWindow(w);
                }
            }
            if let Some(c) = CTX.get() { c.request_repaint(); }
        }
    });
    Some(rx)
}

/// Al salir de pantalla completa el controlador grafico puede quedarse con la
/// superficie antigua (franja negra arriba). Un cambio de tamaño real de 1 px,
/// ida y vuelta, le obliga a rehacerla.
pub fn refresh_surface() {
    std::thread::spawn(|| unsafe {
        let w = HWND_MAIN.load(Ordering::Relaxed) as HWND;
        let rect = || { let mut r = std::mem::zeroed(); GetWindowRect(w, &mut r); (r.right - r.left, r.bottom - r.top) };
        let size = |x, y| {
            SetWindowPos(w, null_mut(), 0, 0, x, y, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
            if let Some(c) = CTX.get() { c.request_repaint(); }
        };
        std::thread::sleep(Duration::from_millis(150));
        let (x, y) = rect();
        size(x, y - 1);
        std::thread::sleep(Duration::from_millis(80));
        // Si entretanto ha cambiado (otra vez pantalla completa...), no tocar.
        if rect() == (x, y - 1) { size(x, y); }
    });
}
