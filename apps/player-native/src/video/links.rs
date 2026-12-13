//! Web links in the video player — 0.8.1's `VideoPlayer.tsx` "links" and "a stream that
//! never starts", on GStreamer:
//!
//! - **When a link becomes current** it is resolved ([`Player::open_link`]): the answer
//!   kept from the last hour ([`LINK_TTL`]), a link that names media plays as it is, else
//!   the core's `links::resolve` runs on a worker (curl, then `yt-dlp -J`, then `pick()`:
//!   HLS master → progressive ≤ 1080 → muxed HLS → DASH; split video + audio = unplayable,
//!   DRM = locked) while the stage says "Getting the video…". Never before: a queue of
//!   fifty links asks nothing until each one plays.
//! - **The answer** ([`Player::use_link`]): a playlist page becomes queue entries in its
//!   place; a page with no video, DRM, no yt-dlp or a failed ask is the error page
//!   ([`Player::failure`], `decode_failure_message`); a stream plays in the session, and
//!   its title, thumbnail and length go into the queue and MPRIS.
//! - **One fresh ask** ([`Player::ask_again_once`]): a stream yt-dlp found that fails is
//!   asked for again once while it is current (googlevideo URLs expire after ~6 h).
//! - **The stall watchdog** ([`STALL`], 0.8.1's `STALL_MS`): a link that has loaded
//!   nothing after 20 s (no error ever comes: one YouTube start in nine) is treated as a
//!   broken load — asked again once, then "The connection broke while it was loading."
//!   GStreamer's HTTP source gives up by itself after 15 s; that counts as the same
//!   broken connection ([`Player::link_error_code`]).
//! - **Try again** forgets the answer and asks afresh; **Open in ewe Browser** runs
//!   `ewe-web` (decision 88), else `ewe-browser`, else `xdg-open`; **Open in mpv** (only
//!   when mpv is on PATH) hands mpv the page and pauses here.
//!
//! Every answer carries the number of its ask: an ask that Try again or the fresh ask
//! replaced is dropped when it lands, and an answer for a link no longer current only
//! fills the cache.

use std::collections::HashMap;

use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use ewe::Element;
use ewe::iced::widget::canvas::{Path, Stroke, path::Arc};
use ewe::iced::widget::{column, container, text};
use ewe::iced::{Alignment, Length, Padding, Radians, Task, font};
use ewe::motion::{self, WhenReduced};
use ewe::theme::{Theme, color};
use ewe_player_core::links::{self, ResolvedLink};
use ewe_player_core::media::{self, MediaItem};

use super::view::{px, weight};
use super::{after, m};
use crate::app::{Message, Player};
use crate::style;

/// How long an answer is trusted before yt-dlp is asked again (`LINK_TTL_MS`).
pub use ewe_player_core::links::LINK_TTL;

/// A link that has loaded nothing in this long is given up on: asked again once, then
/// the error page (`STALL_MS`).
pub const STALL: Duration = Duration::from_secs(20);

/// What the links ask of the video view.
#[derive(Debug, Clone)]
pub enum Msg {
    /// The worker's answer for a link: the ask's number, the link, what it is.
    Resolved(u64, String, Box<ResolvedLink>),
    /// [`STALL`] after a link's session started (the watch's number).
    Stall(u64),
    /// mpv took the video (it pauses here), or could not start.
    InMpv(Result<(), String>),
}

#[derive(Debug, Clone)]
struct Cached {
    link: ResolvedLink,
    at: Instant,
}

/// The links' own state, in [`super::Video`].
#[derive(Debug, Default)]
pub struct Links {
    /// answers that were not failures, by link (`linkCache`)
    cache: HashMap<String, Cached>,
    /// the asks out, by link: the number of the one whose answer counts
    asking: HashMap<String, u64>,
    seq: u64,
    /// the link whose stream was already asked for again (`retriedFor`)
    retried_for: Option<String>,
    /// the stall watch's number (a newer item or a newer start outdates a watch)
    stall: u64,
}

impl Links {
    /// The answer kept for `url`, while it is younger than [`LINK_TTL`].
    pub fn cached(&self, url: &str, now: Instant) -> Option<&ResolvedLink> {
        self.cache
            .get(url)
            .filter(|c| now.saturating_duration_since(c.at) < LINK_TTL)
            .map(|c| &c.link)
    }

    /// The number of the ask out for `url` (tests feed its answer back with it).
    pub fn asking(&self, url: &str) -> Option<u64> {
        self.asking.get(url).copied()
    }

    /// The link whose stream was already asked for again, if any.
    pub fn retried_for(&self) -> Option<&str> {
        self.retried_for.as_deref()
    }

