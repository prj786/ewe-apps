//! eep cards: `<Name>.eep` IS an app in Applications (`/Applications` since eep 0.5;
//! the contract: `eep/docs/CARD.md`). Two kinds are named so: a small TOML file
//! (`application/x-eep`) — a found app's, an app from the Nix cache, or one somebody
//! dropped there to have it installed — and an installed app's FOLDER, root's, with
//! its card inside (`card.toml`) next to the app's own files. ewe Files shows either as
//! its app — the card's `name`, no `.eep`, and the icon embedded in it — wherever it
//! sits, and never opens such a folder as a folder. Read only: nothing here ever
//! writes a card (eep does).
//!
//! [`card`] is what a listing row carries, cached per path + size + mtime so a folder
//! that is listed again (every `fs-changed`) reads no card twice; [`read_icon`] decodes
//! the embedded icon for the media server's `/app-icon` route. An unreadable card is
//! simply not an app: the caller shows the file. A folder that is not root's is not an
//! app either, whatever it holds ([`card_file`]).
//!
//! A card that arrives in Applications is an app that is still being installed:
//! [`AppCard::ready`] says whether eep has fetched it ([`fetched`]), and
//! [`read_activity`] reads how far eep is (its `activity.json`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use serde::{Deserialize, Serialize};

/// The largest card read at all: a 96 KB icon is 128 KB of base64, the rest is small.
pub const MAX_CARD_BYTES: u64 = 256 * 1024;
/// The largest icon a card carries (decoded bytes; eep's `ICON_MAX`).
pub const ICON_MAX: usize = 96 * 1024;
const ICON_B64_MAX: usize = ICON_MAX.div_ceil(3) * 4;
/// Cached cards; past this the cache starts over (a listing refills what it shows).
const CACHE_MAX: usize = 4096;
/// An installed app's card, inside its folder (`GIMP.eep/card.toml`, eep 0.5).
pub const BUNDLE_CARD: &str = "card.toml";
/// Whose an app's folder in Applications is: root's (eep's helper makes it). Anyone may
/// put a folder there (the folder is like `/tmp`); one of anybody else's is no app.
pub const BUNDLE_OWNER: u32 = 0;

/// What a listing row shows of a card.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AppCard {
    /// the display name (the card's `name`; never the file name)
    pub name: String,
    pub id: String,
    /// empty when the card has none
    pub version: String,
    /// `gui` | `cli` | `tool` (eep's), empty when the card has none
    pub kind: String,
    /// the card embeds an icon (`/app-icon` serves it)
    pub icon: bool,
    /// an app that was on the computer already (`source = "system"`: pacman, an
    /// AppImage, Steam…): its card shows or hides it, nothing is fetched
    pub system: bool,
    /// where a found app came from (`pacman`, `appimage`, `steam`…), else empty
    pub from: String,
    /// the app can start now. An eep app is ready once eep has fetched it: a card
    /// that just arrived in Applications is not, yet ([`fetched`]); an app's folder is
    pub ready: bool,
    /// an installed app's folder in Applications (root's), not a card file: it goes
    /// with `eep remove <id>`, never as a file — and is never a folder to go into
    pub bundle: bool,
}

/// The fields Files reads; every other field of the card is eep's and ignored.
#[derive(Deserialize)]
struct Raw {
    id: Option<String>,
    name: Option<String>,
    version: Option<String>,
    kind: Option<String>,
    source: Option<String>,
    from: Option<String>,
    out: Option<String>,
    entry: Option<String>,
    icon_type: Option<String>,
    icon_data: Option<String>,
}

/// An embedded icon: its type and the decoded bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Icon {
    pub mime: &'static str,
    pub bytes: Vec<u8>,
}

/// `Firefox.eep`, `x.EEP` — not `.eep` alone. Byte-wise, so any UTF-8 name is safe.
pub fn is_card_name(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() > 4 && b[b.len() - 4..].eq_ignore_ascii_case(b".eep")
}

fn icon_mime(icon_type: Option<&str>) -> Option<&'static str> {
    match icon_type? {
        "image/png" => Some("image/png"),
        "image/svg+xml" => Some("image/svg+xml"),
        _ => None,
    }
}

fn text(v: Option<String>) -> String {
    v.map(|s| s.trim().to_string()).unwrap_or_default()
}

