//! Files, folders, `.m3u` lists and links dropped on the window from another app — 0.8.1's
//! `onDragDropEvent` (Tauri's uri-list drops: a link out of a browser arrives as a "path"
//! that is a URL) and its `onTextDrop` (a link dropped as text): "Drop to play" while a
//! drag hovers, and the drop opens what it carries as a new queue (`openTargets(…, false)`).
//!
//! libewe has this (`ewe::transfer`), but its worker learns a window only from libewe's
//! own runtime (`transfer::attach` is crate-private), and the Player runs an app-side copy
//! of that runtime for its transparent window (libewe ask 1). So this is the same
//! arrangement, small and app-side: one thread with its own event queue on the app's
//! `wl_display` (taken from the window's raw handle, like the video host), its own seat
//! binding and `wl_data_device`. It only takes drops — no drags out, no clipboard (iced's
//! text clipboard keeps its own device, untouched). A drop is read on that thread with a
//! deadline, never on the UI thread; a drag that offers neither `text/uri-list` nor text
//! is refused. The day the Player runs on `ewe::app::run`, `transfer::drops()` replaces it.

use std::collections::HashMap;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, Instant};

use ewe::iced::Subscription;
use ewe::iced::futures::SinkExt;
use ewe::transfer::formats;
use tokio::sync::mpsc;
use wayland_client::backend::ObjectId;
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::wl_data_device_manager::DndAction;
use wayland_client::protocol::{
    wl_data_device, wl_data_device_manager, wl_data_offer, wl_registry, wl_seat,
};
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle, event_created_child};

/// What the window hears about a drag.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// a drag the player takes is over the window (true), or left it (false)
    Hover(bool),
    /// it was dropped: local paths (files, folders, lists) and links
    Dropped {
        paths: Vec<String>,
        urls: Vec<String>,
    },
}

/// How long a source gets to hand over what it dropped.
const READ_TIMEOUT: Duration = Duration::from_secs(10);
/// The most a drop may carry (a list of paths or a link, not the files).
const MAX_READ: usize = 4 * 1024 * 1024;

static STARTED: AtomicBool = AtomicBool::new(false);
#[allow(clippy::type_complexity)]
static CHANNEL: LazyLock<(
    mpsc::UnboundedSender<Event>,
    Mutex<Option<mpsc::UnboundedReceiver<Event>>>,
)> = LazyLock::new(|| {
    let (tx, rx) = mpsc::unbounded_channel();
    (tx, Mutex::new(Some(rx)))
});

/// Start listening for drops on the app's Wayland connection (once; the window's raw
/// `wl_display`, from `Message::Handles`).
pub fn attach(display: usize) {
    if display == 0 || STARTED.swap(true, Ordering::SeqCst) {
        return;
    }
    let tx = CHANNEL.0.clone();
    let spawned = std::thread::Builder::new()
        .name("ewe-player-drops".into())
        .spawn(move || {
            if let Err(e) = run(display, tx) {
                eprintln!("ewe-player: no drops from other apps: {e}");
            }
        });
    if spawned.is_err() {
        STARTED.store(false, Ordering::SeqCst);
    }
}

/// The drops, for the app's subscription.
pub fn subscription() -> Subscription<Event> {
    Subscription::run(stream)
}

