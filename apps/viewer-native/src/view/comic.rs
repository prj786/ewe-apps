//! Comics (`ComicView.tsx`: CBZ / CBR / CB7 / CBT): the core lists and
//! extracts the pages (`ewe_viewer_core::comics`: zip in process, else bsdtar →
//! 7z → unar); each page is decoded on a worker at the size the stage shows it
//! (device pixels), the ones around the page in view kept (±6, and never more
//! than [`CACHE_BYTES`]). One page or a two-page spread (the cover on its own,
//! right to left for manga), fit page or fit width, the page field, the keys,
//! a click on the left or right half, one page per wheel notch or swipe; the
//! page remembered.

use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use ewe::iced::keyboard::key::Named;
use ewe::iced::mouse::ScrollDelta;
use ewe::iced::widget::{image as iced_image, mouse_area, responsive};
use ewe::iced::{ContentFit, Point, Subscription, Task};
use ewe::prelude::*;
use ewe::theme::{Container, bg, color, rounded, shadow};
use ewe::widget::{
    Handle, Segment, column, container, divider, empty_state, icon_button, indeterminate, row,
    scrollable, segmented, space, switch, text, text_field,
};
use ewe_viewer_core::comics::{self, ComicListing};
use ewe_viewer_core::flags;
use ewe_viewer_core::memory::Position;

use super::wheel::Stepper;
use super::{Press, toolbar};
use crate::app::{Ctx, Out};

/// Decoded pages kept, by bytes (what is in view is never let go).
pub const CACHE_BYTES: usize = 128 * 1024 * 1024;
/// Pages kept around the one in view (`ComicView.tsx`: "keep ~12 pages").
const KEEP: usize = 6;
/// Pages are decoded this much larger than the room is reckoned.
const SLACK: f32 = 1.05; // ewe-lint: allow
/// Read ahead of the page in view, in this order (`[1, 2, -1, -2, 3, 4]`).
const AHEAD: [i64; 6] = [1, 2, -1, -2, 3, 4];

fn page_field_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("viewer-comic-page")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    /// Fit page (`height`).
    Page,
    /// Fit width.
    Width,
}

impl Fit {
    fn parse(v: &str) -> Fit {
        if v == "width" { Fit::Width } else { Fit::Page }
    }
    fn name(self) -> &'static str {
        match self {
            Fit::Page => "height",
            Fit::Width => "width",
        }
    }
}

#[derive(Debug)]
pub enum Status {
    Loading,
    Ready,
    Failed(String),
}

/// A decoded page: its pixels at (at most) the size asked, its own size.
#[derive(Debug, Clone)]
pub struct Decoded {
    pub handle: Handle,
    pub width: u32,
    pub height: u32,
    pub natural: (u32, u32),
}

#[derive(Debug)]
struct Cached {
    page: Decoded,
    bytes: usize,
    used: u64,
}

#[derive(Debug)]
pub struct ComicView {
    pub path: PathBuf,
    flags: Vec<String>,
    pub status: Status,
    pub pages: Vec<String>,
    pub source: String,
    /// 1-based, as the toolbar says it.
    pub page: usize,
    page_text: String,
    pub spread: bool,
    pub cover_alone: bool,
    pub rtl: bool,
    pub fit: Fit,
    cache: HashMap<usize, Cached>,
    pending: HashSet<usize>,
    pub failed: HashSet<usize>,
    tick: u64,
    wheel: Stepper,
    pointer: Option<Point>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Listed(Result<Arc<ComicListing>, String>),
    /// A page decoded at (at most) this size, or why not.
    Decoded(usize, Result<Arc<Decoded>, String>),
    Go(usize),
    Next,
    Prev,
    PageInput(String),
    PageSubmit,
    Fit(Fit),
    Spread,
    CoverAlone(bool),
    Rtl(bool),
    Wheel(ScrollDelta),
    Pointer(Point),
    Click,
    Resized,
}

/// The archive's pages in reading order (an archive with none is an error).
pub fn listing(path: &std::path::Path) -> Result<Arc<ComicListing>, String> {
    comics::list(path).and_then(|l| {
        if l.pages.is_empty() {
            Err("No pages were found in this archive.".to_string())
        } else {
            Ok(Arc::new(l))
        }
    })
}

