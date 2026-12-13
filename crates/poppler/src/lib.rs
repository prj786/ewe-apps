//! PDF documents through poppler-glib, drawn by cairo — the one PDF engine of
//! ewe's apps (ewe Viewer's pages, ewe Files' quick look and thumbnails).
//!
//! **No link-time dependency.** `libpoppler-glib.so.8`, `libcairo.so.2`,
//! `libgobject-2.0` and `libglib-2.0` are opened with `dlopen` the first time a
//! document is opened ([`library`]): an app builds and starts without them and
//! says it cannot show PDFs when they are missing. The package depends on
//! `poppler-glib`.
//!
//! **One thread per [`Document`].** poppler documents are not thread-safe; a
//! `Document` holds a raw pointer and is neither `Send` nor `Sync`, so the
//! compiler keeps each one on the thread that opened it. A pool of workers opens
//! the same file once each (a 300-page text PDF opens in a few milliseconds).
//!
//! Coordinates are PDF points with the origin at the page's top left (poppler's
//! text layout; link areas are flipped from PDF space here), page sizes are the
//! unrotated media box.

use std::ffi::{CStr, CString, c_char, c_double, c_int, c_uint, c_void};
use std::path::Path;
use std::ptr::NonNull;
use std::sync::OnceLock;

/// A page is never drawn wider or taller than this (device pixels): a poster
/// PDF at its own size would be hundreds of megabytes.
pub const MAX_SIDE: u32 = 8192;

// ---------------------------------------------------------------------------
// The C side
// ---------------------------------------------------------------------------

#[repr(C)]
struct GError {
    domain: u32,
    code: c_int,
    message: *const c_char,
}

