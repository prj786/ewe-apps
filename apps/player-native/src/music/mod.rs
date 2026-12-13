//! The music view (`MusicView.tsx` + `music.css` + `audio.ts`, 0.8.1): the library
//! (Albums, Artists, Songs, Playlists, Queue), an album's and an artist's page, Now
//! playing, search, the bar with shuffle / repeat / volume, the queue and `.m3u`
//! playlists, MPRIS for music, the narrow tiers — on GStreamer, gapless.
//!
//! - [`library`]: the catalog (sorted, grouped, searchable; built on a worker from the
//!   index, then from the scan) and `music.ts`' rules.
//! - [`engine`]: playbin3 with sound only, gapless through `about-to-finish`.
//! - [`art`]: covers decoded on workers, rounded in their pixels; the MPRIS art file.
//! - [`views`]: the nav (column, rail, tabs), the head (title, search, ⋯), the pages;
//!   [`rows`]: song rows (built only where they are in view), [`now`]: Now playing,
//!   [`bar`]: the transport, [`queue`]: the queue and its menu, [`playlists`]: open /
//!   save.
//!
//! The state is [`Music`] in the app; [`Player::update_music`] runs every [`Msg`].

pub mod art;
pub mod bar;
pub mod engine;
pub mod library;
pub mod now;
pub mod playlists;
pub mod queue;
pub mod rows;
pub mod views;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use ewe::iced::futures::SinkExt;
use ewe::iced::widget::scrollable::Viewport;
use ewe::iced::{Subscription, Task};
use ewe::widget::toast;
use ewe_player_core::library::Track;
use ewe_player_core::media::{MediaItem, RepeatMode, next_index, previous_index};
use ewe_player_core::mpris::{MprisUpdate, TrackMeta};
use ewe_player_core::phone::Phone;
use tokio::sync::mpsc;

use crate::app::{Key, Message, Player};
use crate::state::MusicView;

pub use library::Catalog;
pub use views::view;

/// The search field (Ctrl+F and / focus it).
pub const SEARCH: &str = "music-search";
/// The page's scrolling area (lists and grids).
pub const CONTENT: &str = "music-content";
/// The ⋯ button the queue menu hangs from.
pub const MENU_BUTTON: &str = "music-menu";

/// What the page shows.
#[derive(Debug, Clone, PartialEq)]
pub enum View {
    Main(MusicView),
    /// an album, by its key
    Album(String),
    /// an artist, by name
    Artist(String),
    Now,
}

/// A list of songs a row belongs to (what a double click plays).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum List {
    /// every song (Songs)
    Songs,
    /// the search's results
    Found,
    /// an album's songs (its index in the catalog)
    Album(usize),
    /// the queue (Queue, Now playing)
    Queue,
}

/// The window's width picks the nav (`navMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Nav {
    /// the labelled column
    Column,
    /// icons only, the labels as hints (< 720)
    Rail,
    /// a segmented control over the list (< 520)
    Top,
}

/// The rail below this width (`navMode`).
pub const RAIL_BELOW: f32 = 720.0;
/// The segmented control below this width.
pub const TOP_BELOW: f32 = 520.0;
/// The bar is the transport alone below this width (`@container app (width < 420px)`).
pub const TINY_BELOW: f32 = 420.0;
/// A window this short scrolls as a whole (`@media (max-height: 320px)`).
pub const SHORT_BELOW: f32 = 320.0;

pub fn nav_for(width: f32) -> Nav {
    if width < TOP_BELOW {
        Nav::Top
    } else if width < RAIL_BELOW {
        Nav::Rail
    } else {
        Nav::Column
    }
}

#[derive(Debug, Clone)]
pub enum Msg {
    /// The library: the index read, or a scan done (`true`).
    Library(library::Shared, bool),
    Rescan,
    /// A request's songs, the ones not in the library read on a worker.
    Resolved {
        paths: Vec<String>,
        read: Vec<Track>,
        append: bool,
    },
    Nav(MusicView),
    OpenAlbum(usize),
    OpenArtist(usize),
    Back,
    ShowNow,
    Query(String),
    ClearQuery,
    /// Enter in the search field: play what it found
    SearchSubmit,
    FocusSearch,
    /// Play a list from one of its songs.
    PlayFrom(List, usize),
    PlayAlbum(usize, bool),
    AddAlbum(usize),
    /// Remove the queue's song at this place.
    Remove(usize),
    Toggle,
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    SeekTo(f64),
    SeekBy(f64),
    Volume(f64),
    VolumeBy(f64),
    ToggleMute,
    Shuffle(bool),
    CycleRepeat,
    Repeat(RepeatMode),
    Rate(f64),
    Menu(bool),
    SaveQueue,
    SavePicked(Option<std::path::PathBuf>),
    Saved(Result<String, String>),
    OpenPlaylist(Option<String>),
    AddFiles,
    ClearQueue,
    OpenFolder,
    SendTo(Phone),
    Engine(engine::Event),
    Covers(Vec<art::Want>),
    CoversLoaded(Vec<art::Loaded>),
    /// The MPRIS art file of a song (its path, the `file://` URL).
    Art(String, Option<String>),
    /// What a failed song's streams were (ffprobe), for the words.
    Failed(String, Option<Vec<ewe_player_core::probe::ProbedStream>>),
    Scrolled(Viewport),
}

