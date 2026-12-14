//! Pictures (`ImageView.tsx`): fit / actual size, zoom (wheel, keys) and pan
//! (drag), rotate, flip, a slideshow, ←/→ through the folder, an info panel
//! with EXIF, copy, set as wallpaper, move to Trash. Pictures are decoded on a
//! worker (`ewe_look::picture`: EXIF orientation, HEIC through the core's
//! viewable copy, SVG drawn into pixels) at the size the stage needs, and again
//! at full size once a zoom asks for more. `current` is the picture asked for,
//! `shown` the one on the stage: the next one is decoded off the stage and
//! swapped in with its size.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ewe::iced::keyboard::key::Named;
use ewe::iced::mouse::{self, ScrollDelta};
use ewe::iced::widget::canvas::{self, Frame, Geometry};
use ewe::iced::widget::{canvas as canvas_widget, mouse_area, stack};
use ewe::iced::{Point, Rectangle, Renderer, Subscription, Task, Vector};
use ewe::prelude::*;
use ewe::widget::{
    Handle, MenuAt, alert_dialog, button, column, container, icon_button, menu, menu_at,
    menu_button, menu_item, modal, row, scrollable, space, switch, text,
};
use ewe_look::picture::{self, Picture};
use ewe_viewer_core::files::{self, ImageInfo};
use ewe_viewer_core::flags;

use super::{Press, format, toolbar};
use crate::app::{Ctx, Out};
use crate::style;

const MIN_ZOOM: f32 = 0.05;
const MAX_ZOOM: f32 = 32.0;
/// `ImageView`'s bar tiers: under 640 the arrows, Fit, Rotate and Slideshow
/// leave it (the last three join ⋯); under 430 − / + and the meta line too.
const COMPACT_BELOW: f32 = 640.0; // ewe-lint: allow
const TINY_BELOW: f32 = 430.0; // ewe-lint: allow
/// The stage's padding around a fitted picture (`pad = 2 × 16`).
const FIT_PAD: f32 = 32.0; // ewe-lint: allow
/// A wheel notch (lines) vs a touchpad's stream (pixels): `smoothZoomFactor`.
const SMOOTH_ZOOM: f32 = 0.0048;

#[derive(Debug, Clone)]
pub struct Shown {
    pub path: PathBuf,
    pub handle: Handle,
    /// the decoded pixels' size
    pub width: u32,
    pub height: u32,
    /// the file's own size
    pub natural: (u32, u32),
    /// decoded at full size
    pub full: bool,
}

#[derive(Debug)]
pub struct ImageView {
    pub path: PathBuf,
    pub current: PathBuf,
    pub siblings: Vec<PathBuf>,
    pub shown: Option<Shown>,
    pub failed: bool,
    pub fit: bool,
    pub zoom: f32,
    pub pan: Vector,
    pub rotation: u32,
    pub flip_h: bool,
    pub flip_v: bool,
    pub info: bool,
    pub slideshow: bool,
    pub details: Option<ImageInfo>,
    pub mime: Option<(String, String)>,
    pub confirm_trash: bool,
    pub menu: bool,
    pub hover: bool,
    /// the `--zoom=` of the command line applies to the file it came with
    zoom_flag: Option<f32>,
    /// decodes asked for: (path, full)
    asked: Vec<(PathBuf, bool)>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Siblings(Vec<PathBuf>),
    Decoded(Box<picture::Decoded>, bool),
    Details(PathBuf, Box<ImageInfo>),
    Mime(PathBuf, String, String),
    Step(i32),
    First,
    Last,
    ZoomBy(i32, Option<Point>),
    ZoomTo(f32, Option<Point>),
    Fit,
    Actual,
    ToggleFit(Option<Point>),
    Pan(Vector),
    Rotate(u32),
    FlipH,
    FlipV,
    Info,
    Checker,
    Slideshow,
    Speed(u32),
    Tick,
    Copy,
    Copied(Result<(), String>),
    Wallpaper,
    WallpaperSet(Result<(), String>),
    OpenWith,
    /// "Send to <phone>" (the picture on the stage), and the ask for who is in reach.
    SendTo(crate::phone::Phone),
    AskPhones,
    AskTrash(bool),
    Trash,
    Trashed(PathBuf, Result<(), String>),
    Menu(bool),
    Hover(bool),
    Resized,
}

impl ImageView {
    pub fn new(path: PathBuf, flags: Vec<String>, ctx: &Ctx) -> (ImageView, Task<Msg>) {
        let zoom_flag = flags::number(&flags, "zoom")
            .filter(|z| *z > 0.0)
            .map(|z| (z as f32 / 100.0).clamp(MIN_ZOOM, MAX_ZOOM));
        let mut v = ImageView {
            current: path.clone(),
            path: path.clone(),
            siblings: vec![path.clone()],
            shown: None,
            failed: false,
            fit: true,
            zoom: 1.0,
            pan: Vector::ZERO,
            rotation: 0,
            flip_h: false,
            flip_v: false,
            info: flags::has(&flags, "info") || ctx.settings.image_info,
            slideshow: flags::has(&flags, "slideshow"),
            details: None,
            mime: None,
            confirm_trash: false,
            menu: false,
            hover: false,
            zoom_flag,
            asked: Vec::new(),
        };
        let p = path.clone();
        let siblings = crate::work::blocking(move || files::folder_images(&p).unwrap_or_default())
            .map(Msg::Siblings);
        let load = v.load_current(ctx);
        (v, Task::batch([siblings, load]))
    }