fn stream() -> impl ewe::iced::futures::Stream<Item = Event> {
    ewe::iced::stream::channel(
        8,
        async |mut out: ewe::iced::futures::channel::mpsc::Sender<Event>| {
            let rx = CHANNEL.1.lock().ok().and_then(|mut g| g.take());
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

/// The types we read, best first: files and links as a list, then text (a link, or
/// paths one per line).
const WANTED: &[&str] = &[
    formats::URI_LIST,
    formats::TEXT_UTF8,
    formats::TEXT_PLAIN,
    formats::UTF8_STRING,
];

/// The type to ask a drag for, if it offers one we read.
pub fn pick(offered: &[String]) -> Option<&'static str> {
    WANTED
        .iter()
        .find(|w| offered.iter().any(|m| m == *w))
        .copied()
}

/// What a drop carries, read by its type: `file:` URIs and absolute paths are paths,
/// `http(s)` / `rtsp` / `rtmp` links are links (0.8.1: Tauri's uri-list paths, and
/// `linksInText` for text); anything else is dropped.
pub fn parse(mime: &str, bytes: &[u8]) -> (Vec<String>, Vec<String>) {
    let text = String::from_utf8_lossy(bytes);
    let mut paths: Vec<String> = Vec::new();
    let mut urls: Vec<String> = Vec::new();
    for line in text.split(['\n', '\r', '\0']) {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') {
            continue;
        }
        if ewe_player_core::media::is_remote_url(l) {
            if !urls.iter().any(|u| u == l) {
                urls.push(l.to_string());
            }
            continue;
        }
        let path = if l.starts_with("file:") {
            formats::file_uri_to_path(l)
        } else if mime != formats::URI_LIST && l.starts_with('/') {
            Some(std::path::PathBuf::from(l))
        } else {
            None
        };
        if let Some(p) = path {
            let p = p.to_string_lossy().into_owned();
            if !paths.contains(&p) {
                paths.push(p);
            }
        }
    }
    (paths, urls)
}

/// What an offer said it carries (its `offer` events come right after `data_offer`).
struct Offer {
    mimes: Vec<String>,
}

struct State {
    conn: Connection,
    tx: mpsc::UnboundedSender<Event>,
    /// offers announced, by id, until they are entered, dropped or left
    offers: HashMap<ObjectId, Offer>,
    /// the drag over the window: its offer and the type asked for
    over: Option<(wl_data_offer::WlDataOffer, Option<&'static str>)>,
    version: u32,
}

impl State {
    fn forget(&mut self, offer: &wl_data_offer::WlDataOffer) {
        self.offers.remove(&offer.id());
        offer.destroy();
    }

    fn take_drop(&mut self) {
        let Some((offer, mime)) = self.over.take() else {
            return;
        };
        let _ = self.tx.send(Event::Hover(false));
        let Some(mime) = mime else {
            self.forget(&offer);
            return;
        };
        let read = read_offer(&self.conn, &offer, mime);
        if crate::video::debug() {
            let got = read
                .as_ref()
                .map(|b| String::from_utf8_lossy(b).into_owned());
            eprintln!("ewe-player: a drop as {mime}: {got:?}");
        }
        if self.version >= 3 {
            offer.finish();
        }
        self.forget(&offer);
        match read {
            Ok(bytes) => {
                let (paths, urls) = parse(mime, &bytes);
                if !paths.is_empty() || !urls.is_empty() {
                    let _ = self.tx.send(Event::Dropped { paths, urls });
                }
            }
            Err(e) => eprintln!("ewe-player: could not read a drop: {e}"),
        }
    }
}

/// Ask the source for `mime` and read it to the end, with a deadline.
fn read_offer(
    conn: &Connection,
    offer: &wl_data_offer::WlDataOffer,
    mime: &str,
) -> Result<Vec<u8>, String> {
    let (mut reader, writer) = std::io::pipe().map_err(|e| e.to_string())?;
    offer.receive(mime.to_string(), std::os::fd::AsFd::as_fd(&writer));
    drop(writer);
    conn.flush().map_err(|e| e.to_string())?;
    rustix::fs::fcntl_setfl(&reader, rustix::fs::OFlags::NONBLOCK).map_err(|e| e.to_string())?;
    let deadline = Instant::now() + READ_TIMEOUT;
    let mut out = Vec::new();
    let mut buf = [0u8; 16 * 1024];
    loop {
        match reader.read(&mut buf) {
            Ok(0) => return Ok(out),
            Ok(n) => {
                out.extend_from_slice(&buf[..n]);
                if out.len() > MAX_READ {
                    return Err("the drop is too large".into());
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() > deadline {
                    return Err("the source did not answer".into());
                }
                std::thread::sleep(Duration::from_millis(5)); // ewe-lint: allow
            }
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e.to_string()),
        }
    }
}

fn run(display: usize, tx: mpsc::UnboundedSender<Event>) -> Result<(), String> {
    use wayland_client::backend::Backend;
    // SAFETY: `display` is the live `wl_display` winit opened for the window (its raw
    // handle); winit keeps it open for the life of the process.
    let backend = unsafe { Backend::from_foreign_display(display as *mut _) };
    let conn = Connection::from_backend(backend);
    let (globals, mut queue) = registry_queue_init::<State>(&conn).map_err(|e| e.to_string())?;
    let qh = queue.handle();
    let seat: wl_seat::WlSeat = globals
        .bind(&qh, 1..=1, ())
        .map_err(|e| format!("no seat: {e}"))?;
    let manager: wl_data_device_manager::WlDataDeviceManager = globals
        .bind(&qh, 1..=3, ())
        .map_err(|e| format!("no data device manager: {e}"))?;
    let version = manager.version();
    let _device = manager.get_data_device(&seat, &qh, ());
    if crate::video::debug() {
        eprintln!("ewe-player: listening for drops (wl_data_device_manager v{version})");
    }
    let mut state = State {
        conn: conn.clone(),
        tx,
        offers: HashMap::new(),
        over: None,
        version,
    };
    loop {
        queue
            .blocking_dispatch(&mut state)
            .map_err(|e| e.to_string())?;
        if state.tx.is_closed() {
            return Ok(());
        }
    }
}

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &wl_registry::WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_seat::WlSeat,
        _: wl_seat::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_data_device_manager::WlDataDeviceManager, ()> for State {
    fn event(
        _: &mut Self,
        _: &wl_data_device_manager::WlDataDeviceManager,
        _: wl_data_device_manager::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<wl_data_offer::WlDataOffer, ()> for State {
    fn event(
        state: &mut Self,
        offer: &wl_data_offer::WlDataOffer,
        event: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event
            && let Some(o) = state.offers.get_mut(&offer.id())
        {
            o.mimes.push(mime_type);
        }
    }
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for State {
    fn event(
        state: &mut Self,
        _: &wl_data_device::WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::DataOffer { id } => {
                state.offers.insert(id.id(), Offer { mimes: Vec::new() });
            }
            wl_data_device::Event::Enter { serial, id, .. } => {
                if let Some((old, _)) = state.over.take() {
                    state.forget(&old);
                }
                let Some(offer) = id else {
                    return;
                };
                let offered = state.offers.get(&offer.id()).map(|o| o.mimes.clone());
                let mime = offered.as_deref().and_then(pick);
                if crate::video::debug() {
                    eprintln!("ewe-player: a drag entered, offering {offered:?}: taking {mime:?}");
                }
                offer.accept(serial, mime.map(str::to_string));
                if state.version >= 3 {
                    if mime.is_some() {
                        offer.set_actions(DndAction::Copy, DndAction::Copy);
                    } else {
                        offer.set_actions(DndAction::empty(), DndAction::empty());
                    }
                }
                if mime.is_some() {
                    let _ = state.tx.send(Event::Hover(true));
                }
                state.over = Some((offer, mime));
            }
            wl_data_device::Event::Leave => {
                if crate::video::debug() {
                    eprintln!("ewe-player: the drag left");
                }
                if let Some((offer, mime)) = state.over.take() {
                    state.forget(&offer);
                    if mime.is_some() {
                        let _ = state.tx.send(Event::Hover(false));
                    }
                }
            }
            wl_data_device::Event::Drop => state.take_drop(),
            // the clipboard is iced's: let its offers go at once
            wl_data_device::Event::Selection { id: Some(offer) } => state.forget(&offer),
            _ => {}
        }
    }

    event_created_child!(State, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uri_list_gives_paths_and_links_text_gives_links_and_paths() {
        let list = b"# from ewe Files\r\nfile:///v/Sunrise%20Timelapse.mp4\r\nfile:///v/Clips\r\nhttps://www.youtube.com/watch?v=aqz-KE-bpKQ\r\nfile:///v/Sunrise%20Timelapse.mp4\r\nsmb://nas/film.mkv\r\n";
        let (paths, urls) = parse(formats::URI_LIST, list);
        assert_eq!(paths, vec!["/v/Sunrise Timelapse.mp4", "/v/Clips"]);
        assert_eq!(urls, vec!["https://www.youtube.com/watch?v=aqz-KE-bpKQ"]);
        // a link dragged as text; a sentence is nothing; paths one per line are paths
        let (p, u) = parse(formats::TEXT_UTF8, b"https://example.org/a.mp4\n");
        assert!(p.is_empty());
        assert_eq!(u, vec!["https://example.org/a.mp4"]);
        assert_eq!(
            parse(formats::TEXT_PLAIN, b"have a look at this"),
            (Vec::new(), Vec::new())
        );
        let (p, _) = parse(formats::TEXT_PLAIN, b"/v/a.mkv\n/v/b.mkv\n");
        assert_eq!(p, vec!["/v/a.mkv", "/v/b.mkv"]);
        // a bare path in a uri-list is not a URI
        assert_eq!(
            parse(formats::URI_LIST, b"/v/a.mkv\r\n"),
            (Vec::new(), Vec::new())
        );
    }

    #[test]
    fn the_list_is_asked_for_before_text() {
        let offered = |m: &[&str]| m.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(
            pick(&offered(&["text/plain", "text/uri-list", "text/x-moz-url"])),
            Some(formats::URI_LIST)
        );
        assert_eq!(
            pick(&offered(&["UTF8_STRING", "text/plain;charset=utf-8"])),
            Some(formats::TEXT_UTF8)
        );
        assert_eq!(pick(&offered(&["image/png"])), None);
    }
}