/// The bytes of page `name` decoded, made at most `max` (device px) on each
/// side, keeping its shape.
pub fn decode(
    path: &std::path::Path,
    name: &str,
    source: &str,
    max: (u32, u32),
) -> Result<Decoded, String> {
    use image::{DynamicImage, ImageDecoder, ImageReader};
    let bytes = comics::page(path, name, source)?;
    let mut decoder = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| e.to_string())?
        .into_decoder()
        .map_err(|e| e.to_string())?;
    let orientation = decoder
        .orientation()
        .unwrap_or(image::metadata::Orientation::NoTransforms);
    let mut img = DynamicImage::from_decoder(decoder).map_err(|e| e.to_string())?;
    img.apply_orientation(orientation);
    let natural = (img.width(), img.height());
    let (mw, mh) = (max.0.max(1), max.1.max(1));
    if img.width() > mw || img.height() > mh {
        // far bigger than shown: the fast box average; near it: bilinear
        let far = img.width() > 2 * mw && img.height() > 2 * mh;
        img = if far {
            img.thumbnail(mw, mh)
        } else {
            img.resize(mw, mh, image::imageops::FilterType::Triangle)
        };
    }
    let rgba = img.into_rgba8();
    let (width, height) = rgba.dimensions();
    Ok(Decoded {
        handle: Handle::from_rgba(width, height, rgba.into_raw()),
        width,
        height,
        natural,
    })
}

/// The pages shown for `page` (1-based) of `total`: `[n]`, or `[n, n + 1]` in
/// a spread (the cover alone when asked; spreads then start on even pages),
/// reversed right to left (`visible` in `ComicView.tsx`).
pub fn visible(
    page: usize,
    total: usize,
    spread: bool,
    cover_alone: bool,
    rtl: bool,
) -> Vec<usize> {
    let n = page;
    if !spread || total < 2 {
        return vec![n];
    }
    let offset = usize::from(cover_alone);
    if cover_alone && n == 1 {
        return vec![1];
    }
    let first = if (n - offset) % 2 == 1 { n } else { n - 1 };
    let left = first.max(1 + offset);
    let mut list: Vec<usize> = [left, left + 1]
        .into_iter()
        .filter(|p| *p >= 1 && *p <= total)
        .collect();
    if rtl {
        list.reverse();
    }
    list
}

/// `.cb-stage`: `neutral-950` behind the pages in both schemes.
fn stage_look() -> Container<'static> {
    Container::custom(|t: &ewe::Theme| ewe::iced::widget::container::Style {
        background: Some(bg(t.tokens().color.neutral_950)),
        text_color: Some(color(t.tokens().color.text_primary)),
        ..Default::default()
    })
}

/// `.cb-page`: `shadow-float` under the page.
fn page_look() -> Container<'static> {
    Container::custom(|t: &ewe::Theme| ewe::iced::widget::container::Style {
        shadow: shadow(t.tokens().shadow.float),
        ..Default::default()
    })
}

/// `.cb-page--empty`: `surface-raised`, `slight` radius.
fn empty_look() -> Container<'static> {
    Container::custom(|t: &ewe::Theme| ewe::iced::widget::container::Style {
        background: Some(bg(t.tokens().color.surface_raised)),
        text_color: Some(color(t.tokens().color.text_primary)),
        border: rounded(t.tokens().shape.slight),
        ..Default::default()
    })
}

/// `.cb-options`: `surface-raised`, `text-secondary`, small words.
fn options_look() -> Container<'static> {
    Container::custom(|t: &ewe::Theme| ewe::iced::widget::container::Style {
        background: Some(bg(t.tokens().color.surface_raised)),
        text_color: Some(color(t.tokens().color.text_secondary)),
        ..Default::default()
    })
}

impl ComicView {
    pub fn new(path: PathBuf, flags: Vec<String>, ctx: &Ctx) -> (ComicView, Task<Msg>) {
        let s = ctx.settings;
        let v = ComicView {
            spread: flags::has(&flags, "spread") || s.comic_spread,
            cover_alone: s.comic_cover_alone,
            rtl: s.comic_rtl,
            fit: Fit::parse(&s.comic_fit),
            path: path.clone(),
            flags,
            status: Status::Loading,
            pages: Vec::new(),
            source: "zip".into(),
            page: 1,
            page_text: "1".into(),
            cache: HashMap::new(),
            pending: HashSet::new(),
            failed: HashSet::new(),
            tick: 0,
            wheel: Stepper::pages(),
            pointer: None,
        };
        let list = ewe::desktop::blocking(move || listing(&path)).map(Msg::Listed);
        (v, list)
    }

    pub fn count(&self) -> usize {
        self.pages.len()
    }

