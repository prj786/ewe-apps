//! The preview pane's content (`preview.tsx`): what its stage shows for the
//! selected file — the picture, a video's frame or an audio file's cover, a
//! PDF's first page on paper, the first 40 lines of a text file, an app's icon —
//! and the file's type in words (GIO's description). Everything is made on a
//! worker and kept for the last [`Peeks::KEEP`] files.
//!
//! **Who asks.** The pane's view is built where no message can be sent, so it
//! calls [`want`]; the want goes down a channel (once per file and version: a
//! file asked for stays asked until its answer lands) and [`subscription`]
//! brings it to `update`, which starts the work.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use ewe::iced::futures::{SinkExt, Stream};
use ewe::iced::{Subscription, Task};
use ewe::widget::Handle;
use tokio::sync::mpsc;

use crate::model::{FileKind, Row};

/// The text the stage shows: files under 200 000 bytes, their first 4096
/// bytes, 40 lines.
const TEXT_UNDER: u64 = 200_000;
const TEXT_HEAD: u64 = 4096;
const TEXT_LINES: usize = 40;
/// Pictures, frames and pages are made this big on their long side (twice the
/// pane's 288px stage, for HiDPI).
pub const STAGE_PX: u32 = 640;

/// What a file is, for the preview: its path and version.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Key {
    pub path: PathBuf,
    pub mtime: i64,
    pub size: u64,
}

impl Key {
    pub fn of(row: &Row) -> Key {
        Key {
            path: row.path.clone(),
            mtime: row.mtime,
            size: row.size,
        }
    }
}

/// What the stage shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Stage {
    /// The kind's glyph.
    Glyph,
    /// A picture (an SVG drawn into pixels too, a frame, a cover) and its
    /// natural size.
    Picture(Handle, u32, u32),
    /// A PDF's first page (`.paper`).
    Paper(Handle, u32, u32),
    /// The first lines of a text file.
    Text(String),
    /// An app's own icon (`.fm-preview-app`).
    AppIcon(AppIcon),
}

#[derive(Debug, Clone, PartialEq)]
pub enum AppIcon {
    /// The card's icon in pixels (an SVG one drawn on the worker).
    Raster(Handle),
}

/// One file's preview.
#[derive(Debug, Clone, PartialEq)]
pub struct Peek {
    pub key: Key,
    pub stage: Stage,
    /// GIO's words for the type ("Raw CD image"); `None` for an app.
    pub mime: Option<String>,
}

/// The last few previews.
#[derive(Debug, Default)]
pub struct Peeks {
    map: HashMap<Key, Peek>,
    order: VecDeque<Key>,
}

impl Peeks {
    pub const KEEP: usize = 24;

    pub fn get(&self, row: &Row) -> Option<&Peek> {
        self.map.get(&Key::of(row))
    }

    pub fn insert(&mut self, p: Peek) {
        forget_wanted(&p.key);
        if !self.map.contains_key(&p.key) {
            self.order.push_back(p.key.clone());
        }
        self.map.insert(p.key.clone(), p);
        while self.order.len() > Self::KEEP {
            if let Some(k) = self.order.pop_front() {
                self.map.remove(&k);
            }
        }
    }
}

// ---- the wants -------------------------------------------------------------

struct Chan {
    tx: mpsc::UnboundedSender<Row>,
    rx: Mutex<Option<mpsc::UnboundedReceiver<Row>>>,
    asked: Mutex<HashSet<Key>>,
}

fn chan() -> &'static Chan {
    static CHAN: OnceLock<Chan> = OnceLock::new();
    CHAN.get_or_init(|| {
        let (tx, rx) = mpsc::unbounded_channel();
        Chan {
            tx,
            rx: Mutex::new(Some(rx)),
            asked: Mutex::new(HashSet::new()),
        }
    })
}

/// The preview pane shows `row` and has nothing for it yet (from a view).
pub fn want(row: &Row) {
    let c = chan();
    let fresh = c
        .asked
        .lock()
        .map(|mut a| a.insert(Key::of(row)))
        .unwrap_or(false);
    if fresh {
        let _ = c.tx.send(row.clone());
    }
}

fn forget_wanted(key: &Key) {
    if let Ok(mut a) = chan().asked.lock() {
        a.remove(key);
    }
}

/// The wants, one row at a time.
pub fn subscription() -> Subscription<Row> {
    Subscription::run(stream)
}

fn stream() -> impl Stream<Item = Row> {
    ewe::iced::stream::channel(
        4,
        async |mut out: ewe::iced::futures::channel::mpsc::Sender<Row>| {
            let rx = chan().rx.lock().ok().and_then(|mut g| g.take());
            let Some(mut rx) = rx else {
                return std::future::pending().await;
            };
            while let Some(row) = rx.recv().await {
                if out.send(row).await.is_err() {
                    break;
                }
            }
        },
    )
}

// ---- the work ----------------------------------------------------------------

fn rgba(img: image::DynamicImage) -> (Handle, u32, u32) {
    let img = img.into_rgba8();
    let (w, h) = img.dimensions();
    (Handle::from_rgba(w, h, img.into_raw()), w, h)
}

