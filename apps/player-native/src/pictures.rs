//! The pictures the start screen and the playlist show: a recent video's freedesktop
//! thumbnail (the cache first — Nemo's, ewe Files' and 0.8.1's media server's — else made
//! with ffmpegthumbnailer and stored, through `ewe-app-core::thumbs` as 0.8.1's
//! `thumbUrl(…, 256)` did) and a link's picture from its site (`curl`, as the page's
//! `<img src>` fetched it). One worker thread makes and decodes them, one at a time; the
//! UI thread only gets RGBA handles.
//!
//! **Cut and rounded in their own pixels**: tiny-skia ignores an image's `border_radius`
//! (libewe's `ImageSource::cover` does the same), so the worker cuts a picture to cover
//! its box (`object-fit: cover`) and rounds its corners with the box's radius scaled to
//! the picture's pixels. A box of another width is another picture ([`Want::key`]); the
//! last one of the same source stands in until it comes.
//!
//! **Who asks**: [`subscription`] works out what the view needs ([`wanted`]: the start
//! screen's video tiles at their size, the queue's link pictures) and asks the worker
//! for what it has not asked yet; the answers come back as [`Message::Picture`] — a
//! failure is an answer too (`None`: the glyph stays, as 0.8.1's `onError`).

use std::collections::{HashMap, HashSet};
use std::hash::Hash;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use ewe::iced::Subscription;
use ewe::iced::futures::SinkExt;
use ewe::iced::widget::image::Handle;
use image::RgbaImage;
use tokio::sync::mpsc;

use crate::app::{Message, Page, Player};

/// The size 0.8.1 asked the media server for (the freedesktop `large` folder).
pub const SIZE: u32 = 256;
/// A link's picture at most this many bytes, this many seconds.
const LINK_MAX_BYTES: &str = "8000000";
const LINK_SECONDS: &str = "15";
/// Sources kept decoded on the worker (a recents screen is 40 at most).
const KEEP_SOURCES: usize = 64;

/// A picture for a box: its source (a path or a link), the box in logical pixels and
/// its corner radius.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Want {
    pub source: String,
    pub width: u32,
    pub height: u32,
    pub radius: u32,
}

impl Want {
    pub fn new(source: &str, width: f32, height: f32, radius: f32) -> Want {
        Want {
            source: source.to_string(),
            width: width.round().max(1.0) as u32,
            height: height.round().max(1.0) as u32,
            radius: radius.round().max(0.0) as u32,
        }
    }
    /// The key its answer comes back under.
    pub fn key(&self) -> String {
        format!(
            "{}\u{0}{}x{}r{}",
            self.source, self.width, self.height, self.radius
        )
    }
}

/// What has come back, by key (`Want::key`).
#[derive(Debug, Default)]
pub struct Pictures {
    got: HashMap<String, Option<Handle>>,
    /// the last picture of each source, for a box that changed size
    last: HashMap<String, Handle>,
}

impl Pictures {
    /// The picture for this box: its own, else the last of its source.
    pub fn get(&self, want: &Want) -> Option<&Handle> {
        match self.got.get(&want.key()) {
            Some(answer) => answer.as_ref(),
            None => self.last.get(&want.source),
        }
    }

    /// Whether an answer (a picture or a failure) is in for this box.
    pub fn answered(&self, want: &Want) -> bool {
        self.got.contains_key(&want.key())
    }

    pub fn insert(&mut self, key: String, picture: Option<Handle>) {
        if let (Some(h), Some((source, _))) = (&picture, key.split_once('\u{0}')) {
            self.last.insert(source.to_string(), h.clone());
        }
        self.got.insert(key, picture);
    }
}

impl Player {
    /// The picture for a box, if it is in.
    pub fn picture(&self, want: &Want) -> Option<Handle> {
        self.pictures.get(want).cloned()
    }
}

/// What the view shows now: the start screen's video tiles, the queue's link pictures
/// (while the panel is open).
pub fn wanted(p: &Player) -> Vec<Want> {
    let mut v = Vec::new();
    if p.page() == Page::Start {
        v.extend(crate::start::tile_wants(p));
    }
    if p.page() == Page::Video && p.state.video.panel {
        v.extend(crate::playlist::thumb_wants(p));
    }
    v.retain(|w| !p.pictures.answered(w));
    v
}

type Answer = (String, Option<Handle>);

struct Worker {
    asks: std::sync::mpsc::Sender<Want>,
    asked: HashSet<String>,
}

