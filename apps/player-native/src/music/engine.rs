//! The music engine (`audio.ts`'s `AudioEngine`, on GStreamer): one `playbin3` with
//! sound only (no video, no subtitles), the default sound sink — or a fake one
//! (`EWE_PLAYER_AUDIO=fake`: tests, shots, measurements; nothing is heard).
//!
//! - **Gapless.** 0.8.1 kept a second `<audio>` buffering the next song ("gapless
//!   enough"). Here the app tells the engine what comes next — the next two songs
//!   ([`Engine::set_upcoming`]); when the song's file has been read to its end
//!   playbin3 asks (`about-to-finish`, on a streaming thread: for a local file that is
//!   seconds before the song ends) and gets the first of them at once, so the next
//!   song's first sample follows the last one of this song with nothing between them.
//!   Each stream start comes back, in order, as [`Event::Started`] with the token of
//!   the song that now sounds.
//! - **Tokens.** Every song the app hands over carries a token of its own
//!   ([`next_token`]), kept while it stays planned; every event says which song it is
//!   about, so an answer about a song no longer playing is dropped by the app, and a
//!   song already handed to playbin3 is never handed over twice.
//! - **Threads.** A control thread owns the pipeline (built when the first song is
//!   loaded: GStreamer's registry is read there, never on the UI thread) and runs every
//!   state change, seek and property write in order; a bus thread reads the bus and
//!   says the position 4× a second while playing, never while paused.
//! - ReplayGain is not applied: 0.8.1 played through WebKit's `<audio>`, which ignores
//!   it (the same loudness as before).

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gstreamer as gst;
use gstreamer::glib;
use gstreamer::prelude::*;

/// How often the position is said while playing (the bar's clock and seek line).
const TICK: Duration = Duration::from_millis(250); // ewe-lint: allow

/// What the engine says. Every event names the song (its token) it is about.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// The song began: a load, or the gapless switch to the song set as next.
    Started(u64),
    /// The pipeline is playing (true) or paused / stopped (false).
    Playing(bool),
    /// Seconds into the song.
    Position(u64, f64),
    /// The song's length in seconds.
    Duration(u64, f64),
    /// The song ended and nothing was set to follow it.
    Ended(u64),
    /// It could not be played: an HTMLMediaElement-like code (2 read, 3 decode, 4 not
    /// supported) and GStreamer's words.
    Error {
        token: u64,
        code: u8,
        message: String,
    },
}

/// Where events go (the app's channel; a test's own).
pub type Sink = Arc<dyn Fn(Event) + Send + Sync>;

static TOKENS: AtomicU64 = AtomicU64::new(1);

/// A fresh token for a song handed to the engine.
pub fn next_token() -> u64 {
    TOKENS.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, Clone, PartialEq)]
enum Cmd {
    Load {
        uri: String,
        token: u64,
        play: bool,
        upcoming: Vec<(String, u64)>,
    },
    Upcoming(Vec<(String, u64)>),
    Play,
    Pause,
    Seek(f64),
    Volume(f64),
    Rate(f64, f64),
    Stop,
    Quit,
}

/// How many songs handed to playbin3 are remembered (never handed over twice).
const CONSUMED: usize = 16;

/// What the control thread, the bus thread and `about-to-finish` share.
#[derive(Default)]
struct Shared {
    /// The songs set to follow the one playing, in order: (URI, token).
    upcoming: Mutex<VecDeque<(String, u64)>>,
    /// Tokens handed to playbin3 lately (a load or `about-to-finish`).
    consumed: Mutex<VecDeque<u64>>,
    /// The songs whose stream start is still to come, in order.
    starts: Mutex<VecDeque<u64>>,
    /// The song the pipeline plays now.
    current: AtomicU64,
    /// The bus thread ends.
    stop: AtomicBool,
    /// Samples reached the sink without a hole (tests: the largest gap between the
    /// end of one buffer and the start of the next, in running time, nanoseconds).
    max_gap: AtomicU64,
    /// Buffers the sink got (tests).
    buffers: AtomicU64,
}

/// The engine. Dropping it stops the pipeline.
pub struct Engine {
    cmds: std::sync::mpsc::Sender<Cmd>,
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine")
            .field("current", &self.shared.current.load(Ordering::Relaxed))
            .finish()
    }
}

