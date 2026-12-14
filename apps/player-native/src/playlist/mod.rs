//! The playlist panel beside the video — 0.8.1's `Playlist.tsx` with `video.css`'
//! `.pl-*` looks: the queue (drag a row to reorder it — libewe's `reorderable` —, a
//! click on a name or Enter / a double click on a row plays it, × or Delete removes it),
//! Add files… and "Add the whole folder", and "In this folder" (the single file's
//! siblings: a click queues one and plays it, or plays it where it already is). Under
//! 530 px the panel is a page over the video instead of a column beside it.
//!
//! [`drop`] is the other way in: files, folders, `.m3u` lists and links dropped on the
//! window from another app (an app-side Wayland data device — libewe keeps its own
//! drop worker crate-private, see that module).
//!
//! The queue's rules are `Playlist.tsx`'s: removing the item playing plays the one that
//! takes its place, removing the last item leaves the start screen; a move keeps the item
//! playing where it went; nothing reloads unless the item playing changed.

pub mod drop;
mod row;
mod view;

pub use view::drop_hint;

/// The queue's link pictures (`.pl-thumb`), for `pictures::subscription`.
pub fn thumb_wants(p: &Player) -> Vec<crate::pictures::Want> {
    p.video.queue.iter().filter_map(view::thumb_want).collect()
}

use std::path::PathBuf;

use ewe::iced::Length;
use ewe::iced::Task;
use ewe::iced::widget::container;
use ewe_player_core::media::{self, MediaItem};
use ewe_player_core::mpris::MprisUpdate;

use crate::app::{Message, Opened, Player};
use crate::video::Msg as V;

/// The window under this width shows the panel as a page over the video
/// (`@container app (width < 530px)`: the panel plus the narrowest bar need 530).
pub const PAGE_BELOW: f32 = 530.0; // ewe-lint: allow

/// What the panel asks of the app.
#[derive(Debug, Clone)]
pub enum Msg {
    /// play the queue's item `i` (a click on its name, Enter, a double click)
    Play(usize),
    /// × or Delete
    Remove(usize),
    /// a row dragged from `from` to end at `to` (libewe's `reorderable`)
    Reorder(usize, usize),
    /// "In this folder": queue the file and play it (or play it where it is)
    AddSibling(String),
    /// "Add the whole folder": the siblings not queued yet, at the end
    AddFolder,
    /// "Add files…": the picker
    AddFiles,
    FilesPicked(Option<Vec<PathBuf>>),
    /// what the picked files turned out to be (expanded on a worker)
    Added(Box<Opened>),
    /// the panel's ×
    Close,
}

fn m(msg: Msg) -> Message {
    Message::Panel(msg)
}

