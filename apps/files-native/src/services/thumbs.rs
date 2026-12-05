//! Thumbnails. Pictures go through libewe's `Images` (a bounded cache, worker
//! threads, the freedesktop cache read first). Video, audio and HEIC go through
//! `ewe-app-core::thumbs::generate` on a worker — it writes the freedesktop cache
//! like the old app's media server did — and the PNG becomes an image handle in
//! [`MediaThumbs`]. Nothing decodes on the UI thread.
//!
//! **Who asks.** The virtual list builds only the rows in view, in `layout`, where
//! no message can be sent — so a row builder calls [`want`] with what it needs,
//! that goes down a channel, and [`subscription`] brings the wants back to
//! `update` in batches ([`Message::ThumbsWanted`](crate::app::Message)), which
//! starts the loads it has not started yet. No clock, no message per frame.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

use ewe::iced::futures::{SinkExt, Stream};
use ewe::iced::{Subscription, Task};
use ewe::widget::{Handle, ImageSource, ImageState, ThumbSize};
use ewe_app_core::thumbs;
use tokio::sync::mpsc;

use crate::model::FileKind;

/// A thumbnail a row needs.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Want {
    pub path: PathBuf,
    pub kind: FileKind,
    /// The pixels the row draws it at (device pixels).
    pub px: u32,
}

impl Want {
    /// Pictures: the libewe image source (the cache size that fits `px`).
    pub fn source(&self) -> ImageSource {
        ImageSource::thumbnail(&self.path, ThumbSize::for_px(self.px as f32, 1.0))
    }
}

struct Chan {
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

/// A row in view needs this thumbnail (called while views are built).
pub fn want(path: &Path, kind: FileKind, px: u32) {
    let _ = chan().tx.send(Want {
        path: path.to_path_buf(),
        kind,
        px,
    });
}

/// Tests: every want sent so far (the subscription is not running there).
#[cfg(test)]
pub fn drain_wants() -> Vec<Want> {
    let mut out = Vec::new();
    if let Ok(mut g) = chan().rx.lock()
        && let Some(rx) = g.as_mut()
    {
        while let Ok(w) = rx.try_recv() {
            out.push(w);
        }
    }
    out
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

impl PartialOrd for Want {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Want {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (&self.path, self.px).cmp(&(&other.path, other.px))
    }
}

static LOADING: ImageState = ImageState::Loading;

/// Thumbnails that are not plain pictures (video frames, audio covers, HEIC),
/// made by the core's generator and kept as handles, at most [`MediaThumbs::MAX`].
#[derive(Debug, Default)]
pub struct MediaThumbs {
    ready: HashMap<PathBuf, ImageState>,
    pending: HashSet<PathBuf>,
}

/// What the worker answered.
#[derive(Debug, Clone)]
pub struct MediaLoaded {
    pub path: PathBuf,
    pub png: Option<Vec<u8>>,
}

impl MediaThumbs {
    /// Entries kept before the table is cleared (a bounded memory).
    pub const MAX: usize = 512;

    /// Start making one, unless it is there or on its way.
    pub fn load(&mut self, want: &Want) -> Task<MediaLoaded> {
        if self.ready.contains_key(&want.path) || !self.pending.insert(want.path.clone()) {
            return Task::none();
        }
        let path = want.path.clone();
        let px = want.px;
        ewe::desktop::blocking(move || {
            let root = thumbs::Thumbs::default_root();
            let mtime = std::fs::metadata(&path)
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let png = thumbs::find_cached(&root, &path, px, mtime)
                .and_then(|p| std::fs::read(p).ok())
                .or_else(|| thumbs::generate(&root, &path, px, mtime));
            MediaLoaded { path, png }
        })
    }

    /// Take the worker's answer.
    pub fn update(&mut self, loaded: MediaLoaded) {
        self.pending.remove(&loaded.path);
        if self.ready.len() >= Self::MAX {
            self.ready.clear();
        }
        let state = match loaded.png {
            Some(bytes) => ImageState::Ready(Handle::from_bytes(bytes)),
            None => ImageState::Failed,
        };
        self.ready.insert(loaded.path, state);
    }

    /// What a row shows: `None` until asked for, `Loading` while the worker
    /// has it, a state after. A row that sees `Some` must not ask again: asking
    /// on every redraw (while a failed file stays failed) redrew for ever.
    pub fn get(&self, path: &Path) -> Option<&ImageState> {
        self.ready
            .get(path)
            .or_else(|| self.pending.contains(path).then_some(&LOADING))
    }

    /// The file changed: make it again next time.
    pub fn forget(&mut self, path: &Path) {
        self.ready.remove(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_media_thumbnail_is_loading_while_the_worker_has_it_and_stays_failed() {
        let mut m = MediaThumbs::default();
        let path = PathBuf::from("/v/clip.mp4");
        assert_eq!(m.get(&path), None, "nobody asked yet");
        let want = Want {
            path: path.clone(),
            kind: FileKind::Video,
            px: 16,
        };
        let _task = m.load(&want);
        assert!(matches!(m.get(&path), Some(ImageState::Loading)));
        let _again = m.load(&want); // no second job while one runs
        assert!(m.pending.contains(&path) && m.ready.is_empty());
        m.update(MediaLoaded {
            path: path.clone(),
            png: None,
        });
        assert!(matches!(m.get(&path), Some(ImageState::Failed)));
        m.forget(&path);
        assert_eq!(m.get(&path), None, "a changed file is asked for again");
    }
}
