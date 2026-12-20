//! Una sola ventana en Linux y macOS: como single.rs, pero con un socket local.
use eframe::egui::{self, ViewportCommand};
use std::ffi::OsStr;
use std::fs::{File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Ventana a la que avisar cuando llega un PDF.
pub static CTX: OnceLock<egui::Context> = OnceLock::new();

fn base() -> Option<PathBuf> {
    let dir = match std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()) {
        Some(d) => d,
        None => crate::theme::config_file("")?,
    };
    std::fs::create_dir_all(&dir).ok()?;
    // Las pruebas usan su propio nombre para no tocar el visor del usuario.
    Some(dir.join(std::env::var("VISOR_PIPE").unwrap_or("visorPdf".into())))
}

fn forward(paths: &[PathBuf]) -> bool {
    let Some(mut s) = base().and_then(|b| UnixStream::connect(b.with_extension("sock")).ok()) else { return false };
    let data = paths.iter().map(|p| p.as_os_str().as_bytes()).collect::<Vec<_>>().join(&0);
    s.write_all(&data).is_ok()
}

/// El cerrojo lo suelta el sistema aunque el visor muera; el socket no, y por eso se rehace.
fn create() -> Option<(File, UnixListener)> {
    let b = base()?;
    let lock = OpenOptions::new().create(true).truncate(false).write(true).open(b.with_extension("lock")).ok()?;
    lock.try_lock().ok()?;
    let sock = b.with_extension("sock");
    let _ = std::fs::remove_file(&sock);
    Some((lock, UnixListener::bind(sock).ok()?))
}

/// None: otra ventana se ha hecho cargo de los PDF y hay que salir.
pub fn start(paths: &[PathBuf]) -> Option<Receiver<PathBuf>> {
    let mut own = create();
    let t = Instant::now();
    // Al abrir varios PDF a la vez arrancan varios procesos: uno gana y el resto insiste.
    while own.is_none() && !paths.is_empty() && t.elapsed() < Duration::from_secs(5) {
        if forward(paths) { return None; }
        std::thread::sleep(Duration::from_millis(40));
        own = create();
    }
    let (tx, rx) = channel();
    #[cfg(target_os = "macos")]
    crate::mac::install(tx.clone());
    std::thread::spawn(move || {
        // Si la ventana principal se cierra, esta ocupa su lugar.
        let (_lock, l) = loop {
            if let Some(o) = own.take().or_else(create) { break o };
            std::thread::sleep(Duration::from_secs(2));
        };
        for s in l.incoming() {
            let Ok(s) = s else { std::thread::sleep(Duration::from_millis(20)); continue };
            let mut data = vec![];
            let _ = s.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = s.take(1 << 20).read_to_end(&mut data);
            let mut any = false;
            for p in data.split(|b| *b == 0).filter(|p| !p.is_empty()) {
                any = true;
                if tx.send(OsStr::from_bytes(p).into()).is_err() { return; }
            }
            if let (true, Some(c)) = (any, CTX.get()) {
                c.send_viewport_cmd(ViewportCommand::Minimized(false));
                c.send_viewport_cmd(ViewportCommand::Focus);
                c.request_repaint();
            }
        }
    });
    Some(rx)
}

/// Solo hace falta en Windows.
pub fn refresh_surface() {}
