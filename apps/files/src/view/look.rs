//! **Look** (phase 2d): the search bar and the panes' search results, quick
//! look (Space), and the preview pane's content (F9).
//!
//! - [`search`]: the bar over the panes (Ctrl+Shift+F) and the strip over a
//!   pane's results; the results themselves are a mode of the pane
//!   (`model::pane::search`), streamed by the back end as `search-results`.
//! - [`viewer`]: quick look over the window — pictures, video and audio
//!   (GStreamer), text and code with colours ([`highlight`], [`code`]),
//!   Markdown, PDF pages (poppler) — stepping through the folder.
//! - [`peek`]: what the preview pane shows for the selected file
//!   (`view::preview` draws it).
//!
//! Nothing here blocks the UI thread: every file is read, decoded, drawn or
//! played on a worker, and its answer comes back as a message.

// the code view, the syntax colours and Markdown are ewe-look's (shared with ewe
// Viewer, lifted from here); the paths inside Files stay `view::look::{code,…}`
pub use ewe_look::{code, highlight, md};
pub mod keys;
pub mod peek;
pub mod search;
pub mod viewer;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use ewe::app::Core;
use ewe::iced::{Subscription, Task, window};
use ewe::prelude::*;
use ewe::widget::toast;

use crate::app::{Files, Message};
use crate::model::pane::search::{KindFilter, SearchRun, SizeFilter, row_from_json};
use crate::model::{PaneId, Row};
use crate::services::events::Event;
use crate::services::media::{self, Session};
use crate::services::pdf::{Page, PdfInfo};
use crate::services::picture::{Decoded, Pictures};
use viewer::{Content, TextFile};

/// An answer shared by messages (cloned cheaply, equal when it is the same one).
#[derive(Debug)]
pub struct Shared<T>(pub Arc<T>);

impl<T> Shared<T> {
    pub fn new(t: T) -> Shared<T> {
        Shared(Arc::new(t))
    }
}

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(self.0.clone())
    }
}

impl<T> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl<T> std::ops::Deref for Shared<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

/// What the look area does.
#[derive(Debug, Clone, PartialEq)]
///
/// **Contract**: `ToggleSearch` (header button, Ctrl+Shift+F) and `QuickLook`
/// (Space, a menu) are sent by other areas; 2d adds its own below the line.
pub enum Msg {
    /// The header's search button.
    ToggleSearch(window::Id),
    /// Quick look at the pane's selected file.
    QuickLook(crate::model::PaneId),
    // ---- the area's own messages below ----
    /// Ctrl+Shift+F: open the bar (never closes it) and put the keyboard in it.
    OpenSearch(window::Id),
    SearchInput(window::Id, String),
    SearchKind(window::Id, KindFilter),
    SearchDays(window::Id, u64),
    SearchSize(window::Id, SizeFilter),
    SearchHidden(window::Id, bool),
    SearchEverywhere(window::Id, bool),
    /// Enter in the field, or the Search button.
    SearchSubmit(window::Id),
    /// Close search (the ×, or Esc in the field): the bar goes and the active
    /// pane goes back to its folder.
    SearchClose(window::Id),
    /// Whether `plocate` is on PATH (asked once).
    Plocate(bool),
    /// The strip's "Back to the folder".
    BackToFolder(PaneId),
    /// plocate's hits for a pane's run.
    Found(PaneId, u64, Result<Vec<Row>, String>),
    // quick look
    Close(window::Id),
    Step(window::Id, i64),
    First(window::Id),
    Last(window::Id),
    /// Open with the default app.
    External(window::Id),
    /// A click on the picture: fit ↔ 100 %.
    ToggleActual(window::Id),
    ScaleFactor(window::Id, f32),
    Picture(Shared<Decoded>),
    Text(window::Id, u64, Result<Shared<TextFile>, String>),
    MarkdownSource(window::Id, bool),
    /// A Markdown link: its address is copied (`onLink → copyPath`).
    Link(String),
    PdfOpened(window::Id, u64, Result<PdfInfo, String>),
    PdfPage(window::Id, u64, usize, Result<Shared<Page>, String>),
    PdfScrolled(window::Id, f32, f32),
    MediaStarted(window::Id, u64, Result<Shared<Session>, String>),
    Media(media::Event),
    Cover(window::Id, u64, Option<ewe::widget::Handle>),
    PlayPause(window::Id),
    Seek(window::Id, f32),
    SeekDone(window::Id),
    Skip(window::Id, i64),
    Mute(window::Id),
    ControlsHover(window::Id, bool),
    ControlsRest(window::Id, u64),
    // the preview pane
    PeekWanted(Row),
    Peeked(Shared<peek::Peek>),
}

