//! Lo que macOS pide a traves del delegado de la aplicacion y winit no atiende:
//! abrir los PDF que llegan del Finder y no salir sin preguntar por los cambios.
use crate::single::CTX;
use block2::RcBlock;
use eframe::egui::ViewportCommand;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{class, ffi, msg_send, rc::Retained, sel};
use objc2_foundation::{NSArray, NSNotification, NSString, NSURL};
use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::OnceLock;

/// Hay cambios sin guardar.
pub static DIRTY: AtomicBool = AtomicBool::new(false);
static TX: OnceLock<Sender<PathBuf>> = OnceLock::new();

extern "C-unwind" fn open_urls(_: &AnyObject, _: Sel, _app: &AnyObject, urls: &NSArray<NSURL>) {
    let Some(tx) = TX.get() else { return };
    for u in urls.iter() {
        let p: Option<Retained<NSString>> = unsafe { msg_send![&u, path] };
        if let Some(p) = p { let _ = tx.send(p.to_string().into()); }
    }
    if let Some(c) = CTX.get() { c.request_repaint(); }
}

/// Cmd+Q, "Salir" del Dock y cierre de sesion. 0 = cancelar, 1 = salir.
extern "C-unwind" fn should_terminate(_: &AnyObject, _: Sel, _app: &AnyObject) -> usize {
    let Some(c) = CTX.get().filter(|_| DIRTY.load(Ordering::Relaxed)) else { return 1 };
    c.send_viewport_cmd(ViewportCommand::Close);
    c.request_repaint();
    0
}

/// winit crea su delegado al arrancar; se le añaden los metodos justo antes de
/// que macOS entregue los PDF con los que se abrio el programa.
pub fn install(tx: Sender<PathBuf>) {
    let _ = TX.set(tx);
    let add = RcBlock::new(|_: NonNull<NSNotification>| unsafe {
        let app: Retained<AnyObject> = msg_send![class!(NSApplication), sharedApplication];
        let Some(d): Option<Retained<AnyObject>> = msg_send![&app, delegate] else { return };
        let cls = d.class() as *const AnyClass as *mut AnyClass;
        let open: extern "C-unwind" fn(&AnyObject, Sel, &AnyObject, &NSArray<NSURL>) = open_urls;
        let quit: extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> usize = should_terminate;
        ffi::class_addMethod(cls, sel!(application:openURLs:), std::mem::transmute::<_, Imp>(open), c"v@:@@".as_ptr());
        ffi::class_addMethod(cls, sel!(applicationShouldTerminate:), std::mem::transmute::<_, Imp>(quit), c"Q@:@".as_ptr());
        // Al volver a ponerlo, AppKit mira otra vez que metodos tiene.
        let _: () = msg_send![&app, setDelegate: &*d];
    });
    unsafe {
        let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
        let name = NSString::from_str("NSApplicationWillFinishLaunchingNotification");
        let none: Option<&AnyObject> = None;
        let _: Retained<AnyObject> = msg_send![&center, addObserverForName: &*name, object: none, queue: none, usingBlock: &*add];
    }
}