fn text_head(path: &Path, size: u64) -> Option<String> {
    use std::io::Read;
    if size >= TEXT_UNDER {
        return None;
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(TEXT_HEAD)
        .read_to_end(&mut bytes)
        .ok()?;
    let name = path.file_name()?.to_string_lossy().into_owned();
    let hint = ewe_app_core::text::language_in_name(&name).or_else(ewe_app_core::text::locale_hint);
    let d = ewe_app_core::text::decode_with(&bytes, None, hint.as_deref(), size <= TEXT_HEAD);
    let head: Vec<&str> = d.text.split('\n').take(TEXT_LINES).collect();
    Some(head.join("\n").replace('\t', "    "))
}

fn media_thumb(path: &Path, mtime_ms: i64) -> Option<(Handle, u32, u32)> {
    use ewe_app_core::thumbs;
    let root = thumbs::Thumbs::default_root();
    let mtime = mtime_ms / 1000;
    let png = thumbs::find_cached(&root, path, STAGE_PX.min(512), mtime)
        .and_then(|p| std::fs::read(p).ok())
        .or_else(|| thumbs::generate(&root, path, 512, mtime))?;
    image::load_from_memory(&png).ok().map(rgba)
}

fn app_icon(path: &Path) -> Option<AppIcon> {
    // the preview draws it at 2 × icon-3xl: as sharp as a scale-2 screen shows that
    let side = 4.0 * ewe::theme::tokens().size.icon_3xl;
    // painted in the scheme's colours, as its tile is
    if let Some(painted) = crate::services::icons::app_file(path)
        .and_then(|f| crate::services::picture::svg::icon_file(&f, side as u32))
    {
        return Some(AppIcon::Raster(painted));
    }
    let icon = ewe_app_core::eep::read_icon(path)?;
    if icon.mime.contains("svg") {
        crate::services::picture::svg::rasterize(&icon.bytes, false, |_| side)
            .map(|p| AppIcon::Raster(p.handle))
    } else {
        let img = image::load_from_memory(&icon.bytes).ok()?;
        Some(AppIcon::Raster(rgba(img).0))
    }
}

/// Make `row`'s preview (on a worker; the PDF page on the PDF thread).
pub fn make(row: Row) -> Task<Peek> {
    let key = Key::of(&row);
    if row.kind == FileKind::Pdf {
        let path = row.path.clone();
        let mime_path = row.path.clone();
        return crate::services::pdf::first_page(path, STAGE_PX).then(move |page| {
            let key = key.clone();
            let mime_path = mime_path.clone();
            ewe::desktop::blocking(move || {
                let stage = match page {
                    Ok(p) => Stage::Paper(p.handle, p.width, p.height),
                    Err(_) => Stage::Glyph,
                };
                Peek {
                    key,
                    stage,
                    mime: Some(ewe_app_core::mime::content_type(&mime_path).description),
                }
            })
        });
    }
    ewe::desktop::blocking(move || {
        let path = &row.path;
        let stage = if row.app.is_some() {
            app_icon(path).map_or(Stage::Glyph, Stage::AppIcon)
        } else {
            match row.kind {
                FileKind::Image => match crate::services::picture::decode(path, Some(STAGE_PX)) {
                    // drawn at most at its own size: the natural one counts
                    Ok(crate::services::picture::Picture::Raster {
                        handle, natural, ..
                    }) => Stage::Picture(handle, natural.0, natural.1),
                    Err(_) => Stage::Glyph,
                },
                FileKind::Video | FileKind::Audio => media_thumb(path, row.mtime)
                    .map_or(Stage::Glyph, |(h, w, ht)| Stage::Picture(h, w, ht)),
                FileKind::Text | FileKind::Code => {
                    text_head(path, row.size).map_or(Stage::Glyph, Stage::Text)
                }
                _ => Stage::Glyph,
            }
        };
        let mime =
            (row.kind != FileKind::App).then(|| ewe_app_core::mime::content_type(path).description);
        Peek { key, stage, mime }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_file_shows_its_first_forty_lines() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("long.txt");
        let body: String = (1..=100).map(|i| format!("line {i}\n")).collect();
        std::fs::write(&p, &body).unwrap();
        let head = text_head(&p, body.len() as u64).unwrap();
        assert_eq!(head.lines().count(), 40);
        assert!(head.starts_with("line 1\n"));
        assert!(
            text_head(&p, TEXT_UNDER).is_none(),
            "big files show the glyph"
        );
    }

    #[test]
    fn a_row_is_wanted_once_until_it_lands() {
        let row = Row::demo("/nowhere/once.txt", false, 3, 77);
        want(&row);
        assert!(chan().asked.lock().unwrap().contains(&Key::of(&row)));
        let mut peeks = Peeks::default();
        peeks.insert(Peek {
            key: Key::of(&row),
            stage: Stage::Glyph,
            mime: None,
        });
        assert!(!chan().asked.lock().unwrap().contains(&Key::of(&row)));
        assert!(peeks.get(&row).is_some());
    }
}
