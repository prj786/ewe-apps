//! PDF pages through poppler-glib, drawn by cairo into RGBA on one worker thread
//! (`ewe-files-pdf`). Quick look asks for a document's size ([`open`]) and then
//! for pages as they come near ([`render`]); the preview pane asks for the first
//! page ([`first_page`]). Nothing here runs on the UI thread.
//!
//! **No link-time dependency.** `libpoppler-glib.so.8` and `libcairo.so.2` are
//! opened with `dlopen` the first time a PDF is looked at: the app builds and
//! starts without them (start-up loads neither), and a PDF without poppler says
//! "This file cannot be shown here." like any file that cannot be shown. The
//! package depends on `poppler-glib`.
//!
//! poppler documents are not thread-safe, so one thread owns them all; it keeps
//! the last [`OPEN_DOCS`] documents open (a quick look steps between pages of
//! one), reopened when the file's size or time changes — and lets them go
//! ([`release`]) when the look closes, its window closes or a device is about
//! to be unmounted: an open document is an open file, and a file open on a
//! drive is what makes its eject fail with "busy". The preview pane's first
//! page keeps nothing open.

use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::mpsc;

use ewe::iced::Task;
use ewe::widget::Handle;

/// Documents kept open on the worker.
const OPEN_DOCS: usize = 3;
/// A page is never drawn wider or taller than this (device pixels): a poster PDF
/// at its own size would be hundreds of megabytes.
pub const MAX_SIDE: u32 = 4096;

/// What [`open`] answers: the page count and the first page's size in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PdfInfo {
    pub pages: usize,
    pub width: f64,
    pub height: f64,
}

impl PdfInfo {
    /// height ÷ width of the first page: the room a page takes before it is drawn.
    pub fn ratio(&self) -> f32 {
        if self.width > 0.0 {
            (self.height / self.width) as f32
        } else {
            1.414
        }
    }
}

/// A drawn page.
#[derive(Debug, Clone)]
pub struct Page {
    pub index: usize,
    pub handle: Handle,
    pub width: u32,
    pub height: u32,
}

// ---------------------------------------------------------------------------
// The libraries
// ---------------------------------------------------------------------------

#[repr(C)]
struct GError {
    domain: u32,
    code: c_int,
    message: *const c_char,
}

type DocNew = unsafe extern "C" fn(*const c_char, *const c_char, *mut *mut GError) -> *mut c_void;
type DocPages = unsafe extern "C" fn(*mut c_void) -> c_int;
type DocPage = unsafe extern "C" fn(*mut c_void, c_int) -> *mut c_void;
type PageSize = unsafe extern "C" fn(*mut c_void, *mut c_double, *mut c_double);
type PageRender = unsafe extern "C" fn(*mut c_void, *mut c_void);
type Unref = unsafe extern "C" fn(*mut c_void);
type ErrorFree = unsafe extern "C" fn(*mut GError);
type SurfaceCreate = unsafe extern "C" fn(c_int, c_int, c_int) -> *mut c_void;
type CairoCreate = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type SetRgb = unsafe extern "C" fn(*mut c_void, c_double, c_double, c_double);
type Scale = unsafe extern "C" fn(*mut c_void, c_double, c_double);
type CairoVoid = unsafe extern "C" fn(*mut c_void);
type SurfaceData = unsafe extern "C" fn(*mut c_void) -> *mut u8;
type SurfaceInt = unsafe extern "C" fn(*mut c_void) -> c_int;

/// The functions this module calls, resolved once.
struct Lib {
    _poppler: libloading::Library,
    _cairo: libloading::Library,
    _gobject: libloading::Library,
    _glib: libloading::Library,
    doc_new: DocNew,
    doc_pages: DocPages,
    doc_page: DocPage,
    page_size: PageSize,
    page_render: PageRender,
    unref: Unref,
    error_free: ErrorFree,
    surface_create: SurfaceCreate,
    cairo_create: CairoCreate,
    set_rgb: SetRgb,
    paint: CairoVoid,
    scale: Scale,
    cairo_destroy: CairoVoid,
    surface_flush: CairoVoid,
    surface_data: SurfaceData,
    surface_stride: SurfaceInt,
    surface_status: SurfaceInt,
    surface_destroy: CairoVoid,
}

// SAFETY: the function pointers and library handles are plain data; they are
// only ever called from the worker thread.
unsafe impl Send for Lib {}
unsafe impl Sync for Lib {}

