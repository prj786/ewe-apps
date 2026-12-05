//! The files clipboard: Cut / Copy put paths on it, Paste takes them, Copy
//! path puts text on it.
//!
//! The transport is libewe's `ewe::transfer`: the seat's selection offering
//! `x-special/gnome-copied-files` (`copy` / `cut` + URIs), `text/uri-list` and
//! plain text, so Nautilus, Nemo, the old ewe Files and `wl-paste` read what we
//! copy, and we paste what they copy (a GNOME `cut` list pastes as a move).
//!
//! Where there is no Wayland data device (X11, a test, the worker gone) the
//! selection cannot be taken; the paths then live in an in-process store shared
//! by every window of this process, so Cut / Copy / Paste inside the app still
//! work. The store is only ever read when the transport has nothing: a copy
//! that reached the selection clears it.

use std::path::PathBuf;
use std::sync::Mutex;

use ewe::iced::Task;
pub use ewe::transfer::FilesClip;

/// The fallback: what was last copied when the selection could not be taken.
static STORE: Mutex<Option<FilesClip>> = Mutex::new(None);

fn store(clip: Option<FilesClip>) {
    if let Ok(mut s) = STORE.lock() {
        *s = clip;
    }
}

fn stored() -> Option<FilesClip> {
    STORE.lock().ok().and_then(|s| s.clone())
}

/// Put `paths` on the clipboard; `cut` says a paste should move them.
pub fn copy_files(paths: Vec<PathBuf>, cut: bool) -> Task<()> {
    let clip = FilesClip {
        paths: paths.clone(),
        cut,
    };
    ewe::transfer::copy_files(paths, cut).map(move |taken| {
        // the selection has them: nothing stale may answer a paste later
        store((!taken).then(|| clip.clone()));
    })
}

/// What the clipboard holds, when it holds files.
pub fn paste_files() -> Task<Option<FilesClip>> {
    ewe::transfer::paste_files().map(|clip| clip.or_else(stored))
}

/// Put plain text on the clipboard (Copy path).
pub fn copy_text(text: String) -> Task<()> {
    ewe::iced::clipboard::write(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_store_only_answers_when_the_selection_could_not_be_taken() {
        let clip = FilesClip {
            paths: vec![PathBuf::from("/a")],
            cut: true,
        };
        store(Some(clip.clone()));
        assert_eq!(stored(), Some(clip));
        // a copy the selection took clears it
        store(None);
        assert_eq!(stored(), None);
    }
}
