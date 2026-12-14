//! ewe Viewer's back end, with no UI toolkit: what a file is to the Viewer
//! ([`kinds`]), the launch flags ([`flags`]), where you left off
//! ([`memory`], `positions.json`), the file calls the views make ([`files`]) and
//! comic archives ([`comics`]). The Tauri Viewer (0.8) and the libewe port
//! (`apps/viewer-native`) both call it; nothing here blocks on a UI thread's
//! behalf — callers run it on a worker.

pub mod comics;
pub mod files;
pub mod flags;
pub mod kinds;
pub mod memory;
