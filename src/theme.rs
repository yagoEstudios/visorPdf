//! Temas de la interfaz. Se eligen 5 colores; los demas se derivan de ellos.
//! Las paginas del PDF no se tocan.
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Mesh, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};
use std::cell::Cell;
use std::path::PathBuf;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Theme { pub bar: Color32, pub bg: Color32, pub side: Color32, pub fg: Color32, pub accent: Color32 }

const fn hex(v: u32) -> Color32 { Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8) }
const fn theme(bar: u32, bg: u32, side: u32, fg: u32, accent: u32) -> Theme {
    Theme { bar: hex(bar), bg: hex(bg), side: hex(side), fg: hex(fg), accent: hex(accent) }
}

pub const PRESETS: [(&str, Theme); 9] = [
    ("Chromium", theme(0x3C3C3C, 0x282828, 0x292A2D, 0xF1F1F1, 0x8AB4F8)),
    ("Black", theme(0x121212, 0x000000, 0x0A0A0A, 0xE8E8E8, 0x4DA3FF)),
    ("Light", theme(0xF3F4F6, 0xD9DCE1, 0xE9EBEE, 0x202124, 0x1A73E8)),
    ("Sepia", theme(0xEADFC8, 0xD6C7A8, 0xE2D5BA, 0x4A3B28, 0xA65E1F)),
    ("Nord", theme(0x3B4252, 0x2E3440, 0x343B49, 0xECEFF4, 0x88C0D0)),
    ("Dracula", theme(0x343746, 0x21222C, 0x282A36, 0xF8F8F2, 0xBD93F9)),
    ("Forest", theme(0x2A3B32, 0x1B2721, 0x223029, 0xE6EFE8, 0x7BD88F)),
    ("Ocean", theme(0x17344F, 0x0D2136, 0x122A43, 0xE3F0FA, 0x3FC1E8)),
    ("Pink", theme(0x4A2C40, 0x2E1A28, 0x3B2233, 0xFBEAF3, 0xFF7EB6)),
];
const CUSTOM: usize = PRESETS.len();
/// Tema de quien aun no ha elegido ninguno: Forest.
const DEFAULT: usize = 6;
const SLOTS: [&str; 5] = ["Bar", "Back", "Panel", "Text", "Accent"];

thread_local!(static NOW: Cell<Theme> = const { Cell::new(PRESETS[DEFAULT].1) });

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let f = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(f(a.r(), b.r()), f(a.g(), b.g()), f(a.b(), b.b()))
}
pub fn light(c: Color32) -> bool { c.r() as f32 * 0.299 + c.g() as f32 * 0.587 + c.b() as f32 * 0.114 > 140.0 }

fn now() -> Theme { NOW.with(|t| t.get()) }
pub fn bar() -> Color32 { now().bar }
pub fn bg() -> Color32 { now().bg }
pub fn side() -> Color32 { now().side }
pub fn fg() -> Color32 { now().fg }
pub fn accent() -> Color32 { now().accent }
pub fn dim() -> Color32 { mix(fg(), bar(), 0.55) }
/// Texto secundario: se lee, pero destaca menos.
pub fn soft() -> Color32 { mix(fg(), bar(), 0.2) }
pub fn line() -> Color32 { mix(bar(), fg(), 0.2) }
pub fn field() -> Color32 { if light(bar()) { mix(bar(), Color32::WHITE, 0.75) } else { mix(bar(), Color32::BLACK, 0.53) } }
pub fn strip() -> Color32 { mix(bar(), Color32::BLACK, if light(bar()) { 0.12 } else { 0.53 }) }
pub fn popup() -> Color32 { if light(bar()) { mix(bar(), Color32::WHITE, 0.6) } else { mix(bar(), Color32::BLACK, 0.18) } }
pub fn active() -> Color32 { mix(bar(), accent(), 0.28) }
pub fn hover(alpha: u8) -> Color32 { let c = fg(); Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), alpha) }
/// Barra de desplazamiento, sobre el fondo.
pub fn thumb(hot: bool) -> Color32 { mix(bg(), fg(), if hot { 0.7 } else { 0.47 }) }

