//! One folder view's state and what happens to it (the old `pane.tsx` without
//! the drawing): the path and its listing, the rows as shown (sorted, filtered),
//! the selection, history, the filter and the path field, loading and errors.
//! Trash and search results are modes of the same pane (phase 2 fills them in).

use std::path::{Path, PathBuf};

use ewe::iced::{Task, widget};
use ewe::selection::{Pick, Selection};
use ewe::widget::virtual_list;
use ewe_files_core::fs;

use super::entry::{Row, filter_rows, sort_rows};
use super::format::{Crumb, PathRoot, base_name, path_crumbs};
use super::kind::{Sort, View};
use super::prefs::{PrefPatch, Prefs, ViewPrefs, ZOOMS};
use crate::app::Message;

/// Search results as a mode of the pane (phase 2d, look).
pub mod search;

/// The special folder of the Trash place.
pub const TRASH: &str = "trash://";

/// A pane's id, unique in the process (watch keys and list ids use it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PaneId(pub u64);

/// What the pane shows: a folder, the Trash, or search results.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Folder,
    Trash,
    Search,
}

/// What a listing answers with, rows already built.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub path: PathBuf,
    pub parent: Option<PathBuf>,
    pub rows: Vec<Row>,
    pub writable: bool,
    pub free: Option<u64>,
}

/// Everything a pane does.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// Open a folder (a crumb, a place, a folder row, a typed path).
    Go(PathBuf),
    Back,
    Forward,
    Up,
    Home,
    /// F5: list again, keeping the selection.
    Reload,
    /// The list or grid picked rows (click, arrows, Space, Ctrl+A).
    Pick(Pick),
    /// Enter or a double click on row `index`.
    Activate(usize),
    /// Open the rows that are selected (Enter from outside the list).
    OpenSelected,
    /// Ctrl+A from outside the list.
    SelectAll,
    /// Typed into the filter.
    Filter(String),
    /// The filter button (medium and narrow toolbars): show the field.
    FilterOpen,
    /// Esc in the filter, or its clear button.
    FilterClear,
    /// Enter in the filter: select the first row and open it.
    FilterSubmit,
    /// A letter typed over the list: filter by it (type-ahead).
    TypeAhead(String),
    /// Ctrl+L or a click on the crumbs' background: edit the path.
    EditPath,
    PathInput(String),
    PathSubmit,
    PathCancel,
    SetView(View),
    SetSort(Sort),
    /// A column header: sort by it, or flip the order when it already sorts.
    SortColumn(Sort),
    ToggleDesc,
    ToggleHidden,
    /// Ctrl+= / Ctrl+-: one zoom step.
    Zoom(i8),
    ZoomReset,
    /// Esc: stop a search, else clear the filter, else the selection.
    Escape,
    /// The listing came back (`seq` tells an old answer from the current one).
    Listed(u64, Result<Listed, String>),
    /// The folder changed on disk.
    Changed,
    /// New folder — phase 2 (ops) fills it in; the button is wired.
    NewFolder,
}

/// One folder view.
#[derive(Debug)]
pub struct Pane {
    pub id: PaneId,
    pub path: PathBuf,
    /// The rows the folder holds (unsorted, unfiltered), once listed.
    entries: Vec<Row>,
    /// The rows as shown: filtered, then sorted.
    pub rows: Vec<Row>,
    pub selection: Selection,
    pub parent: Option<PathBuf>,
    pub writable: bool,
    pub free: Option<u64>,
    pub listed: bool,
    pub loading: bool,
    pub error: Option<String>,
    pub history: Vec<PathBuf>,
    pub hist_index: usize,
    pub filter: String,
    pub filter_open: bool,
    /// The path field's text while it is being edited.
    pub editing_path: Option<String>,
    /// Rows to select once the listing is in.
    pending_select: Vec<PathBuf>,
    seq: u64,
    /// The search shown instead of the folder ([`search`]).
    pub search: Option<search::SearchRun>,
}

