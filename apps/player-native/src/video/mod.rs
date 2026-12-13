//! The video player — 0.8.1's `VideoPlayer.tsx`, its state and rules, on GStreamer:
//! the queue's current item plays in a [`session::Session`] (playbin3 → waylandsink on a
//! sub-surface below the transparent window, [`host`]), libewe draws the controls and
//! the subtitles over it ([`view`]), the menus are [`menus`], sidecar and in-file
//! subtitles are timed by [`cues`].
//!
//! Every answer that comes back late carries what it was for (the session's id, the
//! item's path, a timer's sequence number): a late one never lands on something shown
//! again. Nothing here waits on GStreamer or the disk: state changes and seeks go to the
//! session's control thread, files and subprocesses to `ewe::desktop::blocking`.

pub mod cues;
pub mod host;
pub mod menus;
pub mod session;
pub mod view;

use std::sync::Arc;
use std::time::{Duration, Instant};

use ewe::iced::{Rectangle, Task};
use ewe_player_core::failure::{
    FailureAction, FailureFacts, PlayFailure, decode_failure_message, no_picture_message,
};
use ewe_player_core::languages::{
    language_base, preferred_track, track_label, wanted_language, wants_subtitles,
};
use ewe_player_core::links::{self, ResolvedLink};
use ewe_player_core::media::{
    self, MediaItem, SavedPosition, format_clock, format_speed, item_title, next_index,
    previous_index, step_speed,
};
use ewe_player_core::mpris::{MprisUpdate, TrackMeta};
use ewe_player_core::probe::ProbedStream;
use ewe_player_core::support::MediaSupport;

use crate::app::{Message, Player};
use crate::state::{Fit, SubPosition, SubSize};
use cues::Cue;
use host::Rect;
use session::{Event, Options, Session, StreamInfo};

/// How long the controls stay after the pointer stops (`HIDE_AFTER`).
pub const HIDE_AFTER: Duration = Duration::from_millis(2500); // ewe-lint: allow
/// How long the OSD ("Volume 80 %", "+10 s") stays.
const OSD_FOR: Duration = Duration::from_millis(900); // ewe-lint: allow
/// How long "Continuing from …" stays.
const RESUME_FOR: Duration = Duration::from_secs(8);
/// How long after playing starts the "no picture" check looks.
const PICTURE_CHECK: Duration = Duration::from_millis(1500); // ewe-lint: allow
/// One frame step (`FRAME` = 1/30 s, as 0.8.1).
const FRAME: f64 = 1.0 / 30.0;
/// The resume mark is written every this often while playing.
const SAVE_EVERY: Duration = Duration::from_secs(5);
/// The bar under these widths (the stage's, not in the mini window) gives up parts.
pub const NARROW_BELOW: f32 = 560.0; // ewe-lint: allow
pub const TIGHT_BELOW: f32 = 470.0; // ewe-lint: allow
pub const SLIM_BELOW: f32 = 370.0; // ewe-lint: allow
pub const TINY_BELOW: f32 = 300.0; // ewe-lint: allow

/// A menu of the bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Menu {
    Speed,
    Subs,
    Audio,
    View,
    More,
    Encoding,
}

/// A subtitle track: a stream in the file, or a file beside it.
#[derive(Debug, Clone, PartialEq)]
pub struct SubTrack {
    pub id: String,
    pub label: String,
    /// base language code, when the track or the file name says
    pub language: Option<String>,
    pub source: SubSource,
}

#[derive(Debug, Clone, PartialEq)]
pub enum SubSource {
    /// playbin3's stream id
    Embedded(String),
    File {
        path: String,
        /// the encoding it was read in (WHATWG name), and whether the person chose it
        encoding: String,
        chosen: bool,
        cues: Arc<Vec<Cue>>,
    },
}

impl SubTrack {
    pub fn is_file(&self) -> bool {
        matches!(self.source, SubSource::File { .. })
    }
}

/// The playback position between the pipeline's reports.
#[derive(Debug, Clone, Copy)]
pub struct Clock {
    pos: f64,
    at: Instant,
    rate: f64,
    running: bool,
}

impl Default for Clock {
    fn default() -> Self {
        Clock {
            pos: 0.0,
            at: Instant::now(),
            rate: 1.0,
            running: false,
        }
    }
}

impl Clock {
    pub fn now(&self) -> f64 {
        if self.running {
            self.pos + self.at.elapsed().as_secs_f64() * self.rate
        } else {
            self.pos
        }
    }
    fn set(&mut self, pos: f64) {
        self.pos = pos;
        self.at = Instant::now();
    }
}

#[derive(Debug, Default)]
pub struct Video {
    pub queue: Vec<MediaItem>,
    pub index: usize,
    /// the other media in the single file's folder ("In this folder")
    pub folder: Vec<MediaItem>,
    pub autoplay: bool,
    pub session: Option<Arc<Session>>,
    /// the id of the session for the item shown (0: none yet)
    pub sid: u64,
    /// the stage's box in the window
    pub stage: Rect,
    pub playing: bool,
    pub ready: bool,
    pub time: f64,
    pub duration: f64,
    pub buffered: Vec<(f64, f64)>,
    pub clock: Clock,
    pub waiting: bool,
    pub speed: f64,
    pub rotation: u32,
    /// the controls show
    pub visible: bool,
    pub over_controls: bool,
    hide_seq: u64,
    hide_pending: bool,
    last_poke: Option<Instant>,
    pub scrubbing: bool,
    pub osd: Option<String>,
    osd_seq: u64,
    pub resume: Option<SavedPosition>,
    resume_seq: u64,
    pub no_picture: Option<String>,
    pub error: Option<PlayFailure>,
    /// ffprobe is looking at what failed (the error page follows)
    pub explaining: bool,
    pub video_streams: Vec<StreamInfo>,
    pub audio: Vec<StreamInfo>,
    pub active_audio: Option<String>,
    pub subs: Vec<SubTrack>,
    pub active_sub: Option<String>,
    picked_sub: bool,
    picked_audio: bool,
    pub embedded_cues: Vec<Cue>,
    cue_seq: u64,
    /// the picture's size in source pixels and its pixel aspect ratio
    pub video_size: Option<(i32, i32, f64)>,
    pub menu: Option<Menu>,
    /// a link being asked about ("Getting the video…")
    pub resolving: Option<String>,
    pub link: Option<(String, ResolvedLink)>,
    last_saved: Option<Instant>,
    last_published: Option<Instant>,
    rendered: u64,
}

impl Video {
    pub fn new() -> Video {
        Video {
            speed: 1.0,
            visible: true,
            ..Video::default()
        }
    }
}

