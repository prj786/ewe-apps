//! Video and audio for quick look, through GStreamer: a `playbin` whose video
//! sink is `videoconvertscale ! appsink` asking for RGBA no larger than the stage
//! (GStreamer scales, keeping the shape), so the app only ever holds one
//! stage-sized frame. Frames and the player's news (duration, position, playing,
//! ended, error) come back through [`subscription`] as [`Event`]s, each tagged
//! with its session's id; the UI never waits on GStreamer.
//!
//! - **Threads.** GStreamer's own streaming threads decode; the appsink
//!   callback copies a frame into a bounded channel (two at most: a UI that is
//!   behind drops frames, it never queues them); one bus thread per session
//!   reads the bus and, while playing, says the position four times a second
//!   (the seek bar), which is also how an audio file's bar moves.
//! - **Start-up.** `gst::init` (the plugin registry) and the pipeline are built
//!   in [`start`] on a worker, not in `update`.
//! - **Commands.** Play, pause, seek, volume and mute go to the session's own
//!   control thread, in order (a state change or a flushing seek waits on
//!   GStreamer's threads: never on the UI thread); seeks queued behind each
//!   other while the bar is dragged collapse to the last.
//! - **The end.** Dropping the last [`Session`] stops its bus thread and has the
//!   control thread set the pipeline to NULL (that can take a moment) after
//!   whatever was asked before.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use ewe::iced::futures::{SinkExt, Stream};
use ewe::iced::{Subscription, Task};
use ewe::widget::Handle;
use gstreamer as gst;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use gstreamer_video as gst_video;
use tokio::sync::mpsc;

/// How often a playing session says where it is (the seek bar's steps).
const POSITION_EVERY: Duration = Duration::from_millis(250); // ewe-lint: allow
/// Frames waiting for the UI before new ones are dropped.
const FRAMES_QUEUED: usize = 2;

/// One decoded frame, ready to draw.
#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub handle: Handle,
    pub width: u32,
    pub height: u32,
}

/// What a session says.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Frame(u64, Frame),
    /// The length, once known.
    Duration(u64, Duration),
    Position(u64, Duration),
    /// Playing (true) or paused (false), as the pipeline reached it.
    Playing(u64, bool),
    Ended(u64),
    Error(u64, String),
}

impl Event {
    pub fn session(&self) -> u64 {
        match self {
            Event::Frame(id, _)
            | Event::Duration(id, _)
            | Event::Position(id, _)
            | Event::Playing(id, _)
            | Event::Ended(id)
            | Event::Error(id, _) => *id,
        }
    }
}

struct Bus {
    frames: mpsc::Sender<Event>,
    news: mpsc::UnboundedSender<Event>,
    rx: Mutex<Option<(mpsc::Receiver<Event>, mpsc::UnboundedReceiver<Event>)>>,
}

fn bus() -> &'static Bus {
    static BUS: OnceLock<Bus> = OnceLock::new();
    BUS.get_or_init(|| {
        let (frames, frx) = mpsc::channel(FRAMES_QUEUED);
        let (news, nrx) = mpsc::unbounded_channel();
        Bus {
            frames,
            news,
            rx: Mutex::new(Some((frx, nrx))),
        }
    })
}

/// Every session's frames and news.
pub fn subscription() -> Subscription<Event> {
    Subscription::run(stream)
}

fn stream() -> impl Stream<Item = Event> {
    ewe::iced::stream::channel(
        8,
        async |mut out: ewe::iced::futures::channel::mpsc::Sender<Event>| {
            let rx = bus().rx.lock().ok().and_then(|mut g| g.take());
            let Some((mut frames, mut news)) = rx else {
                return std::future::pending().await;
            };
            loop {
                let e = tokio::select! {
                    // news first: an end or an error must not wait behind frames
                    biased;
                    Some(e) = news.recv() => e,
                    Some(e) = frames.recv() => e,
                    else => break,
                };
                if out.send(e).await.is_err() {
                    break;
                }
            }
        },
    )
}

/// A playing (or paused) file. Cloned handles share it; the last one stops it.
pub struct Session {
    pub id: u64,
    /// The control thread's queue.
    cmds: std::sync::mpsc::Sender<Cmd>,
    stop: Arc<AtomicBool>,
    pub has_video: bool,
}

/// What the control thread does to the pipeline.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Cmd {
    Play,
    Pause,
    /// Jump to the time; `true`: exactly (on release), else to a key frame.
    Seek(Duration, bool),
    Volume(f64),
    Mute(bool),
    /// NULL, and the thread ends.
    Stop,
}

/// What was queued, in order, with every run of seeks down to its last one
/// (a dragged bar asks faster than a flushing seek answers).
fn coalesce(cmds: impl IntoIterator<Item = Cmd>) -> Vec<Cmd> {
    let mut out: Vec<Cmd> = Vec::new();
    for c in cmds {
        if matches!(c, Cmd::Seek(..)) && matches!(out.last(), Some(Cmd::Seek(..))) {
            out.pop();
        }
        out.push(c);
    }
    out
}