fn uris(list: &[(String, u64)]) -> Vec<(String, u64)> {
    list.iter().map(|(p, t)| (uri_of(p), *t)).collect()
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    /// `token` goes to playbin3 now: its stream start is the next to come after the
    /// ones before it.
    fn hand_over(&self, token: u64) {
        lock(&self.starts).push_back(token);
        let mut c = lock(&self.consumed);
        c.push_back(token);
        while c.len() > CONSUMED {
            c.pop_front();
        }
    }

    fn set_upcoming(&self, list: Vec<(String, u64)>) {
        let consumed = lock(&self.consumed).clone();
        *lock(&self.upcoming) = list
            .into_iter()
            .filter(|(_, t)| !consumed.contains(t))
            .collect();
    }
}

/// A file path → `file://` URI (anything with a scheme is left as it is).
pub fn uri_of(path: &str) -> String {
    if path.contains("://") {
        return path.to_string();
    }
    glib::filename_to_uri(path, None)
        .map(|u| u.to_string())
        .unwrap_or_else(|_| ewe_app_core::xdg::file_uri(std::path::Path::new(path)))
}

impl Engine {
    /// Start the control thread; nothing touches GStreamer until the first load.
    pub fn new(sink: Sink) -> Engine {
        let shared = Arc::new(Shared::default());
        let (cmds, rx) = std::sync::mpsc::channel();
        let s = shared.clone();
        let _ = std::thread::Builder::new()
            .name("music-control".into())
            .spawn(move || control(rx, s, sink));
        Engine { cmds, shared }
    }

    fn send(&self, c: Cmd) {
        let _ = self.cmds.send(c);
    }

    /// Play `path` (or pause on its first sample when `play` is false) as `token`,
    /// `upcoming` after it.
    pub fn load(&self, path: &str, token: u64, play: bool, upcoming: &[(String, u64)]) {
        self.send(Cmd::Load {
            uri: uri_of(path),
            token,
            play,
            upcoming: uris(upcoming),
        });
    }

    /// What follows the song playing, gaplessly, in order (empty: it ends there). A
    /// token already handed to playbin3 is skipped.
    pub fn set_upcoming(&self, upcoming: &[(String, u64)]) {
        self.send(Cmd::Upcoming(uris(upcoming)));
    }

    pub fn play(&self) {
        self.send(Cmd::Play);
    }

    pub fn pause(&self) {
        self.send(Cmd::Pause);
    }

    pub fn seek(&self, secs: f64) {
        self.send(Cmd::Seek(secs.max(0.0)));
    }

    /// 0 … 1.5 (linear, as `<audio>.volume` and its gain node).
    pub fn set_volume(&self, v: f64) {
        self.send(Cmd::Volume(v.clamp(0.0, 1.5)));
    }

    /// A new speed (MPRIS Rate) from `at` seconds.
    pub fn set_rate(&self, rate: f64, at: f64) {
        self.send(Cmd::Rate(rate, at.max(0.0)));
    }

    /// Stop and let go of the song (Clear queue).
    pub fn stop(&self) {
        self.send(Cmd::Stop);
    }

    /// The song the pipeline plays now (its token; 0 before the first load).
    pub fn current(&self) -> u64 {
        self.shared.current.load(Ordering::Relaxed)
    }

    /// The largest hole between two buffers at the sink so far, in running time
    /// (tests: a gapless switch leaves none).
    pub fn max_gap(&self) -> Duration {
        Duration::from_nanos(self.shared.max_gap.load(Ordering::Relaxed))
    }

    /// Buffers the sink got so far (tests).
    pub fn buffers(&self) -> u64 {
        self.shared.buffers.load(Ordering::Relaxed)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        let _ = self.cmds.send(Cmd::Quit);
    }
}

fn fake_audio() -> bool {
    std::env::var("EWE_PLAYER_AUDIO").as_deref() == Ok("fake")
}

/// playbin3 with sound only, `about-to-finish` wired to the next slot.
fn build(shared: &Arc<Shared>) -> Result<gst::Element, String> {
    gst::init().map_err(|e| e.to_string())?;
    let p = gst::ElementFactory::make("playbin3")
        .build()
        .map_err(|e| e.to_string())?;
    // sound only: no video or subtitle branch is ever built
    p.set_property_from_str("flags", "audio+soft-volume");
    if fake_audio() {
        let fake = gst::ElementFactory::make("fakesink")
            .property("sync", true)
            .build()
            .map_err(|e| e.to_string())?;
        watch_sink(&fake, shared);
        p.set_property("audio-sink", &fake);
    }
    let s = shared.clone();
    p.connect("about-to-finish", false, move |args| {
        let Some(Ok(bin)) = args.first().map(|v| v.get::<gst::Element>()) else {
            return None;
        };
        let next = lock(&s.upcoming).pop_front();
        if let Some((uri, token)) = next {
            s.hand_over(token);
            bin.set_property("uri", &uri);
        }
        None
    });
    Ok(p)
}

