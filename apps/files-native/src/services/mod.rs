//! What runs beside the UI thread: the GLib thread for GIO, the event bus the
//! back end's callbacks feed, folder watches, thumbnails, launch arguments.

pub mod events;
pub mod glib;
pub mod launch;
/// Look (phase 2d): video and audio through GStreamer.
pub mod media;
/// Look (phase 2d): PDF pages through poppler-glib.
pub mod pdf;
/// Look (phase 2d): pictures at the size they are shown.
pub mod picture;
pub mod thumbs;
pub mod watch;
