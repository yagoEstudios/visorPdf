//! Interfaz, calcada del visor de PDF de Chromium.
use crate::doc::{Erase, Mark, OutlineItem, PageText, Stroke as InkStroke, Target, TextBox};
use crate::cursor::{self, Cursors, Light};
use crate::marks::{self, Marks};
use crate::theme::{self, Themes};
use crate::engine::{Cmd, Engine, Kind, Opened, Reply, Want};
use eframe::egui::{self, pos2, vec2, Align2, Color32, CornerRadius, CursorIcon, Event, FontFamily, FontId, Id, Key, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, Vec2, ViewportCommand};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

const SELECT: Color32 = Color32::from_rgb(170, 205, 255);
const FOUND: Color32 = Color32::from_rgb(255, 225, 150);
const FOUND_NOW: Color32 = Color32::from_rgb(255, 160, 60);

const BAR_H: f32 = 52.0;
const TABS_H: f32 = 38.0;
const TAB_W: f32 = 220.0;
const SIDE_W: f32 = 300.0;
const STRIP_W: f32 = 64.0;
const THUMB_W: f32 = 108.0;
const GAP: f32 = 12.0;
/// Pixeles que baja cada muesca de la rueda (Chromium: 100).
const WHEEL: f32 = 100.0;
const SCROLL_W: f32 = 14.0;
const ZOOMS: [f32; 17] = [0.25, 0.33, 0.5, 0.67, 0.75, 0.8, 0.9, 1.0, 1.1, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0, 4.0, 5.0];
/// Tope de pixeles de una pagina entera; por encima se dibuja nitido solo lo visible.
const MAX_PIXELS: f32 = 14e6;
const COLORS: [Color32; 6] = [Color32::BLACK, Color32::from_rgb(217, 48, 37), Color32::from_rgb(26, 115, 232), Color32::from_rgb(24, 128, 56), Color32::from_rgb(249, 171, 0), Color32::from_rgb(147, 52, 230)];

#[derive(Clone, Copy, PartialEq)]
enum Tool { None, Highlight, Text, Ink }
#[derive(Clone, Copy, PartialEq)]
enum Fit { None, Width, Page }

enum Drag { Pan { from: Pos2, off: Vec2 }, Select { mark: bool }, Ink { page: usize, pts: Vec<Pos2> }, Press, ScrollV { grab: f32 }, ScrollH { grab: f32 } }

/// Desplazamiento automatico (clic con la rueda), como en Chrome. `held`: el boton sigue pulsado;
/// `moved`: se ha movido el raton con el pulsado, asi que se para al soltar.
struct Auto { from: Pos2, last: Pos2, held: bool, moved: bool }
/// Zona muerta alrededor del punto de partida.
const AUTO_DEAD: f32 = 15.0;
/// Velocidad (puntos por segundo) segun la distancia: la curva de Chromium.
fn auto_speed(d: f32) -> f32 { if d.abs() < AUTO_DEAD { 0.0 } else { d.signum() * d.abs().powf(2.2) * 0.008 } }

struct Tex { h: TextureHandle, full: [i32; 2], region: [i32; 4], rot: u8, annots: bool, version: u64, light: Option<Light> }

enum Shown { Mark(Vec<Rect>, Mark), Ink(Vec<Pos2>, f32, Color32), Text(Pos2, String, f32, Color32) }
/// Edicion ya enviada al motor, dibujada aqui hasta que llega la pagina nueva.
struct Pending { page: usize, what: Shown, version: Option<u64> }

struct Edit { page: usize, at: Pos2, text: String, focus: bool }

#[derive(Default)]
struct Find { open: bool, focus: bool, query: String, id: u64, hits: Vec<(usize, usize, usize)>, cur: usize, done: bool, reveal: bool }

type Caret = (usize, usize);

struct View {
    path: PathBuf,
    title: String,
    sizes: Vec<Vec2>,
    outline: Vec<OutlineItem>,
    closed: HashSet<usize>,
    props: Vec<(&'static str, String)>,
    zoom: f32,
    base_zoom: f32,
    fit: Fit,
    rot: u8,
    two_up: bool,
    annots: bool,
    offset: Vec2,
    started: bool,
    current: usize,
    full: HashMap<usize, Tex>,
    patch: HashMap<usize, Tex>,
    thumbs: HashMap<usize, Tex>,
    text: HashMap<usize, Arc<PageText>>,
    versions: HashMap<usize, u64>,
    pending: Vec<Pending>,
    sel: Option<(Caret, Caret)>,
    dirty: bool,
    undo: bool,
    redo: bool,
    edit: Option<Edit>,
    find: Find,
    back: Vec<Vec2>,
    /// "No guardar" elegido mientras se cierra la ventana.
    discard: bool,
}

/// Pestaña. El motor y la vista de la activa estan en `App`; los demas, aqui.
struct Tab { id: u64, path: PathBuf, eng: Engine, view: Option<View> }

#[derive(Clone, Copy, PartialEq)]
enum After { Quit, CloseTab }
enum Dialog { Unsaved(After), Conflict, Reload, Password { path: PathBuf, text: String, retry: bool }, Props, Failed(String) }
enum Msg { Open(Vec<PathBuf>), SaveAs(u64, PathBuf), Print(u64, crate::print::Job), Closed }

pub struct App {
    ctx: egui::Context,
    eng: Engine,
    view: Option<View>,
    tabs: Vec<Tab>,
    active: usize,
    next_id: u64,
    /// PDF por abrir (otra instancia, arrastrados); esperan si hay un dialogo.
    incoming: Vec<PathBuf>,
    outside: Receiver<PathBuf>,
    closed: Vec<PathBuf>,
    failed: Option<u64>,
    run: Option<(u64, After)>,
    tool: Tool,
    drag: Option<Drag>,
    auto: Option<Auto>,
    press: Pos2,
    eraser: bool,
    color: Color32,
    pen: f32,
    themes: Themes,
    marks: Marks,
    cursors: Cursors,
    /// Lo que hay bajo el raton es claro.
    #[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
    on_light: bool,
    font: f32,
    /// Barra de arriba oculta con la D; `peek`: asomada al acercar el raton al borde.
    bar_hidden: bool,
    peek: bool,
    sidebar: bool,
    outline_tab: bool,
    present: bool,
    vp: Rect,
    blockers: Vec<Rect>,
    zoomed_at: Instant,
    thumb_page: usize,
    page_field: String,
    zoom_field: String,
    dialog: Option<Dialog>,
    after: Option<(u64, After)>,
    quit: bool,
    toast: Option<(String, Instant, bool)>,
    external: bool,
    tx: Sender<Msg>,
    rx: Receiver<Msg>,
    hwnd: isize,
    win_title: String,
    #[cfg(feature = "uitest")]
    script: Option<crate::script::Script>,
}

// --- geometria -----------------------------------------------------------

fn rot_size(s: Vec2, rot: u8) -> Vec2 { if rot % 2 == 1 { vec2(s.y, s.x) } else { s } }
fn rot_pt(p: Pos2, s: Vec2, rot: u8) -> Pos2 {
    match rot { 0 => p, 1 => pos2(s.y - p.y, p.x), 2 => pos2(s.x - p.x, s.y - p.y), _ => pos2(p.y, s.x - p.x) }
}
fn unrot_pt(p: Pos2, s: Vec2, rot: u8) -> Pos2 {
    match rot { 0 => p, 1 => pos2(p.y, s.y - p.x), 2 => pos2(s.x - p.x, s.y - p.y), _ => pos2(s.x - p.y, p.x) }
}

struct Layout { rects: Vec<Rect>, content: Vec2 }

impl View {
    fn scale(&self) -> f32 { self.zoom * 96.0 / 72.0 }

    /// Paginas en coordenadas de contenido.
    fn layout(&self, vp: Vec2, present: bool) -> Layout {
        let s = self.scale();
        let sz: Vec<Vec2> = self.sizes.iter().map(|z| rot_size(*z, self.rot) * s).collect();
        let mut rects = Vec::with_capacity(sz.len());
        if present {
            // Solo la pagina actual, centrada; si se amplia, se puede desplazar.
            let content = vp.max(sz[self.current]);
            for (i, z) in sz.iter().enumerate() {
                let c = if i == self.current { (content / 2.0).to_pos2() } else { pos2(-1e7, -1e7) };
                rects.push(Rect::from_center_size(c, *z));
            }
            return Layout { rects, content };
        }
        let step = if self.two_up { 2 } else { 1 };
        let width = sz.chunks(step).map(|r| r.iter().map(|z| z.x).sum::<f32>() + GAP * (r.len() - 1) as f32).fold(0.0, f32::max) + 2.0 * GAP;
        let total = width.max(vp.x);
        let mut y = GAP;
        for row in sz.chunks(step) {
            let h = row.iter().map(|z| z.y).fold(0.0, f32::max);
            if self.two_up {
                let mut x = total / 2.0;
                for (k, z) in row.iter().enumerate() {
                    if k == 0 { x -= z.x + GAP / 2.0; } else { x = total / 2.0 + GAP / 2.0; }
                    rects.push(Rect::from_min_size(pos2(x, y), *z));
                }
            } else {
                rects.push(Rect::from_min_size(pos2((total - row[0].x) / 2.0, y), row[0]));
            }
            y += h + GAP;
        }
        Layout { rects, content: vec2(total, y) }
    }

    fn clamp(&mut self, l: &Layout, vp: Vec2) {
        self.offset = self.offset.max(Vec2::ZERO).min((l.content - vp).max(Vec2::ZERO));
    }

    fn fit_zoom(&self, vp: Vec2, page: bool, present: bool) -> f32 {
        let k = 96.0 / 72.0;
        let m = if present { 0.0 } else { 2.0 * GAP };
        let one = if present { rot_size(self.sizes[self.current], self.rot) } else {
            self.sizes.iter().map(|s| rot_size(*s, self.rot)).fold(Vec2::ZERO, |a, b| a.max(b))
        };
        let cols = if self.two_up && !present { 2.0 } else { 1.0 };
        let gap = if cols > 1.0 { GAP } else { 0.0 };
        let bar = if present { 0.0 } else { SCROLL_W };
        let w = (vp.x - m - gap - bar) / (one.x * cols * k);
        let h = (vp.y - m) / (one.y * k);
        (if page { w.min(h) } else { w }).clamp(0.05, 8.0)
    }

    fn range_on(&self, page: usize) -> Option<(usize, usize)> {
        let (a, b) = self.ordered()?;
        (page >= a.0 && page <= b.0).then(|| (if page == a.0 { a.1 } else { 0 }, if page == b.0 { b.1 } else { usize::MAX }))
    }
    fn ordered(&self) -> Option<(Caret, Caret)> {
        let (a, b) = self.sel?;
        (a != b).then(|| if a < b { (a, b) } else { (b, a) })
    }
}

// --- iconos y botones ----------------------------------------------------

fn mdl(size: f32) -> FontId { FontId::new(size, FontFamily::Name("icons".into())) }
fn ui_font(size: f32) -> FontId { FontId::proportional(size) }

fn paint_glyph(p: &egui::Painter, c: Pos2, g: &str, col: Color32) {
    match g {
        "Tt" => { p.text(c, Align2::CENTER_CENTER, "Tt", FontId::new(17.0, FontFamily::Name("bold".into())), col); }
        // Encajar: hoja con flechas arriba y abajo.
        "fitpage" | "fitwidth" => {
            let st = Stroke::new(1.5_f32, col);
            p.rect_stroke(Rect::from_center_size(c, vec2(13.0, 17.0)), 2.0, st, StrokeKind::Middle);
            for s in [-1.0, 1.0] {
                let t = if g == "fitpage" { vec2(0.0, 5.5 * s) } else { vec2(4.2 * s, 0.0) };
                let n = t.normalized();
                let o = vec2(n.y, n.x) * 3.0;
                p.add(Shape::convex_polygon(vec![c + t, c + t - n * 3.2 + o, c + t - n * 3.2 - o], col, Stroke::NONE));
            }
        }
        "marker" => {
            // Rotulador sobre una raya.
            let q = |x: f32, y: f32| c + vec2(x, y);
            p.add(Shape::closed_line(vec![q(3.5, -8.5), q(8.0, -4.0), q(0.5, 3.5), q(-4.0, -1.0)], Stroke::new(1.5_f32, col)));
            p.add(Shape::convex_polygon(vec![q(-4.0, -1.0), q(0.5, 3.5), q(-5.5, 4.5)], col, Stroke::NONE));
            p.rect_filled(Rect::from_min_max(q(-8.0, 6.5), q(8.0, 9.0)), 0.0, col);
        }
        "rotate" => {
            // Flecha circular en sentido antihorario.
            let a = |t: f32| c + vec2(t.cos(), t.sin()) * 7.5;
            p.add(Shape::line((0..=24).map(|i| a(-2.2 + 4.9 * i as f32 / 24.0)).collect(), Stroke::new(1.6_f32, col)));
            let e = a(-2.2);
            p.add(Shape::convex_polygon(vec![e + vec2(-4.2, 2.6), e + vec2(-2.6, -4.4), e + vec2(3.0, 1.2)], col, Stroke::NONE));
            p.circle_filled(c, 2.0, col);
        }
        "pen" => {
            let pts: Vec<Pos2> = (0..=24).map(|i| { let t = i as f32 / 24.0; c + vec2(-8.0 + 16.0 * t, (t * 9.5).sin() * 5.5 * (1.0 - t * 0.35)) }).collect();
            p.add(Shape::line(pts, Stroke::new(1.8_f32, col)));
        }
        _ => { p.text(c, Align2::CENTER_CENTER, g, mdl(16.0), col); }
    }
}

fn icon(ui: &mut Ui, c: Pos2, g: &str, tip: &str, on: bool, active: bool) -> bool { icon_resp(ui, c, g, tip, on, active).clicked() }
fn icon_resp(ui: &mut Ui, c: Pos2, g: &str, tip: &str, on: bool, active: bool) -> Response {
    let r = Rect::from_center_size(c, Vec2::splat(34.0));
    let resp = ui.interact(r, ui.id().with((tip, "b")), if on { Sense::click() } else { Sense::hover() });
    let p = ui.painter();
    if active && !["\u{E8B9}", "\u{E8FD}"].contains(&g) { p.circle_filled(c, 17.0, theme::active()); }
    else if on && resp.hovered() { p.circle_filled(c, 17.0, theme::hover(24)); }
    paint_glyph(p, c, g, if !on { theme::dim() } else if active { theme::accent() } else { theme::fg() });
    resp.on_hover_text(shortcut(tip))
}

/// Texto, negrita, texto sobre la pagina (como Helvetica) e iconos.
#[cfg(windows)]
fn system_fonts() -> [Option<egui::FontData>; 4] {
    let dir = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| "C:/Windows".into()).join("Fonts");
    [&["segoeui.ttf"][..], &["segoeuib.ttf"], &["arial.ttf"], &["segmdl2.ttf", "SegoeIcons.ttf"]]
        .map(|l| l.iter().find_map(|x| std::fs::read(dir.join(x)).ok()).map(egui::FontData::from_owned))
}
#[cfg(not(windows))]
fn system_fonts() -> [Option<egui::FontData>; 4] {
    let read = |file: &str, index: u32| std::fs::read(file).ok().map(|b| egui::FontData { index, ..egui::FontData::from_owned(b) });
    #[cfg(target_os = "macos")]
    let [a, b, c] = [("HelveticaNeue.ttc", 0), ("HelveticaNeue.ttc", 1), ("Helvetica.ttc", 0)].map(|(f, i)| read(&format!("/System/Library/Fonts/{f}"), i));
    #[cfg(not(target_os = "macos"))]
    let [a, b, c] = ["sans-serif", "sans-serif:bold", "Arial"].map(|q| {
        let o = std::process::Command::new("fc-match").args(["-f", "%{file}\n%{index}", q]).output().ok()?;
        let s = String::from_utf8(o.stdout).ok()?;
        let (file, index) = s.split_once('\n')?;
        // egui no admite otros formatos.
        if ![".ttf", ".otf", ".ttc"].iter().any(|e| file.ends_with(e)) { return None; }
        read(file, index.parse::<u32>().unwrap_or(0) & 0xffff)
    });
    // Iconos de Fluent UI con los codigos de Segoe MDL2.
    [a, b, c, Some(egui::FontData::from_static(include_bytes!("../assets/iconos.ttf")))]
}