static WORKER: Mutex<Option<Worker>> = Mutex::new(None);
#[allow(clippy::type_complexity)]
static ANSWERS: LazyLock<(
    mpsc::UnboundedSender<Answer>,
    Mutex<Option<mpsc::UnboundedReceiver<Answer>>>,
)> = LazyLock::new(|| {
    let (tx, rx) = mpsc::unbounded_channel();
    (tx, Mutex::new(Some(rx)))
});

/// Hand the worker what it was not asked for yet (each box once per process).
pub fn request(wants: Vec<Want>) {
    let Ok(mut w) = WORKER.lock() else {
        return;
    };
    if w.is_none() {
        let (asks, rx) = std::sync::mpsc::channel::<Want>();
        let tx = ANSWERS.0.clone();
        let started = std::thread::Builder::new()
            .name("ewe-player-pictures".into())
            .spawn(move || {
                let mut sources: HashMap<String, Option<RgbaImage>> = HashMap::new();
                while let Ok(want) = rx.recv() {
                    if !sources.contains_key(&want.source) {
                        if sources.len() >= KEEP_SOURCES {
                            sources.clear();
                        }
                        sources.insert(want.source.clone(), load(&want.source));
                    }
                    let picture = sources
                        .get(&want.source)
                        .and_then(Option::as_ref)
                        .map(|img| framed(img, &want));
                    if tx.send((want.key(), picture)).is_err() {
                        break;
                    }
                }
            });
        if started.is_err() {
            return;
        }
        *w = Some(Worker {
            asks,
            asked: HashSet::new(),
        });
    }
    if let Some(w) = w.as_mut() {
        for want in wants {
            if w.asked.insert(want.key()) {
                let _ = w.asks.send(want);
            }
        }
    }
}

/// The answers, and the asking: the boxes the view needs now.
pub fn subscription(p: &Player) -> Subscription<Message> {
    let answers = Subscription::run(answer_stream).map(|(k, h)| Message::Picture(k, h));
    let wants = wanted(p);
    if wants.is_empty() {
        return answers;
    }
    Subscription::batch([
        answers,
        Subscription::run_with(wants, ask_stream).map(|(k, h)| Message::Picture(k, h)),
    ])
}

#[allow(clippy::ptr_arg)] // `Subscription::run_with` hands the data back as it was given
fn ask_stream(wants: &Vec<Want>) -> impl ewe::iced::futures::Stream<Item = Answer> + use<> {
    let wants = wants.clone();
    ewe::iced::stream::channel(
        1,
        async move |_out: ewe::iced::futures::channel::mpsc::Sender<Answer>| {
            request(wants);
            std::future::pending::<()>().await;
        },
    )
}

fn answer_stream() -> impl ewe::iced::futures::Stream<Item = Answer> {
    ewe::iced::stream::channel(
        8,
        async |mut out: ewe::iced::futures::channel::mpsc::Sender<Answer>| {
            let rx = ANSWERS.1.lock().ok().and_then(|mut g| g.take());
            let Some(mut rx) = rx else {
                return std::future::pending().await;
            };
            while let Some(a) = rx.recv().await {
                if out.send(a).await.is_err() {
                    break;
                }
            }
        },
    )
}

/// The source picture, decoded (the worker thread).
fn load(source: &str) -> Option<RgbaImage> {
    let bytes = if ewe_player_core::media::is_remote_url(source) {
        fetch(source)?
    } else {
        thumbnail(Path::new(source))?
    };
    let img = image::load_from_memory(&bytes).ok()?;
    // a site's picture can be 1280 × 720: the boxes are small
    let img = if img.width() > 2 * SIZE || img.height() > 2 * SIZE {
        img.thumbnail(2 * SIZE, 2 * SIZE)
    } else {
        img
    };
    Some(img.to_rgba8())
}

/// A video's freedesktop thumbnail (PNG): the cache's, else a new one stored there.
fn thumbnail(path: &Path) -> Option<Vec<u8>> {
    use ewe_app_core::thumbs;
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() {
        return None;
    }
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let root = thumbs::Thumbs::default_root();
    match thumbs::find_cached(&root, path, SIZE, mtime) {
        Some(p) => std::fs::read(p).ok(),
        None => thumbs::generate(&root, path, SIZE, mtime),
    }
}

