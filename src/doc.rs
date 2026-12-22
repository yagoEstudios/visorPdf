//! Documento PDF sobre pdfium. Todo en "espacio de vista": puntos PDF con el
//! origen arriba a la izquierda y la pagina tal como se ve sin giro del visor.
use crate::ffi::*;
use eframe::egui::{pos2, vec2, Color32, Pos2, Rect, Vec2};
use std::collections::{HashMap, HashSet, VecDeque};
use std::ffi::{c_int, c_ulong, c_void, CString};
use std::path::Path;
use std::ptr::{null, null_mut};
use std::sync::{Arc, OnceLock};

const HIGHLIGHT: c_int = 9;
const STAMP: c_int = 13;
const INK: c_int = 15;
const HIDDEN: c_int = 2;
const PRINT: c_int = 4;

#[cfg(windows)]
const LIB: &str = "pdfium.dll";
#[cfg(target_os = "macos")]
const LIB: &str = "libpdfium.dylib";
#[cfg(not(any(windows, target_os = "macos")))]
const LIB: &str = "libpdfium.so";

pub fn api() -> Result<&'static Api, String> {
    struct S(Result<Api, String>);
    // pdfium solo se usa desde el hilo del motor (o serializado en los tests).
    unsafe impl Send for S {}
    unsafe impl Sync for S {}
    static API: OnceLock<S> = OnceLock::new();
    API.get_or_init(|| {
        let load = || {
            let dll = if cfg!(test) {
                Path::new(env!("CARGO_MANIFEST_DIR")).join("vendor").join(LIB)
            } else {
                std::env::current_exe().map_err(|e| e.to_string())?.with_file_name(LIB)
            };
            let a = Api::load(&dll)
                .map_err(|e| format!("Could not load {LIB} (it must be next to the program): {e}"))?;
            let c = Config { version: 2, paths: null_mut(), isolate: null_mut(), slot: 0, platform: null_mut(), renderer: 0, extra: [0; 4] };
            unsafe { (a.FPDF_InitLibraryWithConfig)(&c) };
            Ok(a)
        };
        S(load())
    }).0.as_ref().map_err(|e| e.clone())
}

#[derive(Clone, Debug)]
pub enum Target { Page { page: usize, x: Option<f32>, y: Option<f32> }, Uri(String) }

#[derive(Clone, Debug)]
pub struct OutlineItem { pub depth: usize, pub title: String, pub target: Option<Target>, pub has_children: bool }

#[derive(Default)]
pub struct PageText { pub chars: Vec<char>, pub rects: Vec<Rect>, pub links: Vec<(Rect, Target)> }

impl PageText {
    /// Posicion de cursor (0..=n) mas cercana a un punto.
    pub fn caret(&self, p: Pos2) -> usize {
        let mut best = (f32::MAX, 0);
        for (i, r) in self.rects.iter().enumerate() {
            if !r.is_positive() { continue; }
            let dx = (r.left() - p.x).max(p.x - r.right()).max(0.0);
            let dy = (r.top() - p.y).max(p.y - r.bottom()).max(0.0);
            let d = dx + dy * 8.0;
            if d < best.0 { best = (d, if p.x > r.center().x { i + 1 } else { i }); }
        }
        best.1
    }
    pub fn over_text(&self, p: Pos2) -> bool {
        self.rects.iter().any(|r| r.is_positive() && r.expand(1.5).contains(p))
    }
    fn span(&self, p: Pos2, ok: impl Fn(char) -> bool) -> Option<(usize, usize)> {
        let i = self.rects.iter().position(|r| r.is_positive() && r.contains(p))?;
        if !ok(self.chars[i]) { return Some((i, i + 1)); }
        let a = (0..i).rev().take_while(|&k| ok(self.chars[k])).last().unwrap_or(i);
        let b = (i..self.chars.len()).take_while(|&k| ok(self.chars[k])).last().unwrap_or(i) + 1;
        Some((a, b))
    }
    pub fn word(&self, p: Pos2) -> Option<(usize, usize)> { self.span(p, |c| c.is_alphanumeric() || c == '_') }
    pub fn line(&self, p: Pos2) -> Option<(usize, usize)> { self.span(p, |c| c != '\n' && c != '\r') }

    /// Une los caracteres de un rango en rectangulos por linea.
    pub fn line_rects(&self, a: usize, b: usize) -> Vec<Rect> {
        let mut out: Vec<Rect> = vec![];
        let b = b.min(self.rects.len());
        for i in a.min(b)..b {
            let r = self.rects[i];
            if !r.is_positive() || self.chars[i].is_whitespace() { continue; }
            if let Some(l) = out.last_mut() {
                let ov = l.bottom().min(r.bottom()) - l.top().max(r.top());
                let h = l.height().min(r.height());
                if ov > h * 0.4 && r.left() > l.left() - h && r.left() - l.right() < h * 3.0 {
                    *l = l.union(r);
                    continue;
                }
            }
            out.push(r);
        }
        out
    }
    pub fn text(&self, a: usize, b: usize) -> String {
        let b = b.min(self.chars.len());
        self.chars[a.min(b)..b].iter().filter(|c| **c != '\0' && **c != '\u{fffe}').collect()
    }
}

fn fold(c: char, out: &mut Vec<char>) {
    let s: &str = match c {
        'á' | 'à' | 'ä' | 'â' | 'ã' | 'Á' | 'À' | 'Ä' | 'Â' | 'Ã' => "a",
        'é' | 'è' | 'ë' | 'ê' | 'É' | 'È' | 'Ë' | 'Ê' => "e",
        'í' | 'ì' | 'ï' | 'î' | 'Í' | 'Ì' | 'Ï' | 'Î' => "i",
        'ó' | 'ò' | 'ö' | 'ô' | 'õ' | 'Ó' | 'Ò' | 'Ö' | 'Ô' | 'Õ' => "o",
        'ú' | 'ù' | 'ü' | 'û' | 'Ú' | 'Ù' | 'Ü' | 'Û' => "u",
        'ﬀ' => "ff", 'ﬁ' => "fi", 'ﬂ' => "fl", 'ﬃ' => "ffi", 'ﬄ' => "ffl",
        '’' | '‘' => "'", '“' | '”' => "\"",
        _ => { out.extend(c.to_lowercase()); return; }
    };
    out.extend(s.chars());
}