/// The fake sink's buffers: their count and the largest hole between them (running
/// time), so a test can tell a gapless switch from a gap.
fn watch_sink(sink: &gst::Element, shared: &Arc<Shared>) {
    let Some(pad) = sink.static_pad("sink") else {
        return;
    };
    let s = shared.clone();
    let segment: Arc<Mutex<Option<gst::FormattedSegment<gst::ClockTime>>>> =
        Arc::new(Mutex::new(None));
    let last_end: Arc<Mutex<Option<gst::ClockTime>>> = Arc::new(Mutex::new(None));
    let seg = segment.clone();
    pad.add_probe(
        gst::PadProbeType::BUFFER | gst::PadProbeType::EVENT_DOWNSTREAM,
        move |_, info| {
            match &info.data {
                Some(gst::PadProbeData::Event(e)) => {
                    if let gst::EventView::Segment(sg) = e.view()
                        && let Ok(t) = sg.segment().clone().downcast::<gst::ClockTime>()
                        && let Ok(mut g) = seg.lock()
                    {
                        *g = Some(t);
                    }
                    if let gst::EventView::FlushStop(_) = e.view()
                        && let Ok(mut l) = last_end.lock()
                    {
                        // a seek: the hole it makes is no gap
                        *l = None;
                    }
                }
                Some(gst::PadProbeData::Buffer(b)) => {
                    s.buffers.fetch_add(1, Ordering::Relaxed);
                    let seg = seg.lock().ok().and_then(|g| g.clone());
                    if let (Some(seg), Some(pts)) = (seg, b.pts()) {
                        let start = seg.to_running_time(pts);
                        let end = b.duration().and_then(|d| seg.to_running_time(pts + d));
                        if let (Some(start), Ok(mut last)) = (start, last_end.lock()) {
                            if let Some(prev) = *last
                                && start > prev
                            {
                                let gap = (start - prev).nseconds();
                                s.max_gap.fetch_max(gap, Ordering::Relaxed);
                            }
                            if end.is_some() {
                                *last = end;
                            }
                        }
                    }
                }
                _ => {}
            }
            gst::PadProbeReturn::Ok
        },
    );
}

fn control(rx: std::sync::mpsc::Receiver<Cmd>, shared: Arc<Shared>, sink: Sink) {
    let mut pipeline: Option<gst::Element> = None;
    while let Ok(first) = rx.recv() {
        // a run of seeks collapses into the last one
        let mut cmd = first;
        loop {
            match rx.try_recv() {
                Ok(next @ Cmd::Seek(_)) if matches!(cmd, Cmd::Seek(_)) => cmd = next,
                Ok(next) => {
                    if apply(&mut pipeline, cmd, &shared, &sink) {
                        return finish(pipeline);
                    }
                    cmd = next;
                }
                Err(_) => break,
            }
        }
        if apply(&mut pipeline, cmd, &shared, &sink) {
            return finish(pipeline);
        }
    }
    finish(pipeline);
}

fn finish(pipeline: Option<gst::Element>) {
    if let Some(p) = pipeline {
        let _ = p.set_state(gst::State::Null);
    }
}