fn load() -> Result<Lib, String> {
    // SAFETY: loading well-known system libraries whose initialisers are safe to
    // run; every symbol is resolved with the C signature its header declares.
    unsafe {
        let open = |names: &[&str]| -> Result<libloading::Library, String> {
            let mut last = String::new();
            for n in names {
                match libloading::Library::new(n) {
                    Ok(l) => return Ok(l),
                    Err(e) => last = e.to_string(),
                }
            }
            Err(last)
        };
        let poppler = open(&["libpoppler-glib.so.8", "libpoppler-glib.so"])?;
        let cairo = open(&["libcairo.so.2", "libcairo.so"])?;
        let gobject = open(&["libgobject-2.0.so.0"])?;
        let glib = open(&["libglib-2.0.so.0"])?;
        macro_rules! sym {
            ($lib:expr, $name:literal) => {
                *$lib
                    .get(concat!($name, "\0").as_bytes())
                    .map_err(|e| e.to_string())?
            };
        }
        Ok(Lib {
            doc_new: sym!(poppler, "poppler_document_new_from_file"),
            doc_pages: sym!(poppler, "poppler_document_get_n_pages"),
            doc_page: sym!(poppler, "poppler_document_get_page"),
            page_size: sym!(poppler, "poppler_page_get_size"),
            page_render: sym!(poppler, "poppler_page_render"),
            unref: sym!(gobject, "g_object_unref"),
            error_free: sym!(glib, "g_error_free"),
            surface_create: sym!(cairo, "cairo_image_surface_create"),
            cairo_create: sym!(cairo, "cairo_create"),
            set_rgb: sym!(cairo, "cairo_set_source_rgb"),
            paint: sym!(cairo, "cairo_paint"),
            scale: sym!(cairo, "cairo_scale"),
            cairo_destroy: sym!(cairo, "cairo_destroy"),
            surface_flush: sym!(cairo, "cairo_surface_flush"),
            surface_data: sym!(cairo, "cairo_image_surface_get_data"),
            surface_stride: sym!(cairo, "cairo_image_surface_get_stride"),
            surface_status: sym!(cairo, "cairo_surface_status"),
            surface_destroy: sym!(cairo, "cairo_surface_destroy"),
            _poppler: poppler,
            _cairo: cairo,
            _gobject: gobject,
            _glib: glib,
        })
    }
}

/// One open document (a `PopplerDocument*`), owned by the worker.
struct Doc {
    path: PathBuf,
    stamp: (u64, i64),
    ptr: *mut c_void,
    pages: usize,
}

fn stamp(path: &Path) -> Option<(u64, i64)> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(path).ok()?;
    m.is_file()
        .then(|| (m.len(), m.mtime_nsec() + m.mtime() * 1_000_000_000))
}

/// The worker's state: the library and the open documents.
struct Worker {
    lib: Result<Lib, String>,
    docs: VecDeque<Doc>,
}

impl Worker {
    fn lib(&self) -> Result<&Lib, String> {
        self.lib.as_ref().map_err(Clone::clone)
    }

    /// The document at `path`, opened now when it is not (or it changed).
    fn doc(&mut self, path: &Path) -> Result<&Doc, String> {
        let now = stamp(path).ok_or_else(|| "not a file".to_string())?;
        if let Some(i) = self.docs.iter().position(|d| d.path == path) {
            if self.docs[i].stamp == now {
                let d = self.docs.remove(i).expect("found");
                self.docs.push_front(d);
                return Ok(&self.docs[0]);
            }
            let d = self.docs.remove(i).expect("found");
            self.close(d);
        }
        let lib = self.lib()?;
        let uri = glib::filename_to_uri(path, None).map_err(|e| e.to_string())?;
        let uri = CString::new(uri.as_str()).map_err(|e| e.to_string())?;
        let mut err: *mut GError = std::ptr::null_mut();
        // SAFETY: a NUL-terminated URI, no password, an out-pointer for the error.
        let ptr = unsafe { (lib.doc_new)(uri.as_ptr(), std::ptr::null(), &mut err) };
        if ptr.is_null() {
            let message = if err.is_null() {
                "cannot open".to_string()
            } else {
                // SAFETY: poppler filled a GError; its message is a C string we free after.
                let m = unsafe {
                    CStr::from_ptr((*err).message)
                        .to_string_lossy()
                        .into_owned()
                };
                unsafe { (lib.error_free)(err) };
                m
            };
            return Err(message);
        }
        // SAFETY: `ptr` is a live PopplerDocument.
        let pages = unsafe { (lib.doc_pages)(ptr) }.max(0) as usize;
        let doc = Doc {
            path: path.to_path_buf(),
            stamp: now,
            ptr,
            pages,
        };
        self.docs.push_front(doc);
        while self.docs.len() > OPEN_DOCS {
            if let Some(d) = self.docs.pop_back() {
                self.close(d);
            }
        }
        Ok(&self.docs[0])
    }

    fn close(&self, d: Doc) {
        if let Ok(lib) = self.lib() {
            // SAFETY: the worker's own reference to the document.
            unsafe { (lib.unref)(d.ptr) };
        }
    }

