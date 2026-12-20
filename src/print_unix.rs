//! Impresion en Linux y macOS: se entrega un PDF al dialogo del sistema.
pub struct Job { pub annots: bool, name: String }

/// El dialogo sale despues, en `run`, cuando el PDF esta preparado.
pub fn dialog(_owner: isize, _pages: usize, _current: usize, annots: bool, name: String) -> Option<Job> { Some(Job { annots, name }) }

/// Portal de impresion del escritorio (GNOME, KDE...). Bloquea: llamar desde un hilo aparte.
#[cfg(target_os = "linux")]
pub fn run(pdf: Vec<u8>, job: Job) -> Result<(), String> {
    use ashpd::desktop::{print::PrintProxy, ResponseError};
    use std::io::{Seek, Write};
    use std::os::unix::fs::OpenOptionsExt;
    let path = std::env::temp_dir().join(format!("visorpdf-{}-{:x}.pdf", std::process::id(), std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_nanos())));
    let file = (|| {
        let mut f = std::fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&path)?;
        // Queda abierto, pero sin nombre: no deja rastro en el disco.
        std::fs::remove_file(&path)?;
        f.write_all(&pdf)?;
        f.rewind()?;
        Ok(f)
    })().map_err(|e: std::io::Error| e.to_string())?;
    let r = pollster::block_on(async {
        let p = PrintProxy::new().await?;
        let t = p.prepare_print(None, &job.name, Default::default(), Default::default(), None, true).await?.response()?;
        p.print(None, &job.name, &file, Some(t.token), true).await?.response()
    });
    match r {
        Ok(()) | Err(ashpd::Error::Response(ResponseError::Cancelled)) => Ok(()),
        Err(e) => Err(format!("the desktop print dialog is not available ({e})")),
    }
}

/// Dialogo de macOS, a traves de PDFKit. Solo se puede usar desde el hilo principal.
#[cfg(target_os = "macos")]
pub fn run(pdf: Vec<u8>, job: Job) -> Result<(), String> {
    use objc2::{class, msg_send, rc::{Allocated, Retained}, runtime::AnyObject};
    use objc2_foundation::{NSData, NSString};
    #[link(name = "PDFKit", kind = "framework")]
    extern "C" {}
    let (tx, rx) = std::sync::mpsc::channel();
    dispatch2::DispatchQueue::main().exec_async(move || {
        let op = unsafe {
            let new: Allocated<AnyObject> = msg_send![class!(PDFDocument), alloc];
            let doc: Option<Retained<AnyObject>> = msg_send![new, initWithData: &*NSData::with_bytes(&pdf)];
            let info: Retained<AnyObject> = msg_send![class!(NSPrintInfo), sharedPrintInfo];
            // 2: reducir solo si la pagina no cabe en el papel.
            doc.and_then(|d| -> Option<Retained<AnyObject>> { msg_send![&d, printOperationForPrintInfo: &*info, scalingMode: 2isize, autoRotate: true] })
        };
        let _ = tx.send(op.is_some());
        if let Some(op) = op {
            unsafe {
                let _: () = msg_send![&op, setJobTitle: &*NSString::from_str(&job.name)];
                let _: bool = msg_send![&op, runOperation];
            }
        }
    });
    if rx.recv() == Ok(true) { Ok(()) } else { Err("macOS could not prepare the document".into()) }
}
