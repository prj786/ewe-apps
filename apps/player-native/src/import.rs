//! 0.8.1's prefs and resume positions, brought over ONCE. ewe Player 0.8.1 kept
//! `ewe.player.state` (the mode, the video prefs with the preferred audio and subtitle
//! languages, the music prefs, every resume position) in WebKit's localStorage; the port
//! keeps the same JSON in its own state folder ([`crate::state`]). At the first start
//! with no state file of its own, the port reads WebKit's copy — read-only, never written
//! — writes it as its state file, and marks the import done (`imported.json` beside it),
//! found or not. A store that cannot be read right now (locked while 0.8.1 writes) is
//! tried again at the next start; a missing one is nothing to import.
//!
//! Where WebKit keeps it (WebKitGTK 4.1, Tauri 2, identifier `ewe-player`, origin
//! `tauri://localhost`): `$XDG_DATA_HOME/ewe-player/localstorage/tauri_localhost_0.localstorage`,
//! an SQLite file with `ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB NOT NULL
//! ON CONFLICT FAIL)` and the value in UTF-16LE (seen 2026-12-13 in a fixture home 0.8.1
//! wrote). Newer WebKits move localStorage under `storage/<salt hash>/…/LocalStorage/
//! localstorage.sqlite3` with the same table; those are looked at too. The Tauri app's
//! folder is named after its identifier, not the binary, so this holds after the switch.

use std::path::{Path, PathBuf};

use ewe::ewe_desktop::state::AppState;
use serde_json::{Value, json};

use crate::state::{FILE, PlayerState};

/// The mark beside the state file: the import has been done (or there was nothing).
pub const MARK: &str = "imported";
/// The localStorage key 0.8.1's `store.ts` wrote.
pub const KEY: &str = "ewe.player.state";
/// The Tauri identifier of 0.8.1 (its data folder).
pub const OLD_ID: &str = "ewe-player";

/// What the start-up read found.
#[derive(Debug, Clone, PartialEq)]
pub enum Outcome {
    /// the app's own state file (or the import was done before)
    Own,
    /// 0.8.1's store, imported now
    Imported(PathBuf),
    /// no store of 0.8.1's: nothing to import
    Nothing,
    /// a store that could not be read now: next start
    Later(String),
}

/// The prefs at start-up (a worker: it reads files): the state file, else 0.8.1's
/// store once.
pub fn load(app_id: &str) -> PlayerState {
    let data = ewe_app_core::xdg::data_home().join(OLD_ID);
    let (state, outcome) = load_in(&AppState::new(app_id), &data);
    match &outcome {
        Outcome::Imported(from) => {
            eprintln!(
                "ewe-player: imported ewe Player 0.8.1's prefs and resume positions from {}",
                from.display()
            );
        }
        Outcome::Later(e) => eprintln!("ewe-player: 0.8.1's prefs not imported yet: {e}"),
        Outcome::Own | Outcome::Nothing => {}
    }
    state
}

/// [`load`] with the folders given (tests).
pub fn load_in(app: &AppState, old_data: &Path) -> (PlayerState, Outcome) {
    let own: Option<Value> = app.load(FILE);
    let marked = app.file(MARK).exists();
    if marked || own.is_some() {
        if !marked {
            // the port ran before it could import: its own prefs win, and stay
            let _ = app.save(MARK, &json!({ "imported": false, "why": "own state" }));
        }
        let state = own.map(|v| PlayerState::from_json(&v)).unwrap_or_default();
        return (state, Outcome::Own);
    }
    match read_old(old_data) {
        Ok(Some((value, from))) => {
            let state = PlayerState::from_json(&value);
            if let Err(e) = app.save(FILE, &state) {
                return (
                    state,
                    Outcome::Later(format!("could not write the state: {e}")),
                );
            }
            let _ = app.save(
                MARK,
                &json!({ "imported": true, "from": from.to_string_lossy() }),
            );
            (state, Outcome::Imported(from))
        }
        Ok(None) => {
            let _ = app.save(
                MARK,
                &json!({ "imported": false, "why": "nothing to import" }),
            );
            (PlayerState::default(), Outcome::Nothing)
        }
        Err(e) => (PlayerState::default(), Outcome::Later(e)),
    }
}

