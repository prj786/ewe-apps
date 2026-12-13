//! Album covers (`MusicView.tsx`'s `Cover`): the song's embedded picture or a
//! `cover.jpg` beside it (`ewe_app_core::cover`), decoded on a worker at the size it is
//! drawn and with its corners cut round in its own pixels — tiny-skia ignores an
//! image's border radius — and, without a picture, 0.8.1's gradient in the album's own
//! hue with the `music` glyph.
//!
//! **Who asks.** Lists and grids build only what is in view; a view that draws a cover
//! calls [`Covers::show`], which asks for what is missing through [`want`] (a channel:
//! views cannot send messages); [`subscription`] brings the wants back in batches and
//! [`Covers::wanted`] starts the decodes it has not started yet (ewe Files' thumbnails
//! work the same way). **What stays**: what the latest frame drew, and up to
//! [`BUDGET`] bytes of the rest; the longest undrawn goes first.
//!
//! The cover of the song playing is also written once to
//! `$XDG_CACHE_HOME/ewe-player/art/<md5 of the path>.<ext>` for MPRIS ([`art_file`],
//! 0.8.1's `cover_art_file`).

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, OnceLock};

use ewe::Element;
use ewe::iced::futures::{SinkExt, Stream};
use ewe::iced::gradient::Linear;
use ewe::iced::widget::{container, image as iced_image};
use ewe::iced::{Background, Color, Gradient, Radians, Subscription, Task};
use ewe::icon::icon;
use ewe::theme::{Container, Theme, rounded, shadow};
use ewe::widget::Handle;
use tokio::sync::mpsc;

use crate::app::Message;
use crate::style::{fade, ink};

/// The covers are decoded at twice the size they are drawn (sharp up to scale 2).
const DENSITY: f32 = 2.0;

/// Decoded cover pixels kept beyond what the latest frame drew.
pub const BUDGET: usize = 48 * 1024 * 1024;

/// A cover a view draws: the song that has it, its side and corner radius (logical
/// pixels, whole).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Want {
    pub path: String,
    pub side: u32,
    pub radius: u32,
}

impl Want {
    pub fn new(path: &str, side: f32, radius: f32) -> Want {
        Want {
            path: path.to_string(),
            side: side.round().max(1.0) as u32,
            radius: radius.round().max(0.0) as u32,
        }
    }
}

/// What a worker answered: the pixels and their bytes, or none (no picture, or one
/// that does not decode).
#[derive(Debug, Clone)]
pub struct Loaded {
    pub want: Want,
    pub art: Option<(Handle, usize)>,
}

// ---------------------------------------------------------------------------
// The wants channel
// ---------------------------------------------------------------------------

struct Chan {
    tx: mpsc::UnboundedSender<Want>,
    rx: Mutex<Option<mpsc::UnboundedReceiver<Want>>>,
}

fn chan() -> &'static Chan {
    static CHAN: OnceLock<Chan> = OnceLock::new();
    CHAN.get_or_init(|| {
        let (tx, rx) = mpsc::unbounded_channel();
        Chan {
            tx,
            rx: Mutex::new(Some(rx)),
        }
    })
}

/// A cover in view is missing (called while views are built).
pub fn want(w: Want) {
    let _ = chan().tx.send(w);
}

/// The wants, batched: everything that queued up since the last batch.
pub fn subscription() -> Subscription<Vec<Want>> {
    Subscription::run(stream)
}

fn stream() -> impl Stream<Item = Vec<Want>> {
    ewe::iced::stream::channel(
        4,
        async |mut out: ewe::iced::futures::channel::mpsc::Sender<Vec<Want>>| {
            let rx = chan().rx.lock().ok().and_then(|mut g| g.take());
            let Some(mut rx) = rx else {
                return std::future::pending().await;
            };
            while let Some(first) = rx.recv().await {
                let mut batch = vec![first];
                while let Ok(w) = rx.try_recv() {
                    batch.push(w);
                }
                batch.sort();
                batch.dedup();
                if out.send(batch).await.is_err() {
                    break;
                }
            }
        },
    )
}

// ---------------------------------------------------------------------------
// The cache
// ---------------------------------------------------------------------------