    /// The stall watch running now (tests send its [`Msg::Stall`]).
    pub fn stall_watch(&self) -> u64 {
        self.stall
    }

    /// Ask afresh next time: the answer and any ask out are dropped.
    fn forget(&mut self, url: &str) {
        self.cache.remove(url);
        self.asking.remove(url);
    }

    fn keep(&mut self, url: String, link: ResolvedLink, at: Instant) {
        self.cache.insert(url, Cached { link, at });
    }

    /// An item became current: the one fresh ask belongs to the link it was for, and a
    /// stall watch of the item before is over.
    pub(super) fn current(&mut self, path: &str) {
        if self.retried_for.as_deref() != Some(path) {
            self.retried_for = None;
        }
        self.stall += 1;
    }
}

/// What the worker does for a link (curl, yt-dlp; blocks for up to a minute).
pub fn ask(url: &str) -> ResolvedLink {
    links::resolve(url)
}

/// The route of a link that names media (`.m3u8` → hls, `.mpd` → dash, else a file).
fn direct_route(url: &str) -> &'static str {
    links::direct_route(url).unwrap_or("file")
}

impl Player {
    /// The current item is a link: what plays for it (0.8.1's `resolve`).
    pub(super) fn open_link(&mut self, url: String) -> Task<Message> {
        // "Getting the video…" is for this link only (0.8.1 kept the last link's up while
        // a cached or a media link played)
        self.video.resolving = None;
        if let Some(r) = self.video.links.cached(&url, Instant::now()).cloned() {
            return self.use_link(url, r);
        }
        self.video.link = None;
        if links::is_direct_media_url(&url) {
            let r = links::direct_link(&url, direct_route(&url));
            return self.use_link(url, r);
        }
        self.video.resolving = Some(url.clone());
        // an ask for it is already out (it was current before, or the window's handles
        // came after the launch): its answer will do
        if self.video.links.asking.contains_key(&url) {
            return Task::none();
        }
        self.video.links.seq += 1;
        let seq = self.video.links.seq;
        self.video.links.asking.insert(url.clone(), seq);
        ewe::desktop::blocking(move || {
            let r = ask(&url);
            (url, r)
        })
        .map(move |(url, r)| m(super::Msg::Link(Msg::Resolved(seq, url, Box::new(r)))))
    }

