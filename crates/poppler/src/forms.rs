//! Form fields (AcroForm widgets): what each one is, where it sits and what it
//! holds; filling them; saving the document with what was filled; and drawing
//! a page without the fields a viewer draws itself (pdf.js'
//! `AnnotationMode.ENABLE_FORMS`: text fields, check boxes, radio buttons and
//! choices are the viewer's, push buttons and signatures stay poppler's).
//!
//! The form functions are resolved the first time a form is read, from the
//! same poppler-glib (`dlopen` counts references). `poppler_page_render_full`
//! (poppler 25.02) is optional: without it a page draws with its widgets.

use std::ffi::{CStr, CString, c_char, c_double, c_int, c_uint};
use std::sync::OnceLock;

use super::{CRect, Document, GError, GList, P, Pixels, Rect, file_uri, library};

/// `poppler_page_render_full(page, cairo, printing, flags)`.
pub(crate) type RenderFull = unsafe extern "C" fn(P, P, c_int, c_uint);

const FIELD_BUTTON: c_int = 1;
const FIELD_TEXT: c_int = 2;
const FIELD_CHOICE: c_int = 3;
const FIELD_SIGNATURE: c_int = 4;
const BUTTON_PUSH: c_int = 0;
const BUTTON_CHECK: c_int = 1;
const TEXT_MULTILINE: c_int = 1;
const TEXT_FILE_SELECT: c_int = 2;
const CHOICE_COMBO: c_int = 0;
/// `POPPLER_RENDER_ANNOTS_WIDGET` and `POPPLER_RENDER_ANNOTS_ALL`.
const ANNOTS_WIDGET: c_uint = 1 << 19;
const ANNOTS_ALL: c_uint = (1 << 26) - 1;

#[repr(C)]
struct FieldMapping {
    area: CRect,
    field: P,
}

type Get<T> = unsafe extern "C" fn(P) -> T;

struct FormLib {
    _lib: libloading::Library,
    mapping: Get<*mut GList>,
    free_mapping: unsafe extern "C" fn(*mut GList),
    by_id: unsafe extern "C" fn(P, c_int) -> P,
    kind: Get<c_int>,
    id: Get<c_int>,
    font_size: Get<c_double>,
    read_only: Get<c_int>,
    name: Get<*mut c_char>,
    ui_name: Get<*mut c_char>,
    button_kind: Get<c_int>,
    button_state: Get<c_int>,
    button_set: unsafe extern "C" fn(P, c_int),
    text_kind: Get<c_int>,
    text_get: Get<*mut c_char>,
    text_set: unsafe extern "C" fn(P, *const c_char),
    text_max: Get<c_int>,
    text_password: Get<c_int>,
    choice_kind: Get<c_int>,
    choice_editable: Get<c_int>,
    choice_multiple: Get<c_int>,
    choice_n: Get<c_int>,
    choice_item: unsafe extern "C" fn(P, c_int) -> *mut c_char,
    choice_selected: unsafe extern "C" fn(P, c_int) -> c_int,
    choice_select: unsafe extern "C" fn(P, c_int),
    choice_clear: unsafe extern "C" fn(P),
    choice_text_get: Get<*mut c_char>,
    choice_text_set: unsafe extern "C" fn(P, *const c_char),
    save: unsafe extern "C" fn(P, *const c_char, *mut *mut GError) -> c_int,
    render_full: Option<RenderFull>,
}

// SAFETY: function pointers and a library handle; the documents they act on
// stay on one thread (`Document` is not Send).
unsafe impl Send for FormLib {}
unsafe impl Sync for FormLib {}