/// The decoded covers and when each was last drawn.
#[derive(Debug)]
pub struct Covers {
    /// what each want shows (`None`: no picture) → its bytes, the tick it was drawn at
    map: HashMap<Want, (Option<Handle>, usize, Cell<u64>)>,
    pending: HashSet<Want>,
    bytes: usize,
    clock: Cell<u64>,
    seen: u64,
    floor: u64,
    budget: usize,
}

impl Default for Covers {
    fn default() -> Self {
        Covers::with_budget(BUDGET)
    }
}

impl Covers {
    pub fn with_budget(budget: usize) -> Covers {
        Covers {
            map: HashMap::new(),
            pending: HashSet::new(),
            bytes: 0,
            clock: Cell::new(0),
            seen: 0,
            floor: 0,
            budget,
        }
    }

    fn tick(&self) -> u64 {
        let t = self.clock.get() + 1;
        self.clock.set(t);
        t
    }

    /// The cover for `w` when it is decoded; asks (once) for one that is not.
    pub fn show(&self, w: Want) -> Option<Handle> {
        match self.map.get(&w) {
            Some((art, _, t)) => {
                t.set(self.tick());
                art.clone()
            }
            None => {
                if !self.pending.contains(&w) {
                    want(w);
                }
                None
            }
        }
    }

    /// Whether `w` was looked at and has no picture (the placeholder stays).
    pub fn missing(&self, w: &Want) -> bool {
        matches!(self.map.get(w), Some((None, _, _)))
    }

    /// Start decoding what the views asked for and is neither here nor on its way.
    pub fn wanted(&mut self, wants: Vec<Want>) -> Task<Vec<Loaded>> {
        if self.clock.get() > self.seen {
            self.floor = self.seen;
        }
        let fresh: Vec<Want> = wants
            .into_iter()
            .filter(|w| !self.map.contains_key(w) && self.pending.insert(w.clone()))
            .collect();
        self.seen = self.clock.get();
        if fresh.is_empty() {
            return Task::none();
        }
        // a few workers, each a share of the batch
        let workers = 4.min(fresh.len());
        let mut shares: Vec<Vec<Want>> = vec![Vec::new(); workers];
        for (i, w) in fresh.into_iter().enumerate() {
            shares[i % workers].push(w);
        }
        Task::batch(shares.into_iter().map(|share| {
            ewe::desktop::blocking(move || {
                share
                    .into_iter()
                    .map(|want| {
                        let art = decode(&want);
                        Loaded { want, art }
                    })
                    .collect::<Vec<_>>()
            })
        }))
    }

    /// Keep what a worker decoded; let go of the longest undrawn beyond the budget.
    pub fn loaded(&mut self, done: Vec<Loaded>) {
        for l in done {
            self.pending.remove(&l.want);
            let (art, size) = match l.art {
                Some((h, n)) => (Some(h), n),
                None => (None, 0),
            };
            let t = self.tick();
            if let Some((_, old, _)) = self.map.insert(l.want, (art, size, Cell::new(t))) {
                self.bytes -= old;
            }
            self.bytes += size;
        }
        self.trim();
        self.seen = self.clock.get();
    }

    fn trim(&mut self) {
        if self.bytes <= self.budget {
            return;
        }
        let mut old: Vec<(u64, Want)> = self
            .map
            .iter()
            .filter(|(_, (_, n, t))| *n > 0 && t.get() <= self.floor)
            .map(|(w, (_, _, t))| (t.get(), w.clone()))
            .collect();
        old.sort();
        for (_, w) in old {
            if self.bytes <= self.budget {
                break;
            }
            if let Some((_, n, _)) = self.map.remove(&w) {
                self.bytes -= n;
            }
        }
    }

