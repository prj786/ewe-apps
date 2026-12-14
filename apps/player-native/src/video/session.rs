//! One video on screen: GStreamer `playbin3` → `waylandsink` into the [`Host`]
//! sub-surface, sound to the default sink (or a fake one: `EWE_PLAYER_AUDIO=fake`),
//! subtitles out as text through an appsink (libewe draws them; nothing is burnt into
//! the picture, so zero copy survives subtitles), `scaletempo` for speeds.
//!
//! - **Threads.** GStreamer's streaming threads demux and decode (VA: on the GPU);
//!   waylandsink attaches the frames. One control thread per session runs every state
//!   change, seek and property write in order (they wait on GStreamer's threads: never
//!   on the UI thread); seeks queued behind each other collapse to the last. One bus
//!   thread reads the bus and says the position — 4× a second while someone can see the
//!   bar ([`Session::set_watching`]), once a second otherwise (MPRIS, resume), never
//!   while paused.
//! - **Events** come back through [`subscription`], each with its session's id: an
//!   answer for a file no longer shown is dropped by the app.
//! - **The end.** Dropping the [`Session`] stops the bus thread and has the control
//!   thread set the pipeline to NULL after whatever was asked before; the host goes
//!   with it.

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use ewe::iced::Subscription;
use ewe::iced::futures::{SinkExt, Stream};
use gstreamer as gst;
use gstreamer::glib;
use gstreamer::prelude::*;
use gstreamer_app as gst_app;
use gstreamer_video as gst_video;
use gstreamer_video::prelude::*;
use tokio::sync::mpsc;

use super::host::{Host, Rect};

/// How often the bar's clock moves while it shows.
const FAST: Duration = Duration::from_millis(250); // ewe-lint: allow
/// How often the position is said while nobody sees the bar (MPRIS, resume marks).
const SLOW: Duration = Duration::from_secs(1); // ewe-lint: allow

/// A stream in the file (playbin3's stream collection).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StreamInfo {
    pub id: String,
    pub language: Option<String>,
    pub title: Option<String>,
    pub codec: Option<String>,
}

/// What a session says.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// Prerolled: the first frame is up (waylandsink shows the preroll).
    Ready {
        first_frame: Duration,
        decoders: Vec<String>,
    },
    Duration(f64),
    /// Seconds, and the buffered ranges (seconds) when the pipeline says.
    Position(f64, Vec<(f64, f64)>),
    Playing(bool),
    /// A seek landed (the pipeline prerolled again).
    Seeked(f64),
    Ended,
    /// An error and its HTMLMediaElement-like code (2 network/read, 3 decode, 4 not
    /// supported) — the words come from ewe-player-core's failure rules.
    Error {
        message: String,
        code: u8,
    },
    /// Waiting for data (buffering under 100 %) or not.
    Waiting(bool),
    /// A subtitle line from a stream in the file: its start and length (seconds).
    Cue {
        text: String,
        start: f64,
        duration: f64,
    },
    Streams {
        video: Vec<StreamInfo>,
        audio: Vec<StreamInfo>,
        text: Vec<StreamInfo>,
    },
    Selected(Vec<String>),
    /// Frames shown by the video sink so far (the "no picture" check).
    Rendered(u64),
    /// The picture's size in source pixels and its pixel aspect ratio.
    VideoSize {
        width: i32,
        height: i32,
        par: f64,
    },
}

// ---------------------------------------------------------------------------
// The channel to the UI
// ---------------------------------------------------------------------------

