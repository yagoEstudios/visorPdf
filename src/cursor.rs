//! Cursor de texto propio, en el color elegido y con borde de contraste. El de Windows no
//! tiene color, invierte lo que hay debajo, y sobre esta ventana puede salir blanco sobre blanco.
//! Lo mueve el sistema, no se dibuja con la interfaz.
use crate::theme::{accent, config_file, from_hex, hsv, light, line, soft, to_hex, wheel};
use eframe::egui::{self, pos2, vec2, Color32, Id, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};

#[cfg(any(windows, target_os = "macos"))]
pub use native::{install, show};

/// En Linux el cursor es el del tema del escritorio: no hay forma de cambiarlo desde aqui.
pub const AVAILABLE: bool = cfg!(any(windows, target_os = "macos"));

/// El primero, "Automatic", es negro sobre claro y blanco sobre oscuro.
const PRESETS: [(&str, Color32); 7] = [
    ("Automatic", Color32::BLACK),
    ("Black", Color32::BLACK),
    ("White", Color32::WHITE),
    ("Red", Color32::from_rgb(229, 57, 53)),
    ("Green", Color32::from_rgb(0, 150, 80)),
    ("Blue", Color32::from_rgb(30, 110, 255)),
    ("Pink", Color32::from_rgb(236, 64, 160)),
];
const AUTO: usize = 0;
const CUSTOM: usize = PRESETS.len();

/// Color del borde: siempre el contrario al del cursor.
fn edge(c: Color32) -> Color32 { if light(c) { Color32::BLACK } else { Color32::WHITE } }

/// Dibujo de la I a escala k: ancho, alto y, por pixel, 0 = nada, 1 = borde, 2 = color.
fn shape(k: f32) -> (i32, i32, Vec<u8>) {
    let px = |v: f32| (v * k).round().max(1.0) as i32;
    let (stem, side, tall, edge) = (px(1.4), px(3.0), px(17.0), px(1.0));
    let (w, h) = (stem + 2 * (side + edge), tall + 2 * edge);
    // Palo central y remates, agrandados g pixeles por cada lado.
    let inside = |x: i32, y: i32, g: i32| {
        let col = |a: i32, b: i32| x >= a - g && x < b + g;
        let row = |a: i32, b: i32| y >= a - g && y < b + g;
        (col(edge + side, edge + side + stem) && row(edge, edge + tall))
            || (col(edge, w - edge) && (row(edge, edge + stem) || row(h - edge - stem, h - edge)))
    };
    let px = (0..w * h).map(|i| if inside(i % w, i / w, 0) { 2 } else { inside(i % w, i / w, edge) as u8 }).collect();
    (w, h, px)
}

/// Claridad de una pagina dibujada, en una rejilla gruesa: el fondo pesa mas que las letras.
pub struct Light(Vec<bool>);
const GRID: usize = 64;
impl Light {
    pub fn new(img: &egui::ColorImage) -> Light {
        let [w, h] = img.size;
        let cell = |gx: usize, gy: usize| {
            // 8x8 muestras por celda bastan.
            let sum: u32 = (0..64).map(|i| {
                let at = |g: usize, k: usize, n: usize| (((g * 8 + k) * n) / (GRID * 8)).min(n - 1);
                let c = img.pixels[at(gy, i / 8, h) * w + at(gx, i % 8, w)];
                light(c) as u32
            }).sum();
            sum >= 32
        };
        Light((0..GRID * GRID).map(|i| cell(i % GRID, i / GRID)).collect())
    }
    /// uv: posicion en la pagina, de 0 a 1.
    pub fn at(&self, uv: Pos2) -> bool {
        let g = |v: f32| ((v * GRID as f32) as usize).min(GRID - 1);
        self.0[g(uv.y) * GRID + g(uv.x)]
    }
}

pub fn hex_id() -> Id { Id::new("cursor_hex") }

pub struct Cursors {
    pub open: bool,
    pick: usize,
    custom: Color32,
    hsv: [f32; 3],
    ring: bool,
    text: String,
    unsaved: bool,
}