    /// Decoded pixels held (tests, measurements).
    pub fn bytes(&self) -> usize {
        self.bytes
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    /// A rescan found changed files: decode again what is asked next.
    pub fn clear(&mut self) {
        self.map.clear();
        self.bytes = 0;
    }
}

/// The song's picture, cut to fill a square of `side` and rounded (on a worker).
pub fn decode(w: &Want) -> Option<(Handle, usize)> {
    let cover = ewe_app_core::cover::find(Path::new(&w.path))?;
    let img = image::load_from_memory(&cover.bytes).ok()?;
    let side = ((w.side as f32) * DENSITY).round().max(1.0) as u32;
    let mut rgba = img
        .resize_to_fill(side, side, image::imageops::FilterType::Triangle)
        .into_rgba8();
    round_corners(&mut rgba, w.radius as f32 * DENSITY);
    let (width, height) = rgba.dimensions();
    let bytes = width as usize * height as usize * 4;
    Some((Handle::from_rgba(width, height, rgba.into_raw()), bytes))
}

/// The corners outside a circle of `radius` made transparent, the edge smoothed.
pub fn round_corners(img: &mut image::RgbaImage, radius: f32) {
    let (w, h) = (img.width(), img.height());
    let r = radius.min(w as f32 / 2.0).min(h as f32 / 2.0);
    if r <= 0.0 {
        return;
    }
    let reach = (r.ceil() as u32).min(w).min(h);
    // each corner: its circle's centre and the square of pixels it may cut
    for (left, top) in [(true, true), (false, true), (true, false), (false, false)] {
        let cx = if left { r } else { w as f32 - r };
        let cy = if top { r } else { h as f32 - r };
        let xs = if left { 0..reach } else { w - reach..w };
        let ys = if top { 0..reach } else { h - reach..h };
        for y in ys {
            for x in xs.clone() {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                // only outside the circle's centre towards the corner
                let beyond_x = if left { px < cx } else { px > cx };
                let beyond_y = if top { py < cy } else { py > cy };
                if !(beyond_x && beyond_y) {
                    continue;
                }
                let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt();
                let cover = (r - d + 0.5).clamp(0.0, 1.0);
                if cover < 1.0 {
                    let p = img.get_pixel_mut(x, y);
                    p[3] = (p[3] as f32 * cover).round() as u8;
                }
            }
        }
    }
}

/// The cover of `path` as a `file://` URL for MPRIS: written once to
/// `$XDG_CACHE_HOME/ewe-player/art/<md5 of the path>.<ext>` (again when the song is
/// newer than it). A worker calls it.
pub fn art_file(path: &str) -> Option<String> {
    let p = Path::new(path);
    let cover = ewe_app_core::cover::find(p)?;
    let ext = match cover.mime.as_str() {
        "image/png" => "png",
        "image/webp" => "webp",
        _ => "jpg",
    };
    // libewe's thumbnail name is the MD5 of what it is given, in hex, `.png`
    let name = ewe::widget::image::thumbnail_name(path);
    let hash = name.trim_end_matches(".png");
    let dir = ewe_app_core::xdg::cache_home()
        .join("ewe-player")
        .join("art");
    std::fs::create_dir_all(&dir).ok()?;
    let file = dir.join(format!("{hash}.{ext}"));
    let fresh = std::fs::metadata(&file)
        .and_then(|m| m.modified())
        .ok()
        .zip(std::fs::metadata(p).and_then(|m| m.modified()).ok())
        .map(|(art, src)| art >= src)
        .unwrap_or(false);
    if !fresh {
        std::fs::write(&file, &cover.bytes).ok()?;
    }
    Some(ewe_app_core::xdg::file_uri(&file))
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// `hsl(h s% l%)` → a colour. The covers without a picture are 0.8.1's
/// `linear-gradient(135deg, hsl(h 45% 38%), hsl(h + 40 50% 22%))`: a colour of the
/// album's own (its title's hue), not a role — the design's, not a token's.
// (the lint reads this return type as a Color literal)
// ewe-lint: allow
fn hsl(h: f32, s: f32, l: f32) -> Color {
    let h = h.rem_euclid(360.0) / 360.0;
    let q = if l < 0.5 {
        l * (1.0 + s)
    } else {
        l + s - l * s
    };
    let p = 2.0 * l - q;
    let channel = |t: f32| {
        let t = t.rem_euclid(1.0);
        if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        }
    };
    // the placeholder's generated hue
    // ewe-lint: allow
    Color::from_rgb(channel(h + 1.0 / 3.0), channel(h), channel(h - 1.0 / 3.0))
}

/// How a cover sits on the page.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    pub side: f32,
    pub radius: f32,
    /// `shadow-sm` (tiles, the bar) or `shadow-float` (the album's and the song's
    /// page); none in rows
    pub shadow: Option<bool>,
}