struct Bus {
    tx: mpsc::UnboundedSender<(u64, Event)>,
    rx: Mutex<Option<mpsc::UnboundedReceiver<(u64, Event)>>>,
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

fn say(id: u64, e: Event) {
    let _ = bus().tx.send((id, e));
}

/// Every session's events, tagged with the session's id.
pub fn subscription() -> Subscription<(u64, Event)> {
    Subscription::run(stream)
}

fn stream() -> impl Stream<Item = (u64, Event)> {
    ewe::iced::stream::channel(
        16,
        async |mut out: ewe::iced::futures::channel::mpsc::Sender<(u64, Event)>| {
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
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// A fresh session id (the app tags what it starts with it).
pub fn next_id() -> u64 {
    NEXT_ID.fetch_add(1, Ordering::Relaxed)
}

// ---------------------------------------------------------------------------
// The session
// ---------------------------------------------------------------------------

/// What must live until the pipeline is at NULL: the host sub-surface (waylandsink holds
/// its raw `wl_surface` from `set_window_handle` and makes its own sub-surfaces of it on
/// the first frame — a host destroyed first is a dead parent, a protocol error, the
/// app's Wayland connection gone).
type KeepAlive = Option<Box<dyn Send>>;

/// What the control thread does to the pipeline, in order.
enum Cmd {
    Play,
    Pause,
    /// Seconds; `true`: to the frame (decodes from the key frame before), else to the
    /// nearest key frame.
    Seek(f64, bool),
    /// A new speed from this position.
    Rate(f64, f64),
    Volume(f64),
    Mute(bool),
    Select(Vec<String>),
    /// The end: the pipeline to NULL, then what it used goes.
    Stop(KeepAlive),
}

/// What the window hands a session: the raw Wayland handles and the stage's box.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Target {
    pub display: usize,
    pub surface: usize,
    pub at: Rect,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub volume: f64,
    pub muted: bool,
    /// Where to start (a resume mark), seconds.
    pub start: f64,
    pub autoplay: bool,
    /// Where the picture goes inside the host (the stage's box).
    pub render: Rect,
    /// A link's `User-Agent` / `Referer` from yt-dlp, for the HTTP source (and through
    /// its `http-headers` event, the HLS / DASH demuxers' own downloads).
    pub headers: Vec<(String, String)>,
}

pub struct Session {
    pub id: u64,
    cmds: std::sync::mpsc::Sender<Cmd>,
    pipeline: gst::Element,
    video_sink: gst::Element,
    /// `videocrop` in front of the sink (Fill and Zoom crop the picture: waylandsink
    /// takes the crop as `GstVideoCropMeta`, the frame stays a dmabuf)
    crop: Option<gst::Element>,
    overlay: Option<gst_video::VideoOverlay>,
    host: Mutex<Option<Host>>,
    /// a picture can show: the session has a host under the window (else the video
    /// goes to a fakesink and only the sound plays)
    has_host: bool,
    watching: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Session").field("id", &self.id).finish()
    }
}

// libgstwayland: the context that hands waylandsink the app's wl_display
#[link(name = "gstwayland-1.0")]
unsafe extern "C" {
    fn gst_wl_display_handle_context_new(
        display: *mut std::ffi::c_void,
    ) -> *mut gst::ffi::GstContext;
}

fn uri_of(path: &Path) -> Result<String, String> {
    glib::filename_to_uri(path, None)
        .map(|u| u.to_string())
        .map_err(|e| e.to_string())
}

/// Make the host on the UI thread (it commits the window's surface): see [`Host::new`].
///
/// # Safety
/// `target`'s pointers are the live window's (winit's raw handles).
pub unsafe fn host_for(target: &Target) -> Result<Host, String> {
    // SAFETY: the caller's contract
    unsafe { Host::new(target.display, target.surface, target.at) }
}

/// `User-Agent` as souphttpsrc's `user-agent`, the rest (`Referer`) in its
/// `extra-headers`; a source that is not HTTP (a file, rtsp) is left alone.
pub fn http_headers(src: &gst::Element, headers: &[(String, String)]) {
    let mut extra = gst::Structure::builder("extra-headers");
    let mut any = false;
    for (name, value) in headers {
        if name.eq_ignore_ascii_case("user-agent") {
            if src.has_property("user-agent", Some(String::static_type())) {
                src.set_property("user-agent", value);
            }
        } else {
            extra = extra.field(name.as_str(), value);
            any = true;
        }
    }
    if any && src.has_property("extra-headers", Some(gst::Structure::static_type())) {
        src.set_property("extra-headers", extra.build());
    }
}

impl Session {
    /// Build the pipeline for `uri_or_path` (a file path or a URL) and start it. Blocks
    /// on GStreamer's registry the first time: call it on a worker.
    pub fn start(
        id: u64,
        source: &str,
        host: Option<Host>,
        opts: Options,
    ) -> Result<Session, String> {
        let t0 = Instant::now();
        gst::init().map_err(|e| e.to_string())?;
        let uri = if source.contains("://") {
            source.to_string()
        } else {
            let path = std::fs::canonicalize(source).map_err(|e| format!("{source}: {e}"))?;
            // a FIFO or a device named x.mkv: filesrc would wait on it forever
            if !std::fs::metadata(&path).is_ok_and(|m| m.is_file()) {
                return Err(format!("{source}: not a regular file"));
            }
            uri_of(&path)?
        };
        let pipeline = gst::ElementFactory::make("playbin3")
            .property("uri", &uri)
            .build()
            .map_err(|e| e.to_string())?;

        // what the site asked yt-dlp's requests to carry, on the HTTP source playbin3 makes
        if !opts.headers.is_empty() {
            let headers = opts.headers.clone();
            pipeline.connect("source-setup", false, move |args| {
                if let Some(src) = args.get(1).and_then(|v| v.get::<gst::Element>().ok()) {
                    http_headers(&src, &headers);
                }
                None
            });
        }

        // sound: the default sink, or none at all (tests, shots, measurements)
        if std::env::var("EWE_PLAYER_AUDIO").as_deref() == Ok("fake") {
            let fake = gst::ElementFactory::make("fakesink")
                .property("sync", true)
                .build()
                .map_err(|e| e.to_string())?;
            pipeline.set_property("audio-sink", &fake);
        }
        // speeds without the chipmunk voice
        if let Ok(tempo) = gst::ElementFactory::make("scaletempo").build() {
            pipeline.set_property("audio-filter", &tempo);
        }
        pipeline.set_property("volume", opts.volume.clamp(0.0, 10.0));
        pipeline.set_property("mute", opts.muted);

        // subtitles come to us as text; libewe draws them
        let text = gst_app::AppSink::builder()
            .caps(&gst::Caps::builder("text/x-raw").build())
            .sync(true)
            .build();
        text.set_callbacks(
            gst_app::AppSinkCallbacks::builder()
                .new_sample(move |s| {
                    let sample = s.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                    if let Some(b) = sample.buffer()
                        && let Ok(m) = b.map_readable()
                    {
                        let raw = String::from_utf8_lossy(m.as_slice())
                            .trim_end_matches('\0')
                            .to_string();
                        let start = b.pts().map(|t| t.seconds_f64()).unwrap_or(0.0);
                        let duration = b.duration().map(|d| d.seconds_f64()).unwrap_or(3.0);
                        say(
                            id,
                            Event::Cue {
                                text: raw,
                                start,
                                duration,
                            },
                        );
                    }
                    Ok(gst::FlowSuccess::Ok)
                })
                .build(),
        );
        pipeline.set_property("text-sink", &text);

        // the picture: waylandsink inside our host, or no video sink at all (audio only
        // in a window that has none, tests)
        let (video_sink, overlay) = match &host {
            Some(h) => {
                let vs = gst::ElementFactory::make("waylandsink")
                    .build()
                    .map_err(|e| e.to_string())?;
                let display = DISPLAY.load(Ordering::Relaxed) as usize;
                if display != 0 {
                    // SAFETY: the window's display outlives the session
                    let ctx = unsafe {
                        glib::translate::from_glib_full::<_, gst::Context>(
                            gst_wl_display_handle_context_new(display as *mut _),
                        )
                    };
                    vs.set_context(&ctx);
                }
                let overlay = vs
                    .dynamic_cast_ref::<gst_video::VideoOverlay>()
                    .ok_or("no VideoOverlay")?
                    .clone();
                // SAFETY: the host surface lives as long as the session (it is in it)
                unsafe { overlay.set_window_handle(h.surface_ptr()) };
                let r = opts.render;
                overlay
                    .set_render_rectangle(r.x, r.y, r.width.max(1), r.height.max(1))
                    .map_err(|e| e.to_string())?;
                (vs, Some(overlay))
            }
            None => {
                let fake = gst::ElementFactory::make("fakesink")
                    .property("sync", true)
                    .build()
                    .map_err(|e| e.to_string())?;
                (fake, None)
            }
        };
        pipeline.set_property("video-sink", &video_sink);
        let crop = gst::ElementFactory::make("videocrop").build().ok();
        if let (Some(c), true) = (&crop, overlay.is_some()) {
            pipeline.set_property("video-filter", c);
        }

        let watching = Arc::new(AtomicBool::new(true));
        let stop = Arc::new(AtomicBool::new(false));
        let (cmds, rx) = std::sync::mpsc::channel();
        spawn_control(&pipeline, rx);
        // the picture's own size: before the crop (videocrop's input), else at the sink
        let size_from = match (&crop, overlay.is_some()) {
            (Some(c), true) => c.clone(),
            _ => video_sink.clone(),
        };
        let first = First {
            start: opts.start,
            autoplay: opts.autoplay,
            cmds: cmds.clone(),
            size_from,
        };
        spawn_bus(
            id,
            &pipeline,
            &video_sink,
            t0,
            watching.clone(),
            stop.clone(),
            first,
        );
        let session = Session {
            id,
            cmds,
            pipeline,
            video_sink,
            crop,
            overlay,
            has_host: host.is_some(),
            host: Mutex::new(host),
            watching,
            stop,
        };
        // PAUSED first: the preroll shows the first frame and makes a resume seek possible;
        // the bus thread seeks there and starts playing when it is asked to
        session
            .pipeline
            .set_state(gst::State::Paused)
            .map_err(|e| e.to_string())?;
        Ok(session)
    }

    pub fn play(&self) {
        let _ = self.cmds.send(Cmd::Play);
    }

    pub fn pause(&self) {
        let _ = self.cmds.send(Cmd::Pause);
    }

    pub fn seek(&self, secs: f64, accurate: bool) {
        let _ = self.cmds.send(Cmd::Seek(secs.max(0.0), accurate));
    }

    pub fn set_rate(&self, rate: f64, at: f64) {
        let _ = self.cmds.send(Cmd::Rate(rate, at.max(0.0)));
    }

    pub fn set_volume(&self, volume: f64) {
        let _ = self.cmds.send(Cmd::Volume(volume));
    }

    pub fn set_muted(&self, muted: bool) {
        let _ = self.cmds.send(Cmd::Mute(muted));
    }

    /// Replace the selection (playbin3 `select-streams`: every kind at once).
    pub fn select(&self, ids: Vec<String>) {
        let _ = self.cmds.send(Cmd::Select(ids));
    }

    /// Whether the picture has somewhere to show (a host sub-surface under the window).
    pub fn has_host(&self) -> bool {
        self.has_host
    }

    /// Whether someone can see the bar: the position comes 4× a second then.
    pub fn set_watching(&self, watching: bool) {
        self.watching.store(watching, Ordering::Relaxed);
    }

    /// The stage moved or changed size (logical pixels in the window); `render` is the
    /// picture's rectangle inside it (fit: the whole box; waylandsink letterboxes).
    pub fn place(&self, at: Rect, render: Rect) {
        if let Ok(mut h) = self.host.lock()
            && let Some(h) = h.as_mut()
        {
            if h.at() != at {
                h.place(at);
            }
            if let Some(o) = &self.overlay {
                let _ = o.set_render_rectangle(
                    render.x,
                    render.y,
                    render.width.max(1),
                    render.height.max(1),
                );
                o.expose();
                // the sink's area moved inside the host: that applies with the host's
                // commit (a sub-surface's position is its parent's state)
                h.commit();
            }
        }
    }

    /// Show or hide the picture (an error page or the music view covers the stage).
    pub fn show(&self, shown: bool) {
        if let Ok(mut h) = self.host.lock()
            && let Some(h) = h.as_mut()
        {
            h.show(shown);
        }
    }

    /// Turn the picture: 0, 90, 180, 270 degrees clockwise.
    pub fn rotate(&self, degrees: u32) {
        let method = match degrees % 360 {
            90 => gst_video::VideoOrientationMethod::_90r,
            180 => gst_video::VideoOrientationMethod::_180,
            270 => gst_video::VideoOrientationMethod::_90l,
            _ => gst_video::VideoOrientationMethod::Identity,
        };
        if self.video_sink.has_property("rotate-method", None) {
            self.video_sink.set_property("rotate-method", method);
        }
    }

    /// Crop the picture (source pixels from each side; 0 = all of it).
    pub fn set_crop(&self, left: i32, right: i32, top: i32, bottom: i32) {
        if let Some(c) = &self.crop {
            for (name, v) in [
                ("left", left),
                ("right", right),
                ("top", top),
                ("bottom", bottom),
            ] {
                if c.property::<i32>(name) != v.max(0) {
                    c.set_property(name, v.max(0));
                }
            }
        }
    }

    /// Frames the video sink has shown (and dropped) so far.
    pub fn sink_stats(&self) -> (u64, u64) {
        sink_stats(&self.video_sink)
    }

    /// The decoders the pipeline picked (measurements, the log).
    pub fn decoders(&self) -> Vec<String> {
        decoders(&self.pipeline)
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // the host goes with the last command, after the pipeline is at NULL (a control
        // thread already gone has left it at NULL: the host is dropped with the error)
        let host = self
            .host
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
            .map(|h| Box::new(h) as Box<dyn Send>);
        let _ = self.cmds.send(Cmd::Stop(host));
    }
}

/// The window's raw `wl_display` (for waylandsink's context), set once by the app.
pub static DISPLAY: AtomicU64 = AtomicU64::new(0);

/// `EWE_PLAYER_BENCH=1`: the video sink's frame counts in the log once a tick
/// (scripts/player-measure.sh reads them; nothing reaches the UI).
fn bench() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("EWE_PLAYER_BENCH").is_some())
}

