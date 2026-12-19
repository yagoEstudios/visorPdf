//! Enlaces minimos a pdfium.dll (el motor PDF de Chromium).
#![allow(non_snake_case, clippy::too_many_arguments)]
use std::ffi::{c_char, c_int, c_uint, c_ulong, c_void};

pub type H = *mut c_void;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug)]
pub struct RectF { pub left: f32, pub top: f32, pub right: f32, pub bottom: f32 }
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SizeF { pub w: f32, pub h: f32 }
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct PointF { pub x: f32, pub y: f32 }
/// x1,y1 .. x4,y4: sup-izq, sup-der, inf-izq, inf-der.
pub type Quad = [f32; 8];

#[repr(C)]
pub struct Config { pub version: c_int, pub paths: H, pub isolate: H, pub slot: c_uint, pub platform: H, pub renderer: c_int, pub extra: [usize; 4] }

#[repr(C)]
pub struct FileWrite {
    pub version: c_int,
    pub write: unsafe extern "C" fn(*mut FileWrite, *const c_void, c_ulong) -> c_int,
    pub out: Vec<u8>,
}

macro_rules! api {
    ($($name:ident($($t:ty),*) $(-> $r:ty)?;)*) => {
        pub struct Api { $(pub $name: unsafe extern "C" fn($($t),*) $(-> $r)?,)* _lib: libloading::Library }
        impl Api {
            pub fn load(path: &std::path::Path) -> Result<Api, String> {
                unsafe {
                    let lib = libloading::Library::new(path).map_err(|e| e.to_string())?;
                    Ok(Api { $($name: *lib.get(concat!(stringify!($name), "\0").as_bytes()).map_err(|e| e.to_string())?,)* _lib: lib })
                }
            }
        }
    };
}

api! {
    FPDF_InitLibraryWithConfig(*const Config);
    FPDF_LoadMemDocument64(*const c_void, usize, *const c_char) -> H;
    FPDF_CloseDocument(H);
    FPDF_GetLastError() -> c_ulong;
    FPDF_GetPageCount(H) -> c_int;
    FPDF_GetPageSizeByIndexF(H, c_int, *mut SizeF) -> c_int;
    FPDF_LoadPage(H, c_int) -> H;
    FPDF_ClosePage(H);
    FPDF_RenderPageBitmap(H, H, c_int, c_int, c_int, c_int, c_int, c_int);
    FPDFBitmap_CreateEx(c_int, c_int, c_int, *mut c_void, c_int) -> H;
    FPDFBitmap_Destroy(H);
    FPDF_DeviceToPage(H, c_int, c_int, c_int, c_int, c_int, c_int, c_int, *mut f64, *mut f64) -> c_int;
    FPDF_GetMetaText(H, *const c_char, *mut c_void, c_ulong) -> c_ulong;
    FPDF_GetFileVersion(H, *mut c_int) -> c_int;
    FPDF_SaveAsCopy(H, *mut FileWrite, c_ulong) -> c_int;
    FPDFText_LoadPage(H) -> H;
    FPDFText_ClosePage(H);
    FPDFText_CountChars(H) -> c_int;
    FPDFText_GetUnicode(H, c_int) -> c_uint;
    FPDFText_GetLooseCharBox(H, c_int, *mut RectF) -> c_int;
    FPDFText_LoadStandardFont(H, *const c_char) -> H;
    FPDFText_SetText(H, *const u16) -> c_int;
    FPDFFont_Close(H);
    FPDFPageObj_CreateTextObj(H, H, f32) -> H;
    FPDFPageObj_CreateNewPath(f32, f32) -> H;
    FPDFPageObj_Transform(H, f64, f64, f64, f64, f64, f64);
    FPDFPageObj_GetBounds(H, *mut f32, *mut f32, *mut f32, *mut f32) -> c_int;
    FPDFPageObj_SetFillColor(H, c_uint, c_uint, c_uint, c_uint) -> c_int;
    FPDFPageObj_SetStrokeColor(H, c_uint, c_uint, c_uint, c_uint) -> c_int;
    FPDFPageObj_SetStrokeWidth(H, f32) -> c_int;
    FPDFPageObj_SetLineCap(H, c_int) -> c_int;
    FPDFPageObj_SetLineJoin(H, c_int) -> c_int;
    FPDFPath_LineTo(H, f32, f32) -> c_int;
    FPDFPath_SetDrawMode(H, c_int, c_int) -> c_int;
    FPDFPage_CreateAnnot(H, c_int) -> H;
    FPDFPage_GetAnnotCount(H) -> c_int;
    FPDFPage_GetAnnot(H, c_int) -> H;
    FPDFPage_RemoveAnnot(H, c_int) -> c_int;
    FPDFPage_CloseAnnot(H);
    FPDFAnnot_GetSubtype(H) -> c_int;
    FPDFAnnot_AppendObject(H, H) -> c_int;
    FPDFAnnot_SetColor(H, c_int, c_uint, c_uint, c_uint, c_uint) -> c_int;
    FPDFAnnot_AppendAttachmentPoints(H, *const Quad) -> c_int;
    FPDFAnnot_CountAttachmentPoints(H) -> usize;
    FPDFAnnot_GetAttachmentPoints(H, usize, *mut Quad) -> c_int;
    FPDFAnnot_SetRect(H, *const RectF) -> c_int;
    FPDFAnnot_GetRect(H, *mut RectF) -> c_int;
    FPDFAnnot_SetStringValue(H, *const c_char, *const u16) -> c_int;
    FPDFAnnot_GetStringValue(H, *const c_char, *mut u16, c_ulong) -> c_ulong;
    FPDFAnnot_SetAP(H, c_int, *const u16) -> c_int;
    FPDFAnnot_GetFlags(H) -> c_int;
    FPDFAnnot_SetFlags(H, c_int) -> c_int;
    FPDFAnnot_AddInkStroke(H, *const PointF, usize) -> c_int;
    FPDFBookmark_GetFirstChild(H, H) -> H;
    FPDFBookmark_GetNextSibling(H, H) -> H;
    FPDFBookmark_GetTitle(H, *mut c_void, c_ulong) -> c_ulong;
    FPDFBookmark_GetDest(H, H) -> H;
    FPDFBookmark_GetAction(H) -> H;
    FPDFAction_GetType(H) -> c_ulong;
    FPDFAction_GetDest(H, H) -> H;
    FPDFAction_GetURIPath(H, H, *mut c_void, c_ulong) -> c_ulong;
    FPDFDest_GetDestPageIndex(H, H) -> c_int;
    FPDFDest_GetLocationInPage(H, *mut c_int, *mut c_int, *mut c_int, *mut f32, *mut f32, *mut f32) -> c_int;
    FPDFLink_Enumerate(H, *mut c_int, *mut H) -> c_int;
    FPDFLink_GetAnnotRect(H, *mut RectF) -> c_int;
    FPDFLink_GetDest(H, H) -> H;
    FPDFLink_GetAction(H) -> H;
    FPDFLink_LoadWebLinks(H) -> H;
    FPDFLink_CountWebLinks(H) -> c_int;
    FPDFLink_GetURL(H, c_int, *mut u16, c_int) -> c_int;
    FPDFLink_CountRects(H, c_int) -> c_int;
    FPDFLink_GetRect(H, c_int, c_int, *mut f64, *mut f64, *mut f64, *mut f64) -> c_int;
    FPDFLink_CloseWebLinks(H);
}
