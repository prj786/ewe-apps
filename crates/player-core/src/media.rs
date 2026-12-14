//! The player's pure rules for items and the queue — `@ewe/shared` `player.ts`, ported:
//! what an item is and is called, speeds, volume, the clock, next/previous, natural
//! order, sidecar subtitle names, saved positions. No I/O but one `stat` in
//! [`to_media_item`] (a FIFO named `x.mkv` is no media: `folder::playable_file`).

use std::cmp::Ordering;
use std::collections::HashMap;

use serde::{Deserialize, Serialize};

/// What the player can open: a local file or a remote stream.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaItem {
    /// absolute path, or the URL for a stream
    pub path: String,
    pub name: String,
    pub kind: Kind,
    /// `http(s)://…` streams (HLS included) have no file behind them
    pub remote: bool,
    /// a link's real title (from the site, or an M3U `#EXTINF`), shown instead of `name`
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// a link's picture (an http(s) URL)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thumbnail: Option<String>,
    /// seconds, when the site or the playlist says
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Video,
    Audio,
}

/// What the queue, the header and MPRIS call an item.
pub fn item_title(item: &MediaItem) -> String {
    if let Some(t) = &item.title
        && !t.trim().is_empty()
    {
        return t.clone();
    }
    if item.remote {
        item.name.clone()
    } else {
        stem_of(&item.name).to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

pub const SPEEDS: &[f64] = &[0.25, 0.5, 0.75, 1.0, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];
pub const MIN_SPEED: f64 = 0.25;
pub const MAX_SPEED: f64 = 3.0;
/// The most the volume goes (150 %).
pub const MAX_VOLUME: f64 = 1.5;

pub fn step_speed(current: f64, up: bool) -> f64 {
    if up {
        SPEEDS
            .iter()
            .copied()
            .find(|s| *s > current + 1e-9)
            .unwrap_or(MAX_SPEED)
    } else {
        SPEEDS
            .iter()
            .rev()
            .copied()
            .find(|s| *s < current - 1e-9)
            .unwrap_or(MIN_SPEED)
    }
}

/// `1×`, `1.25×`, `0.5×` (JavaScript's `Number(x.toFixed(2)).toString()`).
pub fn format_speed(speed: f64) -> String {
    let rounded = (speed * 100.0).round() / 100.0;
    let mut s = format!("{rounded:.2}");
    while s.ends_with('0') {
        s.pop();
    }
    if s.ends_with('.') {
        s.pop();
    }
    format!("{s}×")
}

pub fn clamp_volume(volume: f64) -> f64 {
    if !volume.is_finite() {
        return 1.0;
    }
    volume.clamp(0.0, MAX_VOLUME)
}

/// The hover-time label and the clock: `m:ss`, `h:mm:ss`, `-m:ss` for remaining time.
pub fn format_clock(seconds: f64, negative: bool) -> String {
    if !seconds.is_finite() {
        return "–:––".to_string();
    }
    let s = seconds.max(0.0).floor() as u64;
    let (h, m, rest) = (s / 3600, (s % 3600) / 60, s % 60);
    let text = if h > 0 {
        format!("{h}:{m:02}:{rest:02}")
    } else {
        format!("{m}:{rest:02}")
    };
    if negative { format!("-{text}") } else { text }
}

/// Which item plays after `index` ends (or Next is pressed): `None` means stop.
/// `manual` wraps at the end even when repeat is off, like every player does.
pub fn next_index(index: usize, length: usize, repeat: RepeatMode, manual: bool) -> Option<usize> {
    if length == 0 {
        return None;
    }
    if !manual && repeat == RepeatMode::One {
        return Some(index);
    }
    if index + 1 < length {
        return Some(index + 1);
    }
    if repeat == RepeatMode::All || manual {
        Some(0)
    } else {
        None
    }
}

pub fn previous_index(index: usize, length: usize) -> Option<usize> {
    if length == 0 {
        return None;
    }
    Some((index + length - 1) % length)
}

/// Natural order, case-insensitive (`Intl.Collator(undefined, {numeric: true,
/// sensitivity: 'base'})`): "Track 2" before "track 10".
pub fn natural_compare(a: &str, b: &str) -> Ordering {
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(c), Some(d)) if c.is_ascii_digit() && d.is_ascii_digit() => {
                let mut n = String::new();
                while let Some(c) = x.peek().copied().filter(char::is_ascii_digit) {
                    n.push(c);
                    x.next();
                }
                let mut m = String::new();
                while let Some(d) = y.peek().copied().filter(char::is_ascii_digit) {
                    m.push(d);
                    y.next();
                }
                let (n, m) = (n.trim_start_matches('0'), m.trim_start_matches('0'));
                let o = n.len().cmp(&m.len()).then_with(|| n.cmp(m));
                if o != Ordering::Equal {
                    return o;
                }
            }
            (Some(c), Some(d)) => {
                let (c, d) = (fold(c), fold(d));
                if c != d {
                    return c.cmp(&d);
                }
                x.next();
                y.next();
            }
        }
    }
}