    /// The stage's size: the view less its bar and the info panel.
    fn stage(&self, ctx: &Ctx) -> ewe::iced::Size {
        let s = &ewe::theme::tokens().size;
        let info = if self.info {
            s.panel_sm.min(ctx.size.width * 0.5)
        } else {
            0.0
        };
        ewe::iced::Size::new(
            (ctx.size.width - info).max(1.0),
            (ctx.size.height - toolbar::height(true)).max(1.0),
        )
    }

    /// Ask for the current picture (at the stage's device size), its info and type.
    fn load_current(&mut self, ctx: &Ctx) -> Task<Msg> {
        let path = self.current.clone();
        let stage = self.stage(ctx);
        let max = ((stage.width.max(stage.height)) * ctx.scale).ceil() as u32;
        let mut tasks = vec![self.decode(path.clone(), Some(max.max(256)))];
        let p = path.clone();
        tasks.push(
            crate::work::blocking(move || files::image_info(&p))
                .map(move |i| Msg::Details(path.clone(), Box::new(i))),
        );
        let p = self.current.clone();
        tasks.push(
            crate::glib::call_or_default(move || {
                let m = ewe_app_core::mime::content_type(&p);
                (p, m.content_type, m.description)
            })
            .map(|(p, t, d)| Msg::Mime(p, t, d)),
        );
        Task::batch(tasks)
    }

    fn decode(&mut self, path: PathBuf, max: Option<u32>) -> Task<Msg> {
        let full = max.is_none();
        if self.asked.contains(&(path.clone(), full)) {
            return Task::none();
        }
        self.asked.push((path.clone(), full));
        picture::load(path, max).map(move |d| Msg::Decoded(Box::new(d), full))
    }

    fn fit_scale(&self, ctx: &Ctx) -> f32 {
        let Some(s) = &self.shown else { return 1.0 };
        let stage = self.stage(ctx);
        let (w, h) = (s.natural.0.max(1) as f32, s.natural.1.max(1) as f32);
        let (w, h) = if self.rotation % 180 == 90 {
            (h, w)
        } else {
            (w, h)
        };
        let sw = (stage.width - FIT_PAD).max(1.0);
        let sh = (stage.height - FIT_PAD).max(1.0);
        1f32.min(sw / w).min(sh / h)
    }

    pub fn scale(&self, ctx: &Ctx) -> f32 {
        if self.fit {
            self.fit_scale(ctx)
        } else {
            self.zoom
        }
    }

    /// Zoom to `next`, keeping the point under the cursor still.
    fn set_scale(&mut self, next: f32, at: Option<Point>, ctx: &Ctx) -> Task<Msg> {
        let clamped = next.clamp(MIN_ZOOM, MAX_ZOOM);
        let before = self.scale(ctx);
        if let Some(p) = at {
            let stage = self.stage(ctx);
            let ox = p.x - stage.width / 2.0 - self.pan.x;
            let oy = p.y - stage.height / 2.0 - self.pan.y;
            let k = clamped / before;
            self.pan = Vector::new(self.pan.x - ox * (k - 1.0), self.pan.y - oy * (k - 1.0));
        }
        self.fit = false;
        self.zoom = clamped;
        self.need_full(ctx)
    }

    /// The picture is drawn larger than it was decoded: decode it whole.
    fn need_full(&mut self, ctx: &Ctx) -> Task<Msg> {
        let Some(s) = &self.shown else {
            return Task::none();
        };
        if s.full {
            return Task::none();
        }
        let drawn = s.natural.0 as f32 * self.scale(ctx) * ctx.scale;
        if drawn > s.width as f32 + 1.0 {
            self.decode(s.path.clone(), None)
        } else {
            Task::none()
        }
    }

    fn step(&mut self, delta: i32, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        let n = self.siblings.len() as i32;
        if n < 2 {
            return Task::none();
        }
        let i = self
            .siblings
            .iter()
            .position(|p| *p == self.current)
            .unwrap_or(0) as i32;
        let next = self.siblings[((i + delta).rem_euclid(n)) as usize].clone();
        self.go(next, ctx, out)
    }

    fn go(&mut self, path: PathBuf, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        if path == self.current {
            return Task::none();
        }
        self.current = path.clone();
        self.failed = false;
        out.push(Out::Path(path.clone()));
        out.push(Out::Title(name_of(&path)));
        self.load_current(ctx)
    }