    /// What a link turned out to be (0.8.1's `useLink`): a playlist's entries take its
    /// place in the queue; else it is the current link — its title, picture and length
    /// go into the queue and MPRIS, and a stream starts.
    pub fn use_link(&mut self, url: String, r: ResolvedLink) -> Task<Message> {
        if r.kind == "playlist" && !r.entries.is_empty() {
            return self.expand_link(&url, &r);
        }
        self.video.link = Some((url.clone(), r.clone()));
        for it in self.video.queue.iter_mut().filter(|i| i.path == url) {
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
        if r.kind != "direct" && r.kind != "stream" {
            return Task::none();
        }
        let start = self.start_session(&r.url, 0.0);
        Task::batch([start, self.watch_stall()])
    }

    /// A link that was a playlist: its entries take its place (0.8.1's `expandItem`).
    fn expand_link(&mut self, url: &str, r: &ResolvedLink) -> Task<Message> {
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
        self.load_current()
    }

    /// Try again (0.8.1's `retry`): the error goes, a link is asked for afresh (and may be
    /// asked again once more), a file starts over.
    pub(super) fn retry_link(&mut self) -> Task<Message> {
        self.video.error = None;
        self.video.links.retried_for = None;
        if let Some(it) = self.item().filter(|i| i.remote) {
            let url = it.path.clone();
            self.video.links.forget(&url);
            self.video.link = None;
        }
        self.load_current()
    }

    /// A stream yt-dlp found failed (or stalled): ask for it again, once while it is
    /// current — its address may have expired. `None` when that was done already, or the
    /// link is not such a stream (a media link, a file).
    pub(super) fn ask_again_once(&mut self) -> Option<Task<Message>> {
        let it = self.item().filter(|i| i.remote)?.path.clone();
        let (path, r) = self.video.link.as_ref()?;
        if *path != it || r.kind != "stream" || self.video.links.retried_for() == Some(&it) {
            return None;
        }
        self.video.links.retried_for = Some(it.clone());
        self.video.links.forget(&it);
        self.video.link = None;
        Some(self.load_current())
    }

    /// The link's session started: if nothing has loaded in [`STALL`], it never will.
    fn watch_stall(&mut self) -> Task<Message> {
        self.video.links.stall += 1;
        after(STALL, super::Msg::Link(Msg::Stall(self.video.links.stall)))
    }

    /// Something of the link came in: the pipeline prerolled, a frame was shown, the
    /// clock moved (HTMLMediaElement's `readyState > 0`).
    fn loaded_anything(&self) -> bool {
        let v = &self.video;
        v.ready || v.rendered > 0 || v.time > 0.0
    }

    /// The code an error of the session counts as. A link whose source gave up before
    /// anything loaded (souphttpsrc's own 15 s timeout, a refused connection, nothing to
    /// typefind) is the connection that broke — what 0.8.1's watchdog said of a server
    /// that never answered (WebKit's loader never gave up by itself).
    pub fn link_error_code(&self, code: u8, message: &str) -> u8 {
        let remote = self.item().is_some_and(|i| i.remote);
        if remote && !self.loaded_anything() && source_gave_up(message) {
            2
        } else {
            code
        }
    }

    pub(super) fn update_link(&mut self, msg: Msg) -> Task<Message> {
        match msg {
            Msg::Resolved(seq, url, r) => {
                // Try again or the fresh ask replaced this one
                if self.video.links.asking.get(&url) != Some(&seq) {
                    return Task::none();
                }
                self.video.links.asking.remove(&url);
                if self.video.resolving.as_deref() == Some(url.as_str()) {
                    self.video.resolving = None;
                }
                if r.kind != "failed" {
                    self.video
                        .links
                        .keep(url.clone(), (*r).clone(), Instant::now());
                }
                if self.item().map(|i| i.path.as_str()) != Some(url.as_str()) {
                    return Task::none();
                }
                self.use_link(url, *r)
            }
            Msg::Stall(watch) => {
                if watch != self.video.links.stall {
                    return Task::none();
                }
                let remote = self.item().is_some_and(|i| i.remote);
                if !remote
                    || self.loaded_anything()
                    || self.video.explaining
                    || self.failure().is_some()
                {
                    return Task::none();
                }
                if let Some(t) = self.ask_again_once() {
                    return t;
                }
                // stop loading (0.8.1 emptied the element), then say why
                self.video.session = None;
                self.video.sid = 0;
                self.explain(None, Some(2))
            }
            Msg::InMpv(Ok(())) => {
                if let Some(s) = &self.video.session {
                    s.pause();
                }
                Task::none()
            }
            Msg::InMpv(Err(e)) => {
                self.toast_danger(format!("Could not open mpv: {e}"));
                Task::none()
            }
        }
    }

    /// "Open in ewe Browser": the page in ewe Web, ewe Browser or the default browser.
    pub(super) fn open_link_in_browser(&self, url: String) -> Task<Message> {
        ewe::desktop::blocking(move || open_in_browser(&url)).map(|r| match r {
            Ok(()) => Message::Nothing,
            Err(e) => Message::ToastDanger(format!("Could not open ewe Browser: {e}")),
        })
    }

    /// "Open in mpv": mpv finds the video on the page with the same yt-dlp; this one
    /// pauses once mpv is up.
    pub(super) fn open_link_in_mpv(&self, target: String) -> Task<Message> {
        ewe::desktop::blocking(move || links::open_in_mpv(&target))
            .map(|r| m(super::Msg::Link(Msg::InMpv(r))))
    }
}

/// A GStreamer error from the source side of playbin3 (`urisourcebin`: the HTTP source,
/// its typefind, the adaptive demuxers' downloads), by the element path in its message.
pub fn source_gave_up(message: &str) -> bool {
    message.contains("GstURISourceBin")
}

/// `.vp-getting`: while the core finds the video behind a link — the ring, "Getting the
/// video…" and the site, white over the black stage, in its middle.
pub fn getting(url: &str) -> Element<'static, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let words = column![
        ring(),
        // `.vp-getting strong`: the column's gap and a margin of its own above it
        container(
            text("Getting the video…")
                .size(s.font_lg)
                .line_height(px(s.line_md))
                .font(weight(font::Weight::Medium)),
        )
        .padding(Padding {
            top: s.space_s,
            ..Padding::ZERO
        }),
        text(links::link_host(url))
            .size(s.font_s)
            .line_height(px(s.line_md))
            .class(style::ink(style::fade(tk.color.neutral_0, 0.7))),
    ]
    .spacing(s.space_s)
    .align_x(Alignment::Center);
    container(words)
        .center(Length::Fill)
        .class(ewe::theme::Container::custom(|t: &Theme| {
            container::Style {
                text_color: Some(color(t.tokens().color.neutral_0)),
                ..Default::default()
            }
        }))
        .into()
}