/// The control thread: the session's commands, one after another.
fn control(playbin: gst::Element, rx: std::sync::mpsc::Receiver<Cmd>) {
    'session: while let Ok(first) = rx.recv() {
        for c in coalesce(std::iter::once(first).chain(rx.try_iter())) {
            match c {
                Cmd::Play => {
                    let _ = playbin.set_state(gst::State::Playing);
                }
                Cmd::Pause => {
                    let _ = playbin.set_state(gst::State::Paused);
                }
                Cmd::Seek(at, exact) => {
                    let flags = if exact {
                        gst::SeekFlags::FLUSH | gst::SeekFlags::ACCURATE
                    } else {
                        gst::SeekFlags::FLUSH | gst::SeekFlags::KEY_UNIT
                    };
                    let _ = playbin
                        .seek_simple(flags, gst::ClockTime::from_nseconds(at.as_nanos() as u64));
                }
                Cmd::Volume(v) => playbin.set_property("volume", v),
                Cmd::Mute(m) => playbin.set_property("mute", m),
                Cmd::Stop => break 'session,
            }
        }
    }
    // NULL joins GStreamer's threads
    let _ = playbin.set_state(gst::State::Null);
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").field("id", &self.id).finish()
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        // NULL on the control thread, after what was asked before
        let _ = self.cmds.send(Cmd::Stop);
    }
}

impl Session {
    pub fn play(&self) {
        let _ = self.cmds.send(Cmd::Play);
    }
    pub fn pause(&self) {
        let _ = self.cmds.send(Cmd::Pause);
    }
    /// Jump to `at`; `exact` on release, a key frame while dragging. The bar
    /// shows `at` at once.
    pub fn seek(&self, at: Duration, exact: bool) {
        let _ = self.cmds.send(Cmd::Seek(at, exact));
        emit_news(Event::Position(self.id, at));
    }
    /// 0.0 – 1.0 (linear, as the `<audio>` element's volume).
    pub fn set_volume(&self, v: f64) {
        let _ = self.cmds.send(Cmd::Volume(v.clamp(0.0, 1.0)));
    }
    pub fn set_muted(&self, muted: bool) {
        let _ = self.cmds.send(Cmd::Mute(muted));
    }
}

fn emit_news(e: Event) {
    let _ = bus().news.send(e);
}

fn next_id() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::SeqCst)
}

/// Build and start a session for `path`, frames at most `max_w × max_h` device
/// pixels (on a worker: the first `gst::init` reads the plugin registry).
pub fn start(
    path: PathBuf,
    max_w: u32,
    max_h: u32,
    video: bool,
) -> Task<Result<Arc<Session>, String>> {
    ewe::desktop::blocking(move || build(&path, max_w, max_h, video).map(Arc::new))
}

fn build(path: &std::path::Path, max_w: u32, max_h: u32, video: bool) -> Result<Session, String> {
    gst::init().map_err(|e| e.to_string())?;
    let id = next_id();
    let uri = glib::filename_to_uri(path, None).map_err(|e| e.to_string())?;
    let playbin = gst::ElementFactory::make("playbin")
        .property("uri", uri.as_str())
        .build()
        .map_err(|e| e.to_string())?;
    if video {
        let convert = gst::ElementFactory::make("videoconvertscale")
            .build()
            .or_else(|_| {
                // GStreamer before 1.22: the two elements it joined
                gst::parse_bin_from_description("videoconvert ! videoscale", true)
                    .map(|b| b.upcast())
            })
            .map_err(|e| e.to_string())?;
        let caps = gst_video::VideoCapsBuilder::new()
            .format(gst_video::VideoFormat::Rgba)
            .width_range(1..=max_w.max(1) as i32)
            .height_range(1..=max_h.max(1) as i32)
            .pixel_aspect_ratio(gst::Fraction::new(1, 1))
            .build();
        let sink = gst_app::AppSink::builder()
            .caps(&caps)
            .max_buffers(1)
            .drop(true)
            .build();
        let frames = bus().frames.clone();
        sink.set_callbacks(
            gst_app::AppSinkCallbacks::builder()
                .new_sample(move |sink| {
                    let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                    if let Some(frame) = to_frame(&sample) {
                        // a UI that is behind drops this frame (never a queue)
                        let _ = frames.try_send(Event::Frame(id, frame));
                    }
                    Ok(gst::FlowSuccess::Ok)
                })
                .build(),
        );
        let bin = gst::Bin::new();
        let sink_el: gst::Element = sink.upcast();
        bin.add_many([&convert, &sink_el])
            .map_err(|e| e.to_string())?;
        convert.link(&sink_el).map_err(|e| e.to_string())?;
        let pad = convert.static_pad("sink").ok_or("no sink pad")?;
        let ghost = gst::GhostPad::with_target(&pad).map_err(|e| e.to_string())?;
        bin.add_pad(&ghost).map_err(|e| e.to_string())?;
        playbin.set_property("video-sink", &bin);
    } else {
        let fake = gst::ElementFactory::make("fakesink")
            .build()
            .map_err(|e| e.to_string())?;
        playbin.set_property("video-sink", &fake);
    }
    let stop = Arc::new(AtomicBool::new(false));
    let bus_ = playbin.bus().ok_or("no bus")?;
    {
        let stop = stop.clone();
        let playbin = playbin.clone();
        std::thread::Builder::new()
            .name("ewe-files-media".into())
            .spawn(move || watch(id, &playbin, &bus_, &stop))
            .map_err(|e| e.to_string())?;
    }
    playbin
        .set_state(gst::State::Playing)
        .map_err(|e| e.to_string())?;
    let (cmds, rx) = std::sync::mpsc::channel();
    {
        let playbin = playbin.clone();
        std::thread::Builder::new()
            .name("ewe-files-media-ctl".into())
            .spawn(move || control(playbin, rx))
            .map_err(|e| e.to_string())?;
    }
    Ok(Session {
        id,
        cmds,
        stop,
        has_video: video,
    })
}