#[repr(C)]
struct GList {
    data: *mut c_void,
    next: *mut GList,
    prev: *mut GList,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct CRect {
    x1: c_double,
    y1: c_double,
    x2: c_double,
    y2: c_double,
}

#[repr(C)]
struct LinkMapping {
    area: CRect,
    action: *mut c_void,
}

#[repr(C)]
struct ActionAny {
    kind: c_int,
    title: *mut c_char,
}

#[repr(C)]
struct ActionGoto {
    kind: c_int,
    title: *mut c_char,
    dest: *mut Dest,
}

#[repr(C)]
struct ActionUri {
    kind: c_int,
    title: *mut c_char,
    uri: *mut c_char,
}

#[repr(C)]
struct Dest {
    kind: c_int,
    page_num: c_int,
    left: c_double,
    bottom: c_double,
    right: c_double,
    top: c_double,
    zoom: c_double,
    named_dest: *mut c_char,
}

const ACTION_GOTO_DEST: c_int = 2;
const ACTION_URI: c_int = 5;
const DEST_NAMED: c_int = 9;
const ERROR_ENCRYPTED: c_int = 1;

type P = *mut c_void;

/// The functions this crate calls, resolved once.
pub struct Library {
    _libs: [libloading::Library; 4],
    doc_new: unsafe extern "C" fn(*const c_char, *const c_char, *mut *mut GError) -> P,
    doc_pages: unsafe extern "C" fn(P) -> c_int,
    doc_page: unsafe extern "C" fn(P, c_int) -> P,
    doc_find_dest: unsafe extern "C" fn(P, *const c_char) -> *mut Dest,
    doc_string: [unsafe extern "C" fn(P) -> *mut c_char; 7],
    doc_date: [unsafe extern "C" fn(P) -> i64; 2],
    doc_linearized: unsafe extern "C" fn(P) -> c_int,
    page_size: unsafe extern "C" fn(P, *mut c_double, *mut c_double),
    page_render: unsafe extern "C" fn(P, P),
    page_text: unsafe extern "C" fn(P) -> *mut c_char,
    page_layout: unsafe extern "C" fn(P, *mut *mut CRect, *mut c_uint) -> c_int,
    page_links: unsafe extern "C" fn(P) -> *mut GList,
    free_links: unsafe extern "C" fn(*mut GList),
    dest_free: unsafe extern "C" fn(*mut Dest),
    action_free: unsafe extern "C" fn(P),
    iter_new: unsafe extern "C" fn(P) -> P,
    iter_child: unsafe extern "C" fn(P) -> P,
    iter_action: unsafe extern "C" fn(P) -> P,
    iter_next: unsafe extern "C" fn(P) -> c_int,
    iter_open: unsafe extern "C" fn(P) -> c_int,
    iter_free: unsafe extern "C" fn(P),
    unref: unsafe extern "C" fn(P),
    g_free: unsafe extern "C" fn(P),
    error_free: unsafe extern "C" fn(*mut GError),
    surface_create: unsafe extern "C" fn(c_int, c_int, c_int) -> P,
    surface_status: unsafe extern "C" fn(P) -> c_int,
    surface_flush: unsafe extern "C" fn(P),
    surface_data: unsafe extern "C" fn(P) -> *mut u8,
    surface_stride: unsafe extern "C" fn(P) -> c_int,
    surface_destroy: unsafe extern "C" fn(P),
    cairo_create: unsafe extern "C" fn(P) -> P,
    cairo_destroy: unsafe extern "C" fn(P),
    set_rgb: unsafe extern "C" fn(P, c_double, c_double, c_double),
    paint: unsafe extern "C" fn(P),
    scale: unsafe extern "C" fn(P, c_double, c_double),
    translate: unsafe extern "C" fn(P, c_double, c_double),
    rotate: unsafe extern "C" fn(P, c_double),
}

// SAFETY: plain function pointers and library handles; the documents they act
// on are kept on one thread by `Document` not being Send.
unsafe impl Send for Library {}
unsafe impl Sync for Library {}

fn load() -> Result<Library, String> {
    // SAFETY: well-known system libraries whose initialisers are safe to run;
    // every symbol is resolved with the C signature its header declares.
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
        Ok(Library {
            doc_new: sym!(poppler, "poppler_document_new_from_file"),
            doc_pages: sym!(poppler, "poppler_document_get_n_pages"),
            doc_page: sym!(poppler, "poppler_document_get_page"),
            doc_find_dest: sym!(poppler, "poppler_document_find_dest"),
            doc_string: [
                sym!(poppler, "poppler_document_get_title"),
                sym!(poppler, "poppler_document_get_author"),
                sym!(poppler, "poppler_document_get_subject"),
                sym!(poppler, "poppler_document_get_keywords"),
                sym!(poppler, "poppler_document_get_creator"),
                sym!(poppler, "poppler_document_get_producer"),
                sym!(poppler, "poppler_document_get_pdf_version_string"),
            ],
            doc_date: [
                sym!(poppler, "poppler_document_get_creation_date"),
                sym!(poppler, "poppler_document_get_modification_date"),
            ],
            doc_linearized: sym!(poppler, "poppler_document_is_linearized"),
            page_size: sym!(poppler, "poppler_page_get_size"),
            page_render: sym!(poppler, "poppler_page_render"),
            page_text: sym!(poppler, "poppler_page_get_text"),
            page_layout: sym!(poppler, "poppler_page_get_text_layout"),
            page_links: sym!(poppler, "poppler_page_get_link_mapping"),
            free_links: sym!(poppler, "poppler_page_free_link_mapping"),
            dest_free: sym!(poppler, "poppler_dest_free"),
            action_free: sym!(poppler, "poppler_action_free"),
            iter_new: sym!(poppler, "poppler_index_iter_new"),
            iter_child: sym!(poppler, "poppler_index_iter_get_child"),
            iter_action: sym!(poppler, "poppler_index_iter_get_action"),
            iter_next: sym!(poppler, "poppler_index_iter_next"),
            iter_open: sym!(poppler, "poppler_index_iter_is_open"),
            iter_free: sym!(poppler, "poppler_index_iter_free"),
            unref: sym!(gobject, "g_object_unref"),
            g_free: sym!(glib, "g_free"),
            error_free: sym!(glib, "g_error_free"),
            surface_create: sym!(cairo, "cairo_image_surface_create"),
            surface_status: sym!(cairo, "cairo_surface_status"),
            surface_flush: sym!(cairo, "cairo_surface_flush"),
            surface_data: sym!(cairo, "cairo_image_surface_get_data"),
            surface_stride: sym!(cairo, "cairo_image_surface_get_stride"),
            surface_destroy: sym!(cairo, "cairo_surface_destroy"),
            cairo_create: sym!(cairo, "cairo_create"),
            cairo_destroy: sym!(cairo, "cairo_destroy"),
            set_rgb: sym!(cairo, "cairo_set_source_rgb"),
            paint: sym!(cairo, "cairo_paint"),
            scale: sym!(cairo, "cairo_scale"),
            translate: sym!(cairo, "cairo_translate"),
            rotate: sym!(cairo, "cairo_rotate"),
            _libs: [poppler, cairo, gobject, glib],
        })
    }
}

