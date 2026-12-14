//! ewe Player's back end, no UI toolkit (`docs/PLAYER-LIBEWE.md`): what the Tauri
//! Player's `src-tauri` had (moved here as it was) and the page's pure rules
//! (`@ewe/shared` `player.ts`, `languages.ts`, `links.ts`), ported to Rust for the
//! libewe app. The Tauri Player re-exports the moved modules until the switch.
//!
//! - the library scan and index ([`library`]), M3U ([`playlist`]), folders ([`folder`])
//! - subtitles: sidecars, SRT / ASS / SSA → WebVTT in any encoding ([`subs`])
//! - MPRIS ([`mpris`]) and the idle inhibit ([`inhibit`]) on the crate's runtime ([`rt`])
//! - links through yt-dlp ([`links`]), what the machine has ([`support`]), ffprobe
//!   ([`probe`]), frames to PNG ([`shots`]), recent media ([`recents`]), user dirs
//!   ([`userdirs`]), Send to phone ([`phone`]), the programs it starts ([`proc`])
//! - the rules: items and the queue ([`media`]), languages ([`languages`]), the words
//!   for what did not play ([`failure`])

pub mod encodings;
pub mod failure;
pub mod folder;
pub mod inhibit;
pub mod languages;
pub mod library;
pub mod links;
pub mod media;
pub mod mpris;
pub mod phone;
pub mod playlist;
pub mod probe;
pub mod proc;
pub mod recents;
pub mod rt;
pub mod shots;
pub mod subs;
pub mod support;
pub mod userdirs;