fn norm(it: impl Iterator<Item = char>) -> (Vec<char>, Vec<usize>) {
    let (mut t, mut idx) = (vec![], vec![]);
    for (i, c) in it.enumerate() {
        if c == '\0' || c == '\u{fffe}' { continue; }
        if c.is_whitespace() {
            if t.last() != Some(&' ') { t.push(' '); }
        } else { fold(c, &mut t); }
        idx.resize(t.len(), i);
    }
    (t, idx)
}

/// Busca sin distinguir mayusculas, acentos ni saltos de linea.
pub fn find_all(chars: &[char], query: &str) -> Vec<(usize, usize)> {
    let (q, _) = norm(query.chars());
    let (t, idx) = norm(chars.iter().copied());
    let mut out = vec![];
    if q.is_empty() || q == [' '] { return out; }
    let mut i = 0;
    while i + q.len() <= t.len() {
        if t[i..i + q.len()] == q[..] {
            out.push((idx[i], idx[i + q.len() - 1] + 1));
            i += q.len();
        } else { i += 1; }
    }
    out
}

/// Afin vista -> pagina: p = o + u*x + v*y
#[derive(Clone, Copy)]
struct Aff { o: Vec2, u: Vec2, v: Vec2 }
impl Aff {
    fn page(&self, p: Pos2) -> Vec2 { self.o + self.u * p.x + self.v * p.y }
    fn view(&self, x: f32, y: f32) -> Pos2 {
        let d = vec2(x, y) - self.o;
        let det = self.u.x * self.v.y - self.u.y * self.v.x;
        pos2((d.x * self.v.y - d.y * self.v.x) / det, (self.u.x * d.y - self.u.y * d.x) / det)
    }
    fn view_rect(&self, r: &RectF) -> Rect {
        Rect::from_two_pos(self.view(r.left, r.top), self.view(r.right, r.bottom))
    }
    fn page_rect(&self, r: Rect) -> RectF {
        let (a, b) = (self.page(r.min), self.page(r.max));
        RectF { left: a.x.min(b.x), right: a.x.max(b.x), bottom: a.y.min(b.y), top: a.y.max(b.y) }
    }
}

struct Pg { h: H, aff: Aff }

struct Op { id: u64, items: Vec<(usize, String)>, add: bool }

pub struct TextBox { pub page: usize, pub at: Pos2, pub rot: u8, pub text: String, pub size: f32, pub color: Color32 }
pub struct Stroke { pub page: usize, pub pts: Vec<Pos2>, pub width: f32, pub color: Color32 }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Erase { Highlight, Drawn }

/// Subrayado. `under`: el color va por debajo, como un fosforito, y lo negro
/// queda igual de negro. Si no, se pinta encima, semitransparente.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Mark { pub color: Color32, pub under: bool }
/// Opacidad del subrayado que va por encima (de 255).
pub const OVER: u8 = 128;

pub struct Doc {
    a: &'static Api,
    h: H,
    pub sizes: Vec<Vec2>,
    pages: HashMap<usize, Pg>,
    lru: VecDeque<usize>,
    text: HashMap<usize, Arc<PageText>>,
    undo: Vec<Op>,
    redo: Vec<Op>,
    saved: u64,
    next: u64,
    /// Marcas borradas o deshechas: ocultas en memoria, eliminadas al guardar.
    hidden: HashSet<(usize, String)>,
    pub versions: HashMap<usize, u64>,
    pub password: Option<CString>,
    _data: Vec<u8>, // pdfium lee de aqui mientras el documento vive
}

#[derive(Debug)]
pub enum OpenError { Password, Other(String) }

impl Drop for Doc {
    fn drop(&mut self) {
        unsafe {
            for p in self.pages.values() { (self.a.FPDF_ClosePage)(p.h); }
            (self.a.FPDF_CloseDocument)(self.h);
        }
    }
}