/// A character without case or the most common accents (sensitivity "base").
fn fold(c: char) -> char {
    let lower = c.to_lowercase().next().unwrap_or(c);
    match lower {
        'à' | 'á' | 'â' | 'ã' | 'ä' | 'å' => 'a',
        'ç' => 'c',
        'è' | 'é' | 'ê' | 'ë' => 'e',
        'ì' | 'í' | 'î' | 'ï' => 'i',
        'ñ' => 'n',
        'ò' | 'ó' | 'ô' | 'õ' | 'ö' => 'o',
        'ù' | 'ú' | 'û' | 'ü' => 'u',
        'ý' | 'ÿ' => 'y',
        other => other,
    }
}

pub fn stem_of(name: &str) -> &str {
    match name.rfind('.') {
        Some(dot) if dot > 0 => &name[..dot],
        _ => name,
    }
}

pub fn base_name(path: &str) -> &str {
    if path == "/" {
        return "/";
    }
    path.rsplit('/').next().unwrap_or(path)
}

pub fn dir_name(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) | None => "/",
        Some(i) => &path[..i],
    }
}

pub fn extension_of(name: &str) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot < name.len() - 1 => name[dot + 1..].to_lowercase(),
        _ => String::new(),
    }
}

/// The kinds `@ewe/shared` `files.ts` registers for video and audio.
const VIDEO: &[&str] = &[
    "mp4", "m4v", "mkv", "webm", "mov", "avi", "wmv", "flv", "mpg", "mpeg", "3gp", "m2ts", "ogv",
];
const AUDIO: &[&str] = &[
    "mp3", "flac", "ogg", "oga", "opus", "wav", "m4a", "aac", "wma", "aiff", "alac", "mka",
];

pub fn media_kind(name: &str) -> Option<Kind> {
    let ext = extension_of(name);
    if VIDEO.contains(&ext.as_str()) {
        Some(Kind::Video)
    } else if AUDIO.contains(&ext.as_str()) {
        Some(Kind::Audio)
    } else {
        None
    }
}

/// `http(s)://`, `rtsp://`, `rtmp://` with no spaces.
pub fn is_remote_url(text: &str) -> bool {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    ["http://", "https://", "rtsp://", "rtmp://"]
        .iter()
        .any(|p| {
            lower.starts_with(p)
                && t.len() > p.len()
                && !t[p.len()..].chars().any(char::is_whitespace)
        })
}

/// A playable item from a path or URL (`None` when the name says it is not media).
pub fn to_media_item(path_or_url: &str) -> Option<MediaItem> {
    if is_remote_url(path_or_url) {
        let url = path_or_url.trim().to_string();
        let name = match url_path(&url) {
            Some(path) => {
                let last = base_name(&path);
                // a file name ("master.m3u8"), else the site: a page's last segment
                // ("watch") says nothing until the site's title arrives
                if last.contains('.') {
                    percent_encoding::percent_decode_str(last)
                        .decode_utf8_lossy()
                        .into_owned()
                } else {
                    crate::links::link_host(&url)
                }
            }
            None => url.clone(),
        };
        return Some(MediaItem {
            path: url,
            name,
            kind: Kind::Video,
            remote: true,
            title: None,
            thumbnail: None,
            duration: None,
        });
    }
    let name = base_name(path_or_url).to_string();
    let kind = media_kind(&name)?;
    if !crate::folder::playable_file(std::path::Path::new(path_or_url)) {
        return None;
    }
    Some(MediaItem {
        path: path_or_url.to_string(),
        name,
        kind,
        remote: false,
        title: None,
        thumbnail: None,
        duration: None,
    })
}