fn apply(ctx: &egui::Context, t: Theme) {
    NOW.with(|n| n.set(t));
    let is_light = light(t.bar);
    ctx.style_mut(|s| {
        let mut v = if is_light { egui::Visuals::light() } else { egui::Visuals::dark() };
        v.override_text_color = Some(fg());
        v.window_fill = popup();
        v.window_stroke = Stroke::new(1.0_f32, line());
        v.panel_fill = bg();
        v.extreme_bg_color = field();
        v.selection.bg_fill = mix(field(), accent(), 0.45);
        v.selection.stroke.color = fg();
        v.text_cursor.stroke.color = fg();
        v.widgets.noninteractive.bg_stroke.color = line();
        for (w, k) in [(&mut v.widgets.inactive, 0.12), (&mut v.widgets.hovered, 0.22), (&mut v.widgets.active, 0.3), (&mut v.widgets.open, 0.2)] {
            w.weak_bg_fill = mix(popup(), fg(), k);
            w.bg_fill = w.weak_bg_fill;
        }
        s.visuals = v;
    });
    ctx.send_viewport_cmd(egui::ViewportCommand::SetTheme(if is_light { egui::SystemTheme::Light } else { egui::SystemTheme::Dark }));
    ctx.request_repaint();
}

pub fn to_hex(c: Color32) -> String { format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b()) }
pub fn from_hex(s: &str) -> Option<Color32> {
    let s = s.trim().trim_start_matches('#');
    if !s.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let s = match s.len() { 3 => s.chars().flat_map(|c| [c, c]).collect(), 6 => s.to_string(), _ => return None };
    u32::from_str_radix(&s, 16).ok().map(hex)
}

pub fn hex_id() -> Id { Id::new("hex_field") }

pub fn config_file(name: &str) -> Option<PathBuf> {
    let var = |v: &str| std::env::var_os(v).filter(|s| !s.is_empty()).map(PathBuf::from);
    let base = || if cfg!(windows) { var("APPDATA") }
        else if cfg!(target_os = "macos") { Some(var("HOME")?.join("Library/Application Support")) }
        else { var("XDG_CONFIG_HOME").or_else(|| Some(var("HOME")?.join(".config"))) };
    var("VISOR_CONFIG").or_else(|| Some(base()?.join("visorPdf")))
        .map(|d| d.join(name))
}

