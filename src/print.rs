//! Impresion con el dialogo de Windows.
use crate::doc::Doc;
use std::mem::{size_of, zeroed};
use windows_sys::Win32::Foundation::{GlobalFree, HWND};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::Xps::*;
use windows_sys::Win32::UI::Controls::Dialogs::*;

pub struct Job { dc: usize, from: usize, to: usize, annots: bool, name: String, out: Option<Vec<u16>> }

/// Muestra el dialogo (bloquea: llamar desde un hilo aparte). None = cancelado.
pub fn dialog(owner: isize, pages: usize, current: usize, annots: bool, name: String) -> Option<Job> {
    unsafe {
        let n = pages.min(u16::MAX as usize) as u16;
        let mut d: PRINTDLGW = zeroed();
        d.lStructSize = size_of::<PRINTDLGW>() as u32;
        d.hwndOwner = owner as HWND;
        d.Flags = PD_RETURNDC | PD_ALLPAGES | PD_NOSELECTION | PD_USEDEVMODECOPIESANDCOLLATE;
        d.nMinPage = 1;
        d.nMaxPage = n;
        d.nFromPage = (current as u16).saturating_add(1).min(n);
        d.nToPage = d.nFromPage;
        d.nCopies = 1;
        if PrintDlgW(&mut d) == 0 { return None; }
        if !d.hDevMode.is_null() { GlobalFree(d.hDevMode); }
        if !d.hDevNames.is_null() { GlobalFree(d.hDevNames); }
        if d.hDC.is_null() { return None; }
        let (a, b) = if d.Flags & PD_PAGENUMS != 0 { (d.nFromPage.min(d.nToPage) as usize - 1, d.nFromPage.max(d.nToPage) as usize - 1) } else { (0, pages - 1) };
        Some(Job { dc: d.hDC as usize, from: a, to: b.min(pages - 1), annots, name, out: None })
    }
}

pub fn run(doc: &mut Doc, job: Job) -> Result<usize, String> {
    let dc = job.dc as HDC;
    let r = unsafe { pages(doc, &job, dc) };
    unsafe { DeleteDC(dc) };
    r
}

unsafe fn pages(doc: &mut Doc, job: &Job, dc: HDC) -> Result<usize, String> {
    let name: Vec<u16> = job.name.encode_utf16().chain([0]).collect();
    let mut di: DOCINFOW = zeroed();
    di.cbSize = size_of::<DOCINFOW>() as i32;
    di.lpszDocName = name.as_ptr();
    if let Some(o) = &job.out { di.lpszOutput = o.as_ptr(); }
    if StartDocW(dc, &di) <= 0 { return Err("the printer rejected the job or it was canceled".into()); }
    let cap = |i: u32| GetDeviceCaps(dc, i as i32) as f32;
    let (pw, ph) = (cap(PHYSICALWIDTH), cap(PHYSICALHEIGHT));
    let (ox, oy) = (cap(PHYSICALOFFSETX), cap(PHYSICALOFFSETY));
    let (dx, dy) = (cap(LOGPIXELSX), cap(LOGPIXELSY));
    let (aw, ah) = (cap(HORZRES), cap(VERTRES));
    for p in job.from..=job.to {
        let s = doc.sizes[p];
        let turn = (s.x > s.y) != (pw / dx > ph / dy);
        let (w, h) = if turn { (s.y, s.x) } else { (s.x, s.y) };
        // Tamaño real; se reduce solo si la pagina no cabe en el papel.
        let (tw, th) = (w / 72.0 * dx, h / 72.0 * dy);
        let k = if tw > pw * 1.01 || th > ph * 1.01 { (aw / tw).min(ah / th) } else { 1.0 };
        let (tw, th) = (tw * k, th * k);
        let q = (300.0 / dx.max(dy)).min(1.0);
        let (bw, bh) = ((tw * q).round().max(1.0) as i32, (th * q).round().max(1.0) as i32);
        let px = match doc.render(p, [bw, bh], [0, 0, bw, bh], turn as u8, job.annots, true) {
            Ok(b) => b,
            Err(e) => { AbortDoc(dc); return Err(e); }
        };
        if StartPage(dc) <= 0 { AbortDoc(dc); return Err("the printer canceled the job".into()); }
        let mut bi: BITMAPINFO = zeroed();
        bi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = bw;
        bi.bmiHeader.biHeight = -bh;
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;
        SetStretchBltMode(dc, HALFTONE as _);
        let x = ((pw - tw) / 2.0 - ox).round() as i32;
        let y = ((ph - th) / 2.0 - oy).round() as i32;
        StretchDIBits(dc, x, y, tw.round() as i32, th.round() as i32, 0, 0, bw, bh, px.as_ptr() as _, &bi, DIB_RGB_COLORS, SRCCOPY);
        if EndPage(dc) <= 0 { AbortDoc(dc); return Err("the printer canceled the job".into()); }
    }
    EndDoc(dc);
    Ok(job.to + 1 - job.from)
}

#[cfg(test)]
mod tests {
    use super::*;
    /// Manual: PRINT_IN=a.pdf PRINT_OUT=b.pdf cargo test print_to_file -- --ignored
    #[test]
    #[ignore]
    fn print_to_file() {
        let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        let mut d = Doc::open(std::fs::read(std::env::var("PRINT_IN").unwrap()).unwrap(), None).unwrap();
        let dc = unsafe { CreateDCW(std::ptr::null(), w("Microsoft Print to PDF").as_ptr(), std::ptr::null(), std::ptr::null()) };
        assert!(!dc.is_null());
        let job = Job { dc: dc as usize, from: 2, to: 3, annots: true, name: "prueba".into(), out: Some(w(&std::env::var("PRINT_OUT").unwrap())) };
        assert_eq!(run(&mut d, job).unwrap(), 2);
    }
}