/// The look area's state.
#[derive(Debug, Default)]
pub struct State {
    /// The windows whose search bar is open, and what it says.
    pub bars: HashMap<window::Id, search::Bar>,
    /// `plocate` is installed (asked when a bar first opens).
    pub plocate: Option<bool>,
    /// The quick look of each window that has one open.
    pub viewers: HashMap<window::Id, viewer::Viewer>,
    /// Quick look's decoded pictures.
    pub pictures: Pictures,
    /// What the preview pane shows, per file.
    pub peeks: peek::Peeks,
    /// Each window's scale factor, once asked.
    pub scale: HashMap<window::Id, f32>,
    pub seq: u64,
}

impl State {
    /// The search bar is open in `win` (the header's button is lit).
    pub fn search_shown(&self, win: window::Id) -> bool {
        self.bars.contains_key(&win)
    }

    /// A quick look covers `win`: the window's shortcut map rests (`onKey`
    /// returned while `viewer() !== null`).
    pub fn viewing(&self, win: window::Id) -> bool {
        self.viewers.contains_key(&win)
    }
}

fn open_bar(files: &mut Files, win: window::Id) -> Task<Message> {
    files.look.bars.entry(win).or_default();
    let ask = if files.look.plocate.is_none() {
        ewe::desktop::blocking(|| ewe_files_core::misc::on_path("plocate").is_some())
            .map(|p| Message::Look(Msg::Plocate(p)))
    } else {
        Task::none()
    };
    Task::batch([ewe::focus::to(search::field_id(win)), ask])
}

fn with_viewer(files: &mut Files, win: window::Id, seq: u64) -> Option<&mut viewer::Viewer> {
    files.look.viewers.get_mut(&win).filter(|v| v.seq == seq)
}

fn media_of(files: &mut Files, win: window::Id) -> Option<&mut viewer::MediaLook> {
    match &mut files.look.viewers.get_mut(&win)?.content {
        Content::Media(m) => Some(m),
        _ => None,
    }
}