/// The libraries, loaded the first time they are asked for.
pub fn library() -> Result<&'static Library, String> {
    static LIB: OnceLock<Result<Library, String>> = OnceLock::new();
    LIB.get_or_init(load).as_ref().map_err(Clone::clone)
}

/// Whether poppler-glib and cairo could be loaded.
pub fn available() -> bool {
    library().is_ok()
}

impl Library {
    /// A C string poppler handed over (`g_free`d here).
    unsafe fn take(&self, s: *mut c_char) -> Option<String> {
        if s.is_null() {
            return None;
        }
        // SAFETY: a NUL-terminated string from poppler, freed once after copying.
        let out = unsafe { CStr::from_ptr(s) }.to_string_lossy().into_owned();
        unsafe { (self.g_free)(s.cast()) };
        Some(out)
    }
}

// ---------------------------------------------------------------------------
// Documents
// ---------------------------------------------------------------------------

/// Why a document did not open.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// poppler-glib or cairo is not installed.
    NoEngine(String),
    /// Encrypted, and no password was given.
    NeedsPassword,
    /// Encrypted, and the password given did not open it.
    WrongPassword,
    /// Anything else, in poppler's words.
    Failed(String),
}

impl std::fmt::Display for OpenError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpenError::NoEngine(e) => write!(f, "poppler-glib is not installed ({e})"),
            OpenError::NeedsPassword => write!(f, "This PDF needs a password."),
            OpenError::WrongPassword => write!(f, "That password did not open it."),
            OpenError::Failed(e) => write!(f, "{e}"),
        }
    }
}

/// A page's pixels: RGBA, opaque, `width × height × 4` bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A rectangle on a page, in points from its top left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x0 && x <= self.x1 && y >= self.y0 && y <= self.y1
    }
    pub fn width(&self) -> f32 {
        self.x1 - self.x0
    }
    pub fn height(&self) -> f32 {
        self.y1 - self.y0
    }
}

/// A page's text: its characters and, for each, where it is drawn.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PageText {
    pub chars: Vec<char>,
    pub rects: Vec<Rect>,
}

impl PageText {
    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }
}

/// Where a link goes.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// A page of this document (0-based) and, when the link says, the point
    /// from the page's top (points).
    Page(usize, Option<f32>),
    /// A web, mail or other address.
    Uri(String),
}

/// A link on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub area: Rect,
    pub target: Target,
}

/// One entry of the table of contents.
#[derive(Debug, Clone, PartialEq)]
pub struct OutlineItem {
    pub title: String,
    pub target: Option<Target>,
    /// The PDF asks for it to start expanded.
    pub open: bool,
    pub children: Vec<OutlineItem>,
}

/// What the document says about itself.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Meta {
    pub title: Option<String>,
    pub author: Option<String>,
    pub subject: Option<String>,
    pub keywords: Option<String>,
    pub creator: Option<String>,
    pub producer: Option<String>,
    /// "PDF-1.7"
    pub version: Option<String>,
    /// seconds since the epoch
    pub created: Option<i64>,
    pub modified: Option<i64>,
    pub linearized: bool,
}

/// An open PDF. Not `Send`: it lives on the thread that opened it.
pub struct Document {
    lib: &'static Library,
    ptr: NonNull<c_void>,
    pages: usize,
}

impl Drop for Document {
    fn drop(&mut self) {
        // SAFETY: our own reference to the document.
        unsafe { (self.lib.unref)(self.ptr.as_ptr()) };
    }
}

impl std::fmt::Debug for Document {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Document")
            .field("pages", &self.pages)
            .finish()
    }
}

/// A page reference, released when it goes.
struct PageRef<'a> {
    lib: &'a Library,
    ptr: P,
}

impl Drop for PageRef<'_> {
    fn drop(&mut self) {
        // SAFETY: a reference poppler_document_get_page gave us.
        unsafe { (self.lib.unref)(self.ptr) };
    }
}