    fn settings_out(
        &self,
        ctx: &Ctx,
        out: &mut Vec<Out>,
        f: impl FnOnce(&mut crate::settings::Settings),
    ) {
        let mut s = ctx.settings.clone();
        f(&mut s);
        out.push(Out::Settings(s));
    }

    pub fn update(&mut self, msg: Msg, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        match msg {
            Msg::Siblings(list) => {
                self.siblings = if list.contains(&self.current) {
                    list
                } else {
                    let mut l = vec![self.current.clone()];
                    l.extend(list);
                    l
                };
                Task::none()
            }
            Msg::Decoded(d, full) => {
                self.asked.retain(|(p, f)| !(*p == d.path && *f == full));
                if d.path != self.current {
                    return Task::none();
                }
                match d.result {
                    Ok(Picture::Raster {
                        handle,
                        width,
                        height,
                        natural,
                    }) => {
                        let fresh = self.shown.as_ref().is_none_or(|s| s.path != d.path);
                        let (handle, width, height) =
                            transform(handle, width, height, self.flip_h, self.flip_v);
                        self.shown = Some(Shown {
                            path: d.path.clone(),
                            handle,
                            width,
                            height,
                            natural,
                            full: full || width >= natural.0,
                        });
                        if fresh {
                            ewe_app_core::trace::mark("ready");
                            self.fit = true;
                            self.zoom = 1.0;
                            self.pan = Vector::ZERO;
                            self.rotation = 0;
                            self.flip_h = false;
                            self.flip_v = false;
                            out.push(Out::Recent(
                                d.path.clone(),
                                self.mime.as_ref().map(|m| m.0.clone()),
                            ));
                            if d.path == self.path
                                && let Some(z) = self.zoom_flag.take()
                            {
                                self.fit = false;
                                self.zoom = z;
                                return self.need_full(ctx);
                            }
                        }
                        Task::none()
                    }
                    Err(_) => {
                        if !full {
                            self.shown = None;
                            self.failed = true;
                        }
                        Task::none()
                    }
                }
            }
            Msg::Details(p, i) => {
                if p == self.current {
                    self.details = Some(*i);
                }
                Task::none()
            }
            Msg::Mime(p, t, d) => {
                if p == self.current {
                    self.mime = Some((t, d));
                }
                Task::none()
            }
            Msg::Step(d) => self.step(d, ctx, out),
            Msg::First => match self.siblings.first().cloned() {
                Some(p) => self.go(p, ctx, out),
                None => Task::none(),
            },
            Msg::Last => match self.siblings.last().cloned() {
                Some(p) => self.go(p, ctx, out),
                None => Task::none(),
            },
            Msg::ZoomBy(d, at) => {
                let next = format::zoom_step(self.scale(ctx), d);
                self.set_scale(next, at, ctx)
            }
            Msg::ZoomTo(z, at) => self.set_scale(z, at, ctx),
            Msg::Fit => {
                self.fit = true;
                self.pan = Vector::ZERO;
                Task::none()
            }
            Msg::Actual => {
                self.fit = false;
                self.zoom = 1.0;
                self.pan = Vector::ZERO;
                self.need_full(ctx)
            }
            Msg::ToggleFit(at) => {
                if self.fit {
                    self.set_scale(1.0, at, ctx)
                } else {
                    self.fit = true;
                    self.pan = Vector::ZERO;
                    Task::none()
                }
            }
            Msg::Pan(d) => {
                self.pan += d;
                Task::none()
            }
            Msg::Rotate(by) => {
                self.rotation = (self.rotation + by) % 360;
                Task::none()
            }
            Msg::FlipH | Msg::FlipV => {
                if matches!(msg, Msg::FlipH) {
                    self.flip_h = !self.flip_h;
                } else {
                    self.flip_v = !self.flip_v;
                }
                if let Some(s) = self.shown.take() {
                    let (h, v) = (matches!(msg, Msg::FlipH), matches!(msg, Msg::FlipV));
                    let (handle, width, height) =
                        transform(s.handle.clone(), s.width, s.height, h, v);
                    self.shown = Some(Shown {
                        handle,
                        width,
                        height,
                        ..s
                    });
                }
                Task::none()
            }
            Msg::Info => {
                self.info = !self.info;
                let on = self.info;
                self.settings_out(ctx, out, |s| s.image_info = on);
                Task::none()
            }
            Msg::Checker => {
                let on = !ctx.settings.image_checker;
                self.settings_out(ctx, out, |s| s.image_checker = on);
                Task::none()
            }
            Msg::Slideshow => {
                self.slideshow = !self.slideshow;
                Task::none()
            }
            Msg::Speed(secs) => {
                self.settings_out(ctx, out, |s| s.slide_seconds = secs);
                Task::none()
            }
            Msg::Tick => {
                if self.slideshow && ctx.active {
                    self.step(1, ctx, out)
                } else {
                    Task::none()
                }
            }
            Msg::Copy => {
                let p = self.current.clone();
                let mime = self
                    .mime
                    .as_ref()
                    .map_or("image/png".to_string(), |m| m.0.clone());
                crate::work::blocking(move || files::copy_image(&p, &mime)).map(Msg::Copied)
            }
            Msg::Copied(r) => {
                out.push(match r {
                    Ok(()) => Out::Toast("Picture copied".into(), false),
                    Err(e) => Out::Toast(format!("Could not copy: {e}"), true),
                });
                Task::none()
            }
            Msg::Wallpaper => {
                let p = self.current.clone();
                crate::work::blocking(move || files::set_wallpaper(&p)).map(Msg::WallpaperSet)
            }
            Msg::WallpaperSet(r) => {
                out.push(match r {
                    Ok(()) => Out::Toast("Set as the wallpaper".into(), false),
                    Err(e) => Out::Toast(e, true),
                });
                Task::none()
            }
            Msg::OpenWith => {
                out.push(Out::OpenWith(self.current.clone()));
                Task::none()
            }
            Msg::SendTo(phone) => {
                out.push(Out::SendTo(phone, self.current.clone()));
                Task::none()
            }
            Msg::AskPhones => {
                out.push(Out::AskPhones);
                Task::none()
            }
            Msg::AskTrash(on) => {
                self.confirm_trash = on;
                Task::none()
            }
            Msg::Trash => {
                self.confirm_trash = false;
                let p = self.current.clone();
                crate::work::blocking(move || {
                    let r = files::trash(&p);
                    (p, r)
                })
                .map(|(p, r)| Msg::Trashed(p, r))
            }
            Msg::Trashed(p, Ok(())) => {
                out.push(Out::Toast(
                    format!("Moved {} to the Trash", name_of(&p)),
                    false,
                ));
                let i = self.siblings.iter().position(|x| *x == p).unwrap_or(0);
                self.siblings.retain(|x| *x != p);
                match self
                    .siblings
                    .get(i.min(self.siblings.len().saturating_sub(1)))
                    .cloned()
                {
                    Some(next) => self.go(next, ctx, out),
                    None => {
                        out.push(Out::Close);
                        Task::none()
                    }
                }
            }
            Msg::Trashed(_, Err(e)) => {
                out.push(Out::Toast(
                    format!("Could not move it to the Trash: {e}"),
                    true,
                ));
                Task::none()
            }
            Msg::Menu(on) => {
                self.menu = on;
                Task::none()
            }
            Msg::Hover(on) => {
                self.hover = on;
                Task::none()
            }
            Msg::Resized => Task::none(),
        }
    }