/// Contraste entre dos colores (WCAG), de 1 a 21.
pub fn contrast(a: Color32, b: Color32) -> f32 {
    let l = |c: Color32| { let f = |v: u8| { let v = v as f32 / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }; 0.2126 * f(c.r()) + 0.7152 * f(c.g()) + 0.0722 * f(c.b()) };
    let (a, b) = (l(a), l(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

pub struct Themes {
    pub open: bool,
    pick: usize,
    custom: Option<Theme>,
    slot: usize,
    hsv: [f32; 3],
    ring: bool,
    text: String,
    unsaved: bool,
}

impl Themes {
    fn file() -> Option<PathBuf> { config_file("tema.txt") }

    pub fn load(ctx: &egui::Context) -> Themes {
        let mut t = Themes { open: false, pick: DEFAULT, custom: None, slot: 4, hsv: [0.0; 3], ring: false, text: String::new(), unsaved: false };
        if let Some(s) = Self::file().and_then(|f| std::fs::read_to_string(f).ok()) { t.parse(&s); }
        apply(ctx, t.current());
        t.sync();
        t
    }
    /// Primera linea, el tema; segunda (opcional), los 5 colores propios.
    fn parse(&mut self, s: &str) {
        let mut l = s.lines();
        let name = l.next().unwrap_or("").trim();
        let c: Vec<Color32> = l.next().unwrap_or("").split_whitespace().filter_map(from_hex).collect();
        if let [bar, bg, side, fg, accent] = c[..] { self.custom = Some(Theme { bar, bg, side, fg, accent }); }
        self.pick = PRESETS.iter().position(|p| p.0 == name).unwrap_or(if name == "Custom" && self.custom.is_some() { CUSTOM } else { DEFAULT });
    }
    fn format(&self) -> String {
        let name = PRESETS.get(self.pick).map_or("Custom", |p| p.0);
        let c = self.custom.map_or(String::new(), |t| [t.bar, t.bg, t.side, t.fg, t.accent].map(to_hex).join(" "));
        format!("{name}\n{c}\n")
    }
    fn save(&self) {
        let Some(f) = Self::file() else { return };
        if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
        let _ = std::fs::write(f, self.format());
    }

    fn current(&self) -> Theme { PRESETS.get(self.pick).map(|p| p.1).or(self.custom).unwrap_or(PRESETS[DEFAULT].1) }
    fn slot_mut(&mut self) -> &mut Color32 {
        let i = self.slot;
        let t = self.custom.get_or_insert(now());
        match i { 0 => &mut t.bar, 1 => &mut t.bg, 2 => &mut t.side, 3 => &mut t.fg, _ => &mut t.accent }
    }
    /// Lleva el color elegido a la rueda y al campo hex.
    fn sync(&mut self) {
        if self.custom.is_none() { return; }
        let c = *self.slot_mut();
        self.hsv = hsv(c, self.hsv[0]);
        self.text = to_hex(c);
    }

    pub fn ui(&mut self, ctx: &egui::Context, top: f32) {
        if !self.open { return; }
        let mut open = true;
        egui::Window::new("Themes").open(&mut open).collapsible(false).resizable(false).default_width(290.0)
            .constrain_to(ctx.screen_rect()).default_pos(pos2(ctx.screen_rect().right() - 330.0, top)).show(ctx, |ui| {
                ui.set_width(290.0);
                self.presets(ui);
                if self.pick == CUSTOM { self.editor(ui); }
            });
        self.open = open;
        if self.unsaved && !ctx.input(|i| i.pointer.any_down()) { self.unsaved = false; self.save(); }
    }

    fn presets(&mut self, ui: &mut Ui) {
        let size = vec2(141.0, 38.0);
        let (area, _) = ui.allocate_exact_size(vec2(290.0, 5.0 * 46.0), Sense::hover());
        for i in 0..=CUSTOM {
            let r = Rect::from_min_size(area.min + vec2((i % 2) as f32 * 149.0, (i / 2) as f32 * 46.0), size);
            let (name, t) = PRESETS.get(i).copied().unwrap_or(("Custom", self.custom.unwrap_or(now())));
            let resp = ui.interact(r, Id::new(("preset", i)), Sense::click());
            let p = ui.painter();
            p.rect_filled(r, 7.0, t.bar);
            let on = i == self.pick;
            p.rect_stroke(r, 7.0, Stroke::new(if on { 2.0_f32 } else { 1.0 }, if on { accent() } else if resp.hovered() { soft() } else { line() }), StrokeKind::Inside);
            p.text(pos2(r.left() + 11.0, r.center().y), Align2::LEFT_CENTER, name, FontId::proportional(13.0), t.fg);
            for (k, c) in [t.bg, t.accent].into_iter().enumerate() {
                p.circle(pos2(r.right() - 29.0 + k as f32 * 15.0, r.center().y), 6.0, c, Stroke::new(1.0_f32, mix(t.bar, t.fg, 0.35)));
            }
            if resp.clicked() && !on {
                if i == CUSTOM && self.custom.is_none() { self.custom = Some(now()); } // se parte del tema que hubiera
                self.pick = i;
                self.sync();
                apply(ui.ctx(), self.current());
                self.unsaved = true;
            }
        }
    }

    fn editor(&mut self, ui: &mut Ui) {
        ui.separator();
        let (row, _) = ui.allocate_exact_size(vec2(290.0, 50.0), Sense::hover());
        for (i, name) in SLOTS.iter().enumerate() {
            let r = Rect::from_min_size(row.min + vec2(i as f32 * 58.0, 0.0), vec2(58.0, 50.0));
            let resp = ui.interact(r, Id::new(("slot", i)), Sense::click());
            let t = self.custom.unwrap_or(now());
            let c = [t.bar, t.bg, t.side, t.fg, t.accent][i];
            let on = i == self.slot;
            let p = ui.painter();
            let m = pos2(r.center().x, r.top() + 17.0);
            p.circle(m, 12.0, c, Stroke::new(1.0_f32, mix(popup(), fg(), 0.4)));
            if on { p.circle_stroke(m, 15.5, Stroke::new(2.0_f32, accent())); }
            p.text(pos2(m.x, r.bottom() - 7.0), Align2::CENTER_CENTER, *name, FontId::proportional(12.0), if on { fg() } else { soft() });
            if resp.clicked() { self.slot = i; self.sync(); }
        }
        ui.add_space(4.0);
        let mut changed = wheel(ui, &mut self.hsv, &mut self.ring);
        if changed { let c = rgb(self.hsv); *self.slot_mut() = c; self.text = to_hex(c); }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(70.0);
            ui.label("Hex");
            let resp = ui.add(egui::TextEdit::singleline(&mut self.text).id(hex_id()).desired_width(90.0).char_limit(7));
            if resp.changed() {
                if let Some(c) = from_hex(&self.text) {
                    *self.slot_mut() = c;
                    let typed = self.text.clone();
                    self.sync();
                    self.text = typed; // no reescribir mientras se teclea
                    changed = true;
                }
            }
            if resp.lost_focus() { self.sync(); }
        });
        if changed { apply(ui.ctx(), self.current()); self.unsaved = true; }
    }
}

/// Aro de tono con un cuadrado de saturacion (x) y brillo (y) dentro.
pub fn wheel(ui: &mut Ui, hsv: &mut [f32; 3], ring: &mut bool) -> bool {
    let (r, resp) = ui.allocate_exact_size(vec2(290.0, 190.0), Sense::click_and_drag());
    let c = r.center();
    let (outer, inner) = (92.0f32, 72.0f32);
    let sq = Rect::from_center_size(c, Vec2::splat((inner - 6.0) * 2.0 / 2f32.sqrt()));
    let (mut changed, was) = (false, *hsv);
    if resp.is_pointer_button_down_on() {
        if let Some(p) = resp.interact_pointer_pos() {
            if ui.input(|i| i.pointer.primary_pressed()) { *ring = p.distance(c) > inner - 3.0; }
            if *ring {
                let d = p - c;
                hsv[0] = (d.y.atan2(d.x) / std::f32::consts::TAU).rem_euclid(1.0);
            } else {
                hsv[1] = ((p.x - sq.left()) / sq.width()).clamp(0.0, 1.0);
                hsv[2] = ((sq.bottom() - p.y) / sq.height()).clamp(0.0, 1.0);
            }
            changed = *hsv != was;
        }
    }
    let p = ui.painter();
    let at = |t: f32, rad: f32| c + Vec2::angled(t * std::f32::consts::TAU) * rad;
    let mut m = Mesh::default();
    let n = 96u32;
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let col = rgb([t, 1.0, 1.0]);
        m.colored_vertex(at(t, inner), col);
        m.colored_vertex(at(t, outer), col);
        if i < n { let k = i * 2; m.add_triangle(k, k + 1, k + 2); m.add_triangle(k + 1, k + 2, k + 3); }
    }
    let base = m.vertices.len() as u32;
    let g = 16u32;
    for y in 0..=g {
        for x in 0..=g {
            let (u, v) = (x as f32 / g as f32, y as f32 / g as f32);
            m.colored_vertex(sq.min + vec2(u, v) * sq.size(), rgb([hsv[0], u, 1.0 - v]));
            if x < g && y < g { let k = base + y * (g + 1) + x; m.add_triangle(k, k + 1, k + g + 1); m.add_triangle(k + 1, k + g + 1, k + g + 2); }
        }
    }
    p.add(Shape::mesh(m));
    let mark = |q: Pos2, col: Color32| { p.circle(q, 7.0, col, Stroke::new(2.5_f32, Color32::WHITE)); p.circle_stroke(q, 8.5, Stroke::new(1.0_f32, Color32::from_black_alpha(160))); };
    mark(at(hsv[0], (inner + outer) / 2.0), rgb([hsv[0], 1.0, 1.0]));
    mark(sq.min + vec2(hsv[1], 1.0 - hsv[2]) * sq.size(), rgb(*hsv));
    changed
}