impl Pane {
    pub fn new(id: PaneId, path: PathBuf) -> Pane {
        Pane {
            id,
            path,
            entries: Vec::new(),
            rows: Vec::new(),
            selection: Selection::multi(),
            parent: None,
            writable: false,
            free: None,
            listed: false,
            loading: false,
            error: None,
            history: Vec::new(),
            hist_index: 0,
            filter: String::new(),
            filter_open: false,
            editing_path: None,
            pending_select: Vec::new(),
            seq: 0,
            search: None,
        }
    }

    /// A pane with these rows already in (tests, screenshots: no task runs).
    pub fn demo(id: PaneId, path: &str, rows: Vec<Row>, prefs: &Prefs) -> Pane {
        let mut p = Pane::new(id, PathBuf::from(path));
        p.history.push(p.path.clone());
        p.entries = rows;
        p.listed = true;
        p.writable = true;
        p.free = Some(14_800_000_000);
        p.rebuild(prefs);
        p
    }

    pub fn mode(&self) -> Mode {
        if self.search.is_some() {
            Mode::Search
        } else if self.path.as_os_str() == TRASH {
            Mode::Trash
        } else {
            Mode::Folder
        }
    }

    pub fn is_trash(&self) -> bool {
        self.path.as_os_str() == TRASH
    }

    /// The id of the pane's list or grid (`virtual_list::scroll_to`).
    pub fn list_id(&self) -> widget::Id {
        widget::Id::from(format!("pane-list-{}", self.id.0))
    }

    /// The id of the pane's filter field.
    pub fn filter_id(&self) -> widget::Id {
        widget::Id::from(format!("pane-filter-{}", self.id.0))
    }

    /// The id of the pane's path field.
    /// The id of the crumbs' strip (snapped to its end after a listing).
    pub fn crumbs_id(&self) -> widget::Id {
        widget::Id::from(format!("pane-crumbs-{}", self.id.0))
    }

    pub fn path_id(&self) -> widget::Id {
        widget::Id::from(format!("pane-path-{}", self.id.0))
    }

    pub fn prefs(&self, prefs: &Prefs) -> ViewPrefs {
        prefs.view_for(&self.path.to_string_lossy())
    }

    pub fn can_back(&self) -> bool {
        self.hist_index > 0
    }

    pub fn can_forward(&self) -> bool {
        self.hist_index + 1 < self.history.len()
    }

    pub fn can_up(&self) -> bool {
        self.path != Path::new("/")
    }

    /// The rows that are selected, in order.
    pub fn selected(&self) -> Vec<&Row> {
        self.selection
            .selected()
            .filter_map(|i| self.rows.get(i))
            .collect()
    }

    /// The paths that are selected.
    pub fn selected_paths(&self) -> Vec<PathBuf> {
        self.selected()
            .into_iter()
            .map(|r| r.path.clone())
            .collect()
    }

    /// The one selected row, when exactly one is.
    pub fn only_selected(&self) -> Option<&Row> {
        self.selection.only().and_then(|i| self.rows.get(i))
    }

    pub fn crumbs(&self, home: &Path, roots: &[PathRoot]) -> Vec<Crumb> {
        if self.is_trash() {
            Vec::new()
        } else {
            path_crumbs(&self.path, home, roots)
        }
    }

    /// The tab's title for this path (`titleFor`).
    pub fn title(&self, home: &Path, place_labels: &[(PathBuf, String)]) -> String {
        if let Some(s) = &self.search {
            return ewe::tr!(
                "files-search-title",
                query = s.query.text.trim().to_string()
            );
        }
        if self.path == home {
            return ewe::tr!("files-home");
        }
        if self.path == Path::new("/") {
            return ewe::tr!("files-file-system");
        }
        if self.is_trash() {
            return ewe::tr!("files-trash");
        }
        place_labels
            .iter()
            .find(|(p, _)| *p == self.path)
            .map(|(_, l)| l.clone())
            .unwrap_or_else(|| base_name(&self.path))
    }