    pub fn key(&mut self, p: &Press, ctx: &Ctx, out: &mut Vec<Out>) -> Option<Task<Msg>> {
        if self.confirm_trash || self.menu {
            return None;
        }
        let msg = if p.ctrl() {
            match () {
                _ if p.is('=') || p.is('+') => Msg::ZoomBy(1, None),
                _ if p.is('-') => Msg::ZoomBy(-1, None),
                _ if p.is('0') => Msg::Fit,
                _ if p.is('1') => Msg::Actual,
                _ if p.is('c') => Msg::Copy,
                _ if p.is('i') => Msg::Info,
                _ => return None,
            }
        } else if p.captured {
            return None;
        } else {
            match () {
                _ if p.named(Named::ArrowRight)
                    || p.named(Named::PageDown)
                    || p.named(Named::Space)
                    || p.is('n')
                    || p.is('j') =>
                {
                    Msg::Step(1)
                }
                _ if p.named(Named::ArrowLeft)
                    || p.named(Named::PageUp)
                    || p.named(Named::Backspace)
                    || p.is('p')
                    || p.is('k') =>
                {
                    Msg::Step(-1)
                }
                _ if p.named(Named::Home) => Msg::First,
                _ if p.named(Named::End) => Msg::Last,
                _ if p.is('+') || p.is('=') => Msg::ZoomBy(1, None),
                _ if p.is('-') => Msg::ZoomBy(-1, None),
                _ if p.is('f') || p.is('0') => Msg::Fit,
                _ if p.is('1') => Msg::Actual,
                _ if p.is('r') => Msg::Rotate(if p.mods.shift() { 270 } else { 90 }),
                _ if p.is('h') => Msg::FlipH,
                _ if p.is('v') => Msg::FlipV,
                _ if p.is('i') => Msg::Info,
                _ if p.is('s') => Msg::Slideshow,
                _ if p.named(Named::Delete) => Msg::AskTrash(true),
                _ if p.named(Named::Escape) && self.slideshow => Msg::Slideshow,
                _ => return None,
            }
        };
        Some(self.update(msg, ctx, out))
    }

    pub fn subscription(&self, active: bool) -> Subscription<Msg> {
        if self.slideshow && active {
            let secs = SLIDE.with(|s| s.get());
            ewe::iced::time::every(Duration::from_secs(secs as u64)).map(|_| Msg::Tick)
        } else {
            Subscription::none()
        }
    }

    pub fn presenting(&self) -> bool {
        false
    }