unsafe extern "C" fn write_block(this: *mut FileWrite, data: *const c_void, n: c_ulong) -> c_int {
    (*this).out.extend_from_slice(std::slice::from_raw_parts(data as *const u8, n as usize));
    1
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

fn read_wide(f: impl Fn(*mut c_void, c_ulong) -> c_ulong) -> String {
    let n = f(null_mut(), 0) as usize;
    if n < 2 { return String::new(); }
    let mut b = vec![0u16; n / 2 + 1];
    f(b.as_mut_ptr() as _, n as c_ulong);
    let e = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    String::from_utf16_lossy(&b[..e])
}

impl Doc {
    pub fn open(data: Vec<u8>, password: Option<&str>) -> Result<Doc, OpenError> {
        let a = api().map_err(OpenError::Other)?;
        let password = password.and_then(|p| CString::new(p).ok());
        unsafe {
            let h = (a.FPDF_LoadMemDocument64)(data.as_ptr() as _, data.len(), password.as_ref().map_or(null(), |p| p.as_ptr()));
            if h.is_null() {
                return Err(match (a.FPDF_GetLastError)() {
                    4 => OpenError::Password,
                    3 => OpenError::Other("The file is not a valid PDF or is damaged.".into()),
                    5 => OpenError::Other("This PDF's encryption is not supported.".into()),
                    e => OpenError::Other(format!("Could not open the PDF (error {e}).")),
                });
            }
            let n = (a.FPDF_GetPageCount)(h).max(0);
            let sizes = (0..n).map(|i| {
                let mut s = SizeF::default();
                (a.FPDF_GetPageSizeByIndexF)(h, i, &mut s);
                vec2(if s.w > 0.0 { s.w } else { 612.0 }, if s.h > 0.0 { s.h } else { 792.0 })
            }).collect();
            Ok(Doc { a, h, sizes, pages: HashMap::new(), lru: VecDeque::new(), text: HashMap::new(), undo: vec![], redo: vec![], saved: 0, next: 1, hidden: HashSet::new(), versions: HashMap::new(), password, _data: data })
        }
    }

    fn page(&mut self, i: usize) -> Result<(H, Aff), String> {
        if let Some(p) = self.pages.get(&i) {
            let r = (p.h, p.aff);
            self.lru.retain(|k| *k != i);
            self.lru.push_back(i);
            return Ok(r);
        }
        let size = *self.sizes.get(i).ok_or("no such page")?;
        unsafe {
            let h = (self.a.FPDF_LoadPage)(self.h, i as c_int);
            if h.is_null() { return Err(format!("could not load page {}", i + 1)); }
            let (w, ht) = ((size.x * 100.0).round() as c_int, (size.y * 100.0).round() as c_int);
            let at = |x, y| {
                let (mut px, mut py) = (0.0, 0.0);
                (self.a.FPDF_DeviceToPage)(h, 0, 0, w, ht, 0, x, y, &mut px, &mut py);
                vec2(px as f32, py as f32)
            };
            let o = at(0, 0);
            let aff = Aff { o, u: (at(w, 0) - o) / size.x, v: (at(0, ht) - o) / size.y };
            self.pages.insert(i, Pg { h, aff });
            self.lru.push_back(i);
            if self.lru.len() > 16 {
                if let Some(p) = self.lru.pop_front().and_then(|o| self.pages.remove(&o)) { (self.a.FPDF_ClosePage)(p.h); }
            }
            Ok((h, aff))
        }
    }

    /// Dibuja la region (x,y,w,h) de la pagina escalada a `full` px.
    /// RGBA para pantalla; BGRA y calidad de impresion si `print`.
    pub fn render(&mut self, i: usize, full: [i32; 2], region: [i32; 4], rot: u8, annots: bool, print: bool) -> Result<Vec<u8>, String> {
        let (pg, _) = self.page(i)?;
        let [x, y, w, h] = region;
        if w <= 0 || h <= 0 { return Err("empty region".into()); }
        let mut buf = vec![255u8; w as usize * h as usize * 4];
        unsafe {
            let bm = (self.a.FPDFBitmap_CreateEx)(w, h, 4, buf.as_mut_ptr() as _, w * 4);
            if bm.is_null() { return Err("not enough memory to draw the page".into()); }
            let flags = annots as c_int | if print { 0x800 } else { 0x10 };
            (self.a.FPDF_RenderPageBitmap)(bm, pg, -x, -y, full[0], full[1], rot as c_int, flags);
            (self.a.FPDFBitmap_Destroy)(bm);
        }
        Ok(buf)
    }

    unsafe fn dest(&self, d: H) -> Option<Target> {
        if d.is_null() { return None; }
        let page = (self.a.FPDFDest_GetDestPageIndex)(self.h, d);
        if page < 0 || page as usize >= self.sizes.len() { return None; }
        let (mut hx, mut hy, mut hz) = (0, 0, 0);
        let (mut x, mut y, mut z) = (0.0, 0.0, 0.0);
        (self.a.FPDFDest_GetLocationInPage)(d, &mut hx, &mut hy, &mut hz, &mut x, &mut y, &mut z);
        Some(Target::Page { page: page as usize, x: (hx != 0).then_some(x), y: (hy != 0).then_some(y) })
    }

    unsafe fn action(&self, ac: H) -> Option<Target> {
        if ac.is_null() { return None; }
        match (self.a.FPDFAction_GetType)(ac) {
            1 => self.dest((self.a.FPDFAction_GetDest)(self.h, ac)),
            3 => {
                let n = (self.a.FPDFAction_GetURIPath)(self.h, ac, null_mut(), 0);
                let mut b = vec![0u8; n as usize];
                (self.a.FPDFAction_GetURIPath)(self.h, ac, b.as_mut_ptr() as _, n);
                while b.last() == Some(&0) { b.pop(); }
                Some(Target::Uri(String::from_utf8_lossy(&b).into_owned()))
            }
            _ => None,
        }
    }

    /// Convierte un destino en coordenadas de pagina a espacio de vista.
    pub fn resolve(&mut self, page: usize, x: Option<f32>, y: Option<f32>) -> Option<Pos2> {
        let (_, aff) = self.page(page).ok()?;
        y?;
        let c = aff.page(pos2(0.0, 0.0));
        Some(aff.view(x.unwrap_or(c.x), y.unwrap_or(c.y)))
    }

    pub fn outline(&self) -> Vec<OutlineItem> {
        let mut out = vec![];
        let mut seen = HashSet::new();
        unsafe {
            let mut stack = vec![((self.a.FPDFBookmark_GetFirstChild)(self.h, null_mut()), 0usize)];
            while let Some((b, depth)) = stack.pop() {
                if b.is_null() || out.len() > 20_000 || !seen.insert(b as usize) { continue; }
                stack.push(((self.a.FPDFBookmark_GetNextSibling)(self.h, b), depth));
                let title = read_wide(|p, n| (self.a.FPDFBookmark_GetTitle)(b, p, n));
                let target = self.dest((self.a.FPDFBookmark_GetDest)(self.h, b)).or_else(|| self.action((self.a.FPDFBookmark_GetAction)(b)));
                let child = (self.a.FPDFBookmark_GetFirstChild)(self.h, b);
                out.push(OutlineItem { depth, title, target, has_children: !child.is_null() });
                if !child.is_null() && depth < 32 { stack.push((child, depth + 1)); }
            }
        }
        out
    }

    pub fn meta(&self, tag: &str) -> String {
        let t = CString::new(tag).unwrap();
        read_wide(|p, n| unsafe { (self.a.FPDF_GetMetaText)(self.h, t.as_ptr(), p, n) })
    }
    pub fn pdf_version(&self) -> String {
        let mut v = 0;
        unsafe { (self.a.FPDF_GetFileVersion)(self.h, &mut v) };
        format!("{}.{}", v / 10, v % 10)
    }

    pub fn page_text(&mut self, i: usize) -> Arc<PageText> {
        if let Some(t) = self.text.get(&i) { return t.clone(); }
        let mut t = PageText::default();
        if let Ok((pg, aff)) = self.page(i) {
            unsafe {
                let mut pos = 0;
                let mut l = null_mut();
                while (self.a.FPDFLink_Enumerate)(pg, &mut pos, &mut l) != 0 {
                    let mut r = RectF::default();
                    if (self.a.FPDFLink_GetAnnotRect)(l, &mut r) == 0 { continue; }
                    let tg = self.dest((self.a.FPDFLink_GetDest)(self.h, l)).or_else(|| self.action((self.a.FPDFLink_GetAction)(l)));
                    if let Some(tg) = tg { t.links.push((aff.view_rect(&r), tg)); }
                }
                let tp = (self.a.FPDFText_LoadPage)(pg);
                if !tp.is_null() {
                    for k in 0..(self.a.FPDFText_CountChars)(tp) {
                        let mut r = RectF::default();
                        let ok = (self.a.FPDFText_GetLooseCharBox)(tp, k, &mut r) != 0;
                        t.chars.push(char::from_u32((self.a.FPDFText_GetUnicode)(tp, k)).unwrap_or('\u{fffd}'));
                        t.rects.push(if ok && r.left != r.right && r.top != r.bottom { aff.view_rect(&r) } else { Rect::from_min_size(pos2(0.0, 0.0), Vec2::ZERO) });
                    }
                    let wl = (self.a.FPDFLink_LoadWebLinks)(tp);
                    if !wl.is_null() {
                        for k in 0..(self.a.FPDFLink_CountWebLinks)(wl) {
                            let n = (self.a.FPDFLink_GetURL)(wl, k, null_mut(), 0);
                            let mut b = vec![0u16; n.max(0) as usize];
                            (self.a.FPDFLink_GetURL)(wl, k, b.as_mut_ptr(), n);
                            while b.last() == Some(&0) { b.pop(); }
                            let url = String::from_utf16_lossy(&b);
                            for q in 0..(self.a.FPDFLink_CountRects)(wl, k) {
                                let (mut le, mut to, mut ri, mut bo) = (0.0, 0.0, 0.0, 0.0);
                                if (self.a.FPDFLink_GetRect)(wl, k, q, &mut le, &mut to, &mut ri, &mut bo) != 0 {
                                    let r = RectF { left: le as f32, top: to as f32, right: ri as f32, bottom: bo as f32 };
                                    t.links.push((aff.view_rect(&r), Target::Uri(url.clone())));
                                }
                            }
                        }
                        (self.a.FPDFLink_CloseWebLinks)(wl);
                    }
                    (self.a.FPDFText_ClosePage)(tp);
                }
            }
        }
        let t = Arc::new(t);
        self.text.insert(i, t.clone());
        t
    }

    pub fn range_text(&mut self, a: (usize, usize), b: (usize, usize)) -> String {
        let mut s = String::new();
        for p in a.0..=b.0.min(self.sizes.len().saturating_sub(1)) {
            let t = self.page_text(p);
            if p > a.0 && !s.is_empty() && !s.ends_with('\n') { s.push_str("\r\n"); }
            s += &t.text(if p == a.0 { a.1 } else { 0 }, if p == b.0 { b.1 } else { usize::MAX });
        }
        s
    }

    // --- ediciones -------------------------------------------------------

    fn bump(&mut self, p: usize) { *self.versions.entry(p).or_insert(0) += 1; }
    pub fn dirty(&self) -> bool { self.undo.last().map_or(0, |o| o.id) != self.saved }
    pub fn can_undo(&self) -> bool { !self.undo.is_empty() }
    pub fn can_redo(&self) -> bool { !self.redo.is_empty() }

    fn push(&mut self, items: Vec<(usize, String)>, add: bool) -> Vec<usize> {
        let mut pages: Vec<usize> = items.iter().map(|i| i.0).collect();
        pages.dedup();
        for p in &pages { self.bump(*p); }
        if !items.is_empty() {
            self.undo.push(Op { id: self.next, items, add });
            self.next += 1;
            self.redo.clear();
        }
        pages
    }

    unsafe fn new_annot(&self, pg: H, kind: c_int) -> Result<(H, String), String> {
        let an = (self.a.FPDFPage_CreateAnnot)(pg, kind);
        if an.is_null() { return Err("could not create the mark".into()); }
        let id = unique();
        (self.a.FPDFAnnot_SetStringValue)(an, c"NM".as_ptr(), wide(&id).as_ptr());
        (self.a.FPDFAnnot_SetFlags)(an, PRINT);
        Ok((an, id))
    }

    unsafe fn annot_id(&self, an: H) -> String {
        read_wide(|p, n| (self.a.FPDFAnnot_GetStringValue)(an, c"NM".as_ptr(), p as _, n))
    }

    /// Subraya rangos de caracteres (pagina, desde, hasta).
    pub fn highlight(&mut self, ranges: &[(usize, usize, usize)], m: Mark) -> Result<Vec<usize>, String> {
        let mut items = vec![];
        let [cr, cg, cb, _] = m.color.to_array();
        for &(p, a, b) in ranges {
            let rects = self.page_text(p).line_rects(a, b);
            if rects.is_empty() { continue; }
            let (pg, aff) = self.page(p)?;
            unsafe {
                let (an, id) = self.new_annot(pg, HIGHLIGHT)?;
                (self.a.FPDFAnnot_SetColor)(an, 0, cr as _, cg as _, cb as _, if m.under { 255 } else { OVER as _ });
                let all = aff.page_rect(rects.iter().skip(1).fold(rects[0], |x, r| x.union(*r)));
                (self.a.FPDFAnnot_SetRect)(an, &all);
                let mut ap = format!("/GS gs {} {} {} rg", cr as f32 / 255.0, cg as f32 / 255.0, cb as f32 / 255.0);
                for r in &rects {
                    let r = aff.page_rect(*r);
                    ap += &format!(" {} {} {} {} re", r.left, r.bottom, r.right - r.left, r.top - r.bottom);
                    let q: Quad = [r.left, r.top, r.right, r.top, r.left, r.bottom, r.right, r.bottom];
                    (self.a.FPDFAnnot_AppendAttachmentPoints)(an, &q);
                }
                // Sin aspecto propio, PDFium (y los demas lectores) multiplican: el negro no cambia.
                if !m.under { (self.a.FPDFAnnot_SetAP)(an, 0, wide(&(ap + " f")).as_ptr()); }
                (self.a.FPDFPage_CloseAnnot)(an);
                items.push((p, id));
            }
        }
        Ok(self.push(items, true))
    }

    pub fn ink(&mut self, s: &Stroke) -> Result<Vec<usize>, String> {
        let (pg, aff) = self.page(s.page)?;
        let mut pts: Vec<PointF> = s.pts.iter().map(|p| { let v = aff.page(*p); PointF { x: v.x, y: v.y } }).collect();
        if pts.is_empty() { return Ok(vec![]); }
        if pts.len() == 1 { pts.push(PointF { x: pts[0].x + 0.01, y: pts[0].y }); }
        let mut r = RectF { left: f32::MAX, bottom: f32::MAX, right: f32::MIN, top: f32::MIN };
        for p in &pts {
            r.left = r.left.min(p.x - s.width); r.right = r.right.max(p.x + s.width);
            r.bottom = r.bottom.min(p.y - s.width); r.top = r.top.max(p.y + s.width);
        }
        let [cr, cg, cb, _] = s.color.to_array().map(u32::from);
        unsafe {
            let (an, id) = self.new_annot(pg, INK)?;
            (self.a.FPDFAnnot_SetColor)(an, 0, cr, cg, cb, 255);
            (self.a.FPDFAnnot_SetRect)(an, &r);
            (self.a.FPDFAnnot_AddInkStroke)(an, pts.as_ptr(), pts.len());
            let o = (self.a.FPDFPageObj_CreateNewPath)(pts[0].x, pts[0].y);
            for p in &pts[1..] { (self.a.FPDFPath_LineTo)(o, p.x, p.y); }
            (self.a.FPDFPageObj_SetStrokeColor)(o, cr, cg, cb, 255);
            (self.a.FPDFPageObj_SetStrokeWidth)(o, s.width);
            (self.a.FPDFPageObj_SetLineCap)(o, 1);
            (self.a.FPDFPageObj_SetLineJoin)(o, 1);
            (self.a.FPDFPath_SetDrawMode)(o, 0, 1);
            let ok = (self.a.FPDFAnnot_AppendObject)(an, o);
            (self.a.FPDFPage_CloseAnnot)(an);
            if ok == 0 { return Err("could not save the drawing".into()); }
            Ok(self.push(vec![(s.page, id)], true))
        }
    }

    pub fn add_text(&mut self, t: &TextBox) -> Result<Vec<usize>, String> {
        let (pg, aff) = self.page(t.page)?;
        // Ejes de la pantalla (derecha, abajo) expresados en espacio de vista.
        let (right, down) = match t.rot % 4 {
            0 => (vec2(1.0, 0.0), vec2(0.0, 1.0)),
            1 => (vec2(0.0, -1.0), vec2(1.0, 0.0)),
            2 => (vec2(-1.0, 0.0), vec2(0.0, -1.0)),
            _ => (vec2(0.0, 1.0), vec2(-1.0, 0.0)),
        };
        let lin = |v: Vec2| aff.u * v.x + aff.v * v.y;
        let (px, up) = (lin(right), lin(-down));
        let [cr, cg, cb, _] = t.color.to_array().map(u32::from);
        unsafe {
            let font = (self.a.FPDFText_LoadStandardFont)(self.h, c"Helvetica".as_ptr());
            if font.is_null() { return Err("could not load the font".into()); }
            let mut objs = vec![];
            let mut r = RectF { left: f32::MAX, bottom: f32::MAX, right: f32::MIN, top: f32::MIN };
            for (n, line) in t.text.lines().enumerate() {
                if line.trim().is_empty() { continue; }
                let o = (self.a.FPDFPageObj_CreateTextObj)(self.h, font, t.size);
                (self.a.FPDFText_SetText)(o, wide(line).as_ptr());
                (self.a.FPDFPageObj_SetFillColor)(o, cr, cg, cb, 255);
                let base = aff.page(t.at + down * (t.size * (0.905 + 1.15 * n as f32)));
                (self.a.FPDFPageObj_Transform)(o, px.x as f64, px.y as f64, up.x as f64, up.y as f64, base.x as f64, base.y as f64);
                let (mut l, mut b, mut ri, mut to) = (0.0, 0.0, 0.0, 0.0);
                (self.a.FPDFPageObj_GetBounds)(o, &mut l, &mut b, &mut ri, &mut to);
                r.left = r.left.min(l - 2.0); r.bottom = r.bottom.min(b - 2.0);
                r.right = r.right.max(ri + 2.0); r.top = r.top.max(to + 2.0);
                objs.push(o);
            }
            if objs.is_empty() { (self.a.FPDFFont_Close)(font); return Ok(vec![]); }
            let (an, id) = self.new_annot(pg, STAMP)?;
            (self.a.FPDFAnnot_SetRect)(an, &r);
            let mut ok = true;
            for o in objs { ok &= (self.a.FPDFAnnot_AppendObject)(an, o) != 0; }
            (self.a.FPDFPage_CloseAnnot)(an);
            (self.a.FPDFFont_Close)(font);
            if !ok { return Err("could not add the text".into()); }
            Ok(self.push(vec![(t.page, id)], true))
        }
    }

    /// Borra la marca bajo el punto. Devuelve las paginas tocadas.
    pub fn erase(&mut self, page: usize, at: Pos2, what: Erase) -> Result<Vec<usize>, String> {
        let (pg, aff) = self.page(page)?;
        let q = aff.page(at);
        let inside = |xs: &[f32], ys: &[f32], m: f32| {
            let mm = |v: &[f32]| v.iter().fold((f32::MAX, f32::MIN), |m, x| (m.0.min(*x), m.1.max(*x)));
            let ((l, r), (b, t)) = (mm(xs), mm(ys));
            q.x >= l - m && q.x <= r + m && q.y >= b - m && q.y <= t + m
        };
        let mut items = vec![];
        unsafe {
            for i in (0..(self.a.FPDFPage_GetAnnotCount)(pg)).rev() {
                let an = (self.a.FPDFPage_GetAnnot)(pg, i);
                if an.is_null() { continue; }
                let kind = (self.a.FPDFAnnot_GetSubtype)(an);
                let flags = (self.a.FPDFAnnot_GetFlags)(an);
                let mut hit = false;
                if flags & HIDDEN == 0 {
                    if what == Erase::Highlight && kind == HIGHLIGHT {
                        for k in 0..(self.a.FPDFAnnot_CountAttachmentPoints)(an) {
                            let mut p: Quad = [0.0; 8];
                            (self.a.FPDFAnnot_GetAttachmentPoints)(an, k, &mut p);
                            hit |= inside(&[p[0], p[2], p[4], p[6]], &[p[1], p[3], p[5], p[7]], 0.5);
                        }
                    } else if what == Erase::Drawn && (kind == INK || kind == STAMP) {
                        let mut r = RectF::default();
                        (self.a.FPDFAnnot_GetRect)(an, &mut r);
                        hit = inside(&[r.left, r.right], &[r.bottom, r.top], 1.0);
                    }
                }
                if hit {
                    let mut id = self.annot_id(an);
                    if id.is_empty() {
                        id = unique();
                        (self.a.FPDFAnnot_SetStringValue)(an, c"NM".as_ptr(), wide(&id).as_ptr());
                    }
                    (self.a.FPDFAnnot_SetFlags)(an, flags | HIDDEN);
                    self.hidden.insert((page, id.clone()));
                    items.push((page, id));
                }
                (self.a.FPDFPage_CloseAnnot)(an);
                if hit && what == Erase::Drawn { break; }
            }
        }
        Ok(self.push(items, false))
    }

    fn show(&mut self, items: &[(usize, String)], visible: bool) -> Vec<usize> {
        let mut pages = vec![];
        for (p, id) in items {
            let Ok((pg, _)) = self.page(*p) else { continue };
            unsafe {
                for i in 0..(self.a.FPDFPage_GetAnnotCount)(pg) {
                    let an = (self.a.FPDFPage_GetAnnot)(pg, i);
                    if an.is_null() { continue; }
                    if self.annot_id(an) == *id {
                        let f = (self.a.FPDFAnnot_GetFlags)(an);
                        (self.a.FPDFAnnot_SetFlags)(an, if visible { f & !HIDDEN } else { f | HIDDEN });
                    }
                    (self.a.FPDFPage_CloseAnnot)(an);
                }
            }
            if visible { self.hidden.remove(&(*p, id.clone())); } else { self.hidden.insert((*p, id.clone())); }
            self.bump(*p);
            pages.push(*p);
        }
        pages
    }
    pub fn undo(&mut self) -> Vec<usize> {
        let Some(op) = self.undo.pop() else { return vec![] };
        let p = self.show(&op.items, !op.add);
        self.redo.push(op);
        p
    }
    pub fn redo(&mut self) -> Vec<usize> {
        let Some(op) = self.redo.pop() else { return vec![] };
        let p = self.show(&op.items, op.add);
        self.undo.push(op);
        p
    }

    fn bytes(&self) -> Result<Vec<u8>, String> { self.bytes_as(0) }
    fn bytes_as(&self, flags: c_ulong) -> Result<Vec<u8>, String> {
        let mut w = FileWrite { version: 1, write: write_block, out: vec![] };
        let ok = unsafe { (self.a.FPDF_SaveAsCopy)(self.h, &mut w, flags) };
        if ok == 0 || w.out.is_empty() { return Err("PDFium could not generate the file".into()); }
        Ok(w.out)
    }

    /// PDF resultante, ya comprobado: se vuelve a abrir antes de darlo por bueno.
    pub fn to_bytes(&self) -> Result<Vec<u8>, String> {
        let out = self.bytes()?;
        let pw = self.password.as_ref().map(|p| p.to_string_lossy().into_owned());
        let mut copy = Doc::open(out.clone(), pw.as_deref()).map_err(|_| "the new PDF could not be verified; the original was not touched".to_string())?;
        if copy.sizes.len() != self.sizes.len() { return Err("the new PDF is incomplete; the original was not touched".into()); }
        if self.hidden.is_empty() { return Ok(out); }
        for (p, id) in &self.hidden {
            let (pg, _) = copy.page(*p)?;
            unsafe {
                for i in (0..(self.a.FPDFPage_GetAnnotCount)(pg)).rev() {
                    let an = (self.a.FPDFPage_GetAnnot)(pg, i);
                    if an.is_null() { continue; }
                    let found = self.annot_id(an) == *id;
                    (self.a.FPDFPage_CloseAnnot)(an);
                    if found { (self.a.FPDFPage_RemoveAnnot)(pg, i); }
                }
            }
        }
        copy.bytes()
    }

    /// PDF para el dialogo de impresion del sistema: sin contraseña y, si no se
    /// quieren, sin anotaciones (salvo los campos de formulario).
    #[cfg(any(not(windows), test))]
    pub fn print_bytes(&self, annots: bool) -> Result<Vec<u8>, String> {
        const WIDGET: c_int = 20;
        const REMOVE_SECURITY: c_ulong = 3;
        let pw = self.password.as_ref().map(|p| p.to_string_lossy().into_owned());
        let mut copy = Doc::open(self.to_bytes()?, pw.as_deref()).map_err(|_| "the document could not be prepared".to_string())?;
        for p in 0..if annots { 0 } else { copy.sizes.len() } {
            let (pg, _) = copy.page(p)?;
            unsafe {
                for i in (0..(self.a.FPDFPage_GetAnnotCount)(pg)).rev() {
                    let an = (self.a.FPDFPage_GetAnnot)(pg, i);
                    if an.is_null() { continue; }
                    let kind = (self.a.FPDFAnnot_GetSubtype)(an);
                    (self.a.FPDFPage_CloseAnnot)(an);
                    if kind != WIDGET { (self.a.FPDFPage_RemoveAnnot)(pg, i); }
                }
            }
        }
        copy.bytes_as(REMOVE_SECURITY)
    }

    pub fn save(&mut self, path: &Path) -> Result<(), String> {
        let bytes = self.to_bytes()?;
        replace_file(path, &bytes)?;
        self.saved = self.undo.last().map_or(0, |o| o.id);
        Ok(())
    }
}

fn unique() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("v{t:x}-{:x}", N.fetch_add(1, Ordering::Relaxed))
}

