//! ewe Viewer's back end, with no UI toolkit: what a file is to the Viewer
//! ([`kinds`]), the launch flags ([`flags`]), where you left off
//! ([`memory`], `positions.json`), the file calls the views make ([`files`]) and
//! comic archives ([`comics`]), for `apps/viewer-native` (the Tauri Viewer of 0.8
//! called it too: tag `tauri-final`); nothing here blocks on a UI thread's
//! behalf — callers run it on a worker.

pub mod comics;
pub mod files;
pub mod flags;
pub mod kinds;
pub mod memory;
