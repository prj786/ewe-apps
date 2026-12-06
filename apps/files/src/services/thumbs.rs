//! Thumbnails. Pictures are decoded by libewe's `Images` (worker threads, the
//! freedesktop cache read first). Video, audio and HEIC go through
//! `ewe-app-core::thumbs::generate` on a worker — it writes the freedesktop cache
//! like the old app's media server did — and the PNG is decoded there too. A
//! PDF's first page (the grid's tiles only, as 0.7.0 drew it) is the cache's
//! when it has one, else drawn by poppler on the PDF thread (`pdf::thumbnail`:
//! after the look's pages, the newest asked first, the file closed right after)
//! and stored in the cache for the next listing. Nothing decodes on the UI
//! thread. [`Thumbs`] keeps both, bounded.
//!
//! **Who asks.** The virtual list builds only the rows in view, in `layout`, where
//! no message can be sent — so a row builder calls [`Thumbs::show`], which asks
//! for what is missing through [`want`]; that goes down a channel, and
//! [`subscription`] brings the wants back to `update` in batches
//! ([`Message::ThumbsWanted`](crate::app::Message)), which starts the loads it
//! has not started yet. No clock, no message per frame.
//!
//! **What stays.** Every [`Thumbs::show`] stamps the entry it draws with a tick
//! of a counter. When the cache is over its bound it lets go of what was drawn
//! longest ago — never of what the latest pass drew (the ticks above `floor`):
//! a window full of more pictures than the bound holds keeps them all instead
//! of evicting one with the next for ever (≥ ~1000 tiles at 64 MB). libewe's own
//! budget is not used (it can only see when a picture was loaded, not drawn).
//!
//! **Which file.** A row's `(mtime, size)` is the thumbnail's stamp: a media
//! thumbnail is kept per path, stamp and cache size; a picture's entries are
//! let go when a row shows the file newer than what they were made from (only
//! newer: two panes that disagree about a file for a moment never take it from
//! each other).

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use ewe::iced::futures::{SinkExt, Stream};
use ewe::iced::{Subscription, Task};
use ewe::widget::{Handle, ImageLoaded, ImageSource, ImageState, Images, ThumbSize};
use ewe_app_core::thumbs;
use tokio::sync::mpsc;

use crate::model::FileKind;

/// What a thumbnail is made from: the row's `mtime` (ms) and size.
pub type Stamp = (i64, u64);

/// A thumbnail a row needs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Want {
    pub path: PathBuf,
    pub kind: FileKind,
    /// The pixels the row draws it at, in device pixels (the window's scale
    /// applied).
    pub px: u32,
    pub stamp: Stamp,
}

impl Want {
    /// Pictures: the libewe image source (the cache size that covers `px`).
    pub fn source(&self) -> ImageSource {
        ImageSource::thumbnail(&self.path, ThumbSize::for_px(self.px as f32, 1.0))
    }

    /// Media: the key of its handle (the freedesktop size it is made at).
    fn media_key(&self) -> MediaKey {
        MediaKey {
            path: self.path.clone(),
            stamp: self.stamp,
            px: thumbs::size_dir(self.px).1,
        }
    }
}

impl PartialOrd for Want {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Want {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (&self.path, self.px, self.stamp).cmp(&(&other.path, other.px, other.stamp))
    }
}

/// A media thumbnail: the file, the stamp it was made for, the cache size.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct MediaKey {
    pub path: PathBuf,
    pub stamp: Stamp,
    pub px: u32,
}

/// What a worker answered.
#[derive(Debug, Clone)]
pub enum Loaded {
    Picture(ImageLoaded),
    /// The thumbnail's pixels (decoded on the worker: a PNG handle would be
    /// decoded by the software renderer on the UI thread, again each time a
    /// row comes back into view) and their size in bytes; `None`: none.
    Media(MediaKey, Option<(Handle, usize)>),
    /// Not made, and not failed: let go from the PDF queue. Its row asks again
    /// when it is drawn again.
    Skipped(MediaKey),
}

// ---------------------------------------------------------------------------
// The wants channel
// ---------------------------------------------------------------------------

struct Chan {
    #[cfg_attr(test, allow(dead_code))]
    tx: mpsc::UnboundedSender<Want>,
    rx: Mutex<Option<mpsc::UnboundedReceiver<Want>>>,
}