/// Atajo tal como se escribe en cada sistema.
fn shortcut(s: &str) -> String { if cfg!(target_os = "macos") { s.replace("Ctrl", "Cmd") } else { s.into() } }

fn setup(ctx: &egui::Context) {
    let mut f = egui::FontDefinitions::default();
    let mut add = |name: &str, font: Option<egui::FontData>, fam: FontFamily| {
        let base = f.families.get(&FontFamily::Proportional).cloned().unwrap_or_default();
        let list = f.families.entry(fam).or_insert(base);
        if let Some(b) = font {
            f.font_data.insert(name.into(), Arc::new(b));
            list.insert(0, name.into());
        }
    };
    let [ui, bold, page, icons] = system_fonts();
    add("ui", ui, FontFamily::Proportional);
    add("bold", bold, FontFamily::Name("bold".into()));
    add("page", page, FontFamily::Name("page".into()));
    add("icons", icons, FontFamily::Name("icons".into()));
    ctx.set_fonts(f);
    ctx.set_theme(egui::Theme::Dark);
    ctx.options_mut(|o| {
        o.zoom_with_keyboard = false;
        o.line_scroll_speed = WHEEL;
        // Compensado para que Ctrl+rueda siga ampliando un 22 % por muesca.
        o.scroll_zoom_speed = 0.2 / WHEEL;
    });
    ctx.style_mut(|s| {
        s.interaction.tooltip_delay = 0.6;
        s.spacing.button_padding = vec2(14.0, 6.0);
        for (k, v) in [(egui::TextStyle::Body, 14.0), (egui::TextStyle::Button, 14.0), (egui::TextStyle::Heading, 18.0)] {
            s.text_styles.insert(k, ui_font(v));
        }
    });
}

