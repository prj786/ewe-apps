//! Word documents (`DocxView.tsx`): the document as pages, the way
//! docx-preview drew them (`ewe-office`'s converter → `ewe-html`'s Blitz),
//! paper in both themes on `surface-sunken`, `space-md` around and between them;
//! zoom 50–200 % in docx-preview's steps (`docxZoom`, remembered; Ctrl + / − / 0;
//! the gap and the pages scale, the padding around them does not, as CSS
//! `zoom` did), where you were (`scroll` in positions.json), links (`http(s)`
//! and `mailto:` open outside, `#bookmark`s scroll), Print (Ctrl+P).
//!
//! The document is converted and laid out once on the HTML worker; pages are
//! painted there in tiles at the zoom and the screen's scale, newest asked
//! first, only what is in view (± a screen), into a cache bounded by bytes —
//! a zoom shows the last tiles stretched until the new ones are in.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;

use ewe::iced::widget::scrollable::{AbsoluteOffset, Viewport};
use ewe::iced::widget::{image as iced_image, mouse_area};
use ewe::iced::{Point, Size, Task, mouse};
use ewe::prelude::*;
use ewe::widget::{Handle, column, container, empty_state, icon_button, scrollable, space, text};
use ewe_html::{Engine, Layout, Rect, Tile, TileKey};
use ewe_viewer_core::memory::Position;

use crate::app::{Ctx, Out};
use crate::style;
use crate::view::{Press, format, toolbar};

/// docx-preview's zoom steps (`ZOOMS`), percent.
pub const ZOOMS: [u32; 10] = [50, 67, 75, 90, 100, 110, 125, 150, 175, 200];
/// A tile is this many CSS px of a page, top to bottom.
const TILE: f32 = 512.0; // ewe-lint: allow
/// Painted tiles kept, by bytes (what is in view is never let go).
const CACHE_BYTES: usize = 96 * 1024 * 1024;

/// The next step from `zoom` (`stepZoom`: an unknown zoom counts as 100 %).
pub fn step(zoom: u32, delta: i32) -> u32 {
    let i = ZOOMS.iter().position(|z| *z == zoom).unwrap_or(4) as i32;
    ZOOMS[(i + delta).clamp(0, ZOOMS.len() as i32 - 1) as usize]
}

#[derive(Debug)]
struct Cached {
    handle: Handle,
    bytes: usize,
    used: u64,
}

#[derive(Debug)]
pub struct DocxView {
    pub path: PathBuf,
    pub zoom: u32,
    size: u64,
    engine: Option<Engine>,
    pub layout: Option<Result<Arc<Layout>, String>>,
    cache: HashMap<TileKey, Cached>,
    pending: HashSet<TileKey>,
    tick: u64,
    offset: (f32, f32),
    viewport: Option<Size>,
    /// The page and the point (CSS px in the page) under the pointer.
    hover: Option<(usize, Point)>,
    printing: bool,
    /// Each page's own size in CSS px (the converter's), for print.
    paper: Arc<std::sync::Mutex<Vec<(f32, f32)>>>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Size(u64),
    Opened(Box<Result<Layout, String>>),
    Painted(TileKey, Option<Arc<Tile>>),
    Scrolled(Viewport),
    Resized,
    Zoom(i32),
    ZoomReset,
    Move(usize, Point),
    Leave,
    Click,
    Print,
    Printed(Result<(), String>),
    /// A link opened outside (`false`: nothing answered).
    Linked(bool),
}

fn scroll_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("viewer-docx")
}

