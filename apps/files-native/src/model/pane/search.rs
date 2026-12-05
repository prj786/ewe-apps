//! Search results as a mode of the pane (`search()` in pane.tsx): the hits are
//! the pane's rows while a search is shown, sorted and narrowed like a folder's;
//! the folder's own rows wait aside and come back with "Back to the folder"
//! (or Esc, or going anywhere). Search results are not a folder: a reload (F5,
//! a change on disk, an undo) leaves them as they are.
//!
//! The back end (`ewe-files-core::search`) walks on its own thread and streams
//! `search-results {id, window, items, done}` in batches of 40; each run has
//! its own [`Search`] (a new one stops nothing elsewhere) and dropping the run
//! — a new search, Back to the folder, closing the tab — stops its walk.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ewe::iced::Task;
use ewe::selection::Selection;
use ewe_files_core::search::Search;

use super::{Pane, PaneId};
use crate::app::Message;
use crate::model::entry::Row;
use crate::model::prefs::Prefs;

/// The kinds a search can ask for (the `kind` filter's values).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum KindFilter {
    #[default]
    Any,
    Folder,
    Image,
    Video,
    Audio,
    Document,
    Archive,
    Code,
}

impl KindFilter {
    pub const ALL: [KindFilter; 8] = [
        KindFilter::Any,
        KindFilter::Folder,
        KindFilter::Image,
        KindFilter::Video,
        KindFilter::Audio,
        KindFilter::Document,
        KindFilter::Archive,
        KindFilter::Code,
    ];

    /// What the back end matches (`SearchFilters.kind`).
    pub fn value(self) -> &'static str {
        match self {
            KindFilter::Any => "",
            KindFilter::Folder => "folder",
            KindFilter::Image => "image",
            KindFilter::Video => "video",
            KindFilter::Audio => "audio",
            KindFilter::Document => "document",
            KindFilter::Archive => "archive",
            KindFilter::Code => "code",
        }
    }

    /// The segment's word.
    pub fn label_id(self) -> &'static str {
        match self {
            KindFilter::Any => "files-search-anything",
            KindFilter::Folder => "files-search-folders",
            KindFilter::Image => "files-search-images",
            KindFilter::Video => "files-search-videos",
            KindFilter::Audio => "files-search-audio",
            KindFilter::Document => "files-search-documents",
            KindFilter::Archive => "files-search-archives",
            KindFilter::Code => "files-search-code",
        }
    }
}

/// The size filter's choices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub enum SizeFilter {
    #[default]
    Any,
    Small,
    Medium,
    Big,
}

impl SizeFilter {
    pub const ALL: [SizeFilter; 4] = [
        SizeFilter::Any,
        SizeFilter::Small,
        SizeFilter::Medium,
        SizeFilter::Big,
    ];
    const MB: u64 = 1024 * 1024;

    /// `[minSize, maxSize]` as search.tsx sent them (0 = no bound).
    pub fn bounds(self) -> (u64, u64) {
        match self {
            SizeFilter::Any => (0, 0),
            SizeFilter::Small => (0, Self::MB),
            SizeFilter::Medium => (Self::MB, 100 * Self::MB),
            SizeFilter::Big => (100 * Self::MB, 0),
        }
    }

    pub fn label_id(self) -> &'static str {
        match self {
            SizeFilter::Any => "files-search-any-size",
            SizeFilter::Small => "files-search-small",
            SizeFilter::Medium => "files-search-medium",
            SizeFilter::Big => "files-search-big",
        }
    }
}

/// "Modified": any time, today, this week, month, year (days back).
pub const DAYS: [u64; 5] = [0, 1, 7, 30, 365];

pub fn days_label_id(days: u64) -> &'static str {
    match days {
        1 => "files-search-today",
        7 => "files-search-week",
        30 => "files-search-month",
        365 => "files-search-year",
        _ => "files-search-any-time",
    }
}

/// What the search bar asks for.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Query {
    pub text: String,
    pub kind: KindFilter,
    pub days: u64,
    pub size: SizeFilter,
    pub hidden: bool,
}

impl Query {
    /// Nothing to look for: no words, any kind, any time, any size (`run()`
    /// returned without searching).
    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
            && self.kind == KindFilter::Any
            && self.days == 0
            && self.size == SizeFilter::Any
    }

    pub fn filters(&self) -> ewe_files_core::search::SearchFilters {
        let (min_size, max_size) = self.size.bounds();
        ewe_files_core::search::SearchFilters {
            query: self.text.trim().to_string(),
            kind: self.kind.value().to_string(),
            days: self.days,
            min_size,
            max_size,
            hidden: self.hidden,
        }
    }
}