fn clip(ui: &Ui, text: &str, font: FontId, width: f32, col: Color32) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.replace(['\n', '\r'], " "), font, col);
    job.wrap = egui::text::TextWrapping::truncate_at_width(width.max(10.0));
    ui.fonts(|f| f.layout_job(job))
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, paths: Vec<PathBuf>, outside: Receiver<PathBuf>) -> App {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        setup(&cc.egui_ctx);
        let hwnd = match cc.window_handle().map(|h| h.as_raw()) { Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(), _ => 0 };
        let _ = crate::single::CTX.set(cc.egui_ctx.clone());
        #[cfg(windows)]
        crate::single::HWND_MAIN.store(hwnd, std::sync::atomic::Ordering::Relaxed);
        #[cfg(any(windows, target_os = "macos"))]
        cursor::install(hwnd);
        let (tx, rx) = channel();
        App {
            ctx: cc.egui_ctx.clone(), eng: Engine::new(cc.egui_ctx.clone()), view: None, tabs: vec![], active: 0, next_id: 1, incoming: paths, outside, closed: vec![], failed: None, run: None, tool: Tool::None, drag: None, auto: None, press: Pos2::ZERO, eraser: false,
            color: COLORS[1], pen: 2.0, themes: Themes::load(&cc.egui_ctx), marks: Marks::load(), cursors: Cursors::load(), on_light: true, font: 14.0, bar_hidden: false, peek: false, sidebar: true, outline_tab: false, present: false, vp: Rect::ZERO, blockers: vec![],
            zoomed_at: Instant::now(), thumb_page: usize::MAX, page_field: String::new(), zoom_field: String::new(), dialog: None, after: None,
            quit: false, toast: None, external: false, tx, rx, hwnd, win_title: String::new(),
            #[cfg(feature = "uitest")]
            script: crate::script::Script::load(),
        }
    }

    fn say(&mut self, s: impl Into<String>, bad: bool) { self.toast = Some((s.into(), Instant::now(), bad)); }

    // --- pestañas --------------------------------------------------------

    fn tab_id(&self) -> u64 { self.tabs.get(self.active).map_or(0, |t| t.id) }
    fn tab_view(&self, i: usize) -> Option<&View> { if i == self.active { self.view.as_ref() } else { self.tabs[i].view.as_ref() } }
    fn tab_path(&self, i: usize) -> &Path { self.tab_view(i).map_or(&self.tabs[i].path, |v| &v.path) }

    /// Intercambia lo que hay en `App` con lo guardado en la pestaña i.
    fn swap(&mut self, i: usize) {
        let t = &mut self.tabs[i];
        std::mem::swap(&mut self.eng, &mut t.eng);
        std::mem::swap(&mut self.view, &mut t.view);
    }
    fn reset_input(&mut self) {
        self.drag = None;
        self.auto = None;
        self.blockers.clear();
        self.thumb_page = usize::MAX;
        self.ctx.memory_mut(|m| if let Some(f) = m.focused() { m.surrender_focus(f) });
    }
    fn activate(&mut self, i: usize) {
        if i == self.active || i >= self.tabs.len() { return; }
        let ctx = self.ctx.clone();
        self.set_present(false, &ctx);
        self.commit_edit();
        self.eng.want(vec![]);
        if let Some(v) = self.view.as_mut() { v.patch.clear(); }
        self.swap(self.active);
        self.active = i;
        self.swap(i);
        self.reset_input();
    }
    fn cycle(&mut self, back: bool) {
        let n = self.tabs.len();
        if n > 1 { self.activate((self.active + if back { n - 1 } else { 1 }) % n); }
    }

    /// Abre cada PDF en su pestaña; si ya estaba abierto, va a ella.
    fn open_all(&mut self, paths: Vec<PathBuf>) {
        let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
        for path in paths {
            let key = real(&path);
            if let Some(i) = (0..self.tabs.len()).find(|i| real(self.tab_path(*i)) == key) { self.activate(i); continue; }
            let eng = Engine::new(self.ctx.clone());
            eng.send(Cmd::Open { path: path.clone(), password: None });
            self.tabs.push(Tab { id: self.next_id, path, eng, view: None });
            self.next_id += 1;
            if self.tabs.len() == 1 { self.active = 0; self.swap(0); self.reset_input(); } else { self.activate(self.tabs.len() - 1); }
        }
    }

    fn remove_tab(&mut self, i: usize) {
        if i >= self.tabs.len() { return; }
        if i != self.active {
            self.tabs.remove(i);
            if i < self.active { self.active -= 1; }
            return;
        }
        let ctx = self.ctx.clone();
        self.set_present(false, &ctx);
        self.swap(i);
        self.tabs.remove(i);
        self.active = i.min(self.tabs.len().saturating_sub(1));
        if !self.tabs.is_empty() { self.swap(self.active); }
        self.reset_input();
    }
    /// Cerrar pestaña pasando antes por "¿guardar cambios?".
    fn close_tab(&mut self, i: usize) {
        self.activate(i);
        self.commit_edit();
        if self.view.as_ref().is_some_and(|v| v.dirty) { self.dialog = Some(Dialog::Unsaved(After::CloseTab)); } else { self.perform(After::CloseTab); }
    }
    /// Cierra la ventana, preguntando por cada pestaña con cambios.
    fn quit_step(&mut self) {
        self.commit_edit();
        match (0..self.tabs.len()).find(|i| self.tab_view(*i).is_some_and(|v| v.dirty && !v.discard)) {
            Some(i) => { self.activate(i); self.dialog = Some(Dialog::Unsaved(After::Quit)); }
            None => { self.quit = true; self.ctx.send_viewport_cmd(ViewportCommand::Close); }
        }
    }
    fn cancel_quit(&mut self) {
        self.after = None;
        for v in self.tabs.iter_mut().filter_map(|t| t.view.as_mut()).chain(self.view.as_mut()) { v.discard = false; }
    }
    fn perform(&mut self, a: After) {
        match a {
            After::Quit => self.quit_step(),
            // Como en Chrome: al cerrar la ultima pestaña se cierra la ventana.
            After::CloseTab if self.tabs.len() <= 1 => { self.quit = true; self.ctx.send_viewport_cmd(ViewportCommand::Close); }
            After::CloseTab => {
                self.closed.push(self.tab_path(self.active).to_path_buf());
                self.remove_tab(self.active);
            }
        }
    }

    fn tabs_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let r = ui.max_rect();
        ui.painter().rect_filled(r, 0.0, theme::strip());
        let n = self.tabs.len();
        let room = r.width() - 8.0 - 44.0;
        let w = (room / n as f32).clamp(40.0, TAB_W);
        // Si no caben ni encogidas, se desplazan para que se vea la activa.
        let shift = ((self.active + 1) as f32 * w - room).max(0.0);
        let area = Rect::from_min_max(r.min, pos2(r.left() + 8.0 + room, r.bottom()));
        let p = ui.painter().with_clip_rect(area);
        let (mut go, mut close, mut mv) = (None, None, None);
        for i in 0..n {
            let x = r.left() + 8.0 + i as f32 * w - shift;
            let t = Rect::from_min_max(pos2(x, r.top() + 6.0), pos2(x + w - 2.0, r.bottom()));
            if !t.intersects(area) { continue; }
            let id = Id::new(("tab", self.tabs[i].id));
            let resp = ui.interact(t.intersect(area), id, Sense::click_and_drag());
            let on = i == self.active;
            let round = CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 };
            if on { p.rect_filled(t, round, theme::bar()); } else if resp.hovered() { p.rect_filled(t, round, theme::hover(18)); }
            if !on && i + 1 != self.active && i + 1 < n { p.vline(t.right() + 1.0, t.top() + 9.0..=t.bottom() - 9.0, Stroke::new(1.0_f32, theme::line())); }
            let cross = on || w > 90.0;
            let c = pos2(t.right() - 16.0, t.center().y);
            let path = self.tab_path(i);
            let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
            let full = path.display().to_string();
            let mut left = t.left() + 12.0;
            if self.tab_view(i).is_some_and(|v| v.dirty) { p.circle_filled(pos2(left + 2.0, t.center().y + 1.0), 3.5, theme::accent()); left += 12.0; }
            let space = (if cross { c.x - 12.0 } else { t.right() - 6.0 }) - left;
            if space > 14.0 {
                let g = clip(ui, &name, ui_font(13.0), space, if on { theme::fg() } else { theme::soft() });
                p.galley(pos2(left, t.center().y - g.size().y / 2.0), g, theme::fg());
            }
            if cross && area.contains(c) {
                let q = ui.interact(Rect::from_center_size(c, Vec2::splat(20.0)), id.with("x"), Sense::click());
                if q.hovered() { p.circle_filled(c, 10.0, theme::hover(36)); }
                p.text(c, Align2::CENTER_CENTER, "\u{E711}", mdl(9.0), theme::fg());
                if q.clicked() { close = Some(i); }
            }
            if resp.is_pointer_button_down_on() && ui.input(|k| k.pointer.primary_pressed()) { go = Some(i); }
            if resp.middle_clicked() { close = Some(i); }
            if resp.dragged_by(egui::PointerButton::Primary) {
                if let Some(q) = resp.interact_pointer_pos() {
                    let to = ((q.x - r.left() - 8.0 + shift) / w).floor().clamp(0.0, n as f32 - 1.0) as usize;
                    if to != i { mv = Some((i, to)); }
                }
            }
            resp.on_hover_text(full);
        }
        let x = (r.left() + 8.0 + n as f32 * w - shift).min(area.right()) + 20.0;
        if icon(ui, pos2(x, r.center().y + 2.0), "\u{E710}", "Open another PDF (Ctrl+T)", true, false) { self.pick_open(ctx); }
        if let Some(i) = close { self.close_tab(i); return; }
        if let Some(i) = go { self.activate(i); }
        if let Some((a, b)) = mv {
            // Reordenar: se sigue a la activa por su id.
            let cur = self.tab_id();
            let t = self.tabs.remove(a);
            self.tabs.insert(b, t);
            self.active = self.tabs.iter().position(|t| t.id == cur).unwrap_or(0);
        }
    }

    /// Lanza un dialogo del sistema en su propio hilo.
    fn system(&mut self, ctx: &egui::Context, f: impl FnOnce() -> Option<Msg> + Send + 'static) {
        if std::mem::replace(&mut self.external, true) { return; }
        let (tx, ctx) = (self.tx.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = tx.send(f().unwrap_or(Msg::Closed));
            ctx.request_repaint();
        });
    }
    fn pick_open(&mut self, ctx: &egui::Context) {
        let dir = self.view.as_ref().and_then(|v| v.path.parent().map(Path::to_path_buf));
        self.system(ctx, move || {
            let mut d = rfd::FileDialog::new().add_filter("PDF", &["pdf"]);
            if let Some(p) = dir { d = d.set_directory(p); }
            d.pick_files().map(Msg::Open)
        });
    }
    fn save(&mut self, force: bool) {
        self.commit_edit();
        if let Some(v) = &self.view { self.eng.send(Cmd::Save { path: v.path.clone(), force }); }
    }
    fn save_as(&mut self, ctx: &egui::Context) {
        self.commit_edit();
        let Some(p) = self.view.as_ref().map(|v| v.path.clone()) else { return };
        let id = self.tab_id();
        self.system(ctx, move || {
            let mut d = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(p.file_name().unwrap_or_default().to_string_lossy());
            if let Some(q) = p.parent() { d = d.set_directory(q); }
            d.save_file().map(|p| Msg::SaveAs(id, p))
        });
    }
    fn print(&mut self, ctx: &egui::Context) {
        self.commit_edit();
        let Some(v) = &self.view else { return };
        let id = self.tab_id();
        let (h, n, c, a, name) = (self.hwnd, v.sizes.len(), v.current, v.annots, v.title.clone());
        self.system(ctx, move || crate::print::dialog(h, n, c, a, name).map(|j| Msg::Print(id, j)));
    }

    // --- mensajes del motor ----------------------------------------------

    fn replies(&mut self, ctx: &egui::Context) {
        while let Ok(m) = self.rx.try_recv() {
            self.external = false;
            match m {
                Msg::Open(p) => self.incoming.extend(p),
                // El dialogo pudo quedar abierto mientras se cambiaba de pestaña.
                Msg::SaveAs(id, path) => if let Some(i) = self.tabs.iter().position(|t| t.id == id) { self.activate(i); self.eng.send(Cmd::Save { path, force: true }); },
                Msg::Print(id, job) => if let Some(i) = self.tabs.iter().position(|t| t.id == id) { self.activate(i); self.eng.send(Cmd::Print(job)); },
                Msg::Closed => {}
            }
        }
        for i in 0..self.tabs.len() {
            let id = self.tabs[i].id;
            if i == self.active { self.tab_replies(id, ctx); continue; }
            if self.dialog.is_some() { continue; }
            let cur = self.active;
            self.swap(cur);
            self.swap(i);
            self.tab_replies(id, ctx);
            // Si la pestaña de fondo necesita preguntar algo, pasa a primer plano.
            if self.dialog.is_some() && self.failed.is_none() { self.active = i; self.reset_input(); } else { self.swap(i); self.swap(cur); }
            if self.failed.is_some() { break; }
        }
        if let Some(i) = self.failed.take().and_then(|id| self.tabs.iter().position(|t| t.id == id)) { self.remove_tab(i); }
        if let Some((id, a)) = self.run.take() {
            if let Some(i) = self.tabs.iter().position(|t| t.id == id) { self.activate(i); self.perform(a); }
        }
    }

    /// Mensajes del motor que esta ahora en `App` (pestaña `id`).
    fn tab_replies(&mut self, id: u64, ctx: &egui::Context) {
        while let Ok(r) = self.eng.rx.try_recv() {
            match r {
                Reply::Opened(o) => self.opened(o),
                Reply::Reloaded(o) => self.reloaded(o),
                Reply::ReloadConflict => self.dialog = Some(Dialog::Reload),
                Reply::NeedPassword { path, retry } => { self.dialog = Some(Dialog::Password { path, text: String::new(), retry }); return; }
                Reply::OpenFailed(e) => {
                    let name = self.tabs.iter().find(|t| t.id == id).and_then(|t| t.path.file_name()).unwrap_or_default().to_string_lossy().into_owned();
                    self.dialog = Some(Dialog::Failed(format!("{name}: {e}")));
                    self.failed = Some(id);
                    return;
                }
                Reply::Saved(p) => {
                    if let Some(v) = self.view.as_mut() {
                        if v.path != p { v.title = p.file_name().unwrap_or_default().to_string_lossy().into_owned(); v.path = p; }
                    }
                    self.say("Saved", false);
                    if self.after.is_some_and(|a| a.0 == id) { self.run = self.after.take(); }
                }
                Reply::SaveConflict => self.dialog = Some(Dialog::Conflict),
                Reply::SaveFailed(e) => { self.cancel_quit(); self.dialog = Some(Dialog::Failed(e)); }
                Reply::Error(e) => { if let Some(v) = self.view.as_mut() { v.pending.clear(); } self.say(e, true); }
                Reply::Info(e) => self.say(e, false),
                Reply::Copied(t) => if !t.is_empty() {
                    if cfg!(feature = "uitest") { println!("COPIADO {} {:?}", t.chars().count(), t.chars().take(60).collect::<String>()); } else { ctx.copy_text(t) }
                },
                r => if let Some(v) = self.view.as_mut() { Self::page_reply(v, r, ctx, self.vp, self.present) },
            }
        }
    }

    fn page_reply(v: &mut View, r: Reply, ctx: &egui::Context, vp: Rect, present: bool) {
        match r {
            Reply::Image { want: Want::Image { kind, page, full, region, rot, annots, version }, img } => {
                if page >= v.sizes.len() { return; }
                let light = (kind == Kind::Full).then(|| Light::new(&img));
                let h = ctx.load_texture("p", img, TextureOptions::LINEAR);
                let t = Tex { h, full, region, rot, annots, version, light };
                match kind { Kind::Full => v.full.insert(page, t), Kind::Patch => v.patch.insert(page, t), Kind::Thumb => v.thumbs.insert(page, t) };
                if kind == Kind::Full { v.pending.retain(|p| p.page != page || p.version.is_none_or(|n| n > version)); }
            }
            Reply::Text(p, t) => { v.text.insert(p, t); }
            Reply::Found { id, hits } if id == v.find.id => {
                v.find.cur = 0; // siempre el primero del documento, no el mas cercano
                v.find.hits = hits;
                v.find.done = true;
                v.find.reveal = true;
            }
            Reply::Goto { page, at } => Self::goto(v, page, at, vp, present),
            Reply::State { changed, dirty, undo, redo } => {
                for (p, n) in changed {
                    v.versions.insert(p, n);
                    if let Some(x) = v.pending.iter_mut().find(|x| x.page == p && x.version.is_none()) { x.version = Some(n); }
                }
                (v.dirty, v.undo, v.redo) = (dirty, undo, redo);
            }
            _ => {}
        }
    }

    fn opened(&mut self, o: Opened) {
        if o.sizes.is_empty() { self.dialog = Some(Dialog::Failed("This PDF has no pages.".into())); return; }
        let name = o.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        self.thumb_page = usize::MAX;
        self.view = Some(View {
            title: if o.title.is_empty() { name } else { o.title }, path: o.path, sizes: o.sizes, props: o.props,
            closed: o.outline.iter().enumerate().filter(|(_, i)| i.has_children && i.depth >= 1).map(|(i, _)| i).collect(), outline: o.outline,
            zoom: 1.0, base_zoom: 1.0, fit: Fit::None, rot: 0, two_up: false, annots: true, offset: Vec2::ZERO, started: false, current: 0,
            full: HashMap::new(), patch: HashMap::new(), thumbs: HashMap::new(), text: HashMap::new(), versions: HashMap::new(), pending: vec![],
            sel: None, dirty: false, undo: false, redo: false, edit: None, find: Find::default(), back: vec![], discard: false,
        });
    }

    /// Documento releido del disco: se sigue en el mismo sitio y con la misma vista.
    fn reloaded(&mut self, o: Opened) {
        let old = self.view.take();
        self.opened(o);
        self.drag = None;
        self.auto = None;
        if let (Some(v), Some(old)) = (self.view.as_mut(), old) {
            if v.outline.len() == old.outline.len() { v.closed = old.closed; }
            (v.zoom, v.fit, v.rot, v.two_up, v.annots) = (old.zoom, old.fit, old.rot, old.two_up, old.annots);
            (v.offset, v.started, v.back) = (old.offset, old.started, old.back);
            v.current = old.current.min(v.sizes.len() - 1);
            v.find.id = old.find.id + 1;
        }
        self.say("Reloaded", false);
    }

    // --- navegacion ------------------------------------------------------

    fn goto(v: &mut View, page: usize, at: Option<Pos2>, vp: Rect, present: bool) {
        let page = page.min(v.sizes.len() - 1);
        if present {
            v.current = page;
            let l = v.layout(vp.size(), true);
            v.offset = vec2((l.content.x - vp.width()) / 2.0, 0.0);
            return;
        }
        let l = v.layout(vp.size(), false);
        let r = l.rects[page];
        v.offset.y = r.top() - GAP;
        if let Some(p) = at {
            let q = r.min + rot_pt(p, v.sizes[page], v.rot).to_vec2() * v.scale();
            v.offset.y = q.y.clamp(r.top(), r.bottom()) - 12.0;
        }
        v.clamp(&l, vp.size());
    }
    fn page_to(&mut self, page: usize) {
        let (vp, pr) = (self.vp, self.present);
        if let Some(v) = self.view.as_mut() { Self::goto(v, page, None, vp, pr); }
    }
    fn step(&mut self, d: i64) {
        let Some(v) = &self.view else { return };
        let n = if v.two_up && !self.present { 2 } else { 1 };
        self.page_to((v.current as i64 + d * n).max(0) as usize);
    }

    /// Cambia el zoom dejando quieto el punto `at` de la pantalla.
    fn zoom_to(&mut self, z: f32, at: Option<Pos2>) {
        let (vp, pr) = (self.vp, self.present);
        let Some(v) = self.view.as_mut() else { return };
        let at = at.filter(|p| vp.contains(*p)).unwrap_or(if pr { vp.center() } else { pos2(vp.center().x, vp.top()) });
        let z = z.clamp(ZOOMS[0], ZOOMS[16]);
        if (z - v.zoom).abs() < 1e-5 { return; }
        let l = v.layout(vp.size(), pr);
        let c = (at - vp.min + v.offset).to_pos2();
        let page = (0..l.rects.len()).min_by(|a, b| l.rects[*a].distance_sq_to_pos(c).total_cmp(&l.rects[*b].distance_sq_to_pos(c))).unwrap_or(0);
        let rel = (c - l.rects[page].min) / v.zoom;
        v.zoom = z;
        let l = v.layout(vp.size(), pr);
        v.offset = l.rects[page].min + rel * z - (at - vp.min) - Pos2::ZERO;
        v.clamp(&l, vp.size());
        self.zoomed_at = Instant::now();
    }
    fn zoom_step(&mut self, up: bool) {
        let Some(v) = self.view.as_mut() else { return };
        v.fit = Fit::None;
        let z = v.zoom;
        let n = if up { ZOOMS.iter().copied().find(|x| *x > z * 1.005) } else { ZOOMS.iter().rev().copied().find(|x| *x < z * 0.995) };
        if let Some(n) = n { self.zoom_to(n, None); }
    }
    fn toggle_fit(&mut self) {
        if let Some(v) = self.view.as_mut() { v.fit = if v.fit == Fit::Page { Fit::Width } else { Fit::Page }; }
    }
    fn rotate(&mut self, d: u8) {
        let (vp, pr) = (self.vp, self.present);
        self.commit_edit();
        if let Some(v) = self.view.as_mut() {
            let p = v.current;
            v.rot = (v.rot + d) % 4;
            Self::goto(v, p, None, vp, pr);
        }
    }
    fn set_present(&mut self, on: bool, ctx: &egui::Context) {
        if self.view.is_none() || self.present == on { return; }
        self.commit_edit();
        self.present = on;
        self.auto = None;
        self.tool = Tool::None;
        ctx.send_viewport_cmd(ViewportCommand::Fullscreen(on));
        if !on { crate::single::refresh_surface(); }
        let v = self.view.as_mut().unwrap();
        if on { v.back.push(vec2(v.zoom, if v.fit == Fit::None { 0.0 } else if v.fit == Fit::Width { 1.0 } else { 2.0 })); v.fit = Fit::Page; }
        else {
            let s = v.back.pop().unwrap_or(vec2(1.0, 0.0));
            v.zoom = s.x;
            v.fit = if s.y == 0.0 { Fit::None } else if s.y == 1.0 { Fit::Width } else { Fit::Page };
            v.started = false; // recolocar en la pagina actual cuando la ventana vuelva a su tamaño
        }
    }
    fn toggle_bar(&mut self) {
        self.bar_hidden = !self.bar_hidden;
        self.peek = false;
        if self.bar_hidden { self.say("Toolbar hidden. Press D or move the mouse to the top edge to bring it back", false); }
    }
    /// Barra oculta: asoma por encima de la pagina, sin moverla, al llevar el raton al borde.
    fn peek_bar(&mut self, ctx: &egui::Context) {
        let tabs = if self.tabs.len() > 1 { TABS_H } else { 0.0 };
        let scr = ctx.screen_rect();
        let r = Rect::from_min_size(scr.min, vec2(scr.width(), tabs + BAR_H));
        let busy = ctx.memory(|m| m.any_popup_open() || m.focused().is_some_and(|f| [Id::new("page_field"), Id::new("zoom_field")].contains(&f)));
        let near = if self.peek { r.height() + 10.0 } else { 6.0 };
        let hover = ctx.input(|i| i.pointer.latest_pos()).is_some_and(|p| p.y < r.top() + near);
        self.peek = self.dialog.is_none() && (busy || hover) && (self.peek || self.drag.is_none());
        if !self.peek { return; }
        egui::Area::new(Id::new("peek_bar")).order(egui::Order::Middle).fixed_pos(r.min).constrain(false).show(ctx, |ui| {
            ui.allocate_rect(r, Sense::click_and_drag()); // que los clics no lleguen a la pagina
            if tabs > 0.0 { self.tabs_ui(&mut ui.new_child(egui::UiBuilder::new().id_salt("tabs").max_rect(Rect::from_min_size(r.min, vec2(r.width(), tabs)))), ctx); }
            self.toolbar(&mut ui.new_child(egui::UiBuilder::new().id_salt("bar").max_rect(Rect::from_min_max(pos2(r.left(), r.top() + tabs), r.max))), ctx);
            ui.painter().hline(r.x_range(), r.bottom() - 0.5, Stroke::new(1.0_f32, theme::line()));
        });
    }
    /// Las ventanas de color y de temas salen en el mismo sitio: solo una a la vez.
    fn open_marks(&mut self, on: bool) { self.marks.open = on; if on { self.themes.open = false; self.cursors.open = false; } }
    fn open_themes(&mut self, on: bool) { self.themes.open = on; if on { self.marks.open = false; self.cursors.open = false; } }
    fn open_cursors(&mut self) { self.cursors.open = true; self.themes.open = false; self.marks.open = false; }
    fn set_tool(&mut self, t: Tool) {
        self.commit_edit();
        self.eraser = false;
        self.tool = if self.tool == t { Tool::None } else { t };
        if self.tool != Tool::None { if let Some(v) = self.view.as_mut() { v.sel = None; } }
    }

    fn follow(&mut self, t: Target, ctx: &egui::Context) {
        match t {
            Target::Uri(u) => {
                let l = u.trim().to_ascii_lowercase();
                // Nunca lanzar file:, scripts u otros protocolos desde un PDF.
                if ["http://", "https://", "mailto:"].iter().any(|s| l.starts_with(s)) { ctx.open_url(egui::OpenUrl::new_tab(u.trim())); }
                else { self.say(format!("Link not allowed: {u}"), true); }
            }
            Target::Page { page, x, y } => {
                if let Some(v) = self.view.as_mut() { if !self.present { let o = v.offset; v.back.push(o); } }
                self.eng.send(Cmd::Goto { page, x, y });
            }
        }
    }

    // --- ediciones -------------------------------------------------------

    fn mark_selection(&mut self) {
        let mark = self.marks.mark();
        let Some(v) = self.view.as_mut() else { return };
        let Some((a, b)) = v.ordered() else { return };
        let mut out = vec![];
        for p in a.0..=b.0 {
            let (x, y) = v.range_on(p).unwrap();
            out.push((p, x, y));
            if let Some(t) = v.text.get(&p) {
                let r = t.line_rects(x, y);
                if !r.is_empty() { v.pending.push(Pending { page: p, what: Shown::Mark(r, mark), version: None }); }
            }
        }
        v.sel = None;
        v.dirty = true;
        self.eng.send(Cmd::Highlight(out, mark));
    }

    fn commit_edit(&mut self) {
        let Some(v) = self.view.as_mut() else { return };
        let Some(e) = v.edit.take() else { return };
        if e.text.trim().is_empty() { return; }
        v.dirty = true;
        v.pending.push(Pending { page: e.page, what: Shown::Text(e.at, e.text.clone(), self.font, self.color), version: None });
        self.eng.send(Cmd::Text(TextBox { page: e.page, at: e.at, rot: v.rot, text: e.text, size: self.font, color: self.color }));
    }

    fn undo(&mut self, redo: bool) {
        self.commit_edit();
        if let Some(v) = self.view.as_mut() { v.pending.clear(); self.eng.send(if redo { Cmd::Redo } else { Cmd::Undo }); }
    }

    fn copy(&self) {
        if let Some((a, b)) = self.view.as_ref().and_then(|v| v.ordered()) { self.eng.send(Cmd::Copy(a, b)); }
    }
    fn find_step(&mut self, back: bool) {
        let Some(f) = self.view.as_mut().map(|v| &mut v.find) else { return };
        let n = f.hits.len();
        if n == 0 { return; }
        f.cur = (f.cur + if back { n - 1 } else { 1 }) % n;
        f.reveal = true;
    }

    // --- teclado ---------------------------------------------------------

    fn keys(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() { return; }
        // Solo cuentan los campos de texto: Ctrl+Tab hace que egui enfoque botones.
        let fields = ["page_field", "zoom_field", "find_field", "edit_box"].map(Id::new);
        let hex = [theme::hex_id(), marks::hex_id(), cursor::hex_id()];
        let focus = ctx.memory(|m| m.focused());
        let typing = focus.is_some_and(|f| fields.contains(&f) || hex.contains(&f));
        if let (Some(f), false) = (focus, typing) { ctx.memory_mut(|m| m.surrender_focus(f)); }
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            match e {
                Event::Copy if !typing => self.copy(),
                Event::Paste(t) if !typing && !t.trim().is_empty() => self.paste(t, ctx),
                // Dejar pulsada una tecla que alterna algo no debe hacerlo parpadear.
                Event::Key { key: Key::D | Key::S | Key::F | Key::R | Key::F11 | Key::F5, pressed: true, repeat: true, .. } => {}
                Event::Key { key, pressed: true, modifiers: m, .. } => self.key(key, (m.ctrl || m.command) && !m.alt, m.shift, m.alt && !m.ctrl && !m.command, typing, ctx),
                _ => {}
            }
        }
    }

    fn key(&mut self, key: Key, ctrl: bool, shift: bool, alt: bool, typing: bool, ctx: &egui::Context) {
        // Cualquier tecla para el desplazamiento automatico; Esc no hace nada mas.
        if self.auto.take().is_some() && key == Key::Escape { return; }
        if ctrl {
            match key {
                Key::T if shift => { if let Some(p) = self.closed.pop() { self.open_all(vec![p]); } return; }
                Key::O | Key::T => return self.pick_open(ctx),
                Key::Q => return self.quit_step(),
                Key::W | Key::F4 => return if self.tabs.is_empty() { self.quit_step() } else { self.close_tab(self.active) },
                Key::Tab => return self.cycle(shift),
                Key::PageDown | Key::PageUp => return self.cycle(key == Key::PageUp),
                Key::Num9 => return self.activate(self.tabs.len().saturating_sub(1)),
                Key::Num1 | Key::Num2 | Key::Num3 | Key::Num4 | Key::Num5 | Key::Num6 | Key::Num7 | Key::Num8 => return self.activate(key as usize - Key::Num1 as usize),
                _ => {}
            }
        }
        if key == Key::Escape && self.marks.open { self.marks.open = false; return; }
        if key == Key::Escape && self.cursors.open { self.cursors.open = false; return; }
        if key == Key::Escape && self.themes.open { self.themes.open = false; return; }
        if self.view.is_none() { return; }
        let page_h = self.vp.height() - 40.0;
        let v = self.view.as_mut().unwrap();
        let wide = v.layout(self.vp.size(), self.present).content.x > self.vp.width() + 1.0;
        if ctrl {
            match key {
                Key::S if shift => self.save_as(ctx),
                Key::S => self.save(false),
                Key::P => self.print(ctx),
                Key::F => { if self.present { self.set_present(false, ctx); } let f = &mut self.view.as_mut().unwrap().find; f.open = true; f.focus = true; }
                Key::G => self.find_step(shift),
                Key::Plus | Key::Equals => self.zoom_step(true),
                Key::Minus => self.zoom_step(false),
                Key::Num0 if self.present => v.fit = Fit::Page,
                Key::Num0 => { v.fit = Fit::None; self.zoom_to(1.0, None); }
                Key::Backslash => self.toggle_fit(),
                Key::OpenBracket => self.rotate(3),
                Key::CloseBracket => self.rotate(1),
                // Deshacer con el cuadro de texto aun vacio: se descarta el cuadro.
                _ if typing && !(key == Key::Z && v.edit.as_ref().is_some_and(|e| e.text.is_empty())) => {}
                Key::A => v.sel = Some(((0, 0), (v.sizes.len() - 1, usize::MAX))),
                Key::Z => self.undo(shift),
                Key::Y => self.undo(true),
                Key::Home => self.page_to(0),
                Key::End => self.page_to(usize::MAX),
                _ => {}
            }
            return;
        }
        match key {
            Key::F3 => return self.find_step(shift),
            Key::F11 | Key::F5 => return self.set_present(!self.present, ctx),
            Key::F if !typing && !alt => return self.set_present(!self.present, ctx),
            Key::R if !typing && !alt => { self.commit_edit(); return self.eng.send(Cmd::Reload { force: false }); }
            Key::Escape => {
                if v.edit.is_some() { self.commit_edit(); }
                else if v.find.open { v.find = Find { id: v.find.id + 1, ..Default::default() }; }
                else if self.present { self.set_present(false, ctx); }
                else if self.tool != Tool::None { self.tool = Tool::None; }
                else { v.sel = None; }
                return;
            }
            _ if typing => return,
            _ => {}
        }
        if alt {
            if key == Key::ArrowLeft && !self.present { if let Some(o) = v.back.pop() { v.offset = o; } }
            return;
        }
        if self.present {
            let tall = v.layout(self.vp.size(), true).content.y > self.vp.height() + 1.0;
            match key {
                Key::ArrowDown if tall => v.offset.y += 50.0,
                Key::ArrowUp if tall => v.offset.y -= 50.0,
                Key::ArrowRight | Key::ArrowDown | Key::PageDown | Key::Enter => self.step(1),
                Key::Space => self.step(if shift { -1 } else { 1 }),
                Key::ArrowLeft | Key::ArrowUp | Key::PageUp | Key::Backspace => self.step(-1),
                Key::Home => self.page_to(0),
                Key::End => self.page_to(usize::MAX),
                _ => {}
            }
            return;
        }
        match key {
            Key::D => self.toggle_bar(),
            Key::S => {
                // Con texto ya seleccionado, la S lo subraya directamente.
                if self.tool != Tool::Highlight && v.ordered().is_some_and(|(a, b)| b.0 - a.0 < 3) { self.mark_selection(); }
                self.set_tool(Tool::Highlight);
            }
            Key::ArrowDown => v.offset.y += 50.0,
            Key::ArrowUp => v.offset.y -= 50.0,
            Key::ArrowRight if wide => v.offset.x += 50.0,
            Key::ArrowLeft if wide => v.offset.x -= 50.0,
            Key::ArrowRight => self.step(1),
            Key::ArrowLeft => self.step(-1),
            Key::PageDown => v.offset.y += page_h,
            Key::PageUp => v.offset.y -= page_h,
            Key::Space => v.offset.y += if shift { -page_h } else { page_h },
            Key::Home => self.page_to(0),
            Key::End => v.offset.y = f32::MAX,
            _ => {}
        }
    }

    /// Ctrl+V sobre la pagina: pega el texto como cuadro, bajo el raton.
    fn paste(&mut self, t: String, ctx: &egui::Context) {
        let p = ctx.pointer_latest_pos().filter(|p| self.vp.contains(*p)).unwrap_or(self.vp.center());
        if self.present { return; }
        self.commit_edit();
        let vp = self.vp;
        let Some(v) = self.view.as_mut() else { return };
        let l = v.layout(vp.size(), false);
        let c = (p - vp.min + v.offset).to_pos2();
        if let Some(page) = l.rects.iter().position(|r| r.contains(c)) {
            let at = unrot_pt(((c - l.rects[page].min) / v.scale()).to_pos2(), v.sizes[page], v.rot);
            v.edit = Some(Edit { page, at, text: t.replace("\r\n", "\n"), focus: true });
            v.sel = None;
        }
    }

    // --- barra superior --------------------------------------------------

    fn toolbar(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let r = ui.max_rect();
        let y = r.center().y;
        ui.painter().rect_filled(r, 0.0, theme::bar());
        let Some(v) = self.view.as_ref() else {
            ui.painter().text(pos2(r.left() + 20.0, y), Align2::LEFT_CENTER, "visorPdf", ui_font(15.0), theme::fg());
            if icon(ui, pos2(r.right() - 28.0, y), "\u{E8E5}", "Open (Ctrl+O)", true, false) { self.pick_open(ctx); }
            if icon(ui, pos2(r.right() - 66.0, y), "\u{E790}", "Themes", true, false) { self.themes.open = !self.themes.open; }
            return;
        };
        let (n, cur, zoom, fit, undo, redo, dirty) = (v.sizes.len(), v.current, v.zoom, v.fit, v.undo, v.redo, v.dirty);
        let title = v.title.clone();
        let center_w = 526.0;
        let left = (r.center().x - center_w / 2.0).min(r.right() - 172.0 - center_w).max(r.left() + 102.0);
        if icon(ui, pos2(r.left() + 32.0, y), "\u{E700}", "Sidebar", true, false) { self.sidebar = !self.sidebar; }
        let pop = Id::new("path_popup");
        let shown = ui.memory(|m| m.is_popup_open(pop));
        let b = icon_resp(ui, pos2(r.left() + 70.0, y), "\u{E838}", "Show file path", true, shown);
        if b.clicked() { ui.memory_mut(|m| m.toggle_popup(pop)); }
        self.path_ui(ui, pop, &b);
        if left - r.left() > 168.0 {
            let g = clip(ui, &title, FontId::new(14.0, FontFamily::Name("bold".into())), left - r.left() - 102.0 - 34.0, theme::fg());
            let w = g.size().x;
            ui.painter().galley(pos2(r.left() + 102.0, y - g.size().y / 2.0), g, theme::fg());
            if dirty { ui.painter().circle_filled(pos2(r.left() + 102.0 + w + 12.0, y + 1.0), 3.5, theme::accent()); }
        }
        let sep = |ui: &Ui, x: f32| { ui.painter().vline(x, y - 10.0..=y + 10.0, Stroke::new(1.0_f32, theme::line())); };
        let mut x = left;
        // pagina
        let id = Id::new("page_field");
        if !ui.memory(|m| m.has_focus(id)) { self.page_field = (cur + 1).to_string(); }
        let fr = Rect::from_min_size(pos2(x, y - 11.0), vec2(38.0, 22.0));
        if let Some(t) = field(ui, fr, id, &mut self.page_field) {
            if let Ok(p) = t.trim().parse::<usize>() { self.page_to(p.max(1) - 1); }
        }
        ui.painter().text(pos2(x + 45.0, y), Align2::LEFT_CENTER, format!("/ {n}"), ui_font(14.0), theme::fg());
        x += 104.0;
        sep(ui, x);
        x += 24.0;
        if icon(ui, pos2(x, y), "\u{E738}", "Zoom out (Ctrl+-)", zoom > ZOOMS[0], false) { self.zoom_step(false); }
        let id = Id::new("zoom_field");
        if !ui.memory(|m| m.has_focus(id)) { self.zoom_field = format!("{:.0}%", zoom * 100.0); }
        let fr = Rect::from_min_size(pos2(x + 21.0, y - 11.0), vec2(46.0, 22.0));
        if let Some(t) = field(ui, fr, id, &mut self.zoom_field) {
            if let Ok(z) = t.trim().trim_end_matches('%').trim().replace(',', ".").parse::<f32>() {
                if let Some(v) = self.view.as_mut() { v.fit = Fit::None; }
                self.zoom_to(z / 100.0, None);
            }
        }
        x += 88.0;
        if icon(ui, pos2(x, y), "\u{E710}", "Zoom in (Ctrl++)", zoom < ZOOMS[16], false) { self.zoom_step(true); }
        x += 24.0;
        sep(ui, x);
        x += 26.0;
        let (g, tip) = if fit == Fit::Page { ("fitwidth", "Fit to width (Ctrl+\\)") } else { ("fitpage", "Fit to page (Ctrl+\\)") };
        if icon(ui, pos2(x, y), g, tip, true, false) { self.toggle_fit(); }
        x += 36.0;
        if icon(ui, pos2(x, y), "rotate", "Rotate left (Ctrl+[)", true, false) { self.rotate(3); }
        x += 26.0;
        sep(ui, x);
        x += 24.0;
        for (g, tip, t) in [("marker", "Highlight (S)", Tool::Highlight), ("Tt", "Add text", Tool::Text), ("pen", "Draw", Tool::Ink)] {
            if icon(ui, pos2(x, y), g, tip, !self.present, self.tool == t) { self.set_tool(t); }
            if t == Tool::Highlight {
                // La raya del icono enseña el color; la flecha abre la ventana para cambiarlo.
                ui.painter().rect_filled(Rect::from_min_max(pos2(x - 8.0, y + 6.5), pos2(x + 8.0, y + 9.0)), 0.0, self.marks.mark().color);
                let q = Rect::from_center_size(pos2(x + 24.0, y), vec2(14.0, 34.0));
                let resp = ui.interact(q, Id::new("mark_color"), Sense::click()).on_hover_text("Highlight color");
                if resp.hovered() || self.marks.open { ui.painter().rect_filled(q, 4.0, theme::hover(24)); }
                ui.painter().text(q.center(), Align2::CENTER_CENTER, "\u{E70D}", mdl(8.0), theme::fg());
                if resp.clicked() { self.open_marks(!self.marks.open); }
                x += 14.0;
            }
            x += 36.0;
        }
        x -= 12.0;
        sep(ui, x);
        x += 24.0;
        if icon(ui, pos2(x, y), "\u{E7A7}", "Undo (Ctrl+Z)", undo, false) { self.undo(false); }
        x += 36.0;
        if icon(ui, pos2(x, y), "\u{E7A6}", "Redo (Ctrl+Y)", redo, false) { self.undo(true); }

        let rx = r.right();
        if icon(ui, pos2(rx - 142.0, y), "\u{E790}", "Themes", true, self.themes.open) { self.open_themes(!self.themes.open); }
        if icon(ui, pos2(rx - 104.0, y), "\u{E74E}", "Save (Ctrl+S)", true, false) { self.save(false); }
        if icon(ui, pos2(rx - 66.0, y), "\u{E749}", "Print (Ctrl+P)", true, false) { self.print(ctx); }
        let mr = Rect::from_center_size(pos2(rx - 28.0, y), Vec2::splat(34.0));
        let more = ui.interact(mr, Id::new("more"), Sense::click());
        if more.hovered() { ui.painter().circle_filled(mr.center(), 17.0, theme::hover(24)); }
        for d in [-5.5, 0.0, 5.5] { ui.painter().circle_filled(mr.center() + vec2(0.0, d), 1.8, theme::fg()); }
        let pop = Id::new("more_menu");
        if more.clicked() { ui.memory_mut(|m| m.toggle_popup(pop)); }
        self.menu(ui, ctx, pop, &more);
    }

    /// Ventanita con la ruta completa del PDF que se esta viendo.
    fn path_ui(&mut self, ui: &mut Ui, pop: Id, b: &Response) {
        let Some(path) = self.view.as_ref().map(|v| v.path.display().to_string()) else { return };
        let path = path.strip_prefix(r"\\?\").unwrap_or(&path);
        let mut copied = false;
        egui::popup::popup_above_or_below_widget(ui, pop, b, egui::AboveOrBelow::Below, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
            // Una sola linea, tan larga como la ruta; solo si no cabe en la ventana se parte.
            let room = ui.ctx().screen_rect().width() - 230.0;
            let long = ui.painter().layout_no_wrap(path.to_string(), ui_font(14.0), theme::fg()).size().x > room;
            ui.horizontal(|ui| {
                let label = egui::Label::new(path).selectable(false);
                if long { ui.vertical(|ui| { ui.set_width(room); ui.add(label.wrap()); }); } else { ui.add(label.extend()); }
                copied = ui.button("Copy path").clicked();
            });
        }));
        if copied {
            ui.ctx().copy_text(path.to_string());
            ui.memory_mut(|m| m.close_popup());
            self.say("Path copied", false);
        }
    }

    fn menu(&mut self, ui: &mut Ui, ctx: &egui::Context, pop: Id, more: &Response) {
        let (two, ann) = self.view.as_ref().map_or((false, true), |v| (v.two_up, v.annots));
        let hidden = self.bar_hidden;
        let mut pick = 0;
        egui::popup::popup_above_or_below_widget(ui, pop, more, egui::AboveOrBelow::Below, egui::PopupCloseBehavior::CloseOnClick, |ui| {
            ui.set_min_width(250.0);
            ui.spacing_mut().item_spacing.y = 0.0;
            for (i, (s, k, on)) in [("Open…", "Ctrl+O", false), ("Save as…", "Ctrl+Shift+S", false), ("", "", false), ("Two-page view", "", two), ("Show annotations", "", ann), ("", "", false), ("Full screen", "F", false), ("Hide toolbar", "D", hidden), ("Themes…", "", false), ("Highlight color…", "", false), ("Text cursor color…", "", false), ("Document properties", "", false)].iter().enumerate() {
                if i == 11 && !cursor::AVAILABLE { continue; }
                if s.is_empty() { ui.separator(); continue; }
                let (r, resp) = ui.allocate_exact_size(vec2(250.0, 32.0), Sense::click());
                if resp.hovered() { ui.painter().rect_filled(r, 4.0, theme::hover(20)); }
                if *on { ui.painter().text(pos2(r.left() + 14.0, r.center().y), Align2::CENTER_CENTER, "\u{E73E}", mdl(12.0), theme::fg()); }
                ui.painter().text(pos2(r.left() + 30.0, r.center().y), Align2::LEFT_CENTER, *s, ui_font(14.0), theme::fg());
                ui.painter().text(pos2(r.right() - 8.0, r.center().y), Align2::RIGHT_CENTER, shortcut(k), ui_font(12.0), theme::dim());
                if resp.clicked() { pick = i + 1; }
            }
        });
        match pick {
            1 => self.pick_open(ctx),
            2 => self.save_as(ctx),
            4 => {
                let vp = self.vp;
                if let Some(v) = self.view.as_mut() { let p = v.current; v.two_up = !v.two_up; Self::goto(v, p, None, vp, false); }
            }
            5 => if let Some(v) = self.view.as_mut() { v.annots = !v.annots; },
            7 => self.set_present(true, ctx),
            8 => self.toggle_bar(),
            9 => self.open_themes(true),
            10 => self.open_marks(true),
            11 => self.open_cursors(),
            12 => self.dialog = Some(Dialog::Props),
            _ => {}
        }
    }

    // --- panel lateral ---------------------------------------------------

    fn side(&mut self, ui: &mut Ui, ctx: &egui::Context, wants: &mut Vec<Want>) {
        let r = ui.max_rect();
        ui.painter().rect_filled(r, 0.0, theme::side());
        ui.painter().vline(r.right() - 0.5, r.y_range(), Stroke::new(1.0_f32, theme::line()));
        let x = r.left() + 33.0;
        let has = self.view.as_ref().is_some_and(|v| !v.outline.is_empty());
        let t = self.outline_tab && has;
        ui.painter().rect_filled(Rect::from_min_size(pos2(r.left(), r.top() + if t { 70.0 } else { 10.0 }), vec2(4.0, 40.0)), 2.0, theme::accent());
        if icon(ui, pos2(x, r.top() + 30.0), "\u{E8B9}", "Thumbnails", true, !t) { self.outline_tab = false; }
        if icon(ui, pos2(x, r.top() + 90.0), "\u{E8FD}", if has { "Document outline" } else { "This document has no outline" }, has, t) { self.outline_tab = true; }
        let body = Rect::from_min_max(pos2(r.left() + STRIP_W, r.top()), r.max - vec2(2.0, 0.0));
        let mut ui = ui.new_child(egui::UiBuilder::new().id_salt(self.tab_id()).max_rect(body));
        if t { self.outline_ui(&mut ui, ctx) } else { self.thumbs_ui(&mut ui, wants) }
    }

    fn thumbs_ui(&mut self, ui: &mut Ui, wants: &mut Vec<Want>) {
        let ppp = ui.ctx().pixels_per_point();
        let follow = self.thumb_page;
        let Some(v) = self.view.as_mut() else { return };
        let mut y = 14.0;
        let items: Vec<(f32, Vec2)> = v.sizes.iter().map(|s| {
            let s = rot_size(*s, v.rot);
            let k = THUMB_W / s.x.max(s.y * 0.6);
            let o = (y, s * k);
            y += s.y * k + 44.0;
            o
        }).collect();
        let (cur, mut go) = (v.current, None);
        let moved = follow != cur;
        egui::ScrollArea::vertical().auto_shrink(false).show_viewport(ui, |ui, view| {
            ui.set_height(y);
            let o = ui.min_rect().min;
            let cx = o.x + (SIDE_W - STRIP_W) / 2.0 - 8.0;
            if moved {
                let (t, s) = items[cur];
                ui.scroll_to_rect(Rect::from_min_size(pos2(o.x, o.y + t - 10.0), vec2(10.0, s.y + 40.0)), None);
            }
            for (i, (t, s)) in items.iter().enumerate() {
                if t + s.y + 30.0 < view.top() || *t > view.bottom() { continue; }
                let r = Rect::from_min_size(pos2((cx - s.x / 2.0).round(), (o.y + t).round()), *s);
                if i == cur { ui.painter().rect_filled(r.expand(6.0), 0.0, theme::accent()); }
                ui.painter().rect_filled(r, 0.0, Color32::WHITE);
                let full = [(s.x * ppp).round() as i32, (s.y * ppp).round() as i32];
                let ver = v.versions.get(&i).copied().unwrap_or(0);
                let tex = v.thumbs.get(&i);
                if let Some(x) = tex.filter(|x| x.rot == v.rot) {
                    let dim = if i == cur { Color32::WHITE } else { Color32::from_gray(205) };
                    ui.painter().image(x.h.id(), r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), dim);
                }
                if !tex.is_some_and(|x| x.full == full && x.rot == v.rot && x.annots == v.annots && x.version >= ver) {
                    wants.push(Want::Image { kind: Kind::Thumb, page: i, full, region: [0, 0, full[0], full[1]], rot: v.rot, annots: v.annots, version: ver });
                }
                ui.painter().text(pos2(r.center().x, r.bottom() + 19.0), Align2::CENTER_CENTER, (i + 1).to_string(), ui_font(13.0), theme::fg());
                if ui.interact(r.expand(6.0), Id::new(("thumb", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand).clicked() { go = Some(i); }
            }
        });
        if v.thumbs.len() > 400 { v.thumbs.retain(|k, _| k.abs_diff(cur) < 100); }
        self.thumb_page = cur;
        if let Some(p) = go { self.page_to(p); self.thumb_page = p; }
    }

    fn outline_ui(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let Some(v) = self.view.as_mut() else { return };
        let mut rows = vec![];
        let mut skip = None;
        for (i, it) in v.outline.iter().enumerate() {
            if skip.is_some_and(|d| it.depth > d) { continue; }
            skip = v.closed.contains(&i).then_some(it.depth);
            rows.push(i);
        }
        let (mut toggle, mut go) = (None, None);
        ui.spacing_mut().item_spacing.y = 0.0;
        ui.add_space(8.0);
        egui::ScrollArea::vertical().auto_shrink(false).show_rows(ui, 30.0, rows.len(), |ui, range| {
            for &i in &rows[range] {
                let it = &v.outline[i];
                let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                if resp.hovered() { ui.painter().rect_filled(r.shrink2(vec2(2.0, 0.0)), 4.0, theme::hover(18)); }
                let x = r.left() + 22.0 + it.depth.min(8) as f32 * 14.0;
                let arrow = Rect::from_center_size(pos2(x - 10.0, r.center().y), Vec2::splat(20.0));
                if it.has_children {
                    ui.painter().text(arrow.center(), Align2::CENTER_CENTER, if v.closed.contains(&i) { "\u{E76C}" } else { "\u{E70D}" }, mdl(9.0), theme::fg());
                }
                let g = clip(ui, &it.title, ui_font(13.5), r.right() - x - 8.0, theme::fg());
                ui.painter().galley(pos2(x + 2.0, r.center().y - g.size().y / 2.0), g, theme::fg());
                if resp.clicked() {
                    if it.has_children && resp.interact_pointer_pos().is_some_and(|p| arrow.contains(p)) { toggle = Some(i); } else { go = it.target.clone(); }
                }
                resp.on_hover_text(&it.title);
            }
        });
        if let Some(i) = toggle { if !v.closed.remove(&i) { v.closed.insert(i); } }
        if let Some(t) = go { self.follow(t, ctx); }
    }

    // --- paginas ---------------------------------------------------------

    fn canvas(&mut self, ui: &mut Ui, ctx: &egui::Context, wants: &mut Vec<Want>) {
        let vp = ui.max_rect();
        self.vp = vp;
        let ppp = ctx.pixels_per_point();
        ui.painter().rect_filled(vp, 0.0, if self.present { Color32::BLACK } else { theme::bg() });
        let resp = ui.interact(vp, Id::new("canvas"), Sense::click_and_drag());
        let present = self.present;
        let Some(v) = self.view.as_mut() else { return self.empty(ui, ctx) };

        // Zoom inicial: 100 %, o lo que quepa si la ventana es mas estrecha.
        v.base_zoom = v.fit_zoom(vp.size(), false, false).min(1.0);
        if !v.started {
            v.started = true;
            if v.offset == Vec2::ZERO && v.current == 0 && v.fit == Fit::None { v.zoom = v.base_zoom; }
            let p = v.current;
            Self::goto(v, p, None, vp, present);
            if p == 0 { v.offset.y = 0.0; }
        }
        if v.fit != Fit::None {
            let z = v.fit_zoom(vp.size(), v.fit == Fit::Page, present);
            if (z - v.zoom).abs() > 1e-4 {
                let p = v.current;
                v.zoom = z;
                Self::goto(v, p, None, vp, present);
                self.zoomed_at = Instant::now();
            }
        }

        // Rueda: desplazar; Ctrl+rueda: zoom hacia el cursor.
        if resp.contains_pointer() && self.dialog.is_none() {
            let (zd, sd, hover, notch) = ctx.input(|i| (i.zoom_delta(), i.smooth_scroll_delta, i.pointer.hover_pos(), i.events.iter().find_map(|e| match e { Event::MouseWheel { delta, modifiers, .. } if !modifiers.ctrl && !modifiers.command && delta.y != 0.0 => Some(delta.y), _ => None })));
            let l = v.layout(vp.size(), present);
            let end = (l.content.y - vp.height()).max(0.0);
            // Presentando, la rueda pasa pagina; ampliada, solo al llegar al borde.
            let flip = notch.filter(|d| present && if *d < 0.0 { v.offset.y >= end - 1.0 } else { v.offset.y <= 1.0 });
            if let Some(d) = flip {
                let was = v.current;
                self.step(if d < 0.0 { 1 } else { -1 });
                // Hacia atras se entra por el final de la pagina anterior.
                if let Some(v) = self.view.as_mut() { if v.current < was { v.offset.y = f32::MAX; } }
            } else if zd != 1.0 {
                v.fit = Fit::None;
                let z = v.zoom * zd;
                self.zoom_to(z, hover);
            } else { v.offset -= sd; }
        }
        self.pointer(&resp, ctx);

        let Some(v) = self.view.as_mut() else { return };
        // Resultado de busqueda que hay que enseñar (espera a tener el texto de su pagina).
        if v.find.reveal {
            if let Some(&(p, a, b)) = v.find.hits.get(v.find.cur) {
                if let Some(t) = v.text.get(&p) {
                    v.find.reveal = false;
                    if let Some(r) = t.line_rects(a, b).first() {
                        let l = v.layout(vp.size(), false);
                        let q = l.rects[p].min + rot_pt(r.center(), v.sizes[p], v.rot).to_vec2() * v.scale();
                        let m = vec2(60.0, 80.0);
                        if !Rect::from_min_size(v.offset.to_pos2(), vp.size()).shrink2(m).contains(q) { v.offset = q.to_vec2() - vp.size() / vec2(2.0, 3.0); }
                    }
                } else { wants.push(Want::Text(p)); }
            } else { v.find.reveal = false; }
        }

        let l = v.layout(vp.size(), present);
        v.clamp(&l, vp.size());
        let off = v.offset;
        let snap = |p: Pos2| pos2((p.x * ppp).round() / ppp, (p.y * ppp).round() / ppp);
        let to_screen = |r: &Rect| Rect::from_min_size(snap(vp.min + r.min.to_vec2() - off), r.size());
        let vis: Vec<usize> = (0..l.rects.len()).filter(|i| to_screen(&l.rects[*i]).intersects(vp)).collect();
        if !present {
            let area = |i: usize| { let r = to_screen(&l.rects[i]).intersect(vp); r.width().max(0.0) * r.height().max(0.0) };
            if let Some(best) = vis.iter().copied().reduce(|a, b| if area(b) > area(a) * 1.001 { b } else { a }) { v.current = best; }
        }

        let settled = self.zoomed_at.elapsed() > Duration::from_millis(110);
        if !settled { ctx.request_repaint_after(Duration::from_millis(60)); }
        let max_side = ctx.input(|i| i.max_texture_side).min(8192) as f32;
        let target = |v: &View, i: usize| {
            let s = rot_size(v.sizes[i], v.rot) * v.scale() * ppp;
            let full = [s.x.round().max(1.0) as i32, s.y.round().max(1.0) as i32];
            let k = (MAX_PIXELS / (s.x * s.y)).sqrt().min(max_side / s.x.max(s.y)).min(1.0);
            (full, if k < 1.0 { [(s.x * k) as i32, (s.y * k) as i32] } else { full }, k < 1.0)
        };
        let painter = ui.painter().with_clip_rect(vp);
        let scale = v.scale();
        let mut later = vec![];
        for &i in &vis {
            let (full, base, capped) = target(v, i);
            let ver = v.versions.get(&i).copied().unwrap_or(0);
            let mut r = to_screen(&l.rects[i]);
            r.max = r.min + vec2(full[0] as f32, full[1] as f32) / ppp;
            if !present { painter.rect_filled(r.expand(1.0), 0.0, Color32::from_black_alpha(110)); }
            painter.rect_filled(r, 0.0, Color32::WHITE);
            let mut layers: Vec<(egui::TextureId, Rect)> = vec![];
            let tex = v.full.get(&i).filter(|t| t.rot == v.rot);
            if let Some(t) = tex { layers.push((t.h.id(), r)); }
            let fresh = tex.is_some_and(|t| t.annots == v.annots && t.version >= ver);
            if !(fresh && tex.unwrap().full == base) && (settled || tex.is_none() || !fresh) {
                wants.push(Want::Image { kind: Kind::Full, page: i, full: base, region: [0, 0, base[0], base[1]], rot: v.rot, annots: v.annots, version: ver });
            }
            if capped {
                let seen = r.intersect(vp);
                let px = |a: f32, lo: f32| ((a - lo) * ppp).round() as i32;
                let need = [px(seen.left(), r.left()).max(0), px(seen.top(), r.top()).max(0), px(seen.right(), r.left()).min(full[0]), px(seen.bottom(), r.top()).min(full[1])];
                let t = v.patch.get(&i).filter(|t| t.rot == v.rot && t.full == full);
                if let Some(t) = t {
                    let g = t.region.map(|q| q as f32 / ppp);
                    layers.push((t.h.id(), Rect::from_min_size(r.min + vec2(g[0], g[1]), vec2(g[2], g[3]))));
                }
                let ok = t.is_some_and(|t| t.annots == v.annots && t.version >= ver && t.region[0] <= need[0] && t.region[1] <= need[1] && t.region[0] + t.region[2] >= need[2] && t.region[1] + t.region[3] >= need[3]);
                if !ok && settled && need[2] > need[0] && need[3] > need[1] {
                    let (mx, my) = ((need[2] - need[0]) / 4, (need[3] - need[1]) / 4);
                    let (x0, y0) = ((need[0] - mx).max(0), (need[1] - my).max(0));
                    let (x1, y1) = ((need[2] + mx).min(full[0]), (need[3] + my).min(full[1]));
                    wants.push(Want::Image { kind: Kind::Patch, page: i, full, region: [x0, y0, x1 - x0, y1 - y0], rot: v.rot, annots: v.annots, version: ver });
                }
            } else { v.patch.remove(&i); }
            for (id, lr) in &layers { painter.image(*id, *lr, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE); }

            // Multiplicar: se repinta el trozo de pagina tintado, asi la letra queda intacta debajo.
            let (size, rot) = (v.sizes[i], v.rot);
            let at = |p: Pos2| r.min + rot_pt(p, size, rot).to_vec2() * scale;
            let tint = |q: &Rect, c: Color32| {
                let s = Rect::from_two_pos(at(q.min), at(q.max));
                if layers.is_empty() { painter.rect_filled(s, 0.0, c.gamma_multiply(0.5)); }
                for (id, lr) in &layers {
                    let s = s.intersect(*lr);
                    if s.is_positive() {
                        let uv = Rect::from_min_max(((s.min - lr.min) / lr.size()).to_pos2(), ((s.max - lr.min) / lr.size()).to_pos2());
                        painter.image(*id, s, uv, c);
                    }
                }
            };
            let paint = |q: &Rect, m: Mark| if m.under { tint(q, m.color) } else { painter.rect_filled(Rect::from_two_pos(at(q.min), at(q.max)), 0.0, marks::over(m.color)); };
            if let Some(t) = v.text.get(&i) {
                for (k, h) in v.find.hits.iter().enumerate().skip(v.find.hits.partition_point(|h| h.0 < i)).take_while(|(_, h)| h.0 == i) {
                    for q in t.line_rects(h.1, h.2) { tint(&q, if k == v.find.cur { FOUND_NOW } else { FOUND }); }
                }
                if let Some((a, b)) = v.range_on(i) {
                    let mark = matches!(self.drag, Some(Drag::Select { mark: true }));
                    for q in t.line_rects(a, b) { if mark { paint(&q, self.marks.mark()) } else { tint(&q, SELECT) } }
                }
            } else { wants.push(Want::Text(i)); }
            for p in v.pending.iter().filter(|p| p.page == i) {
                match &p.what {
                    Shown::Mark(rs, m) => for q in rs { paint(q, *m); },
                    Shown::Ink(pts, w, c) => draw_ink(&painter, pts.iter().map(|p| at(*p)).collect(), w * scale, *c),
                    Shown::Text(p, t, s, c) => { painter.text(at(*p), Align2::LEFT_TOP, t, FontId::new(s * scale, FontFamily::Name("page".into())), *c); }
                }
            }
            if let Some(Drag::Ink { page, pts }) = &self.drag {
                if *page == i { draw_ink(&painter, pts.iter().map(|p| at(*p)).collect(), self.pen * scale, self.color); }
            }
        }
        // Paginas vecinas por adelantado.
        if let (Some(a), Some(b)) = (vis.first(), vis.last()) {
            let near = if present { vec![v.current + 1] } else { vec![b + 1, a.wrapping_sub(1)] };
            for i in near.into_iter().filter(|i| *i < v.sizes.len() && settled) {
                let (_, base, _) = target(v, i);
                let ver = v.versions.get(&i).copied().unwrap_or(0);
                if !v.full.get(&i).is_some_and(|t| t.full == base && t.rot == v.rot && t.annots == v.annots && t.version >= ver) {
                    later.push(Want::Image { kind: Kind::Full, page: i, full: base, region: [0, 0, base[0], base[1]], rot: v.rot, annots: v.annots, version: ver });
                }
            }
            let (a, b) = (a.saturating_sub(2), b + 2);
            v.full.retain(|k, _| (a..=b).contains(k));
            v.patch.retain(|k, _| vis.contains(k));
        }
        wants.extend(later);
        if let Some(a) = &self.auto {
            // Marca de partida: un circulo con un punto y flechas hacia donde se puede ir.
            let (c, ink) = (a.from, Color32::from_gray(70));
            painter.circle(c, 15.0, Color32::from_white_alpha(235), Stroke::new(1.0_f32, Color32::from_gray(130)));
            painter.circle_filled(c, 2.0, ink);
            for (on, n) in [(l.content.y > vp.height() + 1.0, vec2(0.0, 1.0)), (l.content.x > vp.width() + 1.0, vec2(1.0, 0.0))] {
                for n in [n, -n] { if on { painter.add(Shape::convex_polygon(vec![c + n * 11.0, c + n * 6.5 + n.rot90() * 4.0, c + n * 6.5 - n.rot90() * 4.0], ink, Stroke::NONE)); } }
            }
        }

        self.blockers.clear();
        self.edit_ui(ui, &l, &to_screen);
        if !present {
            self.scrollbars(ui, &l);
            self.tool_bar(ui);
            self.find_ui(ui);
        }
    }

    fn empty(&mut self, ui: &mut Ui, ctx: &egui::Context) {
        let c = self.vp.center();
        if !self.tabs.is_empty() { ui.painter().text(c, Align2::CENTER_CENTER, "Opening…", ui_font(16.0), theme::dim()); return; }
        ui.painter().text(c - vec2(0.0, 40.0), Align2::CENTER_CENTER, "Drop one or more PDFs here", ui_font(20.0), theme::fg());
        if ui.put(Rect::from_center_size(c + vec2(0.0, 12.0), vec2(180.0, 36.0)), egui::Button::new(shortcut("Open… (Ctrl+O)"))).clicked() { self.pick_open(ctx); }
    }

    fn edit_ui(&mut self, ui: &mut Ui, l: &Layout, to_screen: &dyn Fn(&Rect) -> Rect) {
        let (font, color, vp) = (self.font, self.color, self.vp);
        let Some(v) = self.view.as_mut() else { return };
        let (scale, rot) = (v.scale(), v.rot);
        let Some(e) = v.edit.as_mut() else { return };
        let p = to_screen(&l.rects[e.page]).min + rot_pt(e.at, v.sizes[e.page], rot).to_vec2() * scale;
        let f = FontId::new(font * scale, FontFamily::Name("page".into()));
        let g = ui.fonts(|x| x.layout_no_wrap(format!("{} ", e.text), f.clone(), color));
        let r = Rect::from_min_size(p, vec2(g.size().x.max(60.0) + f.size, g.size().y.max(f.size * 1.15)));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
        child.set_clip_rect(vp);
        child.visuals_mut().text_cursor.stroke = Stroke::new(1.5_f32, color);
        let id = Id::new("edit_box");
        child.put(r, egui::TextEdit::multiline(&mut e.text).id(id).font(f).text_color(color).frame(false).margin(egui::Margin::ZERO).desired_width(f32::INFINITY).desired_rows(1));
        if std::mem::take(&mut e.focus) { ui.memory_mut(|m| m.request_focus(id)); }
        ui.painter().with_clip_rect(vp).rect_stroke(r.expand(3.0), 2.0, Stroke::new(1.0_f32, theme::accent()), StrokeKind::Outside);
        self.blockers.push(r.expand(3.0));
    }

    fn scrollbars(&mut self, ui: &mut Ui, l: &Layout) {
        let vp = self.vp;
        let Some(v) = self.view.as_mut() else { return };
        for vertical in [true, false] {
            let (len, total, pos) = if vertical { (vp.height(), l.content.y, v.offset.y) } else { (vp.width() - SCROLL_W, l.content.x, v.offset.x) };
            let view = if vertical { vp.height() } else { vp.width() };
            if total <= view + 1.0 { continue; }
            let track = if vertical { Rect::from_min_max(pos2(vp.right() - SCROLL_W, vp.top()), vp.max) } else { Rect::from_min_max(pos2(vp.left(), vp.bottom() - SCROLL_W), pos2(vp.right() - SCROLL_W, vp.bottom())) };
            let h = (len * view / total).max(28.0);
            let run = len - h;
            let t = pos / (total - view) * run;
            let th = if vertical { Rect::from_min_size(track.min + vec2(3.0, t), vec2(SCROLL_W - 6.0, h)) } else { Rect::from_min_size(track.min + vec2(t, 3.0), vec2(h, SCROLL_W - 6.0)) };
            let r = ui.interact(track, Id::new(("scroll", vertical)), Sense::click_and_drag());
            self.blockers.push(track);
            let along = |p: Pos2| if vertical { p.y - track.top() } else { p.x - track.left() };
            if r.is_pointer_button_down_on() {
                if let Some(p) = ui.input(|i| i.pointer.interact_pos()).map(along) {
                    let grab = match &self.drag {
                        Some(Drag::ScrollV { grab } | Drag::ScrollH { grab }) => *grab,
                        _ => {
                            let g = if p >= t && p <= t + h { p - t } else { h / 2.0 };
                            self.drag = Some(if vertical { Drag::ScrollV { grab: g } } else { Drag::ScrollH { grab: g } });
                            g
                        }
                    };
                    let o = ((p - grab) / run).clamp(0.0, 1.0) * (total - view);
                    if vertical { v.offset.y = o } else { v.offset.x = o }
                    ui.ctx().request_repaint();
                }
            }
            let hot = r.hovered() || r.is_pointer_button_down_on();
            ui.painter().rect_filled(th, 4.0, theme::thumb(hot));
        }
    }

    /// Opciones de dibujo y texto. Subrayar no muestra nada: solo se subraya.
    fn tool_bar(&mut self, ui: &mut Ui) {
        if self.tool != Tool::Ink && self.tool != Tool::Text { return; }
        let ink = self.tool == Tool::Ink;
        let w = 340.0;
        let r = Rect::from_min_size(pos2(self.vp.center().x - w / 2.0, self.vp.top() + 8.0), vec2(w, 42.0));
        ui.interact(r, Id::new("toolopts"), Sense::click_and_drag());
        self.blockers.push(r);
        ui.painter().rect_filled(r, 8.0, theme::popup());
        ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0_f32, theme::line()), StrokeKind::Inside);
        let mut x = r.left() + 24.0;
        let y = r.center().y;
        for (i, c) in COLORS.iter().enumerate() {
            let q = Rect::from_center_size(pos2(x, y), Vec2::splat(24.0));
            if ui.interact(q, Id::new(("col", i)), Sense::click()).clicked() { self.color = *c; self.eraser = false; }
            if self.color == *c && !self.eraser { ui.painter().circle_stroke(q.center(), 11.0, Stroke::new(2.0_f32, theme::accent())); }
            ui.painter().circle(q.center(), 8.0, *c, Stroke::new(1.0_f32, Color32::from_gray(150)));
            x += 28.0;
        }
        x += 8.0;
        let sizes = if ink { [1.0, 2.0, 4.0] } else { [10.0, 14.0, 22.0] };
        for (i, s) in sizes.iter().enumerate() {
            let q = Rect::from_center_size(pos2(x, y), Vec2::splat(26.0));
            let on = if ink { self.pen == *s } else { self.font == *s };
            if ui.interact(q, Id::new(("size", i)), Sense::click()).clicked() { if ink { self.pen = *s; self.eraser = false; } else { self.font = *s; } }
            if on { ui.painter().rect_filled(q, 4.0, theme::active()); }
            if ink { ui.painter().circle_filled(q.center(), 2.0 + s, theme::fg()); } else { ui.painter().text(q.center(), Align2::CENTER_CENTER, "A", ui_font(11.0 + i as f32 * 4.0), theme::fg()); }
            x += 30.0;
        }
        x += 12.0;
        let q = Rect::from_center_size(pos2(x, y), Vec2::splat(28.0));
        let resp = ui.interact(q, Id::new("eraser"), Sense::click()).on_hover_text("Erase a drawing or text");
        if resp.clicked() { self.commit_edit(); self.eraser = !self.eraser; }
        if self.eraser { ui.painter().rect_filled(q, 4.0, theme::active()); }
        ui.painter().text(q.center(), Align2::CENTER_CENTER, "\u{E75C}", mdl(16.0), theme::fg());
    }

    fn find_ui(&mut self, ui: &mut Ui) {
        let r = Rect::from_min_size(pos2(self.vp.right() - 372.0, self.vp.top() + 8.0), vec2(350.0, 44.0));
        let Some(v) = self.view.as_mut() else { return };
        if !v.find.open { return; }
        ui.interact(r, Id::new("findbox"), Sense::click_and_drag());
        self.blockers.push(r);
        ui.painter().rect_filled(r, 8.0, theme::popup());
        ui.painter().rect_stroke(r, 8.0, Stroke::new(1.0_f32, theme::line()), StrokeKind::Inside);
        let id = Id::new("find_field");
        let y = r.center().y;
        let f = &mut v.find;
        let resp = ui.put(Rect::from_min_size(pos2(r.left() + 10.0, y - 12.0), vec2(158.0, 24.0)), egui::TextEdit::singleline(&mut f.query).id(id).frame(false).hint_text("Find").font(ui_font(14.0)));
        if std::mem::take(&mut f.focus) {
            ui.memory_mut(|m| m.request_focus(id));
            let mut st = egui::TextEdit::load_state(ui.ctx(), id).unwrap_or_default();
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(f.query.chars().count()))));
            st.store(ui.ctx(), id);
        }
        if resp.changed() {
            f.id += 1;
            f.done = false;
            f.hits.clear();
            self.eng.send(Cmd::Search { id: f.id, query: f.query.clone() });
        }
        let label = if f.query.trim().is_empty() { String::new() } else if !f.done { "…".into() } else if f.hits.is_empty() { "0/0".into() } else { format!("{}/{}", f.cur + 1, f.hits.len()) };
        ui.painter().text(pos2(r.right() - 116.0, y), Align2::RIGHT_CENTER, label, ui_font(13.0), theme::dim());
        let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let shift = ui.input(|i| i.modifiers.shift);
        let mut go = enter.then_some(shift);
        if enter { ui.memory_mut(|m| m.request_focus(id)); }
        if icon(ui, pos2(r.right() - 92.0, y), "\u{E70E}", "Previous (Shift+F3)", true, false) { go = Some(true); }
        if icon(ui, pos2(r.right() - 57.0, y), "\u{E70D}", "Next (F3)", true, false) { go = Some(false); }
        if icon(ui, pos2(r.right() - 22.0, y), "\u{E711}", "Close (Esc)", true, false) { *f = Find { id: f.id + 1, ..Default::default() }; }
        if let Some(b) = go { self.find_step(b); }
    }

    // --- raton sobre la pagina -------------------------------------------

    fn pointer(&mut self, resp: &Response, ctx: &egui::Context) {
        let vp = self.vp;
        let present = self.present;
        let Some(v) = self.view.as_mut() else { return };
        let l = v.layout(vp.size(), present);
        let off = v.offset;
        let scale = v.scale();
        // Pagina y punto (en espacio de vista) bajo una posicion de pantalla.
        let locate = |v: &View, p: Pos2, strict: bool| -> Option<(usize, Pos2)> {
            let c = (p - vp.min + off).to_pos2();
            let i = match l.rects.iter().position(|r| r.contains(c)) {
                Some(i) => i,
                None if strict => return None,
                None => (0..l.rects.len()).min_by(|a, b| l.rects[*a].distance_sq_to_pos(c).total_cmp(&l.rects[*b].distance_sq_to_pos(c)))?,
            };
            Some((i, unrot_pt(((c - l.rects[i].min) / scale).to_pos2(), v.sizes[i], v.rot)))
        };
        let caret = |v: &View, p: Pos2| -> Option<Caret> {
            let (i, q) = locate(v, p, false)?;
            v.text.get(&i).map(|t| (i, t.caret(q)))
        };
        let (pos, pressed, middle, down, released, shift) = ctx.input(|i| (i.pointer.latest_pos(), i.pointer.primary_pressed(), i.pointer.button_pressed(egui::PointerButton::Middle), i.pointer.any_down(), i.pointer.any_released(), i.modifiers.shift));
        if let Some(a) = self.auto.as_mut() {
            let (stop, up, focused, dt) = ctx.input(|i| (i.pointer.any_pressed() || i.events.iter().any(|e| matches!(e, Event::MouseWheel { .. })), i.pointer.button_released(egui::PointerButton::Middle), i.focused, i.stable_dt.min(0.1)));
            a.last = pos.unwrap_or(a.last);
            let d = a.last - a.from;
            // Pulsar y soltar lo deja puesto hasta otro clic; arrastrar lo para al soltar.
            a.moved |= a.held && (auto_speed(d.x) != 0.0 || auto_speed(d.y) != 0.0);
            let dragged = up && a.held && a.moved;
            if up { a.held = false; }
            // El clic que lo para no hace nada mas.
            if stop || dragged || !focused || self.dialog.is_some() { self.auto = None; return; }
            let s = vec2(if l.content.x > vp.width() + 1.0 { auto_speed(d.x) } else { 0.0 }, if l.content.y > vp.height() + 1.0 { auto_speed(d.y) } else { 0.0 });
            if s != Vec2::ZERO {
                v.offset += s * dt;
                ctx.request_repaint();
            }
            ctx.set_cursor_icon(CursorIcon::AllScroll);
            return;
        }
        let Some(pos) = pos else { return };
        let free = resp.contains_pointer() && self.dialog.is_none() && !self.blockers.iter().any(|b| b.contains(pos));
        let here = locate(v, pos, true);
        if free || v.edit.is_some() {
            let c = (pos - vp.min + off).to_pos2();
            self.on_light = l.rects.iter().position(|r| r.contains(c)).map_or(theme::light(theme::bg()), |i| {
                let uv = ((c - l.rects[i].min) / l.rects[i].size()).to_pos2();
                v.full.get(&i).filter(|t| t.rot == v.rot).and_then(|t| t.light.as_ref()).is_none_or(|t| t.at(uv))
            });
        }
        let over_text = here.is_some_and(|(i, p)| v.text.get(&i).is_some_and(|t| t.over_text(p)));
        let link = here.and_then(|(i, p)| v.text.get(&i)?.links.iter().find(|k| k.0.expand(2.5).contains(p)).map(|k| k.1.clone()));
        let zoomed = if present { l.content.x > vp.width() + 1.0 || l.content.y > vp.height() + 1.0 } else { v.zoom > v.base_zoom + 0.001 || l.content.x > vp.width() + 1.0 };

        let room = [l.content.x > vp.width() + 1.0, l.content.y > vp.height() + 1.0];
        if middle && free && self.auto.is_none() && (room[0] || room[1]) {
            self.drag = None;
            self.auto = Some(Auto { from: pos, last: pos, held: true, moved: false });
            ctx.set_cursor_icon(CursorIcon::AllScroll);
            return;
        }
        if pressed && free {
            ctx.memory_mut(|m| if let Some(f) = m.focused() { m.surrender_focus(f) });
            self.press = pos;
            if v.edit.is_some() { self.drag = None; self.commit_edit(); return; }
            let multi = !present && self.tool == Tool::None && (resp.double_clicked() || resp.triple_clicked());
            self.drag = Some(match self.tool {
                Tool::Highlight => match caret(v, pos) { Some(c) => { v.sel = Some((c, c)); Drag::Select { mark: true } } None => Drag::Press },
                Tool::Ink if !self.eraser => match here { Some((page, p)) => Drag::Ink { page, pts: vec![p] }, None => Drag::Press },
                Tool::Ink | Tool::Text => Drag::Press,
                Tool::None if (present && !zoomed) || multi => Drag::Press,
                // Por defecto el clic arrastra la hoja; sin zoom, sobre texto, selecciona. Mayus siempre selecciona.
                Tool::None if shift || (over_text && !zoomed && link.is_none()) => match caret(v, pos) {
                    Some(c) => { let a = if shift { v.sel.map_or(c, |s| s.0) } else { c }; v.sel = Some((a, c)); Drag::Select { mark: false } }
                    None => Drag::Press,
                },
                Tool::None => Drag::Pan { from: pos, off: v.offset },
            });
        }
        let moved = pos.distance(self.press) > 3.0;
        if down {
            match &mut self.drag {
                Some(Drag::Pan { from, off }) => v.offset = *off - (pos - *from),
                Some(Drag::Select { .. }) => {
                    if moved { if let (Some(c), Some(s)) = (caret(v, pos), v.sel.as_mut()) { s.1 = c; } }
                    // Seguir bajando al llegar al borde.
                    let d = (pos.y - vp.bottom() + 12.0).max(0.0) - (vp.top() + 12.0 - pos.y).max(0.0);
                    if d != 0.0 && moved { v.offset.y += d * 0.5; ctx.request_repaint(); }
                }
                Some(Drag::Ink { page, pts }) => {
                    let r = l.rects[*page];
                    let c = (pos - vp.min + off).to_pos2();
                    let p = unrot_pt(((r.clamp(c) - r.min) / scale).to_pos2(), v.sizes[*page], v.rot);
                    if pts.last().is_none_or(|q| q.distance(p) * scale > 1.2) { pts.push(p); }
                }
                _ => {}
            }
        }
        if released && !down {
            match self.drag.take() {
                Some(Drag::Select { mark: true }) => {
                    if moved && v.ordered().is_some() { self.mark_selection(); }
                    else {
                        v.sel = None;
                        // Un clic sobre algo subrayado lo quita.
                        if let (false, Some((i, p))) = (moved, here) { self.eng.send(Cmd::Erase(i, p, Erase::Highlight)); }
                    }
                }
                Some(Drag::Ink { page, pts }) => {
                    v.dirty = true;
                    v.pending.push(Pending { page, what: Shown::Ink(pts.clone(), self.pen, self.color), version: None });
                    self.eng.send(Cmd::Ink(InkStroke { page, pts, width: self.pen, color: self.color }));
                }
                Some(Drag::Select { mark: false }) if !moved && !shift => v.sel = None,
                Some(Drag::Pan { .. }) if !moved => {
                    v.sel = None;
                    if let Some(t) = link { self.follow(t, ctx); return; }
                }
                Some(Drag::Press) if !moved => match (self.tool, here) {
                    (Tool::Text | Tool::Ink, Some((i, p))) if self.eraser => self.eng.send(Cmd::Erase(i, p, Erase::Drawn)),
                    (Tool::Text, Some((page, at))) if free => {
                        let up = vec2(0.0, self.font * 0.6); // el clic queda a media altura de la letra
                        let at = unrot_pt(rot_pt(at, v.sizes[page], v.rot) - up, v.sizes[page], v.rot);
                        v.edit = Some(Edit { page, at, text: String::new(), focus: true });
                    }
                    (Tool::None, _) if present => match &link { Some(t) => self.follow(t.clone(), ctx), None => self.step(1) },
                    _ => {}
                },
                _ => {}
            }
            let Some(v) = self.view.as_mut() else { return };
            if self.tool == Tool::None && !present && free {
                if let Some((i, p)) = here {
                    let t = v.text.get(&i);
                    let r = if resp.triple_clicked() { t.and_then(|t| t.line(p)) } else if resp.double_clicked() { t.and_then(|t| t.word(p)) } else { None };
                    if let Some((a, b)) = r { v.sel = Some(((i, a), (i, b))); }
                }
            }
        }
        // cursor
        let grabbing = matches!(self.drag, Some(Drag::Pan { .. })) && moved;
        if grabbing { ctx.set_cursor_icon(CursorIcon::Grabbing); }
        else if free {
            ctx.set_cursor_icon(match self.tool {
                Tool::Highlight => CursorIcon::Text,
                Tool::Text | Tool::Ink if self.eraser => CursorIcon::PointingHand,
                Tool::Text => CursorIcon::Text,
                Tool::Ink => CursorIcon::Crosshair,
                Tool::None if link.is_some() => CursorIcon::PointingHand,
                Tool::None if present && !zoomed => CursorIcon::Default,
                Tool::None if shift || matches!(self.drag, Some(Drag::Select { .. })) || (over_text && !zoomed) => CursorIcon::Text,
                Tool::None if zoomed => CursorIcon::Grab,
                Tool::None => CursorIcon::Default,
            });
        }
    }

    // --- dialogos --------------------------------------------------------

    fn dialogs(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.dialog.take() else { return };
        let mut keep = true;
        let name = self.view.as_ref().map(|v| v.path.file_name().unwrap_or_default().to_string_lossy().into_owned()).unwrap_or_default();
        let esc = ctx.input(|i| i.key_pressed(Key::Escape));
        let frame = egui::Frame::new().fill(theme::popup()).corner_radius(CornerRadius::same(10)).inner_margin(22.0);
        let mut act: Option<u8> = None;
        egui::Modal::new(Id::new("dlg")).frame(frame).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.spacing_mut().item_spacing.y = 10.0;
            let buttons = |ui: &mut Ui, list: &[(&str, u8)], act: &mut Option<u8>| {
                ui.add_space(8.0);
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 32.0), egui::Layout::right_to_left(egui::Align::Center), |ui| for (s, k) in list { if ui.button(*s).clicked() { *act = Some(*k); } });
            };
            match &mut d {
                Dialog::Unsaved(_) => {
                    ui.heading("Save changes?");
                    ui.label(format!("You have changed “{name}”. If you don't save, your changes will be lost."));
                    buttons(ui, &[("Save", 1), ("Don't save", 2), ("Cancel", 0)], &mut act);
                    if ui.input(|i| i.key_pressed(Key::Enter)) { act = Some(1); }
                }
                Dialog::Conflict => {
                    ui.heading("The file has changed on disk");
                    ui.label("Another program has modified it since you opened it. If you save, that version will be lost.");
                    buttons(ui, &[("Overwrite", 1), ("Cancel", 0)], &mut act);
                }
                Dialog::Reload => {
                    ui.heading("Reload and lose your changes?");
                    ui.label(format!("You have changed “{name}” without saving. If you reload it, your changes will be lost."));
                    buttons(ui, &[("Reload", 1), ("Cancel", 0)], &mut act);
                }
                Dialog::Password { path, text, retry } => {
                    ui.heading("This PDF is protected");
                    ui.label(format!("{} “{}”.", if *retry { "Wrong password. Try again for" } else { "Enter the password to open" }, path.file_name().unwrap_or_default().to_string_lossy()));
                    let r = ui.add(egui::TextEdit::singleline(text).password(true).desired_width(f32::INFINITY));
                    if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) { act = Some(1); } else if !r.has_focus() { r.request_focus(); }
                    buttons(ui, &[("Open", 1), ("Cancel", 0)], &mut act);
                }
                Dialog::Props => {
                    ui.heading("Document properties");
                    egui::Grid::new("props").num_columns(2).spacing([18.0, 7.0]).show(ui, |ui| {
                        for (k, t) in self.view.iter().flat_map(|v| &v.props) {
                            ui.colored_label(theme::soft(), *k);
                            ui.add(egui::Label::new(t).wrap());
                            ui.end_row();
                        }
                    });
                    buttons(ui, &[("Close", 0)], &mut act);
                }
                Dialog::Failed(e) => {
                    ui.heading("Something went wrong");
                    ui.label(e.as_str());
                    buttons(ui, &[("OK", 0)], &mut act);
                }
            }
        });
        if esc { act = Some(0); }
        if let Some(a) = act {
            keep = false;
            match (a, &mut d) {
                (1, Dialog::Unsaved(_)) => {
                    let Dialog::Unsaved(x) = d else { unreachable!() };
                    self.after = Some((self.tab_id(), x));
                    self.save(false);
                    return;
                }
                (2, Dialog::Unsaved(_)) => {
                    let Dialog::Unsaved(x) = d else { unreachable!() };
                    if let Some(v) = self.view.as_mut() { v.discard = true; }
                    self.perform(x);
                    return;
                }
                (1, Dialog::Conflict) => self.save(true),
                (1, Dialog::Reload) => self.eng.send(Cmd::Reload { force: true }),
                (1, Dialog::Password { path, text, .. }) => { let (p, t) = (path.clone(), std::mem::take(text)); self.eng.send(Cmd::Open { path: p, password: Some(t) }); }
                (_, Dialog::Conflict | Dialog::Unsaved(_)) => self.cancel_quit(),
                (_, Dialog::Password { .. }) => self.remove_tab(self.active),
                _ => {}
            }
        }
        if keep { self.dialog = Some(d); }
    }

    fn toast_ui(&mut self, ctx: &egui::Context) {
        let Some((s, t, bad)) = &self.toast else { return };
        let left = Duration::from_millis(if *bad { 6000 } else { 1800 }).saturating_sub(t.elapsed());
        if left.is_zero() { self.toast = None; return; }
        ctx.request_repaint_after(left);
        let p = ctx.layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("toast")));
        let g = p.layout(s.clone(), ui_font(14.0), if *bad { Color32::WHITE } else { theme::fg() }, 600.0);
        let r = Rect::from_center_size(pos2(self.vp.center().x, self.vp.bottom() - 40.0), g.size() + vec2(32.0, 18.0));
        p.rect_filled(r, 8.0, if *bad { Color32::from_rgb(140, 40, 35) } else { theme::popup() });
        if !*bad { p.rect_stroke(r, 8.0, Stroke::new(1.0_f32, theme::line()), StrokeKind::Inside); }
        p.galley(r.center() - g.size() / 2.0, g, theme::fg());
    }
}