    /// Sort and filter the entries again (prefs or filter changed), keeping the
    /// selection by path.
    pub fn rebuild(&mut self, prefs: &Prefs) {
        let vp = self.prefs(prefs);
        let was: Vec<PathBuf> = self.selected_paths();
        let anchor = self
            .selection
            .anchor()
            .and_then(|i| self.rows.get(i))
            .map(|r| r.path.clone());
        let focus = self
            .selection
            .focus()
            .and_then(|i| self.rows.get(i))
            .map(|r| r.path.clone());
        let mut rows = filter_rows(self.entries.iter(), &self.filter);
        sort_rows(&mut rows, vp.sort, vp.desc);
        self.rows = rows;
        self.reselect(&was, anchor.as_deref(), focus.as_deref());
    }

    fn index_of(&self, path: &Path) -> Option<usize> {
        self.rows.iter().position(|r| r.path == path)
    }

    /// Select these paths again in the new rows (the anchor and cursor too).
    fn reselect(&mut self, paths: &[PathBuf], anchor: Option<&Path>, focus: Option<&Path>) {
        let mut sel = Selection::multi();
        let mut first = None;
        for p in paths {
            if let Some(i) = self.index_of(p) {
                sel.set(i, true);
                first.get_or_insert(i);
            }
        }
        let anchor = anchor.and_then(|p| self.index_of(p)).or(first);
        let focus = focus.and_then(|p| self.index_of(p)).or(anchor);
        if let Some(a) = anchor {
            // the anchor is where a Shift range starts: re-arm it without
            // changing the set
            let keep: Vec<usize> = sel.selected().collect();
            sel.select_only(a);
            for i in keep {
                sel.set(i, true);
            }
        }
        sel.set_focus(focus);
        self.selection = sel;
    }

    /// Select exactly these paths (a launch's `--select=`, Up's "where we came from").
    pub fn select_paths(&mut self, paths: &[PathBuf]) -> Task<Message> {
        if !self.listed {
            self.pending_select = paths.to_vec();
            return Task::none();
        }
        self.reselect(paths, paths.first().map(PathBuf::as_path), None);
        match self.selection.first() {
            Some(i) => virtual_list::scroll_to(self.list_id(), i),
            None => Task::none(),
        }
    }

    /// The task that lists `path` (the answer is `Msg::Listed`).
    fn list_task(&mut self, path: PathBuf, hidden: bool, home: PathBuf) -> Task<Message> {
        self.seq += 1;
        let seq = self.seq;
        let id = self.id;
        self.loading = true;
        ewe::desktop::blocking(move || {
            if ewe_app_core::eep::is_app_folder(&path) {
                return Err(ewe::tr!("files-app-not-folder"));
            }
            ewe_files_core::places::ensure_apps_dir(
                &path,
                &ewe_files_core::places::system_apps_dir(&home),
            );
            fs::list(&path, hidden)
                .map_err(|e| fs::error_message(&e))
                .map(|l| {
                    let rows: Vec<Row> = l.entries.into_iter().map(Row::from_entry).collect();
                    // the first frame has its folders and file types in it
                    crate::services::icons::warm(&rows);
                    Listed {
                        path: PathBuf::from(l.path),
                        parent: l.parent.map(PathBuf::from),
                        rows,
                        writable: l.writable,
                        free: l.free,
                    }
                })
        })
        .map(move |r| Message::Pane(id, Msg::Listed(seq, r)))
    }

    /// Go to `path`: list it, and push it on the history when `push`.
    pub fn go(&mut self, path: PathBuf, push: bool, prefs: &Prefs, home: &Path) -> Task<Message> {
        let path = if path.as_os_str() == TRASH {
            path
        } else {
            fs::normalize(&fs::expand(&path.to_string_lossy(), home))
        };
        let changed = path != self.path;
        // going anywhere leaves search results (and stops the walk)
        self.search = None;
        self.path = path.clone();
        self.error = None;
        if changed {
            self.filter.clear();
            self.filter_open = false;
            self.editing_path = None;
            self.selection = Selection::multi();
            self.entries.clear();
            self.rows.clear();
            self.listed = false;
            if push {
                self.history.truncate(self.hist_index + 1);
                self.history.push(path.clone());
                self.hist_index = self.history.len() - 1;
            }
        } else if self.history.is_empty() {
            self.history.push(path.clone());
            self.hist_index = 0;
        }
        if self.is_trash() {
            crate::services::watch::set(self.id, None);
            return self.trash_task();
        }
        let vp = self.prefs(prefs);
        crate::services::icons::expect(match vp.view {
            View::Grid => crate::view::pane::grid::picture_side(vp.zoom as f32),
            View::List => ewe::theme::tokens().size.icon_md,
        });
        let hidden = prefs.hidden || vp.hidden;
        self.list_task(path, hidden, home.to_path_buf())
    }

