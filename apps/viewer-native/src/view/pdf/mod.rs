//! PDFs (`PdfView.tsx`) on poppler: a virtual strip of pages (only the rows in
//! view are built), drawn on the tab's workers at the device scale into a cache
//! bounded by bytes; continuous / single / two pages; fit width / fit page /
//! actual / a zoom menu, Ctrl+wheel; the page field; find with highlights;
//! text selection and copy; links; the Pages (thumbnails) and Contents sidebar;
//! rotation, night mode, presentation, Save a copy, Document properties; where
//! you were (page, zoom, mode, rotation) remembered. The PDF extras: forms
//! ([`forms`]: fields filled over the page, `--fill=`, Save a copy with the
//! fields), locked PDFs ([`password`]), Print… ([`print`]: the PDF itself
//! through the print portal), the wheel turning pages in single-page mode,
//! Send to <phone>.

pub mod engine;
pub mod forms;
pub mod password;
/// Print… lives in [`crate::print`] (Word documents print through it too).
pub use crate::print;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use ewe::iced::keyboard::key::Named;
use ewe::iced::mouse::{self, ScrollDelta};
use ewe::iced::widget::canvas::{self, Frame, Geometry};
use ewe::iced::widget::scrollable::{AbsoluteOffset, Viewport};
use ewe::iced::widget::{canvas as canvas_widget, image as iced_image, mouse_area, stack};
use ewe::iced::{Point, Rectangle, Renderer, Size, Subscription, Task, window};
use ewe::prelude::*;
use ewe::widget::{
    Handle, Segment, button, column, container, dialog, empty_state, icon_button, indeterminate,
    key_value, kv, menu, menu_button, menu_item, modal, row, scrollable, search_field, segmented,
    space, text, text_field, vertical_divider,
};
use ewe_poppler::{Link, OpenError, OutlineItem, PageText, Pixels, Rect, Target};
use ewe_viewer_core::flags;
use ewe_viewer_core::memory::{Position, sanitize_zoom};

use self::engine::{Engine, Hits, Info, Key};
use self::password::{Secret, Unlock};
use self::print::PrintCopy;
use super::wheel::Stepper;
use super::{Press, format, toolbar};
use crate::app::{Ctx, Out};
use crate::phone::Phone;
use crate::style;

/// CSS pixels per point: 100 % = 96 dpi, as pdf.js counts.
const PX: f32 = 96.0 / 72.0;
/// pdf.js' `MATCH_SCROLL_OFFSET_TOP`: a find hit is scrolled to this far under
/// the stage's top (CSS px).
const MATCH_TOP: f32 = 50.0; // ewe-lint: allow
/// pdf.js' `SCROLLBAR_PADDING` and `VERTICAL_PADDING` for the fits.
const H_PAD: f32 = 40.0; // ewe-lint: allow
const V_PAD: f32 = 5.0; // ewe-lint: allow
/// The toolbar's tiers (`barTier`, `tightBar`, `tinyBar`).
const ICONS_BELOW: f32 = 760.0; // ewe-lint: allow
const MENU_BELOW: f32 = 560.0; // ewe-lint: allow
const TIGHT_BELOW: f32 = 440.0; // ewe-lint: allow
const TINY_BELOW: f32 = 310.0; // ewe-lint: allow
/// `.pdf-thumb canvas`: 128 px wide.
const THUMB_W: f32 = 128.0; // ewe-lint: allow
/// Drawn pages kept, by bytes (what is in view is never let go).
const CACHE_BYTES: usize = 96 * 1024 * 1024;
const THUMB_BYTES: usize = 24 * 1024 * 1024;

fn strip_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("viewer-pdf-strip")
}
fn find_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("viewer-pdf-find")
}
fn page_field_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("viewer-pdf-page")
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Zoom {
    PageWidth,
    PageFit,
    Auto,
    Factor(f32),
}