fn to_frame(sample: &gst::Sample) -> Option<Frame> {
    let caps = sample.caps()?;
    let info = gst_video::VideoInfo::from_caps(caps).ok()?;
    let buffer = sample.buffer()?;
    let map = buffer.map_readable().ok()?;
    let (w, h) = (info.width() as usize, info.height() as usize);
    let stride = info.stride()[0] as usize;
    let data = map.as_slice();
    let mut rgba = Vec::with_capacity(w * h * 4);
    if stride == w * 4 {
        rgba.extend_from_slice(data.get(..w * h * 4)?);
    } else {
        for y in 0..h {
            rgba.extend_from_slice(data.get(y * stride..y * stride + w * 4)?);
        }
    }
    Some(Frame {
        handle: Handle::from_rgba(w as u32, h as u32, rgba),
        width: w as u32,
        height: h as u32,
    })
}

/// The bus thread: the pipeline's news, and the position while playing.
fn watch(id: u64, playbin: &gst::Element, bus_: &gst::Bus, stop: &AtomicBool) {
    use gst::MessageView;
    let mut playing = false;
    let mut said_duration = false;
    let clock = gst::ClockTime::from_nseconds(POSITION_EVERY.as_nanos() as u64);
    while !stop.load(Ordering::SeqCst) {
        if let Some(msg) = bus_.timed_pop(clock) {
            match msg.view() {
                MessageView::Eos(_) => {
                    playing = false;
                    emit_news(Event::Ended(id));
                }
                MessageView::Error(e) => {
                    emit_news(Event::Error(id, e.error().to_string()));
                    playing = false;
                }
                MessageView::StateChanged(s)
                    if s.src().map(|o| o == playbin.upcast_ref::<gst::Object>()) == Some(true) =>
                {
                    let now = s.current() == gst::State::Playing;
                    if now != playing || s.current() == gst::State::Paused {
                        playing = now;
                        emit_news(Event::Playing(id, now));
                    }
                }
                MessageView::DurationChanged(_) => said_duration = false,
                MessageView::AsyncDone(_) => {
                    if let Some(p) = playbin.query_position::<gst::ClockTime>() {
                        emit_news(Event::Position(id, Duration::from_nanos(p.nseconds())));
                    }
                }
                _ => {}
            }
        }
        if !said_duration && let Some(d) = playbin.query_duration::<gst::ClockTime>() {
            said_duration = true;
            emit_news(Event::Duration(id, Duration::from_nanos(d.nseconds())));
        }
        if playing && let Some(p) = playbin.query_position::<gst::ClockTime>() {
            emit_news(Event::Position(id, Duration::from_nanos(p.nseconds())));
        }
    }
}

/// `0:07` / `1:02:03`, as the media controls write times.
pub fn format_time(d: Duration) -> String {
    let s = d.as_secs();
    let (h, m, s) = (s / 3600, (s / 60) % 60, s % 60);
    if h > 0 {
        format!("{h}:{m:02}:{s:02}")
    } else {
        format!("{m:02}:{s:02}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Seeks queued behind each other collapse to the last; nothing else moves
    /// or goes (a seek then Play after the end stays in that order).
    #[test]
    fn queued_seeks_collapse_and_the_order_stays() {
        let s = |n| Cmd::Seek(Duration::from_secs(n), false);
        assert_eq!(
            coalesce([
                s(1),
                s(2),
                s(3),
                Cmd::Pause,
                s(4),
                Cmd::Play,
                Cmd::Mute(true),
                s(5),
                s(6)
            ]),
            vec![s(3), Cmd::Pause, s(4), Cmd::Play, Cmd::Mute(true), s(6)]
        );
        assert_eq!(coalesce([s(0), Cmd::Play]), vec![s(0), Cmd::Play]);
        assert_eq!(coalesce([Cmd::Stop]), vec![Cmd::Stop]);
    }

    #[test]
    fn times_read_like_the_old_controls() {
        assert_eq!(format_time(Duration::from_secs(0)), "00:00");
        assert_eq!(format_time(Duration::from_secs(12)), "00:12");
        assert_eq!(format_time(Duration::from_secs(3723)), "1:02:03");
    }
}