/// Escribe en un temporal al lado y sustituye el original de golpe: un fallo a
/// medias nunca deja el PDF a medio escribir.
fn replace_file(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    // Un enlace simbolico debe seguir siendolo: se sustituye el archivo al que apunta.
    #[cfg(not(windows))]
    let real = std::fs::canonicalize(path);
    #[cfg(not(windows))]
    let path = real.as_deref().unwrap_or(path);
    let name = path.file_name().ok_or("invalid path")?.to_string_lossy().into_owned();
    let tmp = path.with_file_name(format!(".{name}.{}.tmp", std::process::id()));
    #[cfg(windows)]
    let w = |p: &Path| std::os::windows::ffi::OsStrExt::encode_wide(p.as_os_str()).chain([0]).collect::<Vec<u16>>();
    let res = (|| {
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        if !path.exists() { return std::fs::rename(&tmp, path); }
        if std::fs::metadata(path)?.permissions().readonly() {
            return Err(std::io::Error::other("the file is read-only"));
        }
        #[cfg(windows)]
        {
            let ok = unsafe { windows_sys::Win32::Storage::FileSystem::ReplaceFileW(w(path).as_ptr(), w(&tmp).as_ptr(), null(), 0, null(), null()) };
            if ok == 0 { return Err(std::io::Error::last_os_error()); }
            Ok(())
        }
        #[cfg(not(windows))]
        {
            std::fs::set_permissions(&tmp, std::fs::metadata(path)?.permissions())?;
            std::fs::rename(&tmp, path)
        }
    })();
    res.map_err(|e: std::io::Error| {
        let _ = std::fs::remove_file(&tmp);
        match e.raw_os_error() {
            Some(32) | Some(1175) if cfg!(windows) => "another program has the file open and is locking it".into(),
            _ if e.kind() == std::io::ErrorKind::PermissionDenied => "no permission to write to that file".into(),
            _ => e.to_string(),
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;
    static LOCK: Mutex<()> = Mutex::new(());

    /// PDF minimo de una pagina, con giro opcional.
    fn sample(rotate: i32) -> Vec<u8> {
        let s = "BT /F1 24 Tf 72 700 Td (Hola mundo fosforito) Tj 0 -40 Td (Segunda linea) Tj ET";
        let objs = [
            "<</Type/Catalog/Pages 2 0 R>>".to_string(),
            "<</Type/Pages/Kids[3 0 R]/Count 1>>".into(),
            format!("<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Rotate {rotate}/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>"),
            format!("<</Length {}>>stream\n{s}\nendstream", s.len()),
            "<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>".into(),
        ];
        let mut o = String::from("%PDF-1.7\n");
        let mut off = vec![];
        for (i, b) in objs.iter().enumerate() { off.push(o.len()); o += &format!("{} 0 obj{b}endobj\n", i + 1); }
        let x = o.len();
        o += "xref\n0 6\n0000000000 65535 f \n";
        for f in off { o += &format!("{f:010} 00000 n \n"); }
        o += &format!("trailer<</Size 6/Root 1 0 R>>\nstartxref\n{x}\n%%EOF");
        o.into_bytes()
    }

    fn count(d: &mut Doc, pred: fn(&[u8]) -> bool) -> usize {
        let s = d.sizes[0];
        let f = [s.x as i32, s.y as i32];
        d.render(0, f, [0, 0, f[0], f[1]], 0, true, false).unwrap().chunks(4).filter(|p| pred(p)).count()
    }
    fn yellow(p: &[u8]) -> bool { p[0] > 240 && p[1] > 240 && p[2] < 20 }
    fn black(p: &[u8]) -> bool { p[0] < 60 && p[1] < 60 && p[2] < 60 }
    fn red(p: &[u8]) -> bool { p[0] > 200 && p[1] < 60 && p[2] < 60 }

    #[test]
    fn highlight_save_undo_erase() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("visorpdf-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for rot in [0, 90, 180, 270] {
            let path = dir.join(format!("á {rot}.pdf"));
            std::fs::write(&path, sample(rot)).unwrap();
            let mut d = Doc::open(std::fs::read(&path).unwrap(), None).unwrap();
            let t = d.page_text(0);
            let (h, _) = find_all(&t.chars, "hola mundo fosforito")[0]; // al girar cambia el orden
            let ink = count(&mut d, black);
            assert_eq!(count(&mut d, yellow), 0);
            d.highlight(&[(0, h, h + 10)], Mark { color: Color32::from_rgb(255, 255, 0), under: true }).unwrap();
            let y = count(&mut d, yellow);
            assert!(y > 1000, "rot {rot}: {y}");
            assert!(count(&mut d, black) * 10 >= ink * 9, "el texto sigue legible");
            assert!(d.dirty());
            d.save(&path).unwrap();
            assert!(!d.dirty());
            // reabierto desde la misma ruta
            let mut e = Doc::open(std::fs::read(&path).unwrap(), None).unwrap();
            assert_eq!(count(&mut e, yellow), y);
            // borrar una marca que ya venia en el archivo, deshacer, rehacer, guardar
            let c = e.page_text(0).rects[h + 1].center();
            assert_eq!(e.erase(0, c, Erase::Highlight).unwrap(), vec![0]);
            assert_eq!(count(&mut e, yellow), 0);
            e.undo();
            assert_eq!(count(&mut e, yellow), y);
            assert!(!e.dirty());
            e.redo();
            e.save(&path).unwrap();
            e.undo();
            assert_eq!(count(&mut e, yellow), y);
            assert!(e.dirty());
            let mut f = Doc::open(std::fs::read(&path).unwrap(), None).unwrap();
            assert_eq!(count(&mut f, yellow), 0);
            unsafe { let p = f.page(0).unwrap().0; assert_eq!((f.a.FPDFPage_GetAnnotCount)(p), 0); }
        }
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 4, "sin temporales sobrantes");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    fn pixels(d: &mut Doc) -> Vec<u8> {
        let s = d.sizes[0] * 2.0;
        let f = [s.x as i32, s.y as i32];
        d.render(0, f, [0, 0, f[0], f[1]], 0, true, false).unwrap()
    }
    /// Con el color por debajo, cada pixel negro queda identico, sea cual sea el color.
    #[test]
    fn marks_under_keep_black() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for (name, color) in crate::marks::PRESETS {
            let mut d = Doc::open(sample(0), None).unwrap();
            let before = pixels(&mut d);
            d.highlight(&[(0, 0, 20)], Mark { color, under: true }).unwrap();
            let after = pixels(&mut d);
            let want = color.to_array();
            let (mut ink, mut paper) = (0, 0);
            for (a, b) in before.chunks(4).zip(after.chunks(4)) {
                if a[..3] == [0, 0, 0] { ink += 1; assert_eq!(a, b, "{name}"); }
                if a[..3] == [255, 255, 255] && a != b { paper += 1; assert!((0..3).all(|k| b[k].abs_diff(want[k]) < 3), "{name}: {b:?}"); }
            }
            assert!(ink > 500 && paper > 2000, "{name}: {ink} {paper}");
        }
    }
    /// PDF con contraseña: se pide, se abre, se edita y al guardar sigue protegido.
    #[test]
    fn passwords() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("visorpdf-clave-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["rc4", "aes128", "aes256"] {
            let data = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/clave-{name}.pdf"))).unwrap();
            let locked = |b: &[u8], p: Option<&str>| matches!(Doc::open(b.to_vec(), p), Err(OpenError::Password));
            assert!(locked(&data, None) && locked(&data, Some("")) && locked(&data, Some("otra")), "{name}");
            let mut d = Doc::open(data, Some("clavé ñ")).unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert!(d.page_text(0).text(0, 100).contains("hola mundo"), "{name}");
            d.highlight(&[(0, 0, 10)], Mark { color: Color32::from_rgb(255, 255, 0), under: true }).unwrap();
            let path = dir.join(format!("{name}.pdf"));
            d.save(&path).unwrap_or_else(|e| panic!("{name}: {e}"));
            let saved = std::fs::read(&path).unwrap();
            assert!(locked(&saved, None), "{name}: al guardar ha perdido la contraseña");
            let mut e = Doc::open(saved, Some("clavé ñ")).unwrap_or_else(|e| panic!("{name} guardado: {e:?}"));
            assert!(count(&mut e, yellow) > 500 && e.page_text(1).text(0, 100).contains("hola mundo"), "{name}");
            // Al imprimir va sin contraseña, con las marcas o sin ellas.
            for annots in [true, false] {
                let mut p = Doc::open(d.print_bytes(annots).unwrap(), None).unwrap_or_else(|e| panic!("{name} imprimir: {e:?}"));
                assert!((count(&mut p, yellow) > 500) == annots && p.page_text(1).text(0, 100).contains("hola mundo"), "{name} {annots}");
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// Guardar a traves de un enlace lo conserva, y tambien los permisos.
    #[cfg(unix)]
    #[test]
    fn save_keeps_links_and_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("visorpdf-link-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (real, link) = (dir.join("a.pdf"), dir.join("b.pdf"));
        std::fs::write(&real, b"viejo").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o640)).unwrap();
        std::os::unix::fs::symlink(&real, &link).unwrap();
        replace_file(&link, b"nuevo").unwrap();
        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink());
        assert_eq!(std::fs::read(&real).unwrap(), b"nuevo");
        assert_eq!(std::fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o640);
        let _ = std::fs::remove_dir_all(&dir);
    }
    #[test]
    fn marks_over_text() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let dir = std::env::temp_dir().join(format!("visorpdf-marks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.pdf");
        let c = Color32::from_rgb(255, 80, 80);
        let mut d = Doc::open(sample(0), None).unwrap();
        let before = pixels(&mut d);
        d.highlight(&[(0, 0, 20)], Mark { color: c, under: false }).unwrap();
        for saved in [false, true] {
            if saved { d.save(&path).unwrap(); d = Doc::open(std::fs::read(&path).unwrap(), None).unwrap(); }
            let after = pixels(&mut d);
            let (mut ink, mut paper) = (0, 0);
            for (a, b) in before.chunks(4).zip(after.chunks(4)) {
                if a == b { continue; }
                if a[..3] == [0, 0, 0] { ink += 1; assert!(b[0].abs_diff(128) < 4 && b[1].abs_diff(40) < 4, "{b:?}"); }
                if a[..3] == [255, 255, 255] { paper += 1; assert!(b[0] > 250 && b[1].abs_diff(168) < 4, "{b:?}"); }
            }
            assert!(ink > 500 && paper > 2000, "{ink} {paper}");
        }
        // Un clic tambien quita las de este tipo.
        let at = d.page_text(0).rects[3].center();
        assert_eq!(d.erase(0, at, Erase::Highlight).unwrap(), vec![0]);
        assert_eq!(pixels(&mut d), before);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn ink_and_text_survive_roundtrip() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        for rot in [0, 90] {
            for vrot in 0..4u8 {
                let mut d = Doc::open(sample(rot), None).unwrap();
                d.ink(&Stroke { page: 0, pts: vec![pos2(100.0, 300.0), pos2(200.0, 350.0)], width: 4.0, color: Color32::from_rgb(255, 0, 0) }).unwrap();
                let a = count(&mut d, red);
                assert!(a > 200, "{a}");
                d.add_text(&TextBox { page: 0, at: pos2(300.0, 400.0), rot: vrot, text: "Año ñu\nDOS".into(), size: 30.0, color: Color32::from_rgb(255, 0, 0) }).unwrap();
                let b = count(&mut d, red);
                assert!(b > a + 200, "rot {rot}/{vrot}: {a} {b}");
                let mut e = Doc::open(d.to_bytes().unwrap(), None).unwrap();
                assert_eq!(count(&mut e, red), b);
                d.undo();
                assert_eq!(count(&mut d, red), a);
            }
        }
    }

    #[test]
    fn search_ignores_case_accents_and_breaks() {
        let c: Vec<char> = "Una Canción\r\nmuy ﬁna, cancion".chars().collect();
        assert_eq!(find_all(&c, "cancion").len(), 2);
        assert_eq!(find_all(&c, "CANCIÓN MUY FINA").len(), 1);
        assert!(find_all(&c, " ").is_empty());
    }

    #[test]
    fn garbage_is_an_error() {
        let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        assert!(matches!(Doc::open(b"hola".to_vec(), None), Err(OpenError::Other(_))));
    }
}
