//! The pictures of folders and files: the person's icon theme (on ewe,
//! `Ewe-<hash>` — Papirus painted in the scheme's colours by ewe's `ewe-icons`).
//! Looking a file up and drawing its SVG happen on a worker, never in `view`:
//! a listing brings the pictures its rows need along ([`warm`], so a folder's
//! first frame has them), and what a view misses ([`picture`]) is asked for once,
//! the same picture at another size standing in until it lands — or the kind's
//! line glyph, which is also what shows when the theme has no such icon.
//!
//! Pictures are kept by name and pixels, for the last few sizes drawn; a new
//! icon theme ([`forget`], `App::icons_changed`) draws them again.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, MutexGuard, OnceLock, RwLock, mpsc};

use ewe::widget::Handle;

use crate::model::Row;
use crate::services::{events, picture};

/// The names a picture goes by in the icon theme: its own, then its family's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Names(pub &'static str, pub &'static str);

/// Sizes kept: a list, two zooms, the preview, Properties, and as many again.
const SIZES_KEPT: usize = 8;

type Key = (Names, u32);

#[derive(Default)]
struct Cache {
    /// `None`: the theme has no such icon.
    drawn: HashMap<Key, Option<Handle>>,
    /// The last theme's, standing in while the new one's are drawn.
    before: HashMap<Key, Option<Handle>>,
    asked: HashSet<Key>,
    /// The sizes drawn, the latest first.
    sizes: Vec<u32>,
    /// The scale of the sharpest window, as the views last said it.
    scale: f32,
    /// Goes up with every new theme: an answer to an older question is dropped.
    round: u64,
}

impl Cache {
    fn used(&mut self, px: u32) {
        if self.sizes.first() == Some(&px) {
            return;
        }
        self.sizes.retain(|s| *s != px);
        self.sizes.insert(0, px);
        if self.sizes.len() > SIZES_KEPT {
            self.sizes.truncate(SIZES_KEPT);
            let sizes = &self.sizes;
            self.drawn.retain(|(_, s), _| sizes.contains(s));
            self.asked.retain(|(_, s)| sizes.contains(s));
        }
    }

    /// The nearest size of `names` there is, this theme's before the last one's.
    fn stand_in(&self, names: Names, px: u32) -> Option<Handle> {
        let nearest = |from: &HashMap<Key, Option<Handle>>| {
            from.iter()
                .filter(|((n, _), h)| *n == names && h.is_some())
                .min_by_key(|((_, s), _)| s.abs_diff(px))
                .and_then(|(_, h)| h.clone())
        };
        nearest(&self.drawn).or_else(|| nearest(&self.before))
    }

    fn landed(&mut self, round: u64, key: Key, handle: Option<Handle>) {
        if round == self.round {
            self.asked.remove(&key);
            self.drawn.insert(key, handle);
        }
    }
}

static CACHE: LazyLock<Mutex<Cache>> = LazyLock::new(Mutex::default);

fn cache() -> MutexGuard<'static, Cache> {
    CACHE.lock().unwrap_or_else(|e| e.into_inner())
}

fn device_px(side: f32, scale: f32) -> u32 {
    (side * scale.max(1.0)).round().max(1.0) as u32
}

/// The picture of `names` for `side` logical pixels on a screen of `scale`, if it
/// is there; asked for when it is not (an `icons-drawn` event draws the window
/// again). For `view` and `layout`.
pub fn picture(names: Names, side: f32, scale: f32) -> Option<Handle> {
    let px = device_px(side, scale);
    let mut c = cache();
    c.scale = scale;
    c.used(px);
    if let Some(hit) = c.drawn.get(&(names, px)) {
        return hit.clone();
    }
    if c.asked.insert((names, px)) {
        ask(c.round, (names, px));
    }
    c.stand_in(names, px)
}

/// The next listing shows its rows' pictures `side` logical pixels big:
/// [`warm`] draws for that.
pub fn expect(side: f32) {
    let mut c = cache();
    let px = device_px(side, c.scale);
    c.used(px);
}

/// Draw what `rows` need, before they are shown. Off the UI thread.
pub fn warm(rows: &[Row]) {
    read_folders();
    // unit tests draw glyphs, whatever icon theme this computer has
    if cfg!(test) {
        return;
    }
    let names: HashSet<Names> = rows.iter().map(Row::theme_icon).collect();
    let (round, keys) = {
        let c = cache();
        let Some(px) = c.sizes.first().copied() else {
            return;
        };
        let missing = names.into_iter().map(|n| (n, px));
        (
            c.round,
            missing
                .filter(|k| !c.drawn.contains_key(k))
                .collect::<Vec<_>>(),
        )
    };
    for key in keys {
        let handle = draw(key);
        cache().landed(round, key, handle);
    }
}