/// HSV en sRGB, como los selectores habituales.
pub fn rgb([h, s, v]: [f32; 3]) -> Color32 {
    let f = |n: f32| {
        let k = (n + h * 6.0) % 6.0;
        ((v - v * s * k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0).round() as u8
    };
    Color32::from_rgb(f(5.0), f(3.0), f(1.0))
}

/// Inversa de `rgb`. Los grises no tienen tono: se conserva el que hubiera.
pub fn hsv(c: Color32, hue: f32) -> [f32; 3] {
    let [r, g, b, _] = c.to_array().map(|x| x as f32 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let d = max - min;
    if d == 0.0 { return [hue, 0.0, max]; }
    let h = if max == r { (g - b) / d } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    [(h / 6.0).rem_euclid(1.0), d / max, max]
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn presets_are_readable() {
        for (n, t) in PRESETS {
            NOW.with(|x| x.set(t));
            for (w, b) in [("barra", bar()), ("fondo", bg()), ("panel", side()), ("menu", popup()), ("campo", field()), ("activo", active())] {
                assert!(contrast(fg(), b) > 4.5, "{n}/{w}: {}", contrast(fg(), b));
            }
            assert!(contrast(soft(), strip()) > 3.0, "{n}: pestañas {}", contrast(soft(), strip()));
            assert!(contrast(accent(), side()) > 3.0, "{n}: acento {}", contrast(accent(), side()));
        }
    }
    #[test]
    fn hex_and_wheel_roundtrip() {
        assert_eq!(from_hex("#fff"), Some(Color32::WHITE));
        assert_eq!(from_hex("8ab4f8"), Some(hex(0x8AB4F8)));
        assert_eq!(from_hex("#12345"), None);
        assert_eq!(from_hex("ñandú"), None);
        assert_eq!(rgb([0.0, 1.0, 1.0]), hex(0xFF0000));
        assert_eq!(rgb([1.0 / 3.0, 1.0, 1.0]), hex(0x00FF00));
        let mut t = Themes { open: false, pick: 0, custom: None, slot: 0, hsv: [0.0; 3], ring: false, text: String::new(), unsaved: false };
        for v in [0x8AB4F8, 0x3C3C3C, 0xA65E1F, 0x000000, 0xFFFFFF, 0x17344F] {
            *t.slot_mut() = hex(v);
            t.sync();
            assert_eq!(to_hex(rgb(t.hsv)), format!("#{v:06X}"));
        }
        t.pick = CUSTOM;
        let s = t.format();
        let mut u = Themes { open: false, pick: 0, custom: None, slot: 0, hsv: [0.0; 3], ring: false, text: String::new(), unsaved: false };
        u.parse(&s);
        assert_eq!((u.pick, u.custom), (CUSTOM, t.custom));
        u.custom = None;
        u.parse("Custom\nbasura\n");
        assert_eq!(PRESETS[u.pick].0, "Forest");
    }
}