    /// Close the documents under `root` (every one for `None`).
    fn release(&mut self, root: Option<&Path>) {
        let (gone, kept): (Vec<Doc>, Vec<Doc>) = self
            .docs
            .drain(..)
            .partition(|d| root.is_none_or(|r| d.path.starts_with(r)));
        self.docs = kept.into();
        for d in gone {
            self.close(d);
        }
    }

    /// A page's size in points.
    fn page_size(&mut self, path: &Path, index: usize) -> Result<(f64, f64), String> {
        let ptr = {
            let doc = self.doc(path)?;
            if index >= doc.pages {
                return Err("no such page".into());
            }
            doc.ptr
        };
        let lib = self.lib()?;
        // SAFETY: the document is live; get_page returns a new reference or NULL.
        let page = unsafe { (lib.doc_page)(ptr, index as c_int) };
        if page.is_null() {
            return Err("no such page".into());
        }
        let (mut w, mut h) = (0.0, 0.0);
        // SAFETY: a live page; out-pointers to two doubles.
        unsafe {
            (lib.page_size)(page, &mut w, &mut h);
            (lib.unref)(page);
        }
        Ok((w, h))
    }

    fn info(&mut self, path: &Path) -> Result<PdfInfo, String> {
        let pages = self.doc(path)?.pages;
        if pages == 0 {
            return Err("no pages".into());
        }
        let (width, height) = self.page_size(path, 0)?;
        Ok(PdfInfo {
            pages,
            width,
            height,
        })
    }

    /// Draw page `index` `width` device pixels wide (or fitting `long` on its long
    /// side when `width` is `None`), on white.
    fn render(
        &mut self,
        path: &Path,
        index: usize,
        width: Option<u32>,
        long: u32,
    ) -> Result<Page, String> {
        let (pw, ph) = self.page_size(path, index)?;
        if pw <= 0.0 || ph <= 0.0 {
            return Err("empty page".into());
        }
        let scale = match width {
            Some(w) => w as f64 / pw,
            None => long as f64 / pw.max(ph),
        };
        let scale = scale.min(MAX_SIDE as f64 / pw.max(ph));
        let (w, h) = (
            (pw * scale).round().max(1.0) as u32,
            (ph * scale).round().max(1.0) as u32,
        );
        let ptr = self.doc(path)?.ptr;
        let lib = self.lib()?;
        // SAFETY: every pointer below is checked or freshly created by cairo /
        // poppler and released before returning; the surface's bytes are read
        // after a flush, within its `stride × height`.
        unsafe {
            let page = (lib.doc_page)(ptr, index as c_int);
            if page.is_null() {
                return Err("no such page".into());
            }
            // CAIRO_FORMAT_ARGB32 = 0
            let surface = (lib.surface_create)(0, w as c_int, h as c_int);
            if (lib.surface_status)(surface) != 0 {
                (lib.surface_destroy)(surface);
                (lib.unref)(page);
                return Err("out of memory".into());
            }
            let cr = (lib.cairo_create)(surface);
            (lib.set_rgb)(cr, 1.0, 1.0, 1.0);
            (lib.paint)(cr);
            (lib.scale)(cr, scale, scale);
            (lib.page_render)(page, cr);
            (lib.cairo_destroy)(cr);
            (lib.surface_flush)(surface);
            let data = (lib.surface_data)(surface);
            let stride = (lib.surface_stride)(surface) as usize;
            let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
            for y in 0..h as usize {
                let line = std::slice::from_raw_parts(data.add(y * stride), w as usize * 4);
                // ARGB32 in native (little) endian is B, G, R, A; the page is opaque
                for px in line.as_chunks::<4>().0 {
                    rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
                }
            }
            (lib.surface_destroy)(surface);
            (lib.unref)(page);
            Ok(Page {
                index,
                handle: Handle::from_rgba(w, h, rgba),
                width: w,
                height: h,
            })
        }
    }
}

type Job = Box<dyn FnOnce(&mut Worker) + Send>;

fn worker() -> &'static mpsc::Sender<Job> {
    static TX: OnceLock<mpsc::Sender<Job>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("ewe-files-pdf".into())
            .spawn(move || {
                let mut w = Worker {
                    lib: load(),
                    docs: VecDeque::new(),
                };
                while let Ok(job) = rx.recv() {
                    job(&mut w);
                }
            })
            .expect("the PDF thread");
        tx
    })
}

/// Run `f` on the PDF thread; the task resolves with its answer.
fn call<T, F>(f: F) -> Task<Result<T, String>>
where
    T: Send + 'static,
    F: FnOnce(&mut Worker) -> Result<T, String> + Send + 'static,
{
    let (tx, rx) = tokio::sync::oneshot::channel();
    let job: Job = Box::new(move |w| {
        let _ = tx.send(f(w));
    });
    let _ = worker().send(job);
    Task::future(async move {
        rx.await
            .unwrap_or_else(|_| Err("the PDF thread is gone".to_string()))
    })
}