    pub fn view(&self, ctx: Ctx) -> Element<'_, Msg> {
        SLIDE.with(|s| s.set(ctx.settings.slide_seconds.max(1)));
        let t = ewe::theme::tokens();
        let s = &t.size;
        let width = ctx.size.width;
        let compact = width < COMPACT_BELOW;
        let tiny = width < TINY_BELOW;
        let scale = self.scale(&ctx);
        let count = self.siblings.len();
        let index = self
            .siblings
            .iter()
            .position(|p| *p == self.current)
            .unwrap_or(0);

        // the bar
        let mut meta = Vec::new();
        if count > 1 {
            meta.push(format!("{} of {}", index + 1, count));
        }
        if let Some(d) = &self.details {
            meta.push(format::bytes(d.stat.size));
        }
        if let Some(sh) = &self.shown {
            meta.push(format!("{} × {}", sh.natural.0, sh.natural.1));
        }
        let title_w = if compact {
            Length::Fill
        } else {
            Length::FillPortion(2)
        };
        let mut bar = toolbar::tools().push(toolbar::title(
            &name_of(&self.current),
            (!tiny).then(|| meta.join(" · ")),
            title_w,
        ));
        if !compact {
            bar = bar.push(space().width(Length::FillPortion(3)));
            bar = bar
                .push(
                    icon_button("chevron-left", "Previous picture (←)")
                        .on_press_maybe((count > 1).then_some(Msg::Step(-1))),
                )
                .push(
                    icon_button("chevron-right", "Next picture (→)")
                        .on_press_maybe((count > 1).then_some(Msg::Step(1))),
                )
                .push(toolbar::split());
        }
        if !tiny {
            bar = bar.push(icon_button("zoom-out", "Zoom out (−)").on_press(Msg::ZoomBy(-1, None)));
        }
        let label = if self.fit && !compact {
            format!("Fit · {}", format::percent(scale))
        } else {
            format::percent(scale)
        };
        bar = bar.push(
            button(label)
                .ghost()
                .size(ControlSize::Sm)
                .on_press(if self.fit { Msg::Actual } else { Msg::Fit }),
        );
        if !tiny {
            bar = bar.push(icon_button("zoom-in", "Zoom in (+)").on_press(Msg::ZoomBy(1, None)));
        }
        if !compact {
            bar = bar
                .push(
                    icon_button("scan", "Fit to window (F)")
                        .selected(self.fit)
                        .on_press(Msg::Fit),
                )
                .push(toolbar::split())
                .push(icon_button("rotate-cw", "Rotate (R)").on_press(Msg::Rotate(90)))
                .push(
                    icon_button(
                        if self.slideshow { "pause" } else { "play" },
                        if self.slideshow {
                            "Stop the slideshow (S)"
                        } else {
                            "Slideshow (S)"
                        },
                    )
                    .selected(self.slideshow)
                    .on_press_maybe((count > 1).then_some(Msg::Slideshow)),
                );
        }
        bar = bar
            .push(
                icon_button("info", "Info (I)")
                    .selected(self.info)
                    .on_press(Msg::Info),
            )
            .push(
                // the pointer coming to ⋯ asks who is in reach ("Send to <phone>")
                mouse_area(menu_button(
                    icon_button("ellipsis", "More"),
                    self.more_menu(&ctx, compact),
                ))
                .on_enter(Msg::AskPhones),
            );
        let bar = toolbar::bar(bar.width(Length::Fill));