impl DocxView {
    pub fn new(path: PathBuf, ctx: &Ctx) -> (DocxView, Task<Msg>) {
        let s = &ewe::theme::tokens().size;
        let page = ewe_office::docx::Page {
            family: "Geist".into(),
            font_px: s.font_md,
            line_px: s.line_md,
            radius_px: ewe::theme::tokens().shape.slight,
        };
        // the page's own font (Geist, as the kit's CSS gave docx-preview): the app
        // gave the engine its faces at start; a test's window may not have
        ewe_html::add_faces(ewe::font::FILES);
        let p = path.clone();
        let paper = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sizes = paper.clone();
        let (engine, opened) = Engine::open(move || {
            let html = ewe_office::docx::convert(&p, &page)?;
            if let Ok(mut s) = sizes.lock() {
                *s = html.pages.clone();
            }
            let width = html
                .pages
                .iter()
                .map(|(w, _)| *w)
                .fold(1.0, f32::max)
                .ceil();
            Ok(ewe_html::Job {
                html: html.html,
                width,
                boxes: vec!["section.docx".into()],
            })
        });
        let p = path.clone();
        let size = ewe::desktop::blocking(move || std::fs::metadata(&p).map_or(0, |m| m.len()))
            .map(Msg::Size);
        let zoom = if ZOOMS.contains(&ctx.settings.docx_zoom) {
            ctx.settings.docx_zoom
        } else {
            100
        };
        (
            DocxView {
                path,
                zoom,
                size: 0,
                engine: Some(engine),
                layout: None,
                cache: HashMap::new(),
                pending: HashSet::new(),
                tick: 0,
                offset: (0.0, 0.0),
                viewport: None,
                hover: None,
                printing: false,
                paper,
            },
            Task::batch([size, Task::future(opened).map(|r| Msg::Opened(Box::new(r)))]),
        )
    }

    fn pages(&self) -> &[Rect] {
        match &self.layout {
            Some(Ok(l)) => &l.boxes,
            _ => &[],
        }
    }

    fn z(&self) -> f32 {
        self.zoom as f32 / 100.0
    }

    /// Each page's top in the scrolled column, and the column's height.
    fn tops(&self) -> (Vec<f32>, f32) {
        let s = &ewe::theme::tokens().size;
        let z = self.z();
        let mut y = s.space_md;
        let mut tops = Vec::new();
        for (i, p) in self.pages().iter().enumerate() {
            if i > 0 {
                y += s.space_md * z;
            }
            tops.push(y);
            y += p.h * z;
        }
        (tops, y + s.space_md)
    }

    fn stage(&self, ctx: &Ctx) -> Size {
        self.viewport.unwrap_or(Size::new(
            ctx.size.width,
            (ctx.size.height - ewe::theme::tokens().size.bar_height).max(0.0),
        ))
    }

    /// The tiles of a page: (key without the scale, its height in CSS px).
    fn tiles_of(p: &Rect) -> Vec<((i32, i32, i32, i32), f32)> {
        let (x, y, w) = (p.x.round() as i32, p.y.round() as i32, p.w.round() as i32);
        let h = p.h.round();
        let mut out = Vec::new();
        let mut t = 0.0;
        while t < h {
            let th = TILE.min(h - t);
            out.push(((x, y + t as i32, w, th as i32), th));
            t += TILE;
        }
        out
    }

    fn s100(&self, ctx: &Ctx) -> u32 {
        (self.z() * ctx.scale * 100.0).round() as u32
    }

    /// Ask the worker for the tiles in view (± a screen) at this zoom.
    fn request(&mut self, ctx: &Ctx) -> Task<Msg> {
        let Some(engine) = &self.engine else {
            return Task::none();
        };
        if !matches!(self.layout, Some(Ok(_))) {
            return Task::none();
        }
        let z = self.z();
        let s100 = self.s100(ctx);
        let stage = self.stage(ctx);
        let (tops, _) = self.tops();
        let (from, to) = (
            self.offset.1 - stage.height,
            self.offset.1 + 2.0 * stage.height,
        );
        let mut wanted = Vec::new();
        let mut tasks = Vec::new();
        let pages = self.pages().to_vec();
        for (i, p) in pages.iter().enumerate() {
            let top = tops[i];
            if top + p.h * z < from || top > to {
                continue;
            }
            let mut y = top;
            for ((x, ty, w, h), th) in Self::tiles_of(p) {
                let key = (x, ty, w, h, s100);
                if y + th * z >= from && y <= to {
                    wanted.push(key);
                    if !self.cache.contains_key(&key) && self.pending.insert(key) {
                        tasks.push(
                            Task::future(engine.paint(key))
                                .map(move |t| Msg::Painted(key, t.map(Arc::new))),
                        );
                    }
                }
                y += th * z;
            }
        }
        engine.want(wanted);
        Task::batch(tasks)
    }

