//! The files clipboard: Cut / Copy put paths on it, Paste takes them, Copy
//! path puts text on it.
//!
//! The shapes are libewe's coming `ewe::transfer::{copy_files, paste_files}`
//! (a Wayland selection offering `x-special/gnome-copied-files` and
//! `text/uri-list`, so Nautilus, Nemo and the old ewe Files paste what we copy
//! and the other way round). Until that lands this is an in-process store, shared
//! by every window of this process.
//!
//! phase 3: ewe::transfer — replace the bodies of [`copy_files`] and
//! [`paste_files`] with `ewe::transfer::copy_files(paths, cut)` /
//! `ewe::transfer::paste_files()`; nothing else changes.

use std::path::PathBuf;
use std::sync::Mutex;

use ewe::iced::Task;

/// What a paste brings: the paths, and whether they were cut (a paste moves
/// them) or copied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilesClip {
    pub paths: Vec<PathBuf>,
    pub cut: bool,
}

static STORE: Mutex<Option<FilesClip>> = Mutex::new(None);

/// Put `paths` on the clipboard; `cut` says a paste should move them.
pub fn copy_files(paths: Vec<PathBuf>, cut: bool) -> Task<()> {
    // phase 3: ewe::transfer::copy_files(paths, cut)
    Task::future(async move {
        if let Ok(mut store) = STORE.lock() {
            *store = Some(FilesClip { paths, cut });
        }
    })
}

/// What the clipboard holds, when it holds files.
pub fn paste_files() -> Task<Option<FilesClip>> {
    // phase 3: ewe::transfer::paste_files()
    Task::future(async { STORE.lock().ok().and_then(|s| s.clone()) })
}

/// Put plain text on the clipboard (Copy path).
pub fn copy_text(text: String) -> Task<()> {
    ewe::iced::clipboard::write(text)
}