fn load() -> Result<FormLib, String> {
    // SAFETY: poppler-glib is already open (library() ran first); every symbol
    // is resolved with the signature its header declares.
    unsafe {
        let lib = libloading::Library::new("libpoppler-glib.so.8")
            .or_else(|_| libloading::Library::new("libpoppler-glib.so"))
            .map_err(|e| e.to_string())?;
        macro_rules! sym {
            ($name:literal) => {
                *lib.get(concat!($name, "\0").as_bytes())
                    .map_err(|e| e.to_string())?
            };
        }
        let render_full = lib
            .get::<RenderFull>(b"poppler_page_render_full\0")
            .ok()
            .map(|s| *s);
        Ok(FormLib {
            mapping: sym!("poppler_page_get_form_field_mapping"),
            free_mapping: sym!("poppler_page_free_form_field_mapping"),
            by_id: sym!("poppler_document_get_form_field"),
            kind: sym!("poppler_form_field_get_field_type"),
            id: sym!("poppler_form_field_get_id"),
            font_size: sym!("poppler_form_field_get_font_size"),
            read_only: sym!("poppler_form_field_is_read_only"),
            name: sym!("poppler_form_field_get_name"),
            ui_name: sym!("poppler_form_field_get_alternate_ui_name"),
            button_kind: sym!("poppler_form_field_button_get_button_type"),
            button_state: sym!("poppler_form_field_button_get_state"),
            button_set: sym!("poppler_form_field_button_set_state"),
            text_kind: sym!("poppler_form_field_text_get_text_type"),
            text_get: sym!("poppler_form_field_text_get_text"),
            text_set: sym!("poppler_form_field_text_set_text"),
            text_max: sym!("poppler_form_field_text_get_max_len"),
            text_password: sym!("poppler_form_field_text_is_password"),
            choice_kind: sym!("poppler_form_field_choice_get_choice_type"),
            choice_editable: sym!("poppler_form_field_choice_is_editable"),
            choice_multiple: sym!("poppler_form_field_choice_can_select_multiple"),
            choice_n: sym!("poppler_form_field_choice_get_n_items"),
            choice_item: sym!("poppler_form_field_choice_get_item"),
            choice_selected: sym!("poppler_form_field_choice_is_item_selected"),
            choice_select: sym!("poppler_form_field_choice_select_item"),
            choice_clear: sym!("poppler_form_field_choice_unselect_all"),
            choice_text_get: sym!("poppler_form_field_choice_get_text"),
            choice_text_set: sym!("poppler_form_field_choice_set_text"),
            save: sym!("poppler_document_save"),
            render_full,
            _lib: lib,
        })
    }
}

fn forms() -> Option<&'static FormLib> {
    static LIB: OnceLock<Result<FormLib, String>> = OnceLock::new();
    library().ok()?;
    LIB.get_or_init(load).as_ref().ok()
}

/// What kind of field it is.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldKind {
    Text {
        multiline: bool,
        password: bool,
        /// The most characters it takes.
        max_len: Option<usize>,
        file_select: bool,
    },
    Check,
    /// One button of a group (the group is the field's name).
    Radio,
    Push,
    Choice {
        /// A drop-down (else a list box).
        combo: bool,
        /// Free text besides the items.
        editable: bool,
        multiple: bool,
        items: Vec<String>,
    },
    Signature,
    Unknown,
}

/// What a field holds.
#[derive(Debug, Clone, PartialEq)]
pub enum FieldValue {
    Text(String),
    /// A check box or a radio button: on or off.
    On(bool),
    /// The chosen items (indices into the field's items); `text` = an
    /// editable drop-down's own words.
    Choice {
        selected: Vec<usize>,
        text: Option<String>,
    },
    /// A push button, a signature: nothing to fill.
    None,
}

/// A form field's widget on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    /// poppler's id (unique in the document; one per widget).
    pub id: i32,
    pub page: usize,
    /// Points from the page's top left.
    pub area: Rect,
    /// The fully qualified name (`--fill=` uses it; a radio group shares it).
    pub name: String,
    /// The tooltip the PDF gives it (`/TU`).
    pub label: Option<String>,
    pub kind: FieldKind,
    pub value: FieldValue,
    pub read_only: bool,
    /// Points; 0 = automatic (fit the box).
    pub font_size: f32,
}