pub fn update(files: &mut Files, core: &Core, msg: Msg) -> Task<Message> {
    let _ = core;
    match msg {
        Msg::ToggleSearch(win) => {
            // `setSearchOpen((s) => !s)`: closing leaves the results as they are
            if files.look.bars.remove(&win).is_some() {
                Task::none()
            } else {
                open_bar(files, win)
            }
        }
        Msg::OpenSearch(win) => open_bar(files, win),
        Msg::QuickLook(pane) => {
            let Some(win) = files
                .windows
                .iter()
                .find(|(_, w)| w.tabs.iter().any(|t| t.panes.contains(&pane)))
                .map(|(id, _)| *id)
            else {
                return Task::none();
            };
            viewer::open(files, win, pane)
        }
        Msg::SearchInput(win, v) => {
            if let Some(b) = files.look.bars.get_mut(&win) {
                b.query.text = v;
            }
            Task::none()
        }
        Msg::SearchKind(win, k) => {
            if let Some(b) = files.look.bars.get_mut(&win) {
                b.query.kind = k;
            }
            Task::none()
        }
        Msg::SearchDays(win, d) => {
            if let Some(b) = files.look.bars.get_mut(&win) {
                b.query.days = d;
            }
            Task::none()
        }
        Msg::SearchSize(win, z) => {
            if let Some(b) = files.look.bars.get_mut(&win) {
                b.query.size = z;
            }
            Task::none()
        }
        Msg::SearchHidden(win, on) => {
            if let Some(b) = files.look.bars.get_mut(&win) {
                b.query.hidden = on;
            }
            Task::none()
        }
        Msg::SearchEverywhere(win, on) => {
            if let Some(b) = files.look.bars.get_mut(&win) {
                b.everywhere = on;
            }
            Task::none()
        }
        Msg::SearchSubmit(win) => search::run(files, win),
        Msg::SearchClose(win) => {
            files.look.bars.remove(&win);
            match files.active_pane_of(win) {
                Some(p) => back_to_folder(files, p),
                None => Task::none(),
            }
        }
        Msg::Plocate(p) => {
            files.look.plocate = Some(p);
            Task::none()
        }
        Msg::BackToFolder(pane) => back_to_folder(files, pane),
        Msg::Found(pane, seq, result) => {
            let prefs = files.prefs.clone();
            match result {
                Ok(hits) => {
                    if let Some(p) = files.panes.get_mut(&pane) {
                        p.add_hits(seq, hits, true, &prefs);
                    }
                }
                Err(e) => {
                    if let Some(p) = files.panes.get_mut(&pane) {
                        p.add_hits(seq, Vec::new(), true, &prefs);
                    }
                    files.toasts.push(toast(e).danger());
                }
            }
            Task::none()
        }
        Msg::Close(win) => viewer::close(files, win),
        Msg::Step(win, d) => viewer::step(files, win, d),
        Msg::First(win) => viewer::go_to(files, win, 0),
        Msg::Last(win) => {
            let last = files
                .look
                .viewers
                .get(&win)
                .map_or(0, |v| v.items.len().saturating_sub(1));
            viewer::go_to(files, win, last)
        }
        Msg::External(win) => match files.look.viewers.get(&win).and_then(|v| v.row()) {
            Some(r) => Task::done(Message::OpenFile(r.path.clone())),
            None => Task::none(),
        },
        Msg::ToggleActual(win) => {
            let Some(v) = files.look.viewers.get_mut(&win) else {
                return Task::none();
            };
            v.actual = !v.actual;
            let Some(path) = v.row().map(|r| r.path.clone()) else {
                return Task::none();
            };
            let reduced = matches!(v.content, Content::Picture { max }
                if files.look.pictures.get(&path, Some(max))
                    .is_some_and(|p| p.as_ref().is_ok_and(|p| p.is_reduced())));
            if v.actual && reduced {
                // 100 % of a picture decoded smaller: the whole of it, now
                files
                    .look
                    .pictures
                    .want(&path, None)
                    .map(|d| Message::Look(Msg::Picture(Shared::new(d))))
            } else {
                Task::none()
            }
        }
        Msg::ScaleFactor(win, f) => {
            files.look.scale.insert(win, f);
            if let Some(v) = files.look.viewers.get_mut(&win)
                && (v.scale - f).abs() > f32::EPSILON
            {
                v.scale = f;
                // pictures and pages at the right sharpness for this screen
                if matches!(v.content, Content::Picture { .. }) {
                    return viewer::load(files, win);
                }
            }
            Task::none()
        }
        Msg::Picture(d) => {
            files.look.pictures.update((*d).clone());
            if let Some(v) = files
                .look
                .viewers
                .values_mut()
                .find(|v| v.row().is_some_and(|r| r.path == d.path))
            {
                v.ready();
            }
            Task::none()
        }
        Msg::Text(win, seq, r) => {
            if let Some(v) = with_viewer(files, win, seq) {
                v.ready();
                v.content = match r {
                    Ok(t) => {
                        // parsed on the worker that read it (`read_text`)
                        v.markdown = t.take_markdown();
                        Content::Text(t)
                    }
                    Err(_) => Content::Unreadable,
                };
            }
            Task::none()
        }
        Msg::MarkdownSource(win, src) => {
            if let Some(v) = files.look.viewers.get_mut(&win) {
                v.md_source = src;
            }
            Task::none()
        }
        Msg::Link(href) => {
            // `onLink`: only web links, and they are copied (`copyPath`)
            if href.starts_with("http://") || href.starts_with("https://") {
                files.toasts.push(toast(ewe::tr!("files-path-copied")));
                ewe::iced::clipboard::write(href)
            } else {
                Task::none()
            }
        }
        Msg::PdfOpened(win, seq, r) => {
            let width = viewer::pdf_width(files, win);
            let viewport = viewer::stage(files, win).doc.height;
            let Some(v) = with_viewer(files, win, seq) else {
                return Task::none();
            };
            match r {
                Ok(info) => {
                    let px = (width * v.scale.max(1.0)).round() as u32;
                    let mut p = viewer::PdfLook {
                        info,
                        width,
                        px,
                        pages: HashMap::new(),
                        pending: Default::default(),
                        offset: 0.0,
                        viewport,
                    };
                    let path = v.row().map(|r| r.path.clone()).unwrap_or_default();
                    let t = p.want(&path, win, seq);
                    v.content = Content::Pdf(p);
                    t
                }
                Err(_) => {
                    v.content = Content::Unreadable;
                    Task::none()
                }
            }
        }
        Msg::PdfPage(win, seq, i, r) => {
            let Some(v) = with_viewer(files, win, seq) else {
                return Task::none();
            };
            if let Content::Pdf(p) = &mut v.content {
                p.pending.remove(&i);
                if let Ok(page) = r {
                    p.pages.insert(i, (*page).clone());
                }
            }
            v.ready();
            Task::none()
        }
        Msg::PdfScrolled(win, offset, height) => {
            let Some(v) = files.look.viewers.get_mut(&win) else {
                return Task::none();
            };
            let seq = v.seq;
            let path = v.row().map(|r| r.path.clone()).unwrap_or_default();
            if let Content::Pdf(p) = &mut v.content {
                p.offset = offset;
                p.viewport = height;
                return p.want(&path, win, seq);
            }
            Task::none()
        }
        Msg::MediaStarted(win, seq, r) => {
            let Some(v) = with_viewer(files, win, seq) else {
                // the look moved on: dropping the session stops it
                return Task::none();
            };
            match (r, &mut v.content) {
                (Ok(s), Content::Media(m)) => m.session = Some(s),
                (Err(_), _) => v.content = Content::Failed,
                _ => {}
            }
            Task::none()
        }
        Msg::Media(e) => on_media(files, e),
        Msg::Cover(win, seq, c) => {
            if let Some(v) = with_viewer(files, win, seq)
                && let Content::Media(m) = &mut v.content
            {
                m.cover = c;
            }
            Task::none()
        }
        Msg::PlayPause(win) => {
            if let Some(m) = media_of(files, win)
                && let Some(s) = &m.session
            {
                if m.playing {
                    s.pause();
                } else {
                    if m.ended {
                        s.seek(Duration::ZERO, true);
                        m.ended = false;
                    }
                    s.play();
                }
                m.playing = !m.playing;
            }
            Task::none()
        }
        Msg::Seek(win, x) => {
            if let Some(m) = media_of(files, win) {
                m.seeking = Some(x);
                if let Some(s) = &m.session {
                    s.seek(Duration::from_secs_f32(x.max(0.0)), false);
                }
            }
            Task::none()
        }
        Msg::SeekDone(win) => {
            if let Some(m) = media_of(files, win)
                && let Some(x) = m.seeking.take()
            {
                m.position = Duration::from_secs_f32(x.max(0.0));
                m.ended = false;
                if let Some(s) = &m.session {
                    s.seek(m.position, true);
                }
            }
            Task::none()
        }
        Msg::Skip(win, dir) => {
            if let Some(m) = media_of(files, win)
                && let Some(s) = &m.session
            {
                let len = m.duration.unwrap_or_default();
                let at = if dir < 0 {
                    m.position.saturating_sub(viewer::SKIP)
                } else {
                    (m.position + viewer::SKIP).min(len)
                };
                m.position = at;
                s.seek(at, true);
            }
            Task::none()
        }
        Msg::Mute(win) => {
            if let Some(m) = media_of(files, win) {
                m.muted = !m.muted;
                if let Some(s) = &m.session {
                    s.set_muted(m.muted);
                }
            }
            Task::none()
        }
        Msg::ControlsHover(win, on) => {
            if let Some(m) = media_of(files, win)
                && m.hovered != on
            {
                m.hovered = on;
            }
            Task::none()
        }
        Msg::ControlsRest(win, seq) => {
            if let Some(v) = with_viewer(files, win, seq)
                && let Content::Media(m) = &mut v.content
            {
                m.fresh = false;
            }
            Task::none()
        }
        Msg::PeekWanted(row) => peek::make(row).map(|p| Message::Look(Msg::Peeked(Shared::new(p)))),
        Msg::Peeked(p) => {
            files.look.peeks.insert((*p).clone());
            Task::none()
        }
    }
}