/// Stops its search's walk when the last run holding it goes.
pub struct Stopper(Search);

impl Drop for Stopper {
    fn drop(&mut self) {
        self.0.stop();
    }
}

impl std::fmt::Debug for Stopper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Stopper")
    }
}

/// A search the pane shows.
#[derive(Debug, Clone)]
pub struct SearchRun {
    /// Tells this run's batches from an earlier one's (`window` in the event).
    pub seq: u64,
    /// The folder it searches from (Home for the Trash).
    pub root: PathBuf,
    pub query: Query,
    pub everywhere: bool,
    pub done: bool,
    /// The folder's rows, back when the search goes.
    folder: Vec<Row>,
    /// Held for its `Drop`: the walk stops with the last copy of the run.
    _stopper: Option<Arc<Stopper>>,
}

impl SearchRun {
    /// The `window` key its events carry: `search/<pane>/<seq>`.
    pub fn key(pane: PaneId, seq: u64) -> String {
        format!("search/{}/{seq}", pane.0)
    }

    /// The pane and run of an event's `window` key.
    pub fn parse_key(key: &str) -> Option<(PaneId, u64)> {
        let mut parts = key.strip_prefix("search/")?.split('/');
        let pane = parts.next()?.parse().ok()?;
        let seq = parts.next()?.parse().ok()?;
        Some((PaneId(pane), seq))
    }
}

impl Pane {
    /// The search shown, when one is.
    pub fn searching(&self) -> Option<&SearchRun> {
        self.search.as_ref()
    }

    /// Busy: listing, or a search still walking (the status line's spinner).
    pub fn busy(&self) -> bool {
        self.loading || self.search.as_ref().is_some_and(|s| !s.done)
    }

    /// Start showing a search of `query` from this folder (or everywhere): the
    /// rows empty, the folder's rows set aside, the walk started (folder
    /// searches; "everywhere" is the caller's `plocate` task). Returns the run's seq.
    pub fn start_search(&mut self, query: Query, everywhere: bool, home: &Path) -> u64 {
        self.seq += 1;
        let seq = self.seq;
        let root = if self.is_trash() || self.path.as_os_str().is_empty() {
            home.to_path_buf()
        } else {
            self.path.clone()
        };
        let folder = match self.search.take() {
            // a new search over a search: the folder is still the one set aside
            Some(old) => old.folder,
            None => std::mem::take(&mut self.entries),
        };
        let stopper = if everywhere {
            None
        } else {
            let search = Search::default();
            search.start(
                root.clone(),
                query.filters(),
                SearchRun::key(self.id, seq),
                crate::services::events::emitter(),
            );
            Some(Arc::new(Stopper(search)))
        };
        self.loading = false;
        self.entries.clear();
        self.rows.clear();
        self.selection = Selection::multi();
        self.listed = true;
        self.search = Some(SearchRun {
            seq,
            root,
            query,
            everywhere,
            done: false,
            folder,
            _stopper: stopper,
        });
        seq
    }

    /// A batch of hits for run `seq` (ignored when another run is shown).
    pub fn add_hits(&mut self, seq: u64, hits: Vec<Row>, done: bool, prefs: &Prefs) {
        let Some(run) = self.search.as_mut().filter(|r| r.seq == seq) else {
            return;
        };
        if done {
            run.done = true;
        }
        if hits.is_empty() {
            return;
        }
        self.entries.extend(hits);
        self.rebuild(prefs);
    }

    /// Back to the folder: its rows again at once, and a fresh listing for what
    /// changed meanwhile. Nothing when no search is shown.
    pub fn stop_search(&mut self, prefs: &Prefs, home: &Path) -> Task<Message> {
        let Some(run) = self.search.take() else {
            return Task::none();
        };
        self.entries = run.folder;
        self.selection = Selection::multi();
        self.rebuild(prefs);
        self.reload(prefs, home)
    }

    /// Rows that went away (trashed, deleted, moved): drop them from the hits.
    pub fn forget(&mut self, paths: &[PathBuf], prefs: &Prefs) {
        if self.search.is_none() || paths.is_empty() {
            return;
        }
        self.entries.retain(|r| !paths.contains(&r.path));
        self.rebuild(prefs);
    }
}