/// Campo numerico de la barra; devuelve el texto al pulsar Intro.
fn field(ui: &mut Ui, r: Rect, id: Id, s: &mut String) -> Option<String> {
    ui.painter().rect_filled(r, 0.0, theme::field());
    let resp = ui.put(r, egui::TextEdit::singleline(s).id(id).frame(false).margin(egui::Margin::ZERO).horizontal_align(egui::Align::Center).vertical_align(egui::Align::Center).font(ui_font(14.0)).desired_width(r.width()));
    if resp.gained_focus() {
        if let Some(mut st) = egui::TextEdit::load_state(ui.ctx(), id) {
            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(0), egui::text::CCursor::new(s.chars().count()))));
            st.store(ui.ctx(), id);
        }
    }
    (resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))).then(|| s.clone())
}

fn draw_ink(p: &egui::Painter, pts: Vec<Pos2>, w: f32, c: Color32) {
    if let Some(a) = pts.first() { p.circle_filled(*a, w / 2.0, c); }
    if let Some(b) = pts.last() { p.circle_filled(*b, w / 2.0, c); }
    p.add(Shape::line(pts, Stroke::new(w, c)));
}

impl eframe::App for App {
    #[cfg(feature = "uitest")]
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        if let Some(s) = self.script.as_mut() { s.feed(ctx, raw); }
    }

    fn update(&mut self, ctx: &egui::Context, _f: &mut eframe::Frame) {
        #[cfg(feature = "uitest")]
        crate::script::Script::shots(ctx);
        self.replies(ctx);
        self.on_light = theme::light(theme::field());
        if ctx.input(|i| i.viewport().close_requested()) && !self.quit {
            self.commit_edit();
            if (0..self.tabs.len()).any(|i| self.tab_view(i).is_some_and(|v| v.dirty)) {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.cancel_quit();
                self.quit_step();
            }
        }
        #[cfg(target_os = "macos")]
        crate::mac::DIRTY.store((0..self.tabs.len()).any(|i| self.tab_view(i).is_some_and(|v| v.dirty || v.edit.is_some())), std::sync::atomic::Ordering::Relaxed);
        self.incoming.extend(self.outside.try_iter());
        self.incoming.extend(ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect::<Vec<_>>()));
        if self.dialog.is_none() && !self.incoming.is_empty() { let p = std::mem::take(&mut self.incoming); self.open_all(p); }
        self.keys(ctx);

        let mut wants = vec![];
        let none = egui::Frame::NONE;
        // Sin ningun PDF abierto la barra se ve siempre.
        let docked = !self.present && (!self.bar_hidden || self.tabs.is_empty());
        if docked && self.tabs.len() > 1 { egui::TopBottomPanel::top("tabs").exact_height(TABS_H).frame(none).show_separator_line(false).show(ctx, |ui| self.tabs_ui(ui, ctx)); }
        if docked { egui::TopBottomPanel::top("bar").exact_height(BAR_H).frame(none).show_separator_line(false).show(ctx, |ui| self.toolbar(ui, ctx)); }
        let mut low = vec![];
        if !self.present && self.sidebar && self.view.is_some() {
            egui::SidePanel::left("side").exact_width(SIDE_W).resizable(false).frame(none).show_separator_line(false).show(ctx, |ui| self.side(ui, ctx, &mut low));
        }
        egui::CentralPanel::default().frame(none).show(ctx, |ui| self.canvas(ui, ctx, &mut wants));
        if !self.present && !docked { self.peek_bar(ctx); }
        self.dialogs(ctx);
        if !self.present { let y = self.vp.top() + 12.0; self.themes.ui(ctx, y); if self.view.is_some() { self.marks.ui(ctx, y); self.cursors.ui(ctx, y); } }
        self.toast_ui(ctx);
        wants.extend(low); // las miniaturas, al final
        self.eng.want(wants);

        let t = self.view.as_ref().map_or("visorPdf".to_string(), |v| format!("{}{} - visorPdf", if v.dirty { "● " } else { "" }, v.path.file_name().unwrap_or_default().to_string_lossy()));
        if t != self.win_title { ctx.send_viewport_cmd(ViewportCommand::Title(t.clone())); self.win_title = t; }
        #[cfg(any(windows, target_os = "macos"))]
        cursor::show(self.hwnd, ctx.output(|o| o.cursor_icon) == CursorIcon::Text, self.cursors.color(self.on_light));
        crate::wait_screen();
    }
}
