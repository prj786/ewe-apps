//! ewe-files-core — ewe Files' back end, with no UI toolkit in it. The Tauri app
//! (`apps/files`) and the libewe app (`apps/files-native`) both build on it.
//!
//! - [`fs`] — listing (lstat per row, writable, free), `~` expansion, unique names,
//!   mkdir / create / rename / link, templates, error words.
//! - [`ops`] — the operations queue (copy, move, trash, delete, restore, empty): one
//!   thread per job, progress, pause / resume / cancel, conflicts, the undo journal.
//! - [`trash`] — freedesktop Trash 1.0 across every mounted file system.
//! - [`archive`] — list / extract / compress through bsdtar, lsar + unar, 7z.
//! - [`search`] — walkdir with filters, in batches; `plocate` for "everywhere".
//! - [`places`] — the places panel's rows (XDG dirs, Applications, cloud, sync
//!   folders, bookmarks, mounts, GVFS, Trash) and `tool_path`.
//! - [`props`] — `stat`, `chmod`, a folder's size streamed.
//! - [`watch`] — one folder watch per pane, debounced.
//! - [`apps`] — eep's side — activity, `eep card`, `eep add`, `eep remove`.
//! - [`misc`] — terminal, wallpaper, run, Komble, `eep open`, ewe-sync.
//! - [`devices`] — GIO's volume monitor, mount / unmount / eject, Connect to server.
//! - [`phones`] — paired phones through KDE Connect's daemon (never started).
//! - [`dbus`] — `org.freedesktop.FileManager1`.
//!
//! Events leave through a callback ([`Emit`]: an event name and a JSON payload);
//! the Tauri app forwards them to its webviews, the libewe app turns them into
//! messages. Nothing here knows a window. Async work (phones, D-Bus) runs on the
//! crate's own tokio runtime ([`rt`]).

pub mod apps;
pub mod archive;
pub mod dbus;
pub mod devices;
pub mod fs;
pub mod misc;
pub mod ops;
pub mod phones;
pub mod places;
pub mod props;
pub mod rt;
pub mod search;
pub mod trash;
pub mod watch;

pub use ops::Emit;