/// (rendered, dropped) of a video sink (GstBaseSink stats).
pub fn sink_stats(sink: &gst::Element) -> (u64, u64) {
    if !sink.has_property("stats", None) {
        return (0, 0);
    }
    let s = sink.property::<gst::Structure>("stats");
    (
        s.get::<u64>("rendered").unwrap_or(0),
        s.get::<u64>("dropped").unwrap_or(0),
    )
}

/// The negotiated picture at the sink: width, height (source pixels) and the pixel
/// aspect ratio.
fn video_size(sink: &gst::Element) -> Option<(i32, i32, f64)> {
    let caps = sink.static_pad("sink")?.current_caps()?;
    let s = caps.structure(0)?;
    let w = s.get::<i32>("width").ok()?;
    let h = s.get::<i32>("height").ok()?;
    let par = s
        .get::<gst::Fraction>("pixel-aspect-ratio")
        .map(|f| f.numer() as f64 / f.denom().max(1) as f64)
        .unwrap_or(1.0);
    Some((w, h, par))
}

fn decoders(pipeline: &gst::Element) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(bin) = pipeline.downcast_ref::<gst::Bin>() {
        for e in bin.iterate_recurse().into_iter().flatten() {
            if let Some(f) = e.factory()
                && f.metadata("klass").is_some_and(|k| k.contains("Decoder"))
            {
                out.push(f.name().to_string());
            }
        }
    }
    out
}

