//! PDF pages through poppler-glib, drawn by cairo into RGBA on one worker thread
//! (`ewe-files-pdf`). Quick look asks for a document's size ([`open`]) and then
//! for pages as they come near ([`render`]); the preview pane asks for the first
//! page ([`first_page`]); the grid's tiles ask for the first page as a thumbnail
//! ([`thumbnail`]). Nothing here runs on the UI thread.
//!
//! **No link-time dependency.** `libpoppler-glib.so.8` and `libcairo.so.2` are
//! opened with `dlopen` the first time a PDF is drawn: the app builds and
//! starts without them (start-up loads neither), and a PDF without poppler says
//! "This file cannot be shown here." like any file that cannot be shown (its
//! tile keeps the kind's glyph). The package depends on `poppler-glib`.
//!
//! poppler documents are not thread-safe, so one thread owns them all; it keeps
//! the last [`OPEN_DOCS`] documents open (a quick look steps between pages of
//! one), reopened when the file's size or time changes — and lets them go
//! ([`release`]) when the look closes, its window closes or a device is about
//! to be unmounted: an open document is an open file, and a file open on a
//! drive is what makes its eject fail with "busy". The preview pane's first
//! page and the thumbnails keep nothing open: they draw from a document the
//! look has open, or open one for that page and close it right after.
//!
//! **Two queues.** The look's and the preview's work goes first, in order; a
//! thumbnail is drawn only when none of that waits, the newest asked first (the
//! tiles in view now), so a quick look waits for one thumbnail at most, never for
//! a folder of them. Past [`THUMBS_WAITING`] the oldest is let go
//! ([`Thumb::Skipped`]: its tile asks again if it is still in view). While a
//! device is leaving ([`release`] with its root until [`unhold`]), thumbnails of
//! its files wait unanswered: nothing on it is opened during the unmount.

use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::sync::{Condvar, Mutex, MutexGuard, Once, OnceLock};

use ewe::iced::Task;
use ewe::widget::Handle;

/// Documents kept open on the worker.
const OPEN_DOCS: usize = 3;
/// A page is never drawn wider or taller than this (device pixels): a poster PDF
/// at its own size would be hundreds of megabytes.
pub const MAX_SIDE: u32 = 4096;
/// Thumbnails waiting to be drawn; past it the oldest asked is let go.
pub const THUMBS_WAITING: usize = 512;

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

/// A page's pixels: RGBA, opaque, `width × height × 4` bytes.
#[derive(Debug, Clone)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Page {
    fn of(index: usize, px: Pixels) -> Page {
        Page {
            index,
            width: px.width,
            height: px.height,
            handle: Handle::from_rgba(px.width, px.height, px.rgba),
        }
    }
}