fn back_to_folder(files: &mut Files, pane: PaneId) -> Task<Message> {
    let prefs = files.prefs.clone();
    let home = files.home.clone();
    let t = match files.panes.get_mut(&pane) {
        Some(p) => p.stop_search(&prefs, &home),
        None => Task::none(),
    };
    files.retitle();
    t
}

fn on_media(files: &mut Files, e: media::Event) -> Task<Message> {
    let id = e.session();
    let Some((win, v)) = files
        .look
        .viewers
        .iter_mut()
        .find(|(_, v)| match &v.content {
            Content::Media(m) => m.session.as_ref().is_some_and(|s| s.id == id),
            _ => false,
        })
    else {
        return Task::none();
    };
    let win = *win;
    let Content::Media(m) = &mut v.content else {
        return Task::none();
    };
    match e {
        media::Event::Frame(_, f) => {
            m.frame = Some(f);
            v.ready();
        }
        media::Event::Duration(_, d) => {
            m.duration = Some(d);
            if !m.video {
                v.ready();
            }
        }
        media::Event::Position(_, p) => {
            if m.seeking.is_none() {
                m.position = p;
            }
        }
        media::Event::Playing(_, on) => m.playing = on,
        media::Event::Ended(_) => {
            m.playing = false;
            m.ended = true;
            if let Some(d) = m.duration {
                m.position = d;
            }
            // `<audio onEnded={() => step(1)}>`: the next file plays
            if !m.video {
                return viewer::step(files, win, 1);
            }
        }
        media::Event::Error(_, _) => v.content = Content::Failed,
    }
    Task::none()
}