/// The music side's state.
pub struct Music {
    pub lib: library::Shared,
    pub view: View,
    pub query: String,
    /// the search's results (indices into the catalog), while there is a query
    pub found: Vec<usize>,
    pub queue: Vec<Track>,
    pub index: usize,
    pub playing: bool,
    pub time: f64,
    pub duration: f64,
    pub error: Option<String>,
    /// the ⋯ menu is open
    pub menu: bool,
    pub covers: art::Covers,
    /// the scroll of the page's list: (offset, viewport height)
    pub scroll: (f32, f32),
    /// the scene asked for (screenshots), once the library is in
    pub restored: bool,
    engine: Option<engine::Engine>,
    /// the song the engine plays (its token); 0: nothing loaded
    token: u64,
    /// the songs planned after it, in order: queue place, path, token
    plan: Vec<(usize, String, u64)>,
    /// every token handed out lately → its path (an old plan's song can still start)
    issued: HashMap<u64, String>,
    /// the last song ended and nothing followed
    ended: bool,
    /// requests that came before the library was read
    pending: Vec<(Vec<MediaItem>, bool)>,
    random: library::Random,
    published: Instant,
    rate: f64,
    /// the art file of a song, as MPRIS has it: (path, `file://` URL)
    art_for: Option<(String, String)>,
    scanning: bool,
}

impl Default for Music {
    fn default() -> Self {
        Music {
            lib: Arc::new(Catalog::default()),
            view: View::Main(MusicView::Albums),
            query: String::new(),
            found: Vec::new(),
            queue: Vec::new(),
            index: 0,
            playing: false,
            time: 0.0,
            duration: 0.0,
            error: None,
            menu: false,
            covers: art::Covers::default(),
            scroll: (0.0, 0.0),
            restored: false,
            engine: None,
            token: 0,
            plan: Vec::new(),
            issued: HashMap::new(),
            ended: false,
            pending: Vec::new(),
            random: library::Random::from_time(),
            published: Instant::now(),
            rate: 1.0,
            art_for: None,
            scanning: false,
        }
    }
}

impl std::fmt::Debug for Music {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Music")
            .field("lib", &self.lib)
            .field("view", &self.view)
            .field("queue", &self.queue.len())
            .field("index", &self.index)
            .field("playing", &self.playing)
            .finish()
    }
}

fn m(msg: Msg) -> Message {
    Message::Music(msg)
}

// ---------------------------------------------------------------------------
// The engine's events, to the UI
// ---------------------------------------------------------------------------

struct Bus {
    tx: mpsc::UnboundedSender<engine::Event>,
    rx: Mutex<Option<mpsc::UnboundedReceiver<engine::Event>>>,
}

fn bus() -> &'static Bus {
    static BUS: OnceLock<Bus> = OnceLock::new();
    BUS.get_or_init(|| {
        let (tx, rx) = mpsc::unbounded_channel();
        Bus {
            tx,
            rx: Mutex::new(Some(rx)),
        }
    })
}

fn engine_events() -> Subscription<engine::Event> {
    Subscription::run(|| {
        ewe::iced::stream::channel(
            16,
            async |mut out: ewe::iced::futures::channel::mpsc::Sender<engine::Event>| {
                let rx = bus().rx.lock().ok().and_then(|mut g| g.take());
                let Some(mut rx) = rx else {
                    return std::future::pending().await;
                };
                while let Some(e) = rx.recv().await {
                    if out.send(e).await.is_err() {
                        break;
                    }
                }
            },
        )
    })
}

impl Music {
    /// Songs asked for (argv, Open files…, a second launch, a playlist): resolved
    /// against the library on a worker, then played (`playAudio` + the request
    /// effect). Before the library was read they wait for it.
    pub fn request(&mut self, items: Vec<MediaItem>, append: bool) -> Task<Message> {
        if !self.lib.loaded {
            self.pending.push((items, append));
            return Task::none();
        }
        let paths: Vec<String> = items.into_iter().map(|i| i.path).collect();
        let missing: Vec<String> = paths
            .iter()
            .filter(|p| self.lib.find(p).is_none())
            .cloned()
            .collect();
        if missing.is_empty() {
            return Task::done(m(Msg::Resolved {
                paths,
                read: Vec::new(),
                append,
            }));
        }
        ewe::desktop::blocking(move || {
            let read = ewe_player_core::library::tracks_for(&missing);
            (paths, read)
        })
        .map(move |(paths, read)| {
            m(Msg::Resolved {
                paths,
                read,
                append,
            })
        })
    }

    /// Rescan the music folder (one scan at a time).
    pub fn rescan(&mut self) -> Task<Message> {
        if self.scanning {
            return Task::none();
        }
        self.scanning = true;
        let known = self.lib.tracks.clone();
        let roots = ewe_player_core::library::roots();
        ewe::desktop::blocking(move || library::scan(&roots, &known))
            .map(|c| m(Msg::Library(Arc::new(c), true)))
    }

    /// The library: the index first (a worker), then a scan of what changed.
    pub fn start(&mut self) -> Task<Message> {
        self.scanning = true;
        let roots = ewe_player_core::library::roots();
        ewe::desktop::blocking(move || library::read_index(&roots))
            .map(|c| m(Msg::Library(Arc::new(c), false)))
    }

    pub fn scanning(&self) -> bool {
        self.scanning
    }