    fn trim(&mut self, ctx: &Ctx) {
        let mut total: usize = self.cache.values().map(|c| c.bytes).sum();
        if total <= CACHE_BYTES {
            return;
        }
        let s100 = self.s100(ctx);
        let mut old: Vec<(bool, u64, TileKey)> = self
            .cache
            .iter()
            .map(|(k, c)| (k.4 == s100, c.used, *k))
            .collect();
        // other zooms first, then the least recently painted
        old.sort();
        for (_, _, k) in old {
            if total <= CACHE_BYTES {
                break;
            }
            if let Some(c) = self.cache.remove(&k) {
                total -= c.bytes;
            }
        }
    }

    fn set_zoom(&mut self, zoom: u32, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        if zoom == self.zoom {
            return Task::none();
        }
        // keep the same place of the document at the top
        let old = self.z();
        self.zoom = zoom;
        let mut s = ctx.settings.clone();
        s.docx_zoom = zoom;
        out.push(Out::Settings(s));
        let pad = ewe::theme::tokens().size.space_md;
        let y = ((self.offset.1 - pad).max(0.0) / old * self.z() + pad).max(0.0);
        self.offset.1 = y;
        Task::batch([
            ewe::iced::widget::operation::scroll_to(
                scroll_id(),
                AbsoluteOffset {
                    x: Some(self.offset.0),
                    y: Some(y),
                },
            ),
            self.request(ctx),
        ])
    }

    fn link_at(&self) -> Option<&str> {
        let (page, p) = self.hover?;
        let l = self.layout.as_ref()?.as_ref().ok()?;
        let r = l.boxes.get(page)?;
        l.link_at(r.x + p.x, r.y + p.y)
    }

