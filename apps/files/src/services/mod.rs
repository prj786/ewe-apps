//! What runs beside the UI thread: the GLib thread for GIO, the event bus the
//! back end's callbacks feed, folder watches, thumbnails, launch arguments.

pub mod clipboard;
pub mod devices;
pub mod events;
pub mod glib;
pub mod icons;
pub mod launch;
/// Look (phase 2d): video and audio through GStreamer.
pub mod media;
/// Look (phase 2d): PDF pages through poppler-glib.
pub mod pdf;
pub mod phone;
/// Look (phase 2d): pictures at the size they are shown (ewe-look's, shared with ewe Viewer).
pub use ewe_look::picture;
pub mod thumbs;
pub mod tools;
pub mod watch;