impl Cursors {
    fn new() -> Cursors {
        let mut c = Cursors { open: false, pick: AUTO, custom: Color32::from_rgb(255, 120, 0), hsv: [0.0; 3], ring: false, text: String::new(), unsaved: false };
        c.sync();
        c
    }
    pub fn load() -> Cursors {
        let mut c = Cursors::new();
        if let Some(s) = config_file("cursor.txt").and_then(|f| std::fs::read_to_string(f).ok()) { c.parse(&s); }
        c
    }
    /// Dos lineas: el color y el color propio.
    fn parse(&mut self, s: &str) {
        let mut l = s.lines().map(str::trim);
        let name = l.next().unwrap_or("");
        self.pick = PRESETS.iter().position(|p| p.0 == name).unwrap_or(if name == "Custom" { CUSTOM } else { AUTO });
        if let Some(c) = l.next().and_then(from_hex) { self.custom = c; }
        self.sync();
    }
    fn format(&self) -> String { format!("{}\n{}\n", PRESETS.get(self.pick).map_or("Custom", |p| p.0), to_hex(self.custom)) }
    fn save(&self) {
        let Some(f) = config_file("cursor.txt") else { return };
        if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
        let _ = std::fs::write(f, self.format());
    }
    fn sync(&mut self) {
        self.hsv = hsv(self.custom, self.hsv[0]);
        self.text = to_hex(self.custom);
    }
    /// Color del cursor sobre un fondo claro u oscuro.
    #[cfg_attr(not(any(windows, target_os = "macos")), allow(dead_code))]
    pub fn color(&self, on_light: bool) -> Color32 {
        if self.pick == AUTO { return if on_light { Color32::BLACK } else { Color32::WHITE }; }
        PRESETS.get(self.pick).map_or(self.custom, |p| p.1)
    }

    pub fn ui(&mut self, ctx: &egui::Context, top: f32) {
        if !self.open { return; }
        let mut open = true;
        egui::Window::new("Text cursor color").open(&mut open).collapsible(false).resizable(false).default_width(290.0)
            .constrain_to(ctx.screen_rect()).default_pos(pos2(ctx.screen_rect().right() - 330.0, top)).show(ctx, |ui| {
                ui.set_width(290.0);
                self.presets(ui);
                if self.pick == CUSTOM { self.editor(ui); }
                if self.pick == AUTO { ui.label(egui::RichText::new("Black over light, white over dark").size(12.0).color(soft())); }
            });
        self.open = open;
        if self.unsaved && !ctx.input(|i| i.pointer.any_down()) { self.unsaved = false; self.save(); }
    }

    /// El cursor en cada color; el primero, el automatico; el ultimo, con un aro de colores, el propio.
    fn presets(&mut self, ui: &mut Ui) {
        let (area, _) = ui.allocate_exact_size(vec2(290.0, 2.0 * 46.0), Sense::hover());
        for i in 0..=CUSTOM {
            let r = Rect::from_min_size(area.min + vec2((i % 4) as f32 * 74.0, (i / 4) as f32 * 46.0), vec2(68.0, 38.0));
            let (name, c) = PRESETS.get(i).copied().unwrap_or(("Custom", self.custom));
            let resp = ui.interact(r, Id::new(("cursor", i)), Sense::click()).on_hover_text(name);
            let on = i == self.pick;
            let p = ui.painter();
            p.rect_filled(r, 7.0, Color32::WHITE);
            let quarter = vec2(r.width() / 4.0, 0.0);
            if i == AUTO {
                p.with_clip_rect(Rect::from_min_max(r.center_top(), r.max)).rect_filled(r, 7.0, Color32::from_gray(45));
                draw(p, r.center() - quarter, Color32::BLACK);
                draw(p, r.center() + quarter, Color32::WHITE);
            } else if i == CUSTOM {
                let at = |k: i32| r.center() - quarter + egui::Vec2::angled(k as f32 / 24.0 * std::f32::consts::TAU) * 9.0;
                for k in 0..24 { p.line_segment([at(k), at(k + 1)], Stroke::new(5.0_f32, crate::theme::rgb([k as f32 / 24.0, 1.0, 1.0]))); }
                draw(p, r.center() + quarter, c);
            } else { draw(p, r.center(), c); }
            p.rect_stroke(r, 7.0, Stroke::new(if on { 3.0_f32 } else { 1.0 }, if on { accent() } else if resp.hovered() { soft() } else { line() }), StrokeKind::Outside);
            if resp.clicked() && !on { self.pick = i; self.unsaved = true; }
        }
    }

    fn editor(&mut self, ui: &mut Ui) {
        ui.separator();
        if wheel(ui, &mut self.hsv, &mut self.ring) {
            self.custom = crate::theme::rgb(self.hsv);
            self.text = to_hex(self.custom);
            self.unsaved = true;
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(70.0);
            ui.label("Hex");
            let resp = ui.add(egui::TextEdit::singleline(&mut self.text).id(hex_id()).desired_width(90.0).char_limit(7));
            if resp.changed() {
                if let Some(c) = from_hex(&self.text) {
                    self.custom = c;
                    self.hsv = hsv(c, self.hsv[0]);
                    self.unsaved = true;
                }
            }
            if resp.lost_focus() { self.sync(); }
        });
    }
}