/// What [`thumbnail`] answers.
#[derive(Debug)]
pub enum Thumb {
    /// The first page, its long side the size asked for.
    Drawn(Pixels),
    /// No poppler-glib, or nothing poppler can draw: the tile keeps its glyph.
    Failed,
    /// Not drawn: let go from the queue (it grew past [`THUMBS_WAITING`], or
    /// the file's device went away meanwhile). Ask again when it is wanted.
    Skipped,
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

/// An open document: its `PopplerDocument*` and page count.
#[derive(Clone, Copy)]
struct DocRef {
    ptr: *mut c_void,
    pages: usize,
}

impl Lib {
    /// Open the document at `path`; the caller closes it ([`Lib::close`]).
    fn open(&self, path: &Path) -> Result<DocRef, String> {
        let uri = glib::filename_to_uri(path, None).map_err(|e| e.to_string())?;
        let uri = CString::new(uri.as_str()).map_err(|e| e.to_string())?;
        let mut err: *mut GError = std::ptr::null_mut();
        // SAFETY: a NUL-terminated URI, no password, an out-pointer for the error.
        let ptr = unsafe { (self.doc_new)(uri.as_ptr(), std::ptr::null(), &mut err) };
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
                unsafe { (self.error_free)(err) };
                m
            };
            return Err(message);
        }
        // SAFETY: `ptr` is a live PopplerDocument.
        let pages = unsafe { (self.doc_pages)(ptr) }.max(0) as usize;
        Ok(DocRef { ptr, pages })
    }

    fn close(&self, d: DocRef) {
        // SAFETY: the worker's own reference to the document.
        unsafe { (self.unref)(d.ptr) };
    }

    /// Page `index`'s size in points.
    fn size(&self, d: DocRef, index: usize) -> Result<(f64, f64), String> {
        if index >= d.pages {
            return Err("no such page".into());
        }
        // SAFETY: the document is live; get_page returns a new reference or NULL.
        let page = unsafe { (self.doc_page)(d.ptr, index as c_int) };
        if page.is_null() {
            return Err("no such page".into());
        }
        let (mut w, mut h) = (0.0, 0.0);
        // SAFETY: a live page; out-pointers to two doubles.
        unsafe {
            (self.page_size)(page, &mut w, &mut h);
            (self.unref)(page);
        }
        Ok((w, h))
    }

    /// Draw page `index` `width` device pixels wide (or fitting `long` on its
    /// long side when `width` is `None`), on white.
    fn draw(
        &self,
        d: DocRef,
        index: usize,
        width: Option<u32>,
        long: u32,
    ) -> Result<Pixels, String> {
        let (pw, ph) = self.size(d, index)?;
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
        // SAFETY: every pointer below is checked or freshly created by cairo /
        // poppler and released before returning; the surface's bytes are read
        // after a flush, within its `stride × height`.
        unsafe {
            let page = (self.doc_page)(d.ptr, index as c_int);
            if page.is_null() {
                return Err("no such page".into());
            }
            // CAIRO_FORMAT_ARGB32 = 0
            let surface = (self.surface_create)(0, w as c_int, h as c_int);
            if (self.surface_status)(surface) != 0 {
                (self.surface_destroy)(surface);
                (self.unref)(page);
                return Err("out of memory".into());
            }
            let cr = (self.cairo_create)(surface);
            (self.set_rgb)(cr, 1.0, 1.0, 1.0);
            (self.paint)(cr);
            (self.scale)(cr, scale, scale);
            (self.page_render)(page, cr);
            (self.cairo_destroy)(cr);
            (self.surface_flush)(surface);
            let data = (self.surface_data)(surface);
            let stride = (self.surface_stride)(surface) as usize;
            let mut rgba = Vec::with_capacity(w as usize * h as usize * 4);
            for y in 0..h as usize {
                let line = std::slice::from_raw_parts(data.add(y * stride), w as usize * 4);
                // ARGB32 in native (little) endian is B, G, R, A; the page is opaque
                for px in line.as_chunks::<4>().0 {
                    rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
                }
            }
            (self.surface_destroy)(surface);
            (self.unref)(page);
            Ok(Pixels {
                width: w,
                height: h,
                rgba,
            })
        }
    }
}

/// One document the worker keeps open.
struct Doc {
    path: PathBuf,
    stamp: (u64, i64),
    doc: DocRef,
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

    /// The document at `path`, opened now when it is not (or it changed), and
    /// kept.
    fn doc(&mut self, path: &Path) -> Result<DocRef, String> {
        let now = stamp(path).ok_or_else(|| "not a file".to_string())?;
        if let Some(i) = self.docs.iter().position(|d| d.path == path) {
            let d = self.docs.remove(i).expect("found");
            if d.stamp == now {
                let doc = d.doc;
                self.docs.push_front(d);
                return Ok(doc);
            }
            self.close(d);
        }
        let doc = self.lib()?.open(path)?;
        self.docs.push_front(Doc {
            path: path.to_path_buf(),
            stamp: now,
            doc,
        });
        while self.docs.len() > OPEN_DOCS {
            if let Some(d) = self.docs.pop_back() {
                self.close(d);
            }
        }
        Ok(doc)
    }