fn raw(text: &str) -> Option<Raw> {
    toml::from_str::<Raw>(text).ok()
}

/// A card's text → what a row shows; `None` when it is no card (bad TOML, no `id` or
/// `name`). `ready` is as the text alone can say: a found app is, an eep app is
/// not until [`card`] has looked ([`fetched`]).
pub fn parse(card_text: &str) -> Option<AppCard> {
    parse_with_out(card_text).map(|(app, _)| app)
}

/// [`parse`], and the store path an eep app's card names (empty for a found app).
fn parse_with_out(card_text: &str) -> Option<(AppCard, String)> {
    let r = raw(card_text)?;
    let id = text(r.id);
    let name = text(r.name);
    if id.is_empty() || name.is_empty() {
        return None;
    }
    let icon = icon_mime(r.icon_type.as_deref()).is_some()
        && r.icon_data
            .as_deref()
            .is_some_and(|d| !d.trim().is_empty() && d.len() <= ICON_B64_MAX + 4);
    let system = r.source.as_deref().map(str::trim) == Some("system");
    let app = AppCard {
        name,
        id,
        version: text(r.version),
        kind: text(r.kind),
        icon,
        system,
        from: text(r.from),
        ready: system,
        bundle: false,
    };
    Some((app, text(r.out)))
}

/// Where eep keeps a link to the store path of every app it has installed:
/// `$XDG_STATE_HOME/eep/roots/<id>` (eep/docs/CARD.md, "While an app installs").
pub fn roots_dir() -> PathBuf {
    crate::xdg::state_home().join("eep/roots")
}

/// Whether eep has fetched the app a card names: its link in `roots` points at the
/// card's `out`. One `readlink`, so a listing asks every time.
///
/// `out` is a store path for an app from the Nix cache (the link's target IS it), and
/// for an AppImage (`source = "appimage"`, eep 0.4) a path relative to eep's own data
/// folder, `appimage/<id>/<key>` — a card is the same file on every computer, so it
/// names no home folder: the link's target ENDS with it.
pub fn fetched(roots: &Path, id: &str, out: &str) -> bool {
    let plain = !id.is_empty()
        && id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if !plain || out.is_empty() {
        return false;
    }
    let out = Path::new(out);
    std::fs::read_link(roots.join(id)).is_ok_and(|target| {
        if out.is_absolute() {
            target == out
        } else {
            // whole path components, and never a path that climbs
            !out.components()
                .any(|c| !matches!(c, std::path::Component::Normal(_)))
                && target.ends_with(out)
        }
    })
}

