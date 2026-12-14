//! Files, folders, `.m3u` lists and links dropped on the window from another app — 0.8.1's
//! `onDragDropEvent` (Tauri's uri-list drops: a link out of a browser arrives as a "path"
//! that is a URL) and its `onTextDrop` (a link dropped as text): "Drop to play" while a
//! drag hovers, and the drop opens what it carries as a new queue (`openTargets(…, false)`).
//!
//! The drags come from libewe's transfer worker (`ewe::transfer::drops()`): the app's one
//! `wl_data_device` — the runtime serves iced's text clipboard from it and attaches the
//! window to it (`runtime.rs`) — which reads a drop off the UI thread with a deadline and
//! refuses a drag that offers neither files nor text. Files arrive as paths; a browser's
//! link (a `text/uri-list` without files) and dropped text arrive as text, which [`parse`]
//! reads for links and paths. Never a data device of the Player's own: Hyprland offers a
//! drag (and the selection) to a client's FIRST data device only.

use ewe::iced::Subscription;
use ewe::transfer::{DropEvent, Payload, formats};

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

/// The drops, for the app's subscription.
pub fn subscription() -> Subscription<Event> {
    ewe::transfer::drops().filter_map(event)
}

/// What the window hears of a drag over it: the hint while one it can take is over it,
/// what a drop carries (or only the hint's end when it carried nothing to play).
pub fn event(e: DropEvent) -> Option<Event> {
    match e {
        DropEvent::Enter { mimes, .. } => formats::pick_mime(&mimes).map(|_| Event::Hover(true)),
        DropEvent::Motion { .. } => None,
        DropEvent::Leave { .. } => Some(Event::Hover(false)),
        DropEvent::Drop { payload, .. } => Some(dropped(&payload)),
    }
}

/// What a drop carries: its files as paths, its text read for links and paths.
pub fn dropped(payload: &Payload) -> Event {
    let mut paths: Vec<String> = Vec::new();
    for p in &payload.paths {
        let p = p.to_string_lossy().into_owned();
        if !paths.contains(&p) {
            paths.push(p);
        }
    }
    let mut urls = Vec::new();
    if let Some(text) = &payload.text {
        let (more, links) = parse(formats::TEXT_PLAIN, text.as_bytes());
        for p in more {
            if !paths.contains(&p) {
                paths.push(p);
            }
        }
        urls = links;
    }
    if crate::video::debug() {
        eprintln!("ewe-player: a drop: {paths:?} {urls:?}");
    }
    if paths.is_empty() && urls.is_empty() {
        return Event::Hover(false);
    }
    Event::Dropped { paths, urls }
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
    fn the_transfer_workers_events_become_the_hint_and_what_to_play() {
        use ewe::iced::{Point, window};
        use ewe::transfer::Action;
        let w = window::Id::unique();
        let at = Point::new(10.0, 20.0);
        let enter = |m: &[&str]| DropEvent::Enter {
            window: w,
            position: at,
            mimes: m.iter().map(|s| s.to_string()).collect(),
        };
        // the hint for files, lists and text; nothing for a picture's bytes
        assert_eq!(
            event(enter(&["text/uri-list", "text/plain"])),
            Some(Event::Hover(true))
        );
        assert_eq!(event(enter(&["UTF8_STRING"])), Some(Event::Hover(true)));
        assert_eq!(event(enter(&["image/png"])), None);
        assert_eq!(
            event(DropEvent::Motion {
                window: w,
                position: at
            }),
            None
        );
        assert_eq!(
            event(DropEvent::Leave { window: w }),
            Some(Event::Hover(false))
        );
        let drop = |paths: &[&str], text: Option<&str>| DropEvent::Drop {
            window: w,
            position: at,
            payload: Payload {
                paths: paths.iter().map(std::path::PathBuf::from).collect(),
                text: text.map(str::to_string),
            },
            action: Action::Copy,
        };
        // files from ewe Files
        assert_eq!(
            event(drop(&["/v/Sunrise Timelapse.mp4", "/v/Clips"], None)),
            Some(Event::Dropped {
                paths: vec!["/v/Sunrise Timelapse.mp4".into(), "/v/Clips".into()],
                urls: vec![],
            })
        );
        // a browser's link: libewe hands a uri-list without files over as its links
        assert_eq!(
            event(drop(
                &[],
                Some("https://www.youtube.com/watch?v=aqz-KE-bpKQ\nhttps://example.org/a.mp4")
            )),
            Some(Event::Dropped {
                paths: vec![],
                urls: vec![
                    "https://www.youtube.com/watch?v=aqz-KE-bpKQ".into(),
                    "https://example.org/a.mp4".into()
                ],
            })
        );
        // paths as text are paths; a sentence plays nothing and only ends the hint
        assert_eq!(
            event(drop(&[], Some("/v/a.mkv\nfile:///v/b%20c.mkv\n"))),
            Some(Event::Dropped {
                paths: vec!["/v/a.mkv".into(), "/v/b c.mkv".into()],
                urls: vec![],
            })
        );
        assert_eq!(
            event(drop(&[], Some("have a look at this"))),
            Some(Event::Hover(false))
        );
        assert_eq!(event(drop(&[], None)), Some(Event::Hover(false)));
    }
}