impl Field {
    /// Drawn and filled by the viewer (text, check box, radio, choice); push
    /// buttons and signatures are drawn by poppler with the page.
    pub fn is_fillable(&self) -> bool {
        matches!(
            self.kind,
            FieldKind::Text { .. } | FieldKind::Check | FieldKind::Radio | FieldKind::Choice { .. }
        )
    }
}

unsafe fn text(l: &super::Library, s: *mut c_char) -> Option<String> {
    // SAFETY: a g_malloc'ed string or NULL from poppler (taken and freed).
    unsafe { l.take(s) }
}

fn cstring(s: &str) -> CString {
    CString::new(s.replace('\0', "")).unwrap_or_default()
}

impl Document {
    /// One field read through its poppler object.
    unsafe fn read_field(
        &self,
        f: &FormLib,
        page: usize,
        height: f64,
        area: &CRect,
        field: P,
    ) -> Field {
        let l = self.lib;
        // SAFETY: `field` is a live PopplerFormField the caller keeps alive.
        unsafe {
            let (kind, value) = match (f.kind)(field) {
                FIELD_TEXT => {
                    let max = (f.text_max)(field);
                    let kind = (f.text_kind)(field);
                    (
                        FieldKind::Text {
                            multiline: kind == TEXT_MULTILINE,
                            password: (f.text_password)(field) != 0,
                            max_len: (max > 0).then_some(max as usize),
                            file_select: kind == TEXT_FILE_SELECT,
                        },
                        FieldValue::Text(text(l, (f.text_get)(field)).unwrap_or_default()),
                    )
                }
                FIELD_BUTTON => match (f.button_kind)(field) {
                    BUTTON_PUSH => (FieldKind::Push, FieldValue::None),
                    k => (
                        if k == BUTTON_CHECK {
                            FieldKind::Check
                        } else {
                            FieldKind::Radio
                        },
                        FieldValue::On((f.button_state)(field) != 0),
                    ),
                },
                FIELD_CHOICE => {
                    let n = (f.choice_n)(field).max(0);
                    let items: Vec<String> = (0..n)
                        .map(|i| text(l, (f.choice_item)(field, i)).unwrap_or_default())
                        .collect();
                    let selected: Vec<usize> = (0..n)
                        .filter(|&i| (f.choice_selected)(field, i) != 0)
                        .map(|i| i as usize)
                        .collect();
                    let editable = (f.choice_editable)(field) != 0;
                    let own = if editable {
                        text(l, (f.choice_text_get)(field)).filter(|t| !t.is_empty())
                    } else {
                        None
                    };
                    (
                        FieldKind::Choice {
                            combo: (f.choice_kind)(field) == CHOICE_COMBO,
                            editable,
                            multiple: (f.choice_multiple)(field) != 0,
                            items,
                        },
                        FieldValue::Choice {
                            selected,
                            text: own,
                        },
                    )
                }
                FIELD_SIGNATURE => (FieldKind::Signature, FieldValue::None),
                _ => (FieldKind::Unknown, FieldValue::None),
            };
            Field {
                id: (f.id)(field),
                page,
                area: Rect {
                    x0: area.x1.min(area.x2) as f32,
                    y0: (height - area.y1.max(area.y2)) as f32,
                    x1: area.x1.max(area.x2) as f32,
                    y1: (height - area.y1.min(area.y2)) as f32,
                },
                name: text(l, (f.name)(field)).unwrap_or_default(),
                label: text(l, (f.ui_name)(field)).filter(|t| !t.trim().is_empty()),
                kind,
                value,
                read_only: (f.read_only)(field) != 0,
                font_size: (f.font_size)(field).max(0.0) as f32,
            }
        }
    }