/// The page count and the first page's size.
pub fn open(path: PathBuf) -> Task<Result<PdfInfo, String>> {
    call(move |w| w.info(&path))
}

/// Page `index`, `width` device pixels wide.
pub fn render(path: PathBuf, index: usize, width: u32) -> Task<Result<Page, String>> {
    call(move |w| w.render(&path, index, Some(width), 0))
}

/// The first page, `long` device pixels on its long side (the preview pane).
/// The document is closed again right after: the pane shows one page of it.
pub fn first_page(path: PathBuf, long: u32) -> Task<Result<Page, String>> {
    call(move |w| {
        let page = w.render(&path, 0, None, long);
        w.release(Some(&path));
        page
    })
}

/// Close every open document under `root` (`None`: all of them) — when a quick
/// look closes, a window closes, or before a device is unmounted or ejected.
/// Pages asked for later open their document again.
pub fn release(root: Option<PathBuf>) {
    let job: Job = Box::new(move |w| w.release(root.as_deref()));
    let _ = worker().send(job);
}

/// How many documents the worker holds open (tests, the shot log).
pub fn open_count() -> usize {
    let (tx, rx) = mpsc::channel();
    let job: Job = Box::new(move |w| {
        let _ = tx.send(w.docs.len());
    });
    if worker().send(job).is_err() {
        return 0;
    }
    rx.recv().unwrap_or(0)
}

/// The same, answered on this thread (tests).
pub fn first_page_now(path: &Path, long: u32) -> Result<Page, String> {
    let (tx, rx) = mpsc::channel();
    let path = path.to_path_buf();
    let job: Job = Box::new(move |w| {
        let page = w.render(&path, 0, None, long);
        w.release(Some(&path));
        let _ = tx.send(page);
    });
    worker().send(job).map_err(|e| e.to_string())?;
    rx.recv().map_err(|e| e.to_string())?
}

/// Whether poppler-glib could be loaded (tests skip without it).
pub fn available() -> bool {
    let (tx, rx) = mpsc::channel();
    let job: Job = Box::new(move |w| {
        let _ = tx.send(w.lib.is_ok());
    });
    worker().send(job).is_ok() && rx.recv().unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_real_pdf_draws_its_first_page() {
        // needs poppler-glib (LD_LIBRARY_PATH to an unpacked package works)
        let pdf = Path::new("/usr/share/doc/speex/manual.pdf");
        if !available() || !pdf.is_file() {
            eprintln!("skipped: no poppler-glib or no sample PDF");
            return;
        }
        let page = first_page_now(pdf, 256).expect("drawn");
        assert_eq!(page.width.max(page.height), 256);
        assert!(page.height > page.width, "a portrait page");
    }

    /// A document stays open between pages — and goes when it is released
    /// (an eject finds no open file), while the preview pane's page keeps none.
    #[test]
    fn documents_are_released_and_the_first_page_keeps_none_open() {
        let pdf = Path::new("/usr/share/doc/speex/manual.pdf");
        if !available() || !pdf.is_file() {
            eprintln!("skipped: no poppler-glib or no sample PDF");
            return;
        }
        // one look: open + a page keeps the document
        let (tx, rx) = mpsc::channel();
        let p = pdf.to_path_buf();
        let job: Job = Box::new(move |w| {
            let _ = tx.send(w.info(&p).and_then(|_| w.render(&p, 0, Some(64), 0)));
        });
        worker().send(job).unwrap();
        rx.recv().unwrap().expect("drawn");
        assert_eq!(open_count(), 1);
        release(Some(PathBuf::from("/elsewhere")));
        assert_eq!(open_count(), 1, "another root: untouched");
        release(Some(PathBuf::from("/usr/share/doc")));
        assert_eq!(open_count(), 0, "released under its root");
        // the preview pane: nothing stays open
        first_page_now(pdf, 64).expect("drawn");
        assert_eq!(open_count(), 0);
        // and release(None) empties the worker
        let (tx, rx) = mpsc::channel();
        let p = pdf.to_path_buf();
        let job: Job = Box::new(move |w| {
            let _ = tx.send(w.info(&p));
        });
        worker().send(job).unwrap();
        rx.recv().unwrap().expect("opened");
        release(None);
        assert_eq!(open_count(), 0);
    }

    #[test]
    fn a_missing_file_is_an_error_not_a_crash() {
        let (tx, rx) = mpsc::channel();
        let job: Job = Box::new(move |w| {
            let _ = tx.send(w.info(Path::new("/nonexistent/x.pdf")));
        });
        worker().send(job).unwrap();
        assert!(rx.recv().unwrap().is_err());
    }
}