fn file_uri(path: &Path) -> Result<CString, String> {
    use std::os::unix::ffi::OsStrExt;
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map_err(|e| e.to_string())?
            .join(path)
    };
    let mut uri = String::from("file://");
    for &b in abs.as_os_str().as_bytes() {
        if b.is_ascii_alphanumeric() || b"/-_.~".contains(&b) {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    CString::new(uri).map_err(|e| e.to_string())
}

impl Document {
    /// Open the PDF at `path`, with a password when it needs one.
    pub fn open(path: &Path, password: Option<&str>) -> Result<Document, OpenError> {
        let lib = library().map_err(OpenError::NoEngine)?;
        let uri = file_uri(path).map_err(OpenError::Failed)?;
        let pass = password
            .map(|p| CString::new(p).map_err(|e| OpenError::Failed(e.to_string())))
            .transpose()?;
        let mut err: *mut GError = std::ptr::null_mut();
        // SAFETY: NUL-terminated strings (or NULL), an out-pointer for the error.
        let ptr = unsafe {
            (lib.doc_new)(
                uri.as_ptr(),
                pass.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
                &mut err,
            )
        };
        // the password's bytes do not outlive the call (the caller holds it as a secret)
        if let Some(p) = pass {
            let mut bytes = p.into_bytes_with_nul();
            for b in bytes.iter_mut() {
                // SAFETY: a valid &mut u8; a volatile write is not optimised away
                unsafe { std::ptr::write_volatile(b, 0) };
            }
        }
        match NonNull::new(ptr) {
            Some(ptr) => {
                // SAFETY: a live document.
                let pages = unsafe { (lib.doc_pages)(ptr.as_ptr()) }.max(0) as usize;
                Ok(Document { lib, ptr, pages })
            }
            None => {
                let (code, message) = if err.is_null() {
                    (-1, "This file is not a PDF that can be read.".to_string())
                } else {
                    // SAFETY: poppler filled a GError; it is freed after reading.
                    let r = unsafe {
                        (
                            (*err).code,
                            CStr::from_ptr((*err).message)
                                .to_string_lossy()
                                .into_owned(),
                        )
                    };
                    unsafe { (lib.error_free)(err) };
                    r
                };
                Err(match (code, password) {
                    (ERROR_ENCRYPTED, None) => OpenError::NeedsPassword,
                    (ERROR_ENCRYPTED, Some(_)) => OpenError::WrongPassword,
                    _ => OpenError::Failed(message),
                })
            }
        }
    }

    /// How many pages.
    pub fn pages(&self) -> usize {
        self.pages
    }

    fn page(&self, index: usize) -> Option<PageRef<'static>> {
        if index >= self.pages {
            return None;
        }
        // SAFETY: a live document; get_page returns a new reference or NULL.
        let ptr = unsafe { (self.lib.doc_page)(self.ptr.as_ptr(), index as c_int) };
        (!ptr.is_null()).then_some(PageRef { lib: self.lib, ptr })
    }

    /// Page `index`'s size in points (unrotated).
    pub fn page_size(&self, index: usize) -> Option<(f64, f64)> {
        let page = self.page(index)?;
        let (mut w, mut h) = (0.0, 0.0);
        // SAFETY: a live page; two out-pointers.
        unsafe { (self.lib.page_size)(page.ptr, &mut w, &mut h) };
        Some((w, h))
    }

    /// Every page's size in points (unrotated).
    pub fn page_sizes(&self) -> Vec<(f64, f64)> {
        (0..self.pages)
            .map(|i| self.page_size(i).unwrap_or((612.0, 792.0)))
            .collect()
    }

    /// Draw page `index` at `scale` device pixels per point, turned by
    /// `rotation` degrees clockwise (0, 90, 180, 270), on white paper.
    pub fn render(&self, index: usize, scale: f64, rotation: u32) -> Result<Pixels, String> {
        self.draw(index, scale, rotation, None)
    }

    /// [`Document::render`], with only the annotations `annots` names
    /// (poppler's `PopplerRenderAnnotsFlags`; `None` = poppler's default).
    fn draw(
        &self,
        index: usize,
        scale: f64,
        rotation: u32,
        annots: Option<(forms::RenderFull, c_uint)>,
    ) -> Result<Pixels, String> {
        let page = self.page(index).ok_or("no such page")?;
        let (pw, ph) = {
            let (mut w, mut h) = (0.0, 0.0);
            // SAFETY: a live page.
            unsafe { (self.lib.page_size)(page.ptr, &mut w, &mut h) };
            (w, h)
        };
        if pw <= 0.0 || ph <= 0.0 {
            return Err("empty page".into());
        }
        let scale = scale.min(MAX_SIDE as f64 / pw.max(ph)).max(0.01);
        let turned = rotation % 180 == 90;
        let (w, h) = (
            (pw * scale).round().max(1.0) as u32,
            (ph * scale).round().max(1.0) as u32,
        );
        let (sw, sh) = if turned { (h, w) } else { (w, h) };
        let l = self.lib;
        // SAFETY: every pointer is checked or freshly created and released before
        // returning; the surface's bytes are read after a flush, within
        // `stride × height`.
        unsafe {
            // CAIRO_FORMAT_ARGB32 = 0
            let surface = (l.surface_create)(0, sw as c_int, sh as c_int);
            if (l.surface_status)(surface) != 0 {
                (l.surface_destroy)(surface);
                return Err("out of memory".into());
            }
            let cr = (l.cairo_create)(surface);
            (l.set_rgb)(cr, 1.0, 1.0, 1.0);
            (l.paint)(cr);
            match rotation % 360 {
                90 => {
                    (l.translate)(cr, sw as f64, 0.0);
                    (l.rotate)(cr, std::f64::consts::FRAC_PI_2);
                }
                180 => {
                    (l.translate)(cr, sw as f64, sh as f64);
                    (l.rotate)(cr, std::f64::consts::PI);
                }
                270 => {
                    (l.translate)(cr, 0.0, sh as f64);
                    (l.rotate)(cr, 3.0 * std::f64::consts::FRAC_PI_2);
                }
                _ => {}
            }
            (l.scale)(cr, w as f64 / pw, h as f64 / ph);
            match annots {
                Some((full, flags)) => full(page.ptr, cr, 0, flags),
                None => (l.page_render)(page.ptr, cr),
            }
            (l.cairo_destroy)(cr);
            (l.surface_flush)(surface);
            let data = (l.surface_data)(surface);
            let stride = (l.surface_stride)(surface) as usize;
            let mut rgba = Vec::with_capacity(sw as usize * sh as usize * 4);
            for y in 0..sh as usize {
                let line = std::slice::from_raw_parts(data.add(y * stride), sw as usize * 4);
                // ARGB32 in native (little) endian is B, G, R, A; the page is opaque
                for px in line.as_chunks::<4>().0 {
                    rgba.extend_from_slice(&[px[2], px[1], px[0], 255]);
                }
            }
            (l.surface_destroy)(surface);
            Ok(Pixels {
                width: sw,
                height: sh,
                rgba,
            })
        }
    }

    /// Page `index` `width` device pixels wide, or fitting `long` on its long
    /// side when `width` is `None` (thumbnails, the quick look).
    pub fn render_fit(
        &self,
        index: usize,
        width: Option<u32>,
        long: u32,
    ) -> Result<Pixels, String> {
        let (pw, ph) = self.page_size(index).ok_or("no such page")?;
        if pw <= 0.0 || ph <= 0.0 {
            return Err("empty page".into());
        }
        let scale = match width {
            Some(w) => w as f64 / pw,
            None => long as f64 / pw.max(ph),
        };
        self.render(index, scale, 0)
    }

    /// The page's text and where each character is.
    pub fn text(&self, index: usize) -> Option<PageText> {
        let page = self.page(index)?;
        let l = self.lib;
        // SAFETY: a live page; the text and the rectangles are g_malloc'ed and
        // freed here after copying.
        unsafe {
            let text = l.take((l.page_text)(page.ptr)).unwrap_or_default();
            let mut rects: *mut CRect = std::ptr::null_mut();
            let mut n: c_uint = 0;
            let ok = (l.page_layout)(page.ptr, &mut rects, &mut n) != 0;
            let layout: Vec<Rect> = if ok && !rects.is_null() {
                let r = std::slice::from_raw_parts(rects, n as usize)
                    .iter()
                    .map(|c| Rect {
                        x0: c.x1 as f32,
                        y0: c.y1 as f32,
                        x1: c.x2 as f32,
                        y1: c.y2 as f32,
                    })
                    .collect();
                (l.g_free)(rects.cast());
                r
            } else {
                Vec::new()
            };
            let mut chars: Vec<char> = text.chars().collect();
            let mut layout = layout;
            let n = chars.len().min(layout.len());
            chars.truncate(n);
            layout.truncate(n);
            Some(PageText {
                chars,
                rects: layout,
            })
        }
    }

    /// Resolve a destination to a page (0-based) and its top.
    fn dest(&self, dest: *mut Dest, page_height: Option<f64>) -> Option<Target> {
        if dest.is_null() {
            return None;
        }
        // SAFETY: a PopplerDest poppler owns (or one find_dest handed us, freed here).
        unsafe {
            let d = &*dest;
            if d.kind == DEST_NAMED {
                if d.named_dest.is_null() {
                    return None;
                }
                let found = (self.lib.doc_find_dest)(self.ptr.as_ptr(), d.named_dest);
                if found.is_null() {
                    return None;
                }
                let t = self.dest_target(&*found, page_height);
                (self.lib.dest_free)(found);
                t
            } else {
                self.dest_target(d, page_height)
            }
        }
    }

    fn dest_target(&self, d: &Dest, _page_height: Option<f64>) -> Option<Target> {
        let page = usize::try_from(d.page_num - 1).ok()?;
        if page >= self.pages {
            return None;
        }
        let top = self
            .page_size(page)
            .map(|(_, h)| (h - d.top).clamp(0.0, h) as f32)
            .filter(|_| d.top > 0.0);
        Some(Target::Page(page, top))
    }

    fn action_target(&self, action: P) -> Option<Target> {
        if action.is_null() {
            return None;
        }
        // SAFETY: a PopplerAction; its first field says which union member it is.
        unsafe {
            match (*(action as *const ActionAny)).kind {
                ACTION_GOTO_DEST => self.dest((*(action as *const ActionGoto)).dest, None),
                ACTION_URI => {
                    let uri = (*(action as *const ActionUri)).uri;
                    (!uri.is_null())
                        .then(|| Target::Uri(CStr::from_ptr(uri).to_string_lossy().into_owned()))
                }
                _ => None,
            }
        }
    }

    /// The links on page `index`.
    pub fn links(&self, index: usize) -> Vec<Link> {
        let Some(page) = self.page(index) else {
            return Vec::new();
        };
        let height = self.page_size(index).map_or(0.0, |(_, h)| h);
        let mut out = Vec::new();
        // SAFETY: the link mapping list and its items stay alive until it is
        // freed with poppler_page_free_link_mapping at the end.
        unsafe {
            let list = (self.lib.page_links)(page.ptr);
            let mut node = list;
            while !node.is_null() {
                let m = (*node).data as *const LinkMapping;
                if !m.is_null()
                    && let Some(target) = self.action_target((*m).action)
                {
                    let a = (*m).area;
                    out.push(Link {
                        area: Rect {
                            x0: a.x1.min(a.x2) as f32,
                            y0: (height - a.y1.max(a.y2)) as f32,
                            x1: a.x1.max(a.x2) as f32,
                            y1: (height - a.y1.min(a.y2)) as f32,
                        },
                        target,
                    });
                }
                node = (*node).next;
            }
            if !list.is_null() {
                (self.lib.free_links)(list);
            }
        }
        out
    }

    /// The table of contents (empty when the PDF has none).
    pub fn outline(&self) -> Vec<OutlineItem> {
        // SAFETY: an index iterator is freed after its walk; actions are freed
        // after reading.
        unsafe {
            let iter = (self.lib.iter_new)(self.ptr.as_ptr());
            if iter.is_null() {
                return Vec::new();
            }
            let items = self.walk(iter, 0);
            (self.lib.iter_free)(iter);
            items
        }
    }

    unsafe fn walk(&self, iter: P, depth: usize) -> Vec<OutlineItem> {
        let l = self.lib;
        let mut out = Vec::new();
        loop {
            // SAFETY: a live iterator (the caller frees it).
            unsafe {
                let action = (l.iter_action)(iter);
                let (title, target) = if action.is_null() {
                    (String::new(), None)
                } else {
                    let t = (*(action as *const ActionAny)).title;
                    let title = if t.is_null() {
                        String::new()
                    } else {
                        CStr::from_ptr(t).to_string_lossy().into_owned()
                    };
                    let target = self.action_target(action);
                    (l.action_free)(action);
                    (title, target)
                };
                let child = (l.iter_child)(iter);
                let children = if child.is_null() || depth > 32 {
                    Vec::new()
                } else {
                    let c = self.walk(child, depth + 1);
                    (l.iter_free)(child);
                    c
                };
                out.push(OutlineItem {
                    title: title.split_whitespace().collect::<Vec<_>>().join(" "),
                    target,
                    open: (l.iter_open)(iter) != 0,
                    children,
                });
                if (l.iter_next)(iter) == 0 {
                    break;
                }
            }
        }
        out
    }

    /// The document's own words about itself.
    pub fn meta(&self) -> Meta {
        let l = self.lib;
        let s = |i: usize| {
            // SAFETY: a live document; the getter returns a g_malloc'ed string or NULL.
            unsafe { l.take((l.doc_string[i])(self.ptr.as_ptr())) }
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
        };
        // SAFETY: a live document.
        let date =
            |i: usize| Some(unsafe { (l.doc_date[i])(self.ptr.as_ptr()) }).filter(|d| *d > 0);
        Meta {
            title: s(0),
            author: s(1),
            subject: s(2),
            keywords: s(3),
            creator: s(4),
            producer: s(5),
            version: s(6),
            created: date(0),
            modified: date(1),
            // SAFETY: a live document.
            linearized: unsafe { (l.doc_linearized)(self.ptr.as_ptr()) } != 0,
        }
    }
}

