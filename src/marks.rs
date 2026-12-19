//! Color del subrayado: ventana como la de los temas, con colores preparados y uno propio.
use crate::doc::Mark;
use crate::theme::{accent, config_file, contrast, fg, from_hex, hsv, line, mix, popup, soft, to_hex, wheel};
use eframe::egui::{self, pos2, vec2, Align2, Color32, FontId, Id, Rect, Sense, Stroke, StrokeKind, Ui};

/// Todos claros: el texto negro se lee bien encima.
pub const PRESETS: [(&str, Color32); 7] = [
    ("Yellow", Color32::from_rgb(255, 255, 0)),
    ("Green", Color32::from_rgb(124, 255, 107)),
    ("Pink", Color32::from_rgb(255, 138, 216)),
    ("Blue", Color32::from_rgb(127, 212, 255)),
    ("Orange", Color32::from_rgb(255, 179, 71)),
    ("Purple", Color32::from_rgb(203, 166, 255)),
    ("Turquoise", Color32::from_rgb(94, 240, 220)),
];
const CUSTOM: usize = PRESETS.len();
/// Contraste minimo del texto negro sobre el subrayado.
const READABLE: f32 = 7.0;

/// Aclara un color lo justo para que el texto negro se lea encima.
fn readable(c: Color32) -> Color32 {
    (0..=50).map(|i| mix(c, Color32::WHITE, i as f32 / 50.0)).find(|c| contrast(*c, Color32::BLACK) >= READABLE).unwrap_or(Color32::WHITE)
}

pub fn hex_id() -> Id { Id::new("mark_hex") }

pub struct Marks {
    pub open: bool,
    pick: usize,
    custom: Color32,
    under: bool,
    hsv: [f32; 3],
    ring: bool,
    text: String,
    unsaved: bool,
}

impl Default for Marks {
    fn default() -> Marks {
        let mut m = Marks { open: false, pick: 0, custom: PRESETS[0].1, under: true, hsv: [0.0; 3], ring: false, text: String::new(), unsaved: false };
        m.sync();
        m
    }
}

impl Marks {
    pub fn load() -> Marks {
        let mut m = Marks::default();
        if let Some(s) = config_file("subrayado.txt").and_then(|f| std::fs::read_to_string(f).ok()) { m.parse(&s); }
        m
    }
    /// Tres lineas: el color, el color propio y si va debajo o encima del texto.
    fn parse(&mut self, s: &str) {
        let mut l = s.lines().map(str::trim);
        let name = l.next().unwrap_or("");
        self.pick = PRESETS.iter().position(|p| p.0 == name).unwrap_or(if name == "Custom" { CUSTOM } else { 0 });
        if let Some(c) = l.next().and_then(from_hex) { self.custom = c; }
        self.under = l.next() != Some("over");
        self.sync();
    }
    fn format(&self) -> String {
        format!("{}\n{}\n{}\n", PRESETS.get(self.pick).map_or("Custom", |p| p.0), to_hex(self.custom), if self.under { "under" } else { "over" })
    }
    fn save(&self) {
        let Some(f) = config_file("subrayado.txt") else { return };
        if let Some(d) = f.parent() { let _ = std::fs::create_dir_all(d); }
        let _ = std::fs::write(f, self.format());
    }
    fn sync(&mut self) {
        self.hsv = hsv(self.custom, self.hsv[0]);
        self.text = to_hex(self.custom);
    }
    pub fn mark(&self) -> Mark {
        Mark { color: PRESETS.get(self.pick).map_or_else(|| readable(self.custom), |p| p.1), under: self.under }
    }

    pub fn ui(&mut self, ctx: &egui::Context, top: f32) {
        if !self.open { return; }
        let mut open = true;
        egui::Window::new("Highlight color").open(&mut open).collapsible(false).resizable(false).default_width(290.0)
            .constrain_to(ctx.screen_rect()).default_pos(pos2(ctx.screen_rect().right() - 330.0, top)).show(ctx, |ui| {
                ui.set_width(290.0);
                self.presets(ui);
                if self.pick == CUSTOM { self.editor(ui); }
                ui.separator();
                if ui.checkbox(&mut self.under, "Keep text clear").changed() { self.unsaved = true; }
                ui.label(egui::RichText::new(if self.under { "The color goes under the text: black stays black" } else { "The color goes over the text and tints it" }).size(12.0).color(soft()));
            });
        self.open = open;
        if self.unsaved && !ctx.input(|i| i.pointer.any_down()) { self.unsaved = false; self.save(); }
    }

    /// Muestras de color, sin nombre; la ultima, con un aro de colores, es la propia.
    fn presets(&mut self, ui: &mut Ui) {
        let (area, _) = ui.allocate_exact_size(vec2(290.0, 2.0 * 46.0), Sense::hover());
        for i in 0..=CUSTOM {
            let r = Rect::from_min_size(area.min + vec2((i % 4) as f32 * 74.0, (i / 4) as f32 * 46.0), vec2(68.0, 38.0));
            let c = PRESETS.get(i).map_or_else(|| readable(self.custom), |p| p.1);
            let resp = ui.interact(r, Id::new(("mark", i)), Sense::click());
            let on = i == self.pick;
            let p = ui.painter();
            p.rect_filled(r, 7.0, Color32::WHITE);
            p.rect_filled(r, 7.0, if self.under { c } else { over(c) });
            p.rect_stroke(r, 7.0, Stroke::new(if on { 3.0_f32 } else { 1.0 }, if on { accent() } else if resp.hovered() { soft() } else { line() }), StrokeKind::Outside);
            if i == CUSTOM {
                let at = |k: i32| r.center() + egui::Vec2::angled(k as f32 / 24.0 * std::f32::consts::TAU) * 9.0;
                for k in 0..24 { p.line_segment([at(k), at(k + 1)], Stroke::new(5.0_f32, crate::theme::rgb([k as f32 / 24.0, 1.0, 1.0]))); }
            }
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
        let (r, _) = ui.allocate_exact_size(vec2(290.0, 18.0), Sense::hover());
        let c = readable(self.custom);
        if c != self.custom {
            ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("Too dark to read over: using {}", to_hex(c)), FontId::proportional(12.0), mix(fg(), popup(), 0.2));
        }
    }
}

/// Color del subrayado que va por encima, para dibujarlo en pantalla.
pub fn over(c: Color32) -> Color32 {
    // Mezcla directa en sRGB, como PDFium (from_rgba_unmultiplied saldria mas claro).
    let k = |x: u8| (x as u32 * crate::doc::OVER as u32 / 255) as u8;
    Color32::from_rgba_premultiplied(k(c.r()), k(c.g()), k(c.b()), crate::doc::OVER)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn marks_are_readable_and_remembered() {
        for (n, c) in PRESETS { assert_eq!(readable(c), c, "{n} es demasiado oscuro"); }
        for c in [Color32::BLACK, Color32::from_rgb(0, 0, 128), Color32::from_rgb(0, 0, 255)] { assert!(contrast(readable(c), Color32::BLACK) >= READABLE); }
        let mut a = Marks::default();
        assert!(a.mark().under && a.mark().color == PRESETS[0].1);
        (a.pick, a.custom, a.under) = (CUSTOM, Color32::from_rgb(200, 250, 90), false);
        let mut b = Marks::default();
        b.parse(&a.format());
        assert_eq!(a.mark(), b.mark());
        b.parse("basura");
        assert!(b.mark().under && b.mark().color == PRESETS[0].1);
    }
}