    pub fn update(&mut self, msg: Msg, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        match msg {
            Msg::Size(n) => {
                self.size = n;
                Task::none()
            }
            Msg::Opened(r) => {
                let ok = r.is_ok();
                self.layout = Some(r.map(Arc::new));
                if !ok {
                    self.engine = None;
                    return Task::none();
                }
                out.push(Out::Recent(
                    self.path.clone(),
                    Some(
                        "application/vnd.openxmlformats-officedocument.wordprocessingml.document"
                            .into(),
                    ),
                ));
                let mut tasks = vec![self.request(ctx)];
                if let Some(frac) = ctx.memory.position(&self.path).and_then(|p| p.scroll) {
                    tasks.push(ewe::iced::widget::operation::snap_to(
                        scroll_id(),
                        ewe::iced::widget::scrollable::RelativeOffset {
                            x: None,
                            y: Some(frac as f32),
                        },
                    ));
                }
                Task::batch(tasks)
            }
            Msg::Painted(key, tile) => {
                self.pending.remove(&key);
                if let Some(t) = tile {
                    let t = Arc::try_unwrap(t).unwrap_or_else(|a| (*a).clone());
                    self.tick += 1;
                    let first = self.cache.is_empty();
                    self.cache.insert(
                        key,
                        Cached {
                            bytes: t.rgba.len(),
                            handle: Handle::from_rgba(t.width, t.height, t.rgba),
                            used: self.tick,
                        },
                    );
                    if first {
                        ewe_app_core::trace::mark("ready");
                    }
                    self.trim(ctx);
                }
                Task::none()
            }
            Msg::Scrolled(v) => {
                let o = v.absolute_offset();
                self.offset = (o.x, o.y);
                self.viewport = Some(Size::new(v.bounds().width, v.bounds().height));
                let frac = v.relative_offset().y;
                if frac.is_finite() {
                    out.push(Out::Remember(
                        self.path.clone(),
                        Position {
                            scroll: Some(frac as f64),
                            ..Default::default()
                        },
                    ));
                }
                self.request(ctx)
            }
            Msg::Resized => {
                self.viewport = None;
                self.request(ctx)
            }
            Msg::Zoom(d) => self.set_zoom(step(self.zoom, d), ctx, out),
            Msg::ZoomReset => self.set_zoom(100, ctx, out),
            Msg::Move(page, p) => {
                let z = self.z();
                self.hover = Some((page, Point::new(p.x / z, p.y / z)));
                Task::none()
            }
            Msg::Leave => {
                self.hover = None;
                Task::none()
            }
            Msg::Click => {
                let Some(href) = self.link_at().map(str::to_string) else {
                    return Task::none();
                };
                if let Some(id) = href.strip_prefix('#') {
                    let Some(Ok(l)) = &self.layout else {
                        return Task::none();
                    };
                    let Some(a) = l.anchors.get(id) else {
                        return Task::none();
                    };
                    // the anchor's page, and where in it
                    let (tops, _) = self.tops();
                    let Some(i) = l.boxes.iter().position(|b| a.y >= b.y && a.y < b.y + b.h) else {
                        return Task::none();
                    };
                    let y = tops[i] + (a.y - l.boxes[i].y) * self.z();
                    return ewe::iced::widget::operation::scroll_to(
                        scroll_id(),
                        AbsoluteOffset {
                            x: None,
                            y: Some(y),
                        },
                    );
                }
                if ewe_viewer_core::files::is_external(&href) {
                    return ewe::desktop::blocking(move || {
                        ewe_viewer_core::files::open_external(&href)
                    })
                    .map(|r| Msg::Linked(r.is_ok()));
                }
                Task::none()
            }
            Msg::Print => {
                if self.printing {
                    return Task::none();
                }
                let (Some(engine), Some(Ok(l))) = (&self.engine, &self.layout) else {
                    return Task::none();
                };
                self.printing = true;
                let name = self
                    .path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let paper = self
                    .paper
                    .lock()
                    .map(|p| p.iter().map(|(_, h)| *h).collect())
                    .unwrap_or_default();
                super::print::print(engine, l.boxes.clone(), paper, name).map(Msg::Printed)
            }
            Msg::Linked(ok) => {
                if !ok {
                    out.push(Out::Toast("Could not open the link".into(), true));
                }
                Task::none()
            }
            Msg::Printed(r) => {
                self.printing = false;
                if let Err(e) = r {
                    out.push(Out::Toast(e, true));
                }
                Task::none()
            }
        }
    }

    pub fn key(&mut self, p: &Press, ctx: &Ctx, out: &mut Vec<Out>) -> Option<Task<Msg>> {
        if !p.ctrl() {
            return None;
        }
        let msg = match () {
            _ if p.is('=') || p.is('+') => Msg::Zoom(1),
            _ if p.is('-') => Msg::Zoom(-1),
            _ if p.is('0') => Msg::ZoomReset,
            _ if p.letter == Some('p') => Msg::Print,
            _ => return None,
        };
        Some(self.update(msg, ctx, out))
    }