    /// The task that lists every trash (`trash::list`: the home trash and each
    /// mount's); the answer is `Msg::Listed` like a folder's.
    fn trash_task(&mut self) -> Task<Message> {
        self.seq += 1;
        let seq = self.seq;
        let id = self.id;
        self.loading = true;
        ewe::desktop::blocking(move || {
            let env = ewe_files_core::trash::TrashEnv::system(&ewe_app_core::xdg::data_home());
            Ok(Listed {
                path: PathBuf::from(TRASH),
                parent: None,
                rows: ewe_files_core::trash::list(&env)
                    .into_iter()
                    .map(Row::from_trash)
                    .collect(),
                writable: false,
                free: None,
            })
        })
        .map(move |r| Message::Pane(id, Msg::Listed(seq, r)))
    }

    /// Drop rows that are gone (trashed, deleted, moved away) without waiting
    /// for the listing (`forget(paths)` in pane.tsx).
    pub fn forget(&mut self, paths: &[PathBuf], prefs: &Prefs) {
        if paths.is_empty() {
            return;
        }
        let before = self.entries.len();
        self.entries.retain(|r| !paths.contains(&r.path));
        if self.entries.len() != before {
            self.rebuild(prefs);
        }
    }

    /// List the folder again and select `paths` once it is in (a new archive,
    /// what was just unpacked).
    pub fn reload_selecting(
        &mut self,
        paths: Vec<PathBuf>,
        prefs: &Prefs,
        home: &Path,
    ) -> Task<Message> {
        self.pending_select = paths;
        self.listed = false;
        self.reload(prefs, home)
    }

    /// List the folder again, keeping the selection and the scroll.
    pub fn reload(&mut self, prefs: &Prefs, home: &Path) -> Task<Message> {
        if self.is_trash() {
            return self.trash_task();
        }
        if self.path.as_os_str().is_empty() || self.search.is_some() {
            return Task::none();
        }
        let hidden = prefs.hidden || self.prefs(prefs).hidden;
        self.list_task(self.path.clone(), hidden, home.to_path_buf())
    }

    fn step_history(&mut self, delta: i64, prefs: &Prefs, home: &Path) -> Task<Message> {
        let i = self.hist_index as i64 + delta;
        if i < 0 || i as usize >= self.history.len() {
            return Task::none();
        }
        self.hist_index = i as usize;
        let target = self.history[self.hist_index].clone();
        self.go(target, false, prefs, home)
    }

    /// What a row opens as: a folder to go into, or a file for the default app.
    pub fn open_row(&mut self, index: usize, prefs: &Prefs, home: &Path) -> Task<Message> {
        let Some(row) = self.rows.get(index).cloned() else {
            return Task::none();
        };
        if row.dir {
            return self.go(row.path, true, prefs, home);
        }
        // an eep card (or an app's folder) is an app, an AppImage asks eep or runs:
        // the devices area opens those
        if row.app.is_some() || row.name.to_ascii_lowercase().ends_with(".appimage") {
            return Task::done(Message::Devices(crate::view::devices::Msg::OpenApp {
                pane: self.id,
                path: row.path,
            }));
        }
        let path = row.path;
        Task::done(Message::OpenFile(path))
    }