fn spawn_control(pipeline: &gst::Element, rx: std::sync::mpsc::Receiver<Cmd>) {
    let p = pipeline.clone();
    let _ = std::thread::Builder::new()
        .name("video-control".into())
        .spawn(move || control(&p, rx));
}

/// The control thread's loop: every command in order, seeks collapsed; at the end the
/// pipeline to NULL and only then the host (and whatever else `Stop` kept alive).
fn control(p: &gst::Element, rx: std::sync::mpsc::Receiver<Cmd>) {
    let mut keep: KeepAlive = None;
    'run: while let Ok(first) = rx.recv() {
        // collapse a run of seeks into the last one
        let mut cmd = first;
        loop {
            match rx.try_recv() {
                Ok(next @ Cmd::Seek(..)) if matches!(cmd, Cmd::Seek(..)) => cmd = next,
                Ok(next) => {
                    if let Cmd::Stop(k) = cmd {
                        keep = k;
                        break 'run;
                    }
                    apply(p, cmd);
                    cmd = next;
                }
                Err(_) => break,
            }
        }
        if let Cmd::Stop(k) = cmd {
            keep = k;
            break;
        }
        apply(p, cmd);
    }
    let _ = p.set_state(gst::State::Null);
    drop(keep);
}

/// Run one command (`Stop` is the loop's).
fn apply(p: &gst::Element, cmd: Cmd) {
    match cmd {
        Cmd::Play => {
            let _ = p.set_state(gst::State::Playing);
        }
        Cmd::Pause => {
            let _ = p.set_state(gst::State::Paused);
        }
        Cmd::Seek(secs, accurate) => {
            let flags = gst::SeekFlags::FLUSH
                | if accurate {
                    gst::SeekFlags::ACCURATE
                } else {
                    gst::SeekFlags::KEY_UNIT | gst::SeekFlags::SNAP_NEAREST
                };
            let _ = p.seek_simple(flags, gst::ClockTime::from_nseconds((secs * 1e9) as u64));
        }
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
        Cmd::Volume(v) => p.set_property("volume", v.clamp(0.0, 10.0)),
        Cmd::Mute(m) => p.set_property("mute", m),
        Cmd::Select(ids) => {
            let ids: Vec<&str> = ids.iter().map(String::as_str).collect();
            p.send_event(gst::event::SelectStreams::new(&ids));
        }
        Cmd::Stop(_) => {}
    }
}