/// The path part of a URL (`https://h/a/b.mp4?x` → `/a/b.mp4`).
fn url_path(url: &str) -> Option<String> {
    let (_, rest) = url.split_once("://")?;
    let start = rest.find('/')?;
    let path = &rest[start..];
    let end = path.find(['?', '#']).unwrap_or(path.len());
    Some(path[..end].to_string())
}

pub fn sort_media(items: &mut [MediaItem]) {
    items.sort_by(|a, b| natural_compare(&a.name, &b.name));
}

struct SidecarParts {
    words: Vec<String>,
    flags: Vec<String>,
    language: Option<String>,
}

fn sidecar_parts(subtitle_path: &str, video_path: &str) -> Option<SidecarParts> {
    let stem = stem_of(base_name(subtitle_path));
    let video_stem = stem_of(base_name(video_path));
    let rest = stem.strip_prefix(video_stem).unwrap_or(stem);
    let rest = rest.trim_start_matches([' ', '.', '_', '-']);
    if rest.is_empty() {
        return None;
    }
    let (mut words, mut flags, mut language) = (Vec::new(), Vec::<String>::new(), None);
    for part in rest.split(['.', '_', '-']).filter(|p| !p.is_empty()) {
        let lower = part.to_lowercase();
        if matches!(lower.as_str(), "forced" | "sdh" | "cc") {
            let flag = if lower == "forced" { "forced" } else { "SDH" };
            if !flags.iter().any(|f| f == flag) {
                flags.push(flag.to_string());
            }
            continue;
        }
        let looks = (2..=3).contains(&part.len()) && part.chars().all(|c| c.is_ascii_alphabetic());
        let name = if looks {
            crate::languages::native_language_name(Some(&lower))
        } else {
            None
        };
        if name.is_some() && language.is_none() {
            language = crate::languages::language_base(Some(&lower));
        }
        words.push(name.unwrap_or_else(|| part.to_string()));
    }
    Some(SidecarParts {
        words,
        flags,
        language,
    })
}

/// The language of `Movie.en.srt` / `Movie.eng.forced.srt` next to `Movie.mkv`, in its
/// own words.
pub fn subtitle_label(subtitle_path: &str, video_path: &str) -> String {
    match sidecar_parts(subtitle_path, video_path) {
        None => format!(
            "Subtitles ({})",
            extension_of(base_name(subtitle_path)).to_uppercase()
        ),
        Some(p) => {
            let label = p.words.join(" ");
            if p.flags.is_empty() {
                label
            } else {
                format!("{label} ({})", p.flags.join(", "))
            }
        }
    }
}

/// The language code a sidecar's name carries (`Movie.ru.srt` → "ru").
pub fn subtitle_language(subtitle_path: &str, video_path: &str) -> Option<String> {
    sidecar_parts(subtitle_path, video_path)?.language
}

/// Where you left off: kept per file, only when it is worth resuming.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SavedPosition {
    pub position: f64,
    pub duration: f64,
    /// milliseconds since the epoch
    pub at: f64,
}

pub const MAX_SAVED_POSITIONS: usize = 500;

pub fn remember_position(
    saved: &mut HashMap<String, SavedPosition>,
    path: &str,
    position: f64,
    duration: f64,
    now: f64,
) {
    let worth = duration > 60.0 && position > 5.0 && position < duration - 10.0;
    if !worth {
        saved.remove(path);
        return;
    }
    saved.insert(
        path.to_string(),
        SavedPosition {
            position,
            duration,
            at: now,
        },
    );
    if saved.len() > MAX_SAVED_POSITIONS {
        let mut by_age: Vec<(String, f64)> = saved.iter().map(|(k, v)| (k.clone(), v.at)).collect();
        by_age.sort_by(|a, b| a.1.total_cmp(&b.1));
        for (k, _) in by_age.into_iter().take(saved.len() - MAX_SAVED_POSITIONS) {
            saved.remove(&k);
        }
    }
}