    /// The pages in view now.
    pub fn shown(&self) -> Vec<usize> {
        visible(
            self.page,
            self.count(),
            self.spread,
            self.cover_alone,
            self.rtl,
        )
    }

    /// The room for the pages: the view less the bar, the options and the
    /// stage's padding (logical px).
    fn room(&self, ctx: &Ctx) -> (f32, f32) {
        let s = &ewe::theme::tokens().size;
        let mut h = ctx.size.height - toolbar::height(true) - 2.0 * s.space_s;
        if self.spread {
            h -= s.control_sm + 2.0 * s.space_xs + 1.0;
        }
        ((ctx.size.width - 2.0 * s.space_s).max(1.0), h.max(1.0))
    }

    /// The size (device px) a page is decoded for: the stage's room (half its
    /// width in a spread); fit width lets it be as tall as the width asks.
    fn target(&self, ctx: &Ctx) -> (u32, u32) {
        let (w, h) = self.room(ctx);
        let w = if self.shown().len() > 1 { w / 2.0 } else { w };
        // a little more than the room is reckoned at: never drawn up
        let k = ctx.scale.max(1.0) * SLACK;
        let (w, h) = ((w * k).ceil() as u32, (h * k).ceil() as u32);
        match self.fit {
            Fit::Page => (w, h),
            Fit::Width => (w, w.saturating_mul(4)),
        }
    }

    /// Whether `page`'s cached pixels are smaller than this stage can show.
    fn too_small(&self, page: usize, target: (u32, u32)) -> bool {
        self.cache.get(&page).is_some_and(|c| {
            let d = &c.page;
            let want_w = d.natural.0.min(target.0);
            let want_h = d.natural.1.min(target.1);
            d.width + 2 < want_w && d.height + 2 < want_h
        })
    }

    /// Ask the workers for the pages in view and the ones ahead.
    fn request(&mut self, ctx: &Ctx) -> Task<Msg> {
        if !matches!(self.status, Status::Ready) {
            return Task::none();
        }
        let target = self.target(ctx);
        let mut want: Vec<usize> = self.shown();
        for d in AHEAD {
            let p = self.page as i64 + d;
            if p >= 1 && (p as usize) <= self.count() {
                want.push(p as usize);
            }
        }
        let mut tasks = Vec::new();
        for p in want {
            if self.failed.contains(&p)
                || self.pending.contains(&p)
                || (self.cache.contains_key(&p) && !self.too_small(p, target))
            {
                continue;
            }
            let Some(name) = self.pages.get(p - 1).cloned() else {
                continue;
            };
            self.pending.insert(p);
            let (path, source) = (self.path.clone(), self.source.clone());
            tasks.push(
                ewe::desktop::blocking(move || decode(&path, &name, &source, target).map(Arc::new))
                    .map(move |r| Msg::Decoded(p, r)),
            );
        }
        Task::batch(tasks)
    }

    /// Let go of pages far from the one in view, then of the least recently
    /// used until the cache fits its budget (never one in view).
    fn trim(&mut self) {
        let shown: HashSet<usize> = self.shown().into_iter().collect();
        let page = self.page;
        self.cache
            .retain(|k, _| shown.contains(k) || k.abs_diff(page) <= KEEP);
        let mut total: usize = self.cache.values().map(|c| c.bytes).sum();
        if total <= CACHE_BYTES {
            return;
        }
        let mut old: Vec<(u64, usize)> = self
            .cache
            .iter()
            .filter(|(k, _)| !shown.contains(k))
            .map(|(k, c)| (c.used, *k))
            .collect();
        old.sort_unstable();
        for (_, k) in old {
            if total <= CACHE_BYTES {
                break;
            }
            if let Some(c) = self.cache.remove(&k) {
                total -= c.bytes;
            }
        }
    }

    /// The bytes the decoded pages hold (tests).
    pub fn cached_bytes(&self) -> usize {
        self.cache.values().map(|c| c.bytes).sum()
    }

    pub fn cached(&self) -> Vec<usize> {
        let mut v: Vec<usize> = self.cache.keys().copied().collect();
        v.sort_unstable();
        v
    }

    fn go(&mut self, n: usize, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        let n = n.clamp(1, self.count().max(1));
        self.page = n;
        self.page_text = n.to_string();
        if matches!(self.status, Status::Ready) {
            out.push(Out::Remember(
                self.path.clone(),
                Position {
                    page: Some(n as u32),
                    ..Default::default()
                },
            ));
        }
        self.trim();
        self.request(ctx)
    }