impl Zoom {
    pub fn parse(v: &str) -> Option<Zoom> {
        Some(match v {
            "page-width" => Zoom::PageWidth,
            "page-fit" => Zoom::PageFit,
            "auto" => Zoom::Auto,
            "page-actual" => Zoom::Factor(1.0),
            _ => Zoom::Factor(
                v.parse::<f32>()
                    .ok()
                    .filter(|f| f.is_finite() && *f > 0.0)?
                    .clamp(0.1, 10.0),
            ),
        })
    }
    fn saved(self) -> Option<String> {
        sanitize_zoom(&match self {
            Zoom::PageWidth => "page-width".to_string(),
            Zoom::PageFit => "page-fit".to_string(),
            Zoom::Auto => "auto".to_string(),
            Zoom::Factor(f) => f.to_string(),
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Continuous,
    Single,
    Two,
}

impl Mode {
    fn parse(v: &str) -> Mode {
        match v {
            "single" => Mode::Single,
            "two" => Mode::Two,
            _ => Mode::Continuous,
        }
    }
    fn name(self) -> &'static str {
        match self {
            Mode::Continuous => "continuous",
            Mode::Single => "single",
            Mode::Two => "two",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Mode::Continuous => "Continuous",
            Mode::Single => "Single",
            Mode::Two => "Two pages",
        }
    }
    fn icon(self) -> &'static str {
        match self {
            Mode::Continuous => "gallery-vertical",
            Mode::Single => "file",
            Mode::Two => "book-open",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    None,
    Thumbs,
    Outline,
}

#[derive(Debug)]
pub enum Status {
    Loading,
    Ready,
    Failed(String),
}

/// A row of the strip: its pages, top, height and width (logical px).
#[derive(Debug, Clone)]
pub struct StripRow {
    pub pages: Vec<usize>,
    pub y: f32,
    pub h: f32,
    pub w: f32,
}

#[derive(Debug, Default)]
struct Find {
    open: bool,
    query: String,
    hits: Vec<(usize, Vec<Rect>)>,
    current: usize,
    searched: bool,
    seq: u64,
}

#[derive(Debug)]
struct Cached {
    handle: Handle,
    bytes: usize,
    drawn: u64,
}

#[derive(Debug)]
pub struct PdfView {
    pub path: PathBuf,
    flags: Vec<String>,
    engine: Option<Engine>,
    pub status: Status,
    pub info: Option<Info>,
    bytes: u64,
    pub zoom: Zoom,
    pub mode: Mode,
    pub rotation: u32,
    pub page: usize,
    pub side: Side,
    pub night: bool,
    pub presenting: bool,
    before_present: Option<(Mode, Zoom)>,
    offset: (f32, f32),
    viewport: Option<Size>,
    cache: HashMap<Key, Cached>,
    pending: HashSet<Key>,
    thumbs: HashMap<usize, Cached>,
    thumbs_pending: HashSet<usize>,
    thumb_scroll: (f32, f32),
    tick: u64,
    texts: HashMap<usize, (Arc<PageText>, Vec<Link>)>,
    texts_pending: HashSet<usize>,
    find: Find,
    selection: Option<((usize, usize), (usize, usize))>,
    page_text: String,
    open_items: HashSet<Vec<usize>>,
    props: bool,
    drawn_first: bool,
    /// The document's form (fields filled over the pages).
    pub form: forms::Form,
    /// A locked PDF: the password dialog.
    pub unlock: Option<Unlock>,
    /// A print or a save with the fields is under way (one at a time).
    pub printing: bool,
    saving: bool,
    wheel: Stepper,
    /// Ctrl is held: the wheel over the stage zooms (one step per notch or per
    /// stretch of a swipe) instead of scrolling.
    pub ctrl: bool,
    zoom_wheel: Stepper,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Opened(Box<Result<Info, OpenError>>),
    Size(u64),
    Drawn(Key, Option<Arc<Pixels>>),
    Thumb(usize, Option<Arc<Pixels>>),
    PageData(usize, Option<(Arc<PageText>, Vec<Link>)>),
    Scrolled(Viewport),
    ThumbsScrolled(Viewport),
    Resized,
    Go(usize, Option<f32>),
    Step(i32),
    PageInput(String),
    PageSubmit,
    Zoom(Zoom),
    ZoomBy(i32),
    Mode(Mode),
    Rotate(i32),
    Side(Side),
    SideToggle,
    OutlineToggle(Vec<usize>),
    FindOpen,
    FindClose,
    FindInput(String),
    FindNext(bool),
    Found(u64, Option<Hits>),
    Select(usize, usize, bool),
    Copy,
    Copied(Option<String>),
    Link(Target),
    Night,
    Present(bool),
    Props(bool),
    SaveCopy,
    SaveTo(Option<PathBuf>),
    Saved(Result<String, String>),
    Form(forms::Msg),
    /// The password dialog: what is typed, Open, Cancel (the tab closes).
    PasswordInput(Secret),
    Unlock,
    CancelUnlock,
    Print,
    /// The filled copy is written (or why not), ready for the printer.
    Printable(Result<Arc<PrintCopy>, String>),
    /// The print portal answered: `Ok(false)` = cancelled.
    Printed(Result<bool, String>),
    /// The wheel over the stage (single page: it turns pages).
    Wheel(ScrollDelta),
    /// Ctrl went down or up (or the window let go of the keyboard).
    Ctrl(bool),
    /// Ctrl+wheel over the stage: zoom.
    ZoomWheel(ScrollDelta),
    SendTo(Phone),
    AskPhones,
}

impl PdfView {
    pub fn new(path: PathBuf, flags: Vec<String>, ctx: &Ctx) -> (PdfView, Task<Msg>) {
        let (engine, task) = Engine::open(path.clone(), None);
        let side = match flags::value(&flags, "sidebar") {
            Some("pages" | "thumbs") => Side::Thumbs,
            Some("contents" | "outline") => Side::Outline,
            _ => match ctx.settings.pdf_side.as_str() {
                "thumbs" => Side::Thumbs,
                "outline" => Side::Outline,
                _ => Side::None,
            },
        };
        let night = flags::has(&flags, "night") || ctx.settings.pdf_night;
        let p = path.clone();
        let size =
            crate::work::blocking(move || std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0))
                .map(Msg::Size);
        let v = PdfView {
            path,
            flags,
            engine: Some(engine),
            status: Status::Loading,
            info: None,
            bytes: 0,
            zoom: Zoom::PageWidth,
            mode: Mode::Continuous,
            rotation: 0,
            page: 0,
            side,
            night,
            presenting: false,
            before_present: None,
            offset: (0.0, 0.0),
            viewport: None,
            cache: HashMap::new(),
            pending: HashSet::new(),
            thumbs: HashMap::new(),
            thumbs_pending: HashSet::new(),
            thumb_scroll: (0.0, 0.0),
            tick: 0,
            texts: HashMap::new(),
            texts_pending: HashSet::new(),
            find: Find::default(),
            selection: None,
            page_text: "1".into(),
            open_items: HashSet::new(),
            props: false,
            drawn_first: false,
            form: forms::Form::default(),
            unlock: None,
            printing: false,
            saving: false,
            wheel: Stepper::pages(),
            ctrl: false,
            zoom_wheel: Stepper::zoom(),
        };
        (
            v,
            Task::batch([task.map(|r| Msg::Opened(Box::new(r))), size]),
        )
    }

    pub fn presenting(&self) -> bool {
        self.presenting
    }

    fn pages(&self) -> usize {
        self.info.as_ref().map_or(0, |i| i.sizes.len())
    }

    /// The side panel's width (`min(panel-sm, 45 %)`).
    fn side_width(&self, ctx: &Ctx) -> f32 {
        let s = &ewe::theme::tokens().size;
        if self.side == Side::None || self.presenting {
            0.0
        } else {
            s.panel_sm.min(ctx.size.width * 0.45)
        }
    }

    /// The stage's size: the view less its bars and the sidebar.
    fn stage(&self, ctx: &Ctx) -> Size {
        if let Some(v) = self.viewport {
            return v;
        }
        let s = &ewe::theme::tokens().size;
        let mut h = ctx.size.height;
        if self.presenting {
            // the window's header is hidden while presenting: the whole screen
            h += s.bar_height;
        } else {
            h -= toolbar::height(false);
            if self.find.open {
                h -= s.control_sm + 2.0 * s.space_xs + 1.0;
            }
        }
        Size::new((ctx.size.width - self.side_width(ctx)).max(1.0), h.max(1.0))
    }

    /// A page's box at a scale, turned (logical px).
    fn page_box(&self, page: usize, scale: f32) -> Size {
        let (w, h) = self
            .info
            .as_ref()
            .and_then(|i| i.sizes.get(page).copied())
            .unwrap_or((612.0, 792.0));
        let (w, h) = (w * PX * scale, h * PX * scale);
        if self.rotation % 180 == 90 {
            Size::new(h, w)
        } else {
            Size::new(w, h)
        }
    }

    /// The scale the zoom means for this stage (pdf.js' `currentScaleValue`).
    pub fn scale(&self, ctx: &Ctx) -> f32 {
        let stage = self.stage(ctx);
        let b = self.page_box(self.page, 1.0);
        let per_row = if self.mode == Mode::Two { 2.0 } else { 1.0 };
        // pdf.js: no padding in presentation mode (`noPadding`)
        let (h_pad, v_pad) = if self.presenting {
            (0.0, 0.0)
        } else {
            (H_PAD, V_PAD)
        };
        let width = ((stage.width - h_pad * per_row) / (b.width * per_row)).max(0.05);
        let height = ((stage.height - v_pad) / b.height).max(0.05);
        match self.zoom {
            Zoom::PageWidth => width,
            Zoom::PageFit => width.min(height),
            Zoom::Auto => width.min(1.25),
            Zoom::Factor(f) => f,
        }
    }

    /// The strip's rows at `scale`.
    pub fn rows(&self, scale: f32) -> Vec<StripRow> {
        let gap = ewe::theme::tokens().size.space_md;
        let n = self.pages();
        let groups: Vec<Vec<usize>> = match self.mode {
            Mode::Single => vec![vec![self.page.min(n.saturating_sub(1))]],
            Mode::Two => (0..n)
                .collect::<Vec<_>>()
                .chunks(2)
                .map(<[usize]>::to_vec)
                .collect(),
            Mode::Continuous => (0..n).map(|p| vec![p]).collect(),
        };
        let margin = if self.presenting { 0.0 } else { gap };
        let mut y = margin;
        let mut rows = Vec::with_capacity(groups.len());
        for pages in groups {
            let boxes: Vec<Size> = pages.iter().map(|p| self.page_box(*p, scale)).collect();
            let h = boxes.iter().map(|b| b.height).fold(0.0, f32::max);
            // a spread's pages touch (pdf.js `.spread`)
            let w = boxes.iter().map(|b| b.width).sum::<f32>();
            rows.push(StripRow { pages, y, h, w });
            y += h + margin;
        }
        rows
    }

    /// The rows in view (± one screen).
    fn visible(&self, rows: &[StripRow], ctx: &Ctx) -> Vec<usize> {
        let h = self.stage(ctx).height;
        let (top, bottom) = (self.offset.1 - h, self.offset.1 + 2.0 * h);
        rows.iter()
            .enumerate()
            .filter(|(_, r)| r.y + r.h >= top && r.y <= bottom)
            .map(|(i, _)| i)
            .collect()
    }

    fn page_key(&self, page: usize, scale: f32, ctx: &Ctx) -> Key {
        (
            (scale * PX * ctx.scale * 100.0).round() as u32,
            page,
            self.rotation,
            self.night,
        )
            .into_key()
    }

    /// Ask the workers for what is in view: pages, thumbnails, text and links.
    fn request(&mut self, ctx: &Ctx) -> Task<Msg> {
        let Some(engine) = &self.engine else {
            return Task::none();
        };
        if !matches!(self.status, Status::Ready) {
            return Task::none();
        }
        let scale = self.scale(ctx);
        let rows = self.rows(scale);
        let mut wanted = Vec::new();
        let mut tasks = Vec::new();
        let mut pages = Vec::new();
        for i in self.visible(&rows, ctx) {
            for &p in &rows[i].pages {
                pages.push(p);
                let key = self.page_key(p, scale, ctx);
                wanted.push(key);
                if !self.cache.contains_key(&key) && self.pending.insert(key) {
                    tasks.push(
                        engine
                            .draw(key)
                            .map(move |px| Msg::Drawn(key, px.map(Arc::new))),
                    );
                }
            }
        }
        if self.side == Side::Thumbs && !self.presenting {
            let s100 = (THUMB_W / 612.0 * ctx.scale * 100.0).round() as u32;
            for p in self.thumbs_in_view() {
                let (w, _) = self
                    .info
                    .as_ref()
                    .and_then(|i| i.sizes.get(p).copied())
                    .unwrap_or((612.0, 792.0));
                let key = (
                    p,
                    (THUMB_W / w * ctx.scale * 100.0).round() as u32,
                    0,
                    false,
                );
                let _ = s100;
                wanted.push(key);
                if !self.thumbs.contains_key(&p) && self.thumbs_pending.insert(p) {
                    tasks.push(
                        engine
                            .draw(key)
                            .map(move |px| Msg::Thumb(p, px.map(Arc::new))),
                    );
                }
            }
        }
        for p in pages {
            if !self.texts.contains_key(&p) && self.texts_pending.insert(p) {
                tasks.push(engine.page(p).map(move |d| Msg::PageData(p, d)));
            }
        }
        engine.want(
            wanted
                .iter()
                .copied()
                .chain(self.pending.iter().copied().filter(|k| wanted.contains(k))),
        );
        Task::batch(tasks)
    }

    /// Thumbnails in the sidebar's view (± a screen).
    fn thumbs_in_view(&self) -> std::ops::Range<usize> {
        let s = &ewe::theme::tokens().size;
        let item = THUMB_W * 1.414 + s.space_xs * 2.0 + s.font_xs * 1.5 + s.space_s;
        let (off, h) = self.thumb_scroll;
        let h = if h <= 0.0 { 900.0 } else { h };
        let first = ((off - h).max(0.0) / item) as usize;
        let last = (((off + 2.0 * h) / item) as usize + 1).min(self.pages());
        first.min(last)..last
    }

    /// Keep the cache under its budget: least recently drawn first, never what is in view.
    fn trim(&mut self, keep: &HashSet<Key>) {
        let mut total: usize = self.cache.values().map(|c| c.bytes).sum();
        if total <= CACHE_BYTES {
            return;
        }
        let mut old: Vec<(u64, Key)> = self
            .cache
            .iter()
            .filter(|(k, _)| !keep.contains(k))
            .map(|(k, c)| (c.drawn, *k))
            .collect();
        old.sort();
        for (_, k) in old {
            if total <= CACHE_BYTES {
                break;
            }
            if let Some(c) = self.cache.remove(&k) {
                total -= c.bytes;
            }
        }
    }

    fn remember(&self, out: &mut Vec<Out>) {
        if !matches!(self.status, Status::Ready) || self.presenting {
            return;
        }
        out.push(Out::Remember(
            self.path.clone(),
            Position {
                page: Some(self.page as u32 + 1),
                zoom: self.zoom.saved(),
                mode: Some(self.mode.name().into()),
                rotation: Some(self.rotation),
                ..Default::default()
            },
        ));
    }

    /// Scroll so that `page` (and the point `top` points down it) is at the top.
    fn go(&mut self, page: usize, top: Option<f32>, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        let n = self.pages();
        if n == 0 {
            return Task::none();
        }
        let page = page.min(n - 1);
        self.page = page;
        self.page_text = (page + 1).to_string();
        let scale = self.scale(ctx);
        let rows = self.rows(scale);
        // pdf.js' scrollIntoView: a page's top (a link's spot on it) flush with
        // the stage's top — the first page, with no spot, at the very top (where
        // 0.8.1 left a continuous document it opened), except in single-page mode
        // and at page fit, where its shots have the first page flush too
        let row_y = rows
            .iter()
            .find(|r| r.pages.contains(&page))
            .map_or(0.0, |r| r.y);
        let y = match top {
            None if page == 0 && self.zoom != Zoom::PageFit && self.mode != Mode::Single => 0.0,
            None => row_y,
            Some(t) => row_y + t * PX * scale,
        };
        self.offset.1 = y.max(0.0);
        self.remember(out);
        Task::batch([
            ewe::iced::widget::operation::scroll_to(
                strip_id(),
                AbsoluteOffset {
                    x: self.offset.0,
                    y: self.offset.1,
                },
            ),
            self.request(ctx),
        ])
    }

    fn relayout(&mut self, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        // keep the page in view through a zoom, a turn or a new mode
        let page = self.page;
        self.go(page, None, ctx, out)
    }

    fn settings(
        &self,
        ctx: &Ctx,
        out: &mut Vec<Out>,
        f: impl FnOnce(&mut crate::settings::Settings),
    ) {
        let mut s = ctx.settings.clone();
        f(&mut s);
        out.push(Out::Settings(s));
    }

    fn find_go(&mut self, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        let Some((page, rects)) = self.find.hits.get(self.find.current).cloned() else {
            return Task::none();
        };
        // pdf.js' scrollMatchIntoView: the hit's top MATCH_TOP px under the stage's
        // top (`go` puts the page's top at the stage's top)
        let px = PX * self.scale(ctx);
        let top = rects.first().map(|r| r.y0 - MATCH_TOP / px);
        self.go(page, top, ctx, out)
    }

    pub fn update(&mut self, msg: Msg, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        match msg {
            Msg::Opened(r) if r.is_ok() => {
                let Ok(info) = *r else { return Task::none() };
                if let Some(t) = &info.meta.title {
                    out.push(Out::Title(t.clone()));
                }
                self.info = Some(info);
                self.status = Status::Ready;
                out.push(Out::Recent(
                    self.path.clone(),
                    Some("application/pdf".into()),
                ));
                let saved = ctx.memory.position(&self.path).cloned().unwrap_or_default();
                self.mode = Mode::parse(
                    flags::value(&self.flags, "mode")
                        .or(saved.mode.as_deref())
                        .unwrap_or("continuous"),
                );
                self.zoom = flags::value(&self.flags, "zoom")
                    .and_then(Zoom::parse)
                    .or_else(|| saved.zoom.as_deref().and_then(Zoom::parse))
                    .unwrap_or(Zoom::PageWidth);
                if let Some(r) = saved.rotation.filter(|r| r % 90 == 0) {
                    self.rotation = r % 360;
                }
                let wanted = flags::number(&self.flags, "page")
                    .map(|n| n as u32)
                    .or(saved.page)
                    .unwrap_or(1);
                let page = (wanted.max(1) as usize - 1).min(self.pages().saturating_sub(1));
                let mut tasks = vec![self.go(page, None, ctx, out)];
                if let Some(e) = &self.engine {
                    tasks.push(e.fields().map(|f| Msg::Form(forms::Msg::Loaded(f))));
                }
                if let Some(q) = flags::value(&self.flags, "find")
                    .filter(|q| !q.is_empty())
                    .map(str::to_string)
                {
                    self.find.open = true;
                    tasks.push(self.update(Msg::FindInput(q), ctx, out));
                }
                if flags::has(&self.flags, "present") {
                    tasks.push(self.update(Msg::Present(true), ctx, out));
                }
                Task::batch(tasks)
            }
            Msg::Opened(r) => {
                let Err(e) = *r else { return Task::none() };
                self.engine = None;
                if matches!(e, OpenError::NeedsPassword | OpenError::WrongPassword) {
                    // locked: ask (again), the stage stays empty behind the dialog
                    self.unlock = Some(Unlock {
                        text: Secret::default(),
                        wrong: e == OpenError::WrongPassword,
                    });
                    return ewe::focus::to(password::field_id());
                }
                self.status = Status::Failed(match e {
                    OpenError::NeedsPassword | OpenError::WrongPassword => {
                        "This PDF needs a password.".into()
                    }
                    OpenError::Failed(m) if m.contains("PDF") || m.is_empty() => {
                        "This file is not a PDF that can be read.".into()
                    }
                    other => other.to_string(),
                });
                self.engine = None;
                Task::none()
            }
            Msg::Size(b) => {
                self.bytes = b;
                Task::none()
            }
            Msg::Drawn(key, px) => {
                self.pending.remove(&key);
                if let Some(px) = px {
                    let px = Arc::try_unwrap(px).unwrap_or_else(|a| (*a).clone());
                    self.tick += 1;
                    let bytes = px.rgba.len();
                    self.cache.insert(
                        key,
                        Cached {
                            handle: Handle::from_rgba(px.width, px.height, px.rgba),
                            bytes,
                            drawn: self.tick,
                        },
                    );
                    if !self.drawn_first {
                        self.drawn_first = true;
                        ewe_app_core::trace::mark("ready");
                    }
                    let scale = self.scale(ctx);
                    let rows = self.rows(scale);
                    let keep: HashSet<Key> = self
                        .visible(&rows, ctx)
                        .into_iter()
                        .flat_map(|i| rows[i].pages.clone())
                        .map(|p| self.page_key(p, scale, ctx))
                        .collect();
                    self.trim(&keep);
                }
                Task::none()
            }
            Msg::Thumb(page, px) => {
                self.thumbs_pending.remove(&page);
                if let Some(px) = px {
                    let px = Arc::try_unwrap(px).unwrap_or_else(|a| (*a).clone());
                    self.tick += 1;
                    let bytes = px.rgba.len();
                    self.thumbs.insert(
                        page,
                        Cached {
                            handle: Handle::from_rgba(px.width, px.height, px.rgba),
                            bytes,
                            drawn: self.tick,
                        },
                    );
                    let total: usize = self.thumbs.values().map(|c| c.bytes).sum();
                    if total > THUMB_BYTES {
                        let view = self.thumbs_in_view();
                        let mut old: Vec<(u64, usize)> = self
                            .thumbs
                            .iter()
                            .filter(|(p, _)| !view.contains(p))
                            .map(|(p, c)| (c.drawn, *p))
                            .collect();
                        old.sort();
                        for (_, p) in old.into_iter().take(self.thumbs.len() / 3) {
                            self.thumbs.remove(&p);
                        }
                    }
                }
                Task::none()
            }
            Msg::PageData(p, d) => {
                self.texts_pending.remove(&p);
                if let Some(d) = d {
                    self.texts.insert(p, d);
                    if self.texts.len() > 24 {
                        let near = self.page;
                        let far: Vec<usize> = self
                            .texts
                            .keys()
                            .copied()
                            .filter(|k| k.abs_diff(near) > 8)
                            .collect();
                        for k in far {
                            self.texts.remove(&k);
                        }
                    }
                }
                Task::none()
            }
            Msg::Scrolled(v) => {
                let o = v.absolute_offset();
                self.offset = (o.x, o.y);
                self.viewport = Some(Size::new(v.bounds().width, v.bounds().height));
                if self.mode != Mode::Single {
                    let scale = self.scale(ctx);
                    let rows = self.rows(scale);
                    let probe = o.y + v.bounds().height * 0.3;
                    if let Some(r) = rows.iter().find(|r| r.y + r.h >= probe).or(rows.last()) {
                        let first = r.pages[0];
                        if first != self.page {
                            self.page = first;
                            self.page_text = (first + 1).to_string();
                            self.remember(out);
                        }
                    }
                }
                self.request(ctx)
            }
            Msg::ThumbsScrolled(v) => {
                self.thumb_scroll = (v.absolute_offset().y, v.bounds().height);
                self.request(ctx)
            }
            Msg::Resized => {
                self.viewport = None;
                self.request(ctx)
            }
            Msg::Go(p, top) => self.go(p, top, ctx, out),
            Msg::Step(d) => {
                let step = if self.mode == Mode::Two { 2 } else { 1 };
                let next =
                    (self.page as i64 + d as i64 * step).clamp(0, self.pages() as i64 - 1) as usize;
                self.go(next, None, ctx, out)
            }
            Msg::PageInput(t) => {
                self.page_text = t.chars().filter(char::is_ascii_digit).collect();
                Task::none()
            }
            Msg::PageSubmit => match self.page_text.parse::<usize>() {
                Ok(n) if n >= 1 => self.go(n - 1, None, ctx, out),
                _ => {
                    self.page_text = (self.page + 1).to_string();
                    Task::none()
                }
            },
            Msg::Zoom(z) => {
                self.zoom = z;
                self.viewport = None;
                self.relayout(ctx, out)
            }
            Msg::ZoomBy(d) => {
                let next = format::zoom_step(self.scale(ctx), d);
                self.update(Msg::Zoom(Zoom::Factor(next)), ctx, out)
            }
            Msg::Mode(m) => {
                self.mode = m;
                self.relayout(ctx, out)
            }
            Msg::Rotate(d) => {
                self.rotation = (self.rotation as i32 + d).rem_euclid(360) as u32;
                self.relayout(ctx, out)
            }
            Msg::Side(s) => {
                self.side = if self.side == s { Side::None } else { s };
                self.viewport = None;
                let name = match self.side {
                    Side::None => "none",
                    Side::Thumbs => "thumbs",
                    Side::Outline => "outline",
                };
                self.settings(ctx, out, |st| st.pdf_side = name.into());
                self.request(ctx)
            }
            Msg::SideToggle => {
                let s = if self.side == Side::None {
                    Side::Thumbs
                } else {
                    self.side
                };
                self.update(Msg::Side(s), ctx, out)
            }
            Msg::OutlineToggle(path) => {
                if !self.open_items.remove(&path) {
                    self.open_items.insert(path);
                }
                Task::none()
            }
            Msg::FindOpen => {
                self.find.open = true;
                self.viewport = None;
                ewe::focus::to(find_id())
            }
            Msg::FindClose => {
                self.find = Find {
                    seq: self.find.seq + 1,
                    ..Find::default()
                };
                self.viewport = None;
                Task::none()
            }
            Msg::FindInput(q) => {
                self.find.query = q.clone();
                self.find.seq += 1;
                self.find.hits.clear();
                self.find.searched = false;
                let seq = self.find.seq;
                let focus = ewe::focus::to(find_id());
                match &self.engine {
                    Some(e) if !q.trim().is_empty() => {
                        Task::batch([focus, e.find(q).map(move |h| Msg::Found(seq, h))])
                    }
                    _ => focus,
                }
            }
            Msg::Found(seq, hits) if seq == self.find.seq => {
                self.find.hits = hits.map(|h| h.hits).unwrap_or_default();
                self.find.searched = true;
                // the first hit at or after the page in view
                self.find.current = self
                    .find
                    .hits
                    .iter()
                    .position(|(p, _)| *p >= self.page)
                    .unwrap_or(0);
                self.find_go(ctx, out)
            }
            Msg::Found(..) => Task::none(),
            Msg::FindNext(back) => {
                let n = self.find.hits.len();
                if n == 0 {
                    return Task::none();
                }
                self.find.current = if back {
                    (self.find.current + n - 1) % n
                } else {
                    (self.find.current + 1) % n
                };
                self.find_go(ctx, out)
            }
            Msg::Select(page, ch, extend) => {
                self.selection = match (self.selection, extend) {
                    (Some((a, _)), true) => Some((a, (page, ch))),
                    _ => Some(((page, ch), (page, ch))),
                };
                Task::none()
            }
            Msg::Copy => match (&self.engine, self.selection) {
                (Some(e), Some((a, b))) if a != b => {
                    let (from, to) = if a <= b { (a, b) } else { (b, a) };
                    e.copy(from, to).map(Msg::Copied)
                }
                _ => Task::none(),
            },
            Msg::Copied(Some(t)) if !t.is_empty() => ewe::iced::clipboard::write(t),
            Msg::Copied(_) => Task::none(),
            Msg::Link(Target::Page(p, top)) => self.go(p, top, ctx, out),
            Msg::Link(Target::Uri(u)) => {
                if ewe_viewer_core::files::is_external(&u) {
                    crate::work::blocking(move || ewe_viewer_core::files::open_external(&u)).map(
                        |r| {
                            Msg::Saved(
                                r.map(|_| String::new())
                                    .map_err(|_| "Could not open the link".to_string()),
                            )
                        },
                    )
                } else {
                    Task::none()
                }
            }
            Msg::Night => {
                self.night = !self.night;
                let n = self.night;
                self.settings(ctx, out, |s| s.pdf_night = n);
                self.request(ctx)
            }
            Msg::Present(on) => {
                if on == self.presenting {
                    return Task::none();
                }
                self.presenting = on;
                self.viewport = None;
                let mode = if on {
                    self.before_present = Some((self.mode, self.zoom));
                    self.mode = Mode::Single;
                    self.zoom = Zoom::PageFit;
                    window::Mode::Fullscreen
                } else {
                    if let Some((m, z)) = self.before_present.take() {
                        self.mode = m;
                        self.zoom = z;
                    }
                    window::Mode::Windowed
                };
                Task::batch([
                    window::latest().and_then(move |id| window::set_mode(id, mode)),
                    self.relayout(ctx, out),
                ])
            }
            Msg::Props(on) => {
                self.props = on;
                Task::none()
            }
            Msg::SaveCopy => {
                let stem = self
                    .path
                    .file_stem()
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let mut req = ewe::dialog::SaveRequest::new("Save a copy");
                req.current_name = Some(format!("{stem} (copy).pdf"));
                req.current_folder = self.path.parent().map(PathBuf::from);
                req.filters = vec![ewe::dialog::FileFilter::new("PDF").glob("*.pdf")];
                ewe::dialog::save_file(req).map(Msg::SaveTo)
            }
            Msg::SaveTo(Some(to)) => {
                let name = to
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                if self.form.dirty {
                    // the document with its fields as filled, written by poppler
                    let Some(e) = &self.engine else {
                        return Task::none();
                    };
                    if self.saving {
                        return Task::none();
                    }
                    self.saving = true;
                    return e.save_as(self.form.changes(), to).map(move |r| {
                        Msg::Saved(match r {
                            Some(Ok(())) => Ok(name.clone()),
                            Some(Err(e)) => Err(format!("Could not save: {e}")),
                            None => Err("Could not save: the PDF was closed".into()),
                        })
                    });
                }
                let from = self.path.clone();
                crate::work::blocking(move || {
                    // a copy onto the file itself would empty it
                    let same = matches!(
                        (std::fs::canonicalize(&from), std::fs::canonicalize(&to)),
                        (Ok(a), Ok(b)) if a == b
                    );
                    if same {
                        return Ok(name);
                    }
                    std::fs::copy(&from, &to)
                        .map(|_| name)
                        .map_err(|e| format!("Could not save: {e}"))
                })
                .map(Msg::Saved)
            }
            Msg::SaveTo(None) => Task::none(),
            Msg::Saved(Ok(name)) => {
                if !name.is_empty() {
                    if self.saving {
                        // `resetModified`: the fields are in the copy now
                        self.form.dirty = false;
                    }
                    out.push(Out::Toast(format!("Saved {name}"), false));
                }
                self.saving = false;
                Task::none()
            }
            Msg::Saved(Err(e)) => {
                self.saving = false;
                out.push(Out::Toast(e, true));
                Task::none()
            }
            Msg::Form(forms::Msg::Loaded(fields)) => {
                let fills = flags::fills(&self.flags);
                self.form.load(fields.unwrap_or_default(), &fills);
                Task::none()
            }
            Msg::Form(m) => {
                self.form.update(m);
                Task::none()
            }
            Msg::PasswordInput(secret) => {
                if let Some(u) = &mut self.unlock {
                    u.text = secret;
                }
                Task::none()
            }
            Msg::Unlock => {
                let Some(u) = self.unlock.take() else {
                    return Task::none();
                };
                // the workers open their documents with it and let it go
                let (engine, task) = Engine::open(self.path.clone(), Some(u.text));
                self.engine = Some(engine);
                task.map(|r| Msg::Opened(Box::new(r)))
            }
            Msg::CancelUnlock => {
                self.unlock = None;
                self.status = Status::Failed("This PDF needs a password.".into());
                out.push(Out::Close);
                Task::none()
            }
            Msg::Print => {
                if self.printing || !matches!(self.status, Status::Ready) {
                    return Task::none();
                }
                if print::refused() {
                    out.push(Out::Toast(print::REFUSED.into(), true));
                    return Task::none();
                }
                let Some(e) = &self.engine else {
                    return Task::none();
                };
                self.printing = true;
                if self.form.dirty {
                    // the printer gets the fields: a private copy, removed after
                    return e.save_private(self.form.changes()).map(|r| {
                        Msg::Printable(match r {
                            Some(Ok(copy)) => Ok(Arc::new(copy)),
                            Some(Err(e)) => Err(e),
                            None => Err("the PDF was closed".into()),
                        })
                    });
                }
                let (title, path) = (self.print_title(), self.path.clone());
                Task::future(print::print(title, path, None)).map(Msg::Printed)
            }
            Msg::Printable(Ok(copy)) => {
                let (title, path) = (self.print_title(), copy.path().to_path_buf());
                Task::future(async move {
                    let r = print::print(title, path, None).await;
                    // the copy goes when the printer has it (or not)
                    drop(copy);
                    r
                })
                .map(Msg::Printed)
            }
            Msg::Printable(Err(e)) => self.update(Msg::Printed(Err(e)), ctx, out),
            Msg::Printed(r) => {
                self.printing = false;
                if let Err(e) = r {
                    out.push(Out::Toast(format!("Could not print: {e}"), true));
                }
                Task::none()
            }
            Msg::Wheel(delta) => {
                if self.mode != Mode::Single && !self.presenting {
                    return Task::none();
                }
                match self.wheel.step(delta, std::time::Instant::now()) {
                    0 => Task::none(),
                    d => self.update(Msg::Step(d), ctx, out),
                }
            }
            Msg::Ctrl(on) => {
                self.ctrl = on;
                Task::none()
            }
            Msg::ZoomWheel(delta) => {
                // wheelStepper({ threshold: 50 }): up zooms in, down zooms out
                match self.zoom_wheel.step(delta, std::time::Instant::now()) {
                    0 => Task::none(),
                    d => self.update(Msg::ZoomBy(-d), ctx, out),
                }
            }
            Msg::SendTo(phone) => {
                out.push(Out::SendTo(phone, self.path.clone()));
                Task::none()
            }
            Msg::AskPhones => {
                out.push(Out::AskPhones);
                Task::none()
            }
        }
    }

    /// The print job's name: the document's title, else the file's name.
    fn print_title(&self) -> String {
        self.info
            .as_ref()
            .and_then(|i| i.meta.title.clone())
            .or_else(|| {
                self.path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
            })
            .unwrap_or_default()
    }

    /// Whether a field was filled ("Save a copy with the filled fields…").
    pub fn dirty(&self) -> bool {
        self.form.dirty
    }

    pub fn key(&mut self, p: &Press, ctx: &Ctx, out: &mut Vec<Out>) -> Option<Task<Msg>> {
        if self.props || self.unlock.is_some() {
            return None;
        }
        if p.named(Named::Escape) {
            let msg = if self.presenting {
                Msg::Present(false)
            } else if self.find.open {
                Msg::FindClose
            } else {
                return None;
            };
            return Some(self.update(msg, ctx, out));
        }
        if self.find.open && p.named(Named::Enter) && p.captured {
            return Some(self.update(Msg::FindNext(p.mods.shift()), ctx, out));
        }
        if p.ctrl() && !p.mods.alt() {
            let msg = match () {
                _ if p.is('f') => Msg::FindOpen,
                _ if p.is('=') || p.is('+') => Msg::ZoomBy(1),
                _ if p.is('-') => Msg::ZoomBy(-1),
                _ if p.is('0') => Msg::Zoom(Zoom::PageWidth),
                _ if p.is('s') => Msg::SaveCopy,
                _ if p.is('p') => Msg::Print,
                // a field being typed in copies its own words
                _ if p.is('c') && !p.captured => Msg::Copy,
                _ if p.is('g') && self.find.open => Msg::FindNext(p.mods.shift()),
                _ => return None,
            };
            return Some(self.update(msg, ctx, out));
        }
        if p.captured {
            return None;
        }
        let paged = self.mode != Mode::Continuous || self.presenting;
        let msg = match () {
            _ if p.named(Named::F11) || p.named(Named::F5) => Msg::Present(!self.presenting),
            _ if p.is('j') || p.is('n') || p.named(Named::ArrowRight) => Msg::Step(1),
            _ if p.is('k') || p.is('p') || p.named(Named::ArrowLeft) => Msg::Step(-1),
            _ if p.named(Named::Space) => Msg::Step(if p.mods.shift() { -1 } else { 1 }),
            _ if paged && p.named(Named::PageDown) => Msg::Step(1),
            _ if paged && p.named(Named::PageUp) => Msg::Step(-1),
            _ if paged && p.named(Named::ArrowDown) => Msg::Step(1),
            _ if paged && p.named(Named::ArrowUp) => Msg::Step(-1),
            _ if p.named(Named::Home) => Msg::Go(0, None),
            _ if p.named(Named::End) => Msg::Go(self.pages().saturating_sub(1), None),
            _ if p.is('g') => return Some(ewe::focus::to(page_field_id())),
            _ if p.is('+') || p.is('=') => Msg::ZoomBy(1),
            _ if p.is('-') => Msg::ZoomBy(-1),
            _ if p.is('r') => Msg::Rotate(if p.mods.shift() { -90 } else { 90 }),
            _ if p.is('i') => Msg::Night,
            _ if p.is('w') => Msg::Zoom(Zoom::PageWidth),
            _ if p.is('f') => Msg::Zoom(Zoom::PageFit),
            _ if p.is('t') => Msg::Side(Side::Thumbs),
            _ if p.is('o') => Msg::Side(Side::Outline),
            _ if p.is('/') => Msg::FindOpen,
            _ => return None,
        };
        Some(self.update(msg, ctx, out))
    }

    pub fn subscription(&self, active: bool) -> Subscription<Msg> {
        if !active {
            return Subscription::none();
        }
        // whether Ctrl is held (Ctrl+wheel zooms); a window that loses the
        // keyboard never hears Ctrl go up, so that lets go of it too
        ewe::iced::event::listen_with(|e, _, _| match e {
            ewe::iced::Event::Keyboard(ewe::iced::keyboard::Event::ModifiersChanged(m)) => {
                Some(Msg::Ctrl(m.control()))
            }
            ewe::iced::Event::Window(window::Event::Unfocused) => Some(Msg::Ctrl(false)),
            _ => None,
        })
    }

    pub fn view(&self, ctx: Ctx) -> Element<'_, Msg> {
        let t = ewe::theme::tokens();
        let s = &t.size;
        let stage: Element<'_, Msg> = match &self.status {
            // a locked PDF: nothing behind the password dialog
            Status::Loading if self.unlock.is_some() => space().into(),
            Status::Loading => container(
                container(indeterminate().label("Loading"))
                    .width(s.panel_sm.min(ctx.size.width * 0.6)),
            )
            .center_x(Length::Fill)
            .padding(Padding {
                top: ctx.size.height * 0.4,
                ..Padding::ZERO
            })
            .into(),
            Status::Failed(e) => container(
                empty_state("circle-alert", "Could not open this PDF").description(e.clone()),
            )
            .center(Length::Fill)
            .into(),
            Status::Ready => self.strip(&ctx),
        };
        let stage = container(stage)
            .class(style::stage(self.presenting, self.night))
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true);
        let body: Element<'_, Msg> = if self.side != Side::None && !self.presenting {
            row![self.sidebar(&ctx), vertical_divider(), stage].into()
        } else {
            stage.into()
        };
        let page: Element<'_, Msg> = if self.presenting {
            let hint = container(
                text(format!("{} / {} · Esc leaves", self.page + 1, self.pages())).size(s.font_xs),
            )
            .class(style::present_hint())
            .padding(Padding {
                top: s.space_xxs,
                bottom: s.space_xxs,
                left: s.space_s,
                right: s.space_s,
            });
            stack![
                body,
                container(hint)
                    .align_right(Length::Fill)
                    .align_bottom(Length::Fill)
                    .padding(s.space_md)
            ]
            .into()
        } else {
            let mut c = column![self.bar(&ctx)];
            if self.find.open {
                c = c.push(self.findbar(&ctx));
            }
            c.push(body).into()
        };
        let dialog = match &self.unlock {
            Some(u) => Some(password::dialog_view(
                u,
                Msg::PasswordInput,
                Msg::Unlock,
                Msg::CancelUnlock,
            )),
            None => self.props.then(|| self.properties()),
        };
        modal(page, dialog)
    }

    fn bar(&self, ctx: &Ctx) -> Element<'_, Msg> {
        let w = ctx.size.width;
        let tier = if w < MENU_BELOW {
            2
        } else if w < ICONS_BELOW {
            1
        } else {
            0
        };
        let tight = w < TIGHT_BELOW;
        let tiny = w < TINY_BELOW;
        let s = &ewe::theme::tokens().size;
        let n = self.pages();
        let scale = self.scale(ctx);
        let mut bar = toolbar::tools().push(
            icon_button(
                "panel-left",
                if self.side == Side::None {
                    "Show the sidebar (T)"
                } else {
                    "Hide the sidebar"
                },
            )
            .selected(self.side != Side::None)
            .on_press(Msg::SideToggle),
        );
        if !tiny {
            bar = bar.push(toolbar::split()).push(
                icon_button("chevron-up", "Previous page (K)")
                    .on_press_maybe((self.page > 0).then_some(Msg::Step(-1))),
            );
        }
        let field = container(
            text_field("", &self.page_text)
                .size(ControlSize::Sm)
                .id(page_field_id())
                .on_input(Msg::PageInput)
                .on_submit(Msg::PageSubmit),
        )
        .width(3.0 * s.space_md);
        let mut pagebox = row![field].spacing(s.space_xs).align_y(Alignment::Center);
        if !tight {
            pagebox = pagebox.push(
                text(format!("of {n}"))
                    .size(s.font_s)
                    .class(ewe::theme::Text::Muted),
            );
        }
        bar = bar.push(pagebox);
        if !tiny {
            bar = bar
                .push(
                    icon_button("chevron-down", "Next page (J)")
                        .on_press_maybe((self.page + 1 < n).then_some(Msg::Step(1))),
                )
                .push(toolbar::split());
        }
        if !tight {
            bar = bar.push(icon_button("zoom-out", "Zoom out (−)").on_press(Msg::ZoomBy(-1)));
        }
        let label = match (tier, self.zoom) {
            (0, Zoom::PageWidth) => format!("Fit width · {}", format::percent(scale)),
            (0, Zoom::PageFit) => format!("Fit page · {}", format::percent(scale)),
            _ => format::percent(scale),
        };
        bar = bar.push(menu_button(
            button(label)
                .ghost()
                .size(ControlSize::Sm)
                .trailing_icon("chevron-down"),
            self.zoom_menu(scale),
        ));
        if !tight {
            bar = bar.push(icon_button("zoom-in", "Zoom in (+)").on_press(Msg::ZoomBy(1)));
        }
        if tier < 2 {
            bar = bar.push(toolbar::split());
        }
        match tier {
            0 => {
                bar = bar.push(
                    segmented(
                        [Mode::Continuous, Mode::Single, Mode::Two]
                            .map(|m| Segment::new(m, m.label())),
                        self.mode,
                    )
                    .size(ControlSize::Sm)
                    .on_change(Msg::Mode),
                )
            }
            1 => {
                bar = bar.push(menu_button(
                    icon_button(self.mode.icon(), "Pages"),
                    self.mode_menu(),
                ))
            }
            _ => {}
        }
        bar = bar.push(space().width(Length::Fill));
        if self.form.dirty {
            // filled fields: Save a copy is the thing to do
            bar = bar.push(if tier == 0 {
                Element::from(
                    button("Save a copy")
                        .primary()
                        .icon("save")
                        .size(ControlSize::Sm)
                        .on_press(Msg::SaveCopy),
                )
            } else {
                icon_button("save", "Save a copy (Ctrl+S)")
                    .on_press(Msg::SaveCopy)
                    .into()
            });
        }
        if tier < 2 {
            bar = bar.push(
                icon_button("search", "Find (Ctrl+F)")
                    .selected(self.find.open)
                    .on_press(if self.find.open {
                        Msg::FindClose
                    } else {
                        Msg::FindOpen
                    }),
            );
        }
        if !tight {
            bar = bar.push(
                icon_button(
                    if self.night { "sun" } else { "moon" },
                    if self.night {
                        "Normal colours (I)"
                    } else {
                        "Night mode (I)"
                    },
                )
                .selected(self.night)
                .on_press(Msg::Night),
            );
        }
        bar = bar.push(
            mouse_area(menu_button(
                icon_button("ellipsis", "More"),
                self.more_menu(tier, tight, ctx.phones),
            ))
            .on_enter(Msg::AskPhones),
        );
        toolbar::tools_bar(bar.width(Length::Fill))
    }

    fn zoom_menu(&self, scale: f32) -> ewe::widget::Menu<'_, Msg> {
        let fits = [
            ("Fit width", Zoom::PageWidth),
            ("Fit page", Zoom::PageFit),
            ("Actual size", Zoom::Factor(1.0)),
        ];
        let m = fits.into_iter().fold(menu(), |m, (label, z)| {
            m.item(
                menu_item(label)
                    .checked(self.zoom == z)
                    .on_press(Msg::Zoom(z)),
            )
        });
        [50, 75, 100, 125, 150, 200, 300, 400]
            .into_iter()
            .fold(m.divider(), |m, p| {
                m.item(
                    menu_item(format!("{p}%"))
                        .checked((scale * 100.0).round() as i32 == p)
                        .on_press(Msg::Zoom(Zoom::Factor(p as f32 / 100.0))),
                )
            })
    }

    fn mode_menu(&self) -> ewe::widget::Menu<'_, Msg> {
        [Mode::Continuous, Mode::Single, Mode::Two]
            .into_iter()
            .fold(menu(), |m, mode| {
                m.item(
                    menu_item(mode.label())
                        .checked(self.mode == mode)
                        .on_press(Msg::Mode(mode)),
                )
            })
    }

    fn more_menu(&self, tier: u8, tight: bool, phones: &[Phone]) -> ewe::widget::Menu<'_, Msg> {
        let mut m = menu();
        if tier == 2 {
            m = m
                .item(
                    menu_item("Find")
                        .icon("search")
                        .shortcut(["Ctrl", "F"])
                        .on_press(Msg::FindOpen),
                )
                .item(
                    menu_item("Pages")
                        .icon(self.mode.icon())
                        .submenu(self.mode_menu()),
                );
            if tight {
                m = m.item(
                    menu_item(if self.night {
                        "Normal colours"
                    } else {
                        "Night mode"
                    })
                    .icon(if self.night { "sun" } else { "moon" })
                    .shortcut(["I"])
                    .on_press(Msg::Night),
                );
            }
            m = m.divider();
        }
        let m = m
            .item(
                menu_item("Presentation")
                    .icon("presentation")
                    .shortcut(["F11"])
                    .on_press(Msg::Present(true)),
            )
            .item(
                menu_item("Print…")
                    .icon("printer")
                    .shortcut(["Ctrl", "P"])
                    .on_press(Msg::Print),
            )
            .item(
                menu_item(if self.form.dirty {
                    "Save a copy with the filled fields…"
                } else {
                    "Save a copy…"
                })
                .icon("save")
                .shortcut(["Ctrl", "S"])
                .on_press(Msg::SaveCopy),
            );
        super::send_items(m, phones, Some(&self.path), Msg::SendTo)
            .divider()
            .item(
                menu_item("Rotate left")
                    .icon("rotate-ccw")
                    .shortcut(["Shift", "R"])
                    .on_press(Msg::Rotate(-90)),
            )
            .item(
                menu_item("Rotate right")
                    .icon("rotate-cw")
                    .shortcut(["R"])
                    .on_press(Msg::Rotate(90)),
            )
            .divider()
            .item(
                menu_item("Document properties")
                    .icon("info")
                    .on_press(Msg::Props(true)),
            )
    }

    fn findbar(&self, ctx: &Ctx) -> Element<'_, Msg> {
        let s = &ewe::theme::tokens().size;
        let label = if self.find.query.is_empty() {
            String::new()
        } else if self.find.searched && self.find.hits.is_empty() {
            "Not found".into()
        } else if self.find.hits.is_empty() {
            String::new()
        } else {
            format!("{} of {}", self.find.current + 1, self.find.hits.len())
        };
        let count = text(label).size(s.font_s).class(
            if self.find.searched && self.find.hits.is_empty() && !self.find.query.is_empty() {
                ewe::theme::Text::Tone(ewe::theme::Tone::Danger)
            } else {
                ewe::theme::Text::Muted
            },
        );
        let bar = row![
            container(
                search_field("Find in document", &self.find.query)
                    .size(ControlSize::Sm)
                    .id(find_id())
                    .on_input(Msg::FindInput)
                    .on_submit(Msg::FindNext(false))
                    .on_clear(Msg::FindInput(String::new())),
            )
            .width(s.panel_sm.min(ctx.size.width * 0.5)),
            container(count).width(5.0 * s.space_md),
            icon_button("chevron-up", "Previous match (Shift+Enter)")
                .size(ControlSize::Sm)
                .on_press(Msg::FindNext(true)),
            icon_button("chevron-down", "Next match (Enter)")
                .size(ControlSize::Sm)
                .on_press(Msg::FindNext(false)),
            icon_button("x", "Close find (Esc)")
                .size(ControlSize::Sm)
                .on_press(Msg::FindClose),
        ]
        .spacing(s.space_xs)
        .align_y(Alignment::Center);
        column![
            container(bar)
                .class(style::raised())
                .padding(Padding {
                    top: s.space_xs,
                    bottom: s.space_xs,
                    left: s.space_s,
                    right: s.space_s
                })
                .width(Length::Fill),
            ewe::widget::divider().full(),
        ]
        .into()
    }

    fn sidebar(&self, ctx: &Ctx) -> Element<'_, Msg> {
        let s = &ewe::theme::tokens().size;
        let head = container(
            segmented(
                [
                    Segment::new(Side::Thumbs, "Pages"),
                    Segment::new(Side::Outline, "Contents"),
                ],
                self.side,
            )
            .size(ControlSize::Sm)
            .on_change(Msg::Side),
        )
        .center_x(Length::Fill)
        .padding(s.space_xs);
        let body: Element<'_, Msg> = match self.side {
            Side::Thumbs => {
                let mut col = column![].spacing(s.space_s).align_x(Alignment::Center);
                for p in 0..self.pages() {
                    let (pw, ph) = self
                        .info
                        .as_ref()
                        .and_then(|i| i.sizes.get(p).copied())
                        .unwrap_or((612.0, 792.0));
                    let h = THUMB_W * ph / pw;
                    let pic: Element<'_, Msg> = match self.thumbs.get(&p) {
                        Some(c) => iced_image(c.handle.clone()).width(THUMB_W).height(h).into(),
                        None => space().width(THUMB_W).height(h).into(),
                    };
                    let current = p == self.page;
                    col = col.push(
                        ewe::iced::widget::button(
                            column![
                                container(pic).class(style::paper(false)),
                                text((p + 1).to_string())
                                    .size(s.font_xs)
                                    .class(ewe::theme::Text::Muted),
                            ]
                            .spacing(s.space_xxs)
                            .align_x(Alignment::Center),
                        )
                        .class(style::thumb(current))
                        .padding(s.space_xs)
                        .on_press(Msg::Go(p, None)),
                    );
                }
                scrollable(container(col).padding(s.space_s).center_x(Length::Fill))
                    .on_scroll(Msg::ThumbsScrolled)
                    .height(Length::Fill)
                    .into()
            }
            _ => {
                let outline = self.info.as_ref().map(|i| &i.outline[..]).unwrap_or(&[]);
                if outline.is_empty() {
                    container(
                        empty_state("list-tree", "No contents")
                            .description("This PDF has no table of contents.")
                            .compact(),
                    )
                    .padding(s.space_xs)
                    .into()
                } else {
                    let mut rows = Vec::new();
                    self.outline_rows(outline, &mut Vec::new(), &mut rows);
                    scrollable(
                        container(ewe::iced::widget::Column::with_children(rows))
                            .padding(s.space_xs),
                    )
                    .height(Length::Fill)
                    .into()
                }
            }
        };
        container(column![head, ewe::widget::divider().full(), body])
            .class(style::raised())
            .width(self.side_width(ctx))
            .height(Length::Fill)
            .into()
    }

    fn outline_rows<'a>(
        &'a self,
        items: &'a [OutlineItem],
        path: &mut Vec<usize>,
        col: &mut Vec<Element<'a, Msg>>,
    ) {
        let s = &ewe::theme::tokens().size;
        for (i, item) in items.iter().enumerate() {
            path.push(i);
            let depth = path.len() - 1;
            // depth 0 starts open (`createSignal(p.depth < 1)`), a click turns it
            let open = (depth < 1) != self.open_items.contains(path);
            let toggle: Element<'a, Msg> = if item.children.is_empty() {
                space().width(s.icon_lg).height(s.icon_lg).into()
            } else {
                ewe::iced::widget::button(
                    container(
                        icon(if open {
                            "chevron-down"
                        } else {
                            "chevron-right"
                        })
                        .size(IconSize::Sm),
                    )
                    .center(s.icon_lg),
                )
                .class(style::quiet_row(false))
                .padding(0)
                .on_press(Msg::OutlineToggle(path.clone()))
                .into()
            };
            // `.pdf-outline-link`: min-height control-sm (a 1 px strut — iced drops a
            // child of a fixed 0 size from a row; a long title still wraps taller)
            let label = row![
                space()
                    .width(ewe::theme::tokens().shape.border_1)
                    .height(s.control_sm - 2.0 * s.space_xxs),
                text(item.title.clone()).size(s.font_s).line_height(
                    ewe::iced::widget::text::LineHeight::Absolute(s.line_s.into())
                ),
            ]
            .align_y(Alignment::Center);
            let link = ewe::iced::widget::button(label)
                .class(style::quiet_row(true))
                .padding(Padding {
                    top: s.space_xxs,
                    bottom: s.space_xxs,
                    left: s.space_xs,
                    right: s.space_xs,
                })
                .width(Length::Fill)
                .on_press_maybe(item.target.clone().map(Msg::Link));
            col.push(
                row![toggle, link]
                    .spacing(s.space_xxs)
                    .align_y(Alignment::Center)
                    .padding(Padding {
                        left: depth as f32 * s.space_md,
                        ..Padding::ZERO
                    })
                    .into(),
            );
            if open && !item.children.is_empty() {
                self.outline_rows(&item.children, path, col);
            }
            path.pop();
        }
    }

    fn properties(&self) -> ewe::widget::Dialog<'_, Msg> {
        let mut rows = Vec::new();
        let name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        rows.push(kv("File", name));
        rows.push(kv("Size", format::bytes(self.bytes)));
        if let Some(i) = &self.info {
            let m = &i.meta;
            let date = |d: Option<i64>| {
                use chrono::{Local, TimeZone};
                d.and_then(|d| Local.timestamp_opt(d, 0).single())
                    .map(|d| d.format("%B %-d, %Y at %-I:%M %p").to_string())
            };
            for (label, v) in [
                ("Title", m.title.clone()),
                ("Author", m.author.clone()),
                ("Subject", m.subject.clone()),
                ("Keywords", m.keywords.clone()),
                ("Created", date(m.created)),
                ("Modified", date(m.modified)),
                ("Application", m.creator.clone()),
                ("PDF producer", m.producer.clone()),
                (
                    "PDF version",
                    m.version
                        .as_ref()
                        .map(|v| v.trim_start_matches("PDF-").to_string()),
                ),
                ("Pages", Some(i.sizes.len().to_string())),
                ("Page size", i.sizes.first().map(|(w, h)| page_size(*w, *h))),
                (
                    "Fast web view",
                    Some(if m.linearized { "Yes" } else { "No" }.into()),
                ),
            ] {
                if let Some(v) = v {
                    rows.push(kv(label, v));
                }
            }
        }
        dialog("Document properties")
            .push(key_value(rows))
            .primary_action("Done", Msg::Props(false))
            .on_close(Msg::Props(false))
    }

    /// The strip: the rows in view between two spacers, in a scrollable.
    fn strip(&self, ctx: &Ctx) -> Element<'_, Msg> {
        let s = &ewe::theme::tokens().size;
        let scale = self.scale(ctx);
        let rows = self.rows(scale);
        let stage = self.stage(ctx);
        let margin = if self.presenting { 0.0 } else { s.space_md };
        let content_w = rows.iter().map(|r| r.w).fold(0.0, f32::max) + 2.0 * margin;
        let width = content_w.max(stage.width);
        let total = rows.last().map_or(0.0, |r| r.y + r.h + margin);
        let vis = self.visible(&rows, ctx);
        let mut col = column![].spacing(0).width(width);
        let mut y = 0.0;
        for i in vis {
            let r = &rows[i];
            if r.y > y {
                col = col.push(space().width(1).height(r.y - y));
            }
            let mut line = row![].spacing(0).align_y(Alignment::Center);
            for &p in &r.pages {
                line = line.push(self.page_view(p, scale, ctx));
            }
            col = col.push(container(line).center_x(width).height(r.h));
            y = r.y + r.h;
        }
        if total > y {
            col = col.push(space().width(1).height(total - y));
        }
        let strip = scrollable(col)
            .id(strip_id())
            .direction(ewe::iced::widget::scrollable::Direction::Both {
                vertical: Default::default(),
                horizontal: Default::default(),
            })
            .on_scroll(Msg::Scrolled)
            .width(Length::Fill)
            .height(Length::Fill);
        let strip: Element<'_, Msg> = if self.mode == Mode::Single || self.presenting {
            // one page: a wheel notch (or a swipe) the page cannot scroll turns it
            mouse_area(strip).on_scroll(Msg::Wheel).into()
        } else {
            strip.into()
        };
        if self.ctrl {
            // Ctrl+wheel zooms: a layer over the strip takes the wheel first (the
            // strip does not scroll under it)
            stack![
                strip,
                mouse_area(space().width(Length::Fill).height(Length::Fill))
                    .on_scroll(Msg::ZoomWheel)
            ]
            .into()
        } else {
            strip
        }
    }

    fn page_view(&self, page: usize, scale: f32, ctx: &Ctx) -> Element<'_, Msg> {
        let b = self.page_box(page, scale);
        let key = self.page_key(page, scale, ctx);
        // the page at this scale, else any drawing of it stretched (a zoom never blanks it)
        let handle = self.cache.get(&key).map(|c| &c.handle).or_else(|| {
            self.cache
                .iter()
                .filter(|(k, _)| k.0 == page && k.2 == self.rotation && k.3 == self.night)
                .max_by_key(|(_, c)| c.drawn)
                .map(|(_, c)| &c.handle)
        });
        let pic: Element<'_, Msg> = match handle {
            Some(h) => iced_image(h.clone())
                .width(b.width)
                .height(b.height)
                .content_fit(ewe::iced::ContentFit::Fill)
                .into(),
            None => space().width(b.width).height(b.height).into(),
        };
        let overlay = canvas_widget(Overlay {
            view: self,
            page,
            scale,
            size: b,
        })
        .width(b.width)
        .height(b.height);
        let mut layers = stack![pic, overlay];
        if !self.form.on_page(page).is_empty() {
            let size = self
                .info
                .as_ref()
                .and_then(|i| i.sizes.get(page).copied())
                .unwrap_or((612.0, 792.0));
            for w in forms::widgets(
                &self.form,
                page,
                size,
                self.rotation,
                PX * scale,
                self.night,
            ) {
                layers = layers.push(w.map(Msg::Form));
            }
        }
        let sheet = container(layers).class(if self.night {
            style::stage(false, true)
        } else {
            style::paper(self.presenting)
        });
        mouse_area(sheet).into()
    }
}

