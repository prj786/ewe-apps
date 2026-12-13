//! Books (`EpubView.tsx`): EPUB and FB2 laid out by Blitz on the tab's worker
//! ([`worker`], `ewe-book`), shown as pages — the columns foliate-js placed,
//! cut between lines — or as one scrolled column; the contents (`--toc`), the
//! text size, the page colours (auto / light / sepia / dark, `--theme=`), the
//! layout (`--flow=`); links inside the book, notes, web links; where you were
//! kept as an EPUB CFI in `positions.json` (0.8.1 reads ours, we read its).
//! Kindle books (MOBI, AZW3) open the "cannot show this" page with Open with.
//!
//! Pages are painted on the worker at the device scale into a cache bounded
//! by bytes; what is in view (and the next screen) is asked for, newest first;
//! every answer carries the layout's generation, so a late one never lands on
//! a page laid out again.

pub mod worker;

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ewe::iced::keyboard::key::Named;
use ewe::iced::mouse::{self, ScrollDelta};
use ewe::iced::widget::scrollable::{AbsoluteOffset, Viewport};
use ewe::iced::widget::{button as iced_button, image as iced_image, mouse_area, stack};
use ewe::iced::{Color, Point, Size, Subscription, Task, window};
use ewe::prelude::*;
use ewe::widget::{
    Handle, Segment, column, container, dialog, divider, empty_state, icon_button, indeterminate,
    menu, menu_button, menu_item, modal, row, scrollable, segmented, space, text, vertical_divider,
};
use ewe_book::cfi;
use ewe_book::{Flow, Format, Info, Laid, LinkTo, Look, OpenError, Paper, Place, Target, frame};
use ewe_viewer_core::flags;
use ewe_viewer_core::kinds::DocKind;
use ewe_viewer_core::memory::Position;

use self::worker::{DrawKey, Worker};
use super::{Press, other, toolbar};
use crate::app::{Ctx, Out};
use crate::style;

/// `FONT_STEPS`: the text sizes, %.
pub const FONT_STEPS: [u32; 9] = [80, 90, 100, 110, 120, 135, 150, 175, 200];
/// A scrolled section is painted in stretches this tall (CSS px).
const TILE: f32 = 1024.0; // ewe-lint: allow
/// Painted pages kept, by bytes (what is in view is never let go).
const CACHE_BYTES: usize = 48 * 1024 * 1024;
/// A resize settles this long before the book is laid out again.
const RELAYOUT_AFTER: Duration = Duration::from_millis(120); // ewe-lint: allow
/// A scroll settles this long before the place is written down.
const SETTLE_AFTER: Duration = Duration::from_millis(300); // ewe-lint: allow
/// An arrow key scrolls a scrolled book this far (WebKit's step).
const ARROW_STEP: f32 = 40.0; // ewe-lint: allow
/// foliate's `SectionProgress(sections, 1500, 1600)`: bytes per location, per minute.
const PER_LOCATION: f64 = 1500.0;
const PER_MINUTE: f64 = 1600.0;
/// The toolbar's tiers: the layout, then the text size, move into ⋯.
const LAYOUT_IN_MENU_BELOW: f32 = 560.0; // ewe-lint: allow
const SIZE_IN_MENU_BELOW: f32 = 440.0; // ewe-lint: allow
/// A wheel notch, in pixels of a touchpad's travel.
const NOTCH: f32 = 60.0; // ewe-lint: allow

/// Drawings with their top and height down the section.
type Stretches = Vec<(DrawKey, f32, f32)>;

fn scroll_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("viewer-book-scroll")
}

/// The page colours (`Theme` in EpubView.tsx).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Theme {
    Auto,
    Light,
    Sepia,
    Dark,
}

impl Theme {
    pub fn parse(v: &str) -> Option<Theme> {
        Some(match v {
            "auto" => Theme::Auto,
            "light" => Theme::Light,
            "sepia" => Theme::Sepia,
            "dark" => Theme::Dark,
            _ => return None,
        })
    }
    pub fn name(self) -> &'static str {
        match self {
            Theme::Auto => "auto",
            Theme::Light => "light",
            Theme::Sepia => "sepia",
            Theme::Dark => "dark",
        }
    }
    fn label(self) -> &'static str {
        match self {
            Theme::Auto => "Follow the desktop",
            Theme::Light => "Light",
            Theme::Sepia => "Sepia",
            Theme::Dark => "Dark",
        }
    }
    /// The colours this means now (Auto follows the desktop's theme).
    pub fn paper(self) -> Paper {
        match self {
            Theme::Light => Paper::Light,
            Theme::Sepia => Paper::Sepia,
            Theme::Dark => Paper::Dark,
            Theme::Auto => {
                if ewe::theme::tokens().mode.is_dark() {
                    Paper::Dark
                } else {
                    Paper::Light
                }
            }
        }
    }
}

fn flow_name(f: Flow) -> &'static str {
    match f {
        Flow::Paged => "paged",
        Flow::Scrolled => "scrolled",
    }
}

pub enum Status {
    Loading,
    Ready,
    Failed(String),
    /// A Kindle book: the "cannot show this" page.
    Kindle(Box<other::OtherView>),
}

impl std::fmt::Debug for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Status::Loading => f.write_str("Loading"),
            Status::Ready => f.write_str("Ready"),
            Status::Failed(e) => write!(f, "Failed({e})"),
            Status::Kindle(_) => f.write_str("Kindle"),
        }
    }
}

#[derive(Debug)]
struct Cached {
    handle: Handle,
    width: u32,
    height: u32,
    bytes: usize,
    drawn: u64,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Opened(Box<Result<Arc<Info>, OpenError>>),
    Laid(u64, usize, Option<Result<Arc<Laid>, String>>),
    Located(u64, usize, Option<Place>),
    Drawn(DrawKey, Option<Arc<ewe_book::Tile>>),
    Cfi(u64, Option<String>),
    /// Next (+1) or previous (−1) screen.
    Turn(i32),
    /// The book's start or end (Home / End).
    Home,
    End,
    Flow(Flow),
    Theme(Theme),
    /// A text size step (+1 / −1), or 0: back to 100 %.
    Font(i32),
    Toc,
    /// A contents entry or a link inside the book.
    Go(usize, Option<String>),
    Link(LinkTo),
    Opened2(Result<(), String>),
    Hover(bool),
    Pointer(Point),
    Click,
    Wheel(ScrollDelta),
    Scrolled(Viewport),
    Settle(u64),
    Resized,
    Relayout(u64),
    ThemeChanged,
    Note(Option<String>),
    Other(other::Msg),
}

