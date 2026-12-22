//! Hilo del motor: pdfium no es multihilo, asi que todo pasa por aqui y la
//! interfaz nunca se queda esperando.
use crate::doc::*;
use eframe::egui::{self, Color32, ColorImage, Pos2, Vec2};
use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Condvar, Mutex};
use std::time::SystemTime;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Full, Patch, Thumb }

#[derive(Clone, PartialEq, Debug)]
pub enum Want {
    Image { kind: Kind, page: usize, full: [i32; 2], region: [i32; 4], rot: u8, annots: bool, version: u64 },
    Text(usize),
}

pub enum Cmd {
    Open { path: PathBuf, password: Option<String> },
    /// Vuelve a leer el archivo del disco. Con cambios sin guardar, solo si `force`.
    Reload { force: bool },
    Copy((usize, usize), (usize, usize)),
    Search { id: u64, query: String },
    Goto { page: usize, x: Option<f32>, y: Option<f32> },
    Highlight(Vec<(usize, usize, usize)>, Mark),
    Ink(Stroke),
    Text(TextBox),
    Erase(usize, Pos2, Erase),
    Undo,
    Redo,
    Save { path: PathBuf, force: bool },
    Print(crate::print::Job),
}

pub struct Opened { pub path: PathBuf, pub sizes: Vec<Vec2>, pub outline: Vec<OutlineItem>, pub title: String, pub props: Vec<(&'static str, String)> }

pub enum Reply {
    Opened(Opened),
    Reloaded(Opened),
    ReloadConflict,
    NeedPassword { path: PathBuf, retry: bool },
    OpenFailed(String),
    Image { want: Want, img: ColorImage },
    Text(usize, Arc<PageText>),
    Copied(String),
    Found { id: u64, hits: Vec<(usize, usize, usize)> },
    Goto { page: usize, at: Option<Pos2> },
    State { changed: Vec<(usize, u64)>, dirty: bool, undo: bool, redo: bool },
    Saved(PathBuf),
    SaveConflict,
    SaveFailed(String),
    Error(String),
    #[cfg_attr(not(windows), allow(dead_code))]
    Info(String),
}

#[derive(Default)]
struct Queue { cmds: VecDeque<Cmd>, wants: Vec<Want>, busy: Option<Want>, quit: bool }

pub struct Engine { q: Arc<(Mutex<Queue>, Condvar)>, pub rx: Receiver<Reply> }

/// Cada pestaña tiene su hilo, pero pdfium solo admite uno a la vez.
static PDFIUM: Mutex<()> = Mutex::new(());

impl Drop for Engine {
    /// El hilo termina lo que tenga encargado (guardar, imprimir) y sale.
    fn drop(&mut self) {
        self.q.0.lock().unwrap().quit = true;
        self.q.1.notify_one();
    }
}

impl Engine {
    pub fn new(ctx: egui::Context) -> Engine {
        let q: Arc<(Mutex<Queue>, Condvar)> = Default::default();
        let (tx, rx) = channel();
        let q2 = q.clone();
        std::thread::spawn(move || Worker { doc: None, stamp: None, path: PathBuf::new(), tx, ctx }.run(&q2));
        Engine { q, rx }
    }
    pub fn send(&self, c: Cmd) {
        let mut q = self.q.0.lock().unwrap();
        // Una busqueda nueva deja sin sentido las anteriores.
        if matches!(c, Cmd::Search { .. }) { q.cmds.retain(|c| !matches!(c, Cmd::Search { .. })); }
        q.cmds.push_back(c);
        self.q.1.notify_one();
    }
    /// Sustituye la lista de trabajo pendiente (por prioridad).
    pub fn want(&self, mut w: Vec<Want>) {
        let mut q = self.q.0.lock().unwrap();
        if let Some(b) = &q.busy { w.retain(|x| x != b); }
        q.wants = w;
        self.q.1.notify_one();
    }
}

struct Worker { doc: Option<Doc>, stamp: Option<(u64, SystemTime)>, path: PathBuf, tx: Sender<Reply>, ctx: egui::Context }

fn stamp(p: &std::path::Path) -> Option<(u64, SystemTime)> {
    let m = std::fs::metadata(p).ok()?;
    Some((m.len(), m.modified().ok()?))
}

impl Worker {
    fn reply(&self, r: Reply) {
        let _ = self.tx.send(r);
        self.ctx.request_repaint();
    }

    fn run(mut self, q: &(Mutex<Queue>, Condvar)) {
        loop {
            let (cmd, want) = {
                let mut g = q.0.lock().unwrap();
                loop {
                    if let Some(c) = g.cmds.pop_front() { break (Some(c), None); }
                    if g.quit {
                        drop(g);
                        let _one = PDFIUM.lock().unwrap_or_else(|e| e.into_inner());
                        self.doc = None;
                        return;
                    }
                    if !g.wants.is_empty() {
                        let w = g.wants.remove(0);
                        g.busy = Some(w.clone());
                        break (None, Some(w));
                    }
                    g = q.1.wait(g).unwrap();
                }
            };
            let one = PDFIUM.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(c) = cmd { self.command(c); }
            if let Some(w) = want {
                self.want(w);
                drop(one);
                q.0.lock().unwrap().busy = None;
            }
        }
    }

    fn want(&mut self, w: Want) {
        let Some(d) = self.doc.as_mut() else { return };
        let r = match &w {
            Want::Text(p) => Reply::Text(*p, d.page_text(*p)),
            Want::Image { page, full, region, rot, annots, .. } => {
                // Una pagina ilegible se queda en blanco.
                let b = d.render(*page, *full, *region, *rot, *annots, false).unwrap_or_else(|_| vec![255; (region[2].max(1) * region[3].max(1) * 4) as usize]);
                let pixels = b.chunks_exact(4).map(|p| Color32::from_rgb(p[0], p[1], p[2])).collect();
                Reply::Image { img: ColorImage { size: [region[2].max(1) as usize, region[3].max(1) as usize], pixels }, want: w }
            }
        };
        self.reply(r);
    }

    fn state(&self, pages: Vec<usize>) {
        let Some(d) = &self.doc else { return };
        self.reply(Reply::State {
            changed: pages.into_iter().map(|p| (p, d.versions.get(&p).copied().unwrap_or(0))).collect(),
            dirty: d.dirty(), undo: d.can_undo(), redo: d.can_redo(),
        });
    }

    fn edit(&mut self, f: impl FnOnce(&mut Doc) -> Result<Vec<usize>, String>) {
        let Some(d) = self.doc.as_mut() else { return };
        match f(d) {
            Ok(p) => self.state(p),
            Err(e) => { self.reply(Reply::Error(format!("Error: {e}"))); self.state(vec![]); }
        }
    }

    fn open(&mut self, path: PathBuf, password: Option<String>) {
        let st = stamp(&path);
        let res = std::fs::read(&path)
            .map_err(|e| OpenError::Other(format!("Could not read the file: {e}")))
            .and_then(|b| Doc::open(b, password.as_deref()));
        match res {
            Ok(d) => { let o = self.loaded(d, path, st); self.reply(Reply::Opened(o)); }
            Err(OpenError::Password) => self.reply(Reply::NeedPassword { path, retry: password.is_some() }),
            Err(OpenError::Other(m)) => self.reply(Reply::OpenFailed(m)),
        }
    }

    /// Si no se puede leer (p. ej. a medio escribir), se queda el documento que habia.
    fn reload(&mut self, force: bool) {
        let Some(old) = &self.doc else { return };
        if old.dirty() && !force { return self.reply(Reply::ReloadConflict); }
        let password = old.password.as_ref().map(|p| p.to_string_lossy().into_owned());
        let st = stamp(&self.path);
        let res = std::fs::read(&self.path).map_err(|e| e.to_string()).and_then(|b| Doc::open(b, password.as_deref()).map_err(|e| match e {
            OpenError::Password => "the password has changed".into(),
            OpenError::Other(m) => m,
        }));
        match res {
            Ok(d) if d.sizes.is_empty() => self.reply(Reply::Error("Could not reload: this PDF has no pages".into())),
            Ok(d) => { let o = self.loaded(d, self.path.clone(), st); self.reply(Reply::Reloaded(o)); }
            Err(e) => self.reply(Reply::Error(format!("Could not reload: {e}"))),
        }
    }

    fn loaded(&mut self, d: Doc, path: PathBuf, st: Option<(u64, SystemTime)>) -> Opened {
        let mut props = vec![
            ("Name", path.file_name().unwrap_or_default().to_string_lossy().into_owned()),
            ("Folder", path.parent().map(|p| p.display().to_string()).unwrap_or_default()),
            ("Size", size_text(st.map_or(0, |s| s.0))),
        ];
        for (k, t) in [("Title", "Title"), ("Author", "Author"), ("Subject", "Subject"), ("Keywords", "Keywords"), ("Created", "CreationDate"), ("Modified", "ModDate"), ("Application", "Creator"), ("Producer", "Producer")] {
            let v = d.meta(t);
            let v = if t.ends_with("Date") { pdf_date(&v) } else { v };
            props.push((k, if v.trim().is_empty() { "-".into() } else { v }));
        }
        props.push(("PDF version", d.pdf_version()));
        props.push(("Pages", d.sizes.len().to_string()));
        if let Some(s) = d.sizes.first() { props.push(("Page size", format!("{:.0} × {:.0} mm", s.x * 25.4 / 72.0, s.y * 25.4 / 72.0))); }
        let o = Opened { sizes: d.sizes.clone(), outline: d.outline(), title: d.meta("Title").trim().to_string(), props, path: path.clone() };
        self.doc = Some(d);
        self.path = path;
        self.stamp = st;
        o
    }

    fn command(&mut self, c: Cmd) {
        match c {
            Cmd::Open { path, password } => self.open(path, password),
            Cmd::Reload { force } => self.reload(force),
            Cmd::Copy(a, b) => if let Some(d) = self.doc.as_mut() {
                let t = d.range_text(a, b);
                self.reply(Reply::Copied(t));
            },
            Cmd::Search { id, query } => if let Some(d) = self.doc.as_mut() {
                let mut hits = vec![];
                for p in 0..d.sizes.len() {
                    hits.extend(find_all(&d.page_text(p).chars, &query).into_iter().map(|(a, b)| (p, a, b)));
                }
                self.reply(Reply::Found { id, hits });
            },
            Cmd::Goto { page, x, y } => if let Some(d) = self.doc.as_mut() {
                let at = d.resolve(page, x, y);
                self.reply(Reply::Goto { page, at });
            },
            Cmd::Highlight(r, m) => self.edit(|d| d.highlight(&r, m)),
            Cmd::Ink(s) => self.edit(|d| d.ink(&s)),
            Cmd::Text(t) => self.edit(|d| d.add_text(&t)),
            Cmd::Erase(p, at, w) => self.edit(|d| d.erase(p, at, w)),
            Cmd::Undo => self.edit(|d| Ok(d.undo())),
            Cmd::Redo => self.edit(|d| Ok(d.redo())),
            Cmd::Save { path, force } => {
                let Some(d) = self.doc.as_mut() else { return };
                let now = stamp(&path);
                if !force && path == self.path && now.is_some() && now != self.stamp {
                    return self.reply(Reply::SaveConflict);
                }
                match d.save(&path) {
                    Ok(()) => {
                        self.stamp = stamp(&path);
                        self.path = path.clone();
                        self.state(vec![]);
                        self.reply(Reply::Saved(path));
                    }
                    Err(e) => self.reply(Reply::SaveFailed(format!("Could not save: {e}"))),
                }
            }
            #[cfg(not(windows))]
            Cmd::Print(job) => if let Some(d) = &self.doc {
                // El dialogo sale en otro hilo para no parar el visor.
                match d.print_bytes(job.annots) {
                    Ok(pdf) => {
                        let (tx, ctx) = (self.tx.clone(), self.ctx.clone());
                        std::thread::spawn(move || if let Err(e) = crate::print::run(pdf, job) {
                            let _ = tx.send(Reply::Error(format!("Could not print: {e}")));
                            ctx.request_repaint();
                        });
                    }
                    Err(e) => self.reply(Reply::Error(format!("Could not print: {e}"))),
                }
            },
            #[cfg(windows)]
            Cmd::Print(job) => if let Some(d) = self.doc.as_mut() {
                let r = crate::print::run(d, job);
                self.reply(match r {
                    Ok(n) => Reply::Info(format!("Sent to the printer ({n} page{})", if n == 1 { "" } else { "s" })),
                    Err(e) => Reply::Error(format!("Could not print: {e}")),
                });
            },
        }
    }
}

fn size_text(n: u64) -> String {
    let k = n as f64 / 1024.0;
    if k < 1024.0 { format!("{k:.1} KB") } else { format!("{:.1} MB", k / 1024.0) }
}

/// D:20250131120500+01'00' -> 2025-01-31 12:05
fn pdf_date(s: &str) -> String {
    let d: String = s.trim_start_matches("D:").chars().take_while(|c| c.is_ascii_digit()).collect();
    if d.len() < 8 { return s.into(); }
    let mut o = format!("{}-{}-{}", &d[..4], &d[4..6], &d[6..8]);
    if d.len() >= 12 { o += &format!(" {}:{}", &d[8..10], &d[10..12]); }
    o
}