    /// The engine's events, the covers' wants.
    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            engine_events().map(|e| m(Msg::Engine(e))),
            art::subscription().map(|w| m(Msg::Covers(w))),
        ])
    }

    pub fn current(&self) -> Option<&Track> {
        self.queue.get(self.index)
    }

    /// The song the engine plays (its token; 0: none loaded).
    pub fn token(&self) -> u64 {
        self.token
    }

    /// The songs planned after it: queue place, path, token.
    pub fn planned(&self) -> &[(usize, String, u64)] {
        &self.plan
    }

    /// The last song ended and nothing followed.
    pub fn ended(&self) -> bool {
        self.ended
    }

    /// Requests waiting for the library to be read.
    pub fn waiting(&self) -> usize {
        self.pending.len()
    }

    fn engine(&mut self) -> &engine::Engine {
        self.engine.get_or_insert_with(|| {
            engine::Engine::new(Arc::new(|e| {
                let _ = bus().tx.send(e);
            }))
        })
    }

    /// The tab the nav lights (`navKind`).
    pub fn nav_kind(&self) -> Option<MusicView> {
        match &self.view {
            View::Main(v) => Some(*v),
            View::Album(_) => Some(MusicView::Albums),
            View::Artist(_) => Some(MusicView::Artists),
            View::Now => None,
        }
    }

    /// The songs of a list (what a double click on one of its rows plays).
    pub fn list(&self, list: List) -> Vec<Track> {
        let lib = &self.lib;
        match list {
            List::Songs => lib.tracks.clone(),
            List::Found => self.found.iter().map(|&i| lib.tracks[i].clone()).collect(),
            List::Album(a) => lib
                .albums
                .get(a)
                .map(|al| al.tracks.iter().map(|&i| lib.tracks[i].clone()).collect())
                .unwrap_or_default(),
            List::Queue => self.queue.clone(),
        }
    }

    /// `found()`: the search's results, or every song.
    fn found_or_all(&self) -> Vec<Track> {
        if self.query.trim().is_empty() {
            self.lib.tracks.clone()
        } else {
            self.list(List::Found)
        }
    }

    fn remember(&mut self, token: u64, path: &str) {
        self.issued.insert(token, path.to_string());
        if self.issued.len() > 64 {
            let keep: std::collections::HashSet<u64> = std::iter::once(self.token)
                .chain(self.plan.iter().map(|p| p.2))
                .collect();
            self.issued.retain(|t, _| keep.contains(t));
        }
    }
}