/// The localStorage files under 0.8.1's data folder, newest first.
pub fn stores(old_data: &Path) -> Vec<PathBuf> {
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = Vec::new();
    let mut add = |p: PathBuf| {
        if let Ok(m) = std::fs::metadata(&p)
            && m.is_file()
        {
            found.push((m.modified().unwrap_or(std::time::UNIX_EPOCH), p));
        }
    };
    // the legacy store (WebKitGTK 4.1 today): one file per origin
    if let Ok(rd) = std::fs::read_dir(old_data.join("localstorage")) {
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "localstorage") {
                add(p);
            }
        }
    }
    // the newer one: storage/<hash>/<hash>/LocalStorage/localstorage.sqlite3
    if let Ok(top) = std::fs::read_dir(old_data.join("storage")) {
        for a in top.flatten() {
            let Ok(inner) = std::fs::read_dir(a.path()) else {
                continue;
            };
            for b in inner.flatten() {
                add(b.path().join("LocalStorage").join("localstorage.sqlite3"));
            }
        }
    }
    found.sort_by_key(|(t, _)| std::cmp::Reverse(*t));
    // the app's own origin first: a dev build's (http://localhost:5182) is a last resort
    found.sort_by_key(|(_, p)| {
        !p.file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("tauri_"))
    });
    found.into_iter().map(|(_, p)| p).collect()
}

/// 0.8.1's `ewe.player.state` and the file it came from, if any store holds it.
pub fn read_old(old_data: &Path) -> Result<Option<(Value, PathBuf)>, String> {
    let mut last_err = None;
    for store in stores(old_data) {
        match read_store(&store) {
            Ok(Some(v)) => return Ok(Some((v, store))),
            Ok(None) => {}
            Err(e) => last_err = Some(format!("{}: {e}", store.display())),
        }
    }
    match last_err {
        Some(e) => Err(e),
        None => Ok(None),
    }
}

/// One store, opened read-only (`?mode=ro`: SQLite never writes it, nor makes a
/// journal beside it).
pub fn read_store(path: &Path) -> Result<Option<Value>, String> {
    use rusqlite::{Connection, OpenFlags, OptionalExtension};
    let conn = Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| e.to_string())?;
    let _ = conn.busy_timeout(std::time::Duration::from_millis(500)); // ewe-lint: allow
    let value: Option<Vec<u8>> = conn
        .query_row("SELECT value FROM ItemTable WHERE key = ?1", [KEY], |row| {
            // a BLOB (WebKit's UTF-16LE), or TEXT from an older writer
            match row.get_ref(0)? {
                rusqlite::types::ValueRef::Blob(b) => Ok(b.to_vec()),
                rusqlite::types::ValueRef::Text(t) => Ok(t.to_vec()),
                _ => Ok(Vec::new()),
            }
        })
        .optional()
        .map_err(|e| e.to_string())?;
    let Some(bytes) = value else {
        return Ok(None);
    };
    let text = decode(&bytes).ok_or("the stored value is not text")?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    Ok(v.is_object().then_some(v))
}