    fn close(&self, d: Doc) {
        if let Ok(lib) = self.lib() {
            lib.close(d.doc);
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

    fn info(&mut self, path: &Path) -> Result<PdfInfo, String> {
        let doc = self.doc(path)?;
        if doc.pages == 0 {
            return Err("no pages".into());
        }
        let (width, height) = self.lib()?.size(doc, 0)?;
        Ok(PdfInfo {
            pages: doc.pages,
            width,
            height,
        })
    }

    /// Draw page `index` of a document kept open (the look's pages).
    fn render(
        &mut self,
        path: &Path,
        index: usize,
        width: Option<u32>,
        long: u32,
    ) -> Result<Page, String> {
        let doc = self.doc(path)?;
        let px = self.lib()?.draw(doc, index, width, long)?;
        Ok(Page::of(index, px))
    }

    /// The first page, `long` device pixels on its long side, keeping nothing
    /// open: from the document the look has open (unchanged), else from one
    /// opened for it and closed right after.
    fn first(&self, path: &Path, long: u32) -> Result<Pixels, String> {
        let lib = self.lib()?;
        let now = stamp(path).ok_or_else(|| "not a file".to_string())?;
        if let Some(d) = self.docs.iter().find(|d| d.path == path && d.stamp == now) {
            return lib.draw(d.doc, 0, None, long);
        }
        let doc = lib.open(path)?;
        let px = lib.draw(doc, 0, None, long);
        lib.close(doc);
        px
    }
}

// ---------------------------------------------------------------------------
// The queues
// ---------------------------------------------------------------------------

type Job = Box<dyn FnOnce(&mut Worker) + Send>;

/// A thumbnail asked for, and where its answer goes.
struct ThumbJob {
    path: PathBuf,
    long: u32,
    tx: tokio::sync::oneshot::Sender<Thumb>,
}

#[derive(Default)]
struct Queues {
    /// The look's and the preview's work, first come first served.
    now: VecDeque<Job>,
    /// Thumbnails, the newest last (drawn first).
    thumbs: VecDeque<ThumbJob>,
    /// Devices being unmounted: thumbnails of their files wait in `parked`.
    held: Vec<PathBuf>,
    parked: Vec<ThumbJob>,
    /// The worker died (a panic in a test): every job is answered at once.
    gone: bool,
}

impl Queues {
    /// Queue a thumbnail — parked while its device is leaving; past
    /// [`THUMBS_WAITING`] the oldest asked is let go. Whether the worker has
    /// something new to do.
    fn push_thumb(&mut self, job: ThumbJob) -> bool {
        if self.held.iter().any(|r| job.path.starts_with(r)) {
            self.parked.push(job);
            return false;
        }
        self.thumbs.push_back(job);
        while self.thumbs.len() > THUMBS_WAITING {
            if let Some(old) = self.thumbs.pop_front() {
                let _ = old.tx.send(Thumb::Skipped);
            }
        }
        true
    }

    /// What the worker does next: the look's work first, in order, then the
    /// newest thumbnail.
    fn next(&mut self) -> Option<Next> {
        if let Some(job) = self.now.pop_front() {
            return Some(Next::Now(job));
        }
        self.thumbs.pop_back().map(Next::Thumb)
    }
}

struct Shared {
    queues: Mutex<Queues>,
    ready: Condvar,
}

fn shared() -> &'static Shared {
    static SHARED: OnceLock<Shared> = OnceLock::new();
    static STARTED: Once = Once::new();
    let s = SHARED.get_or_init(|| Shared {
        queues: Mutex::new(Queues::default()),
        ready: Condvar::new(),
    });
    STARTED.call_once(|| {
        std::thread::Builder::new()
            .name("ewe-files-pdf".into())
            .spawn(move || work(s))
            .expect("the PDF thread");
    });
    s
}

fn lock(s: &Shared) -> MutexGuard<'_, Queues> {
    s.queues.lock().unwrap_or_else(|e| e.into_inner())
}

