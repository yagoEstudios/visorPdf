//! Guion de pruebas: inyecta eventos en egui (no toca el raton real).
use eframe::egui::{self, pos2, Event, Key, Modifiers, PointerButton, Pos2, ViewportCommand};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

pub struct Script { steps: VecDeque<String>, until: Instant, pos: Pos2 }

impl Script {
    pub fn load() -> Option<Script> {
        let s = std::fs::read_to_string(std::env::var_os("VISOR_SCRIPT")?).ok()?;
        Some(Script { steps: s.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect(), until: Instant::now() + Duration::from_millis(800), pos: pos2(0.0, 0.0) })
    }
    pub fn feed(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        ctx.request_repaint();
        raw.focused = true;
        raw.events.retain(|e| !matches!(e, Event::PointerMoved(_) | Event::PointerGone | Event::PointerButton { .. } | Event::MouseWheel { .. } | Event::WindowFocused(_)));
        if Instant::now() < self.until { return; }
        let Some(l) = self.steps.pop_front() else { return };
        self.until = Instant::now() + Duration::from_millis(40);
        let a: Vec<&str> = l.split_whitespace().collect();
        let f = |i: usize| a[i].parse::<f32>().unwrap();
        let mods = |s: &str| Modifiers { ctrl: s.contains("ctrl"), command: s.contains("ctrl"), shift: s.contains("shift"), ..Default::default() };
        let m = mods(a.last().unwrap_or(&""));
        let btn = |p, pressed, m| Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers: m };
        match a[0] {
            "wait" => self.until = Instant::now() + Duration::from_millis(f(1) as u64),
            "move" => { self.pos = pos2(f(1), f(2)); raw.events.push(Event::PointerMoved(self.pos)); }
            "down" => { raw.modifiers = m; raw.events.push(btn(self.pos, true, m)); }
            "up" => { raw.modifiers = m; raw.events.push(btn(self.pos, false, m)); }
            "click" => for s in ["up", "down"].iter().chain([&&*format!("move {} {}", a[1], a[2])]) { self.steps.push_front(s.to_string()); },
            "drag" => {
                let (x, y, u, v) = (f(1), f(2), f(3), f(4));
                let mo = if m.shift { " shift" } else { "" };
                self.steps.push_front(format!("up{mo}"));
                for k in (1..=6).rev() { let t = k as f32 / 6.0; self.steps.push_front(format!("move {} {}", x + (u - x) * t, y + (v - y) * t)); }
                self.steps.push_front(format!("down{mo}"));
                self.steps.push_front(format!("move {x} {y}"));
            }
            "mid" => raw.events.push(Event::PointerButton { pos: self.pos, button: PointerButton::Middle, pressed: a[1] == "down", modifiers: m }),
            "wheel" => { raw.modifiers = m; raw.events.push(Event::MouseWheel { unit: egui::MouseWheelUnit::Line, delta: egui::vec2(0.0, f(1)), modifiers: m }); }
            "copy" => raw.events.push(Event::Copy),
            "paste" => raw.events.push(Event::Paste(a[1..].join(" "))),
            "text" => raw.events.push(Event::Text(a[1..].join(" "))),
            "key" => {
                let key = Key::from_name(a[1]).expect("tecla");
                raw.modifiers = m;
                for pressed in [true, false] { raw.events.push(Event::Key { key, physical_key: None, pressed, repeat: false, modifiers: m }); }
            }
            "size" => ctx.send_viewport_cmd(ViewportCommand::InnerSize(egui::vec2(f(1), f(2)))),
            "shot" => ctx.send_viewport_cmd(ViewportCommand::Screenshot(egui::UserData::new(a[1..].join(" ")))),
            "max" => ctx.send_viewport_cmd(ViewportCommand::Maximized(true)),
            // Tamaño real de la ventana frente al que usa egui.
            #[cfg(windows)]
            "rect" => {
                let mut r = unsafe { std::mem::zeroed() };
                let w = crate::single::HWND_MAIN.load(std::sync::atomic::Ordering::Relaxed);
                unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect(w as _, &mut r) };
                println!("ventana {}x{} egui {:?}", r.right, r.bottom, ctx.screen_rect().size() * ctx.pixels_per_point());
            }
            "close" => ctx.send_viewport_cmd(ViewportCommand::Close),
            "quit" => std::process::exit(0),
            o => panic!("paso desconocido {o}"),
        }
    }
    pub fn shots(ctx: &egui::Context) {
        ctx.input(|i| for e in &i.raw.events {
            if let Event::Screenshot { image, user_data, .. } = e {
                let p = user_data.data.as_ref().and_then(|d| d.downcast_ref::<String>()).unwrap();
                let b: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_array()).collect();
                image::save_buffer(p, &b, image.size[0] as u32, image.size[1] as u32, image::ColorType::Rgba8).unwrap();
            }
        });
    }
}