/// Muestra del cursor en la ventana de ajustes.
fn draw(p: &egui::Painter, c: Pos2, col: Color32) {
    let (w, h, px) = shape(1.0);
    let o = (c - vec2(w as f32, h as f32) / 2.0).round();
    let mut m = egui::Mesh::default(); // egui no pinta rectangulos sueltos de 1 pixel
    for (i, v) in px.iter().enumerate().filter(|(_, v)| **v > 0) {
        let q = o + vec2((i as i32 % w) as f32, (i as i32 / w) as f32);
        m.add_colored_rect(Rect::from_min_size(q, vec2(1.0, 1.0)), if *v == 2 { col } else { edge(col) });
    }
    p.add(m);
}

#[cfg(windows)]
mod native {
    use super::{edge, shape, Color32};
    use std::ptr::null_mut;
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, AtomicU64, Ordering::Relaxed};
    use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject};
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    static TEXT: AtomicBool = AtomicBool::new(false);
    static COLOR: AtomicU32 = AtomicU32::new(0);
    static PREV: AtomicIsize = AtomicIsize::new(0);
    static CURSOR: AtomicIsize = AtomicIsize::new(0);
    /// Escala y color con que se hizo CURSOR.
    static MADE: AtomicU64 = AtomicU64::new(0);

    /// Pone el procedimiento de ventana delante del de winit.
    pub fn install(hwnd: isize) {
        if hwnd == 0 { return; }
        unsafe {
            PREV.store(GetWindowLongPtrW(hwnd as HWND, GWLP_WNDPROC), Relaxed);
            SetWindowLongPtrW(hwnd as HWND, GWLP_WNDPROC, proc as *const () as isize);
        }
    }

    /// Se llama en cada fotograma: si toca cursor de texto y de que color.
    pub fn show(hwnd: isize, on: bool, c: Color32) {
        let new = COLOR.swap(argb(c), Relaxed) != argb(c);
        // winit pone el suyo al acabar el fotograma; el mensaje llega despues y lo cambia.
        if (TEXT.swap(on, Relaxed) != on || new) && on { unsafe { PostMessageW(hwnd as HWND, WM_SETCURSOR, hwnd as WPARAM, HTCLIENT as LPARAM); } }
    }

    fn argb(c: Color32) -> u32 { u32::from_be_bytes([255, c.r(), c.g(), c.b()]) }

    unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if msg == WM_SETCURSOR && (lp & 0xffff) as u32 == HTCLIENT && TEXT.load(Relaxed) {
            let (dpi, color) = (GetDpiForWindow(w).max(96), COLOR.load(Relaxed));
            let key = (dpi as u64) << 32 | color as u64;
            let mut old = 0;
            if MADE.swap(key, Relaxed) != key { old = CURSOR.swap(make(dpi as f32 / 96.0, color) as isize, Relaxed); }
            let c = CURSOR.load(Relaxed);
            if c != 0 { SetCursor(c as HCURSOR); }
            if old != 0 { DestroyCursor(old as HCURSOR); } // ya no es el que se ve
            if c != 0 { return 1; }
        }
        CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(PREV.load(Relaxed)), w, msg, wp, lp)
    }

    unsafe fn make(k: f32, color: u32) -> HCURSOR {
        let (w, h, px) = shape(k);
        let [_, r, g, b] = color.to_be_bytes();
        let border = argb(edge(Color32::from_rgb(r, g, b)));
        let px: Vec<u32> = px.iter().map(|v| match v { 2 => color, 1 => border, _ => 0 }).collect();
        let mask = vec![0u8; ((w + 15) / 16 * 2 * h) as usize];
        let color = CreateBitmap(w, h, 1, 32, px.as_ptr().cast());
        let mask = CreateBitmap(w, h, 1, 1, mask.as_ptr().cast());
        let c = if color.is_null() || mask.is_null() { null_mut() } else {
            CreateIconIndirect(&ICONINFO { fIcon: 0, xHotspot: (w / 2) as u32, yHotspot: (h / 2) as u32, hbmMask: mask, hbmColor: color })
        };
        DeleteObject(color);
        DeleteObject(mask);
        c
    }
}