/// What the video view asks of the app.
#[derive(Debug, Clone)]
pub enum Msg {
    Started(u64, Result<Arc<Session>, String>),
    Event(u64, Event),
    Stage(Rectangle),
    Toggle,
    Play,
    Pause,
    Stop,
    SeekTo(f64),
    SeekBy(f64),
    Scrub(f64),
    ScrubEnd,
    Next,
    Previous,
    Goto(usize),
    Volume(f64),
    VolumeBy(f64),
    ToggleMute,
    Speed(f64),
    SpeedStep(bool),
    FrameStep(bool),
    Rotate,
    Fit(Fit),
    SubSize(SubSize),
    SubPosition(SubPosition),
    Sub(Option<String>),
    CycleSubs,
    SubEncoding(Option<String>),
    SidecarsRead(String, Vec<SubTrack>),
    SubReread(String, Result<SubTrack, String>),
    LoadSubtitles,
    SubtitlesPicked(Option<Vec<std::path::PathBuf>>),
    Audio(String),
    AudioLanguage(String),
    SubtitleLanguage(String),
    OpenMenu(Menu),
    CloseMenu,
    Poke,
    Leave,
    OverControls(bool),
    HideTick(u64),
    OsdTick(u64),
    ResumeTick(u64),
    CueTick(u64),
    PictureTick(u64),
    StartOver,
    DismissNotice,
    Screenshot,
    Shot(Result<(String, String), String>),
    Explained(String, Option<Vec<ProbedStream>>, MediaSupport, Option<u8>),
    NoPicture(String, String),
    Failure(FailureAction),
    Retry,
    RemainingTime,
    Panel,
    Resolved(String, ResolvedLink),
    SidecarsAdd(SubTrack),
    SeekHome,
    SeekEnd,
    SeekTenth(u8),
}

fn m(msg: Msg) -> Message {
    Message::Video(msg)
}

fn after(d: Duration, msg: Msg) -> Task<Message> {
    Task::perform(async move { tokio::time::sleep(d).await }, move |_| {
        m(msg.clone())
    })
}

impl Player {
    pub fn item(&self) -> Option<&MediaItem> {
        self.video.queue.get(self.video.index)
    }

    pub fn title_of_item(&self) -> String {
        self.item().map(item_title).unwrap_or_default()
    }

    fn can_next(&self) -> bool {
        let v = &self.video;
        v.queue.len() > 1
            && next_index(v.index, v.queue.len(), media::RepeatMode::Off, true).is_some()
    }

    fn can_previous(&self) -> bool {
        self.video.queue.len() > 1
    }

    /// The failure shown, if any: the page's own, or a link's.
    pub fn failure(&self) -> Option<PlayFailure> {
        if let Some(e) = &self.video.error {
            return Some(e.clone());
        }
        let it = self.item()?;
        let (path, link) = self.video.link.as_ref()?;
        if !it.remote || *path != it.path || !(link.kind == "page" || link.kind == "failed") {
            return None;
        }
        Some(decode_failure_message(&FailureFacts {
            name: item_title(it),
            remote: true,
            support: self.support,
            link: Some(link),
            ..Default::default()
        }))
    }

    /// The video view opens these (a new queue, or more at its end).
    pub fn play_videos(
        &mut self,
        items: Vec<MediaItem>,
        append: bool,
        folder: Vec<MediaItem>,
    ) -> Task<Message> {
        if append && !self.video.queue.is_empty() {
            let added = if items.len() == 1 {
                items[0].name.clone()
            } else {
                format!("{} items", items.len())
            };
            self.video.queue.extend(items);
            self.toast(format!("Added {added}"));
            return self.publish_nav();
        }
        self.video.autoplay = true;
        self.video.queue = items;
        self.video.index = 0;
        self.video.folder = folder;
        self.load_current()
    }

    fn publish_nav(&self) -> Task<Message> {
        self.publish(MprisUpdate {
            can_next: Some(self.can_next()),
            can_previous: Some(self.can_previous()),
            ..Default::default()
        });
        Task::none()
    }

    /// The video view went away (the music view, the start screen): stop it.
    pub fn close_video(&mut self) {
        self.video.session = None;
        self.video.sid = 0;
        self.video.playing = false;
        self.inhibit(false);
        self.publish(MprisUpdate {
            status: Some("stopped".into()),
            ..Default::default()
        });
    }

