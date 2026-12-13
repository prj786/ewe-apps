//! ewe Player on libewe (`docs/PLAYER-LIBEWE.md`): the window of ewe Player 0.8.1 drawn
//! by libewe, the video by GStreamer on a sub-surface below it. The back end is
//! `ewe-player-core`.
//!
//! - [`app`]: the [`Player`] app — header, opening things, the window, MPRIS, prefs,
//!   toasts, shortcuts, the `--scene=` states.
//! - [`video`]: the video player (session, host sub-surface, view, menus, subtitles).
//! - [`music`], [`playlist`], [`start`]: the music view, the playlist panel and the start
//!   screen — phase 2's slices (placeholders here).
//! - [`runtime`]: libewe's app runtime with a transparent window (a libewe ask).
//! - [`state`]: the prefs file; [`style`]: looks from tokens; [`widget`]: the stage's
//!   hole, the bar's sliders, the filled play glyph; [`services`]: MPRIS.

pub mod app;
pub mod import;
pub mod music;
pub mod pictures;
pub mod playlist;
pub mod runtime;
pub mod services;
pub mod start;
pub mod state;
pub mod style;
pub mod video;
pub mod widget;

pub use app::{Message, Player};