#[cfg(target_os = "macos")]
mod native {
    use super::{edge, shape, Color32};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyClass, Imp, Sel};
    use objc2::{class, ffi, sel, AnyThread};
    use objc2_app_kit::{NSBitmapImageRep, NSCursor, NSDeviceRGBColorSpace, NSImage};
    use objc2_foundation::{NSPoint, NSSize};
    use std::cell::{Cell, RefCell};

    thread_local! {
        static COLOR: Cell<Color32> = const { Cell::new(Color32::BLACK) };
        static MADE: RefCell<Option<(Color32, Retained<NSCursor>)>> = const { RefCell::new(None) };
    }

    /// winit pide el cursor de texto a NSCursor.IBeamCursor: se cambia lo que devuelve.
    pub fn install(_: isize) {
        let f: extern "C-unwind" fn(&AnyClass, Sel) -> *mut NSCursor = ibeam;
        unsafe {
            let m = ffi::class_getClassMethod(class!(NSCursor), sel!(IBeamCursor));
            if !m.is_null() { ffi::method_setImplementation(m.cast_mut(), std::mem::transmute::<_, Imp>(f)); }
        }
    }

    extern "C-unwind" fn ibeam(_: &AnyClass, _: Sel) -> *mut NSCursor { Retained::autorelease_ptr(current()) }

    fn current() -> Retained<NSCursor> {
        let c = COLOR.get();
        MADE.with_borrow_mut(|m| match m {
            Some((k, cur)) if *k == c => cur.clone(),
            _ => { let cur = make(c); *m = Some((c, cur.clone())); cur }
        })
    }

    /// Se llama en cada fotograma: si toca cursor de texto y de que color.
    pub fn show(_: isize, on: bool, c: Color32) {
        // winit solo lo pide al entrar en el texto; si cambia el color estando dentro, se pone aqui.
        if COLOR.replace(c) != c && on { current().set(); }
    }

    fn make(c: Color32) -> Retained<NSCursor> {
        // Al doble de pixeles que de puntos, para pantallas Retina.
        let (w, h, px) = shape(2.0);
        let size = NSSize::new(w as f64 / 2.0, h as f64 / 2.0);
        let image = NSImage::initWithSize(NSImage::alloc(), size);
        unsafe {
            let rep = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
                NSBitmapImageRep::alloc(), std::ptr::null_mut(), w as isize, h as isize, 8, 4, true, false, NSDeviceRGBColorSpace, w as isize * 4, 32);
            if let Some(rep) = rep {
                let out = std::slice::from_raw_parts_mut(rep.bitmapData(), px.len() * 4);
                for (o, v) in out.chunks_exact_mut(4).zip(&px) {
                    o.copy_from_slice(&match v { 2 => c.to_array(), 1 => edge(c).to_array(), _ => [0; 4] });
                }
                rep.setSize(size);
                image.addRepresentation(&rep);
            }
        }
        NSCursor::initWithImage_hotSpot(NSCursor::alloc(), &image, NSPoint::new(size.width / 2.0, size.height / 2.0))
    }

    #[test]
    fn replaces_the_text_cursor() {
        install(0);
        for c in [Color32::BLACK, Color32::RED] {
            COLOR.set(c);
            let cur = NSCursor::IBeamCursor();
            assert_eq!(cur.image().size(), NSSize::new(9.5, 19.0));
            assert!(std::ptr::eq(&*cur, &*NSCursor::IBeamCursor()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn color_is_remembered_and_automatic_follows_the_page() {
        let mut a = Cursors::new();
        assert_eq!((a.color(true), a.color(false)), (Color32::BLACK, Color32::WHITE));
        (a.pick, a.custom) = (CUSTOM, Color32::from_rgb(1, 200, 90));
        let mut b = Cursors::new();
        b.parse(&a.format());
        assert_eq!((b.color(true), b.color(false)), (a.custom, a.custom));
        b.parse("basura");
        assert_eq!(b.pick, AUTO);

        // Mitad izquierda clara con algo de letra; derecha, oscura.
        let mut img = egui::ColorImage::new([200, 300], Color32::WHITE);
        for (i, p) in img.pixels.iter_mut().enumerate() { if i % 200 >= 100 || i % 5 == 0 { *p = Color32::BLACK; } }
        let l = Light::new(&img);
        assert!(l.at(pos2(0.2, 0.5)) && !l.at(pos2(0.8, 0.5)) && !l.at(pos2(1.0, 1.0)));
        Light::new(&egui::ColorImage::new([1, 1], Color32::WHITE));
    }
}