        // the stage
        let stage: Element<'_, Msg> = if self.failed {
            let words = match &self.mime {
                Some((t, _)) if t.contains("hei") => {
                    "This phone picture could not be converted: libheif (heif-dec) may be missing."
                        .to_string()
                }
                Some((_, d)) => format!("ewe Viewer cannot decode this {d}."),
                None => "ewe Viewer cannot decode this picture.".to_string(),
            };
            container(
                ewe::widget::empty_state("image", "This picture cannot be shown here")
                    .description(words)
                    .action(
                        button("Open with…")
                            .size(ControlSize::Sm)
                            .on_press(Msg::OpenWith),
                    ),
            )
            .center(Length::Fill)
            .into()
        } else {
            let sheet = canvas_widget(Stage {
                view: self,
                scale,
                checker: ctx.settings.image_checker,
            })
            .width(Length::Fill)
            .height(Length::Fill);
            // clipped in a layer: a zoomed picture stays in the stage
            let sheet = super::layer::layer(sheet);
            let mut layers = stack![sheet];
            if count > 1 && !self.slideshow && self.hover {
                let nav = |glyph: &'static str, d: i32| {
                    ewe::iced::widget::button(
                        container(text(glyph).size(s.font_2xl)).center(s.control_xl),
                    )
                    .class(style::nav())
                    .padding(0)
                    .on_press(Msg::Step(d))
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
            mouse_area(layers)
                .on_enter(Msg::Hover(true))
                .on_exit(Msg::Hover(false))
                .on_right_press(Msg::Menu(true))
                .into()
        };
        let stage = container(stage)
            .class(style::stage(self.slideshow, false))
            .width(Length::Fill)
            .height(Length::Fill)
            .clip(true);
        let stage = menu_at(
            stage,
            self.menu
                .then(|| (MenuAt::Pointer, self.more_menu(&ctx, compact))),
        )
        .on_close(Msg::Menu(false));
        let mut body = row![stage];
        if self.info {
            body = body
                .push(ewe::widget::vertical_divider())
                .push(self.info_panel(&ctx));
        }
        let page = column![bar, body.height(Length::Fill)];
        let dialog = self.confirm_trash.then(|| {
            alert_dialog(format!("Move {} to the Trash?", name_of(&self.current)))
                .description("You can bring it back from the Trash in ewe Files.")
                .secondary_action("Cancel", Msg::AskTrash(false))
                .primary_action("Move to Trash", Msg::Trash)
                .on_close(Msg::AskTrash(false))
        });
        modal(page, dialog)
    }

    fn more_menu(&self, ctx: &Ctx, compact: bool) -> ewe::widget::Menu<'_, Msg> {
        let mut m = menu();
        if compact {
            m = m
                .item(
                    menu_item(if self.fit {
                        "Actual size"
                    } else {
                        "Fit to window"
                    })
                    .icon("scan")
                    .shortcut([if self.fit { "1" } else { "F" }])
                    .on_press(if self.fit { Msg::Actual } else { Msg::Fit }),
                )
                .item(
                    menu_item("Rotate")
                        .icon("rotate-cw")
                        .shortcut(["R"])
                        .on_press(Msg::Rotate(90)),
                )
                .item(
                    menu_item(if self.slideshow {
                        "Stop the slideshow"
                    } else {
                        "Slideshow"
                    })
                    .icon(if self.slideshow { "pause" } else { "play" })
                    .shortcut(["S"])
                    .disabled(self.siblings.len() < 2)
                    .on_press(Msg::Slideshow),
                )
                .divider();
        }
        let speed = [2, 4, 6, 10, 20].into_iter().fold(menu(), |m, secs| {
            m.item(
                menu_item(format!("{secs} seconds"))
                    .checked(ctx.settings.slide_seconds == secs)
                    .on_press(Msg::Speed(secs)),
            )
        });
        let m = m
            .item(
                menu_item("Copy picture")
                    .icon("copy")
                    .shortcut(["Ctrl", "C"])
                    .on_press(Msg::Copy),
            )
            .item(
                menu_item("Set as wallpaper")
                    .icon("wallpaper")
                    .on_press(Msg::Wallpaper),
            )
            .item(
                menu_item("Open with…")
                    .icon("external-link")
                    .on_press(Msg::OpenWith),
            );
        // sendEntries([current()]): the picture on the stage
        super::send_items(m, ctx.phones, Some(&self.current), Msg::SendTo)
            .divider()
            .item(
                menu_item("Flip left–right")
                    .icon("flip-horizontal")
                    .shortcut(["H"])
                    .on_press(Msg::FlipH),
            )
            .item(
                menu_item("Flip top–bottom")
                    .icon("flip-vertical")
                    .shortcut(["V"])
                    .on_press(Msg::FlipV),
            )
            .item(
                menu_item(if ctx.settings.image_checker {
                    "Plain background"
                } else {
                    "Checkered background"
                })
                .icon("layout-grid")
                .on_press(Msg::Checker),
            )
            .divider()
            .item(menu_item("Slideshow speed").icon("play").submenu(speed))
            .divider()
            .item(
                menu_item("Move to Trash")
                    .icon("trash-2")
                    .shortcut(["Delete"])
                    .danger()
                    .on_press(Msg::AskTrash(true)),
            )
    }

    fn info_panel(&self, ctx: &Ctx) -> Element<'_, Msg> {
        let s = &ewe::theme::tokens().size;
        let mut rows: Vec<(String, String, bool)> = vec![(
            "Folder".into(),
            self.current
                .parent()
                .map_or("/".into(), |p| p.to_string_lossy().into_owned()),
            true,
        )];
        if let Some(d) = &self.details {
            rows.push(("Size".into(), format::bytes(d.stat.size), false));
            rows.push(("Changed".into(), long_date_ms(d.stat.modified), false));
        }
        if let Some((_, desc)) = &self.mime {
            rows.push(("Type".into(), desc.clone(), false));
        }
        if let Some(sh) = &self.shown {
            let (w, h) = sh.natural;
            let mp = w as u64 * h as u64;
            let extra = if mp >= 1_000_000 {
                format!(" ({} MP)", (mp as f64 / 100_000.0).round() / 10.0)
            } else {
                String::new()
            };
            rows.push((
                "Dimensions".into(),
                format!("{w} × {h} pixels{extra}"),
                false,
            ));
        }
        if let Some(e) = self.details.as_ref().and_then(|d| d.exif.as_ref()) {
            for (k, v) in exif_rows(e) {
                rows.push((k.into(), v, false));
            }
        }
        let grid = rows
            .into_iter()
            .fold(column![].spacing(s.space_xs), |c, (k, v, mono)| {
                let value = text(v).size(s.font_s);
                let value = if mono {
                    value.font(ewe::font::MONO)
                } else {
                    value
                };
                c.push(
                    row![
                        container(text(k).size(s.font_s).class(ewe::theme::Text::Muted))
                            .width(Length::FillPortion(2)),
                        container(value).width(Length::FillPortion(5)),
                    ]
                    .spacing(s.space_md),
                )
            });
        let mut col = column![
            styled(Type::BodyStrong, name_of(&self.current)).size(s.font_md),
            grid
        ]
        .spacing(s.space_md);
        if self.details.as_ref().is_some_and(|d| d.exif.is_none()) {
            col = col.push(
                text("No camera data in this picture.")
                    .size(s.font_s)
                    .class(ewe::theme::Text::Muted),
            );
        }
        col = col.push(
            row![
                switch(ctx.settings.image_checker).on_toggle(|_| Msg::Checker),
                text("Checkered background")
                    .size(s.font_s)
                    .class(ewe::theme::Text::Secondary),
            ]
            .spacing(s.space_s)
            .align_y(Alignment::Center),
        );
        container(scrollable(container(col).padding(s.space_md)))
            .class(style::raised())
            .width(s.panel_sm.min(ctx.size.width * 0.5))
            .height(Length::Fill)
            .into()
    }
}