/// Move an item inside a list (drag to reorder).
pub fn move_item<T: Clone>(items: &[T], from: usize, to: usize) -> Vec<T> {
    if from == to || from >= items.len() || to > items.len() {
        return items.to_vec();
    }
    let mut out = items.to_vec();
    let moved = out.remove(from);
    out.insert(if to > from { to - 1 } else { to }, moved);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speeds_clock_and_volume() {
        assert_eq!(step_speed(1.0, true), 1.25);
        assert_eq!(step_speed(1.0, false), 0.75);
        assert_eq!(step_speed(3.0, true), 3.0);
        assert_eq!(step_speed(0.25, false), 0.25);
        assert_eq!(format_speed(1.0), "1×");
        assert_eq!(format_speed(1.25), "1.25×");
        assert_eq!(format_speed(0.5), "0.5×");
        assert_eq!(format_clock(75.9, false), "1:15");
        assert_eq!(format_clock(3725.0, false), "1:02:05");
        assert_eq!(format_clock(5.0, true), "-0:05");
        assert_eq!(format_clock(f64::NAN, false), "–:––");
        assert_eq!(clamp_volume(2.0), 1.5);
        assert_eq!(clamp_volume(-1.0), 0.0);
        assert_eq!(clamp_volume(f64::NAN), 1.0);
    }

    #[test]
    fn queue_steps() {
        assert_eq!(next_index(0, 3, RepeatMode::Off, false), Some(1));
        assert_eq!(next_index(2, 3, RepeatMode::Off, false), None);
        assert_eq!(next_index(2, 3, RepeatMode::Off, true), Some(0));
        assert_eq!(next_index(2, 3, RepeatMode::All, false), Some(0));
        assert_eq!(next_index(1, 3, RepeatMode::One, false), Some(1));
        assert_eq!(next_index(0, 0, RepeatMode::All, true), None);
        assert_eq!(previous_index(0, 3), Some(2));
        assert_eq!(previous_index(0, 0), None);
    }

    #[test]
    fn natural_order_and_items() {
        let mut names = vec!["Track 10.mp3", "track 2.mp3", "Track 1.mp3"];
        names.sort_by(|a, b| natural_compare(a, b));
        assert_eq!(names, vec!["Track 1.mp3", "track 2.mp3", "Track 10.mp3"]);
        let it = to_media_item("/v/My Film.mkv").unwrap();
        assert_eq!(
            (it.kind, it.remote, item_title(&it)),
            (Kind::Video, false, "My Film".to_string())
        );
        assert!(to_media_item("/v/notes.txt").is_none());
        let link = to_media_item("https://www.youtube.com/watch?v=x").unwrap();
        assert_eq!((link.name.as_str(), link.remote), ("youtube.com", true));
        let file = to_media_item("https://cdn.example.com/a/master%20b.m3u8?t=1").unwrap();
        assert_eq!(file.name, "master b.m3u8");
        assert!(is_remote_url("rtsp://cam/1"));
        assert!(!is_remote_url("https://a b"));
        assert_eq!(dir_name("/v/a.mkv"), "/v");
        assert_eq!(dir_name("/a.mkv"), "/");
    }

    #[test]
    fn sidecar_names() {
        assert_eq!(subtitle_label("/v/Movie.en.srt", "/v/Movie.mkv"), "English");
        assert_eq!(
            subtitle_label("/v/Movie.eng.forced.srt", "/v/Movie.mkv"),
            "English (forced)"
        );
        assert_eq!(
            subtitle_label("/v/Movie.srt", "/v/Movie.mkv"),
            "Subtitles (SRT)"
        );
        assert_eq!(subtitle_label("/v/Movie.ru.srt", "/v/Movie.mkv"), "Русский");
        assert_eq!(
            subtitle_language("/v/Movie.ru.srt", "/v/Movie.mkv").as_deref(),
            Some("ru")
        );
        assert_eq!(subtitle_language("/v/Movie.srt", "/v/Movie.mkv"), None);
        assert_eq!(
            subtitle_label("/v/Movie.Director.sdh.srt", "/v/Movie.mkv"),
            "Director (SDH)"
        );
    }

    #[test]
    fn positions_worth_keeping() {
        let mut saved = HashMap::new();
        remember_position(&mut saved, "/a", 30.0, 600.0, 1.0);
        assert!(saved.contains_key("/a"));
        remember_position(&mut saved, "/a", 595.0, 600.0, 2.0);
        assert!(
            !saved.contains_key("/a"),
            "near the end: start over next time"
        );
        remember_position(&mut saved, "/b", 30.0, 50.0, 3.0);
        assert!(!saved.contains_key("/b"), "a short clip is not resumed");
        assert_eq!(move_item(&[1, 2, 3], 0, 3), vec![2, 3, 1]);
        assert_eq!(move_item(&[1, 2, 3], 2, 0), vec![3, 1, 2]);
    }
}