    /// The form fields on page `index` (none when the page has none, or
    /// poppler cannot read forms).
    pub fn fields(&self, index: usize) -> Vec<Field> {
        let Some(f) = forms() else {
            return Vec::new();
        };
        let Some(page) = self.page(index) else {
            return Vec::new();
        };
        let height = self.page_size(index).map_or(0.0, |(_, h)| h);
        let mut out = Vec::new();
        // SAFETY: the mapping list and the fields in it live until it is freed
        // with poppler_page_free_form_field_mapping at the end.
        unsafe {
            let list = (f.mapping)(page.ptr);
            let mut node = list;
            while !node.is_null() {
                let m = (*node).data as *const FieldMapping;
                if !m.is_null() && !(*m).field.is_null() {
                    out.push(self.read_field(f, index, height, &(*m).area, (*m).field));
                }
                node = (*node).next;
            }
            if !list.is_null() {
                (f.free_mapping)(list);
            }
        }
        out
    }

    /// Fill the field `id` with `value` (poppler draws its new look, which a
    /// saved copy and a print carry). `false` when there is no such field or
    /// the value is not its kind.
    pub fn set_field(&self, id: i32, value: &FieldValue) -> bool {
        let Some(f) = forms() else {
            return false;
        };
        // SAFETY: get_form_field returns a new reference (or NULL), released here.
        unsafe {
            let field = (f.by_id)(self.ptr.as_ptr(), id);
            if field.is_null() {
                return false;
            }
            let done = match ((f.kind)(field), value) {
                (FIELD_TEXT, FieldValue::Text(t)) => {
                    let c = cstring(t);
                    (f.text_set)(field, c.as_ptr());
                    true
                }
                (FIELD_BUTTON, FieldValue::On(on)) if (f.button_kind)(field) != BUTTON_PUSH => {
                    (f.button_set)(field, c_int::from(*on));
                    true
                }
                (FIELD_CHOICE, FieldValue::Choice { selected, text }) => {
                    let n = (f.choice_n)(field).max(0) as usize;
                    (f.choice_clear)(field);
                    for &i in selected.iter().filter(|&&i| i < n) {
                        (f.choice_select)(field, i as c_int);
                    }
                    if let Some(t) = text.as_ref().filter(|_| (f.choice_editable)(field) != 0) {
                        let c = cstring(t);
                        (f.choice_text_set)(field, c.as_ptr());
                    }
                    true
                }
                _ => false,
            };
            (self.lib.unref)(field);
            done
        }
    }

    /// Write the document, with every field as filled, to `path` (a file
    /// that exists is truncated and keeps its mode: make it first to choose
    /// who may read it). Not `poppler_document_save_to_fd`: poppler 26.12
    /// leaves what it wrote there in a stdio buffer that is not flushed before
    /// it returns — the copy was empty until the app quit.
    pub fn save(&self, path: &std::path::Path) -> Result<(), String> {
        let f = forms().ok_or("poppler cannot save forms")?;
        let uri = file_uri(path)?;
        let mut err: *mut GError = std::ptr::null_mut();
        // SAFETY: a live document, a NUL-terminated URI, an out-pointer for the
        // error (read and freed).
        unsafe {
            if (f.save)(self.ptr.as_ptr(), uri.as_ptr(), &mut err) != 0 {
                return Ok(());
            }
            if err.is_null() {
                return Err("the copy could not be written".into());
            }
            let m = CStr::from_ptr((*err).message)
                .to_string_lossy()
                .into_owned();
            (self.lib.error_free)(err);
            Err(m)
        }
    }

    /// Page `index` as a viewer with fillable forms shows it: drawn without
    /// the fields it draws itself ([`Field::is_fillable`]); push buttons and
    /// signatures keep poppler's look. A page with no such field is
    /// [`Document::render`].
    pub fn render_view(&self, index: usize, scale: f64, rotation: u32) -> Result<Pixels, String> {
        let Some(full) = forms().and_then(|f| f.render_full) else {
            return self.render(index, scale, rotation);
        };
        let fields = self.fields(index);
        if !fields.iter().any(Field::is_fillable) {
            return self.render(index, scale, rotation);
        }
        let mut px = self.draw(
            index,
            scale,
            rotation,
            Some((full, ANNOTS_ALL & !ANNOTS_WIDGET)),
        )?;
        let keep: Vec<Rect> = fields
            .iter()
            .filter(|f| !f.is_fillable())
            .map(|f| f.area)
            .collect();
        if !keep.is_empty() {
            let whole = self.render(index, scale, rotation)?;
            let size = self.page_size(index).unwrap_or((1.0, 1.0));
            for r in keep {
                copy_area(&whole, &mut px, &r, size, rotation);
            }
        }
        Ok(px)
    }
}