static CHAN: OnceLock<Chan> = OnceLock::new();

fn chan() -> &'static Chan {
    CHAN.get_or_init(|| {
        let (tx, rx) = mpsc::unbounded_channel();
        Chan {
            tx,
            rx: Mutex::new(Some(rx)),
        }
    })
}

#[cfg(test)]
thread_local! {
    /// Tests: each test thread's own wants (tests run side by side).
    static TEST_WANTS: std::cell::RefCell<Vec<Want>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A row in view needs this thumbnail (called while views are built).
pub fn want(w: Want) {
    #[cfg(test)]
    TEST_WANTS.with(|t| t.borrow_mut().push(w));
    #[cfg(not(test))]
    let _ = chan().tx.send(w);
}

/// Tests: every want this thread sent so far (the subscription is not running).
#[cfg(test)]
pub fn drain_wants() -> Vec<Want> {
    TEST_WANTS.with(|t| std::mem::take(&mut *t.borrow_mut()))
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

/// Decoded picture pixels kept (libewe's default budget), beyond what the
/// latest pass drew.
pub const PICTURE_BUDGET: usize = 64 * 1024 * 1024;

/// Decoded media thumbnail pixels kept, beyond what the latest pass drew.
pub const MEDIA_BUDGET: usize = 32 * 1024 * 1024;

/// The app's thumbnails: pictures (libewe `Images`) and media handles, with
/// what was drawn when.
#[derive(Debug)]
pub struct Thumbs {
    /// Decoding and the decoded pictures; it never trims by itself.
    images: Images,
    /// Every picture source asked for → the tick it was last drawn at.
    pictures: HashMap<ImageSource, Cell<u64>>,
    /// The stamp each picture's entries were made from (the newest seen).
    stamps: HashMap<PathBuf, Stamp>,
    /// Media thumbnails → (what it shows, its bytes, the tick it was last
    /// drawn at).
    media: HashMap<MediaKey, (ImageState, usize, Cell<u64>)>,
    media_bytes: usize,
    /// Media thumbnails a worker is making.
    pending: HashSet<MediaKey>,
    /// Advanced by every draw.
    clock: Cell<u64>,
    /// The clock when the last update that touched the cache ended.
    seen: u64,
    /// Ticks above it were drawn by the latest pass: they stay.
    floor: u64,
    budget: usize,
    media_budget: usize,
}

impl Default for Thumbs {
    fn default() -> Self {
        Thumbs::with_bounds(PICTURE_BUDGET, MEDIA_BUDGET)
    }
}

impl Thumbs {
    /// A cache that keeps `budget` bytes of picture pixels and `media_budget`
    /// bytes of media thumbnails beyond what is on screen.
    pub fn with_bounds(budget: usize, media_budget: usize) -> Thumbs {
        Thumbs {
            images: Images::with_budget(usize::MAX),
            pictures: HashMap::new(),
            stamps: HashMap::new(),
            media: HashMap::new(),
            media_bytes: 0,
            pending: HashSet::new(),
            clock: Cell::new(0),
            seen: 0,
            floor: 0,
            budget,
            media_budget,
        }
    }

    fn tick(&self) -> u64 {
        let t = self.clock.get() + 1;
        self.clock.set(t);
        t
    }

    /// What a row draws for `w`: `Some(Ready)` the thumbnail, `None` the kind's
    /// glyph. Asks (once) for what is missing — a picture nobody asked for, or
    /// one made from an older file; a media thumbnail of this stamp — and
    /// leaves what is on its way or failed alone (asking on every redraw while
    /// a file stays failed redrew for ever). Marks what it draws as drawn now.
    pub fn show(&self, w: Want) -> Option<ImageState> {
        if w.kind == FileKind::Image {
            let src = w.source();
            if let Some(t) = self.pictures.get(&src) {
                t.set(self.tick());
            }
            let stale = self.stamps.get(&w.path).is_some_and(|s| w.stamp > *s);
            match self.images.state(&src) {
                Some(ImageState::Ready(h)) => {
                    if stale {
                        want(w);
                    }
                    Some(ImageState::Ready(h))
                }
                Some(ImageState::Loading) => None,
                Some(ImageState::Failed) => {
                    if stale {
                        want(w);
                    }
                    None
                }
                None => {
                    want(w);
                    None
                }
            }
        } else {
            let key = w.media_key();
            match self.media.get(&key) {
                Some((state, _, t)) => {
                    t.set(self.tick());
                    state.is_ready().then(|| state.clone())
                }
                None if self.pending.contains(&key) => None,
                None => {
                    want(w);
                    None
                }
            }
        }
    }

    /// An update that touches the cache begins: when views were drawn since
    /// the last one, what they drew is the latest pass.
    fn begin(&mut self) {
        if self.clock.get() > self.seen {
            self.floor = self.seen;
        }
    }

    fn end(&mut self) {
        self.seen = self.clock.get();
    }

    /// Start what the rows asked for and is not there or on its way.
    pub fn wanted(&mut self, wants: Vec<Want>) -> Task<Loaded> {
        self.begin();
        let mut tasks = Vec::new();
        for w in wants {
            if w.kind == FileKind::Image {
                // made from an older file: let its entries go
                match self.stamps.get(&w.path) {
                    Some(s) if w.stamp > *s => {
                        self.forget_picture(&w.path);
                        self.stamps.insert(w.path.clone(), w.stamp);
                    }
                    Some(_) => {}
                    None => {
                        self.stamps.insert(w.path.clone(), w.stamp);
                    }
                }
                let src = w.source();
                if self.images.state(&src).is_none() {
                    let t = self.tick();
                    self.pictures.insert(src.clone(), Cell::new(t));
                    tasks.push(self.images.load(src).map(Loaded::Picture));
                }
            } else {
                let key = w.media_key();
                if self.media.contains_key(&key) || !self.pending.insert(key.clone()) {
                    continue;
                }
                tasks.push(if w.kind == FileKind::Pdf {
                    Task::future(pdf_thumb(thumbs::Thumbs::default_root(), key))
                } else {
                    media_task(key)
                });
            }
        }
        self.end();
        Task::batch(tasks)
    }

    /// Take a worker's answer, then keep within the bounds.
    pub fn loaded(&mut self, loaded: Loaded) {
        self.begin();
        match loaded {
            Loaded::Picture(l) => {
                // an answer for an entry let go meanwhile (a newer file) is dropped
                if self.pictures.contains_key(&l.source) {
                    let t = self.tick();
                    self.pictures.insert(l.source.clone(), Cell::new(t));
                    self.images.update(l);
                    self.trim_pictures();
                }
            }
            Loaded::Media(key, pixels) => {
                self.pending.remove(&key);
                let (state, bytes) = match pixels {
                    Some((handle, bytes)) => (ImageState::Ready(handle), bytes),
                    None => (ImageState::Failed, 0),
                };
                let t = self.tick();
                self.media_bytes += bytes;
                if let Some((_, old, _)) = self.media.insert(key, (state, bytes, Cell::new(t))) {
                    self.media_bytes = self.media_bytes.saturating_sub(old);
                }
                self.trim_media();
            }
            Loaded::Skipped(key) => {
                self.pending.remove(&key);
            }
        }
        self.end();
    }

    fn forget_picture(&mut self, path: &Path) {
        self.images.forget(path);
        self.pictures.retain(|k, _| k.path() != path);
        self.stamps.remove(path);
    }

    /// Over the budget: let go of the pictures drawn longest ago, never of one
    /// the latest pass drew (nor of another size of its file), down to 7/8 of
    /// the budget so the next few answers do not trim again.
    fn trim_pictures(&mut self) {
        if self.images.bytes() <= self.budget {
            return;
        }
        let floor = self.floor;
        let kept: HashSet<PathBuf> = self
            .pictures
            .iter()
            .filter(|(_, t)| t.get() > floor)
            .map(|(s, _)| s.path().to_path_buf())
            .collect();
        let mut old: Vec<(u64, PathBuf)> = self
            .pictures
            .iter()
            .filter(|(s, t)| {
                t.get() <= floor && !kept.contains(s.path()) && self.images.decoded(s).is_some()
            })
            .map(|(s, t)| (t.get(), s.path().to_path_buf()))
            .collect();
        old.sort_unstable();
        let target = self.budget / 8 * 7;
        for (_, path) in old {
            if self.images.bytes() <= target {
                break;
            }
            self.forget_picture(&path);
        }
    }

    /// Over its budget: the same for media thumbnails (failed ones weigh
    /// nothing and stay: asking again would fail again).
    fn trim_media(&mut self) {
        if self.media_bytes <= self.media_budget {
            return;
        }
        let floor = self.floor;
        let mut old: Vec<(u64, MediaKey)> = self
            .media
            .iter()
            .filter(|(_, (_, bytes, t))| *bytes > 0 && t.get() <= floor)
            .map(|(k, (_, _, t))| (t.get(), k.clone()))
            .collect();
        old.sort_unstable_by_key(|(t, _)| *t);
        let target = self.media_budget / 8 * 7;
        for (_, k) in old {
            if self.media_bytes <= target {
                break;
            }
            if let Some((_, bytes, _)) = self.media.remove(&k) {
                self.media_bytes = self.media_bytes.saturating_sub(bytes);
            }
        }
    }

    /// Decoded picture bytes held (tests, the bench).
    pub fn picture_bytes(&self) -> usize {
        self.images.bytes()
    }

    /// Media thumbnails held.
    pub fn media_len(&self) -> usize {
        self.media.len()
    }

    /// Decoded media thumbnail bytes held.
    pub fn media_bytes(&self) -> usize {
        self.media_bytes
    }
}

/// Make a media thumbnail on a worker: the freedesktop cache first (checked
/// against the file's mtime now), else the core's generator — and decode the
/// PNG there too.
fn media_task(key: MediaKey) -> Task<Loaded> {
    ewe::desktop::blocking(move || {
        let root = thumbs::Thumbs::default_root();
        let mtime = mtime_secs(&key.path);
        let png = thumbs::find_cached(&root, &key.path, key.px, mtime)
            .and_then(|p| std::fs::read(p).ok())
            .or_else(|| thumbs::generate(&root, &key.path, key.px, mtime));
        Loaded::Media(key, png.and_then(|png| pixels_of(&png)))
    })
}

/// The file's mtime in seconds, as the cache's `Thumb::MTime` says it (0: none).
fn mtime_secs(path: &Path) -> i64 {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// A PDF's first page under `root` (the freedesktop cache): the cached one,
/// checked against the file's mtime now (Nemo's and Nautilus' count too), else
/// drawn on the PDF thread `key.px` pixels on its long side and stored there,
/// so the next listing reads it. Disk work on a worker of its own, never on
/// the PDF thread (the look's pages come first there).
pub(crate) async fn pdf_thumb(root: PathBuf, key: MediaKey) -> Loaded {
    let (path, px, cache) = (key.path.clone(), key.px, root.clone());
    let (mtime, cached) = ewe::desktop::unblock(move || {
        let mtime = mtime_secs(&path);
        let png = thumbs::find_cached(&cache, &path, px, mtime)
            .and_then(|p| std::fs::read(p).ok())
            .and_then(|png| pixels_of(&png));
        (mtime, png)
    })
    .await;
    if let Some(pixels) = cached {
        return Loaded::Media(key, Some(pixels));
    }
    match crate::services::pdf::thumbnail(key.path.clone(), key.px).await {
        crate::services::pdf::Thumb::Drawn(page) => {
            let path = key.path.clone();
            let size = key.px;
            let pixels = ewe::desktop::unblock(move || {
                let img = image::RgbaImage::from_raw(page.width, page.height, page.rgba)?;
                // the next listing reads it (a full disk only costs the redraw)
                let _ = thumbs::store(&root, &path, size, &img, mtime);
                let bytes = img.len();
                Some((
                    Handle::from_rgba(img.width(), img.height(), img.into_raw()),
                    bytes,
                ))
            })
            .await;
            Loaded::Media(key, pixels)
        }
        crate::services::pdf::Thumb::Failed => Loaded::Media(key, None),
        crate::services::pdf::Thumb::Skipped => Loaded::Skipped(key),
    }
}

/// A PNG decoded into pixels the renderer only copies, and their size.
fn pixels_of(png: &[u8]) -> Option<(Handle, usize)> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    let rgba = img.into_rgba8();
    let (w, h) = rgba.dimensions();
    let bytes = rgba.len();
    Some((Handle::from_rgba(w, h, rgba.into_raw()), bytes))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ewe::widget::Decoded;

    fn picture(path: &str, px: u32, stamp: Stamp) -> Want {
        Want {
            path: PathBuf::from(path),
            kind: FileKind::Image,
            px,
            stamp,
        }
    }

    /// A decoded 128 × 128 picture: 64 KiB of pixels.
    fn decoded(src: ImageSource) -> Loaded {
        let (w, h) = (128, 128);
        Loaded::Picture(ImageLoaded {
            source: src,
            result: Ok(Decoded {
                handle: Handle::from_rgba(w, h, vec![0; (w * h * 4) as usize]),
                width: w,
                height: h,
            }),
        })
    }

    /// The runtime's loop for a window that shows `on_screen`: a pass draws
    /// every row, the wants come back, every load is answered. Returns how many
    /// loads it took until a pass asked for nothing (or `None` after `rounds`).
    fn settle(t: &mut Thumbs, on_screen: &[Want], rounds: usize) -> Option<usize> {
        let mut loads = 0;
        for _ in 0..rounds {
            for w in on_screen {
                let _ = t.show(w.clone());
            }
            let mut wants = drain_wants();
            if wants.is_empty() {
                return Some(loads);
            }
            wants.sort();
            wants.dedup();
            let _ = t.wanted(wants.clone());
            for w in wants {
                loads += 1;
                t.loaded(decoded(w.source()));
            }
        }
        None
    }

    /// More pictures on screen than the budget holds (1200 tiles × 64 KiB =
    /// 75 MiB against 64 MiB): before, each answer evicted a picture still on
    /// screen, its row asked again, and the window decoded for ever (a core
    /// busy at idle). Now what the latest pass drew stays: one load each, then
    /// nothing.
    #[test]
    fn a_screen_fuller_than_the_budget_settles_after_one_load_each() {
        let _ = drain_wants();
        let mut t = Thumbs::default();
        let on_screen: Vec<Want> = (0..1200)
            .map(|i| picture(&format!("/p/{i}.png"), 126, (1, 10)))
            .collect();
        let loads = settle(&mut t, &on_screen, 50).expect("settles");
        assert_eq!(loads, 1200);
        assert!(
            t.picture_bytes() > PICTURE_BUDGET,
            "over the budget while on screen"
        );
        // and it stays settled: more passes ask for nothing
        assert_eq!(settle(&mut t, &on_screen, 5), Some(0));
    }

    /// Scrolling on: what left the screen goes first, the screen stays. The
    /// cache holds 100 pictures; a screen shows 80 and a scroll step moves 40,
    /// so what is kept is at most the budget or what the passes since the last
    /// answer drew (the screen before the step and the one after: 120).
    #[test]
    fn scrolling_lets_go_of_what_left_the_screen() {
        let _ = drain_wants();
        let one = 128 * 128 * 4;
        let mut t = Thumbs::with_bounds(100 * one, MEDIA_BUDGET);
        let all: Vec<Want> = (0..400)
            .map(|i| picture(&format!("/s/{i}.png"), 64, (1, 10)))
            .collect();
        for start in (0..=320).step_by(40) {
            let screen = &all[start..start + 80];
            assert!(settle(&mut t, screen, 10).is_some());
            for w in screen {
                assert!(t.show(w.clone()).is_some(), "on screen: {:?}", w.path);
            }
            assert!(drain_wants().is_empty());
            assert!(
                t.picture_bytes() <= 120 * one,
                "{}",
                t.picture_bytes() / one
            );
            // what scrolled out two steps ago is gone
            if start >= 80 {
                assert!(t.images.state(&all[start - 80].source()).is_none());
            }
        }
    }

    /// HiDPI: a row drawn at 72 logical pixels on a scale-2 screen wants the
    /// large (256 px) thumbnail, at scale 1 the normal one.
    #[test]
    fn the_cache_size_follows_device_pixels() {
        assert_eq!(
            picture("/a.png", 72, (1, 1)).source(),
            ImageSource::thumbnail("/a.png", ThumbSize::Normal)
        );
        assert_eq!(
            picture("/a.png", 144, (1, 1)).source(),
            ImageSource::thumbnail("/a.png", ThumbSize::Large)
        );
    }

    /// A picture made from an older file is asked for again when a row shows it
    /// newer; a row that still shows it older (a pane not listed again yet)
    /// never takes it back — no ping-pong between two panes.
    #[test]
    fn a_changed_picture_is_made_again_once_and_never_flips_back() {
        let _ = drain_wants();
        let mut t = Thumbs::default();
        let old = picture("/c/x.png", 64, (1_000, 10));
        let new = picture("/c/x.png", 64, (2_000, 12));
        assert_eq!(settle(&mut t, std::slice::from_ref(&old), 5), Some(1));
        // the file changed: a pane listed again shows it newer
        assert!(t.show(new.clone()).is_some(), "the old picture meanwhile");
        let asked = drain_wants();
        assert_eq!(asked, vec![new.clone()]);
        let _ = t.wanted(asked);
        assert!(
            t.images
                .state(&new.source())
                .is_some_and(|s| s.is_loading())
        );
        t.loaded(decoded(new.source()));
        // both panes on screen: nothing more is asked, ever
        assert_eq!(settle(&mut t, &[old.clone(), new.clone()], 5), Some(0));
    }

    /// Media thumbnails are kept per path and stamp: a changed clip is made
    /// again; an undecodable one stays failed and is not asked for again.
    #[test]
    fn media_thumbnails_are_kept_per_stamp_and_a_failure_stays() {
        let _ = drain_wants();
        let mut t = Thumbs::default();
        let clip = |stamp| Want {
            path: PathBuf::from("/v/clip.mp4"),
            kind: FileKind::Video,
            px: 64,
            stamp,
        };
        assert!(t.show(clip((1, 1))).is_none());
        let asked = drain_wants();
        assert_eq!(asked.len(), 1);
        let _ = t.wanted(asked.clone());
        let _ = t.wanted(asked.clone()); // no second job while one runs
        assert_eq!(t.pending.len(), 1);
        assert!(t.show(clip((1, 1))).is_none());
        assert!(drain_wants().is_empty(), "asked again while making it");
        t.loaded(Loaded::Media(asked[0].media_key(), None));
        assert!(t.show(clip((1, 1))).is_none());
        assert!(drain_wants().is_empty(), "asked again after a failure");
        // the clip changed: its new stamp is a new thumbnail
        assert!(t.show(clip((2, 1))).is_none());
        assert_eq!(drain_wants(), vec![clip((2, 1))]);
    }

    /// A media thumbnail reaches the cache as pixels, not as a PNG the
    /// software renderer would decode on the UI thread at every draw after
    /// its raster cache let it go.
    #[test]
    fn a_media_thumbnail_is_decoded_on_the_worker() {
        let mut png = Vec::new();
        image::RgbaImage::from_pixel(4, 3, image::Rgba([9, 8, 7, 255]))
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let (handle, bytes) = pixels_of(&png).expect("a PNG");
        assert_eq!(bytes, 4 * 3 * 4);
        assert!(matches!(
            handle,
            Handle::Rgba {
                width: 4,
                height: 3,
                ..
            }
        ));
        assert!(pixels_of(b"not a png").is_none());
    }

    fn pdf(path: &Path, px: u32, stamp: Stamp) -> Want {
        Want {
            path: path.to_path_buf(),
            kind: FileKind::Pdf,
            px,
            stamp,
        }
    }

    /// A real PDF: its first page is drawn (poppler-glib there) into the
    /// freedesktop cache at the tile's size and shows as Ready; the next
    /// listing reads the cache, not poppler. Without poppler-glib it fails —
    /// and a failure is asked for once.
    #[test]
    fn a_pdf_thumbnail_is_drawn_once_stored_and_read_back() {
        use crate::services::pdf::{self, tests::block_on};
        let _ = drain_wants();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("thumbnails");
        let file = dir.path().join("report.pdf");
        std::fs::write(&file, pdf::tests::tiny_pdf()).unwrap();
        let mut t = Thumbs::default();
        let w = pdf(&file, 72, (1, 1));
        assert!(t.show(w.clone()).is_none(), "the glyph until it is in");
        let asked = drain_wants();
        assert_eq!(asked, vec![w.clone()]);
        let _ = t.wanted(asked);
        assert!(t.show(w.clone()).is_none());
        assert!(drain_wants().is_empty(), "asked again while drawing");

        let key = w.media_key();
        assert_eq!(key.px, 128, "a 72px tile at scale 1: the normal size");
        let answer = block_on(pdf_thumb(root.clone(), key.clone()));
        let drawn = matches!(answer, Loaded::Media(_, Some(_)));
        assert_eq!(
            drawn,
            pdf::available(),
            "drawn exactly when poppler is there"
        );
        t.loaded(answer);
        assert_eq!(t.show(w.clone()).is_some(), drawn);
        if let Some(state) = t.show(w.clone()) {
            assert!(state.is_ready());
        }
        for _ in 0..3 {
            let _ = t.show(w.clone());
        }
        assert!(drain_wants().is_empty(), "asked again after its answer");
        if !drawn {
            eprintln!("no poppler-glib: the failure was asked for once");
            return;
        }

        // stored as the spec says, for this mtime
        let cached = thumbs::cache_path(&root, "normal", &file);
        let mtime = mtime_secs(&file);
        assert_eq!(thumbs::thumb_mtime(&cached), Some(mtime));
        let png = image::open(&cached).unwrap();
        assert_eq!((png.width(), png.height()), (85, 128));
        // the next listing: the cache, not poppler — the file is no PDF any
        // more but keeps its time, and the thumbnail still comes
        let modified = std::fs::metadata(&file).unwrap().modified().unwrap();
        std::fs::write(&file, b"not a pdf").unwrap();
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(modified)
            .unwrap();
        assert!(matches!(
            block_on(pdf_thumb(root.clone(), key.clone())),
            Loaded::Media(_, Some(_))
        ));
        // a file that changed is drawn again (and this one no longer can be)
        let later = modified + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert!(matches!(
            block_on(pdf_thumb(root, key)),
            Loaded::Media(_, None)
        ));
    }

    /// A PDF thumbnail let go from the queue (not failed) is asked for again
    /// when its tile is drawn again — once; a failed one never.
    #[test]
    fn a_skipped_pdf_is_asked_again_and_a_failed_one_is_not() {
        let _ = drain_wants();
        let mut t = Thumbs::default();
        let a = pdf(Path::new("/d/a.pdf"), 72, (1, 1));
        let b = pdf(Path::new("/d/b.pdf"), 72, (1, 1));
        let _ = t.show(a.clone());
        let _ = t.show(b.clone());
        let _ = t.wanted(drain_wants());
        t.loaded(Loaded::Skipped(a.media_key()));
        t.loaded(Loaded::Media(b.media_key(), None));
        let _ = t.show(a.clone());
        let _ = t.show(b.clone());
        assert_eq!(drain_wants(), vec![a.clone()]);
        let _ = t.wanted(vec![a.clone()]);
        let _ = t.show(a.clone());
        let _ = t.show(b);
        assert!(drain_wants().is_empty());
    }

    /// More media rows on screen than the budget holds (40 × 1 KiB against
    /// 16 KiB): they all stay, and nothing is asked again.
    #[test]
    fn media_on_screen_beyond_the_count_stays() {
        let _ = drain_wants();
        let mut t = Thumbs::with_bounds(PICTURE_BUDGET, 16 * 1024);
        let clips: Vec<Want> = (0..40)
            .map(|i| Want {
                path: PathBuf::from(format!("/m/{i}.mp4")),
                kind: FileKind::Video,
                px: 64,
                stamp: (1, 1),
            })
            .collect();
        for _ in 0..3 {
            for w in &clips {
                let _ = t.show(w.clone());
            }
            let wants = drain_wants();
            let _ = t.wanted(wants.clone());
            for w in wants {
                t.loaded(Loaded::Media(
                    w.media_key(),
                    Some((Handle::from_rgba(16, 16, vec![0; 1024]), 1024)),
                ));
            }
        }
        for w in &clips {
            let _ = t.show(w.clone());
        }
        assert!(drain_wants().is_empty(), "a clip on screen was let go");
        assert_eq!(t.media_len(), 40);
    }
}