/// WebKit stores a localStorage value as UTF-16LE; plain UTF-8 JSON is taken too.
pub fn decode(bytes: &[u8]) -> Option<String> {
    let looks_utf16 = bytes.len() >= 2 && bytes.len().is_multiple_of(2) && bytes[1] == 0;
    if looks_utf16 {
        let units: Vec<u16> = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        return String::from_utf16(&units).ok();
    }
    String::from_utf8(bytes.to_vec()).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A store as WebKitGTK 4.1 writes it (the schema and the UTF-16LE value seen in a
    /// fixture home 0.8.1 wrote).
    pub fn webkit_store(dir: &Path, value: &str) -> PathBuf {
        let folder = dir.join("localstorage");
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("tauri_localhost_0.localstorage");
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB NOT NULL ON CONFLICT FAIL);",
        )
        .unwrap();
        let utf16: Vec<u8> = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
        conn.execute(
            "INSERT INTO ItemTable (key, value) VALUES (?1, ?2)",
            rusqlite::params![KEY, utf16],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO ItemTable (key, value) VALUES ('other', x'7b007d00')",
            [],
        )
        .unwrap();
        path
    }

    const OLD: &str = r#"{"mode":"video","video":{"volume":0.6,"muted":false,"fit":"cover","subSize":"large","subPosition":"raised","panel":true,"remainingTime":true,"audioLanguage":"ru","subtitleLanguage":"off"},"music":{"volume":0.5,"repeat":"all","shuffle":true,"queue":["/m/a.mp3"],"index":0,"view":"songs"},"positions":{"/v/Sunrise Timelapse.mp4":{"position":30.5,"duration":75,"at":1797190581846}}}"#;

    #[test]
    fn imports_once_read_only_and_marks_it() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("data/ewe-player");
        let store = webkit_store(&old, OLD);
        let bytes_before = std::fs::read(&store).unwrap();
        let app = AppState::at(tmp.path().join("state/ewe-player-next"));

        let (s, outcome) = load_in(&app, &old);
        assert_eq!(outcome, Outcome::Imported(store.clone()));
        assert_eq!(s.video.volume, 0.6);
        assert!(s.video.panel && s.video.remaining_time);
        assert_eq!(s.video.audio_language, "ru");
        assert_eq!(s.video.subtitle_language, "off");
        assert_eq!(s.music.queue, vec!["/m/a.mp3".to_string()]);
        let pos = s.positions["/v/Sunrise Timelapse.mp4"];
        assert_eq!((pos.position, pos.duration), (30.5, 75.0));
        // the state file is the port's own now, and the import is marked
        assert!(app.file(FILE).exists());
        assert_eq!(app.load::<Value>(MARK).unwrap()["imported"], json!(true));
        // WebKit's file is never written: same bytes, no journal beside it
        assert_eq!(std::fs::read(&store).unwrap(), bytes_before);
        let beside: Vec<_> = std::fs::read_dir(store.parent().unwrap())
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(beside, vec!["tauri_localhost_0.localstorage".to_string()]);

        // once: a later change of the port's own wins over the old store
        let mut mine = s.clone();
        mine.video.volume = 1.25;
        app.save(FILE, &mine).unwrap();
        let (again, outcome) = load_in(&app, &old);
        assert_eq!(outcome, Outcome::Own);
        assert_eq!(again.video.volume, 1.25);
    }

    #[test]
    fn nothing_to_import_is_marked_too_and_own_state_wins() {
        let tmp = tempfile::tempdir().unwrap();
        let app = AppState::at(tmp.path().join("a"));
        let (s, outcome) = load_in(&app, &tmp.path().join("no-such-folder"));
        assert_eq!((s, outcome), (PlayerState::default(), Outcome::Nothing));
        assert_eq!(app.load::<Value>(MARK).unwrap()["imported"], json!(false));
        // a store that appears later is not imported: it was done once
        let old = tmp.path().join("old");
        webkit_store(&old, OLD);
        assert_eq!(load_in(&app, &old).1, Outcome::Own);

        // the port's own state from before this build: kept, the store left alone
        let b = AppState::at(tmp.path().join("b"));
        let mut own = PlayerState::default();
        own.video.volume = 0.3;
        b.save(FILE, &own).unwrap();
        let (s, outcome) = load_in(&b, &old);
        assert_eq!((s.video.volume, outcome), (0.3, Outcome::Own));
    }

    #[test]
    fn a_store_without_the_key_or_with_junk_is_not_imported() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join("old");
        let store = webkit_store(&old, "not json");
        assert!(read_store(&store).is_err());
        let app = AppState::at(tmp.path().join("a"));
        let (_, outcome) = load_in(&app, &old);
        assert!(matches!(outcome, Outcome::Later(_)), "{outcome:?}");
        assert!(app.load::<Value>(MARK).is_none(), "tried again next time");
        // an empty table: nothing
        let empty = tmp.path().join("empty");
        std::fs::create_dir_all(empty.join("localstorage")).unwrap();
        let c =
            rusqlite::Connection::open(empty.join("localstorage/tauri_localhost_0.localstorage"))
                .unwrap();
        c.execute_batch("CREATE TABLE ItemTable (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB NOT NULL ON CONFLICT FAIL);")
            .unwrap();
        drop(c);
        assert_eq!(read_old(&empty).unwrap(), None);
    }

    #[test]
    fn values_decode_from_utf16_and_utf8() {
        let s = "{\"mode\":\"music\",\"t\":\"ქართული\"}";
        let u16: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(decode(&u16).as_deref(), Some(s));
        assert_eq!(decode(s.as_bytes()).as_deref(), Some(s));
    }
}