/// Run one command; `true` when it was the last.
fn apply(pipeline: &mut Option<gst::Element>, cmd: Cmd, shared: &Arc<Shared>, sink: &Sink) -> bool {
    if let Cmd::Quit = cmd {
        return true;
    }
    if let Cmd::Upcoming(list) = cmd {
        shared.set_upcoming(list);
        return false;
    }
    if pipeline.is_none() {
        // nothing to pause, seek or stop before the first song
        let Cmd::Load { token, .. } = &cmd else {
            return false;
        };
        match build(shared) {
            Ok(p) => {
                spawn_bus(&p, shared.clone(), sink.clone());
                *pipeline = Some(p);
            }
            Err(message) => {
                sink(Event::Error {
                    token: *token,
                    code: 4,
                    message,
                });
                return false;
            }
        }
    }
    let Some(p) = pipeline.as_ref() else {
        return false;
    };
    match cmd {
        Cmd::Load {
            uri,
            token,
            play,
            upcoming,
        } => {
            let _ = p.set_state(gst::State::Ready);
            lock(&shared.starts).clear();
            shared.hand_over(token);
            shared.set_upcoming(upcoming);
            shared.current.store(token, Ordering::Relaxed);
            p.set_property("uri", &uri);
            let _ = p.set_state(if play {
                gst::State::Playing
            } else {
                gst::State::Paused
            });
        }
        Cmd::Play => {
            let _ = p.set_state(gst::State::Playing);
        }
        Cmd::Pause => {
            let _ = p.set_state(gst::State::Paused);
        }
        Cmd::Seek(secs) => {
            let _ = p.seek_simple(
                gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
                gst::ClockTime::from_nseconds((secs * 1e9) as u64),
            );
        }
        Cmd::Volume(v) => p.set_property("volume", v),
        Cmd::Rate(rate, at) => {
            let _ = p.seek(
                rate,
                gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE,
                gst::SeekType::Set,
                gst::ClockTime::from_nseconds((at * 1e9) as u64),
                gst::SeekType::None,
                gst::ClockTime::NONE,
            );
        }
        Cmd::Stop => {
            let _ = p.set_state(gst::State::Ready);
            lock(&shared.starts).clear();
            lock(&shared.upcoming).clear();
            shared.current.store(0, Ordering::Relaxed);
        }
        Cmd::Upcoming(_) | Cmd::Quit => {}
    }
    false
}

fn error_code(e: &glib::Error) -> u8 {
    if e.is::<gst::ResourceError>() {
        2
    } else if e.kind::<gst::StreamError>() == Some(gst::StreamError::Decode) {
        3
    } else {
        4
    }
}

fn spawn_bus(pipeline: &gst::Element, shared: Arc<Shared>, sink: Sink) {
    let Some(bus) = pipeline.bus() else { return };
    let p = pipeline.clone();
    let _ = std::thread::Builder::new()
        .name("music-bus".into())
        .spawn(move || {
            let mut playing = false;
            let mut said = Instant::now();
            // the song whose length was said (asked again until it is known)
            let mut measured = 0u64;
            let duration = |token: u64, measured: &mut u64| {
                if *measured == token {
                    return;
                }
                if let Some(d) = p.query_duration::<gst::ClockTime>()
                    && d.nseconds() > 0
                {
                    *measured = token;
                    sink(Event::Duration(token, d.seconds_f64()));
                }
            };
            while !shared.stop.load(Ordering::Relaxed) {
                let msg = bus.timed_pop(gst::ClockTime::from_mseconds(100));
                let current = shared.current.load(Ordering::Relaxed);
                if playing && said.elapsed() >= TICK && current != 0 {
                    said = Instant::now();
                    if let Some(pos) = p.query_position::<gst::ClockTime>() {
                        sink(Event::Position(current, pos.seconds_f64()));
                    }
                    duration(current, &mut measured);
                }
                let Some(msg) = msg else { continue };
                use gst::MessageView as V;
                match msg.view() {
                    V::StreamStart(_) => {
                        let token = lock(&shared.starts).pop_front().unwrap_or(current);
                        shared.current.store(token, Ordering::Relaxed);
                        if token != 0 {
                            sink(Event::Started(token));
                            sink(Event::Position(token, 0.0));
                            duration(token, &mut measured);
                        }
                    }
                    V::DurationChanged(_) | V::AsyncDone(_) => {
                        measured = 0;
                        duration(shared.current.load(Ordering::Relaxed), &mut measured);
                    }
                    V::StateChanged(s) if msg.src() == Some(p.upcast_ref::<gst::Object>()) => {
                        let now = s.current() == gst::State::Playing;
                        if now != playing {
                            playing = now;
                            sink(Event::Playing(playing));
                            if let Some(pos) = p.query_position::<gst::ClockTime>()
                                && current != 0
                            {
                                sink(Event::Position(current, pos.seconds_f64()));
                            }
                        }
                    }
                    V::Eos(_) => {
                        if current != 0 {
                            sink(Event::Ended(current));
                        }
                    }
                    V::Error(e) => {
                        let err = e.error();
                        // a song handed over but not started yet is the one that broke
                        let token = lock(&shared.starts).front().copied().unwrap_or(current);
                        sink(Event::Error {
                            token,
                            code: error_code(&err),
                            message: format!(
                                "{err}{}",
                                e.debug().map(|d| format!(" ({d})")).unwrap_or_default()
                            ),
                        });
                    }
                    _ => {}
                }
            }
        });
}