#[derive(Debug)]
pub struct BookView {
    pub path: PathBuf,
    flags: Vec<String>,
    worker: Option<Worker>,
    pub status: Status,
    pub info: Option<Arc<Info>>,
    pub flow: Flow,
    pub theme: Theme,
    pub font: u32,
    pub toc: bool,
    /// The section shown, and (paged) the first page of the screen.
    pub section: usize,
    pub page: usize,
    /// Scrolled: the scrollable's offset.
    pub offset: f32,
    viewport: Option<Size>,
    /// Where the view is going (a section not laid out yet, a place to find).
    going: Option<(usize, Target)>,
    look: Option<Look>,
    /// The layout's generation: answers for another are dropped.
    pub generation: u64,
    pub laid: HashMap<usize, Arc<Laid>>,
    laying: HashSet<usize>,
    tiles: HashMap<DrawKey, Cached>,
    drawing: HashSet<DrawKey>,
    tick: u64,
    /// The place in view, as a CFI (what is remembered, and kept through a relayout).
    pub cfi: Option<String>,
    /// The place a relayout goes back to: set by the reader's own moves, not
    /// by a relayout's landing (which starts its screen a little earlier), so
    /// text size steps do not creep backwards (foliate's `#anchor`).
    anchor: Option<String>,
    anchored: bool,
    cfi_seq: u64,
    resize_seq: u64,
    relayout_due: bool,
    settle_seq: u64,
    hover: bool,
    pointer: Option<Point>,
    over: Option<LinkTo>,
    wheel: f32,
    /// A note the book hides, shown over the page.
    pub note: Option<String>,
    drawn_first: bool,
    /// Paged: the screen as it was drawn before a relayout, shown until the
    /// new one is in (a text size step does not blank the page).
    stale: Vec<Option<(Handle, u32, u32)>>,
}

impl BookView {
    pub fn new(path: PathBuf, flags: Vec<String>, ctx: &Ctx) -> (BookView, Task<Msg>) {
        let set = ctx.settings;
        let flow = match flags::value(&flags, "flow") {
            Some("scrolled") => Flow::Scrolled,
            Some("paged") => Flow::Paged,
            _ if set.book_flow == "scrolled" => Flow::Scrolled,
            _ => Flow::Paged,
        };
        let theme = flags::value(&flags, "theme")
            .and_then(Theme::parse)
            .or_else(|| Theme::parse(&set.book_theme))
            .unwrap_or(Theme::Auto);
        let font = if FONT_STEPS.contains(&set.book_font) {
            set.book_font
        } else {
            100
        };
        let toc = flags::has(&flags, "toc") || set.book_toc;
        let kindle = matches!(
            path.extension()
                .map(|e| e.to_string_lossy().to_ascii_lowercase())
                .as_deref(),
            Some("mobi" | "azw" | "azw3" | "kf8" | "prc")
        );
        let mut v = BookView {
            path: path.clone(),
            flags,
            worker: None,
            status: Status::Loading,
            info: None,
            flow,
            theme,
            font,
            toc,
            section: 0,
            page: 0,
            offset: 0.0,
            viewport: None,
            going: None,
            look: None,
            generation: 0,
            laid: HashMap::new(),
            laying: HashSet::new(),
            tiles: HashMap::new(),
            drawing: HashSet::new(),
            tick: 0,
            cfi: None,
            anchor: None,
            anchored: false,
            cfi_seq: 0,
            resize_seq: 0,
            relayout_due: false,
            settle_seq: 0,
            hover: false,
            pointer: None,
            over: None,
            wheel: 0.0,
            note: None,
            drawn_first: false,
            stale: Vec::new(),
        };
        if kindle {
            // MOBI / AZW3 / KF8: no reader here (docs/VIEWER-LIBEWE.md, the books slice)
            let (o, t) = other::OtherView::new(path, DocKind::Epub);
            v.status = Status::Kindle(Box::new(o));
            return (v, t.map(Msg::Other));
        }
        let (w, task) = Worker::open(path);
        v.worker = Some(w);
        (v, task.map(|r| Msg::Opened(Box::new(r))))
    }

    /// Where the view is going (a section not laid out yet, a place to find).
    pub fn going_to(&self) -> Option<&(usize, Target)> {
        self.going.as_ref()
    }

    /// The sequence of the last CFI asked for (an older answer is dropped).
    pub fn cfi_seq(&self) -> u64 {
        self.cfi_seq
    }

    pub fn ready(&self) -> bool {
        matches!(self.status, Status::Ready)
    }

    /// The contents' width (`min(panel-sm, 45 %)`), 0 when closed.
    fn side_width(&self, ctx: &Ctx) -> f32 {
        if self.toc && self.ready() {
            ewe::theme::tokens()
                .size
                .panel_sm
                .min(ctx.size.width * 0.45)
        } else {
            0.0
        }
    }

    /// The stage: the view less its bar, the contents and the progress line.
    pub fn stage(&self, ctx: &Ctx) -> Size {
        let t = ewe::theme::tokens();
        let side = self.side_width(ctx);
        let line = if side > 0.0 { t.shape.border_1 } else { 0.0 };
        Size::new(
            (ctx.size.width - side - line).max(1.0),
            (ctx.size.height - t.size.bar_height - t.shape.border_1 - t.shape.border_2).max(1.0),
        )
    }

    /// The look the stage asks for now.
    pub fn look_for(&self, ctx: &Ctx) -> Look {
        let st = self.stage(ctx);
        let paper = self.theme.paper();
        match self.flow {
            Flow::Paged => {
                let f = frame::paged(st.width, st.height);
                Look {
                    flow: Flow::Paged,
                    width: f.column_width,
                    height: f.height,
                    image_max: Some(f.image_max),
                    font: self.font,
                    paper,
                    scale: ctx.scale,
                }
            }
            Flow::Scrolled => Look {
                flow: Flow::Scrolled,
                width: frame::scrolled(st.width).1,
                height: st.height,
                image_max: None,
                font: self.font,
                paper,
                scale: ctx.scale,
            },
        }
    }

    /// Columns on a screen.
    pub fn per_screen(&self, ctx: &Ctx) -> usize {
        let st = self.stage(ctx);
        frame::paged(st.width, st.height).columns.len().max(1)
    }

