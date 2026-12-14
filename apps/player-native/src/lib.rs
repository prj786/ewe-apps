//! ewe Player on libewe (`docs/PLAYER-LIBEWE.md`): the window of ewe Player 0.8.1 drawn
//! by libewe, the video by GStreamer on a sub-surface below it. The back end is
//! `ewe-player-core`.
//!
//! - [`app`]: the [`Player`] app — header, opening things, the window, MPRIS, prefs,
//!   toasts, shortcuts, the `--scene=` states.
//! - [`video`]: the video player (session, host sub-surface, view, menus, subtitles).
//! - [`music`]: the music view (library, pages, Now playing, the bar, gapless GStreamer).
//! - [`playlist`], [`start`]: the playlist panel (+ drops from other apps) and the start
//!   screen; [`pictures`]: their thumbnails and link pictures, made on a worker.
//! - [`runtime`]: libewe's app runtime with a transparent window (a libewe ask).
//! - [`state`]: the prefs file; [`import`]: 0.8.1's prefs, once; [`style`]: looks from
//!   tokens; [`pixels`]: pictures rounded in their own pixels; [`widget`]: the stage's
//!   hole, the sliders, the play glyph, the one ring, the grids' columns, the header's
//!   name; [`services`]: MPRIS.

pub mod app;
pub mod import;
pub mod music;
pub mod pictures;
pub mod pixels;
pub mod playlist;
pub mod runtime;
pub mod services;
pub mod start;
pub mod state;
pub mod style;
pub mod video;
pub mod widget;

pub use app::{Message, Player};
