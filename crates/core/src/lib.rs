//! ewe-app-core — what ewe Files, ewe Player and ewe Viewer share on the Rust side, with
//! no UI toolkit (each app is on libewe).
//!
//! - [`theme`]: reads `$XDG_CONFIG_HOME/quickshell/theme-tokens.json` (v3) and watches
//!   its directory (atomic renames by `ewe-theme build` are picked up).
//! - [`thumbs`]: the freedesktop thumbnail cache, read and written per the spec.
//! - [`text`]: bytes in any encoding → text (BOM, UTF-8, chardetng + encoding_rs).
//! - [`picture`]: HEIC/HEIF → a cached JPEG; HEIC/AVIF/JPEG XL decoded for thumbnails.
//! - [`cover`]: audio covers (embedded picture or a cover image next to the file).
//! - [`eep`]: eep app cards (`<Name>.eep`): the app's name and embedded icon.
//! - [`exif`]: a picture's EXIF rows.
//! - [`recent`]: appends to `recently-used.xbel` the way GTK does.
//! - [`mime`]: content types and applications through GIO.
//! - [`launch`]: argv → paths and flags.
//! - [`crash`]: a panic is written to the journal.
//! - [`trace`]: start-up marks (`EWE_APPS_TRACE=1`).
//! - [`xdg`]: the XDG folders and `file://` URIs.
//!
//! The Tauri side (the builder, the commands, the loopback media server, the pointer fix)
//! went with the Tauri Player and Viewer in 0.9.0 (tag `tauri-final`).

pub mod cover;
pub mod crash;
pub mod eep;
pub mod exif;
pub mod launch;
pub mod mime;
pub mod picture;
pub mod recent;
pub mod text;
pub mod theme;
pub mod thumbs;
pub mod trace;
pub mod xdg;