    fn linear(&self) -> Vec<usize> {
        self.info
            .as_ref()
            .map(|i| {
                i.sections
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| s.linear)
                    .map(|(k, _)| k)
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The next (or previous) section in the reading order (`linear="no"` skipped).
    fn adjacent(&self, dir: i32) -> Option<usize> {
        let n = self.info.as_ref()?.sections.len() as i64;
        let mut i = self.section as i64 + dir as i64;
        while (0..n).contains(&i) {
            if self.info.as_ref()?.sections[i as usize].linear {
                return Some(i as usize);
            }
            i += dir as i64;
        }
        None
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

    /// Ask for a section's layout (once); `later`: after the drawings.
    fn lay_when(&mut self, section: usize, later: bool) -> Task<Msg> {
        let (Some(w), Some(look)) = (&self.worker, self.look) else {
            return Task::none();
        };
        if self.laid.contains_key(&section) || !self.laying.insert(section) {
            return Task::none();
        }
        let generation = self.generation;
        let task = if later {
            w.layout_later(section, look)
        } else {
            w.layout(section, look)
        };
        task.map(move |r| Msg::Laid(generation, section, r))
    }

    fn lay(&mut self, section: usize) -> Task<Msg> {
        self.lay_when(section, false)
    }

    /// Go to a place: lay the section out first if needed, find the place, land.
    fn go(&mut self, section: usize, target: Target, ctx: &Ctx) -> Task<Msg> {
        self.going = Some((section, target));
        if self.laid.contains_key(&section) {
            self.arrive(ctx)
        } else {
            self.lay(section)
        }
    }

    fn arrive(&mut self, ctx: &Ctx) -> Task<Msg> {
        let Some((section, target)) = self.going.clone() else {
            return Task::none();
        };
        let Some(laid) = self.laid.get(&section).cloned() else {
            return self.lay(section);
        };
        match target {
            Target::Start => self.land(section, 0.0, ctx),
            Target::End => {
                let y = match self.flow {
                    Flow::Paged => laid.pages.last().map_or(0.0, |p| p.0),
                    Flow::Scrolled => {
                        (laid.height + 2.0 * frame::MARGIN - self.stage(ctx).height).max(0.0)
                    }
                };
                self.land(section, y, ctx)
            }
            t => match (&self.worker, self.look) {
                (Some(w), Some(look)) => {
                    let generation = self.generation;
                    w.locate(section, look, t)
                        .map(move |p| Msg::Located(generation, section, p))
                }
                _ => Task::none(),
            },
        }
    }

    /// Show `section` from `y` down.
    fn land(&mut self, section: usize, y: f32, ctx: &Ctx) -> Task<Msg> {
        self.going = None;
        self.section = section;
        let Some(laid) = self.laid.get(&section).cloned() else {
            return Task::none();
        };
        let mut tasks = Vec::new();
        match self.flow {
            Flow::Paged => {
                let per = self.per_screen(ctx);
                let p = laid.page_at(y);
                self.page = p - p % per;
            }
            Flow::Scrolled => {
                self.offset = y.max(0.0);
                tasks.push(ewe::iced::widget::operation::scroll_to(
                    scroll_id(),
                    AbsoluteOffset {
                        x: 0.0,
                        y: self.offset,
                    },
                ));
            }
        }
        tasks.push(self.request(ctx));
        tasks.push(self.remember());
        // the neighbours, so a turn past either end is quick
        for dir in [1, -1] {
            if let Some(n) = self.adjacent(dir) {
                tasks.push(self.lay_when(n, true));
            }
        }
        Task::batch(tasks)
    }

    /// The top of what is in view, down the section (CSS px).
    pub fn top(&self) -> f32 {
        match self.flow {
            Flow::Paged => self
                .laid
                .get(&self.section)
                .and_then(|l| l.pages.get(self.page))
                .map_or(0.0, |p| p.0),
            // the line a margin below the top edge (where a place lands)
            Flow::Scrolled => self.offset.max(0.0),
        }
    }

    /// Ask for the place in view as a CFI; when it comes, it is remembered.
    fn remember(&mut self) -> Task<Msg> {
        let (Some(w), Some(look)) = (&self.worker, self.look) else {
            return Task::none();
        };
        self.cfi_seq += 1;
        let seq = self.cfi_seq;
        w.cfi(self.section, look, self.top())
            .map(move |c| Msg::Cfi(seq, c))
    }

    fn key_of(&self, section: usize, top: f32, h: f32) -> DrawKey {
        (
            self.generation,
            section,
            (top * 100.0).round() as u32,
            (h * 100.0).round() as u32,
        )
    }

    /// The stretches in view (paged: this screen's pages; scrolled: the
    /// tiles in view ± a screen), then the next screen's.
    fn wanted(&self, ctx: &Ctx) -> (Stretches, Stretches) {
        let Some(laid) = self.laid.get(&self.section) else {
            return (Vec::new(), Vec::new());
        };
        let (mut now, mut next) = (Vec::new(), Vec::new());
        match self.flow {
            Flow::Paged => {
                let per = self.per_screen(ctx);
                for i in 0..2 * per {
                    if let Some(&(s, e)) = laid.pages.get(self.page + i) {
                        let k = (self.key_of(self.section, s, e - s), s, e - s);
                        if i < per { now.push(k) } else { next.push(k) }
                    }
                }
            }
            Flow::Scrolled => {
                let h = self.viewport.map_or(self.stage(ctx).height, |v| v.height);
                let top = self.offset - frame::MARGIN;
                let n = (laid.height / TILE).ceil() as usize;
                for k in 0..n {
                    let (s, e) = (k as f32 * TILE, ((k + 1) as f32 * TILE).min(laid.height));
                    let key = (self.key_of(self.section, s, e - s), s, e - s);
                    if e >= top && s <= top + h {
                        now.push(key);
                    } else if e >= top - h && s <= top + 2.0 * h {
                        next.push(key);
                    }
                }
            }
        }
        (now, next)
    }

    /// Ask the worker for what is in view.
    fn request(&mut self, ctx: &Ctx) -> Task<Msg> {
        let (Some(w), Some(look)) = (&self.worker, self.look) else {
            return Task::none();
        };
        let (now, next) = self.wanted(ctx);
        let mut tasks = Vec::new();
        // the queue answers the newest first: the next screen first, what is in view last
        for (key, _, _) in next.iter().chain(now.iter()) {
            if !self.tiles.contains_key(key) && self.drawing.insert(*key) {
                let key = *key;
                tasks.push(
                    w.draw(key, look)
                        .map(move |t| Msg::Drawn(key, t.map(Arc::new))),
                );
            }
        }
        w.want(now.iter().chain(next.iter()).map(|(k, _, _)| *k));
        Task::batch(tasks)
    }

    /// Keep the cache under its budget: least recently drawn first, never what is in view.
    fn trim(&mut self, ctx: &Ctx) {
        let mut total: usize = self.tiles.values().map(|c| c.bytes).sum();
        if total <= CACHE_BYTES {
            return;
        }
        let (now, next) = self.wanted(ctx);
        let keep: HashSet<DrawKey> = now.iter().chain(next.iter()).map(|(k, _, _)| *k).collect();
        let mut old: Vec<(u64, DrawKey)> = self
            .tiles
            .iter()
            .filter(|(k, _)| !keep.contains(k))
            .map(|(k, c)| (c.drawn, *k))
            .collect();
        old.sort();
        for (_, k) in old {
            if total <= CACHE_BYTES {
                break;
            }
            if let Some(c) = self.tiles.remove(&k) {
                total -= c.bytes;
            }
        }
    }

    /// A new look (a resize, the text size, the colours, the layout): lay the
    /// section out again and find the same place in it.
    fn refresh(&mut self, ctx: &Ctx) -> Task<Msg> {
        if !self.ready() {
            return Task::none();
        }
        let look = self.look_for(ctx);
        if self.look == Some(look) {
            return self.request(ctx);
        }
        // the screen in view stays until the new one is drawn
        self.stale = match (self.flow, self.laid.get(&self.section)) {
            (Flow::Paged, Some(laid)) => (0..self.per_screen(ctx))
                .map(|i| {
                    let (s, e) = *laid.pages.get(self.page + i)?;
                    let c = self.tiles.get(&self.key_of(self.section, s, e - s))?;
                    Some((c.handle.clone(), c.width, c.height))
                })
                .collect(),
            _ => Vec::new(),
        };
        self.look = Some(look);
        self.generation += 1;
        self.laid.clear();
        self.laying.clear();
        self.tiles.clear();
        self.drawing.clear();
        self.viewport = None;
        if let Some(w) = &self.worker {
            w.forget(look);
        }
        let section = self.going.as_ref().map_or(self.section, |g| g.0);
        self.anchored = true;
        let target = self
            .anchor
            .as_deref()
            .or(self.cfi.as_deref())
            .and_then(cfi::parse)
            .filter(|c| c.section() == Some(section))
            .map(Target::Cfi)
            .or_else(|| self.going.as_ref().map(|g| g.1.clone()))
            .unwrap_or(Target::Start);
        self.go(section, target, ctx)
    }

    fn turn(&mut self, dir: i32, ctx: &Ctx) -> Task<Msg> {
        let Some(laid) = self.laid.get(&self.section).cloned() else {
            return Task::none();
        };
        match self.flow {
            Flow::Paged => {
                let per = self.per_screen(ctx);
                if dir > 0 {
                    if self.page + per < laid.pages.len() {
                        self.page += per;
                        return Task::batch([self.request(ctx), self.remember()]);
                    }
                    match self.adjacent(1) {
                        Some(n) => self.go(n, Target::Start, ctx),
                        None => Task::none(),
                    }
                } else if self.page >= per {
                    self.page -= per;
                    Task::batch([self.request(ctx), self.remember()])
                } else {
                    match self.adjacent(-1) {
                        Some(p) => self.go(p, Target::End, ctx),
                        None => Task::none(),
                    }
                }
            }
            Flow::Scrolled => {
                let h = self.viewport.map_or(self.stage(ctx).height, |v| v.height);
                let total = laid.height + 2.0 * frame::MARGIN;
                let max = (total - h).max(0.0);
                if dir > 0 && self.offset >= max - 1.0 {
                    return match self.adjacent(1) {
                        Some(n) => self.go(n, Target::Start, ctx),
                        None => Task::none(),
                    };
                }
                if dir < 0 && self.offset <= 1.0 {
                    return match self.adjacent(-1) {
                        Some(p) => self.go(p, Target::End, ctx),
                        None => Task::none(),
                    };
                }
                self.scroll_by(dir as f32 * h, ctx)
            }
        }
    }

    fn scroll_by(&mut self, dy: f32, ctx: &Ctx) -> Task<Msg> {
        let Some(laid) = self.laid.get(&self.section) else {
            return Task::none();
        };
        let h = self.viewport.map_or(self.stage(ctx).height, |v| v.height);
        let max = (laid.height + 2.0 * frame::MARGIN - h).max(0.0);
        self.offset = (self.offset + dy).clamp(0.0, max);
        self.anchored = false;
        Task::batch([
            ewe::iced::widget::operation::scroll_to(
                scroll_id(),
                AbsoluteOffset {
                    x: 0.0,
                    y: self.offset,
                },
            ),
            self.request(ctx),
            // a scroll made here is not always echoed by `on_scroll`: settle it too
            self.settle_later(),
        ])
    }

    /// Write the place down once the scrolling stops.
    fn settle_later(&mut self) -> Task<Msg> {
        self.settle_seq += 1;
        let seq = self.settle_seq;
        Task::future(async move {
            tokio::time::sleep(SETTLE_AFTER).await;
            Msg::Settle(seq)
        })
    }

    /// The link under the pointer (stage coordinates), if any.
    fn link_under(&self, p: Point, ctx: &Ctx) -> Option<LinkTo> {
        let laid = self.laid.get(&self.section)?;
        let look = self.look?;
        let st = self.stage(ctx);
        match self.flow {
            Flow::Paged => {
                let f = frame::paged(st.width, st.height);
                for (i, x) in f.columns.iter().enumerate() {
                    let x = snap(*x, ctx.scale);
                    let Some(&(s, e)) = laid.pages.get(self.page + i) else {
                        continue;
                    };
                    if p.x >= x && p.x < x + look.width && p.y >= f.top && p.y < f.top + (e - s) {
                        return laid.link_at(p.x - x, s + p.y - f.top).cloned();
                    }
                }
                None
            }
            Flow::Scrolled => {
                let x = snap(frame::scrolled(st.width).0, ctx.scale);
                laid.link_at(p.x - x, p.y - frame::MARGIN).cloned()
            }
        }
    }

    pub fn update(&mut self, msg: Msg, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        let task = self.handle(msg, ctx, out);
        // the stage changed while nobody said (opened before the window had its
        // size, a sidebar elsewhere): lay out again once it settles
        if self.ready()
            && !self.relayout_due
            && self.look.is_some()
            && self.look != Some(self.look_for(ctx))
        {
            self.relayout_due = true;
            return Task::batch([task, Task::done(Msg::Resized)]);
        }
        task
    }

    fn handle(&mut self, msg: Msg, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        // the reader moved: where they are now is what a relayout keeps
        if matches!(
            msg,
            Msg::Turn(_)
                | Msg::Home
                | Msg::End
                | Msg::Go(..)
                | Msg::Link(_)
                | Msg::Click
                | Msg::Wheel(_)
                | Msg::Scrolled(_)
        ) {
            self.anchored = false;
        }
        match msg {
            Msg::Opened(r) => match *r {
                Ok(info) => {
                    if let Some(t) = &info.title {
                        out.push(Out::Title(t.clone()));
                    }
                    out.push(Out::Recent(
                        self.path.clone(),
                        Some(match info.format {
                            Format::Epub => "application/epub+zip".into(),
                            Format::Fb2 => "application/x-fictionbook+xml".into(),
                        }),
                    ));
                    let saved = ctx.memory.position(&self.path).cloned().unwrap_or_default();
                    if flags::value(&self.flags, "flow").is_none() {
                        match saved.mode.as_deref() {
                            Some("paged") => self.flow = Flow::Paged,
                            Some("scrolled") => self.flow = Flow::Scrolled,
                            _ => {}
                        }
                    }
                    let n = info.sections.len();
                    self.info = Some(info);
                    self.status = Status::Ready;
                    self.look = Some(self.look_for(ctx));
                    self.generation += 1;
                    let start = self.linear().first().copied().unwrap_or(0);
                    let (section, target) = match saved.cfi.as_deref().and_then(cfi::parse) {
                        Some(c) if c.section().is_some_and(|s| s < n) => {
                            self.cfi = saved.cfi.clone();
                            self.anchor = saved.cfi.clone();
                            (c.section().unwrap_or(start), Target::Cfi(c))
                        }
                        _ => (start, Target::Start),
                    };
                    self.go(section, target, ctx)
                }
                Err(OpenError::Kindle) => {
                    let (o, t) = other::OtherView::new(self.path.clone(), DocKind::Epub);
                    self.status = Status::Kindle(Box::new(o));
                    self.worker = None;
                    t.map(Msg::Other)
                }
                Err(e) => {
                    self.status = Status::Failed(e.to_string());
                    self.worker = None;
                    Task::none()
                }
            },
            Msg::Laid(generation, section, r) => {
                if generation != self.generation {
                    return Task::none();
                }
                self.laying.remove(&section);
                match r {
                    Some(Ok(laid)) => {
                        self.laid.insert(section, laid);
                        // keep a few sections' layouts (the worker keeps as many documents)
                        if self.laid.len() > 4 {
                            let here = self.section;
                            let far: Vec<usize> = self
                                .laid
                                .keys()
                                .copied()
                                .filter(|k| k.abs_diff(here) > 1)
                                .collect();
                            for k in far {
                                self.laid.remove(&k);
                            }
                        }
                        if self.going.as_ref().is_some_and(|g| g.0 == section) {
                            return self.arrive(ctx);
                        }
                        Task::none()
                    }
                    Some(Err(e)) => {
                        if self.going.as_ref().is_some_and(|g| g.0 == section) {
                            self.going = None;
                            out.push(Out::Toast(e, true));
                        }
                        Task::none()
                    }
                    None => Task::none(),
                }
            }
            Msg::Located(generation, section, place) => {
                if generation != self.generation
                    || self.going.as_ref().map(|g| g.0) != Some(section)
                {
                    return Task::none();
                }
                match place {
                    Some(Place::At(y)) => self.land(section, y, ctx),
                    Some(Place::Note(words)) => {
                        self.going = None;
                        self.note = Some(words);
                        Task::none()
                    }
                    None => self.land(section, 0.0, ctx),
                }
            }
            Msg::Drawn(key, tile) => {
                self.drawing.remove(&key);
                if key.0 != self.generation {
                    return Task::none();
                }
                if let Some(t) = tile {
                    let t = Arc::try_unwrap(t).unwrap_or_else(|a| (*a).clone());
                    self.tick += 1;
                    let bytes = t.rgba.len();
                    self.tiles.insert(
                        key,
                        Cached {
                            handle: Handle::from_rgba(t.width, t.height, t.rgba),
                            width: t.width,
                            height: t.height,
                            bytes,
                            drawn: self.tick,
                        },
                    );
                    if !self.drawn_first {
                        self.drawn_first = true;
                        ewe_app_core::trace::mark("ready");
                    }
                    if !self.stale.is_empty() && self.going.is_none() {
                        let (now, _) = self.wanted(ctx);
                        if now.iter().all(|(k, _, _)| self.tiles.contains_key(k)) {
                            self.stale.clear();
                        }
                    }
                    self.trim(ctx);
                }
                Task::none()
            }
            Msg::Cfi(seq, c) => {
                if seq == self.cfi_seq
                    && let Some(c) = c
                {
                    self.cfi = Some(c.clone());
                    if !self.anchored {
                        self.anchor = Some(c.clone());
                    }
                    out.push(Out::Remember(
                        self.path.clone(),
                        Position {
                            cfi: Some(c),
                            mode: Some(flow_name(self.flow).into()),
                            ..Default::default()
                        },
                    ));
                }
                Task::none()
            }
            Msg::Turn(d) => {
                self.stale.clear();
                self.turn(d, ctx)
            }
            Msg::Home => match self.linear().first().copied() {
                Some(s) => self.go(s, Target::Start, ctx),
                None => Task::none(),
            },
            Msg::End => match self.linear().last().copied() {
                Some(s) => self.go(s, Target::End, ctx),
                None => Task::none(),
            },
            Msg::Flow(f) => {
                if f == self.flow {
                    return Task::none();
                }
                self.flow = f;
                self.offset = 0.0;
                self.settings(ctx, out, |s| s.book_flow = flow_name(f).into());
                self.refresh(ctx)
            }
            Msg::Theme(t) => {
                self.theme = t;
                self.settings(ctx, out, |s| s.book_theme = t.name().into());
                self.refresh(ctx)
            }
            Msg::Font(d) => {
                let next = if d == 0 {
                    100
                } else {
                    let i = FONT_STEPS.iter().position(|f| *f == self.font).unwrap_or(2) as i32;
                    FONT_STEPS[(i + d).clamp(0, FONT_STEPS.len() as i32 - 1) as usize]
                };
                if next == self.font {
                    return Task::none();
                }
                self.font = next;
                self.settings(ctx, out, |s| s.book_font = next);
                self.refresh(ctx)
            }
            Msg::Toc => {
                self.toc = !self.toc;
                let on = self.toc;
                self.settings(ctx, out, |s| s.book_toc = on);
                self.refresh(ctx)
            }
            Msg::Go(section, frag) => {
                let target = frag.map(Target::Fragment).unwrap_or(Target::Start);
                self.go(section, target, ctx)
            }
            Msg::Link(to) => match to {
                LinkTo::Section(s, frag) => self.update(Msg::Go(s, frag), ctx, out),
                LinkTo::Note(words) => {
                    self.note = Some(words);
                    Task::none()
                }
                LinkTo::Web(url) => {
                    if ewe_viewer_core::files::is_external(&url) {
                        ewe::desktop::blocking(move || {
                            ewe_viewer_core::files::open_external(&url).map_err(|e| e.to_string())
                        })
                        .map(Msg::Opened2)
                    } else {
                        Task::none()
                    }
                }
                LinkTo::Nowhere => Task::none(),
            },
            Msg::Opened2(Ok(())) => Task::none(),
            Msg::Opened2(Err(_)) => {
                out.push(Out::Toast("Could not open the link".into(), true));
                Task::none()
            }
            Msg::Hover(on) => {
                self.hover = on;
                if !on {
                    self.over = None;
                }
                Task::none()
            }
            Msg::Pointer(p) => {
                self.pointer = Some(p);
                self.over = self.link_under(p, ctx);
                Task::none()
            }
            Msg::Click => match self.pointer.and_then(|p| self.link_under(p, ctx)) {
                Some(to) => self.update(Msg::Link(to), ctx, out),
                None => Task::none(),
            },
            Msg::Wheel(d) => {
                if self.flow != Flow::Paged {
                    return Task::none();
                }
                // one notch turns one page; a touchpad turns one per stretch of travel
                let dy = match d {
                    ScrollDelta::Lines { y, x } => (if y.abs() >= x.abs() { y } else { x }) * NOTCH,
                    ScrollDelta::Pixels { y, x } => {
                        if y.abs() >= x.abs() {
                            y
                        } else {
                            x
                        }
                    }
                };
                self.wheel += dy;
                if self.wheel.abs() >= NOTCH {
                    let dir = if self.wheel < 0.0 { 1 } else { -1 };
                    self.wheel = 0.0;
                    return self.turn(dir, ctx);
                }
                Task::none()
            }
            Msg::Scrolled(v) => {
                self.offset = v.absolute_offset().y;
                self.viewport = Some(Size::new(v.bounds().width, v.bounds().height));
                Task::batch([self.request(ctx), self.settle_later()])
            }
            Msg::Settle(seq) if seq == self.settle_seq => self.remember(),
            Msg::Settle(_) => Task::none(),
            Msg::Resized => {
                self.relayout_due = true;
                self.resize_seq += 1;
                let seq = self.resize_seq;
                Task::future(async move {
                    tokio::time::sleep(RELAYOUT_AFTER).await;
                    Msg::Relayout(seq)
                })
            }
            Msg::Relayout(seq) if seq == self.resize_seq => {
                self.relayout_due = false;
                self.refresh(ctx)
            }
            Msg::Relayout(_) => Task::none(),
            Msg::ThemeChanged => {
                if self.theme == Theme::Auto {
                    self.refresh(ctx)
                } else {
                    Task::none()
                }
            }
            Msg::Note(n) => {
                self.note = n;
                Task::none()
            }
            Msg::Other(m) => match &mut self.status {
                Status::Kindle(o) => o.update(m, ctx, out).map(Msg::Other),
                _ => Task::none(),
            },
        }
    }

    pub fn key(&mut self, p: &Press, ctx: &Ctx, out: &mut Vec<Out>) -> Option<Task<Msg>> {
        if self.note.is_some() {
            return p
                .named(Named::Escape)
                .then(|| self.update(Msg::Note(None), ctx, out));
        }
        if !self.ready() {
            return None;
        }
        if p.ctrl() && !p.mods.alt() {
            let msg = match () {
                _ if p.is('=') || p.is('+') => Msg::Font(1),
                _ if p.is('-') => Msg::Font(-1),
                _ if p.is('0') => Msg::Font(0),
                _ => return None,
            };
            return Some(self.update(msg, ctx, out));
        }
        if p.captured {
            return None;
        }
        let scrolled = self.flow == Flow::Scrolled;
        let msg = match () {
            _ if p.named(Named::Space) => Msg::Turn(if p.mods.shift() { -1 } else { 1 }),
            _ if p.named(Named::ArrowRight)
                || p.named(Named::PageDown)
                || p.is('j')
                || p.is('n') =>
            {
                Msg::Turn(1)
            }
            _ if p.named(Named::ArrowLeft) || p.named(Named::PageUp) || p.is('k') || p.is('p') => {
                Msg::Turn(-1)
            }
            _ if p.named(Named::ArrowDown) && scrolled => {
                return Some(self.scroll_by(ARROW_STEP, ctx));
            }
            _ if p.named(Named::ArrowUp) && scrolled => {
                return Some(self.scroll_by(-ARROW_STEP, ctx));
            }
            _ if p.named(Named::ArrowDown) => Msg::Turn(1),
            _ if p.named(Named::ArrowUp) => Msg::Turn(-1),
            _ if p.named(Named::Home) => Msg::Home,
            _ if p.named(Named::End) => Msg::End,
            _ if p.is('t') || p.is('o') => Msg::Toc,
            _ => return None,
        };
        Some(self.update(msg, ctx, out))
    }

    pub fn subscription(&self, _active: bool) -> Subscription<Msg> {
        if !self.ready() {
            return Subscription::none();
        }
        window::events().filter_map(|(_, e)| match e {
            window::Event::Resized(_) | window::Event::Rescaled(_) => Some(Msg::Resized),
            _ => None,
        })
    }

    /// Where the reader is, as 0.8.1 said it: the location, the share read
    /// and the minutes left (`SectionProgress`), from the sections' sizes.
    pub fn progress(&self, ctx: &Ctx) -> Option<(f64, u64, u64, f64)> {
        let info = self.info.as_ref()?;
        let laid = self.laid.get(&self.section)?;
        let sizes: Vec<f64> = info
            .sections
            .iter()
            .map(|s| if s.linear { s.size as f64 } else { 0.0 })
            .collect();
        let total: f64 = sizes.iter().sum();
        if total <= 0.0 {
            return None;
        }
        let here = sizes.get(self.section).copied().unwrap_or(0.0);
        let before: f64 = sizes[..self.section.min(sizes.len())].iter().sum();
        let (in_section, page_share) = match self.flow {
            Flow::Paged => {
                let per = self.per_screen(ctx);
                let screens = laid.pages.len().div_ceil(per).max(1) as f64;
                ((self.page / per) as f64 / screens, 1.0 / screens)
            }
            Flow::Scrolled => {
                let all = (laid.height + 2.0 * frame::MARGIN) as f64;
                ((self.offset as f64 / all).clamp(0.0, 1.0), 0.0)
            }
        };
        let size = before + in_section * here;
        let next = size + page_share * here;
        Some((
            next / total,
            (size / PER_LOCATION).floor() as u64,
            (total / PER_LOCATION).ceil() as u64,
            (total - size) / PER_MINUTE,
        ))
    }

    /// The contents entry for the place in view (`TOCProgress`), its index in
    /// the flattened contents.
    pub fn current_entry(&self) -> Option<usize> {
        let info = self.info.as_ref()?;
        let flat = info.toc_flat();
        let laid = self.laid.get(&self.section);
        let y = self.top();
        let mut best = None;
        let mut before = None;
        for (i, (_, item)) in flat.iter().enumerate() {
            let Some((s, f)) = &item.target else { continue };
            if *s == self.section {
                let at = match f {
                    None => 0.0,
                    Some(f) => laid.and_then(|l| l.anchors.get(f)).copied().unwrap_or(0.0),
                };
                if at <= y + 1.0 || best.is_none() {
                    best = Some(i);
                }
            } else if *s < self.section {
                before = Some(i);
            }
        }
        best.or(before)
    }

    pub fn view(&self, ctx: Ctx) -> Element<'_, Msg> {
        let t = ewe::theme::tokens();
        let s = &t.size;
        if let Status::Kindle(o) = &self.status {
            return o.view(ctx).map(Msg::Other);
        }
        let bar = self.bar(&ctx);
        let stage: Element<'_, Msg> = match &self.status {
            Status::Loading | Status::Kindle(_) => container(
                container(indeterminate().label("Opening the book"))
                    .width(s.panel_sm.min(ctx.size.width * 0.6)),
            )
            .center_x(Length::Fill)
            .padding(Padding {
                top: ctx.size.height * 0.4,
                ..Padding::ZERO
            })
            .into(),
            Status::Failed(e) => {
                container(empty_state("book", "Could not open this book").description(e.clone()))
                    .center(Length::Fill)
                    .into()
            }
            Status::Ready => match self.flow {
                Flow::Paged => self.paged(&ctx),
                Flow::Scrolled => self.scrolled(&ctx),
            },
        };
        let paper = self.theme.paper().colours().0;
        let stage = container(stage)
            .class(ewe::theme::Container::custom(move |_: &ewe::Theme| {
                ewe::iced::widget::container::Style {
                    background: Some(rgb(paper).into()),
                    ..Default::default()
                }
            }))
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true);
        let stage: Element<'_, Msg> = if self.ready() {
            stage.into()
        } else {
            container(stage)
                .class(style::stage(false, false))
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        };
        // the stage keeps its place in the tree whether the contents show or
        // not: a scrolled book's scrollable keeps its offset through a toggle
        let body: Element<'_, Msg> = if self.toc && self.ready() {
            row![self.sidebar(&ctx), vertical_divider(), stage].into()
        } else {
            // `space()` shrinks to nothing and, unlike a fixed 0, is not dropped
            row![space(), space(), stage].into()
        };
        let mut page = column![bar, container(body).height(Length::Fill)];
        if self.ready()
            && let Some((fraction, ..)) = self.progress(&ctx)
        {
            page = page.push(progress_line(fraction as f32, ctx.size.width));
        }
        let note = self.note.as_ref().map(|n| {
            dialog("Note")
                .description(n.clone())
                .primary_action("Close", Msg::Note(None))
                .on_close(Msg::Note(None))
        });
        modal(page, note)
    }

    fn bar(&self, ctx: &Ctx) -> Element<'_, Msg> {
        let w = ctx.size.width;
        let layout_in_menu = w < LAYOUT_IN_MENU_BELOW;
        let size_in_menu = w < SIZE_IN_MENU_BELOW;
        let name = self
            .info
            .as_ref()
            .and_then(|i| i.title.clone())
            .unwrap_or_else(|| {
                self.path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            });
        let mut meta = Vec::new();
        if let Some(a) = self.info.as_ref().and_then(|i| i.author.clone()) {
            meta.push(a);
        }
        if let Some((fraction, loc, total, minutes)) = self.progress(ctx) {
            let mut p = Vec::new();
            if total > 0 {
                p.push(format!("{} of {total}", loc + 1));
            }
            p.push(format!("{}%", (fraction * 100.0).round() as i64));
            if minutes > 0.0 {
                p.push(format!("{} min left", (minutes.round() as i64).max(1)));
            }
            meta.push(p.join(" · "));
        }
        let mut bar = toolbar::tools().push(
            icon_button("list-tree", "Contents (T)")
                .selected(self.toc)
                .on_press_maybe(self.ready().then_some(Msg::Toc)),
        );
        bar = bar.push(toolbar::title(
            &name,
            (!meta.is_empty()).then(|| meta.join(" · ")),
            Length::FillPortion(2),
        ));
        bar = bar.push(space().width(Length::FillPortion(3)));
        if !layout_in_menu {
            bar = bar
                .push(
                    segmented(
                        [
                            Segment::new(Flow::Paged, "Pages"),
                            Segment::new(Flow::Scrolled, "Scroll"),
                        ],
                        self.flow,
                    )
                    .size(ControlSize::Sm)
                    .on_change(Msg::Flow),
                )
                .push(toolbar::split());
        }
        if !size_in_menu {
            let s = &ewe::theme::tokens().size;
            bar = bar
                .push(icon_button("zoom-out", "Smaller text (Ctrl+−)").on_press(Msg::Font(-1)))
                .push(
                    container(
                        text(format!("{}%", self.font))
                            .size(s.font_s)
                            .class(ewe::theme::Text::Secondary),
                    )
                    .center_x(2.5 * s.space_md),
                )
                .push(icon_button("zoom-in", "Larger text (Ctrl++)").on_press(Msg::Font(1)));
        }
        bar = bar.push(menu_button(
            icon_button("ellipsis", "More"),
            self.more_menu(layout_in_menu, size_in_menu),
        ));
        toolbar::bar(bar.width(Length::Fill))
    }

    fn more_menu(&self, layout: bool, size: bool) -> ewe::widget::Menu<'_, Msg> {
        let mut m = menu();
        if layout {
            m = m.item(
                menu_item("Layout").icon("book-open").submenu(
                    menu()
                        .item(
                            menu_item("Pages")
                                .checked(self.flow == Flow::Paged)
                                .on_press(Msg::Flow(Flow::Paged)),
                        )
                        .item(
                            menu_item("Scroll")
                                .checked(self.flow == Flow::Scrolled)
                                .on_press(Msg::Flow(Flow::Scrolled)),
                        ),
                ),
            );
        }
        if size {
            m = m
                .item(
                    menu_item("Larger text")
                        .icon("zoom-in")
                        .shortcut(["Ctrl", "+"])
                        .on_press(Msg::Font(1)),
                )
                .item(
                    menu_item("Smaller text")
                        .icon("zoom-out")
                        .shortcut(["Ctrl", "−"])
                        .on_press(Msg::Font(-1)),
                );
        }
        if layout || size {
            m = m.divider();
        }
        let colours = [Theme::Auto, Theme::Light, Theme::Sepia, Theme::Dark]
            .into_iter()
            .fold(menu(), |m, t| {
                m.item(
                    menu_item(t.label())
                        .checked(self.theme == t)
                        .on_press(Msg::Theme(t)),
                )
            });
        m.item(menu_item("Page colours").icon("sun").submenu(colours))
            .divider()
            .item(
                menu_item("Go to the beginning")
                    .icon("arrow-up")
                    .shortcut(["Home"])
                    .on_press(Msg::Home),
            )
    }

    fn sidebar(&self, ctx: &Ctx) -> Element<'_, Msg> {
        let t = ewe::theme::tokens();
        let s = &t.size;
        let head = container(
            text("Contents")
                .size(s.font_s)
                .font(ewe::font::sans(ewe::font::weight(500))) // ewe-lint: allow
                .class(ewe::theme::Text::Secondary),
        )
        .center_x(Length::Fill)
        .padding(s.space_xs);
        let flat = self.info.as_ref().map(|i| i.toc_flat()).unwrap_or_default();
        let body: Element<'_, Msg> = if flat.is_empty() {
            container(empty_state("list-tree", "No contents").compact())
                .padding(s.space_xs)
                .width(Length::Fill)
                .into()
        } else {
            let current = self.current_entry();
            let rows: Vec<Element<'_, Msg>> = flat
                .iter()
                .enumerate()
                .map(|(i, (depth, item))| {
                    let here = current == Some(i);
                    let mut label = text(item.label.clone()).size(s.font_s).line_height(
                        ewe::iced::widget::text::LineHeight::Absolute(s.line_s.into()),
                    );
                    if here {
                        label = label.font(ewe::font::sans(ewe::font::weight(500))); // ewe-lint: allow
                    }
                    // `min-height: control-sm`: one line is that tall, more grow
                    let pad = s.space_xxs.max((s.control_sm - s.line_s) / 2.0);
                    let link = iced_button(label)
                        .class(toc_link(here))
                        .padding(Padding {
                            top: pad,
                            bottom: pad,
                            left: s.space_xs,
                            right: s.space_xs,
                        })
                        .width(Length::Fill)
                        .on_press_maybe(item.target.clone().map(|(sec, frag)| Msg::Go(sec, frag)));
                    row![space().width(s.icon_lg).height(s.icon_lg), link]
                        .spacing(s.space_xxs)
                        .align_y(Alignment::Center)
                        .padding(Padding {
                            left: *depth as f32 * s.space_md,
                            ..Padding::ZERO
                        })
                        .into()
                })
                .collect();
            scrollable(
                container(ewe::iced::widget::Column::with_children(rows)).padding(s.space_xs),
            )
            .height(Length::Fill)
            .into()
        };
        container(column![head, divider().full(), body])
            .class(style::raised())
            .width(self.side_width(ctx))
            .height(Length::Fill)
            .into()
    }

    /// A drawn stretch at its device size, or room for it.
    fn tile(&self, key: &DrawKey, w: f32, h: f32, scale: f32) -> Element<'_, Msg> {
        match self.tiles.get(key) {
            Some(c) => iced_image(c.handle.clone())
                .width(c.width as f32 / scale)
                .height(c.height as f32 / scale)
                .content_fit(ewe::iced::ContentFit::Fill)
                .into(),
            None => space().width(w).height(h).into(),
        }
    }

    fn paged(&self, ctx: &Ctx) -> Element<'_, Msg> {
        let t = ewe::theme::tokens();
        let s = &t.size;
        let st = self.stage(ctx);
        let f = frame::paged(st.width, st.height);
        let look = self.look.unwrap_or_else(|| self.look_for(ctx));
        let laid = self.laid.get(&self.section);
        let mut cols = row![].spacing(0).align_y(Alignment::Start);
        let mut x = 0.0;
        for (i, cx) in f.columns.iter().enumerate() {
            let cx = snap(*cx, ctx.scale);
            cols = cols.push(space().width((cx - x).max(0.0)).height(1));
            let page = laid.and_then(|l| l.pages.get(self.page + i)).copied();
            let stale = || {
                self.stale.get(i).cloned().flatten().map(|(h, w, ht)| {
                    Element::from(
                        iced_image(h)
                            .width(w as f32 / ctx.scale)
                            .height(ht as f32 / ctx.scale)
                            .content_fit(ewe::iced::ContentFit::Fill),
                    )
                })
            };
            let el = match page {
                Some((top, end))
                    if self.going.is_none()
                        && self
                            .tiles
                            .contains_key(&self.key_of(self.section, top, end - top)) =>
                {
                    let key = self.key_of(self.section, top, end - top);
                    self.tile(&key, look.width, end - top, ctx.scale)
                }
                Some((top, end)) => stale().unwrap_or_else(|| {
                    let key = self.key_of(self.section, top, end - top);
                    self.tile(&key, look.width, end - top, ctx.scale)
                }),
                None => stale().unwrap_or_else(|| space().width(look.width).height(1).into()),
            };
            cols = cols.push(el);
            x = cx + look.width;
        }
        let pages = container(cols)
            .padding(Padding {
                top: f.top,
                ..Padding::ZERO
            })
            .width(Length::Fill)
            .height(Length::Fill);
        let area = mouse_area(pages)
            .on_enter(Msg::Hover(true))
            .on_exit(Msg::Hover(false))
            .on_move(Msg::Pointer)
            .on_press(Msg::Click)
            .on_scroll(Msg::Wheel)
            .interaction(if self.over.is_some() {
                mouse::Interaction::Pointer
            } else {
                mouse::Interaction::default()
            });
        let mut layers = stack![area];
        if self.hover && laid.is_some() {
            let nav = |glyph: &'static str, d: i32| {
                iced_button(container(text(glyph).size(s.font_2xl)).center(s.control_xl))
                    .class(style::nav())
                    .padding(0)
                    .on_press(Msg::Turn(d))
            };
            layers = layers.push(
                container(
                    row![nav("‹", -1), space().width(Length::Fill), nav("›", 1)]
                        .align_y(Alignment::Center),
                )
                .padding(Padding {
                    left: s.space_md,
                    right: s.space_md,
                    ..Padding::ZERO
                })
                .center_y(Length::Fill)
                .width(Length::Fill),
            );
        }
        layers.into()
    }

    fn scrolled(&self, ctx: &Ctx) -> Element<'_, Msg> {
        let look = self.look.unwrap_or_else(|| self.look_for(ctx));
        let Some(laid) = self.laid.get(&self.section) else {
            return space().width(Length::Fill).height(Length::Fill).into();
        };
        let (now, next) = self.wanted(ctx);
        let mut shown: Vec<(DrawKey, f32, f32)> = now.into_iter().chain(next).collect();
        shown.sort_by(|a, b| a.1.total_cmp(&b.1));
        let mut col = column![space().height(frame::MARGIN)].width(Length::Fill);
        let mut y = 0.0;
        for (key, top, h) in shown {
            if top > y {
                col = col.push(space().height(top - y));
            }
            col = col
                .push(container(self.tile(&key, look.width, h, ctx.scale)).center_x(Length::Fill));
            y = top + h;
        }
        if laid.height > y {
            col = col.push(space().height(laid.height - y));
        }
        col = col.push(space().height(frame::MARGIN));
        let area = mouse_area(col)
            .on_move(Msg::Pointer)
            .on_press(Msg::Click)
            .on_exit(Msg::Hover(false))
            .interaction(if self.over.is_some() {
                mouse::Interaction::Pointer
            } else {
                mouse::Interaction::default()
            });
        scrollable(area)
            .id(scroll_id())
            .on_scroll(Msg::Scrolled)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