    fn settings(&self, ctx: &Ctx, out: &mut Vec<Out>) {
        let mut s = ctx.settings.clone();
        s.comic_spread = self.spread;
        s.comic_cover_alone = self.cover_alone;
        s.comic_rtl = self.rtl;
        s.comic_fit = self.fit.name().into();
        out.push(Out::Settings(s));
    }

    pub fn update(&mut self, msg: Msg, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        match msg {
            Msg::Listed(Ok(listing)) => {
                self.pages = listing.pages.clone();
                self.source = listing.source.clone();
                self.status = Status::Ready;
                out.push(Out::Recent(self.path.clone(), None));
                let saved = ctx.memory.position(&self.path).and_then(|p| p.page);
                let wanted = flags::number(&self.flags, "page")
                    .map(|n| n as i64)
                    .or(saved.map(i64::from))
                    .filter(|n| *n >= 1 && *n as usize <= self.count())
                    .unwrap_or(1) as usize;
                self.page = wanted;
                self.page_text = wanted.to_string();
                self.request(ctx)
            }
            Msg::Listed(Err(e)) => {
                self.status = Status::Failed(e);
                Task::none()
            }
            Msg::Decoded(p, r) => {
                self.pending.remove(&p);
                match r {
                    Ok(d) => {
                        // a late answer for a page that left keeps nothing
                        let near = p.abs_diff(self.page) <= KEEP || self.shown().contains(&p);
                        let bigger = self.cache.get(&p).is_none_or(|c| d.width >= c.page.width);
                        if near && bigger {
                            self.tick += 1;
                            let page = Arc::try_unwrap(d).unwrap_or_else(|a| (*a).clone());
                            let bytes = page.width as usize * page.height as usize * 4;
                            self.cache.insert(
                                p,
                                Cached {
                                    page,
                                    bytes,
                                    used: self.tick,
                                },
                            );
                            self.trim();
                        }
                    }
                    Err(_) => {
                        self.failed.insert(p);
                    }
                }
                Task::none()
            }
            Msg::Go(n) => self.go(n, ctx, out),
            Msg::Next => {
                let last = self.shown().into_iter().max().unwrap_or(self.page);
                if last < self.count() {
                    self.go(last + 1, ctx, out)
                } else {
                    Task::none()
                }
            }
            Msg::Prev => {
                let first = self.shown().into_iter().min().unwrap_or(self.page);
                let step = if self.spread { 2 } else { 1 };
                if first > 1 {
                    self.go(first.saturating_sub(step).max(1), ctx, out)
                } else {
                    Task::none()
                }
            }
            Msg::PageInput(t) => {
                self.page_text = t.chars().filter(char::is_ascii_digit).collect();
                Task::none()
            }
            Msg::PageSubmit => match self.page_text.parse::<usize>() {
                Ok(n) if n >= 1 => self.go(n, ctx, out),
                _ => {
                    self.page_text = self.page.to_string();
                    Task::none()
                }
            },
            Msg::Fit(f) => {
                self.fit = f;
                self.settings(ctx, out);
                self.request(ctx)
            }
            Msg::Spread => {
                self.spread = !self.spread;
                self.settings(ctx, out);
                self.trim();
                self.request(ctx)
            }
            Msg::CoverAlone(on) => {
                self.cover_alone = on;
                self.settings(ctx, out);
                self.request(ctx)
            }
            Msg::Rtl(on) => {
                self.rtl = on;
                self.settings(ctx, out);
                Task::none()
            }
            Msg::Wheel(delta) => {
                // fit width scrolls down the page; fit page turns them
                if self.fit == Fit::Width {
                    return Task::none();
                }
                match self.wheel.step(delta, Instant::now()) {
                    1 => self.update(Msg::Next, ctx, out),
                    -1 => self.update(Msg::Prev, ctx, out),
                    _ => Task::none(),
                }
            }
            Msg::Pointer(p) => {
                self.pointer = Some(p);
                Task::none()
            }
            Msg::Click => {
                if !matches!(self.status, Status::Ready) {
                    return Task::none();
                }
                // the stage's left half (the pointer is in the stage's own px)
                let left = self.pointer.is_some_and(|p| p.x < ctx.size.width / 2.0);
                let back = left != self.rtl;
                self.update(if back { Msg::Prev } else { Msg::Next }, ctx, out)
            }
            Msg::Resized => self.request(ctx),
        }
    }