/// `.vp-getting-spin`: a `control-xl` ring, its track `neutral-0` at 25 %, a quarter of it
/// in `accent` (the CSS `border-top`), one turn per four `dur-slow` (three times slower
/// under Reduce motion, as libewe's spinner). 0.8.1's `.vp-spinner` (waiting, explaining)
/// is the same ring.
pub fn ring() -> Element<'static, Message> {
    let tk = ewe::theme::tokens();
    let period = motion::loop_period(tk.motion.slow() * 4, WhenReduced::Slower);
    motion::looping(period, |frame, th: &Theme, phase| {
        let t = th.tokens();
        let width = t.shape.border_2;
        let center = frame.center();
        let radius = (frame.width().min(frame.height()) - width) / 2.0;
        frame.stroke(
            &Path::circle(center, radius),
            Stroke::default()
                .with_width(width)
                .with_color(style::mix(t.color.neutral_0, 0.25)),
        );
        // at rest the top quarter, -135° … -45°
        let start = -std::f32::consts::PI * 0.75 + phase * std::f32::consts::TAU;
        let arc = Path::new(|b| {
            b.arc(Arc {
                center,
                radius,
                start_angle: Radians(start),
                end_angle: Radians(start + std::f32::consts::FRAC_PI_2),
            });
        });
        frame.stroke(
            &arc,
            Stroke::default()
                .with_width(width)
                .with_color(color(t.color.accent)),
        );
    })
    .square(tk.size.control_xl)
    .into()
}

/// The browser for "Open in ewe Browser": `ewe-web` (ewe's browser since decision 88),
/// else `ewe-browser` (the Electron one), else `xdg-open`.
pub fn browser_command(find: impl Fn(&str) -> Option<std::path::PathBuf>) -> std::path::PathBuf {
    ["ewe-web", "ewe-browser"]
        .iter()
        .find_map(|name| find(name))
        .unwrap_or_else(|| "xdg-open".into())
}

/// The page in the browser, detached (its exit is reaped on a thread).
pub fn open_in_browser(url: &str) -> Result<(), String> {
    if !links::is_web(url) {
        return Err("not a web address".into());
    }
    let program = browser_command(ewe_player_core::support::find_on_path);
    spawn_detached(&program, url)
}

fn spawn_detached(program: &std::path::Path, arg: &str) -> Result<(), String> {
    let mut child = Command::new(program)
        .arg(arg)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{}: {e}", program.display()))?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stream(url: &str) -> ResolvedLink {
        ResolvedLink {
            kind: "stream".into(),
            url: url.into(),
            route: Some("hls".into()),
            ..Default::default()
        }
    }

    #[test]
    fn an_answer_is_kept_for_an_hour() {
        let mut l = Links::default();
        let t0 = Instant::now();
        l.keep("https://a/watch".into(), stream("https://cdn/x.m3u8"), t0);
        assert!(l.cached("https://a/watch", t0).is_some());
        assert!(
            l.cached("https://a/watch", t0 + LINK_TTL - Duration::from_secs(1))
                .is_some()
        );
        assert!(l.cached("https://a/watch", t0 + LINK_TTL).is_none());
        assert!(l.cached("https://b/watch", t0).is_none());
        l.forget("https://a/watch");
        assert!(l.cached("https://a/watch", t0).is_none());
    }

    #[test]
    fn the_fresh_ask_belongs_to_its_link() {
        let mut l = Links {
            retried_for: Some("https://a/watch".into()),
            ..Default::default()
        };
        let watch = l.stall;
        l.current("https://a/watch");
        assert_eq!(l.retried_for(), Some("https://a/watch"));
        assert_ne!(l.stall, watch, "a new start outdates the watch");
        l.current("/v/b.mp4");
        assert_eq!(l.retried_for(), None);
    }

    #[test]
    fn the_browser_is_ewe_web_then_ewe_browser_then_xdg_open() {
        let has = |names: &'static [&'static str]| {
            move |n: &str| names.contains(&n).then(|| format!("/usr/bin/{n}").into())
        };
        assert_eq!(
            browser_command(has(&["ewe-web", "ewe-browser"])),
            std::path::PathBuf::from("/usr/bin/ewe-web")
        );
        assert_eq!(
            browser_command(has(&["ewe-browser"])),
            std::path::PathBuf::from("/usr/bin/ewe-browser")
        );
        assert_eq!(
            browser_command(has(&[])),
            std::path::PathBuf::from("xdg-open")
        );
        assert!(open_in_browser("file:///home/me/a.mp4").is_err());
    }
}