/// A hit as the back end serialised it (`fs::Entry` in camelCase) → a row.
pub fn row_from_json(v: &serde_json::Value) -> Option<Row> {
    let s = |k: &str| v.get(k).and_then(|x| x.as_str());
    let app = v.get("app").filter(|a| a.is_object()).map(|a| {
        let s = |k: &str| a.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let b = |k: &str| a.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
        ewe_app_core::eep::AppCard {
            name: s("name"),
            id: s("id"),
            version: s("version"),
            kind: s("kind"),
            icon: b("icon"),
            system: b("system"),
            from: s("from"),
            ready: b("ready"),
            bundle: b("bundle"),
        }
    });
    let entry = ewe_files_core::fs::Entry {
        name: s("name")?.to_string(),
        path: s("path")?.to_string(),
        kind: match s("kind") {
            Some("dir") => "dir",
            Some("link") => "link",
            Some("other") => "other",
            _ => "file",
        },
        dir: v.get("dir")?.as_bool()?,
        size: v.get("size").and_then(|x| x.as_u64()).unwrap_or(0),
        mtime: v.get("mtime").and_then(|x| x.as_i64()).unwrap_or(0),
        hidden: v.get("hidden").and_then(|x| x.as_bool()).unwrap_or(false),
        target: s("target").map(str::to_string),
        mode: v.get("mode").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
        app,
    };
    Some(Row::from_entry(entry))
}

/// `whereOf`: the folder a hit is in, as Home, `~/…` or the full path.
pub fn where_of(path: &Path, home: &Path) -> String {
    let parent = path.parent().unwrap_or(Path::new("/"));
    if parent == home {
        ewe::tr!("files-home")
    } else if let Ok(rest) = parent.strip_prefix(home) {
        format!("~/{}", rest.to_string_lossy())
    } else {
        parent.to_string_lossy().into_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<Row> {
        vec![
            Row::demo("/h/Documents", true, 0, 1),
            Row::demo("/h/a.txt", false, 10, 1),
        ]
    }

    #[test]
    fn a_search_sets_the_folder_aside_and_brings_it_back() {
        crate::i18n();
        let prefs = Prefs::default();
        let home = Path::new("/h");
        let mut pane = Pane::demo(PaneId(7), "/h", rows(), &prefs);
        let seq = pane.start_search(
            Query {
                text: "report".into(),
                ..Default::default()
            },
            true,
            home,
        );
        assert_eq!(pane.mode(), super::super::Mode::Search);
        assert!(pane.rows.is_empty());
        assert!(pane.busy());
        assert_eq!(pane.status(), "0 results… for “report” everywhere");
        pane.add_hits(
            seq,
            vec![Row::demo("/h/x/report.txt", false, 3, 1)],
            false,
            &prefs,
        );
        pane.add_hits(
            seq + 1,
            vec![Row::demo("/h/stale.txt", false, 3, 1)],
            true,
            &prefs,
        );
        assert_eq!(pane.rows.len(), 1, "an older run's batch is not ours");
        pane.add_hits(
            seq,
            vec![Row::demo("/h/report-2.txt", false, 3, 1)],
            true,
            &prefs,
        );
        assert_eq!(pane.status(), "2 results for “report” everywhere");
        assert!(!pane.busy());
        assert_eq!(pane.title(home, &[]), "Search: report");
        // F5 leaves the results; Esc goes back to the folder
        let _ = pane.reload(&prefs, home);
        assert_eq!(pane.rows.len(), 2);
        let mut p = prefs.clone();
        let _ = pane.update(super::super::Msg::Escape, &mut p, home);
        assert!(pane.searching().is_none());
        assert_eq!(pane.rows.len(), 2);
        assert_eq!(pane.rows[1].name, "a.txt");
    }

    #[test]
    fn hits_come_back_from_the_event_json() {
        let v = serde_json::json!({
            "name": "Firefox.eep", "path": "/h/Firefox.eep", "kind": "file", "dir": false,
            "size": 120, "mtime": 5, "hidden": false, "target": null, "mode": 420,
            "app": {"name": "Firefox", "id": "firefox", "version": "1", "kind": "gui",
                    "icon": true, "system": false, "from": "", "ready": true, "bundle": false}
        });
        let r = row_from_json(&v).unwrap();
        assert_eq!(r.display, "Firefox");
        assert_eq!(r.kind, crate::model::FileKind::App);
        assert_eq!(r.size, 120);
        assert!(row_from_json(&serde_json::json!({"name": "x"})).is_none());
    }

    #[test]
    fn where_reads_home_and_tilde() {
        crate::i18n();
        let home = Path::new("/home/a");
        assert_eq!(where_of(Path::new("/home/a/x.txt"), home), "Home");
        assert_eq!(
            where_of(Path::new("/home/a/Documents/x.txt"), home),
            "~/Documents"
        );
        assert_eq!(where_of(Path::new("/etc/x"), home), "/etc");
        assert_eq!(
            SearchRun::parse_key(&SearchRun::key(PaneId(3), 9)),
            Some((PaneId(3), 9))
        );
    }
}