/// The buffered ranges in seconds (adaptive streams, queue2); none for a local file.
fn buffered(p: &gst::Element) -> Vec<(f64, f64)> {
    let mut q = gst::query::Buffering::new(gst::Format::Time);
    if !p.query(&mut q) {
        return Vec::new();
    }
    q.ranges()
        .into_iter()
        .filter_map(|(a, b)| {
            let a = a.try_into().ok().and_then(|t: Option<gst::ClockTime>| t)?;
            let b = b.try_into().ok().and_then(|t: Option<gst::ClockTime>| t)?;
            Some((a.seconds_f64(), b.seconds_f64()))
        })
        .collect()
}

fn error_code(e: &glib::Error) -> u8 {
    if e.is::<gst::ResourceError>() {
        2
    } else if e.kind::<gst::StreamError>() == Some(gst::StreamError::Decode) {
        3
    } else {
        // a missing plugin (no decoder, no demuxer), a type nobody knows: "not supported"
        4
    }
}

fn stream_info(s: &gst::Stream) -> StreamInfo {
    let tags = s.tags();
    let get = |f: &dyn Fn(&gst::TagList) -> Option<String>| {
        tags.as_ref().and_then(f).filter(|v| !v.is_empty())
    };
    StreamInfo {
        id: s.stream_id().map(|i| i.to_string()).unwrap_or_default(),
        language: get(&|t| {
            t.get::<gst::tags::LanguageCode>()
                .map(|v| v.get().to_string())
        }),
        title: get(&|t| t.get::<gst::tags::Title>().map(|v| v.get().to_string())),
        codec: get(&|t| {
            t.get::<gst::tags::VideoCodec>()
                .map(|v| v.get().to_string())
                .or_else(|| {
                    t.get::<gst::tags::AudioCodec>()
                        .map(|v| v.get().to_string())
                })
                .or_else(|| t.get::<gst::tags::Codec>().map(|v| v.get().to_string()))
        }),
    }
}