/// A cover: the picture when it is decoded, else the gradient in `label`'s hue with
/// the `music` glyph (also while the picture is on its way, as 0.8.1's `<img>` loaded
/// over it).
pub fn cover<'a>(
    covers: &Covers,
    path: Option<&str>,
    label: &str,
    look: Look,
    glyph: &'a str,
) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let shade = look.shadow.map(|float| {
        if float {
            shadow(tk.shadow.float)
        } else {
            shadow(tk.shadow.sm)
        }
    });
    let art = path.and_then(|p| covers.show(Want::new(p, look.side, look.radius)));
    if let Some(handle) = art {
        let picture = iced_image(handle)
            .width(look.side)
            .height(look.side)
            .filter_method(iced_image::FilterMethod::Linear);
        return container(picture)
            .width(look.side)
            .height(look.side)
            .class(Container::custom(move |_: &Theme| container::Style {
                border: rounded(look.radius),
                shadow: shade.unwrap_or_default(),
                ..Default::default()
            }))
            .into();
    }
    let h = crate::music::library::hue(label) as f32;
    let radius = look.radius;
    container(
        icon(glyph)
            .px(tk.size.icon_md)
            .into_text()
            .class(ink(fade(tk.color.neutral_0, 0.7))),
    )
    .center(look.side)
    .class(Container::custom(move |_: &Theme| container::Style {
        background: Some(Background::Gradient(Gradient::Linear(
            Linear::new(Radians(3.0 * std::f32::consts::FRAC_PI_4))
                .add_stop(0.0, hsl(h, 0.45, 0.38))
                .add_stop(1.0, hsl(h + 40.0, 0.50, 0.22)),
        ))),
        border: rounded(radius),
        shadow: shade.unwrap_or_default(),
        ..Default::default()
    }))
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_are_cut_round_and_smooth() {
        let mut img = image::RgbaImage::from_pixel(40, 40, image::Rgba([200, 100, 50, 255]));
        round_corners(&mut img, 10.0);
        assert_eq!(img.get_pixel(0, 0)[3], 0, "the corner itself is gone");
        assert_eq!(img.get_pixel(39, 39)[3], 0);
        assert_eq!(img.get_pixel(20, 20)[3], 255, "the middle stays");
        assert_eq!(
            img.get_pixel(0, 20)[3],
            255,
            "the edges between corners stay"
        );
        // on the arc: partly there (smoothed)
        let edge = img.get_pixel(1, 5)[3];
        assert!(edge > 0 && edge < 255, "{edge}");
        // a circle (artists)
        let mut c = image::RgbaImage::from_pixel(20, 20, image::Rgba([1, 2, 3, 255]));
        round_corners(&mut c, 10.0);
        for (x, y) in [(1, 1), (18, 1), (1, 18), (18, 18)] {
            assert_eq!(c.get_pixel(x, y)[3], 0, "{x},{y}");
        }
        assert!(c.get_pixel(10, 0)[3] > 200);
        assert_eq!(c.get_pixel(10, 10)[3], 255);
    }

    #[test]
    fn hsl_matches_css() {
        // hsl(0 100% 50%) is red; hsl(120 100% 25%) is #008000
        let red = hsl(0.0, 1.0, 0.5);
        assert!((red.r - 1.0).abs() < 1e-4 && red.g.abs() < 1e-4 && red.b.abs() < 1e-4);
        let green = hsl(120.0, 1.0, 0.25);
        assert!(green.r.abs() < 1e-4 && (green.g - 0.5).abs() < 1e-4);
    }

    #[test]
    fn the_cache_keeps_what_was_drawn_and_lets_go_of_the_rest() {
        let mut c = Covers::with_budget(100);
        let w = |p: &str| Want::new(p, 32.0, 4.0);
        let px = |n| Some((Handle::from_rgba(1, 1, vec![0; 4]), n));
        c.loaded(vec![
            Loaded {
                want: w("/a"),
                art: px(60),
            },
            Loaded {
                want: w("/b"),
                art: px(60),
            },
        ]);
        // both just arrived: nothing drawn yet, so the floor keeps them until a frame
        assert!(c.bytes() <= 120);
        // a frame draws /b only; the next load trims /a
        let _ = c.show(w("/b"));
        let _ = c.wanted(Vec::new());
        c.loaded(vec![Loaded {
            want: w("/c"),
            art: None,
        }]);
        assert!(c.show(w("/b")).is_some());
        assert!(c.missing(&w("/c")));
    }
}