trait IntoKey {
    fn into_key(self) -> Key;
}
impl IntoKey for (u32, usize, u32, bool) {
    fn into_key(self) -> Key {
        (self.1, self.0, self.2, self.3)
    }
}

/// "210 × 297 mm (8.3 × 11.7 in, A4, portrait)" (`pageSize`).
pub fn page_size(w: f32, h: f32) -> String {
    let mm = |pt: f32| (pt / 72.0 * 25.4).round() as i32;
    let (wm, hm) = (mm(w), mm(h));
    let near = |a: i32, b: i32, c: i32, d: i32| (a - c).abs() <= 2 && (b - d).abs() <= 2;
    let name = [
        (210, 297, "A4"),
        (216, 279, "Letter"),
        (148, 210, "A5"),
        (297, 420, "A3"),
    ]
    .iter()
    .find(|(a, b, _)| near(wm, hm, *a, *b) || near(wm, hm, *b, *a))
    .map(|(_, _, n)| format!(", {n}"))
    .unwrap_or_default();
    let o = if wm > hm { "landscape" } else { "portrait" };
    format!(
        "{wm} × {hm} mm ({:.1} × {:.1} in{name}, {o})",
        w / 72.0,
        h / 72.0
    )
}

/// What is drawn over a page and what a pointer does there: find hits,
/// the selection, links.
struct Overlay<'a> {
    view: &'a PdfView,
    page: usize,
    scale: f32,
    size: Size,
}