/// A rectangle in page points → device pixels of a drawing of the page turned
/// by `rotation` (x0, y0, x1, y1), clamped to it.
pub(crate) fn device_rect(
    r: &Rect,
    page: (f64, f64),
    px: (u32, u32),
    rotation: u32,
) -> (u32, u32, u32, u32) {
    let (sw, sh) = (px.0 as f32, px.1 as f32);
    let turned = rotation % 180 == 90;
    let (w, h) = if turned { (sh, sw) } else { (sw, sh) };
    let (kx, ky) = (w / page.0 as f32, h / page.1 as f32);
    let (x0, y0, x1, y1) = (r.x0 * kx, r.y0 * ky, r.x1 * kx, r.y1 * ky);
    let (a, b, c, d) = match rotation % 360 {
        90 => (sw - y1, x0, sw - y0, x1),
        180 => (sw - x1, sh - y1, sw - x0, sh - y0),
        270 => (y0, sh - x1, y1, sh - x0),
        _ => (x0, y0, x1, y1),
    };
    let cx = |v: f32| v.clamp(0.0, sw).round() as u32;
    let cy = |v: f32| v.clamp(0.0, sh).round() as u32;
    (cx(a.floor()), cy(b.floor()), cx(c.ceil()), cy(d.ceil()))
}

fn copy_area(from: &Pixels, to: &mut Pixels, r: &Rect, page: (f64, f64), rotation: u32) {
    if from.width != to.width || from.height != to.height {
        return;
    }
    let (x0, y0, x1, y1) = device_rect(r, page, (to.width, to.height), rotation);
    let stride = to.width as usize * 4;
    for y in y0 as usize..y1 as usize {
        let (a, b) = (y * stride + x0 as usize * 4, y * stride + x1 as usize * 4);
        to.rgba[a..b].copy_from_slice(&from.rgba[a..b]);
    }
}

/// The text size each field's `/DA` asks for (points, by the field's full
/// name), and the form's own default (`/AcroForm /DA`), read from the PDF's
/// plain objects: poppler-glib gives no field's size
/// (`poppler_form_field_get_font_size` always answers 0). Objects packed in an
/// object stream are not read (their fields fall back to pdf.js' default).
pub fn appearance_sizes(pdf: &[u8]) -> (std::collections::HashMap<String, f32>, Option<f32>) {
    use std::collections::HashMap;
    struct Obj {
        name: Option<String>,
        parent: Option<u32>,
        size: Option<f32>,
    }
    let mut objs: HashMap<u32, Obj> = HashMap::new();
    let mut default = None;
    let mut at = 0;
    while let Some(i) = find(pdf, at, b" obj") {
        let num = number_before(pdf, i);
        let end = find(pdf, i, b"endobj").unwrap_or(pdf.len());
        let body = &pdf[i + 4..end];
        at = end;
        let Some(num) = num else { continue };
        let size = value_after(body, b"/DA").and_then(|da| da_size(&da));
        if find(body, 0, b"/Fields").is_some() && size.is_some() {
            default = size;
            continue;
        }
        let name = value_after(body, b"/T").map(|t| pdf_text(&t));
        let parent = find(body, 0, b"/Parent").and_then(|p| {
            let rest = &body[p + 7..];
            let s: String = String::from_utf8_lossy(rest)
                .trim_start()
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            s.parse().ok()
        });
        if name.is_some() || parent.is_some() || size.is_some() {
            objs.insert(num, Obj { name, parent, size });
        }
    }
    let mut out = HashMap::new();
    for (num, o) in &objs {
        if o.name.is_none() && o.parent.is_none() {
            continue;
        }
        // the full name: the names up the parents, joined by dots
        let (mut parts, mut size, mut cur, mut hops) = (Vec::new(), None, Some(*num), 0);
        while let (Some(n), true) = (cur, hops < 32) {
            let Some(x) = objs.get(&n) else { break };
            if let Some(t) = &x.name {
                parts.push(t.clone());
            }
            size = size.or(x.size);
            cur = x.parent;
            hops += 1;
        }
        if parts.is_empty() {
            continue;
        }
        parts.reverse();
        if let Some(s) = size {
            out.entry(parts.join(".")).or_insert(s);
        }
    }
    (out, default)
}