    /// The queue's current item: a fresh start (0.8.1's "a new file" effect).
    pub fn load_current(&mut self) -> Task<Message> {
        let v = &mut self.video;
        v.session = None;
        v.sid = 0;
        v.error = None;
        v.explaining = false;
        v.picked_sub = false;
        v.picked_audio = false;
        v.resume = None;
        v.no_picture = None;
        v.time = 0.0;
        v.duration = 0.0;
        v.buffered.clear();
        v.clock = Clock::default();
        v.speed = 1.0;
        v.rotation = 0;
        v.subs.clear();
        v.active_sub = None;
        v.audio.clear();
        v.video_streams.clear();
        v.active_audio = None;
        v.embedded_cues.clear();
        v.playing = false;
        v.ready = false;
        v.waiting = false;
        v.menu = None;
        v.rendered = 0;
        v.video_size = None;
        v.last_saved = None;
        let Some(item) = self.item().cloned() else {
            return Task::none();
        };
        let mut tasks = vec![self.poke()];
        self.publish(MprisUpdate {
            can_next: Some(self.can_next()),
            can_previous: Some(self.can_previous()),
            position: Some(0.0),
            seeked: Some(true),
            ..Default::default()
        });
        self.publish_meta();
        if item.remote {
            // a link: a media file or stream plays as it is, a page asks yt-dlp first
            if links::is_direct_media_url(&item.path) {
                let route = if item.path.to_ascii_lowercase().contains(".m3u8") {
                    "hls"
                } else {
                    "file"
                };
                self.video.link = Some((item.path.clone(), links::direct_link(&item.path, route)));
                tasks.push(self.start_session(&item.path, 0.0));
            } else if let Some((path, link)) =
                self.video.link.clone().filter(|(p, _)| *p == item.path)
            {
                tasks.push(self.use_link(path, link));
            } else {
                self.video.resolving = Some(item.path.clone());
                let url = item.path.clone();
                tasks.push(
                    ewe::desktop::blocking(move || {
                        let r = links::resolve(&url);
                        (url, r)
                    })
                    .map(|(url, r)| m(Msg::Resolved(url, r))),
                );
            }
            return Task::batch(tasks);
        }
        self.video.resolving = None;
        // where it was left: "Continuing from …" (only when worth it, as 0.8.1)
        let saved = self
            .state
            .positions
            .get(&item.path)
            .copied()
            .filter(|s| s.position < s.duration - 5.0);
        let start = saved.map(|s| s.position).unwrap_or(0.0);
        if let Some(s) = saved {
            self.video.resume = Some(s);
            self.video.resume_seq += 1;
            tasks.push(after(RESUME_FOR, Msg::ResumeTick(self.video.resume_seq)));
        }
        tasks.push(self.start_session(&item.path, start));
        // recent files, the sidecar subtitles beside it
        let path = item.path.clone();
        let app = crate::app::RECENT_EXEC;
        tasks.push(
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
                let tracks = read_sidecars(&path);
                (path, tracks)
            })
            .map(|(path, tracks)| m(Msg::SidecarsRead(path, tracks))),
        );
        Task::batch(tasks)
    }

    /// Start the pipeline for the current item at `start` seconds.
    fn start_session(&mut self, source: &str, start: f64) -> Task<Message> {
        let Some((display, surface)) = self.handles else {
            // the window's handles are not in yet: `Message::Handles` starts it
            self.video.sid = 0;
            return Task::none();
        };
        let id = session::next_id();
        self.video.sid = id;
        let at = Rect {
            x: 0,
            y: 0,
            width: self.window_size.width.round() as i32,
            height: self.window_size.height.round() as i32,
        };
        let target = session::Target {
            display,
            surface,
            at,
        };
        // SAFETY: the handles are winit's for the open window (Message::Handles)
        let host = match unsafe { session::host_for(&target) } {
            Ok(h) => Some(h),
            Err(e) => {
                eprintln!("ewe-player: no video surface: {e}");
                None
            }
        };
        let opts = Options {
            volume: self.state.video.volume,
            muted: self.state.video.muted,
            start,
            autoplay: self.video.autoplay,
            render: self.render_in_window(),
        };
        let source = source.to_string();
        ewe::desktop::blocking(move || Session::start(id, &source, host, opts).map(Arc::new))
            .map(move |r| m(Msg::Started(id, r)))
    }

    /// The stage in the window (the host's box); the whole window before the first
    /// layout said.
    fn stage_rect(&self) -> Rect {
        let s = self.video.stage;
        if s.width > 0 && s.height > 0 {
            return s;
        }
        Rect {
            x: 0,
            y: 0,
            width: self.window_size.width as i32,
            height: self.window_size.height as i32,
        }
    }

    /// Where the picture goes inside the stage and what of it is cropped.
    fn geometry(&self) -> Geometry {
        let s = self.stage_rect();
        geometry(
            s.width as f32,
            s.height as f32,
            self.video.video_size,
            self.state.video.fit,
            self.video.rotation,
        )
    }

    /// The picture's rectangle in the window (the host's coordinates).
    fn render_in_window(&self) -> Rect {
        let g = self.geometry();
        let stage = self.stage_rect();
        Rect {
            x: stage.x + g.render.x,
            y: stage.y + g.render.y,
            ..g.render
        }
    }

    /// The host covers the whole window and the picture goes into the stage's box
    /// inside it: Hyprland rounds every surface of a window with the window's radius,
    /// so a host the size of the stage got round corners under the header and beside
    /// the playlist (the desktop showed through them, nested Hyprland 2026-12-13); the
    /// window's opaque parts hide the rest of it.
    fn place_session(&self) {
        if let Some(s) = &self.video.session {
            let g = self.geometry();
            let stage = self.stage_rect();
            let window = Rect {
                x: 0,
                y: 0,
                width: (self.window_size.width.round() as i32).max(stage.x + stage.width),
                height: (self.window_size.height.round() as i32).max(stage.y + stage.height),
            };
            s.set_crop(g.crop[0], g.crop[1], g.crop[2], g.crop[3]);
            s.place(window, self.render_in_window());
        }
    }

    pub fn publish(&self, u: MprisUpdate) {
        if let Some(m) = &self.mpris {
            m.update(u);
        }
    }

    fn publish_meta(&self) {
        let Some(it) = self.item() else { return };
        let len = if self.video.duration > 0.0 {
            Some(self.video.duration)
        } else {
            it.duration
        };
        self.publish(MprisUpdate {
            metadata: Some(TrackMeta {
                id: format!("{}:{}", self.video.index, it.path),
                title: item_title(it),
                url: Some(it.path.clone()),
                length: len,
                art_url: if it.remote {
                    it.thumbnail.clone()
                } else {
                    None
                },
                ..Default::default()
            }),
            ..Default::default()
        });
    }

    /// Show the controls; they hide again after [`HIDE_AFTER`] while playing.
    /// Every pointer move pokes; one timer is out at a time (it looks at the last poke
    /// when it fires and waits the rest), so moving the mouse does not queue timers.
    fn poke(&mut self) -> Task<Message> {
        let was = self.video.visible;
        self.video.visible = true;
        self.video.last_poke = Some(Instant::now());
        if !was {
            self.sync_watching();
        }
        if self.video.hide_pending {
            return Task::none();
        }
        self.video.hide_pending = true;
        self.video.hide_seq += 1;
        after(HIDE_AFTER, Msg::HideTick(self.video.hide_seq))
    }

    fn sync_watching(&self) {
        if let Some(s) = &self.video.session {
            s.set_watching(self.video.visible);
        }
    }

    fn flash(&mut self, text: String) -> Task<Message> {
        self.video.osd = Some(text);
        self.video.osd_seq += 1;
        after(OSD_FOR, Msg::OsdTick(self.video.osd_seq))
    }

    fn set_volume(&mut self, v: f64) -> Task<Message> {
        let next = media::clamp_volume(v);
        self.state.video.volume = next;
        self.state.video.muted = false;
        if let Some(s) = &self.video.session {
            s.set_volume(next);
            s.set_muted(false);
        }
        self.publish(MprisUpdate {
            volume: Some(next),
            ..Default::default()
        });
        Task::batch([
            self.save_state(),
            self.flash(format!("Volume {} %", (next * 100.0).round() as i64)),
        ])
    }

    fn seek_to(&mut self, s: f64) -> Task<Message> {
        let d = self.video.duration;
        let t = if d > 0.0 { s.clamp(0.0, d) } else { s.max(0.0) };
        self.video.time = t;
        self.video.clock.set(t);
        if let Some(sess) = &self.video.session {
            sess.seek(t, true);
        }
        self.publish(MprisUpdate {
            position: Some(t),
            seeked: Some(true),
            ..Default::default()
        });
        self.schedule_cue()
    }

    fn seek_by(&mut self, s: f64) -> Task<Message> {
        let to = self.video.clock.now() + s;
        let sign = if s > 0.0 { "+" } else { "−" };
        Task::batch([self.seek_to(to), self.flash(format!("{sign}{} s", s.abs()))])
    }

    fn go_to(&mut self, i: Option<usize>) -> Task<Message> {
        match i {
            None => {
                if let Some(s) = &self.video.session {
                    s.pause();
                }
                self.video.autoplay = false;
                Task::none()
            }
            Some(i) => {
                self.video.autoplay = true;
                self.video.index = i;
                self.load_current()
            }
        }
    }

    fn next(&mut self, manual: bool) -> Task<Message> {
        let v = &self.video;
        let i = next_index(v.index, v.queue.len(), media::RepeatMode::Off, manual);
        self.go_to(i)
    }

    fn previous(&mut self) -> Task<Message> {
        if self.video.clock.now() > 3.0 || self.video.queue.len() < 2 {
            return self.seek_to(0.0);
        }
        let i = previous_index(self.video.index, self.video.queue.len());
        self.go_to(i)
    }

    fn change_speed(&mut self, s: f64) -> Task<Message> {
        let s = s.clamp(media::MIN_SPEED, media::MAX_SPEED);
        self.video.speed = s;
        let at = self.video.clock.now();
        self.video.clock.set(at);
        self.video.clock.rate = s;
        if let Some(sess) = &self.video.session {
            sess.set_rate(s, at);
        }
        self.publish(MprisUpdate {
            rate: Some(s),
            ..Default::default()
        });
        self.flash(format_speed(s))
    }

    fn toggle(&mut self) -> Task<Message> {
        let Some(s) = &self.video.session else {
            return Task::none();
        };
        if self.video.playing {
            s.pause();
        } else {
            s.play();
            self.video.autoplay = true;
        }
        Task::none()
    }

    // --- languages --------------------------------------------------------------------

    fn spoken_language(&self) -> Option<String> {
        let v = &self.video;
        let on = v
            .audio
            .iter()
            .find(|t| Some(&t.id) == v.active_audio.as_ref())
            .or_else(|| v.audio.first());
        on.and_then(|t| language_base(t.language.as_deref()))
    }

    /// 0.8.1's `autoSubs`: subtitles come on by themselves only in the wanted language
    /// when the sound is in another (or unknown), else an untagged sidecar.
    fn auto_subs(&mut self) {
        if self.video.picked_sub {
            return;
        }
        let wanted = wanted_language(&self.state.video.subtitle_language, &self.system_language);
        if !wants_subtitles(wanted.as_deref(), self.spoken_language().as_deref()) {
            if self.video.active_sub.is_some() {
                self.video.active_sub = None;
                self.apply_selection();
            }
            return;
        }
        let list = &self.video.subs;
        let pick = preferred_track(list, |t| t.language.as_deref(), wanted.as_deref())
            .or_else(|| list.iter().find(|t| t.is_file() && t.language.is_none()))
            .map(|t| t.id.clone());
        if let Some(id) = pick
            && Some(&id) != self.video.active_sub.as_ref()
        {
            self.video.active_sub = Some(id);
            self.apply_selection();
        }
    }

    fn auto_audio(&mut self) {
        if self.video.picked_audio || self.video.audio.len() < 2 {
            return;
        }
        let wanted = wanted_language(&self.state.video.audio_language, &self.system_language);
        let pick = preferred_track(
            &self.video.audio,
            |t| t.language.as_deref(),
            wanted.as_deref(),
        )
        .map(|t| t.id.clone());
        if let Some(id) = pick
            && Some(&id) != self.video.active_audio.as_ref()
        {
            self.video.active_audio = Some(id);
            self.apply_selection();
        }
    }

    /// Tell playbin3 what to play: the first video, the chosen sound, the chosen subtitle
    /// stream (a sidecar file is timed here, not by GStreamer).
    fn apply_selection(&mut self) {
        let v = &self.video;
        let mut ids: Vec<String> = v
            .video_streams
            .first()
            .map(|s| s.id.clone())
            .into_iter()
            .collect();
        if let Some(a) = v
            .active_audio
            .clone()
            .or_else(|| v.audio.first().map(|a| a.id.clone()))
        {
            ids.push(a);
        }
        if let Some(SubSource::Embedded(stream)) = v
            .subs
            .iter()
            .find(|t| Some(&t.id) == v.active_sub.as_ref())
            .map(|t| t.source.clone())
        {
            ids.push(stream);
        }
        self.video.embedded_cues.clear();
        if let Some(s) = &self.video.session
            && !ids.is_empty()
        {
            s.select(ids);
        }
    }

    /// The cues of the subtitle on screen.
    pub fn active_cues(&self) -> &[Cue] {
        let v = &self.video;
        match v
            .subs
            .iter()
            .find(|t| Some(&t.id) == v.active_sub.as_ref())
            .map(|t| &t.source)
        {
            Some(SubSource::File { cues, .. }) => cues,
            Some(SubSource::Embedded(_)) => &v.embedded_cues,
            None => &[],
        }
    }

    /// Wake at the next cue's edge (and nothing else) while playing.
    fn schedule_cue(&mut self) -> Task<Message> {
        self.video.cue_seq += 1;
        if !self.video.playing {
            return Task::none();
        }
        let pos = self.video.clock.now();
        let Some(edge) = cues::next_edge(self.active_cues(), pos) else {
            return Task::none();
        };
        let rate = self.video.clock.rate.max(0.01);
        let wait = Duration::from_secs_f64(((edge - pos) / rate).max(0.0) + 0.01);
        after(wait, Msg::CueTick(self.video.cue_seq))
    }

    // --- links (the minimum; caching, retries and the stall watchdog are phase 2) ------

    fn use_link(&mut self, url: String, r: ResolvedLink) -> Task<Message> {
        if r.kind == "playlist" && !r.entries.is_empty() {
            let entries: Vec<MediaItem> = r
                .entries
                .iter()
                .map(|e| MediaItem {
                    path: e.url.clone(),
                    name: links::link_host(&e.url),
                    kind: media::Kind::Video,
                    remote: true,
                    title: e.title.clone(),
                    thumbnail: None,
                    duration: e.duration,
                })
                .collect();
            let Some(at) = self.video.queue.iter().position(|i| i.path == url) else {
                return Task::none();
            };
            let n = entries.len();
            self.video.queue.splice(at..=at, entries);
            self.video.index = at;
            self.toast(format!("{n} videos from the playlist"));
            return self.load_current();
        }
        self.video.link = Some((url.clone(), r.clone()));
        if let Some(it) = self.video.queue.iter_mut().find(|i| i.path == url) {
            if r.title.is_some() {
                it.title = r.title.clone();
            }
            if r.thumbnail.is_some() {
                it.thumbnail = r.thumbnail.clone();
            }
            if r.duration.is_some() {
                it.duration = r.duration;
            }
        }
        self.publish_meta();
        if r.kind == "direct" || r.kind == "stream" {
            return self.start_session(&r.url, 0.0);
        }
        Task::none()
    }

    // --- the update -------------------------------------------------------------------

    pub fn update_video(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Started(id, r) => {
                if id != self.video.sid {
                    return Task::none();
                }
                match r {
                    Ok(s) => {
                        s.set_watching(self.video.visible);
                        s.rotate(self.video.rotation);
                        self.video.session = Some(s);
                        self.place_session();
                        Task::none()
                    }
                    Err(e) => self.explain(Some(e), Some(4)),
                }
            }
            Msg::Event(id, e) => {
                if id != self.video.sid {
                    return Task::none();
                }
                self.on_event(e)
            }
            Msg::Stage(r) => {
                let rect = Rect {
                    x: r.x.round() as i32,
                    y: r.y.round() as i32,
                    width: r.width.round() as i32,
                    height: r.height.round() as i32,
                };
                if rect != self.video.stage {
                    self.video.stage = rect;
                    self.place_session();
                }
                Task::none()
            }
            Msg::Toggle => Task::batch([self.toggle(), self.poke()]),
            Msg::Play => {
                if let Some(s) = &self.video.session {
                    s.play();
                }
                self.video.autoplay = true;
                Task::none()
            }
            Msg::Pause => {
                if let Some(s) = &self.video.session {
                    s.pause();
                }
                Task::none()
            }
            Msg::Stop => {
                if let Some(s) = &self.video.session {
                    s.pause();
                }
                self.video.autoplay = false;
                self.seek_to(0.0)
            }
            Msg::SeekTo(t) => self.seek_to(t),
            Msg::SeekBy(d) => Task::batch([self.seek_by(d), self.poke()]),
            Msg::Scrub(t) => {
                self.video.scrubbing = true;
                self.seek_to(t)
            }
            Msg::ScrubEnd => {
                self.video.scrubbing = false;
                self.poke()
            }
            Msg::SeekHome => self.seek_to(0.0),
            Msg::SeekEnd => {
                let d = self.video.duration;
                self.seek_to((d - 0.5).max(0.0))
            }
            Msg::SeekTenth(n) => {
                let d = self.video.duration;
                if d > 0.0 {
                    self.seek_to(d * f64::from(n) / 10.0)
                } else {
                    Task::none()
                }
            }
            Msg::Next => self.next(true),
            Msg::Previous => self.previous(),
            Msg::Goto(i) => self.go_to(Some(i)),
            Msg::Volume(v) => self.set_volume(v),
            Msg::VolumeBy(d) => {
                let v = self.state.video.volume;
                Task::batch([self.set_volume(v + d), self.poke()])
            }
            Msg::ToggleMute => {
                let muted = !self.state.video.muted;
                self.state.video.muted = muted;
                if let Some(s) = &self.video.session {
                    s.set_muted(muted);
                }
                self.publish(MprisUpdate {
                    volume: Some(if muted { 0.0 } else { self.state.video.volume }),
                    ..Default::default()
                });
                Task::batch([
                    self.save_state(),
                    self.flash(if muted {
                        "Muted".into()
                    } else {
                        "Sound on".into()
                    }),
                ])
            }
            Msg::Speed(s) => {
                self.video.menu = None;
                self.change_speed(s)
            }
            Msg::SpeedStep(up) => {
                let s = step_speed(self.video.speed, up);
                self.change_speed(s)
            }
            Msg::FrameStep(forward) => {
                if let Some(s) = &self.video.session {
                    s.pause();
                }
                let t = self.video.clock.now() + if forward { FRAME } else { -FRAME };
                self.seek_to(t)
            }
            Msg::Rotate => {
                self.video.rotation = (self.video.rotation + 90) % 360;
                self.video.menu = None;
                if let Some(s) = &self.video.session {
                    s.rotate(self.video.rotation);
                }
                self.place_session();
                Task::none()
            }
            Msg::Fit(f) => {
                self.state.video.fit = f;
                self.video.menu = None;
                self.place_session();
                self.save_state()
            }
            Msg::SubSize(s) => {
                self.state.video.sub_size = s;
                self.video.menu = None;
                self.save_state()
            }
            Msg::SubPosition(p) => {
                self.state.video.sub_position = p;
                self.video.menu = None;
                self.save_state()
            }
            Msg::Sub(id) => {
                self.video.picked_sub = true;
                self.video.active_sub = id;
                self.video.menu = None;
                self.apply_selection();
                self.schedule_cue()
            }
            Msg::CycleSubs => {
                let list = &self.video.subs;
                if list.is_empty() {
                    return self.flash("No subtitles".into());
                }
                let i = list
                    .iter()
                    .position(|s| Some(&s.id) == self.video.active_sub.as_ref());
                let next = match i {
                    None => list.first(),
                    Some(i) => list.get(i + 1),
                };
                let (id, label) = match next {
                    Some(t) => (Some(t.id.clone()), t.label.clone()),
                    None => (None, "Subtitles off".to_string()),
                };
                self.video.picked_sub = true;
                self.video.active_sub = id;
                self.apply_selection();
                Task::batch([self.schedule_cue(), self.flash(label)])
            }
            Msg::SubEncoding(enc) => {
                self.video.menu = None;
                let Some(t) = self
                    .video
                    .subs
                    .iter()
                    .find(|t| Some(&t.id) == self.video.active_sub.as_ref())
                    .cloned()
                else {
                    return Task::none();
                };
                let SubSource::File { path, .. } = t.source.clone() else {
                    return Task::none();
                };
                let video = self.item().map(|i| i.path.clone()).unwrap_or_default();
                let id = t.id.clone();
                ewe::desktop::blocking(move || read_sidecar(&path, &video, enc.as_deref(), &id))
                    .map(move |r| m(Msg::SubReread(t.id.clone(), r)))
            }
            Msg::SubReread(id, r) => match r {
                Ok(track) => {
                    let label = match &track.source {
                        SubSource::File { encoding, .. } => {
                            ewe_player_core::encodings::encoding_label(encoding)
                        }
                        SubSource::Embedded(_) => String::new(),
                    };
                    if let Some(t) = self.video.subs.iter_mut().find(|t| t.id == id) {
                        *t = track;
                    }
                    Task::batch([self.schedule_cue(), self.flash(label)])
                }
                Err(e) => {
                    self.toast_danger(e);
                    Task::none()
                }
            },
            Msg::SidecarsRead(path, tracks) => {
                if self.item().map(|i| i.path.as_str()) != Some(path.as_str()) {
                    return Task::none();
                }
                self.video.subs.retain(|t| !t.is_file());
                self.video.subs.extend(tracks);
                self.auto_subs();
                Task::batch([self.schedule_cue(), self.scene_subs()])
            }
            Msg::LoadSubtitles => {
                self.video.menu = None;
                let req = ewe::dialog::OpenRequest::new("Load subtitles").filter(
                    ewe::dialog::FileFilter::new("Subtitles")
                        .glob("*.srt")
                        .glob("*.vtt")
                        .glob("*.ass")
                        .glob("*.ssa")
                        .glob("*.sub"),
                );
                ewe::dialog::open_file(req).map(|p| m(Msg::SubtitlesPicked(p)))
            }
            Msg::SubtitlesPicked(Some(paths)) => {
                let Some(p) = paths.into_iter().next() else {
                    return Task::none();
                };
                let video = self.item().map(|i| i.path.clone()).unwrap_or_default();
                let path = p.to_string_lossy().into_owned();
                let n = self.video.subs.len();
                ewe::desktop::blocking(move || {
                    read_sidecar(&path, &video, None, &format!("file-{n}-picked"))
                })
                .map(|r| match r {
                    Ok(track) => m(Msg::SidecarsAdd(track)),
                    Err(e) => Message::ToastDanger(e),
                })
            }
            Msg::SubtitlesPicked(None) => Task::none(),
            Msg::Audio(id) => {
                self.video.picked_audio = true;
                self.video.active_audio = Some(id.clone());
                self.video.menu = None;
                self.apply_selection();
                let label = self
                    .video
                    .audio
                    .iter()
                    .position(|t| t.id == id)
                    .map(|i| audio_label(&self.video.audio[i], i))
                    .unwrap_or_else(|| "Audio track".into());
                self.flash(label)
            }
            Msg::AudioLanguage(v) => {
                self.state.video.audio_language = v;
                self.video.picked_audio = false;
                self.video.menu = None;
                self.auto_audio();
                self.save_state()
            }
            Msg::SubtitleLanguage(v) => {
                self.state.video.subtitle_language = v;
                self.video.picked_sub = false;
                self.video.menu = None;
                self.auto_subs();
                Task::batch([self.save_state(), self.schedule_cue()])
            }
            Msg::OpenMenu(k) => {
                self.video.menu = if self.video.menu == Some(k) {
                    None
                } else {
                    Some(k)
                };
                if k == Menu::More {
                    return self.refresh_phones();
                }
                Task::none()
            }
            Msg::CloseMenu => {
                self.video.menu = None;
                self.poke()
            }
            Msg::Poke => self.poke(),
            Msg::Leave => {
                if self.video.playing && self.video.menu.is_none() && self.scene.is_none() {
                    self.video.visible = false;
                    self.sync_watching();
                }
                Task::none()
            }
            Msg::OverControls(on) => {
                self.video.over_controls = on;
                if on { Task::none() } else { self.poke() }
            }
            Msg::HideTick(seq) => {
                if seq != self.video.hide_seq {
                    return Task::none();
                }
                self.video.hide_pending = false;
                // poked since this timer started: wait the rest
                let since = self
                    .video
                    .last_poke
                    .map(|t| t.elapsed())
                    .unwrap_or(HIDE_AFTER);
                if since < HIDE_AFTER {
                    self.video.hide_pending = true;
                    return after(HIDE_AFTER - since, Msg::HideTick(seq));
                }
                let v = &self.video;
                if seq == v.hide_seq
                    && self.scene.is_none()
                    && v.playing
                    && !v.over_controls
                    && v.menu.is_none()
                    && !v.scrubbing
                {
                    self.video.visible = false;
                    self.sync_watching();
                }
                Task::none()
            }
            Msg::OsdTick(seq) => {
                if seq == self.video.osd_seq {
                    self.video.osd = None;
                }
                Task::none()
            }
            Msg::ResumeTick(seq) => {
                if seq == self.video.resume_seq {
                    self.video.resume = None;
                }
                Task::none()
            }
            Msg::CueTick(seq) => {
                if seq == self.video.cue_seq {
                    return self.schedule_cue();
                }
                Task::none()
            }
            Msg::PictureTick(id) => {
                if id != self.video.sid
                    || !self.video.playing
                    || self.video.video_streams.is_empty()
                {
                    return Task::none();
                }
                let shown = self
                    .video
                    .session
                    .as_ref()
                    .map(|s| s.sink_stats().0)
                    .unwrap_or(0);
                if shown > 0 {
                    return Task::none();
                }
                let Some(it) = self.item().filter(|i| !i.remote).cloned() else {
                    return Task::none();
                };
                ewe::desktop::blocking(move || {
                    let streams = ewe_player_core::probe::probe(&it.path).unwrap_or_default();
                    let libav = ewe_player_core::support::cached().libav;
                    let codec = streams
                        .iter()
                        .find(|s| s.kind == "video")
                        .map(|s| s.codec.clone());
                    (it.path, codec.map(|c| no_picture_message(&c, libav)))
                })
                .map(|(path, text)| match text {
                    Some(t) => m(Msg::NoPicture(path, t)),
                    None => Message::Nothing,
                })
            }
            Msg::NoPicture(path, text) => {
                if self.item().map(|i| i.path.as_str()) == Some(path.as_str()) {
                    self.video.no_picture = Some(text);
                }
                Task::none()
            }
            Msg::StartOver => {
                self.video.resume = None;
                self.seek_to(0.0)
            }
            Msg::DismissNotice => {
                self.video.no_picture = None;
                Task::none()
            }
            Msg::Screenshot => {
                self.video.menu = None;
                let Some(it) = self.item().filter(|i| !i.remote).cloned() else {
                    self.toast("Screenshots work for local files only".into());
                    return Task::none();
                };
                let at = self.video.clock.now();
                ewe::desktop::blocking(move || {
                    ewe_player_core::shots::grab(std::path::Path::new(&it.path), at).map(|p| {
                        let name = p
                            .file_name()
                            .map(|n| n.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        (name, p.to_string_lossy().into_owned())
                    })
                })
                .map(|r| m(Msg::Shot(r)))
            }
            Msg::Shot(r) => {
                match r {
                    Ok((name, path)) => self.toast_saved(name, path),
                    Err(e) => self.toast_danger(format!("Could not save the frame: {e}")),
                }
                Task::none()
            }
            Msg::Explained(path, streams, support, code) => {
                self.video.explaining = false;
                let Some(it) = self.item().filter(|i| i.path == path).cloned() else {
                    return Task::none();
                };
                self.support = Some(support);
                let link = self
                    .video
                    .link
                    .as_ref()
                    .filter(|(p, _)| *p == it.path)
                    .map(|(_, l)| l.clone());
                self.video.error = Some(decode_failure_message(&FailureFacts {
                    name: if it.remote {
                        item_title(&it)
                    } else {
                        it.name.clone()
                    },
                    remote: it.remote,
                    streams: streams.as_deref(),
                    media_error_code: code,
                    support: Some(support),
                    link: link.as_ref(),
                }));
                if let Some(s) = &self.video.session {
                    s.show(false);
                }
                Task::none()
            }
            Msg::Failure(action) => self.run_failure_action(action),
            Msg::Retry => {
                self.video.error = None;
                self.video.link = None;
                self.load_current()
            }
            Msg::RemainingTime => {
                self.state.video.remaining_time = !self.state.video.remaining_time;
                self.save_state()
            }
            Msg::Panel => {
                self.state.video.panel = !self.state.video.panel;
                self.save_state()
            }
            Msg::Resolved(url, r) => {
                if self.video.resolving.as_deref() == Some(url.as_str()) {
                    self.video.resolving = None;
                }
                if self.item().map(|i| i.path.as_str()) != Some(url.as_str()) {
                    return Task::none();
                }
                self.use_link(url, r)
            }
            Msg::SidecarsAdd(track) => {
                self.video.picked_sub = true;
                self.video.active_sub = Some(track.id.clone());
                self.video.subs.push(track);
                self.apply_selection();
                self.schedule_cue()
            }
        }
    }

    fn on_event(&mut self, e: Event) -> Task<Message> {
        if debug() {
            eprintln!("ewe-player: session {} {e:?}", self.video.sid);
        }
        match e {
            Event::Ready {
                first_frame,
                decoders,
            } => {
                self.video.ready = true;
                ewe_app_core::trace::mark("first-frame");
                if ewe_app_core::trace::enabled() {
                    eprintln!("ewe-player: first frame {first_frame:?}, decoders {decoders:?}");
                }
                if let Some(scene) = self.scene.clone() {
                    return self.video_scene(&scene);
                }
                Task::none()
            }
            Event::VideoSize { width, height, par } => {
                self.video.video_size = Some((width, height, par));
                self.place_session();
                Task::none()
            }
            Event::Duration(d) => {
                self.video.duration = d;
                self.publish_meta();
                Task::none()
            }
            Event::Position(p, buffered) => {
                if !self.video.scrubbing {
                    self.video.time = p;
                }
                self.video.clock.set(p);
                let local = self.item().is_some_and(|i| !i.remote);
                self.video.buffered = if buffered.is_empty() && local && self.video.duration > 0.0 {
                    vec![(0.0, self.video.duration)]
                } else {
                    buffered
                };
                let mut tasks = vec![self.schedule_cue()];
                let now = Instant::now();
                if self
                    .video
                    .last_published
                    .is_none_or(|t| now.duration_since(t) >= Duration::from_secs(1))
                {
                    self.video.last_published = Some(now);
                    self.publish(MprisUpdate {
                        position: Some(p),
                        ..Default::default()
                    });
                }
                if self
                    .video
                    .last_saved
                    .is_none_or(|t| now.duration_since(t) >= SAVE_EVERY)
                {
                    self.video.last_saved = Some(now);
                    tasks.push(self.remember(p));
                }
                Task::batch(tasks)
            }
            Event::Playing(on) => {
                self.video.playing = on;
                let at = self.video.clock.now();
                self.video.clock.set(at);
                self.video.clock.running = on;
                self.video.waiting = false;
                self.inhibit(on);
                self.publish(MprisUpdate {
                    status: Some(if on { "playing" } else { "paused" }.into()),
                    position: Some(at),
                    ..Default::default()
                });
                if on {
                    let id = self.video.sid;
                    Task::batch([
                        self.poke(),
                        self.schedule_cue(),
                        after(PICTURE_CHECK, Msg::PictureTick(id)),
                    ])
                } else {
                    self.video.visible = true;
                    self.sync_watching();
                    let p = self.video.clock.now();
                    Task::batch([self.schedule_cue(), self.remember(p)])
                }
            }
            Event::Seeked(p) => {
                if !self.video.scrubbing {
                    self.video.time = p;
                }
                self.video.clock.set(p);
                self.video
                    .embedded_cues
                    .retain(|c| c.end > p && c.start <= p + 1.0);
                self.schedule_cue()
            }
            Event::Ended => {
                let d = self.video.duration;
                let t = self.remember(d);
                Task::batch([t, self.next(false)])
            }
            Event::Error { message, code } => {
                eprintln!("ewe-player: {message}");
                self.explain(None, Some(code))
            }
            Event::Waiting(w) => {
                self.video.waiting = w;
                Task::none()
            }
            Event::Cue {
                text,
                start,
                duration,
            } => {
                let (text, italic) = cues::clean(&text);
                if text.is_empty() {
                    return Task::none();
                }
                let end = start + duration.max(0.1);
                self.video.embedded_cues.retain(|c| c.end > start - 1.0);
                self.video.embedded_cues.push(Cue {
                    start,
                    end,
                    text,
                    italic,
                });
                self.schedule_cue()
            }
            Event::Streams { video, audio, text } => {
                let item_path = self.item().map(|i| i.path.clone()).unwrap_or_default();
                let _ = item_path;
                self.video.video_streams = video;
                self.video.audio = audio;
                if self
                    .video
                    .active_audio
                    .as_ref()
                    .is_none_or(|a| !self.video.audio.iter().any(|t| &t.id == a))
                {
                    self.video.active_audio = self.video.audio.first().map(|a| a.id.clone());
                }
                let embedded: Vec<SubTrack> = text
                    .iter()
                    .enumerate()
                    .map(|(i, s)| SubTrack {
                        id: s.id.clone(),
                        label: track_label(
                            s.language.as_deref(),
                            s.title.as_deref(),
                            i,
                            "Subtitles",
                        ),
                        language: language_base(s.language.as_deref()),
                        source: SubSource::Embedded(s.id.clone()),
                    })
                    .collect();
                let files: Vec<SubTrack> =
                    self.video.subs.drain(..).filter(|t| t.is_file()).collect();
                self.video.subs = embedded;
                self.video.subs.extend(files);
                self.auto_audio();
                self.auto_subs();
                self.apply_selection();
                self.schedule_cue()
            }
            Event::Selected(ids) => {
                if let Some(a) = self.video.audio.iter().find(|a| ids.contains(&a.id)) {
                    self.video.active_audio = Some(a.id.clone());
                }
                Task::none()
            }
            Event::Rendered(n) => {
                self.video.rendered = n;
                if n > 0 {
                    self.video.no_picture = None;
                }
                Task::none()
            }
        }
    }

    /// Remember where this file is (a resume mark, saved with the prefs).
    fn remember(&mut self, at: f64) -> Task<Message> {
        let Some(it) = self.item().filter(|i| !i.remote) else {
            return Task::none();
        };
        let path = it.path.clone();
        let d = self.video.duration;
        if d <= 0.0 {
            return Task::none();
        }
        let before = self.state.positions.get(&path).copied();
        media::remember_position(&mut self.state.positions, &path, at, d, now_ms());
        if self.state.positions.get(&path).copied() == before {
            return Task::none();
        }
        self.save_state()
    }

    /// Something did not play: ffprobe says what is inside (off the UI thread), then the
    /// page says why in words.
    fn explain(&mut self, message: Option<String>, code: Option<u8>) -> Task<Message> {
        if let Some(m) = message {
            eprintln!("ewe-player: {m}");
        }
        let Some(it) = self.item().cloned() else {
            return Task::none();
        };
        self.video.playing = false;
        self.inhibit(false);
        self.publish(MprisUpdate {
            status: Some("stopped".into()),
            ..Default::default()
        });
        self.video.explaining = true;
        let target = match &self.video.link {
            Some((p, l)) if it.remote && *p == it.path => l.url.clone(),
            _ => it.path.clone(),
        };
        ewe::desktop::blocking(move || {
            let streams = ewe_player_core::probe::probe(&target).ok();
            let support = ewe_player_core::support::cached();
            (it.path, streams, support)
        })
        .map(move |(path, streams, support)| m(Msg::Explained(path, streams, support, code)))
    }

    fn run_failure_action(&mut self, action: FailureAction) -> Task<Message> {
        let Some(it) = self.item().cloned() else {
            return Task::none();
        };
        match action {
            FailureAction::OpenWith => {
                // ewe Files' Open with card (0.8.1 opened the type's default app, which
                // is usually ewe Player itself)
                let path = it.path.clone();
                ewe::desktop::blocking(move || {
                    std::process::Command::new("ewe-files-app")
                        .arg(format!("--open-with={path}"))
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null())
                        .spawn()
                        .map(|_| ())
                        .map_err(|e| e.to_string())
                })
                .map(|r| match r {
                    Ok(()) => Message::Nothing,
                    Err(e) => Message::ToastDanger(format!("Could not open it: {e}")),
                })
            }
            FailureAction::Browser => {
                let url = it.path.clone();
                ewe::desktop::blocking(move || ewe_player_core::links::open_in_browser(&url)).map(
                    |r| match r {
                        Ok(()) => Message::Nothing,
                        Err(e) => Message::ToastDanger(format!("Could not open ewe Browser: {e}")),
                    },
                )
            }
            FailureAction::Mpv => {
                if let Some(s) = &self.video.session {
                    s.pause();
                }
                let target = it.path.clone();
                ewe::desktop::blocking(move || ewe_player_core::links::open_in_mpv(&target)).map(
                    |r| match r {
                        Ok(()) => Message::Nothing,
                        Err(e) => Message::ToastDanger(format!("Could not open mpv: {e}")),
                    },
                )
            }
            FailureAction::Retry => Task::done(m(Msg::Retry)),
        }
    }

    /// The `--scene=` states of the video view (scripts/player-scenes.md).
    pub fn video_scene(&mut self, scene: &str) -> Task<Message> {
        match scene {
            "audio-menu" => after(Duration::from_millis(400), Msg::OpenMenu(Menu::Audio)), // ewe-lint: allow
            "subs-menu" => after(Duration::from_millis(400), Msg::OpenMenu(Menu::Subs)), // ewe-lint: allow
            "more" => after(Duration::from_millis(400), Msg::OpenMenu(Menu::More)), // ewe-lint: allow
            "playlist" => {
                self.state.video.panel = true;
                Task::none()
            }
            "fill" => Task::done(m(Msg::Fit(Fit::Cover))),
            "zoom" => Task::done(m(Msg::Fit(Fit::Zoom))),
            "rotate" => Task::done(m(Msg::Rotate)),
            "paused" => {
                self.video.autoplay = false;
                Task::done(m(Msg::Pause))
            }
            _ => Task::none(),
        }
    }

    /// `subs` / `subs-encoding`: the first `.srt` sidecar on (then the encoding menu).
    fn scene_subs(&mut self) -> Task<Message> {
        let Some(scene) = self.scene.clone() else {
            return Task::none();
        };
        if scene != "subs" && scene != "subs-encoding" {
            return Task::none();
        }
        let srt = self.video.subs.iter().find(|t| matches!(&t.source, SubSource::File { path, .. } if path.to_lowercase().ends_with(".srt")));
        if let Some(t) = srt {
            self.video.picked_sub = true;
            self.video.active_sub = Some(t.id.clone());
            self.apply_selection();
        }
        if scene == "subs-encoding" {
            return after(Duration::from_millis(400), Msg::OpenMenu(Menu::Encoding)); // ewe-lint: allow
        }
        Task::none()
    }

    /// The time label of the bar.
    pub fn time_label(&self) -> String {
        let v = &self.video;
        if self.state.video.remaining_time {
            format_clock((v.duration - v.time).max(0.0), true)
        } else {
            format_clock(v.time, false)
        }
    }
}