/// The embedded icon of a card's text: a PNG that starts like one, or an SVG.
pub fn parse_icon(card_text: &str) -> Option<Icon> {
    use base64::Engine;
    let r = raw(card_text)?;
    let mime = icon_mime(r.icon_type.as_deref())?;
    let data = r.icon_data?;
    let data = data.trim();
    if data.len() > ICON_B64_MAX + 4 {
        return None;
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .ok()?;
    if bytes.is_empty() || bytes.len() > ICON_MAX {
        return None;
    }
    let looks_right = match mime {
        "image/png" => bytes.starts_with(b"\x89PNG\r\n\x1a\n"),
        _ => bytes.windows(4).any(|w| w == b"<svg"),
    };
    looks_right.then_some(Icon { mime, bytes })
}

fn read_text(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_CARD_BYTES {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// The decoded icon of the card at `path` (a card file, or an app's folder).
pub fn read_icon(path: &Path) -> Option<Icon> {
    parse_icon(&read_text(&card_file(path, BUNDLE_OWNER)?)?)
}

/// The launcher entry an app's card names (`gimp.desktop`: a found app, an app
/// from Arch's repositories); `None` for the others.
pub fn entry_of(path: &Path) -> Option<String> {
    let entry = text(raw(&read_text(&card_file(path, BUNDLE_OWNER)?)?)?.entry);
    (!entry.is_empty() && !entry.contains('/')).then_some(entry)
}

/// Where the card of `path` is: `path` itself for a card file (`<Name>.eep`), and
/// `card.toml` inside an app's folder — a real folder (never a link) of `owner`'s
/// whose `card.toml` is a regular file of `owner`'s too. Two `lstat`s: the folder holds
/// the whole app and is never walked. `None` for any other name, and for a `.eep`
/// folder that is not an app.
pub fn card_file(path: &Path, owner: u32) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    if !is_card_name(&path.file_name()?.to_string_lossy()) {
        return None;
    }
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.is_dir() {
        // a card file, or a link to one (a link to a folder is no app: it reads as none)
        return Some(path.to_path_buf());
    }
    let card = path.join(BUNDLE_CARD);
    let inside = std::fs::symlink_metadata(&card).ok()?;
    (meta.uid() == owner && inside.is_file() && inside.uid() == owner).then_some(card)
}

/// An installed app's folder in Applications: one thing, the app — never listed,
/// entered, counted as a folder or started from unless it is root's.
pub fn is_app_folder(path: &Path) -> bool {
    card(path).is_some_and(|a| a.bundle)
}

/// Size, mtime (ns) and inode: a card that changed in any way is read again.
type Stamp = (u64, u128, u64);

fn stamp(meta: &std::fs::Metadata) -> Stamp {
    use std::os::unix::fs::MetadataExt;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    (meta.len(), mtime, meta.ino())
}

/// path → (what it was when read, the app and its store path or `None` for a broken
/// card)
type Cache = HashMap<PathBuf, (Stamp, Option<(AppCard, String)>)>;

static CARDS: LazyLock<Mutex<Cache>> = LazyLock::new(|| Mutex::new(HashMap::new()));

/// The app a card at `path` is (a card file, through a symlink too, or an app's
/// folder of root's), or `None` for any other file and for a card that cannot be read.
/// Cached per path, size and mtime; whether the app is ready is looked up every time
/// (it changes without the card changing).
pub fn card(path: &Path) -> Option<AppCard> {
    card_in(path, &roots_dir(), BUNDLE_OWNER)
}

/// [`card`] with eep's roots folder and the owner of app folders given (tests).
pub fn card_in(path: &Path, roots: &Path, owner: u32) -> Option<AppCard> {
    let (mut app, out) = card_with_out(path, owner)?;
    app.ready = app.system || app.bundle || fetched(roots, &app.id, &out);
    Some(app)
}

fn card_with_out(path: &Path, owner: u32) -> Option<(AppCard, String)> {
    let file = card_file(path, owner)?;
    let bundle = file != path;
    let meta = std::fs::metadata(&file).ok()?;
    if !meta.is_file() || meta.len() > MAX_CARD_BYTES {
        return None;
    }
    let key = stamp(&meta);
    if let Some((k, v)) = CARDS.lock().ok()?.get(path)
        && *k == key
    {
        return v.clone();
    }
    let value = std::fs::read_to_string(&file)
        .ok()
        .and_then(|t| parse_with_out(&t))
        .map(|(app, out)| (AppCard { bundle, ..app }, out));
    if let Ok(mut cache) = CARDS.lock() {
        if cache.len() >= CACHE_MAX {
            cache.clear();
        }
        cache.insert(path.to_path_buf(), (key, value.clone()));
    }
    value
}

/// What eep says about an app it is installing or updating right now (one entry of
/// its `activity.json`; eep/docs/CARD.md, "While an app installs").
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub id: String,
    pub name: String,
    /// the app's card in Applications (an install from a store has none until done)
    #[serde(default)]
    pub card: Option<String>,
    /// `install` | `update`
    pub what: String,
    /// `waiting` | `downloading` | `finishing` | `failed`
    pub state: String,
    /// bytes unpacked so far and in all (0 = not known yet)
    #[serde(default)]
    pub done: u64,
    #[serde(default)]
    pub total: u64,
    /// bytes the whole fetch downloads (0 = not known yet)
    #[serde(default)]
    pub download: u64,
    /// why it failed, in eep's words
    #[serde(default)]
    pub error: Option<String>,
    /// the eep that says so: an entry of one that is gone is not read
    #[serde(default, skip_serializing)]
    pid: u32,
}

#[derive(Deserialize)]
struct ActivityFile {
    eep_activity: u32,
    #[serde(default)]
    apps: Vec<Activity>,
}

/// The activity format this build reads.
const ACTIVITY_VERSION: u32 = 0;

/// Where eep says what it is fetching: `$XDG_RUNTIME_DIR/eep/activity.json`, or its
/// cache folder in a session without a runtime directory (eep's `paths.rs`).
pub fn activity_file() -> PathBuf {
    crate::xdg::runtime_dir()
        .map(|d| d.join("eep"))
        .unwrap_or_else(|| crate::xdg::cache_home().join("eep"))
        .join("activity.json")
}

/// What eep is installing right now: the entries of eeps that are still running
/// (none when there is no file, it is from a newer eep, or it cannot be read).
pub fn read_activity(file: &Path) -> Vec<Activity> {
    let Some(f) = std::fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice::<ActivityFile>(&b).ok())
    else {
        return Vec::new();
    };
    if f.eep_activity != ACTIVITY_VERSION {
        return Vec::new();
    }
    f.apps
        .into_iter()
        .filter(|a| Path::new(&format!("/proc/{}", a.pid)).exists())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const PNG_1PX: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";

    fn firefox(extra: &str) -> String {
        format!(
            "eep = 0\nid = \"firefox\"\nname = \"Firefox\"\nkind = \"gui\"\nversion = \"160.0.1\"\n\
             out = \"/nix/store/x-firefox\"\ninstalled = 2026-11-21T15:12:40Z\nbin = [\"firefox\"]\n{extra}"
        )
    }

    #[test]
    fn names() {
        assert!(is_card_name("Firefox.eep"));
        assert!(is_card_name("x.EEP"));
        assert!(is_card_name("Фото.eep"));
        assert!(!is_card_name(".eep"));
        assert!(!is_card_name("firefox.eep.txt"));
        assert!(!is_card_name("ёeep"));
        assert!(!is_card_name("eep"));
    }

    #[test]
    fn reads_name_and_icon() {
        let text = firefox(&format!(
            "icon_type = \"image/png\"\nicon_data = \"{PNG_1PX}\"\n"
        ));
        assert_eq!(
            parse(&text),
            Some(AppCard {
                name: "Firefox".into(),
                id: "firefox".into(),
                version: "160.0.1".into(),
                kind: "gui".into(),
                icon: true,
                system: false,
                from: String::new(),
                ready: false,
                bundle: false,
            })
        );
        let icon = parse_icon(&text).unwrap();
        assert_eq!(icon.mime, "image/png");
        assert!(icon.bytes.starts_with(b"\x89PNG"));

        let svg = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            b"<?xml version=\"1.0\"?><svg xmlns=\"http://www.w3.org/2000/svg\"/>",
        );
        let text = firefox(&format!(
            "icon_type = \"image/svg+xml\"\nicon_data = \"{svg}\"\n"
        ));
        assert_eq!(parse_icon(&text).unwrap().mime, "image/svg+xml");
    }

    #[test]
    fn no_icon_is_still_an_app() {
        let card = parse(&firefox("")).unwrap();
        assert_eq!(card.name, "Firefox");
        assert!(!card.icon);
        assert!(parse_icon(&firefox("")).is_none());
        // a type eep does not embed, or data that is not what it says: no icon
        let xpm = firefox(&format!(
            "icon_type = \"image/x-xpm\"\nicon_data = \"{PNG_1PX}\"\n"
        ));
        assert!(!parse(&xpm).unwrap().icon);
        assert!(parse_icon(&xpm).is_none());
        let fake = firefox("icon_type = \"image/png\"\nicon_data = \"bm90IGEgcG5n\"\n");
        assert!(parse(&fake).unwrap().icon, "checked when served");
        assert!(parse_icon(&fake).is_none());
        let garbage = firefox("icon_type = \"image/png\"\nicon_data = \"%%%\"\n");
        assert!(parse_icon(&garbage).is_none());
        let huge = firefox(&format!(
            "icon_type = \"image/png\"\nicon_data = \"{}\"\n",
            "A".repeat(ICON_B64_MAX + 8)
        ));
        assert!(!parse(&huge).unwrap().icon);
        assert!(parse_icon(&huge).is_none());
    }

    #[test]
    fn broken_cards_are_no_apps() {
        assert!(parse("").is_none());
        assert!(parse("this is = = not toml").is_none());
        assert!(parse("id = \"x\"\n").is_none(), "no name");
        assert!(parse("name = \"X\"\n").is_none(), "no id");
        assert!(parse("id = \"x\"\nname = \"   \"\n").is_none());
        assert!(parse("id = \"x\"\nname = 7\n").is_none());
        // unknown fields and a newer format version are fine
        let newer = parse("eep = 3\nid = \"x\"\nname = \" X \"\nsomething = { a = 1 }\n").unwrap();
        assert_eq!((newer.name.as_str(), newer.version.as_str()), ("X", ""));
    }

    #[test]
    fn cached_per_path_and_mtime() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Firefox.eep");
        std::fs::write(&path, firefox("")).unwrap();
        assert_eq!(card(&path).unwrap().name, "Firefox");
        // rewritten (new size): read again
        std::fs::write(
            &path,
            firefox("").replace("\"Firefox\"", "\"Firefox Nightly\""),
        )
        .unwrap();
        assert_eq!(card(&path).unwrap().name, "Firefox Nightly");
        std::fs::write(&path, "broken = = =").unwrap();
        assert!(card(&path).is_none());
        // another extension, a folder, a link to a card
        let txt = dir.path().join("Firefox.txt");
        std::fs::write(&txt, firefox("")).unwrap();
        assert!(card(&txt).is_none());
        std::fs::create_dir(dir.path().join("Dir.eep")).unwrap();
        assert!(card(&dir.path().join("Dir.eep")).is_none());
        let real = dir.path().join("real.eep");
        std::fs::write(&real, firefox("")).unwrap();
        let link = dir.path().join("Link.eep");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(card(&link).unwrap().id, "firefox");
        // too big to be a card
        let big = dir.path().join("Big.eep");
        std::fs::write(&big, vec![b'#'; MAX_CARD_BYTES as usize + 1]).unwrap();
        assert!(card(&big).is_none());
        assert!(read_icon(&big).is_none());
    }

    #[test]
    fn found_apps_are_ready_and_say_where_they_came_from() {
        let app = parse(
            "eep = 0\nid = \"sys-gimp\"\nname = \"GIMP\"\nsource = \"system\"\n\
             from = \"pacman\"\nentry = \"gimp.desktop\"\nversion = \"3.2.8-1\"\n",
        )
        .unwrap();
        assert!(app.system && app.ready);
        assert_eq!(app.from, "pacman");
        let eep = parse(&firefox("")).unwrap();
        assert!(!eep.system && !eep.ready && eep.from.is_empty());
    }

    #[test]
    fn an_eep_app_is_ready_once_its_root_links_to_the_cards_store_path() {
        let state = tempfile::tempdir().unwrap();
        let roots = state.path().join("eep/roots");
        std::fs::create_dir_all(&roots).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Firefox.eep");
        std::fs::write(&path, firefox("")).unwrap();
        let ready = || card_in(&path, &roots, BUNDLE_OWNER).unwrap().ready;
        assert!(!ready(), "just arrived: not fetched yet");
        // another version is installed: this card's app is not
        std::os::unix::fs::symlink("/nix/store/y-firefox-159", roots.join("firefox")).unwrap();
        assert!(!ready());
        std::fs::remove_file(roots.join("firefox")).unwrap();
        std::os::unix::fs::symlink("/nix/store/x-firefox", roots.join("firefox")).unwrap();
        assert!(ready(), "the same card, now fetched");
        // an id that is no id never reaches outside the roots; no store path, no app
        assert!(!fetched(&roots, "../firefox", "/nix/store/x-firefox"));
        assert!(!fetched(&roots, "firefox", ""));
    }

    #[test]
    fn an_appimage_app_is_ready_once_its_root_ends_with_the_cards_out() {
        let state = tempfile::tempdir().unwrap();
        let roots = state.path().join("eep/roots");
        std::fs::create_dir_all(&roots).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("Obsidian.eep");
        // what eep writes for an AppImage: no home folder in the card
        let text = "eep = 0\nid = \"obsidian\"\nname = \"Obsidian\"\nsource = \"appimage\"\n\
                    url = \"https://example.org/Obsidian.AppImage\"\n\
                    out = \"appimage/obsidian/e8c1169c4af66c31\"\ninstalled = 2026-11-23T10:00:00Z\n";
        std::fs::write(&path, text).unwrap();
        let app = || card_in(&path, &roots, BUNDLE_OWNER).unwrap();
        assert!(
            !app().system,
            "an AppImage card is eep's own app, not a found one"
        );
        assert!(!app().ready, "just arrived: not unpacked yet");
        let link = roots.join("obsidian");
        // another version of it is unpacked: this card's is not
        std::os::unix::fs::symlink(
            "/home/you/.local/share/eep/appimage/obsidian/0000000000000000",
            &link,
        )
        .unwrap();
        assert!(!app().ready);
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(
            "/home/you/.local/share/eep/appimage/obsidian/e8c1169c4af66c31",
            &link,
        )
        .unwrap();
        assert!(app().ready, "the same card, now unpacked");
        // whole components only, and never a path that climbs
        assert!(!fetched(&roots, "obsidian", "obsidian/e8c1169c4af66c31x"));
        assert!(!fetched(&roots, "obsidian", "c4af66c31"));
        assert!(!fetched(&roots, "obsidian", "../obsidian/e8c1169c4af66c31"));
    }

    /// An app's folder as eep's helper leaves it: `card.toml` and the app's own files.
    fn app_folder(apps: &Path, name: &str, card_text: &str) -> PathBuf {
        let dir = apps.join(name);
        std::fs::create_dir_all(dir.join("usr/bin")).unwrap();
        std::fs::write(dir.join("usr/bin/gimp"), "#!/bin/sh\n").unwrap();
        std::fs::write(dir.join(BUNDLE_CARD), card_text).unwrap();
        dir
    }

    fn uid_of(path: &Path) -> u32 {
        use std::os::unix::fs::MetadataExt;
        std::fs::metadata(path).unwrap().uid()
    }

    #[test]
    fn an_apps_folder_is_the_app_its_card_says() {
        let apps = tempfile::tempdir().unwrap();
        let roots = apps.path().join("roots");
        let text = format!(
            "eep = 0\nid = \"gimp\"\nname = \"GIMP\"\nkind = \"gui\"\nsource = \"arch\"\n\
             version = \"3.2.8-1\"\nicon_type = \"image/png\"\nicon_data = \"{PNG_1PX}\"\n"
        );
        let dir = app_folder(apps.path(), "GIMP.eep", &text);
        // (a test makes no folder of root's: the owner is whoever runs it)
        let root = uid_of(&dir);
        assert_eq!(card_file(&dir, root), Some(dir.join(BUNDLE_CARD)));
        let app = card_in(&dir, &roots, root).unwrap();
        assert_eq!(
            (app.name.as_str(), app.id.as_str(), app.version.as_str()),
            ("GIMP", "gimp", "3.2.8-1")
        );
        assert!(app.bundle && app.ready && !app.system && app.icon);
        let icon = parse_icon(&read_text(&card_file(&dir, root).unwrap()).unwrap()).unwrap();
        assert!(icon.bytes.starts_with(b"\x89PNG"));
        // a card file is no folder, wherever it is
        let file = apps.path().join("Kitty.eep");
        std::fs::write(
            &file,
            "id = \"sys-kitty\"\nname = \"Kitty\"\nsource = \"system\"\n",
        )
        .unwrap();
        assert_eq!(card_file(&file, root), Some(file.clone()));
        assert!(!card_in(&file, &roots, root).unwrap().bundle);
    }

    #[test]
    fn a_folder_that_is_not_roots_is_no_app() {
        let apps = tempfile::tempdir().unwrap();
        let roots = apps.path().join("roots");
        let text = "id = \"gimp\"\nname = \"GIMP\"\n";
        let dir = app_folder(apps.path(), "GIMP.eep", text);
        let someone_else = uid_of(&dir) + 1;
        assert!(card_file(&dir, someone_else).is_none());
        assert!(card_in(&dir, &roots, someone_else).is_none());
        let root = uid_of(&dir);
        // no card inside: a folder, nothing more
        let bare = apps.path().join("Bare.eep");
        std::fs::create_dir(&bare).unwrap();
        assert!(card_in(&bare, &roots, root).is_none());
        // a card that is a link (it could lead anywhere), or that is no card
        let linked = apps.path().join("Linked.eep");
        std::fs::create_dir(&linked).unwrap();
        std::os::unix::fs::symlink(dir.join(BUNDLE_CARD), linked.join(BUNDLE_CARD)).unwrap();
        assert!(card_in(&linked, &roots, root).is_none());
        let broken = app_folder(apps.path(), "Broken.eep", "not = = toml");
        assert!(card_in(&broken, &roots, root).is_none());
        // a link to an app's folder is not that app
        let link = apps.path().join("Link.eep");
        std::os::unix::fs::symlink(&dir, &link).unwrap();
        assert!(card_in(&link, &roots, root).is_none());
        // another name is never looked into
        let other = app_folder(apps.path(), "GIMP", text);
        assert!(card_file(&other, root).is_none());
    }

    #[test]
    fn a_dropped_card_that_becomes_its_folder_reads_anew() {
        // eep's helper moves the dropped card aside and puts the app's folder at its
        // name: the same path, another thing — the cache must not keep the card
        let apps = tempfile::tempdir().unwrap();
        let roots = apps.path().join("roots");
        let path = apps.path().join("GIMP.eep");
        std::fs::write(&path, "id = \"gimp\"\nname = \"GIMP\"\nsource = \"arch\"\n").unwrap();
        let root = uid_of(&path);
        let asked = card_in(&path, &roots, root).unwrap();
        assert!(!asked.bundle && !asked.ready, "a request, not an app yet");
        std::fs::remove_file(&path).unwrap();
        app_folder(
            apps.path(),
            "GIMP.eep",
            "id = \"gimp\"\nname = \"GIMP\"\nsource = \"arch\"\nversion = \"3.2.8-1\"\n",
        );
        let installed = card_in(&path, &roots, root).unwrap();
        assert!(installed.bundle && installed.ready);
        assert_eq!(installed.version, "3.2.8-1");
    }

    #[test]
    fn activity_is_read_from_live_eeps_only() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("activity.json");
        assert!(
            read_activity(&file).is_empty(),
            "no file: nothing in flight"
        );
        let me = std::process::id();
        std::fs::write(
            &file,
            format!(
                r#"{{"eep_activity":0,"updated":1763895000,"apps":[
                  {{"id":"blender","name":"Blender","card":"/Applications/Blender.eep",
                    "what":"install","state":"downloading","done":40,"total":100,"download":30,"pid":{me}}},
                  {{"id":"ghost","name":"Ghost","what":"install","state":"failed",
                    "error":"no connection","pid":{me}}},
                  {{"id":"gone","name":"Gone","what":"update","state":"waiting","pid":4000000000}}]}}"#
            ),
        )
        .unwrap();
        let now = read_activity(&file);
        assert_eq!(now.len(), 2, "the eep that is gone says nothing");
        assert_eq!(
            (
                now[0].id.as_str(),
                now[0].state.as_str(),
                now[0].done,
                now[0].total
            ),
            ("blender", "downloading", 40, 100)
        );
        assert_eq!(now[0].card.as_deref(), Some("/Applications/Blender.eep"));
        assert_eq!(now[1].error.as_deref(), Some("no connection"));
        // what the page gets: no pid
        let json = serde_json::to_value(&now[0]).unwrap();
        assert!(json.get("pid").is_none() && json["download"] == 30);
        // a newer format, or no JSON at all: nothing
        std::fs::write(&file, r#"{"eep_activity":7,"apps":[]}"#).unwrap();
        assert!(read_activity(&file).is_empty());
        std::fs::write(&file, "half a fi").unwrap();
        assert!(read_activity(&file).is_empty());
    }

    #[test]
    fn sample_cards_from_the_eep_build() {
        // the real cards eep-build makes, when the eep checkout sits next to this repo
        let dist = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../eep/dist");
        let Ok(releases) = std::fs::read_dir(&dist) else {
            return;
        };
        for release in releases.flatten() {
            let Ok(cards) = std::fs::read_dir(release.path().join("cards")) else {
                continue;
            };
            for c in cards.flatten() {
                let p = c.path();
                let app = card(&p).unwrap_or_else(|| panic!("{} is a card", p.display()));
                assert!(!app.name.ends_with(".eep"));
                if app.icon {
                    assert!(read_icon(&p).is_some(), "{} icon decodes", p.display());
                }
            }
        }
    }
}