impl Player {
    pub fn update_music(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Library(lib, scanned) => self.library_in(lib, scanned),
            Msg::Rescan => {
                self.music.menu = false;
                self.music.rescan()
            }
            Msg::Resolved {
                paths,
                read,
                append,
            } => self.resolved(paths, read, append),
            Msg::Nav(v) => {
                self.music.query.clear();
                self.music.found.clear();
                self.set_view(View::Main(v))
            }
            Msg::OpenAlbum(a) => match self.music.lib.albums.get(a) {
                Some(al) => {
                    let key = al.key.clone();
                    self.set_view(View::Album(key))
                }
                None => Task::none(),
            },
            Msg::OpenArtist(a) => match self.music.lib.artists.get(a) {
                Some(ar) => {
                    let name = ar.name.clone();
                    self.set_view(View::Artist(name))
                }
                None => Task::none(),
            },
            Msg::Back => {
                let to = self.music.nav_kind().unwrap_or(MusicView::Albums);
                self.set_view(View::Main(to))
            }
            Msg::ShowNow => {
                self.music.query.clear();
                self.music.found.clear();
                self.set_view(View::Now)
            }
            Msg::Query(q) => {
                self.music.query = q;
                self.music.found = if self.music.query.trim().is_empty() {
                    Vec::new()
                } else {
                    self.music.lib.search(&self.music.query)
                };
                self.music.scroll.0 = 0.0;
                snap_top()
            }
            Msg::ClearQuery => {
                self.music.query.clear();
                self.music.found.clear();
                Task::none()
            }
            Msg::SearchSubmit => {
                let list = self.music.found_or_all();
                let first = list.first().cloned();
                self.play_list(list, first)
            }
            Msg::FocusSearch => {
                if self.page() != crate::app::Page::Music {
                    return Task::none();
                }
                ewe::focus::to(SEARCH)
            }
            Msg::PlayFrom(list, i) => {
                let songs = self.music.list(list);
                let start = songs.get(i).cloned();
                if list == List::Queue && !self.state.music.shuffle {
                    // a row of the queue: `playList(queue, it)` plays it where it is
                    if i < self.music.queue.len() {
                        self.music.index = i;
                        self.music.error = None;
                        return Task::batch([self.music_load(true), self.save_music()]);
                    }
                    return Task::none();
                }
                // (with shuffle on, 0.8.1 shuffled the queue again behind it)
                self.play_list(songs, start)
            }
            Msg::PlayAlbum(a, shuffle) => {
                if shuffle && !self.state.music.shuffle {
                    self.state.music.shuffle = true;
                    self.music_publish(MprisUpdate {
                        shuffle: Some(true),
                        ..Default::default()
                    });
                }
                let songs = self.music.list(List::Album(a));
                let t = self.play_list(songs, None);
                Task::batch([t, self.save_state()])
            }
            Msg::AddAlbum(a) => {
                let songs = self.music.list(List::Album(a));
                let was_empty = self.music.queue.is_empty();
                self.music.queue.extend(songs);
                if was_empty {
                    self.music.index = 0;
                }
                self.replan();
                Task::batch([self.music_meta(), self.save_music()])
            }
            Msg::Remove(i) => self.remove_at(i),
            Msg::Toggle => self.music_toggle(),
            Msg::Play => self.music_play(),
            Msg::Pause => {
                if let Some(e) = &self.music.engine {
                    e.pause();
                }
                Task::none()
            }
            Msg::Stop => {
                if let Some(e) = &self.music.engine {
                    e.pause();
                    e.seek(0.0);
                }
                self.music.time = 0.0;
                Task::none()
            }
            Msg::Next => self.music_next(true),
            Msg::Previous => self.music_previous(),
            Msg::SeekTo(s) => self.music_seek(s),
            Msg::SeekBy(d) => {
                let to = self.music.time + d;
                self.music_seek(to)
            }
            Msg::Volume(v) => self.set_music_volume(v),
            Msg::VolumeBy(d) => {
                let v = self.state.music.volume + d;
                self.set_music_volume(v)
            }
            Msg::ToggleMute => {
                let v = if self.state.music.volume == 0.0 {
                    0.8
                } else {
                    0.0
                };
                self.set_music_volume(v)
            }
            Msg::Shuffle(on) => self.set_shuffle(on),
            Msg::CycleRepeat => {
                let next = match self.state.music.repeat {
                    RepeatMode::Off => RepeatMode::All,
                    RepeatMode::All => RepeatMode::One,
                    RepeatMode::One => RepeatMode::Off,
                };
                self.set_repeat(next)
            }
            Msg::Repeat(r) => self.set_repeat(r),
            Msg::Rate(r) => {
                self.music.rate = r.clamp(0.25, 3.0);
                let at = self.music.time;
                if let Some(e) = &self.music.engine {
                    e.set_rate(self.music.rate, at);
                }
                self.music_publish(MprisUpdate {
                    rate: Some(self.music.rate),
                    ..Default::default()
                });
                Task::none()
            }
            Msg::Menu(open) => {
                self.music.menu = open;
                if open {
                    return self.refresh_phones();
                }
                Task::none()
            }
            Msg::SaveQueue => {
                self.music.menu = false;
                self.save_queue_dialog()
            }
            Msg::SavePicked(path) => self.save_queue_to(path),
            Msg::Saved(r) => {
                match r {
                    Ok(name) => self.toasts.push(toast(format!("Saved {name}")).success()),
                    Err(e) => self
                        .toasts
                        .push(toast(format!("Could not save: {e}")).danger()),
                };
                self.music.rescan()
            }
            Msg::OpenPlaylist(path) => {
                self.music.menu = false;
                match path {
                    Some(p) => crate::app::open_targets(vec![p], Vec::new(), false),
                    None => Task::done(Message::OpenPlaylist),
                }
            }
            Msg::AddFiles => {
                self.music.menu = false;
                Task::done(Message::OpenFiles)
            }
            Msg::ClearQueue => {
                self.music.menu = false;
                if let Some(e) = &self.music.engine {
                    e.stop();
                }
                self.music.queue.clear();
                self.music.index = 0;
                self.music.playing = false;
                self.music.token = 0;
                self.music.plan.clear();
                self.music.time = 0.0;
                self.music.duration = 0.0;
                self.music_publish(MprisUpdate {
                    status: Some("stopped".into()),
                    ..Default::default()
                });
                self.save_music()
            }
            Msg::OpenFolder => {
                let root = self.music.lib.roots.first().cloned();
                match root {
                    Some(r) => ewe::desktop::open(r).map(|_| Message::Nothing),
                    None => Task::none(),
                }
            }
            Msg::SendTo(phone) => {
                self.music.menu = false;
                let Some(t) = self.music.current().cloned() else {
                    return Task::none();
                };
                self.toasts
                    .push(toast(format!("Sending to {}…", phone.name)).busy());
                let paths = vec![std::path::PathBuf::from(&t.path)];
                let id = phone.id.clone();
                ewe::desktop::blocking(move || ewe_player_core::phone::send(&id, &paths))
                    .map(move |o| Message::Sent(phone.clone(), o, 1))
            }
            Msg::Engine(e) => self.on_engine(e),
            Msg::Covers(wants) => self
                .music
                .covers
                .wanted(wants)
                .map(|l| m(Msg::CoversLoaded(l))),
            Msg::CoversLoaded(l) => {
                self.music.covers.loaded(l);
                Task::none()
            }
            Msg::Art(path, url) => {
                let Some(url) = url else { return Task::none() };
                self.music.art_for = Some((path.clone(), url));
                if self.music.current().map(|t| t.path.as_str()) != Some(path.as_str()) {
                    return Task::none();
                }
                self.music_publish(MprisUpdate {
                    metadata: self.meta(),
                    ..Default::default()
                });
                Task::none()
            }
            Msg::Failed(path, streams) => {
                let Some(t) = self.music.current().filter(|t| t.path == path).cloned() else {
                    return Task::none();
                };
                let facts = ewe_player_core::failure::FailureFacts {
                    name: t.title.clone(),
                    remote: false,
                    streams: streams.as_deref(),
                    media_error_code: Some(4),
                    support: self.support,
                    link: None,
                };
                let msg = ewe_player_core::failure::decode_failure_message(&facts);
                self.music.error = Some(msg.detail.clone());
                self.toasts.push(
                    toast(format!("{}. {}", msg.title, msg.detail))
                        .danger()
                        .timeout(Duration::from_secs(8)),
                );
                Task::none()
            }
            Msg::Scrolled(v) => {
                self.music.scroll = (v.absolute_offset().y, v.bounds().height);
                Task::none()
            }
        }
    }

    // --- the library ------------------------------------------------------------------

    fn library_in(&mut self, lib: library::Shared, scanned: bool) -> Task<Message> {
        let first = !self.music.lib.loaded;
        self.music.lib = lib;
        if scanned {
            self.music.scanning = false;
            if self.music.lib.changed {
                // a song's picture may be another now
                self.music.covers.clear();
            }
        }
        // the search and the queue follow the new catalog
        if !self.music.query.trim().is_empty() {
            self.music.found = self.music.lib.search(&self.music.query);
        }
        let mut tasks = Vec::new();
        if !scanned {
            // the index is in: now walk the folder for what changed
            let known = self.music.lib.tracks.clone();
            let roots = ewe_player_core::library::roots();
            tasks.push(
                ewe::desktop::blocking(move || library::scan(&roots, &known))
                    .map(|c| m(Msg::Library(Arc::new(c), true))),
            );
        }
        if first {
            // the page the music view showed last time (a pref), unless one was picked
            if self.music.view == View::Main(MusicView::Albums) {
                self.music.view = View::Main(self.state.music.view);
            }
            for (items, append) in std::mem::take(&mut self.music.pending) {
                tasks.push(self.music.request(items, append));
            }
        }
        if !self.music.restored && !self.music.lib.tracks.is_empty() {
            tasks.push(self.restore());
        }
        Task::batch(tasks)
    }

    /// The first time the library has songs: the scene (screenshots), else the queue
    /// that was playing last time (paused, as 0.8.1 restored it).
    fn restore(&mut self) -> Task<Message> {
        self.music.restored = true;
        if let Some(scene) = self.scene.clone()
            && scene.starts_with("music")
        {
            return self.music_scene(&scene);
        }
        if !self.music.queue.is_empty() {
            return Task::none();
        }
        let q: Vec<Track> = self
            .state
            .music
            .queue
            .iter()
            .filter_map(|p| self.music.lib.find(p))
            .map(|i| self.music.lib.tracks[i].clone())
            .collect();
        if q.is_empty() {
            return Task::none();
        }
        self.music.index = self.state.music.index.min(q.len() - 1);
        self.music.queue = q;
        self.music.duration = self.music.current().and_then(|t| t.duration).unwrap_or(0.0);
        self.music_meta()
    }

    /// The `music-*` scenes (`scripts/player-scenes.md`), once the library is in.
    pub fn music_scene(&mut self, scene: &str) -> Task<Message> {
        let lib = self.music.lib.clone();
        match scene {
            "music-album" => {
                if let Some(a) = lib.albums.first() {
                    self.music.view = View::Album(a.key.clone());
                }
                Task::none()
            }
            "music-songs" => {
                self.music.view = View::Main(MusicView::Songs);
                Task::none()
            }
            "music-albums" => {
                self.music.view = View::Main(MusicView::Albums);
                Task::none()
            }
            "music-now" | "music-playing" => {
                let first = lib.tracks.first().cloned();
                let t = self.play_list(lib.tracks.clone(), first);
                if scene == "music-now" {
                    self.music.view = View::Now;
                }
                t
            }
            // the port's own (0.8.1 had no flag for these pages)
            "music-artists" => {
                self.music.view = View::Main(MusicView::Artists);
                Task::none()
            }
            "music-artist" => {
                if let Some(a) = lib.artists.iter().max_by_key(|a| a.albums.len()) {
                    self.music.view = View::Artist(a.name.clone());
                }
                Task::none()
            }
            "music-playlists" => {
                self.music.view = View::Main(MusicView::Playlists);
                Task::none()
            }
            "music-search" => {
                self.music.view = View::Main(MusicView::Songs);
                self.update_music(Msg::Query("light".into()))
            }
            "music-queue" | "music-menu" => {
                let first = lib.tracks.first().cloned();
                let t = self.play_list(lib.tracks.clone(), first);
                self.music.view = View::Main(MusicView::Queue);
                self.music.menu = scene == "music-menu";
                t
            }
            _ => Task::none(),
        }
    }

    fn resolved(&mut self, paths: Vec<String>, read: Vec<Track>, append: bool) -> Task<Message> {
        let lib = self.music.lib.clone();
        let by_path: HashMap<&str, &Track> = read.iter().map(|t| (t.path.as_str(), t)).collect();
        let known: Vec<Option<usize>> = paths.iter().map(|p| lib.find(p)).collect();
        let mut tracks: Vec<Track> = paths
            .iter()
            .zip(&known)
            .filter_map(|(p, k)| match k {
                Some(i) => Some(lib.tracks[*i].clone()),
                None => by_path.get(p.as_str()).map(|t| (*t).clone()),
            })
            .collect();
        let external = known.iter().all(Option::is_none);
        let mut start = tracks.first().cloned();
        if !append
            && tracks.len() == 1
            && !external
            && let Some(i) = known[0]
            && let Some(a) = lib.album_of(i)
        {
            // one song from the library: its album, from there
            tracks = lib.albums[a]
                .tracks
                .iter()
                .map(|&k| lib.tracks[k].clone())
                .collect();
            start = Some(lib.tracks[i].clone());
        }
        if tracks.is_empty() {
            self.toasts
                .push(toast("Nothing playable there").icon("triangle-alert"));
            return Task::none();
        }
        self.music.restored = true;
        self.music.query.clear();
        self.music.found.clear();
        if append {
            let n = tracks.len();
            let was_empty = self.music.queue.is_empty();
            self.music.queue.extend(tracks);
            let mut tasks = vec![self.save_music()];
            if was_empty {
                self.music.index = 0;
                tasks.push(self.music_play());
            } else {
                self.replan();
            }
            self.toast(format!("Added {}", library::plural(n, "song")));
            return Task::batch(tasks);
        }
        let mut tasks = Vec::new();
        if external {
            tasks.push(self.set_view(View::Now));
        } else if let Some(s) = &start
            && let Some(i) = lib.find(&s.path)
            && let Some(a) = lib.album_of(i)
        {
            tasks.push(self.set_view(View::Album(lib.albums[a].key.clone())));
        }
        tasks.push(self.play_list(tracks, start));
        Task::batch(tasks)
    }

    // --- the page -----------------------------------------------------------------------

    fn set_view(&mut self, v: View) -> Task<Message> {
        if self.music.view == v {
            return Task::none();
        }
        self.music.view = v;
        self.music.scroll.0 = 0.0;
        Task::batch([snap_top(), self.save_music()])
    }

    /// The queue, the place in it and the page into the prefs (0.8.1's effect), saved
    /// a moment later.
    fn save_music(&mut self) -> Task<Message> {
        let paths: Vec<String> = self.music.queue.iter().map(|t| t.path.clone()).collect();
        let view = match &self.music.view {
            View::Main(v) => *v,
            _ => MusicView::Albums,
        };
        let p = &mut self.state.music;
        if p.queue == paths && p.index == self.music.index && p.view == view {
            return Task::none();
        }
        p.queue = paths;
        p.index = self.music.index;
        p.view = view;
        self.save_state()
    }

    // --- playing ------------------------------------------------------------------------

    /// `playList`: the list becomes the queue (shuffled behind its first song when
    /// shuffle is on) and plays from `start`.
    pub fn play_list(&mut self, list: Vec<Track>, start: Option<Track>) -> Task<Message> {
        if list.is_empty() {
            return Task::none();
        }
        let first = start.unwrap_or_else(|| list[0].clone());
        let q = if self.state.music.shuffle {
            library::shuffled(&list, Some(&first), &mut self.music.random)
        } else {
            list
        };
        self.music.index = q.iter().position(|t| t.path == first.path).unwrap_or(0);
        self.music.queue = q;
        self.music.error = None;
        Task::batch([self.music_load(true), self.save_music()])
    }

    /// Hand the current song to the engine (playing or paused on its first sample)
    /// with the next ones planned.
    fn music_load(&mut self, play: bool) -> Task<Message> {
        let Some(track) = self.music.current().cloned() else {
            return Task::none();
        };
        let token = engine::next_token();
        self.music.token = token;
        self.music.ended = false;
        self.music.time = 0.0;
        self.music.duration = track.duration.unwrap_or(0.0);
        self.music.remember(token, &track.path);
        self.music.plan.clear();
        self.compute_plan();
        let upcoming = self.upcoming();
        let volume = self.state.music.volume;
        let rate = self.music.rate;
        let e = self.music.engine();
        e.set_volume(volume);
        e.load(&track.path, token, play, &upcoming);
        if (rate - 1.0).abs() > 1e-6 {
            e.set_rate(rate, 0.0);
        }
        self.music_meta()
    }

    /// The next two songs after the current one (`nextIndex` as an ended song would
    /// ask it), keeping the tokens of what stayed planned.
    fn compute_plan(&mut self) {
        let len = self.music.queue.len();
        let repeat = self.state.music.repeat;
        let old = std::mem::take(&mut self.music.plan);
        let mut at = self.music.index;
        for k in 0..2 {
            let Some(j) = next_index(at, len, repeat, false) else {
                break;
            };
            let path = self.music.queue[j].path.clone();
            let token = match old.get(k) {
                Some((oj, op, ot)) if *oj == j && *op == path => *ot,
                _ => engine::next_token(),
            };
            self.music.remember(token, &path);
            self.music.plan.push((j, path, token));
            at = j;
        }
    }

    fn upcoming(&self) -> Vec<(String, u64)> {
        self.music
            .plan
            .iter()
            .map(|(_, p, t)| (p.clone(), *t))
            .collect()
    }

    /// The queue or repeat changed: plan again and tell the engine.
    fn replan(&mut self) {
        if self.music.token == 0 {
            return;
        }
        self.compute_plan();
        let upcoming = self.upcoming();
        if let Some(e) = &self.music.engine {
            e.set_upcoming(&upcoming);
        }
    }

    fn music_play(&mut self) -> Task<Message> {
        if self.music.current().is_none() {
            return Task::none();
        }
        if self.music.token == 0 || self.music.ended {
            return self.music_load(true);
        }
        if let Some(e) = &self.music.engine {
            e.play();
        }
        Task::none()
    }

    /// `toggle`: nothing queued plays what the page lists; else play / pause.
    fn music_toggle(&mut self) -> Task<Message> {
        if self.music.current().is_none() {
            let list = self.music.found_or_all();
            return self.play_list(list, None);
        }
        if self.music.playing {
            if let Some(e) = &self.music.engine {
                e.pause();
            }
            Task::none()
        } else {
            self.music_play()
        }
    }

    /// `next(manual)`: where the queue goes after this song.
    fn music_next(&mut self, manual: bool) -> Task<Message> {
        let len = self.music.queue.len();
        match next_index(self.music.index, len, self.state.music.repeat, manual) {
            None => {
                self.music.playing = false;
                self.music.ended = true;
                self.music_publish(MprisUpdate {
                    status: Some("stopped".into()),
                    ..Default::default()
                });
                Task::none()
            }
            Some(i) if i == self.music.index && !self.music.ended && self.music.token != 0 => {
                let seek = self.music_seek(0.0);
                Task::batch([seek, self.music_play()])
            }
            Some(i) => {
                self.music.index = i;
                Task::batch([self.music_load(true), self.save_music()])
            }
        }
    }

    fn music_previous(&mut self) -> Task<Message> {
        if self.music.time > 3.0 {
            return self.music_seek(0.0);
        }
        let Some(i) = previous_index(self.music.index, self.music.queue.len()) else {
            return Task::none();
        };
        self.music.index = i;
        Task::batch([self.music_load(true), self.save_music()])
    }

    fn music_seek(&mut self, secs: f64) -> Task<Message> {
        if self.music.current().is_none() {
            return Task::none();
        }
        let max = if self.music.duration > 0.0 {
            self.music.duration
        } else {
            f64::MAX
        };
        let to = secs.clamp(0.0, max);
        let mut t = Task::none();
        if self.music.token == 0 || self.music.ended {
            t = self.music_load(false);
        }
        self.music.time = to;
        if let Some(e) = &self.music.engine {
            e.seek(to);
        }
        self.music_publish(MprisUpdate {
            position: Some(to),
            seeked: Some(true),
            ..Default::default()
        });
        t
    }

    fn set_music_volume(&mut self, v: f64) -> Task<Message> {
        let v = v.clamp(0.0, 1.0);
        if (self.state.music.volume - v).abs() < 1e-9 {
            return Task::none();
        }
        self.state.music.volume = v;
        if let Some(e) = &self.music.engine {
            e.set_volume(v);
        }
        self.music_publish(MprisUpdate {
            volume: Some(v),
            ..Default::default()
        });
        self.save_state()
    }

    /// `setShuffle`: on, the queue shuffles behind the song playing; off, it goes back
    /// to the library's order.
    fn set_shuffle(&mut self, on: bool) -> Task<Message> {
        self.state.music.shuffle = on;
        self.music_publish(MprisUpdate {
            shuffle: Some(on),
            ..Default::default()
        });
        if let Some(track) = self.music.current().cloned() {
            let base = if on {
                library::shuffled(&self.music.queue, Some(&track), &mut self.music.random)
            } else {
                let mut q = self.music.queue.clone();
                q.sort_by(library::compare_tracks);
                q
            };
            self.music.index = base.iter().position(|t| *t == track).unwrap_or(0);
            self.music.queue = base;
            self.replan();
            return Task::batch([self.save_state(), self.save_music(), self.music_meta()]);
        }
        self.save_state()
    }

    fn set_repeat(&mut self, r: RepeatMode) -> Task<Message> {
        self.state.music.repeat = r;
        self.replan();
        self.music_publish(MprisUpdate {
            repeat: Some(repeat_word(r).into()),
            can_next: Some(self.music.queue.len() > 1 || r != RepeatMode::Off),
            ..Default::default()
        });
        self.save_state()
    }

    /// Remove the queue's song at `i` (the one playing: the next takes its place).
    fn remove_at(&mut self, i: usize) -> Task<Message> {
        if i >= self.music.queue.len() {
            return Task::none();
        }
        let playing_it = i == self.music.index;
        self.music.queue.remove(i);
        let len = self.music.queue.len();
        if i < self.music.index {
            self.music.index -= 1;
        } else if playing_it {
            self.music.index = self.music.index.min(len.saturating_sub(1));
        }
        if len == 0 {
            return Task::done(m(Msg::ClearQueue));
        }
        if playing_it && self.music.token != 0 {
            let play = self.music.playing;
            return Task::batch([self.music_load(play), self.save_music()]);
        }
        self.replan();
        Task::batch([self.save_music(), self.music_meta()])
    }

    // --- the engine's events ------------------------------------------------------------

    fn on_engine(&mut self, e: engine::Event) -> Task<Message> {
        use engine::Event as E;
        match e {
            E::Started(t) => self.started(t),
            E::Playing(on) => {
                if self.music.playing != on {
                    self.music.playing = on;
                    self.music_publish(MprisUpdate {
                        status: Some(if on { "playing" } else { "paused" }.into()),
                        position: Some(self.music.time),
                        ..Default::default()
                    });
                }
                Task::none()
            }
            E::Position(t, secs) => {
                if t == self.music.token {
                    self.music.time = secs;
                    if self.music.published.elapsed() >= Duration::from_secs(1) {
                        self.music.published = Instant::now();
                        self.music_publish(MprisUpdate {
                            position: Some(secs),
                            ..Default::default()
                        });
                    }
                }
                Task::none()
            }
            E::Duration(t, d) => {
                if t == self.music.token && d > 0.0 {
                    self.music.duration = d;
                }
                Task::none()
            }
            E::Ended(t) => {
                if t != self.music.token {
                    return Task::none();
                }
                self.music.ended = true;
                // the plan came too late for a gapless switch: go on with a gap
                self.music_next(false)
            }
            E::Error { token, message, .. } => {
                let known = token == self.music.token
                    || self.music.plan.iter().any(|(_, _, t)| *t == token);
                if !known {
                    return Task::none();
                }
                if let Some(&(j, _, t)) = self.music.plan.iter().find(|(_, _, t)| *t == token) {
                    self.music.index = j;
                    self.music.token = t;
                }
                // GStreamer's words name the file: only when asked (EWE_PLAYER_DEBUG=1)
                if crate::video::debug() {
                    eprintln!("ewe-player: music: {message}");
                }
                self.music.playing = false;
                self.music.ended = true;
                self.music_publish(MprisUpdate {
                    status: Some("stopped".into()),
                    ..Default::default()
                });
                let Some(track) = self.music.current().cloned() else {
                    return Task::none();
                };
                self.music.error = Some(format!("Cannot play {}", track.title));
                let path = track.path.clone();
                ewe::desktop::blocking(move || {
                    let streams = ewe_player_core::probe::probe(&path).ok();
                    (path, streams)
                })
                .map(|(p, s)| m(Msg::Failed(p, s)))
            }
        }
    }

    /// A song began: its own load, or the gapless switch to a planned one.
    fn started(&mut self, t: u64) -> Task<Message> {
        if t == self.music.token {
            return self.add_recent();
        }
        let Some(path) = self.music.issued.get(&t).cloned() else {
            return Task::none();
        };
        // where it is in the queue now: the plan's place, else the nearest after
        let at = self
            .music
            .plan
            .iter()
            .find(|(_, _, pt)| *pt == t)
            .map(|(j, _, _)| *j)
            .filter(|j| self.music.queue.get(*j).map(|x| &x.path) == Some(&path))
            .or_else(|| {
                let len = self.music.queue.len();
                (1..=len)
                    .map(|k| (self.music.index + k) % len.max(1))
                    .find(|j| self.music.queue.get(*j).map(|x| &x.path) == Some(&path))
            });
        let Some(j) = at else {
            return Task::none();
        };
        // the plan moves on by one: what stays planned keeps its token
        if let Some(pos) = self.music.plan.iter().position(|(_, _, pt)| *pt == t) {
            self.music.plan.drain(..=pos);
        } else {
            self.music.plan.clear();
        }
        self.music.index = j;
        self.music.token = t;
        self.music.ended = false;
        self.music.time = 0.0;
        self.music.error = None;
        self.music.duration = self.music.queue[j].duration.unwrap_or(0.0);
        self.replan();
        Task::batch([self.add_recent(), self.music_meta(), self.save_music()])
    }

    fn add_recent(&self) -> Task<Message> {
        let Some(path) = self.music.current().map(|t| t.path.clone()) else {
            return Task::none();
        };
        let app = crate::app::RECENT_EXEC;
        ewe::desktop::blocking(move || {
            let xbel = ewe_app_core::recent::xbel_path();
            let _ = ewe_app_core::recent::add(
                &xbel,
                std::path::Path::new(&path),
                None,
                "ewe Player",
                app,
                chrono::Utc::now(),
            );
        })
        .map(|()| Message::Nothing)
    }

    // --- MPRIS --------------------------------------------------------------------------

    /// What the music side tells MPRIS — only while the music view shows: the video
    /// owns the player's MPRIS state otherwise (the library and a paused song live on
    /// behind it).
    fn music_publish(&self, u: MprisUpdate) {
        if self.page() == crate::app::Page::Music {
            self.publish(u);
        }
    }

    fn meta(&self) -> Option<TrackMeta> {
        let t = self.music.current()?;
        Some(TrackMeta {
            id: format!("{}:{}", self.music.index, t.path),
            title: t.title.clone(),
            artist: Some(t.artist.clone()),
            album: Some(t.album.clone()),
            length: t.duration,
            url: Some(t.path.clone()),
            // the art file once a worker wrote it (the same song: kept across updates)
            art_url: self
                .music
                .art_for
                .as_ref()
                .filter(|(p, _)| *p == t.path)
                .map(|(_, u)| u.clone()),
            track_number: t.track.map(|n| n as i32),
        })
    }

    /// The song's metadata to MPRIS (its art a moment later, from a worker).
    fn music_meta(&mut self) -> Task<Message> {
        let Some(t) = self.music.current().cloned() else {
            return Task::none();
        };
        self.music_publish(MprisUpdate {
            metadata: self.meta(),
            can_next: Some(
                self.music.queue.len() > 1 || self.state.music.repeat != RepeatMode::Off,
            ),
            can_previous: Some(!self.music.queue.is_empty()),
            ..Default::default()
        });
        let known = self
            .music
            .art_for
            .as_ref()
            .is_some_and(|(p, _)| *p == t.path);
        if !t.cover || known {
            return Task::none();
        }
        let path = t.path.clone();
        ewe::desktop::blocking(move || {
            let url = art::art_file(&path);
            (path, url)
        })
        .map(|(p, u)| m(Msg::Art(p, u)))
    }

    /// The music view came back (the Video | Music switch): MPRIS shows its song.
    pub fn music_enter(&mut self) -> Task<Message> {
        let status = if self.music.playing {
            "playing"
        } else if self.music.current().is_some() {
            "paused"
        } else {
            "stopped"
        };
        self.music_publish(MprisUpdate {
            status: Some(status.into()),
            volume: Some(self.state.music.volume),
            repeat: Some(repeat_word(self.state.music.repeat).into()),
            shuffle: Some(self.state.music.shuffle),
            position: Some(self.music.time),
            ..Default::default()
        });
        self.music_meta()
    }

    /// The music view goes (0.8.1 unmounted it): the song pauses. Called while the
    /// music view still shows (MPRIS hears "stopped" before the video speaks).
    pub fn music_leave(&mut self) {
        self.music.menu = false;
        if let Some(e) = &self.music.engine
            && self.music.playing
        {
            e.pause();
        }
        self.music_publish(MprisUpdate {
            status: Some("stopped".into()),
            ..Default::default()
        });
    }

    /// MPRIS method calls while the music view shows (App.tsx's `transport`).
    pub fn music_mpris(&mut self, c: &ewe_player_core::mpris::MprisCommand) -> Task<Message> {
        let num = c.value.as_ref().and_then(|v| v.as_f64());
        let msg = match c.action {
            "play" => Msg::Play,
            "pause" => Msg::Pause,
            "play-pause" => Msg::Toggle,
            "stop" => Msg::Stop,
            "next" => Msg::Next,
            "previous" => Msg::Previous,
            "seek" => match num {
                Some(d) => Msg::SeekBy(d),
                None => return Task::none(),
            },
            "set-position" => match num {
                Some(t) => Msg::SeekTo(t),
                None => return Task::none(),
            },
            "volume" => match num {
                Some(v) => Msg::Volume(v),
                None => return Task::none(),
            },
            "rate" => match num {
                Some(r) => Msg::Rate(r),
                None => return Task::none(),
            },
            "repeat" => match c.value.as_ref().and_then(|v| v.as_str()) {
                Some("off") => Msg::Repeat(RepeatMode::Off),
                Some("all") => Msg::Repeat(RepeatMode::All),
                Some("one") => Msg::Repeat(RepeatMode::One),
                _ => return Task::none(),
            },
            "shuffle" => match c.value.as_ref().and_then(|v| v.as_bool()) {
                Some(on) => Msg::Shuffle(on),
                None => return Task::none(),
            },
            _ => return Task::none(),
        };
        self.update_music(msg)
    }

    /// The music keys (`onKey`; a menu or a dialog open: none).
    pub fn music_key(&mut self, k: Key) -> Task<Message> {
        if self.music.menu || self.url.is_some() || self.app_menu {
            return Task::none();
        }
        let msg = match k {
            Key::Toggle => Msg::Toggle,
            Key::Forward5 => Msg::SeekBy(5.0),
            Key::Back5 => Msg::SeekBy(-5.0),
            Key::Forward10 => Msg::SeekBy(10.0),
            Key::Back10 => Msg::SeekBy(-10.0),
            Key::Louder => Msg::VolumeBy(0.05),
            Key::Softer => Msg::VolumeBy(-0.05),
            Key::Next => Msg::Next,
            Key::Previous => Msg::Previous,
            Key::Mute => Msg::ToggleMute,
            Key::Escape if !self.music.query.is_empty() => Msg::ClearQuery,
            _ => return Task::none(),
        };
        self.update_music(msg)
    }
}

fn repeat_word(r: RepeatMode) -> &'static str {
    match r {
        RepeatMode::Off => "off",
        RepeatMode::All => "all",
        RepeatMode::One => "one",
    }
}

/// The page's list back at its top (a new page, a new search).
fn snap_top() -> Task<Message> {
    ewe::iced::widget::operation::snap_to(
        CONTENT,
        ewe::iced::widget::operation::RelativeOffset::START,
    )
}