impl Player {
    /// The panel's messages.
    pub fn update_panel(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Play(i) => self.panel_play(i),
            Msg::Remove(i) => self.panel_remove(i),
            Msg::Reorder(from, to) => {
                self.panel_reorder(from, to);
                Task::none()
            }
            Msg::AddSibling(path) => self.panel_add_sibling(&path),
            Msg::AddFolder => {
                let missing: Vec<MediaItem> = self
                    .video
                    .folder
                    .iter()
                    .filter(|f| !self.in_queue(&f.path))
                    .cloned()
                    .collect();
                self.video.queue.extend(missing);
                self.publish_queue();
                Task::none()
            }
            Msg::AddFiles => {
                self.app_menu = false;
                self.video.menu = None;
                let req = ewe::dialog::OpenRequest::new("Open")
                    .multiple(true)
                    .folder(self.places.videos.clone())
                    .filter(crate::app::media_filter())
                    .filter(ewe::dialog::FileFilter::new("All files").glob("*"));
                ewe::dialog::open_file(req).map(|p| m(Msg::FilesPicked(p)))
            }
            Msg::FilesPicked(Some(paths)) if !paths.is_empty() => {
                let paths: Vec<String> = paths
                    .into_iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect();
                ewe::desktop::blocking(move || crate::app::expand(&paths, &[], true))
                    .map(|o| m(Msg::Added(Box::new(o))))
            }
            Msg::FilesPicked(_) => Task::none(),
            Msg::Added(o) => {
                for p in &o.problems {
                    self.toast_danger(p.clone());
                }
                if o.items.is_empty() {
                    if o.problems.is_empty() {
                        self.toasts.push(
                            ewe::widget::toast("Nothing playable there").icon("triangle-alert"),
                        );
                    }
                    return Task::none();
                }
                // the queue on screen takes them, songs too (playbin plays a song with no
                // picture); the start screen has no queue: they open as a new one
                if self.video.queue.is_empty() {
                    return self.play_videos(o.items, false, Vec::new());
                }
                self.play_videos(o.items, true, Vec::new())
            }
            Msg::Close => {
                if self.state.video.panel {
                    return self.update_video(V::Panel);
                }
                Task::none()
            }
        }
    }

    /// Whether the queue holds `path`.
    pub fn in_queue(&self, path: &str) -> bool {
        self.video.queue.iter().any(|q| q.path == path)
    }

    /// The panel shows as a page over the video (a window under [`PAGE_BELOW`]).
    pub fn panel_is_page(&self) -> bool {
        self.root_size().width < PAGE_BELOW
    }

    fn panel_play(&mut self, i: usize) -> Task<Message> {
        // `setIndex(i)` to the same value changed nothing in 0.8.1
        if i >= self.video.queue.len() || i == self.video.index {
            return Task::none();
        }
        self.update_video(V::Goto(i))
    }

    /// `remove`: the queue without `i`; the item playing keeps playing, or the one that
    /// takes its place plays; an empty queue is the start screen.
    pub(crate) fn panel_remove(&mut self, i: usize) -> Task<Message> {
        let v = &mut self.video;
        if i >= v.queue.len() {
            return Task::none();
        }
        let before = v.queue.get(v.index).map(|q| q.path.clone());
        v.queue.remove(i);
        if i < v.index {
            v.index -= 1;
        } else if i == v.index {
            v.index = v.index.min(v.queue.len().saturating_sub(1));
        }
        if v.queue.is_empty() {
            v.index = 0;
            v.folder.clear();
            self.close_video();
            return Task::none();
        }
        let now = self
            .video
            .queue
            .get(self.video.index)
            .map(|q| q.path.clone());
        if now != before {
            self.video.autoplay = true;
            return self.load_current();
        }
        self.publish_queue();
        Task::none()
    }

    /// A row moved from `from` to end at `to`; the item playing goes with it.
    pub(crate) fn panel_reorder(&mut self, from: usize, to: usize) {
        let v = &mut self.video;
        let n = v.queue.len();
        if from >= n || to >= n || from == to {
            return;
        }
        ewe::widget::move_item(&mut v.queue, from, to);
        let i = v.index;
        v.index = if i == from {
            to
        } else if from < i && to >= i {
            i - 1
        } else if from > i && to <= i {
            i + 1
        } else {
            i
        };
        self.publish_queue();
    }

    fn panel_add_sibling(&mut self, path: &str) -> Task<Message> {
        if let Some(i) = self.video.queue.iter().position(|q| q.path == path) {
            return self.panel_play(i);
        }
        let Some(item) = self.video.folder.iter().find(|f| f.path == path).cloned() else {
            return Task::none();
        };
        self.video.queue.push(item);
        let last = self.video.queue.len() - 1;
        self.update_video(V::Goto(last))
    }

    /// Next / Previous on MPRIS follow the queue's new length.
    fn publish_queue(&self) {
        let v = &self.video;
        let can_next = v.queue.len() > 1
            && media::next_index(v.index, v.queue.len(), media::RepeatMode::Off, true).is_some();
        self.publish(MprisUpdate {
            can_next: Some(can_next),
            can_previous: Some(v.queue.len() > 1),
            ..Default::default()
        });
    }
}

/// The video view's body: the stage with the panel beside it, or — in a window under
/// 530 — the panel as the whole page (the stage stays in the tree with no width, so the
/// video keeps playing under it and nothing restarts when the panel closes).
pub fn beside<'a>(p: &'a Player, stage: ewe::Element<'a, Message>) -> ewe::Element<'a, Message> {
    let panel = view::panel(p);
    if p.panel_is_page() {
        ewe::iced::widget::row![container(stage).width(0.0), panel]
            .height(Length::Fill)
            .into()
    } else {
        ewe::iced::widget::row![stage, panel]
            .height(Length::Fill)
            .into()
    }
}