fn find(hay: &[u8], from: usize, needle: &[u8]) -> Option<usize> {
    hay.get(from..)?
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|p| p + from)
}

/// `12 0` before ` obj` at `i`: the object's number.
fn number_before(pdf: &[u8], i: usize) -> Option<u32> {
    let head = &pdf[i.saturating_sub(24)..i];
    let text = String::from_utf8_lossy(head);
    let mut words = text.split_whitespace().rev();
    let _gen = words.next()?;
    words.next()?.parse().ok()
}

/// The string right after `key` (a literal `( … )` or a hex `< … >`), raw.
fn value_after(body: &[u8], key: &[u8]) -> Option<Vec<u8>> {
    let mut from = 0;
    loop {
        let k = find(body, from, key)?;
        from = k + key.len();
        // `/T` must not be the start of `/Type`, `/TU`, `/TM`
        if body.get(from).is_some_and(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        let rest = &body[from..];
        let start = rest.iter().position(|c| !c.is_ascii_whitespace())?;
        return match rest[start] {
            b'(' => {
                let (mut depth, mut out, mut esc) = (0usize, Vec::new(), false);
                for &c in &rest[start..] {
                    if esc {
                        out.push(c);
                        esc = false;
                        continue;
                    }
                    match c {
                        b'\\' => esc = true,
                        b'(' => {
                            depth += 1;
                            if depth > 1 {
                                out.push(c);
                            }
                        }
                        b')' => {
                            depth -= 1;
                            if depth == 0 {
                                return Some(out);
                            }
                            out.push(c);
                        }
                        _ => out.push(c),
                    }
                }
                None
            }
            b'<' if rest.get(start + 1) != Some(&b'<') => {
                let end = rest[start..].iter().position(|c| *c == b'>')?;
                let digits: Vec<u8> = rest[start + 1..start + end]
                    .iter()
                    .copied()
                    .filter(u8::is_ascii_hexdigit)
                    .collect();
                Some(
                    digits
                        .chunks(2)
                        .filter_map(|p| u8::from_str_radix(&String::from_utf8_lossy(p), 16).ok())
                        .collect(),
                )
            }
            _ => None,
        };
    }
}

/// A PDF text string: UTF-16BE behind its mark, else PDFDocEncoding (Latin-1 here).
fn pdf_text(raw: &[u8]) -> String {
    if raw.starts_with(&[0xFE, 0xFF]) {
        let units: Vec<u16> = raw[2..]
            .chunks(2)
            .map(|c| u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)]))
            .collect();
        return String::from_utf16_lossy(&units);
    }
    raw.iter().map(|&b| b as char).collect()
}

/// `/Helv 11 Tf 0 g` → 11 (0 = automatic, `None`).
fn da_size(da: &[u8]) -> Option<f32> {
    let text = String::from_utf8_lossy(da);
    let words: Vec<&str> = text.split_whitespace().collect();
    let tf = words.iter().position(|w| *w == "Tf")?;
    let size: f32 = words.get(tf.checked_sub(1)?)?.parse().ok()?;
    (size > 0.0 && size.is_finite()).then_some(size)
}