/// The icon theme changed: everything is drawn again when it is next shown.
pub fn forget() {
    let mut c = cache();
    c.round += 1;
    c.asked.clear();
    c.before = std::mem::take(&mut c.drawn);
}

fn draw((names, px): Key) -> Option<Handle> {
    [names.0, names.1]
        .into_iter()
        .find_map(|n| ewe::desktop::icon::lookup(n, px, 1))
        .and_then(|file| picture::svg::icon_file(&file, px))
}

/// One worker draws what the views miss, and says so once per burst.
fn ask(round: u64, key: Key) {
    if cfg!(test) {
        return;
    }
    static ASK: OnceLock<Option<mpsc::Sender<(u64, Key)>>> = OnceLock::new();
    let tx = ASK.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<(u64, Key)>();
        let work = move || {
            while let Ok(first) = rx.recv() {
                let mut next = Some(first);
                while let Some((round, key)) = next {
                    let handle = draw(key);
                    cache().landed(round, key, handle);
                    next = rx.try_recv().ok();
                }
                events::emit("icons-drawn", serde_json::Value::Null);
            }
        };
        std::thread::Builder::new()
            .name("ewe-files-icons".into())
            .spawn(work)
            .ok()
            .map(|_| tx)
    });
    if let Some(tx) = tx {
        let _ = tx.send((round, key));
    }
}

// ---------------------------------------------------------------------------
// The person's own folders
// ---------------------------------------------------------------------------

/// `user-dirs.dirs` key → the folder's icon.
const USER_DIRS: [(&str, &str); 9] = [
    ("DESKTOP", "user-desktop"),
    ("DOCUMENTS", "folder-documents"),
    ("DOWNLOAD", "folder-download"),
    ("MUSIC", "folder-music"),
    ("PICTURES", "folder-pictures"),
    ("VIDEOS", "folder-videos"),
    ("PROJECTS", "folder-projects"),
    ("PUBLICSHARE", "folder-publicshare"),
    ("TEMPLATES", "folder-templates"),
];

static FOLDERS: LazyLock<RwLock<HashMap<PathBuf, &'static str>>> = LazyLock::new(RwLock::default);

/// The folders with an icon of their own, from `user-dirs.dirs`'s text.
fn folders(user_dirs: &str, home: &Path, apps: PathBuf) -> HashMap<PathBuf, &'static str> {
    let dirs = ewe_files_core::places::parse_user_dirs(user_dirs, home);
    let mut out: HashMap<PathBuf, &'static str> = USER_DIRS
        .iter()
        .filter_map(|(key, icon)| Some((dirs.get(*key)?.clone(), *icon)))
        .collect();
    out.insert(apps, "folder-applications");
    // a folder that was switched off points at home, which keeps its own
    out.insert(home.to_path_buf(), "user-home");
    out
}

fn read_folders() {
    let home = ewe::desktop::xdg::home();
    let text = std::fs::read_to_string(ewe::desktop::xdg::config_home().join("user-dirs.dirs"))
        .unwrap_or_default();
    let apps = ewe_files_core::places::system_apps_dir(&home);
    let now = folders(&text, &home, apps);
    let same = FOLDERS.read().is_ok_and(|f| *f == now);
    if !same && let Ok(mut f) = FOLDERS.write() {
        *f = now;
    }
}

/// The icon of the folder at `path`: Music, Downloads… wear their own.
pub fn folder(path: &Path) -> &'static str {
    FOLDERS
        .read()
        .ok()
        .and_then(|f| f.get(path).copied())
        .unwrap_or("folder")
}

// ---------------------------------------------------------------------------
// Apps
// ---------------------------------------------------------------------------