/// What happens once the pipeline prerolled: the resume seek, then play (through the
/// control thread, so a pause asked meanwhile keeps its place in the queue).
struct First {
    start: f64,
    autoplay: bool,
    cmds: std::sync::mpsc::Sender<Cmd>,
    size_from: gst::Element,
}

fn spawn_bus(
    id: u64,
    pipeline: &gst::Element,
    video_sink: &gst::Element,
    t0: Instant,
    watching: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
    first: First,
) {
    let bus = pipeline.bus().expect("a pipeline has a bus");
    let p = pipeline.clone();
    let sink = video_sink.clone();
    let _ = std::thread::Builder::new()
        .name("video-bus".into())
        .spawn(move || {
            let mut ready = false;
            let mut playing = false;
            let mut said = Instant::now();
            let mut rendered = 0u64;
            let mut seeking = false;
            while !stop.load(Ordering::Relaxed) {
                let msg = bus.timed_pop(gst::ClockTime::from_mseconds(100));
                // the position on a clock of its own: QoS messages alone arrive more often
                // than any timeout (the spike's bar lagged 2 s until this)
                let every = if watching.load(Ordering::Relaxed) {
                    FAST
                } else {
                    SLOW
                };
                if playing && said.elapsed() >= every {
                    said = Instant::now();
                    if let Some(pos) = p.query_position::<gst::ClockTime>() {
                        say(id, Event::Position(pos.seconds_f64(), buffered(&p)));
                    }
                    // the first frame shown (the "no picture" check); nothing after
                    let (r, dropped) = sink_stats(&sink);
                    if rendered == 0 && r > 0 {
                        say(id, Event::Rendered(r));
                    }
                    rendered = r;
                    if bench() {
                        let pos = p
                            .query_position::<gst::ClockTime>()
                            .map(|t| t.seconds_f64())
                            .unwrap_or(0.0);
                        eprintln!("bench pos={pos:.2} rendered={r} dropped={dropped}");
                    }
                }
                let Some(msg) = msg else { continue };
                use gst::MessageView as V;
                match msg.view() {
                    V::AsyncDone(_) => {
                        if !ready {
                            ready = true;
                            say(
                                id,
                                Event::Ready {
                                    first_frame: t0.elapsed(),
                                    decoders: decoders(&p),
                                },
                            );
                            if let Some((width, height, par)) = video_size(&first.size_from) {
                                say(id, Event::VideoSize { width, height, par });
                            }
                            if let Some(d) = p.query_duration::<gst::ClockTime>() {
                                say(id, Event::Duration(d.seconds_f64()));
                            }
                            if first.start > 0.0 {
                                seeking = true;
                                let _ = first.cmds.send(Cmd::Seek(first.start, true));
                            } else if first.autoplay {
                                let _ = first.cmds.send(Cmd::Play);
                            }
                        } else {
                            if seeking {
                                seeking = false;
                                if first.autoplay {
                                    let _ = first.cmds.send(Cmd::Play);
                                }
                            }
                            if let Some(pos) = p.query_position::<gst::ClockTime>() {
                                say(id, Event::Seeked(pos.seconds_f64()));
                            }
                        }
                    }
                    V::DurationChanged(_) => {
                        if let Some(d) = p.query_duration::<gst::ClockTime>() {
                            say(id, Event::Duration(d.seconds_f64()));
                        }
                    }
                    V::StateChanged(s) if msg.src() == Some(p.upcast_ref::<gst::Object>()) => {
                        let now = s.current() == gst::State::Playing;
                        if now != playing {
                            playing = now;
                            say(id, Event::Playing(playing));
                            if let Some(pos) = p.query_position::<gst::ClockTime>() {
                                say(id, Event::Position(pos.seconds_f64(), buffered(&p)));
                            }
                        }
                    }
                    V::Buffering(b) => say(id, Event::Waiting(b.percent() < 100)),
                    V::StreamCollection(c) => {
                        let (mut video, mut audio, mut text) = (Vec::new(), Vec::new(), Vec::new());
                        for s in c.stream_collection().iter() {
                            let info = stream_info(&s);
                            let t = s.stream_type();
                            if t.contains(gst::StreamType::VIDEO) {
                                video.push(info);
                            } else if t.contains(gst::StreamType::AUDIO) {
                                audio.push(info);
                            } else if t.contains(gst::StreamType::TEXT) {
                                text.push(info);
                            }
                        }
                        say(id, Event::Streams { video, audio, text });
                    }
                    V::StreamsSelected(m) => {
                        let ids = m
                            .streams()
                            .into_iter()
                            .map(|s| s.stream_id().map(|i| i.to_string()).unwrap_or_default());
                        say(id, Event::Selected(ids.collect()));
                    }
                    V::Eos(_) => say(id, Event::Ended),
                    V::Error(e) => {
                        let err = e.error();
                        say(
                            id,
                            Event::Error {
                                message: format!(
                                    "{err}{}",
                                    e.debug().map(|d| format!(" ({d})")).unwrap_or_default()
                                ),
                                code: error_code(&err),
                            },
                        );
                    }
                    _ => {}
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records the pipeline's state at the moment it is dropped.
    struct Witness {
        pipeline: gst::Element,
        seen: Arc<Mutex<Option<gst::State>>>,
    }

    impl Drop for Witness {
        fn drop(&mut self) {
            *self.seen.lock().unwrap() = Some(self.pipeline.current_state());
        }
    }

    #[test]
    fn a_fifo_named_like_a_video_is_refused_not_waited_on() {
        let dir = tempfile::tempdir().unwrap();
        let fifo = dir.path().join("Film.mkv");
        let ok = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .is_ok_and(|s| s.success());
        if !ok {
            return; // no mkfifo here
        }
        let opts = Options {
            volume: 1.0,
            muted: true,
            start: 0.0,
            autoplay: false,
            render: Rect::default(),
            headers: Vec::new(),
        };
        // GStreamer first: in a fresh HOME its first init scans every plugin into a new
        // registry, seconds on a busy machine — the clock is for the FIFO, not for that
        gst::init().unwrap();
        let t = Instant::now();
        let r = Session::start(1, fifo.to_str().unwrap(), None, opts);
        assert!(r.is_err_and(|e| e.contains("not a regular file")));
        assert!(t.elapsed() < Duration::from_secs(5));
    }

    #[test]
    fn the_host_goes_only_after_the_pipeline_is_at_null() {
        gst::init().unwrap();
        let p = gst::parse_launch("videotestsrc is-live=true ! fakesink sync=true").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let seen = Arc::new(Mutex::new(None));
        let witness = Witness {
            pipeline: p.clone(),
            seen: seen.clone(),
        };
        let control = {
            let p = p.clone();
            std::thread::spawn(move || control(&p, rx))
        };
        tx.send(Cmd::Play).unwrap();
        // commands queued behind each other, the end last (Session::drop's order)
        tx.send(Cmd::Seek(0.5, false)).unwrap();
        tx.send(Cmd::Seek(0.2, false)).unwrap();
        tx.send(Cmd::Stop(Some(Box::new(witness)))).unwrap();
        control.join().unwrap();
        assert_eq!(*seen.lock().unwrap(), Some(gst::State::Null));
    }
}