    pub fn view(&self, ctx: Ctx) -> Element<'_, Msg> {
        let t = ewe::theme::tokens();
        let s = &t.size;
        let name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let n = self.pages().len();
        let mut meta = format::bytes(self.size);
        if n > 0 {
            meta.push_str(&format!(" · {n} {}", if n == 1 { "page" } else { "pages" }));
        }
        let bar = toolbar::tools()
            .push(toolbar::title(&name, Some(meta), Length::FillPortion(2)))
            .push(space().width(Length::FillPortion(3)))
            .push(icon_button("zoom-out", "Zoom out (Ctrl+−)").on_press(Msg::Zoom(-1)))
            .push(
                container(
                    text(format!("{}%", self.zoom))
                        .size(s.font_s)
                        .class(ewe::theme::Text::Secondary),
                )
                .center_x(2.5 * s.space_md),
            )
            .push(icon_button("zoom-in", "Zoom in (Ctrl++)").on_press(Msg::Zoom(1)))
            .push(icon_button("printer", "Print (Ctrl+P)").on_press(Msg::Print))
            .width(Length::Fill);
        let body: Element<'_, Msg> = match &self.layout {
            Some(Err(e)) => container(
                empty_state("file-text", "Could not open this document").description(e.clone()),
            )
            .center(Length::Fill)
            .into(),
            None => space().width(Length::Fill).height(Length::Fill).into(),
            Some(Ok(_)) => self.pages_view(&ctx),
        };
        let stage = container(body)
            .class(style::stage(false, false))
            .width(Length::Fill)
            .height(Length::Fill);
        column![toolbar::bar(bar), stage].into()
    }

    /// The pages in a scrollable: those in view painted, the rest their size.
    fn pages_view(&self, ctx: &Ctx) -> Element<'_, Msg> {
        let s = &ewe::theme::tokens().size;
        let z = self.z();
        let s100 = self.s100(ctx);
        let stage = self.stage(ctx);
        let (tops, total) = self.tops();
        let (from, to) = (
            self.offset.1 - stage.height,
            self.offset.1 + 2.0 * stage.height,
        );
        let widest = self.pages().iter().map(|p| p.w).fold(0.0, f32::max) * z;
        let width = (widest + 2.0 * s.space_md).max(stage.width);
        let link = self.link_at().is_some();
        let mut col = column![].spacing(0).width(width);
        let mut y = 0.0;
        for (i, p) in self.pages().iter().enumerate() {
            let top = tops[i];
            if top > y {
                col = col.push(space().width(1).height(top - y));
            }
            let (pw, ph) = (p.w * z, p.h * z);
            let in_view = top + ph >= from && top <= to;
            let mut sheet = column![].spacing(0).width(pw).height(ph);
            if in_view {
                for ((x, ty, w, h), th) in Self::tiles_of(p) {
                    let key = (x, ty, w, h, s100);
                    // this zoom's tile, else any painting of it stretched (a zoom never blanks it)
                    let handle = self.cache.get(&key).map(|c| &c.handle).or_else(|| {
                        self.cache
                            .iter()
                            .filter(|(k, _)| (k.0, k.1, k.2, k.3) == (x, ty, w, h))
                            .max_by_key(|(_, c)| c.used)
                            .map(|(_, c)| &c.handle)
                    });
                    let tile: Element<'_, Msg> = match handle {
                        Some(hd) => iced_image(hd.clone())
                            .width(pw)
                            .height(th * z)
                            .content_fit(ewe::iced::ContentFit::Fill)
                            .into(),
                        None => space().width(pw).height(th * z).into(),
                    };
                    sheet = sheet.push(tile);
                }
            }
            let page = container(sheet).class(style::paper(false));
            let page = mouse_area(page)
                .on_move(move |p| Msg::Move(i, p))
                .on_exit(Msg::Leave)
                .on_press(Msg::Click)
                .interaction(if link {
                    mouse::Interaction::Pointer
                } else {
                    mouse::Interaction::Text
                });
            col = col.push(container(page).center_x(width));
            y = top + ph;
        }
        if total > y {
            col = col.push(space().width(1).height(total - y));
        }
        scrollable(col)
            .id(scroll_id())
            .direction(ewe::iced::widget::scrollable::Direction::Both {
                vertical: Default::default(),
                horizontal: Default::default(),
            })
            .on_scroll(Msg::Scrolled)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zoom_steps_as_docx_preview() {
        assert_eq!(step(100, 1), 110);
        assert_eq!(step(100, -1), 90);
        assert_eq!(step(200, 1), 200);
        assert_eq!(step(50, -1), 50);
        // an unknown zoom counts as 100 %
        assert_eq!(step(123, 1), 110);
    }
}
