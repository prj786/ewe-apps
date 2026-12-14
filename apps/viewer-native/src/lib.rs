//! ewe Viewer on libewe: documents and pictures in tabs. The map is
//! docs/VIEWER-LIBEWE.md ("Architecture"); in short:
//!
//! - [`app`]: the [`Viewer`] (tabs, the start screen, opening, drops, the app
//!   menu, keys, the page memory, `--shot=` scenes).
//! - [`view`]: the window and one module per kind — [`view::image`],
//!   [`view::text`], [`view::pdf`]; [`view::other`] for what 0.8.1 could not
//!   show and the phase-2 kinds (books, office, comics) until their slices land.
//! - the back end is `ewe-viewer-core` (kinds, flags, positions, files,
//!   comics), PDFs are `ewe-poppler`, text and pictures `ewe-look`.

pub mod app;
pub mod glib;
pub mod phone;
pub mod print;
pub mod settings;
pub mod style;
pub mod view;
pub mod work;

pub use app::Viewer;