/// A link's picture, through curl (the site's image, any format the image crate reads).
fn fetch(url: &str) -> Option<Vec<u8>> {
    let out = std::process::Command::new("curl")
        .args([
            "-sfL",
            "--max-time",
            LINK_SECONDS,
            "--max-filesize",
            LINK_MAX_BYTES,
            "--proto",
            "=http,https",
            "--",
            url,
        ])
        .stdin(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .output()
        .ok()?;
    (out.status.success() && !out.stdout.is_empty()).then_some(out.stdout)
}

/// `img` cut to cover the box (centred), at most twice the box in pixels, its corners
/// rounded with the box's radius in the picture's own pixels.
pub fn framed(img: &RgbaImage, want: &Want) -> Handle {
    let out = cover(img, want);
    let (w, h) = out.dimensions();
    Handle::from_rgba(w, h, out.into_raw())
}

/// [`framed`]'s pixels.
pub fn cover(img: &RgbaImage, want: &Want) -> RgbaImage {
    let (sw, sh) = img.dimensions();
    let aspect = want.width as f32 / want.height.max(1) as f32;
    let (cw, ch) = if sw as f32 / sh.max(1) as f32 > aspect {
        (((sh as f32) * aspect).round().max(1.0) as u32, sh)
    } else {
        (sw, ((sw as f32) / aspect).round().max(1.0) as u32)
    };
    let (cw, ch) = (cw.min(sw).max(1), ch.min(sh).max(1));
    let crop = image::imageops::crop_imm(img, (sw - cw) / 2, (sh - ch) / 2, cw, ch).to_image();
    let max_w = want.width * 2;
    let mut out = if cw > max_w {
        let nh = (max_w as f32 / aspect).round().max(1.0) as u32;
        image::imageops::resize(&crop, max_w, nh, image::imageops::FilterType::Triangle)
    } else {
        crop
    };
    let r = want.radius as f32 * out.width() as f32 / want.width.max(1) as f32;
    round_corners(&mut out, r);
    out
}

/// Fade the pixels outside the four corner arcs of radius `r` (anti-aliased).
pub fn round_corners(img: &mut RgbaImage, r: f32) {
    let (w, h) = img.dimensions();
    let r = r.min(w as f32 / 2.0).min(h as f32 / 2.0);
    if r <= 0.0 {
        return;
    }
    let n = r.ceil() as u32;
    for y in 0..n.min(h) {
        for x in 0..n.min(w) {
            // distance of this pixel's centre from the arc's centre, in the top-left corner
            let dx = r - (x as f32 + 0.5);
            let dy = r - (y as f32 + 0.5);
            let cover = (r - (dx * dx + dy * dy).sqrt() + 0.5).clamp(0.0, 1.0);
            if cover >= 1.0 {
                continue;
            }
            for (px, py) in [
                (x, y),
                (w - 1 - x, y),
                (x, h - 1 - y),
                (w - 1 - x, h - 1 - y),
            ] {
                let p = img.get_pixel_mut(px, py);
                p[3] = (p[3] as f32 * cover).round() as u8;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_covers_its_box_with_round_corners() {
        // 320 × 240 (4:3) into a 160 × 90 box: cut to 16:9, kept at most twice the box
        let img = RgbaImage::from_pixel(320, 240, image::Rgba([200, 100, 50, 255]));
        let out = cover(&img, &Want::new("/v/a.mp4", 160.0, 90.0, 8.0));
        assert_eq!(out.dimensions(), (320, 180));
        // the corner is clear, the middle of an edge and the centre are whole
        assert_eq!(out.get_pixel(0, 0)[3], 0);
        assert_eq!(out.get_pixel(319, 179)[3], 0);
        assert_eq!(out.get_pixel(160, 0)[3], 255);
        assert_eq!(out.get_pixel(160, 90)[3], 255);
        // 16 px of the picture is the 8 px radius at twice the box
        assert_eq!(out.get_pixel(16, 16)[3], 255);
        assert!(out.get_pixel(3, 3)[3] < 255);
        // a narrower box keeps the whole height
        let tall = cover(&img, &Want::new("/v/a.mp4", 90.0, 160.0, 0.0));
        assert_eq!(tall.height(), 240);
        assert_eq!(tall.get_pixel(0, 0)[3], 255, "no radius, no rounding");
    }

    #[test]
    fn keys_name_the_box() {
        let a = Want::new("/v/a.mp4", 173.33, 97.5, 8.0);
        assert_eq!((a.width, a.height), (173, 98));
        assert_ne!(a.key(), Want::new("/v/a.mp4", 200.0, 98.0, 8.0).key());
        let mut p = Pictures::default();
        assert!(p.get(&a).is_none());
        let h = Handle::from_rgba(1, 1, vec![0, 0, 0, 255]);
        p.insert(a.key(), Some(h));
        // another size of the same source: the last picture stands in
        let b = Want::new("/v/a.mp4", 300.0, 169.0, 8.0);
        assert!(p.get(&b).is_some() && !p.answered(&b));
        // a failure is an answer: no picture, no asking again
        p.insert(b.key(), None);
        assert!(p.get(&b).is_none() && p.answered(&b));
    }
}