/// Every place `needle` occurs in `text`, case and accents aside the way
/// pdf.js' find did (case-insensitive), as char ranges.
pub fn find(text: &PageText, needle: &str) -> Vec<std::ops::Range<usize>> {
    let fold = |c: char| c.to_lowercase().next().unwrap_or(c);
    let n: Vec<char> = needle.chars().map(fold).collect();
    if n.is_empty() || n.len() > text.chars.len() {
        return Vec::new();
    }
    let hay: Vec<char> = text.chars.iter().map(|&c| fold(c)).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i + n.len() <= hay.len() {
        if hay[i..i + n.len()] == n[..] {
            out.push(i..i + n.len());
            i += n.len();
        } else {
            i += 1;
        }
    }
    out
}

/// The rectangles a run of characters covers, one per line (their union along
/// a line), so a highlight is a band rather than a row of boxes.
pub fn run_rects(text: &PageText, range: std::ops::Range<usize>) -> Vec<Rect> {
    let mut out: Vec<Rect> = Vec::new();
    for i in range {
        let (Some(&c), Some(&r)) = (text.chars.get(i), text.rects.get(i)) else {
            continue;
        };
        if c == '\n' || r.width() <= 0.0 || r.height() <= 0.0 {
            continue;
        }
        match out.last_mut() {
            Some(last) if (last.y0 - r.y0).abs() < r.height() * 0.5 && r.x0 >= last.x0 - 1.0 => {
                last.x1 = last.x1.max(r.x1);
                last.y0 = last.y0.min(r.y0);
                last.y1 = last.y1.max(r.y1);
            }
            _ => out.push(r),
        }
    }
    out
}

/// The character nearest to a point (points from the page's top left): the
/// one under it, else the nearest on the closest line. `None` on a page with
/// no text.
pub fn char_at(text: &PageText, x: f32, y: f32) -> Option<usize> {
    let mut best: Option<(f32, usize)> = None;
    for (i, r) in text.rects.iter().enumerate() {
        if text.chars.get(i) == Some(&'\n') {
            continue;
        }
        if r.contains(x, y) {
            return Some(i);
        }
        let dy = if y < r.y0 {
            r.y0 - y
        } else if y > r.y1 {
            y - r.y1
        } else {
            0.0
        };
        let dx = if x < r.x0 {
            r.x0 - x
        } else if x > r.x1 {
            x - r.x1
        } else {
            0.0
        };
        // a line counts far more than a column: the nearest line first
        let d = dy * 1000.0 + dx;
        if best.is_none_or(|(b, _)| d < b) {
            best = Some((d, i));
        }
    }
    best.map(|(_, i)| i)
}

mod forms;
pub use forms::{Field, FieldKind, FieldValue, appearance_sizes};

#[cfg(test)]
mod tests;