    pub fn key(&mut self, p: &Press, ctx: &Ctx, out: &mut Vec<Out>) -> Option<Task<Msg>> {
        if p.ctrl() || p.mods.alt() || p.captured {
            return None;
        }
        let msg = match () {
            _ if p.named(Named::ArrowRight) => {
                if self.rtl {
                    Msg::Prev
                } else {
                    Msg::Next
                }
            }
            _ if p.named(Named::ArrowLeft) => {
                if self.rtl {
                    Msg::Next
                } else {
                    Msg::Prev
                }
            }
            _ if p.named(Named::Space) => {
                if p.mods.shift() {
                    Msg::Prev
                } else {
                    Msg::Next
                }
            }
            _ if p.named(Named::PageDown) || p.is('j') || p.is('n') => Msg::Next,
            _ if p.named(Named::PageUp) || p.named(Named::Backspace) || p.is('k') || p.is('p') => {
                Msg::Prev
            }
            _ if p.named(Named::Home) => Msg::Go(1),
            _ if p.named(Named::End) => Msg::Go(self.count()),
            _ if p.is('g') => return Some(ewe::focus::to(page_field_id())),
            _ if p.is('d') => Msg::Spread,
            _ if p.is('w') => Msg::Fit(if self.fit == Fit::Width {
                Fit::Page
            } else {
                Fit::Width
            }),
            _ => return None,
        };
        Some(self.update(msg, ctx, out))
    }

    pub fn subscription(&self, _active: bool) -> Subscription<Msg> {
        Subscription::none()
    }