/// The picture's place in the stage (`render`, stage coordinates) and the source pixels
/// cropped from it (left, right, top, bottom).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Geometry {
    pub render: Rect,
    pub crop: [i32; 4],
}

/// `object-fit` and `transform: rotate() scale(1.5)` of 0.8.1's `<video>`, for a sink
/// that letterboxes inside its rectangle and crops with a crop meta:
/// - Fit: the whole stage; waylandsink keeps the shape;
/// - Fill: the whole stage; the picture cropped to the stage's shape (centred);
/// - Zoom 1.5×: the fitted picture 1.5× larger, centred and cut by the stage.
///
/// A quarter turn swaps the picture's sides (waylandsink turns the buffer).
pub fn geometry(
    sw: f32,
    sh: f32,
    video: Option<(i32, i32, f64)>,
    fit: Fit,
    rotation: u32,
) -> Geometry {
    let full = Rect {
        x: 0,
        y: 0,
        width: sw.round() as i32,
        height: sh.round() as i32,
    };
    let none = Geometry {
        render: full,
        crop: [0; 4],
    };
    let Some((w, h, par)) = video else {
        return none;
    };
    if fit == Fit::Contain || w <= 0 || h <= 0 || sw <= 0.0 || sh <= 0.0 {
        return none;
    }
    let turned = !rotation.is_multiple_of(180);
    // the picture as shown (square pixels), before the turn
    let (dw, dh) = (w as f32 * par as f32, h as f32);
    // …and after it
    let (tw, th) = if turned { (dh, dw) } else { (dw, dh) };
    let (vis_w, vis_h, render) = match fit {
        Fit::Cover => {
            let scale = (sw / tw).max(sh / th);
            (sw / scale, sh / scale, full)
        }
        _ => {
            let z = 1.5 * (sw / tw).min(sh / th);
            let (rw, rh) = ((tw * z).min(sw), (th * z).min(sh));
            let r = Rect {
                x: ((sw - rw) / 2.0).round() as i32,
                y: ((sh - rh) / 2.0).round() as i32,
                width: rw.round() as i32,
                height: rh.round() as i32,
            };
            ((sw / z).min(tw), (sh / z).min(th), r)
        }
    };
    // what is cut on each side, in shown pixels after the turn…
    let (cut_x, cut_y) = (((tw - vis_w) / 2.0).max(0.0), ((th - vis_h) / 2.0).max(0.0));
    // …and in the source's own pixels and axes (even: chroma comes in pairs)
    let (cut_dx, cut_dy) = if turned {
        (cut_y, cut_x)
    } else {
        (cut_x, cut_y)
    };
    let even = |v: f32| ((v / 2.0).floor() * 2.0) as i32;
    let sx = even(cut_dx / par as f32);
    let sy = even(cut_dy);
    Geometry {
        render,
        crop: [sx, sx, sy, sy],
    }
}