thread_local! {
    /// The slideshow's speed for the subscription (it has no `Ctx`).
    static SLIDE: std::cell::Cell<u32> = const { std::cell::Cell::new(4) };
}

pub fn name_of(p: &Path) -> String {
    p.file_name().map_or_else(
        || p.to_string_lossy().into_owned(),
        |n| n.to_string_lossy().into_owned(),
    )
}

/// "December 13, 2026 at 10:25 PM" (`dateStyle: long, timeStyle: short`).
fn long_date_ms(ms: i64) -> String {
    use chrono::{Local, TimeZone};
    Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|d| d.format("%B %-d, %Y at %-I:%M %p").to_string())
        .unwrap_or_default()
}

/// The EXIF rows in plain words (`lib/exif.ts` `exifRows`).
pub fn exif_rows(e: &ewe_app_core::exif::ExifInfo) -> Vec<(&'static str, String)> {
    let trim = |n: f64| {
        let r = (n * 10.0).round() / 10.0;
        if r.fract() == 0.0 {
            format!("{}", r as i64)
        } else {
            format!("{r}")
        }
    };
    let mut rows = Vec::new();
    if let Some(d) = &e.date {
        let parsed = chrono::NaiveDateTime::parse_from_str(d, "%Y-%m-%d %H:%M:%S")
            .map(|t| t.format("%B %-d, %Y at %-I:%M %p").to_string())
            .unwrap_or_else(|_| d.clone());
        rows.push(("Taken", parsed));
    }
    let make = e.make.as_deref().unwrap_or("").trim();
    let model = e.model.as_deref().unwrap_or("").trim();
    let camera = match (make.is_empty(), model.is_empty()) {
        (true, true) => None,
        (false, true) => Some(make.to_string()),
        (true, false) => Some(model.to_string()),
        _ => {
            let first = make
                .split_whitespace()
                .next()
                .unwrap_or(make)
                .to_lowercase();
            Some(if model.to_lowercase().contains(&first) {
                model.to_string()
            } else {
                format!("{make} {model}")
            })
        }
    };
    if let Some(c) = camera {
        rows.push(("Camera", c));
    }
    if let Some(l) = &e.lens {
        rows.push(("Lens", l.clone()));
    }
    let mut exp = Vec::new();
    if let Some(x) = &e.exposure {
        exp.push(format!("{x} s"));
    }
    if let Some(f) = e.f_number {
        exp.push(format!("f/{}", trim(f)));
    }
    if let Some(i) = e.iso {
        exp.push(format!("ISO {i}"));
    }
    if !exp.is_empty() {
        rows.push(("Exposure", exp.join(" · ")));
    }
    if let Some(f) = e.focal_length {
        let mut line = format!("{} mm", trim(f));
        if let Some(f35) = e.focal_length_35mm
            && f35 as i64 != f.round() as i64
        {
            line.push_str(&format!(" ({f35} mm equivalent)"));
        }
        rows.push(("Focal length", line));
    }
    if let (Some(lat), Some(lon)) = (e.latitude, e.longitude) {
        let f = |v: f64, pos: &str, neg: &str| {
            format!("{:.5}° {}", v.abs(), if v >= 0.0 { pos } else { neg })
        };
        rows.push((
            "Location",
            format!("{}, {}", f(lat, "N", "S"), f(lon, "E", "W")),
        ));
    }
    if let Some(sw) = &e.software {
        rows.push(("Software", sw.clone()));
    }
    rows
}