    pub fn view(&self, ctx: Ctx) -> Element<'_, Msg> {
        let mut page = column![self.bar(&ctx)];
        if self.spread {
            page = page.push(self.options());
        }
        page.push(self.stage(&ctx)).into()
    }

    fn bar(&self, _ctx: &Ctx) -> Element<'_, Msg> {
        let s = &ewe::theme::tokens().size;
        let name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let mut meta = String::new();
        if self.count() > 0 {
            meta = format!("{} pages", self.count());
        }
        if self.source != "zip" && matches!(self.status, Status::Ready) {
            meta.push_str(&format!(" · read with {}", self.source));
        }
        let shown = self.shown();
        let first = shown.iter().copied().min().unwrap_or(1);
        let last = shown.iter().copied().max().unwrap_or(1);
        let field = container(
            text_field("", &self.page_text)
                .size(ControlSize::Sm)
                .id(page_field_id())
                .on_input(Msg::PageInput)
                .on_submit(Msg::PageSubmit),
        )
        .width(3.0 * s.space_md);
        let bar = toolbar::tools()
            .push(toolbar::title(
                &name,
                (!meta.is_empty()).then_some(meta),
                Length::FillPortion(2),
            ))
            .push(space().width(Length::FillPortion(3)))
            .push(
                icon_button("chevron-left", "Previous page")
                    .on_press_maybe((first > 1).then_some(Msg::Prev)),
            )
            .push(
                row![
                    field,
                    text(format!("of {}", self.count()))
                        .size(s.font_s)
                        .class(ewe::theme::Text::Muted)
                ]
                .spacing(s.space_xs)
                .align_y(Alignment::Center),
            )
            .push(
                icon_button("chevron-right", "Next page")
                    .on_press_maybe((last < self.count()).then_some(Msg::Next)),
            )
            .push(toolbar::split())
            .push(
                segmented(
                    [
                        Segment::new(Fit::Page, "Fit page"),
                        Segment::new(Fit::Width, "Fit width"),
                    ],
                    self.fit,
                )
                .size(ControlSize::Sm)
                .on_change(Msg::Fit),
            )
            .push(
                icon_button(
                    "columns-2",
                    if self.spread {
                        "One page (D)"
                    } else {
                        "Two-page spread (D)"
                    },
                )
                .selected(self.spread)
                .on_press(Msg::Spread),
            );
        toolbar::bar(bar.width(Length::Fill))
    }

    /// `.cb-options`: the cover on its own, right to left.
    fn options(&self) -> Element<'_, Msg> {
        let s = &ewe::theme::tokens().size;
        let words = |w: &'static str| text(w).size(s.font_s);
        let line = row![
            switch(self.cover_alone)
                .size(ControlSize::Sm)
                .on_toggle(Msg::CoverAlone),
            words("Cover on its own"),
            space().width(s.space_md - s.space_s),
            switch(self.rtl).size(ControlSize::Sm).on_toggle(Msg::Rtl),
            words("Right to left"),
        ]
        .spacing(s.space_s)
        .align_y(Alignment::Center);
        column![
            container(line)
                .class(options_look())
                .padding(Padding {
                    top: s.space_xs,
                    bottom: s.space_xs,
                    left: s.space_md,
                    right: s.space_md,
                })
                .width(Length::Fill),
            divider().full(),
        ]
        .into()
    }

    fn stage(&self, ctx: &Ctx) -> Element<'_, Msg> {
        let s = &ewe::theme::tokens().size;
        let inner: Element<'_, Msg> = match &self.status {
            Status::Loading => container(
                container(indeterminate().label("Opening the comic"))
                    .width(s.panel_sm.min(ctx.size.width * 0.6)),
            )
            .center(Length::Fill)
            .into(),
            Status::Failed(e) => {
                container(empty_state("images", "Could not open this comic").description(e.clone()))
                    .center(Length::Fill)
                    .into()
            }
            // laid out in the room the stage really has
            Status::Ready => responsive(move |room| self.pages_view(room)).into(),
        };
        let stage = container(inner)
            .class(stage_look())
            .padding(s.space_s)
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true);
        let area = mouse_area(stage).on_move(Msg::Pointer).on_press(Msg::Click);
        if self.fit == Fit::Page {
            area.on_scroll(Msg::Wheel).into()
        } else {
            area.into()
        }
    }

    /// The pages in view, side by side: fitted into the room (fit page) or as
    /// wide as it (fit width, scrolling down).
    fn pages_view(&self, room: ewe::iced::Size) -> Element<'_, Msg> {
        let (rw, rh) = (room.width.max(1.0), room.height.max(1.0));
        let shown = self.shown();
        let share = if shown.len() > 1 { rw / 2.0 } else { rw };
        let mut line = row![].spacing(0).align_y(Alignment::Center);
        for n in shown {
            let el: Element<'_, Msg> = match self.cache.get(&n) {
                Some(c) => {
                    let d = &c.page;
                    let (nw, nh) = (d.natural.0.max(1) as f32, d.natural.1.max(1) as f32);
                    // never wider than its share, never taller than the room
                    // (fit page); as wide as its share (fit width)
                    let (w, h) = match self.fit {
                        Fit::Page => {
                            // `max-width` / `max-height`: smaller, never larger
                            let k = (share / nw).min(rh / nh).min(1.0);
                            (nw * k, nh * k)
                        }
                        Fit::Width => (share, share * nh / nw),
                    };
                    container(
                        iced_image(d.handle.clone())
                            .width(w)
                            .height(h)
                            .content_fit(ContentFit::Fill),
                    )
                    .class(page_look())
                    .into()
                }
                None => {
                    let w = s_panel_md().min(share * 0.9).min(rw * 0.45);
                    let h = (w * 1.5).min(rh);
                    let body: Element<'_, Msg> = if self.failed.contains(&n) {
                        empty_state("circle-alert", format!("Page {n} could not be read"))
                            .compact()
                            .into()
                    } else {
                        indeterminate().label(format!("Loading page {n}")).into()
                    };
                    container(body)
                        .class(empty_look())
                        .padding(ewe::theme::tokens().size.space_lg)
                        .center_y(h)
                        .width(w)
                        .into()
                }
            };
            line = line.push(el);
        }
        match self.fit {
            Fit::Page => container(line).center(Length::Fill).into(),
            Fit::Width => scrollable(container(line).center_x(Length::Fill))
                .height(Length::Fill)
                .into(),
        }
    }
}

fn s_panel_md() -> f32 {
    ewe::theme::tokens().size.panel_md
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spreads_pair_the_pages_as_0_8_1() {
        // one page
        assert_eq!(visible(3, 12, false, true, false), vec![3]);
        // the cover alone, then 2–3, 4–5…
        assert_eq!(visible(1, 12, true, true, false), vec![1]);
        assert_eq!(visible(2, 12, true, true, false), vec![2, 3]);
        assert_eq!(visible(3, 12, true, true, false), vec![2, 3]);
        assert_eq!(visible(12, 12, true, true, false), vec![12]);
        // no lone cover: 1–2, 3–4…
        assert_eq!(visible(1, 12, true, false, false), vec![1, 2]);
        assert_eq!(visible(4, 12, true, false, false), vec![3, 4]);
        // right to left: the later page on the left
        assert_eq!(visible(2, 12, true, true, true), vec![3, 2]);
        // a book of one page never pairs
        assert_eq!(visible(1, 1, true, false, false), vec![1]);
    }
}