/// A logical position on whole device pixels (a tile drawn 1:1 stays sharp).
fn snap(x: f32, scale: f32) -> f32 {
    let scale = scale.max(0.5);
    (x * scale).round() / scale
}

/// The book's own page colour (0.8.1's `THEMES`): content, not chrome.
// ewe-lint: allow(raw-colour)
fn rgb(c: [u8; 3]) -> Color {
    Color::from_rgb8(c[0], c[1], c[2]) // ewe-lint: allow
}

/// `.bk-progress`: a `border-2` line in `surface-pressed`, the read share in `accent`.
fn progress_line<'a>(fraction: f32, width: f32) -> Element<'a, Msg> {
    let t = ewe::theme::tokens();
    let h = t.shape.border_2;
    let fill = container(
        space()
            .width((width * fraction.clamp(0.0, 1.0)).round())
            .height(h),
    )
    .class(ewe::theme::Container::custom(|th: &ewe::Theme| {
        ewe::iced::widget::container::Style {
            background: Some(ewe::theme::bg(th.tokens().color.accent)),
            ..Default::default()
        }
    }));
    container(fill)
        .class(ewe::theme::Container::custom(|th: &ewe::Theme| {
            ewe::iced::widget::container::Style {
                background: Some(ewe::theme::bg(th.tokens().color.surface_pressed)),
                ..Default::default()
            }
        }))
        .width(Length::Fill)
        .height(h)
        .into()
}

/// `.pdf-outline-link` (`.current`: `accent-text`).
fn toc_link(current: bool) -> ewe::theme::Button<'static> {
    ewe::theme::Button::custom(move |th: &ewe::Theme, status| {
        let tk = th.tokens();
        let c = &tk.color;
        let hover = matches!(
            status,
            ewe::iced::widget::button::Status::Hovered | ewe::iced::widget::button::Status::Pressed
        );
        ewe::iced::widget::button::Style {
            background: hover.then(|| ewe::theme::bg(c.surface_hover)),
            text_color: ewe::theme::color(if current {
                c.accent_text
            } else if hover {
                c.text_primary
            } else {
                c.text_secondary
            }),
            border: ewe::theme::rounded(tk.shape.secondary),
            shadow: Default::default(),
            snap: true,
        }
    })
}
