//! What runs beside the UI thread: the GLib thread for GIO, the event bus the
//! back end's callbacks feed, folder watches, thumbnails, launch arguments.

pub mod clipboard;
pub mod devices;
pub mod events;
pub mod glib;
pub mod launch;
pub mod phone;
pub mod thumbs;
pub mod tools;
pub mod watch;