pub fn audio_label(t: &StreamInfo, i: usize) -> String {
    track_label(t.language.as_deref(), t.title.as_deref(), i, "Audio")
}

/// `EWE_PLAYER_DEBUG=1`: every session event in the log.
pub fn debug() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("EWE_PLAYER_DEBUG").is_some())
}

fn now_ms() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64() * 1000.0)
        .unwrap_or(0.0)
}

/// The sidecar subtitles of `video`, read and parsed (a worker).
pub fn read_sidecars(video: &str) -> Vec<SubTrack> {
    ewe_player_core::subs::sidecars(std::path::Path::new(video))
        .into_iter()
        .enumerate()
        .filter_map(|(n, p)| {
            read_sidecar(&p.to_string_lossy(), video, None, &format!("file-{n}")).ok()
        })
        .collect()
}

/// One sidecar as a track; `encoding` forces one (a WHATWG label), `None` detects.
fn read_sidecar(
    path: &str,
    video: &str,
    encoding: Option<&str>,
    id: &str,
) -> Result<SubTrack, String> {
    let sub = ewe_player_core::subs::to_vtt(std::path::Path::new(path), encoding).map_err(|e| {
        let name = media::base_name(path);
        format!("Could not read {name}: {e}")
    })?;
    Ok(SubTrack {
        id: id.to_string(),
        label: media::subtitle_label(path, video),
        language: media::subtitle_language(path, video),
        source: SubSource::File {
            path: path.to_string(),
            encoding: sub.encoding,
            chosen: encoding.is_some(),
            cues: Arc::new(cues::parse_vtt(&sub.vtt)),
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fit_fill_zoom_and_a_quarter_turn() {
        let v = Some((1920, 1080, 1.0));
        // Fit: everything, letterboxed by the sink
        let g = geometry(1000.0, 1000.0, v, Fit::Contain, 0);
        assert_eq!(
            (g.render.width, g.render.height, g.crop),
            (1000, 1000, [0; 4])
        );
        // Fill a square: the sides go (1920 − 1080 = 840 → 420 a side)
        let g = geometry(1000.0, 1000.0, v, Fit::Cover, 0);
        assert_eq!(g.crop, [420, 420, 0, 0]);
        assert_eq!(g.render.width, 1000);
        // Zoom 1.5× in a 16:9 stage: a third of each axis is cut, the whole stage drawn
        let g = geometry(1280.0, 720.0, v, Fit::Zoom, 0);
        assert_eq!(g.crop, [320, 320, 180, 180]);
        assert_eq!((g.render.width, g.render.height), (1280, 720));
        // Zoom in a tall stage: the picture is 1.5× its fitted width, cut at the sides only
        let g = geometry(500.0, 1000.0, v, Fit::Zoom, 0);
        assert_eq!(
            (g.render.width, g.render.height, g.render.y),
            (500, 422, 289)
        );
        // Fill turned a quarter: the picture stands up, its shown top and bottom go —
        // the source's left and right
        let g = geometry(1280.0, 720.0, v, Fit::Cover, 90);
        assert_eq!(g.crop, [656, 656, 0, 0]);
        // no size yet: nothing cut
        assert_eq!(geometry(10.0, 10.0, None, Fit::Cover, 0).crop, [0; 4]);
    }
}