/// The worker died: what waits is dropped (its answers say so), and so is
/// whatever comes later.
struct Gone(&'static Shared);

impl Drop for Gone {
    fn drop(&mut self) {
        let mut q = lock(self.0);
        q.gone = true;
        q.now.clear();
        q.thumbs.clear();
        q.parked.clear();
    }
}

enum Next {
    Now(Job),
    Thumb(ThumbJob),
}

fn work(s: &'static Shared) {
    let _gone = Gone(s);
    let mut w = Worker {
        lib: load(),
        docs: VecDeque::new(),
    };
    loop {
        let next = {
            let mut q = lock(s);
            loop {
                if let Some(next) = q.next() {
                    break next;
                }
                q = s.ready.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        match next {
            Next::Now(job) => job(&mut w),
            Next::Thumb(t) => {
                if t.tx.is_closed() {
                    continue; // nobody waits for it any more
                }
                let answer = match w.first(&t.path, t.long) {
                    Ok(px) => Thumb::Drawn(px),
                    Err(_) => Thumb::Failed,
                };
                let _ = t.tx.send(answer);
            }
        }
    }
}

/// Queue a job of the look's; false when the worker is gone.
fn push(job: Job) -> bool {
    let s = shared();
    let mut q = lock(s);
    if q.gone {
        return false;
    }
    q.now.push_back(job);
    s.ready.notify_one();
    true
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
    push(job);
    Task::future(async move {
        rx.await
            .unwrap_or_else(|_| Err("the PDF thread is gone".to_string()))
    })
}

/// Run `f` on the PDF thread and wait for it here (tests, the shot log).
fn on_worker<T: Send + 'static>(f: impl FnOnce(&mut Worker) -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    let job: Job = Box::new(move |w| {
        let _ = tx.send(f(w));
    });
    if !push(job) {
        return None;
    }
    rx.recv().ok()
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
/// It keeps nothing open: the pane shows one page of it.
pub fn first_page(path: PathBuf, long: u32) -> Task<Result<Page, String>> {
    call(move |w| w.first(&path, long).map(|px| Page::of(0, px)))
}

/// The first page as a thumbnail, `long` device pixels on its long side: drawn
/// when the look has nothing waiting, the newest asked first; the file is not
/// kept open.
pub async fn thumbnail(path: PathBuf, long: u32) -> Thumb {
    let (tx, rx) = tokio::sync::oneshot::channel();
    let job = ThumbJob { path, long, tx };
    {
        let s = shared();
        let mut q = lock(s);
        if q.gone {
            return Thumb::Failed;
        }
        if q.push_thumb(job) {
            s.ready.notify_one();
        }
    }
    rx.await.unwrap_or(Thumb::Failed)
}

/// Close every open document under `root` (`None`: all of them) — when a quick
/// look closes, a window closes, or before a device is unmounted or ejected.
/// Pages asked for later open their document again. A `root` is also held:
/// thumbnails of its files wait, unopened, until [`unhold`].
pub fn release(root: Option<PathBuf>) {
    if let Some(r) = &root {
        let s = shared();
        let mut q = lock(s);
        q.held.push(r.clone());
        let (under, rest): (VecDeque<ThumbJob>, VecDeque<ThumbJob>) =
            q.thumbs.drain(..).partition(|t| t.path.starts_with(r));
        q.thumbs = rest;
        q.parked.extend(under);
    }
    push(Box::new(move |w| w.release(root.as_deref())));
}

/// The unmount of `root` is over: `gone` — its thumbnails are let go (asked
/// again if the device comes back); else they are drawn after all.
pub fn unhold(root: &Path, gone: bool) {
    let s = shared();
    let mut q = lock(s);
    if let Some(i) = q.held.iter().position(|r| r == root) {
        q.held.remove(i);
    }
    let held = std::mem::take(&mut q.held);
    let (free, still): (Vec<ThumbJob>, Vec<ThumbJob>) = q
        .parked
        .drain(..)
        .partition(|t| !held.iter().any(|r| t.path.starts_with(r)));
    q.parked = still;
    q.held = held;
    for t in free {
        if gone {
            let _ = t.tx.send(Thumb::Skipped);
        } else {
            q.push_thumb(t);
        }
    }
    s.ready.notify_one();
}

/// How many documents the worker holds open (tests, the shot log).
pub fn open_count() -> usize {
    on_worker(|w| w.docs.len()).unwrap_or(0)
}

/// The same, answered on this thread (tests).
pub fn first_page_now(path: &Path, long: u32) -> Result<Page, String> {
    let path = path.to_path_buf();
    on_worker(move |w| w.first(&path, long).map(|px| Page::of(0, px)))
        .unwrap_or_else(|| Err("the PDF thread is gone".to_string()))
}

/// Whether poppler-glib could be loaded (tests skip without it).
pub fn available() -> bool {
    on_worker(|w| w.lib.is_ok()).unwrap_or(false)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A one-page PDF, 100 × 150 points: white with a blue box in its lower
    /// left (x 10–60, y 10–80 in PDF space, which counts from the bottom).
    pub(crate) fn tiny_pdf() -> Vec<u8> {
        let content = "0 0 1 rg 10 10 50 70 re f\n";
        let objects = [
            "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
            "<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_string(),
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 100 150] /Contents 4 0 R /Resources << >> >>"
                .to_string(),
            format!(
                "<< /Length {} >>\nstream\n{content}endstream",
                content.len()
            ),
        ];
        let mut out = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::new();
        for (i, o) in objects.iter().enumerate() {
            offsets.push(out.len());
            out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
        }
        let xref = out.len();
        out.extend_from_slice(format!("xref\n0 {}\n", objects.len() + 1).as_bytes());
        out.extend_from_slice(b"0000000000 65535 f \n");
        for o in offsets {
            out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
        }
        out.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        out
    }

    /// Wait for a future on this thread (the thumbnail's answer).
    pub(crate) fn block_on<F: std::future::Future>(f: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime")
            .block_on(f)
    }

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
        let p = pdf.to_path_buf();
        on_worker(move |w| w.info(&p).and_then(|_| w.render(&p, 0, Some(64), 0)))
            .unwrap()
            .expect("drawn");
        assert_eq!(open_count(), 1);
        release(Some(PathBuf::from("/elsewhere")));
        unhold(Path::new("/elsewhere"), false);
        assert_eq!(open_count(), 1, "another root: untouched");
        release(Some(PathBuf::from("/usr/share/doc")));
        unhold(Path::new("/usr/share/doc"), false);
        assert_eq!(open_count(), 0, "released under its root");
        // the preview pane: nothing stays open
        first_page_now(pdf, 64).expect("drawn");
        assert_eq!(open_count(), 0);
        // and release(None) empties the worker
        let p = pdf.to_path_buf();
        on_worker(move |w| w.info(&p)).unwrap().expect("opened");
        release(None);
        assert_eq!(open_count(), 0);
    }

    #[test]
    fn a_missing_file_is_an_error_not_a_crash() {
        assert!(
            on_worker(|w| w.info(Path::new("/nonexistent/x.pdf")))
                .unwrap()
                .is_err()
        );
        assert!(matches!(
            block_on(thumbnail(PathBuf::from("/nonexistent/x.pdf"), 128)),
            Thumb::Failed
        ));
    }

    /// A thumbnail is the first page at the size asked for, on white, and
    /// leaves no document open (an eject right after finds no open file) —
    /// without poppler-glib it fails, once, and opens nothing.
    #[test]
    fn a_thumbnail_is_the_first_page_and_keeps_nothing_open() {
        let dir = tempfile::tempdir().unwrap();
        let pdf = dir.path().join("tiny.pdf");
        std::fs::write(&pdf, tiny_pdf()).unwrap();
        match block_on(thumbnail(pdf.clone(), 128)) {
            Thumb::Drawn(px) => {
                assert!(available());
                assert_eq!((px.width, px.height), (85, 128));
                assert_eq!(px.rgba.len(), 85 * 128 * 4);
                let at = |x: u32, y: u32| {
                    let i = ((y * px.width + x) * 4) as usize;
                    [px.rgba[i], px.rgba[i + 1], px.rgba[i + 2], px.rgba[i + 3]]
                };
                assert_eq!(at(2, 2), [255, 255, 255, 255], "white paper");
                // the box: 10–60 × 10–80 points from the bottom, scale 128/150
                assert_eq!(at(25, 100), [0, 0, 255, 255], "the blue box");
            }
            Thumb::Failed => assert!(!available(), "poppler is there but it failed"),
            Thumb::Skipped => panic!("skipped with nothing else waiting"),
        }
        let docs_under_dir = {
            let d = dir.path().to_path_buf();
            on_worker(move |w| w.docs.iter().filter(|x| x.path.starts_with(&d)).count()).unwrap()
        };
        assert_eq!(docs_under_dir, 0, "a thumbnail kept its document open");
    }

    /// A device that is leaving: its thumbnails wait unopened, then are let go
    /// when it went (or drawn when it stayed); others are not held up.
    #[test]
    fn thumbnails_of_a_leaving_device_wait_for_it() {
        let root = PathBuf::from("/run/media/test-pdf-hold");
        release(Some(root.clone()));
        let (tx, rx) = mpsc::channel();
        let waiting = root.join("a.pdf");
        std::thread::spawn(move || {
            let _ = tx.send(block_on(thumbnail(waiting, 128)));
        });
        // elsewhere is answered meanwhile
        assert!(matches!(
            block_on(thumbnail(PathBuf::from("/nonexistent/b.pdf"), 128)),
            Thumb::Failed
        ));
        assert!(
            rx.recv_timeout(std::time::Duration::from_millis(200))
                .is_err(),
            "answered while its device was leaving"
        );
        unhold(&root, true);
        assert!(matches!(
            rx.recv_timeout(std::time::Duration::from_secs(5)),
            Ok(Thumb::Skipped)
        ));
    }

    /// The worker's order: a quick look's page never waits behind a folder of
    /// thumbnails (at most the one being drawn); thumbnails go newest first
    /// (the tiles in view now), and past the cap the oldest asked is let go —
    /// answered Skipped, not Failed, so its tile can ask again.
    #[test]
    fn the_look_goes_first_then_the_newest_thumbnail() {
        let mut q = Queues::default();
        let mut answers = Vec::new();
        for i in 0..THUMBS_WAITING + 2 {
            let (tx, rx) = tokio::sync::oneshot::channel();
            assert!(q.push_thumb(ThumbJob {
                path: PathBuf::from(format!("/t/{i}.pdf")),
                long: 128,
                tx,
            }));
            answers.push(rx);
        }
        assert_eq!(q.thumbs.len(), THUMBS_WAITING);
        assert!(matches!(answers[0].try_recv(), Ok(Thumb::Skipped)));
        assert!(matches!(answers[1].try_recv(), Ok(Thumb::Skipped)));
        assert!(answers[2].try_recv().is_err(), "still waiting");
        // a look's page asked after all of them comes first
        q.now.push_back(Box::new(|_| {}));
        assert!(matches!(q.next(), Some(Next::Now(_))));
        let newest = format!("/t/{}.pdf", THUMBS_WAITING + 1);
        assert!(matches!(q.next(), Some(Next::Thumb(t)) if t.path == Path::new(&newest)));
        // a leaving device's thumbnail is parked, not queued
        q.held.push(PathBuf::from("/media/stick"));
        let (tx, _rx) = tokio::sync::oneshot::channel();
        assert!(!q.push_thumb(ThumbJob {
            path: PathBuf::from("/media/stick/a.pdf"),
            long: 128,
            tx,
        }));
        assert_eq!(q.parked.len(), 1);
    }
}