    /// Handle a message. `prefs` are the app's (a view change writes them); the
    /// caller saves them when `update` says so.
    pub fn update(&mut self, msg: Msg, prefs: &mut Prefs, home: &Path) -> (Task<Message>, bool) {
        let mut prefs_changed = false;
        let key = self.path.to_string_lossy().into_owned();
        let task = match msg {
            Msg::Go(path) => self.go(path, true, prefs, home),
            Msg::Back => self.step_history(-1, prefs, home),
            Msg::Forward => self.step_history(1, prefs, home),
            Msg::Up => {
                let parent = if self.is_trash() {
                    Some(home.to_path_buf())
                } else {
                    self.parent
                        .clone()
                        .or_else(|| self.path.parent().map(Path::to_path_buf))
                };
                match parent {
                    Some(parent) => {
                        let from = self.path.clone();
                        let task = self.go(parent, true, prefs, home);
                        self.pending_select = vec![from];
                        task
                    }
                    None => Task::none(),
                }
            }
            Msg::Home => self.go(home.to_path_buf(), true, prefs, home),
            Msg::Reload | Msg::Changed => self.reload(prefs, home),
            Msg::Pick(pick) => {
                self.selection.apply(pick);
                Task::none()
            }
            Msg::Activate(index) => self.open_row(index, prefs, home),
            Msg::OpenSelected => match self.selection.first() {
                Some(i) => self.open_row(i, prefs, home),
                None => Task::none(),
            },
            Msg::SelectAll => {
                self.selection.select_all(self.rows.len());
                Task::none()
            }
            Msg::Filter(text) => {
                self.filter = text;
                self.rebuild(prefs);
                Task::none()
            }
            Msg::FilterOpen => {
                self.filter_open = true;
                ewe::focus::to(self.filter_id())
            }
            Msg::FilterClear => {
                let had = !self.filter.is_empty();
                self.filter.clear();
                self.filter_open = false;
                if had {
                    self.rebuild(prefs);
                }
                ewe::focus::to(self.list_id())
            }
            Msg::FilterSubmit => {
                if self.rows.is_empty() {
                    return (Task::none(), false);
                }
                self.selection.select_only(0);
                self.open_row(0, prefs, home)
            }
            Msg::TypeAhead(text) => {
                self.filter_open = true;
                self.filter.push_str(&text);
                self.rebuild(prefs);
                Task::batch([
                    ewe::focus::to(self.filter_id()),
                    ewe::iced::advanced::widget::operate(
                        ewe::iced::advanced::widget::operation::text_input::move_cursor_to_end(
                            self.filter_id(),
                        ),
                    ),
                ])
            }
            Msg::EditPath => {
                self.editing_path = Some(if self.is_trash() {
                    String::new()
                } else {
                    self.path.to_string_lossy().into_owned()
                });
                ewe::focus::to(self.path_id())
            }
            Msg::PathInput(text) => {
                if self.editing_path.is_some() {
                    self.editing_path = Some(text);
                }
                Task::none()
            }
            Msg::PathSubmit => match self.editing_path.take() {
                Some(text) => {
                    let text = text.trim();
                    let target = if text.is_empty() {
                        "~".to_string()
                    } else {
                        text.to_string()
                    };
                    self.go(PathBuf::from(target), true, prefs, home)
                }
                None => Task::none(),
            },
            Msg::PathCancel => {
                self.editing_path = None;
                Task::none()
            }
            Msg::SetView(v) => {
                prefs.set(&key, PrefPatch::view(v));
                prefs_changed = true;
                Task::none()
            }
            Msg::SetSort(s) => {
                prefs.set(&key, PrefPatch::sort(s));
                prefs_changed = true;
                self.rebuild(prefs);
                Task::none()
            }
            Msg::SortColumn(s) => {
                let vp = self.prefs(prefs);
                if vp.sort == s {
                    prefs.set(&key, PrefPatch::desc(!vp.desc));
                } else {
                    prefs.set(
                        &key,
                        PrefPatch {
                            sort: Some(s),
                            desc: Some(false),
                            ..Default::default()
                        },
                    );
                }
                prefs_changed = true;
                self.rebuild(prefs);
                Task::none()
            }
            Msg::ToggleDesc => {
                let vp = self.prefs(prefs);
                prefs.set(&key, PrefPatch::desc(!vp.desc));
                prefs_changed = true;
                self.rebuild(prefs);
                Task::none()
            }
            Msg::ToggleHidden => {
                let vp = self.prefs(prefs);
                prefs.set(&key, PrefPatch::hidden(!vp.hidden));
                prefs_changed = true;
                self.reload(prefs, home)
            }
            Msg::Zoom(delta) => {
                let vp = self.prefs(prefs);
                let i = ZOOMS.iter().position(|z| *z == vp.zoom).unwrap_or(2) as i64 + delta as i64;
                let i = i.clamp(0, ZOOMS.len() as i64 - 1) as usize;
                prefs.set(&key, PrefPatch::zoom(ZOOMS[i]));
                prefs_changed = true;
                Task::none()
            }
            Msg::ZoomReset => {
                prefs.set(&key, PrefPatch::zoom(super::prefs::DEFAULT_ZOOM));
                prefs_changed = true;
                Task::none()
            }
            Msg::Escape => {
                if self.editing_path.is_some() {
                    self.editing_path = None;
                } else if self.search.is_some() {
                    return (self.stop_search(prefs, home), false);
                } else if !self.filter.is_empty() || self.filter_open {
                    self.filter.clear();
                    self.filter_open = false;
                    self.rebuild(prefs);
                } else {
                    self.selection.clear();
                }
                Task::none()
            }
            Msg::Listed(seq, result) => {
                if seq != self.seq {
                    return (Task::none(), false);
                }
                self.loading = false;
                match result {
                    Ok(l) => {
                        self.error = None;
                        self.path = l.path;
                        self.parent = l.parent;
                        self.writable = l.writable;
                        self.free = l.free;
                        self.entries = l.rows;
                        self.listed = true;
                        self.rebuild(prefs);
                        if !self.is_trash() {
                            crate::services::watch::set(self.id, Some(&self.path));
                        }
                        ewe_app_core::trace::mark("listed");
                        let pending = std::mem::take(&mut self.pending_select);
                        let reveal = if pending.is_empty() {
                            Task::none()
                        } else {
                            self.select_paths(&pending)
                        };
                        // a deep path keeps its end in view: the folder you are in
                        let end = ewe::iced::advanced::widget::operate(
                            ewe::iced::advanced::widget::operation::scrollable::snap_to(
                                self.crumbs_id(),
                                ewe::iced::advanced::widget::operation::scrollable::RelativeOffset {
                                    x: Some(1.0),
                                    y: None,
                                },
                            ),
                        );
                        Task::batch([reveal, end, Task::done(Message::Listed)])
                    }
                    Err(e) => {
                        self.error = Some(e);
                        self.entries.clear();
                        self.rows.clear();
                        self.listed = false;
                        self.selection = Selection::multi();
                        crate::services::watch::set(self.id, None);
                        Task::none()
                    }
                }
            }
            Msg::NewFolder => Task::done(Message::Ops(crate::view::ops::Msg::NewFolder(self.id))),
        };
        (task, prefs_changed)
    }

