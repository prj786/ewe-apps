//! What the window shows and remembers: rows and their kinds, the view
//! preferences, formatting, and one pane's state with its own update.

pub mod entry;
pub mod format;
pub mod kind;
pub mod pane;
pub mod prefs;

pub use entry::{Row, filter_rows, sort_rows};
pub use kind::{FileKind, Sort, View};
pub use pane::{Pane, PaneId};
pub use prefs::{Prefs, ViewPrefs, ZOOMS};