/// The back end's events this area owns (`search-results`).
pub fn on_event(files: &mut Files, event: &Event) -> Task<Message> {
    if event.name != "search-results" {
        return Task::none();
    }
    let p = &event.payload;
    let Some((pane, seq)) = p["window"].as_str().and_then(SearchRun::parse_key) else {
        return Task::none();
    };
    let done = p["done"].as_bool().unwrap_or(false);
    let hits: Vec<Row> = p["items"]
        .as_array()
        .map(|a| a.iter().filter_map(row_from_json).collect())
        .unwrap_or_default();
    let prefs = files.prefs.clone();
    if let Some(pane) = files.panes.get_mut(&pane) {
        pane.add_hits(seq, hits, done, &prefs);
    }
    Task::none()
}

/// The search bar over the panes; `None` while closed.
pub fn search_bar<'a>(files: &'a Files, window: window::Id) -> Option<Element<'a, Message>> {
    search::view(files, window)
}

/// The quick look overlay; `None` while closed.
pub fn quick_look<'a>(files: &'a Files, window: window::Id) -> Option<Element<'a, Message>> {
    viewer::view(files, window)
}

/// Video frames and the player's news; the preview pane's wants.
pub fn subscription() -> Subscription<Message> {
    Subscription::batch([
        media::subscription().map(|e| Message::Look(Msg::Media(e))),
        peek::subscription().map(|r| Message::Look(Msg::PeekWanted(r))),
    ])
}

/// The window was closed: its look and its bar go.
pub fn forget_window(files: &mut Files, win: window::Id) {
    if files.look.viewers.remove(&win).is_some() {
        crate::services::pdf::release(None);
    }
    files.look.bars.remove(&win);
    files.look.scale.remove(&win);
}

/// `--shot=quicklook|search`: the old `runShot` scenes of this area.
pub fn shot(
    files: &mut Files,
    win: window::Id,
    pane: PaneId,
    scene: &str,
) -> Option<Task<Message>> {
    match scene {
        "quicklook" => {
            // the row `--select=` picked, else the fixture's usual suspects
            let p = files.panes.get_mut(&pane)?;
            if p.selection.is_empty() {
                let i = p
                    .rows
                    .iter()
                    .position(|r| r.name == "sunset.png" || r.name == "README.md")
                    .or_else(|| p.rows.iter().position(|r| !r.dir))?;
                p.selection.select_only(i);
            }
            Some(viewer::open(files, win, pane))
        }
        "search" => {
            // the bar opens empty and the pane searches (`after(200, startSearch)`)
            let open = open_bar(files, win);
            let q = crate::model::pane::search::Query {
                text: "report".into(),
                ..Default::default()
            };
            Some(Task::batch([open, search::start(files, pane, q, false)]))
        }
        _ => None,
    }
}

/// Paths of the files a look shows (tests).
pub fn looking_at(files: &Files, win: window::Id) -> Option<PathBuf> {
    files.look.viewers.get(&win)?.row().map(|r| r.path.clone())
}