/// The painted icon of the app a card stands for — what the dock and the
/// launcher show for it; `None`: the card's own icon stays. ewe's `ewe-icons`
/// writes down which `Icon=` value it painted into which file
/// (`~/.config/quickshell/icon-theme.json`). Off the UI thread.
pub fn app_file(card: &Path) -> Option<PathBuf> {
    if cfg!(test) {
        return None;
    }
    let state = ewe::desktop::xdg::config_home().join("quickshell/icon-theme.json");
    let state = serde_json::from_slice(&std::fs::read(state).ok()?).ok()?;
    let app = ewe_app_core::eep::card(card)?;
    let icon = ewe_app_core::eep::entry_of(card)
        .and_then(|e| ewe::desktop::entry::find(&e))
        .and_then(|e| e.icon());
    painted(&state, icon.as_deref(), &app.id).filter(|f| f.is_file())
}

/// The file painted for `icon` (an entry's `Icon=` value), else for the icon eep
/// keeps under the app's id.
fn painted(state: &serde_json::Value, icon: Option<&str>, id: &str) -> Option<PathBuf> {
    let apps = state["apps"].as_object()?;
    let of_eep = |k: &&String| {
        let p = Path::new(k.as_str());
        k.contains("/eep/icons/") && p.file_stem().is_some_and(|s| s == id)
    };
    let file = icon
        .and_then(|i| apps.get(i))
        .or_else(|| apps.keys().find(of_eep).and_then(|k| apps.get(k)))?
        .as_str()?;
    if file.is_empty() || file.contains('/') {
        return None;
    }
    let dir = Path::new(state["dir"].as_str()?);
    dir.is_absolute()
        .then(|| dir.join("64x64/apps").join(format!("{file}.svg")))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOC: Names = Names("text-markdown", "text-x-generic");

    fn dot() -> Option<Handle> {
        Some(Handle::from_rgba(1, 1, vec![0, 0, 0, 255]))
    }

    #[test]
    fn another_size_stands_in_and_old_answers_are_dropped() {
        let mut c = Cache::default();
        c.used(16);
        c.landed(0, (DOC, 16), dot());
        assert!(c.stand_in(DOC, 64).is_some(), "the 16px one until 64 is in");
        assert!(c.stand_in(Names("folder", "folder"), 16).is_none());
        // a new theme: the last one's stands in, a late answer of its is dropped
        c.round += 1;
        c.before = std::mem::take(&mut c.drawn);
        c.landed(0, (DOC, 64), dot());
        assert!(c.drawn.is_empty());
        assert!(c.stand_in(DOC, 64).is_some());
        c.landed(1, (DOC, 64), None);
        assert_eq!(c.drawn.len(), 1, "no such icon in this theme: known");
    }

    #[test]
    fn only_the_last_sizes_are_kept() {
        let mut c = Cache::default();
        for px in 1..=SIZES_KEPT as u32 {
            c.used(px);
            c.landed(0, (DOC, px), dot());
        }
        c.used(1); // drawn again: not the oldest any more
        c.used(100);
        assert!(c.drawn.contains_key(&(DOC, 1)));
        assert!(!c.drawn.contains_key(&(DOC, 2)), "the oldest went");
        assert_eq!(c.drawn.len(), SIZES_KEPT - 1);
    }

    #[test]
    fn the_persons_folders_wear_their_own() {
        let home = Path::new("/home/x");
        let f = folders(
            "XDG_MUSIC_DIR=\"$HOME/Muzyka\"\nXDG_TEMPLATES_DIR=\"$HOME/\"\n",
            home,
            PathBuf::from("/Applications"),
        );
        assert_eq!(f.get(Path::new("/home/x/Muzyka")), Some(&"folder-music"));
        assert_eq!(
            f.get(Path::new("/Applications")),
            Some(&"folder-applications")
        );
        assert_eq!(f.get(home), Some(&"user-home"));
        assert_eq!(folder(Path::new("/nowhere/src")), "folder");
    }

    #[test]
    fn an_apps_icon_is_the_one_painted_for_its_entry() {
        let state = serde_json::json!({
            "dir": "/i/Ewe-8a6a0f70",
            "apps": {
                "gimp": "gimp",
                "/home/x/.local/share/eep/icons/blender.svg": "blender",
                "evil": "../../x",
            },
        });
        let file = |n: &str| Some(PathBuf::from(format!("/i/Ewe-8a6a0f70/64x64/apps/{n}.svg")));
        assert_eq!(painted(&state, Some("gimp"), "sys-gimp"), file("gimp"));
        assert_eq!(painted(&state, None, "blender"), file("blender"));
        assert_eq!(painted(&state, Some("mine"), "sys-mine"), None);
        assert_eq!(painted(&state, Some("evil"), "x"), None);
    }
}
