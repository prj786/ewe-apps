//! What the player remembers between runs — 0.8.1's `ewe.player.state` (WebKit
//! localStorage, `store.ts`), the same JSON, now in the app's state folder
//! (`$XDG_STATE_HOME/<app id>/state.json`). Read on a worker at start, written on a
//! worker (debounced) after a change; a value it does not know falls back field by field
//! as `loadState` did.

use std::collections::HashMap;

use ewe_player_core::languages::is_language_preference;
use ewe_player_core::media::{RepeatMode, SavedPosition, clamp_volume};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Video,
    Music,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    /// "Fit": the whole picture, letterboxed
    #[default]
    Contain,
    /// "Fill": the box filled, the picture cropped
    Cover,
    /// "Zoom 1.5×"
    Zoom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SubSize {
    Small,
    #[default]
    Normal,
    Large,
    Huge,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum SubPosition {
    #[default]
    Bottom,
    Raised,
    Top,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VideoPrefs {
    pub volume: f64,
    pub muted: bool,
    pub fit: Fit,
    pub sub_size: SubSize,
    pub sub_position: SubPosition,
    pub panel: bool,
    pub remaining_time: bool,
    /// the sound to pick when a file has several: `auto` (the system's language) or a code
    pub audio_language: String,
    /// subtitles that come on by themselves: `auto`, `off` or a code
    pub subtitle_language: String,
}

impl Default for VideoPrefs {
    fn default() -> Self {
        VideoPrefs {
            volume: 1.0,
            muted: false,
            fit: Fit::Contain,
            sub_size: SubSize::Normal,
            sub_position: SubPosition::Bottom,
            panel: false,
            remaining_time: false,
            audio_language: "auto".into(),
            subtitle_language: "auto".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum MusicView {
    #[default]
    Albums,
    Artists,
    Songs,
    Playlists,
    Queue,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MusicPrefs {
    pub volume: f64,
    pub repeat: RepeatMode,
    pub shuffle: bool,
    pub queue: Vec<String>,
    pub index: usize,
    pub view: MusicView,
}

impl Default for MusicPrefs {
    fn default() -> Self {
        MusicPrefs {
            volume: 0.8,
            repeat: RepeatMode::Off,
            shuffle: false,
            queue: Vec::new(),
            index: 0,
            view: MusicView::Albums,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct PlayerState {
    pub mode: Mode,
    pub video: VideoPrefs,
    pub music: MusicPrefs,
    pub positions: HashMap<String, SavedPosition>,
}

/// The state file's name in the app's state folder.
pub const FILE: &str = "state";

fn pick<T: serde::de::DeserializeOwned>(v: &Value, key: &str, fallback: T) -> T {
    v.get(key)
        .cloned()
        .and_then(|x| serde_json::from_value(x).ok())
        .unwrap_or(fallback)
}

impl PlayerState {
    /// `loadState`: every field checked on its own, anything odd falls back.
    pub fn from_json(raw: &Value) -> PlayerState {
        let base = PlayerState::default();
        let empty = Value::Object(Default::default());
        let v = raw.get("video").filter(|x| x.is_object()).unwrap_or(&empty);
        let m = raw.get("music").filter(|x| x.is_object()).unwrap_or(&empty);
        let lang = |key: &str, allow_off: bool, fallback: &str| -> String {
            v.get(key)
                .and_then(Value::as_str)
                .filter(|s| is_language_preference(s, allow_off))
                .unwrap_or(fallback)
                .to_string()
        };
        let mut positions = HashMap::new();
        if let Some(obj) = raw.get("positions").and_then(Value::as_object) {
            for (path, p) in obj {
                if let Ok(sp) = serde_json::from_value::<SavedPosition>(p.clone()) {
                    positions.insert(path.clone(), sp);
                }
            }
        }
        PlayerState {
            mode: pick(raw, "mode", base.mode),
            video: VideoPrefs {
                volume: v
                    .get("volume")
                    .and_then(Value::as_f64)
                    .map(clamp_volume)
                    .unwrap_or(base.video.volume),
                muted: v.get("muted").and_then(Value::as_bool).unwrap_or(false),
                fit: pick(v, "fit", base.video.fit),
                sub_size: pick(v, "subSize", base.video.sub_size),
                sub_position: pick(v, "subPosition", base.video.sub_position),
                panel: v.get("panel").and_then(Value::as_bool).unwrap_or(false),
                remaining_time: v
                    .get("remainingTime")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                audio_language: lang("audioLanguage", false, "auto"),
                subtitle_language: lang("subtitleLanguage", true, "auto"),
            },
            music: MusicPrefs {
                volume: m
                    .get("volume")
                    .and_then(Value::as_f64)
                    .map(|x| x.clamp(0.0, 1.0))
                    .unwrap_or(base.music.volume),
                repeat: pick(m, "repeat", RepeatMode::Off),
                shuffle: m.get("shuffle").and_then(Value::as_bool).unwrap_or(false),
                queue: m
                    .get("queue")
                    .and_then(Value::as_array)
                    .map(|a| {
                        a.iter()
                            .filter_map(|x| x.as_str().map(str::to_string))
                            .collect()
                    })
                    .unwrap_or_default(),
                index: m
                    .get("index")
                    .and_then(Value::as_u64)
                    .map(|x| x as usize)
                    .unwrap_or(0),
                view: pick(m, "view", MusicView::Albums),
            },
            positions,
        }
    }

    /// Read the state file (a worker: it touches the disk).
    pub fn load(app_id: &str) -> PlayerState {
        let value: Option<Value> = ewe::ewe_desktop::state::AppState::new(app_id).load(FILE);
        value
            .map(|v| PlayerState::from_json(&v))
            .unwrap_or_default()
    }

    /// Write it (a worker).
    pub fn save(&self, app_id: &str) -> std::io::Result<()> {
        ewe::ewe_desktop::state::AppState::new(app_id).save(FILE, self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_store_ts_wrote_and_falls_back_field_by_field() {
        let raw: Value = serde_json::from_str(
            r#"{"mode":"music","video":{"volume":2.5,"muted":true,"fit":"cover","subSize":"huge","subPosition":"raised",
            "panel":true,"remainingTime":true,"audioLanguage":"ru","subtitleLanguage":"off"},
            "music":{"volume":0.5,"repeat":"all","shuffle":true,"queue":["/a.mp3",3],"index":1,"view":"songs"},
            "positions":{"/v.mkv":{"position":30,"duration":600,"at":1},"/bad":{"position":"x"}}}"#,
        )
        .unwrap();
        let s = PlayerState::from_json(&raw);
        assert_eq!(s.mode, Mode::Music);
        assert_eq!(s.video.volume, 1.5);
        assert!(s.video.muted && s.video.panel && s.video.remaining_time);
        assert_eq!(
            (s.video.fit, s.video.sub_size, s.video.sub_position),
            (Fit::Cover, SubSize::Huge, SubPosition::Raised)
        );
        assert_eq!(
            (
                s.video.audio_language.as_str(),
                s.video.subtitle_language.as_str()
            ),
            ("ru", "off")
        );
        assert_eq!(s.music.queue, vec!["/a.mp3".to_string()]);
        assert_eq!(
            (s.music.repeat, s.music.view),
            (RepeatMode::All, MusicView::Songs)
        );
        assert_eq!(s.positions.len(), 1);
        let odd: Value = serde_json::from_str(
            r#"{"mode":"radio","video":{"fit":"stretch","audioLanguage":"off"}}"#,
        )
        .unwrap();
        let s = PlayerState::from_json(&odd);
        assert_eq!(
            (s.mode, s.video.fit, s.video.audio_language.as_str()),
            (Mode::Video, Fit::Contain, "auto")
        );
        // and back: the JSON keeps store.ts' names
        let json = serde_json::to_value(PlayerState::default()).unwrap();
        assert!(
            json["video"].get("subPosition").is_some()
                && json["video"].get("remainingTime").is_some()
        );
    }
}