    /// The status line (`status()` in pane.tsx): "9 folders, 6 files · 1 selected
    /// (1.5 GB) · 14.8 GB free".
    pub fn status(&self) -> String {
        use super::format::{format_bytes, plural};
        if let Some(s) = &self.search {
            return ewe::tr!(
                "files-search-status",
                count = self.rows.len(),
                running = if s.done { "no" } else { "yes" },
                query = s.query.text.trim().to_string(),
                everywhere = if s.everywhere { "yes" } else { "no" }
            );
        }
        if !self.listed && !self.is_trash() {
            return String::new();
        }
        let folders = self.rows.iter().filter(|r| r.dir).count();
        let files = self.rows.len() - folders;
        let counts: Vec<String> = [(folders, "files-folder-one"), (files, "files-file-one")]
            .into_iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, id)| plural(n, &ewe::tr!(id)))
            .collect();
        let mut parts = vec![if counts.is_empty() {
            if self.is_trash() {
                ewe::tr!("files-trash-empty")
            } else {
                ewe::tr!("files-empty")
            }
        } else {
            counts.join(", ")
        }];
        let sel = self.selected();
        if !sel.is_empty() {
            let bytes: u64 = sel.iter().filter(|r| !r.dir).map(|r| r.size).sum();
            let mut s = ewe::tr!("files-selected", count = sel.len());
            if bytes > 0 {
                s = format!("{s} ({})", format_bytes(bytes));
            }
            parts.push(s);
        }
        if let Some(free) = self.free {
            parts.push(ewe::tr!("files-free", size = format_bytes(free)));
        }
        parts.join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<Row> {
        vec![
            Row::demo("/h/Desktop", true, 0, 1),
            Row::demo("/h/Documents", true, 0, 1),
            Row::demo("/h/b.txt", false, 20, 1),
            Row::demo("/h/a.txt", false, 10, 1),
        ]
    }

    #[test]
    fn a_pane_sorts_filters_and_keeps_its_selection() {
        crate::i18n();
        let mut prefs = Prefs::default();
        let mut pane = Pane::demo(PaneId(1), "/h", rows(), &prefs);
        assert_eq!(pane.rows[2].name, "a.txt");
        pane.selection.select_only(2);
        let (_, changed) = pane.update(Msg::SortColumn(Sort::Name), &mut prefs, Path::new("/h"));
        assert!(changed);
        assert!(pane.prefs(&prefs).desc);
        assert_eq!(
            pane.selected()[0].name,
            "a.txt",
            "the selection follows the row"
        );
        let _ = pane.update(Msg::Filter("b".into()), &mut prefs, Path::new("/h"));
        let names: Vec<&str> = pane.rows.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(names, ["b.txt"]);
        assert!(pane.selection.is_empty());
        let _ = pane.update(Msg::Escape, &mut prefs, Path::new("/h"));
        assert_eq!(pane.rows.len(), 4);
    }

    #[test]
    fn the_status_line_reads_like_the_old_one() {
        crate::i18n();
        let prefs = Prefs::default();
        let mut pane = Pane::demo(PaneId(1), "/h", rows(), &prefs);
        assert_eq!(pane.status(), "2 folders, 2 files · 14.8 GB free");
        pane.selection.select_only(3);
        assert_eq!(
            pane.status(),
            "2 folders, 2 files · 1 selected (20 B) · 14.8 GB free"
        );
        pane.selection.select_all(4);
        assert_eq!(
            pane.status(),
            "2 folders, 2 files · 4 selected (30 B) · 14.8 GB free"
        );
        let empty = Pane::demo(PaneId(2), "/e", vec![], &prefs);
        assert_eq!(empty.status(), "Empty · 14.8 GB free");
    }

    #[test]
    fn history_walks_back_and_forward() {
        crate::i18n();
        let mut prefs = Prefs::default();
        let home = Path::new("/h");
        let mut pane = Pane::demo(PaneId(1), "/h", rows(), &prefs);
        let _ = pane.update(Msg::Go(PathBuf::from("/h/Documents")), &mut prefs, home);
        assert_eq!(pane.path, PathBuf::from("/h/Documents"));
        assert!(pane.can_back());
        let _ = pane.update(Msg::Back, &mut prefs, home);
        assert_eq!(pane.path, PathBuf::from("/h"));
        assert!(pane.can_forward());
        let _ = pane.update(Msg::Forward, &mut prefs, home);
        assert_eq!(pane.path, PathBuf::from("/h/Documents"));
        let _ = pane.update(Msg::Up, &mut prefs, home);
        assert_eq!(pane.path, PathBuf::from("/h"));
        assert_eq!(pane.history.len(), 3);
    }

    #[test]
    fn zoom_steps_through_the_table() {
        let mut prefs = Prefs::default();
        let mut pane = Pane::demo(PaneId(1), "/h", vec![], &prefs);
        let _ = pane.update(Msg::Zoom(1), &mut prefs, Path::new("/h"));
        assert_eq!(pane.prefs(&prefs).zoom, 112);
        for _ in 0..9 {
            let _ = pane.update(Msg::Zoom(-1), &mut prefs, Path::new("/h"));
        }
        assert_eq!(pane.prefs(&prefs).zoom, 64);
        let _ = pane.update(Msg::ZoomReset, &mut prefs, Path::new("/h"));
        assert_eq!(pane.prefs(&prefs).zoom, 96);
    }
}