#[derive(Default)]
struct Pointer {
    down: Option<Point>,
    dragged: bool,
}

impl Overlay<'_> {
    /// Page points → this box's logical px (turned).
    fn to_box(&self, r: &Rect) -> Rectangle {
        let size = self
            .view
            .info
            .as_ref()
            .and_then(|i| i.sizes.get(self.page).copied())
            .unwrap_or((612.0, 792.0));
        forms::place(r, size, self.view.rotation, PX * self.scale)
    }

    fn button_at(&self, p: Point) -> Option<usize> {
        forms::button_at(&self.view.form, self.page, p, |r| self.to_box(r))
    }

    /// This box's logical px → page points.
    fn to_page(&self, p: Point) -> (f32, f32) {
        let k = PX * self.scale;
        let (x, y) = (p.x / k, p.y / k);
        let (pw, ph) = self
            .view
            .info
            .as_ref()
            .and_then(|i| i.sizes.get(self.page).copied())
            .unwrap_or((612.0, 792.0));
        match self.view.rotation {
            90 => (y, ph - x),
            180 => (pw - x, ph - y),
            270 => (pw - y, x),
            _ => (x, y),
        }
    }

    fn link_at(&self, p: Point) -> Option<&Link> {
        let (x, y) = self.to_page(p);
        self.view
            .texts
            .get(&self.page)?
            .1
            .iter()
            .find(|l| l.area.contains(x, y))
    }

    fn char_at(&self, p: Point) -> Option<usize> {
        let (x, y) = self.to_page(p);
        ewe_poppler::char_at(&self.view.texts.get(&self.page)?.0, x, y)
    }
}