/// Mirror an RGBA picture left–right and/or top–bottom.
fn transform(handle: Handle, w: u32, h: u32, flip_h: bool, flip_v: bool) -> (Handle, u32, u32) {
    if !flip_h && !flip_v {
        return (handle, w, h);
    }
    let Handle::Rgba { pixels, .. } = &handle else {
        return (handle, w, h);
    };
    let (wu, hu) = (w as usize, h as usize);
    let mut out = vec![0u8; wu * hu * 4];
    for y in 0..hu {
        let sy = if flip_v { hu - 1 - y } else { y };
        for x in 0..wu {
            let sx = if flip_h { wu - 1 - x } else { x };
            let (d, s) = ((y * wu + x) * 4, (sy * wu + sx) * 4);
            out[d..d + 4].copy_from_slice(&pixels[s..s + 4]);
        }
    }
    (Handle::from_rgba(w, h, out), w, h)
}

/// The stage: the picture at its scale, turned, moved by the pan; drags pan,
/// the wheel zooms at the pointer, a click toggles fit and 100 %.
struct Stage<'a> {
    view: &'a ImageView,
    scale: f32,
    checker: bool,
}

#[derive(Default)]
struct Drag {
    from: Option<Point>,
    last: Option<Point>,
    moved: bool,
}

impl canvas::Program<Msg, ewe::Theme> for Stage<'_> {
    type State = Drag;

    fn update(
        &self,
        state: &mut Drag,
        event: &canvas::Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Msg>> {
        use ewe::iced::mouse::Event as M;
        let at = cursor.position_in(bounds);
        match event {
            canvas::Event::Mouse(M::WheelScrolled { delta }) => {
                let at = at?;
                let msg = match delta {
                    ScrollDelta::Lines { y, .. } => {
                        if *y == 0.0 {
                            return None;
                        }
                        Msg::ZoomBy(if *y > 0.0 { 1 } else { -1 }, Some(at))
                    }
                    ScrollDelta::Pixels { y, .. } => {
                        Msg::ZoomTo(self.scale * (-*y * -SMOOTH_ZOOM).exp(), Some(at))
                    }
                };
                Some(canvas::Action::publish(msg).and_capture())
            }
            canvas::Event::Mouse(M::ButtonPressed(mouse::Button::Left)) => {
                let at = at?;
                state.from = Some(at);
                state.last = Some(at);
                state.moved = false;
                Some(canvas::Action::request_redraw().and_capture())
            }
            canvas::Event::Mouse(M::CursorMoved { .. }) => {
                let (last, now) = (
                    state.last?,
                    cursor.position_in(bounds).or(cursor.position())?,
                );
                let now = if cursor.position_in(bounds).is_some() {
                    now
                } else {
                    Point::new(now.x - bounds.x, now.y - bounds.y)
                };
                let d = now - last;
                state.last = Some(now);
                if let Some(from) = state.from
                    && from.distance(now) > 4.0
                {
                    state.moved = true;
                }
                Some(canvas::Action::publish(Msg::Pan(d)).and_capture())
            }
            canvas::Event::Mouse(M::ButtonReleased(mouse::Button::Left)) => {
                let from = state.from.take()?;
                state.last = None;
                if !state.moved {
                    return Some(canvas::Action::publish(Msg::ToggleFit(Some(from))));
                }
                Some(canvas::Action::request_redraw())
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &Drag,
        renderer: &Renderer,
        theme: &ewe::Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        if self.checker {
            let tk = theme.tokens();
            let cell = tk.size.space_md / 2.0;
            let c = ewe::theme::color(tk.color.surface_pressed);
            let (cols, rows) = (
                (bounds.width / cell) as usize + 1,
                (bounds.height / cell) as usize + 1,
            );
            for y in 0..rows {
                for x in (y % 2..cols).step_by(2) {
                    frame.fill_rectangle(
                        Point::new(x as f32 * cell, y as f32 * cell),
                        ewe::iced::Size::new(cell, cell),
                        c,
                    );
                }
            }
        }
        if let Some(sh) = &self.view.shown {
            let (w, h) = (
                sh.natural.0 as f32 * self.scale,
                sh.natural.1 as f32 * self.scale,
            );
            let c = Point::new(
                bounds.width / 2.0 + self.view.pan.x,
                bounds.height / 2.0 + self.view.pan.y,
            );
            let rect = Rectangle::new(
                Point::new(c.x - w / 2.0, c.y - h / 2.0),
                ewe::iced::Size::new(w, h),
            );
            let img = ewe::iced::advanced::image::Image::new(sh.handle.clone()).rotation(
                ewe::iced::Radians(self.view.rotation as f32 * std::f32::consts::PI / 180.0),
            );
            // clipped by the layer it is drawn in (view::layer)
            frame.draw_image(rect, img);
        }
        vec![frame.into_geometry()]
    }

    fn mouse_interaction(
        &self,
        state: &Drag,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        if state.from.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(bounds) {
            if self.view.fit {
                mouse::Interaction::ZoomIn
            } else {
                mouse::Interaction::Grab
            }
        } else {
            mouse::Interaction::default()
        }
    }
}