impl canvas::Program<Msg, ewe::Theme> for Overlay<'_> {
    type State = Pointer;

    fn update(
        &self,
        state: &mut Pointer,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Msg>> {
        use ewe::iced::mouse::Event as M;
        match event {
            canvas::Event::Mouse(M::ButtonPressed(mouse::Button::Left)) => {
                let at = cursor.position_in(bounds)?;
                if let Some(i) = self.button_at(at) {
                    return Some(
                        canvas::Action::publish(Msg::Form(forms::Msg::Press(i))).and_capture(),
                    );
                }
                state.down = Some(at);
                state.dragged = false;
                let ch = self.char_at(at)?;
                Some(canvas::Action::publish(Msg::Select(self.page, ch, false)))
            }
            canvas::Event::Mouse(M::CursorMoved { .. }) if state.down.is_some() => {
                let at = cursor.position_in(bounds)?;
                if state.down.is_some_and(|d| d.distance(at) > 3.0) {
                    state.dragged = true;
                }
                let ch = self.char_at(at)?;
                Some(canvas::Action::publish(Msg::Select(self.page, ch, true)))
            }
            canvas::Event::Mouse(M::ButtonReleased(mouse::Button::Left)) => {
                let down = state.down.take()?;
                if state.dragged {
                    return None;
                }
                let link = self.link_at(down)?;
                Some(canvas::Action::publish(Msg::Link(link.target.clone())))
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &Pointer,
        renderer: &Renderer,
        theme: &ewe::Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, self.size);
        forms::draw_buttons(
            &self.view.form,
            self.page,
            &mut frame,
            |r| self.to_box(r),
            cursor.position_in(bounds),
            self.view.night,
        );
        let c = &theme.tokens().color;
        let current = self.view.find.hits.get(self.view.find.current);
        for (i, (p, rects)) in self.view.find.hits.iter().enumerate() {
            if *p != self.page {
                continue;
            }
            let is_current = current.is_some_and(|_| i == self.view.find.current);
            let fill = if is_current {
                style::tint(c.accent, 0.6)
            } else {
                style::tint(c.warning, 0.45)
            };
            for r in rects {
                let b = self.to_box(r);
                frame.fill_rectangle(b.position(), b.size(), fill);
            }
        }
        if let (Some((a, b)), Some((text, _))) =
            (self.view.selection, self.view.texts.get(&self.page))
            && a != b
        {
            let (from, to) = if a <= b { (a, b) } else { (b, a) };
            if from.0 <= self.page && self.page <= to.0 {
                let start = if from.0 == self.page { from.1 } else { 0 };
                let end = if to.0 == self.page {
                    (to.1 + 1).min(text.chars.len())
                } else {
                    text.chars.len()
                };
                for r in ewe_poppler::run_rects(text, start..end) {
                    let b = self.to_box(&r);
                    frame.fill_rectangle(b.position(), b.size(), style::tint(c.accent, 0.35));
                }
            }
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        _state: &Pointer,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        match cursor.position_in(bounds) {
            Some(p) if self.button_at(p).is_some() => mouse::Interaction::Pointer,
            Some(p) if self.link_at(p).is_some() => mouse::Interaction::Pointer,
            Some(_) if self.view.texts.contains_key(&self.page) => mouse::Interaction::Text,
            _ => mouse::Interaction::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_sizes_in_words_and_zooms() {
        assert_eq!(
            page_size(595.28, 841.89),
            "210 × 297 mm (8.3 × 11.7 in, A4, portrait)"
        );
        assert_eq!(
            page_size(792.0, 612.0),
            "279 × 216 mm (11.0 × 8.5 in, Letter, landscape)"
        );
        assert_eq!(Zoom::parse("page-fit"), Some(Zoom::PageFit));
        assert_eq!(Zoom::parse("1.5"), Some(Zoom::Factor(1.5)));
        assert_eq!(Zoom::parse("x"), None);
        assert_eq!(Zoom::Factor(1.25).saved().as_deref(), Some("1.25"));
    }
}
