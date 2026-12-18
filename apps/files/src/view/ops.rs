//! **Operations** (phase 2a): the queue (`ewe-files-core::ops`) and its panel
//! popover under the toolbar button, name clashes, undo, the files clipboard,
//! the Trash view, New folder / file (+ templates), inline rename and Rename
//! many, Move to Trash / Delete forever with their confirmations — what
//! `App.tsx`, `ops-panel.tsx`, `dialogs.tsx` (Conflict, Confirm, Rename many)
//! and `pane.tsx` (the rename field, the Trash mode) did.
//!
//! - [`State`] owns ONE `Ops` made with `events::emitter()`; its `op-progress`
//!   events land in [`on_event`] and keep [`State::jobs`] (the queue as last
//!   reported). Jobs run on their own threads whether a panel is open or not.
//! - Every file-system call is a `Task` (`ewe::desktop::blocking`); starting a
//!   job too (the Trash's mounts are read for it).
//! - The panel ([`panel`]) and the button ([`button`]) are per window: a job
//!   carries the window that started it, as the old page's did.
//! - A job waiting on a clash shows [`conflict`] over its window
//!   (`view/mod.rs`), and the keys are held while it is open ([`intercept`]).

mod batch;
mod dialogs;
mod job;
mod panel;
mod watch;

pub use batch::{Case, Rule};
pub use dialogs::{Confirm, RenameMany};
pub use job::{BarTone, Clash, Job, JobState};

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ewe::app::Core;
use ewe::iced::advanced::widget::operation;
use ewe::iced::{Task, widget, window};
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::toast;
use ewe_files_core::fs;
use ewe_files_core::ops::{OpKind, OpRequest, Ops, Resolution, UndoAction, UndoRecord};
use ewe_files_core::trash::TrashEnv;

use crate::app::{Action, Files, Message, WinMsg};
use crate::model::format::base_name;
use crate::model::pane::{self, TRASH};
use crate::model::{PaneId, Row};
use crate::services::clipboard::{self, FilesClip};
use crate::services::events::{self, Event};
use crate::view::{devices, dialogs as dialog_slot};

/// What the operations area does.
///
/// **Contract** (phase 2): the variants above the line are the entry points the
/// other areas send — menus (2b), keys (`app.rs` `act`), drops and pastes (3).
/// Keep their names and payloads; add the area's own messages below the line.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// New folder in the pane's folder, named inline (toolbar, Ctrl+Shift+N, menu).
    NewFolder(PaneId),
    /// New document: empty (`None`) or from a template file (`Some(template)`).
    NewFile(PaneId, Option<PathBuf>),
    /// F2 / Rename: inline for one row, Rename many for several.
    Rename(PaneId),
    /// Ctrl+X / Ctrl+C on the pane's selection.
    Cut(PaneId),
    Copy(PaneId),
    /// Ctrl+V into the pane's folder; `PasteInto` into a given folder (a folder's menu).
    Paste(PaneId),
    PasteInto(PathBuf),
    /// Copy path(s) of the selection as text.
    CopyPath(PaneId),
    /// Create link(s) to the selection next to it.
    CreateLink(PaneId),
    /// Del / Move to Trash; Shift+Del / Delete forever (asks first).
    Trash(PaneId),
    DeleteForever(PaneId),
    /// In the Trash view: Restore the selection; Empty the Trash (asks first).
    Restore(PaneId),
    EmptyTrash(window::Id),
    /// Ctrl+Z: the journal's latest change.
    Undo(window::Id),
    /// A toast's Undo: what THAT job did (wherever it is in the journal).
    UndoJob(u64),
    /// Copy or move paths into a folder (drops, pastes from other apps).
    Transfer {
        paths: Vec<PathBuf>,
        dest: PathBuf,
        copy: bool,
    },
    /// The Operations button: show or hide the panel.
    TogglePanel(window::Id),
    // ---- the area's own messages below ----
    /// A job is in the queue: `token` names what was asked of it.
    Started {
        token: u64,
        id: u64,
    },
    /// The panel's button: open (`true`) or close this window's panel.
    SetPanel(window::Id, bool),
    /// A mouse press outside the open panel closes it.
    PanelOutside(window::Id),
    Pause(u64),
    Resume(u64),
    /// Stop a job that runs, is paused or waits.
    Cancel(u64),
    /// Take a finished job off the panel.
    Dismiss(u64),
    /// "Clear finished".
    ClearFinished(window::Id),
    /// The conflict dialog's answer for job `id`.
    Resolve {
        id: u64,
        choice: Resolution,
    },
    /// "Do this for every clash in this operation".
    ForAll(bool),
    /// A new folder or file is on disk (or not): list the folder, then name it.
    Created(PaneId, Result<PathBuf, String>),
    /// The listing after `Created` is in: name the new row inline (`n`: tries).
    RenameNew(PaneId, PathBuf, u8),
    RenameInput(String),
    /// Enter in the field, or a press outside it ("blur").
    RenameCommit,
    /// Esc in the field.
    RenameCancel,
    /// A rename is done: list again, then select what it made.
    Renamed(PaneId, Result<PathBuf, String>),
    /// Rename many is done: `(renamed, failed)`.
    RenamedMany(PaneId, usize, usize),
    /// Select these rows (after a listing).
    Select(PaneId, Vec<PathBuf>),
    /// The Rename many dialog's fields.
    Batch(BatchEdit),
    BatchSubmit,
    /// The Confirm dialog's action (Delete forever, Empty Trash).
    Confirmed,
    /// Ctrl+Z came back: the undone change's label, `None` for nothing to undo.
    Undone(Result<Option<String>, String>),
    /// The clipboard answered a paste into `dest`.
    Pasted(PathBuf, Option<FilesClip>),
    /// Cut / Copy are on the clipboard.
    Clipped {
        paths: Vec<PathBuf>,
        cut: bool,
    },
    /// Links were made (or not) in a pane's folder.
    Linked(PaneId, Result<(), String>),
    /// The Templates folder's files (New file ▸).
    Templates(Vec<Template>),
    /// How many items every trash holds (the Trash place's chip, Empty Trash).
    TrashCount(usize),
    /// "Installing…"'s Show: open the folder in the window's active pane.
    Show(window::Id, PathBuf),
}

/// A field of the Rename many dialog.
#[derive(Debug, Clone, PartialEq)]
pub enum BatchEdit {
    Find(String),
    Replace(String),
    Prefix(String),
    Suffix(String),
    Digits(u8),
    Start(String),
    Case(Case),
}

/// A file of the Templates folder: New file ▸ <name>.
#[derive(Debug, Clone, PartialEq)]
pub struct Template {
    pub name: String,
    pub path: PathBuf,
}

/// The operations area's dialogs (rename many, confirm), shown through
/// `dialogs::Dialog::Ops`. A clash has its own layer ([`conflict`]): it belongs
/// to the window whose job waits.
#[derive(Debug, Clone, PartialEq)]
pub enum OpsDialog {
    Confirm(Confirm),
    RenameMany(RenameMany),
}

/// The card of an operations dialog (called by `dialogs::view`).
pub fn dialog<'a>(files: &'a Files, d: &'a OpsDialog) -> ewe::widget::Dialog<'a, Message> {
    match d {
        OpsDialog::Confirm(c) => dialogs::confirm(c),
        OpsDialog::RenameMany(r) => dialogs::rename_many(files, r),
    }
}

/// What was asked of a job when it started, done once the queue gives its id.
#[derive(Debug, Clone, PartialEq)]
enum Asked {
    Nothing,
    /// A copy or move: the window's panel opens.
    Panel(Option<window::Id>),
    /// `--shot=copy`: the panel opens and the job pauses 40 ms in.
    ShotCopy(window::Id),
    /// Cards (or AppImages) copied into Applications: "Installing…" with Show.
    Installing {
        win: Option<window::Id>,
        count: usize,
        dest: PathBuf,
    },
    /// Move to Trash: ONE toast with Undo once it is done. `pane`: the pane
    /// that shows the rows (they go at once when the job is done); `None`
    /// when no pane of ours does (a drop from another app).
    Trash {
        pane: Option<PaneId>,
        paths: Vec<PathBuf>,
        text: String,
    },
}

/// The row being renamed inline (the field's value is set once and kept here:
/// a listing must not put the old name back over what is being typed).
#[derive(Debug, Clone, PartialEq)]
pub struct Renaming {
    pub pane: PaneId,
    pub path: PathBuf,
    /// The row's file name (`entry.name`).
    pub name: String,
    pub value: String,
    /// An eep card: the field leaves out `.eep`, and it is put back.
    pub card: bool,
}

/// The operations area's state.
pub struct State {
    queue: Ops,
    /// Every job as the back end last reported it, oldest first.
    pub jobs: Vec<Job>,
    /// Windows whose panel is open.
    panel: HashSet<window::Id>,
    /// What Cut put on the clipboard (those rows are drawn at half opacity).
    cut: HashSet<PathBuf>,
    pub renaming: Option<Renaming>,
    /// Esc just stopped a rename: the shortcut map's Esc that follows is spent.
    eaten_escape: Option<Instant>,
    /// The conflict dialog's "for every clash".
    pub for_all: bool,
    next_token: u64,
    asked: HashMap<u64, Asked>,
    /// Trash jobs whose toast waits for their end.
    watching: HashMap<u64, Asked>,
    /// Jobs whose end was handled.
    settled: HashSet<u64>,
    pub templates: Vec<Template>,
    pub trash_count: Option<usize>,
}

impl Default for State {
    fn default() -> State {
        State {
            queue: Ops::new(events::emitter()),
            jobs: Vec::new(),
            panel: HashSet::new(),
            cut: HashSet::new(),
            renaming: None,
            eaten_escape: None,
            for_all: false,
            next_token: 1,
            asked: HashMap::new(),
            watching: HashMap::new(),
            settled: HashSet::new(),
            templates: Vec::new(),
            trash_count: None,
        }
    }
}

/// How a window names itself to the queue (`Progress.window`).
fn key(win: window::Id) -> String {
    format!("{win:?}")
}

impl State {
    /// Whether anything is in the queue (the toolbar button shows then).
    pub fn has_jobs(&self) -> bool {
        !self.jobs.is_empty()
    }
    /// Whether a job is running (the button's icon turns).
    pub fn running(&self) -> bool {
        self.jobs.iter().any(|j| !j.state.finished())
    }
    /// The jobs a window started.
    pub fn jobs_in(&self, win: window::Id) -> impl Iterator<Item = &Job> {
        let k = key(win);
        self.jobs.iter().filter(move |j| j.window == k)
    }
    pub fn has_jobs_in(&self, win: window::Id) -> bool {
        self.jobs_in(win).next().is_some()
    }
    pub fn running_in(&self, win: window::Id) -> bool {
        self.jobs_in(win).any(|j| !j.state.finished())
    }
    pub fn panel_open(&self, win: window::Id) -> bool {
        self.panel.contains(&win)
    }
    /// The oldest job of the window that waits on a name clash.
    pub fn waiting_in(&self, win: window::Id) -> Option<&Job> {
        self.jobs_in(win)
            .find(|j| j.state == JobState::Waiting && j.conflict.is_some())
    }
    /// The row was cut (Ctrl+X) and not pasted yet.
    pub fn is_cut(&self, path: &Path) -> bool {
        !self.cut.is_empty() && self.cut.contains(path)
    }
    /// How many jobs were asked for and have no id from the queue yet.
    pub fn asking(&self) -> usize {
        self.asked.len()
    }
    /// Whether the end of job `id` is still remembered (until it is dismissed).
    pub fn remembers(&self, id: u64) -> bool {
        self.settled.contains(&id)
    }
    /// Test seam: a job as `op-progress` reported it.
    pub fn report(&mut self, job: Job) {
        match self.jobs.iter_mut().find(|j| j.id == job.id) {
            Some(j) => *j = job,
            None => {
                self.jobs.push(job);
                self.jobs.sort_by_key(|j| j.id);
            }
        }
    }
    fn token(&mut self) -> u64 {
        let t = self.next_token;
        self.next_token += 1;
        t
    }
}

// ---- reading the app ----------------------------------------------------------

/// The window whose tabs hold `pane`.
fn window_of(files: &Files, pane: PaneId) -> Option<window::Id> {
    files
        .windows
        .iter()
        .find(|(_, w)| w.tabs.iter().any(|t| t.panes.contains(&pane)))
        .map(|(id, _)| *id)
}

/// The window with the keyboard, else any.
fn some_window(files: &Files) -> Option<window::Id> {
    files
        .focused
        .filter(|id| files.windows.contains_key(id))
        .or_else(|| files.windows.keys().next().copied())
}

fn selected(files: &Files, pane: PaneId) -> Vec<PathBuf> {
    files
        .panes
        .get(&pane)
        .map(|p| p.selected_paths())
        .unwrap_or_default()
}

/// The row of `path` in whichever pane shows it (`rowAt`).
fn row_at<'a>(files: &'a Files, path: &Path) -> Option<&'a Row> {
    files
        .panes
        .values()
        .find_map(|p| p.rows.iter().find(|r| r.path == path))
}

/// What a row is called where the user sees it (`nameOf`).
fn name_of(files: &Files, path: &Path) -> String {
    row_at(files, path)
        .map(|r| r.display.clone())
        .unwrap_or_else(|| base_name(path))
}

/// An installed app's folder in Applications (`isAppFolder`).
fn is_app_folder(row: &Row) -> bool {
    row.app.as_ref().is_some_and(|a| a.bundle)
}

fn app_folder_at(files: &Files, path: &Path) -> bool {
    row_at(files, path).is_some_and(is_app_folder)
}

/// The Applications place's folder.
fn apps_dir(files: &Files) -> Option<PathBuf> {
    files
        .places
        .iter()
        .find(|p| p.id == "applications")
        .map(|p| PathBuf::from(&p.path))
}

fn in_apps(files: &Files, path: &Path) -> bool {
    apps_dir(files).is_some_and(|d| path.parent() == Some(d.as_path()))
}

/// Every row is an app's card in Applications (`removesApps`).
fn removes_apps(files: &Files, rows: &[&Row]) -> bool {
    !rows.is_empty()
        && rows
            .iter()
            .all(|r| r.app.is_some() && in_apps(files, &r.path))
}

/// The path of the active pane of a window.
fn active_path(files: &Files, win: window::Id) -> Option<PathBuf> {
    files
        .active_pane_of(win)
        .and_then(|p| files.panes.get(&p))
        .map(|p| p.path.clone())
}

fn say(files: &mut Files, text: String) {
    files.toasts.push(toast(text));
}

fn say_danger(files: &mut Files, text: String) {
    files.toasts.push(toast(text).danger());
}

fn trash_env() -> TrashEnv {
    TrashEnv::system(&ewe_app_core::xdg::data_home())
}

// ---- the keyboard -------------------------------------------------------------

/// Whether the area holds the keyboard of window `win` now: a clash waits for
/// its answer there, or a rename field is open (its keys stay in it).
pub fn holds_keys(files: &Files, win: window::Id) -> bool {
    files.ops.waiting_in(win).is_some() || renaming_in(files, win)
}

/// `act`'s gate: `true` when the shortcut map must leave `action` alone — or
/// the area took it: while a row is being renamed, Esc ends the rename and
/// Enter commits it wherever the key lands. The field takes both itself while
/// it is on screen; scrolled out of the virtual list's window it is gone, and
/// the keys reach the map alone (0.7.0's unmounted `<input>` lost the typed
/// name and left `renaming` set; here the name is kept and the keys still end
/// it).
pub fn intercept(files: &mut Files, win: window::Id, action: Action) -> Option<Task<Message>> {
    // Esc that stopped a rename comes back through the map (it is global): spent
    const ESC_ECHO: Duration = Duration::from_millis(400); // ewe-lint: allow
    if action == Action::Escape
        && files
            .ops
            .eaten_escape
            .take()
            .is_some_and(|t| t.elapsed() < ESC_ECHO)
    {
        return Some(Task::none());
    }
    if renaming_in(files, win) {
        return Some(match action {
            Action::Escape => cancel_rename(files, false),
            Action::Open => commit_renaming(files),
            _ => Task::none(),
        });
    }
    holds_keys(files, win).then(Task::none)
}

/// Esc: the rename stops, nothing changes. `eat`: the field's own Esc, whose
/// echo through the global shortcut is spent next (`intercept`).
fn cancel_rename(files: &mut Files, eat: bool) -> Task<Message> {
    if files.ops.renaming.take().is_some() && eat {
        files.ops.eaten_escape = Some(Instant::now());
    }
    Task::none()
}

/// Enter (or a press outside the field): the name typed is committed.
fn commit_renaming(files: &mut Files) -> Task<Message> {
    match files.ops.renaming.take() {
        Some(r) => commit_rename(files, r),
        None => Task::none(),
    }
}

/// A rename whose row is still in its pane (one that is gone must not keep
/// every key of the pane dead).
/// A rename is live in window `win`: its pane is there (a rename in another
/// window of the app leaves this one's keys alone).
fn renaming_in(files: &Files, win: window::Id) -> bool {
    renaming_live(files)
        && files
            .ops
            .renaming
            .as_ref()
            .is_some_and(|r| crate::view::menus::window_of(files, r.pane).is_none_or(|w| w == win))
}

fn renaming_live(files: &Files) -> bool {
    files.ops.renaming.as_ref().is_some_and(|r| {
        files
            .panes
            .get(&r.pane)
            .is_some_and(|p| p.rows.iter().any(|x| x.path == r.path))
    })
}

/// The id of a pane's rename field.
pub fn rename_id(pane: PaneId) -> widget::Id {
    widget::Id::from(format!("pane-rename-{}", pane.0))
}

// ---- start-up -----------------------------------------------------------------

/// What the area reads once: the Templates folder and the Trash's count.
pub fn init(home: &Path) -> Task<Message> {
    let home = home.to_path_buf();
    Task::batch([
        ewe::desktop::blocking(move || {
            fs::templates(&home, &ewe_app_core::xdg::config_home())
                .into_iter()
                .map(|e| Template {
                    name: e.name,
                    path: PathBuf::from(e.path),
                })
                .collect()
        })
        .map(|t| Message::Ops(Msg::Templates(t))),
        count_trash(),
    ])
}

fn count_trash() -> Task<Message> {
    ewe::desktop::blocking(|| ewe_files_core::trash::list(&trash_env()).len())
        .map(|n| Message::Ops(Msg::TrashCount(n)))
}

// ---- update -------------------------------------------------------------------

pub fn update(files: &mut Files, _core: &Core, msg: Msg) -> Task<Message> {
    match msg {
        Msg::NewFolder(pane) => new_entry(files, pane, None, true),
        Msg::NewFile(pane, template) => new_entry(files, pane, template, false),
        Msg::Rename(pane) => rename(files, pane),
        Msg::Cut(pane) => set_clip(files, pane, true),
        Msg::Copy(pane) => set_clip(files, pane, false),
        Msg::Paste(pane) => match files.panes.get(&pane) {
            Some(p) if !p.is_trash() && !p.path.as_os_str().is_empty() => {
                paste_into(p.path.clone())
            }
            _ => Task::none(),
        },
        Msg::PasteInto(dir) => paste_into(dir),
        Msg::CopyPath(pane) => copy_path(files, pane),
        Msg::CreateLink(pane) => create_links(files, pane),
        Msg::Trash(pane) => {
            let paths = selected(files, pane);
            trash_paths(files, pane, paths)
        }
        Msg::DeleteForever(pane) => {
            let paths = selected(files, pane);
            confirm_delete(files, window_of(files, pane), paths)
        }
        Msg::Restore(pane) => {
            let paths = selected(files, pane);
            let win = window_of(files, pane);
            start(files, win, OpKind::Restore, paths, None, Asked::Nothing)
        }
        Msg::EmptyTrash(win) => empty_trash(files, win),
        Msg::Undo(_) => undo(files, None),
        Msg::UndoJob(id) => undo(files, Some(id)),
        Msg::Transfer { paths, dest, copy } => transfer(files, paths, dest, copy),
        Msg::TogglePanel(win) => {
            if !files.ops.panel.remove(&win) {
                files.ops.panel.insert(win);
            }
            Task::none()
        }
        Msg::SetPanel(win, open) => {
            if open {
                files.ops.panel.insert(win);
            } else {
                files.ops.panel.remove(&win);
            }
            Task::none()
        }
        Msg::PanelOutside(win) => {
            files.ops.panel.remove(&win);
            Task::none()
        }
        Msg::Started { token, id } => started(files, token, id),
        Msg::Pause(id) => {
            files.ops.queue.pause(id);
            Task::none()
        }
        Msg::Resume(id) => {
            files.ops.queue.resume(id);
            Task::none()
        }
        Msg::Cancel(id) => {
            files.ops.queue.cancel(id);
            Task::none()
        }
        Msg::Dismiss(id) => {
            files.ops.queue.dismiss(id);
            files.ops.jobs.retain(|j| j.id != id);
            files.ops.settled.remove(&id);
            Task::none()
        }
        Msg::ClearFinished(win) => {
            let done: Vec<u64> = files
                .ops
                .jobs_in(win)
                .filter(|j| j.state.finished())
                .map(|j| j.id)
                .collect();
            for id in &done {
                files.ops.queue.dismiss(*id);
                files.ops.settled.remove(id);
            }
            files.ops.jobs.retain(|j| !done.contains(&j.id));
            Task::none()
        }
        Msg::Resolve { id, choice } => {
            let all = files.ops.for_all && choice != Resolution::Cancel;
            files.ops.queue.resolve(id, choice, all);
            files.ops.for_all = false;
            // answered: the dialog goes now, not when the job next reports
            if let Some(j) = files.ops.jobs.iter_mut().find(|j| j.id == id) {
                j.conflict = None;
                j.state = JobState::Running;
            }
            Task::none()
        }
        Msg::ForAll(on) => {
            files.ops.for_all = on;
            Task::none()
        }
        Msg::Created(pane, Ok(path)) => {
            // when the listing is in, not a moment later: on a slow folder the row
            // was not there yet, and what was typed meanwhile went to the filter
            let listed = reload(files, pane);
            listed.chain(Task::done(Message::Ops(Msg::RenameNew(pane, path, 0))))
        }
        Msg::Created(_, Err(e)) => {
            say_danger(files, e);
            Task::none()
        }
        Msg::RenameNew(pane, path, tries) => {
            let there = files
                .panes
                .get(&pane)
                .is_some_and(|p| p.rows.iter().any(|r| r.path == path));
            if there {
                begin_rename(files, pane, &path)
            } else if tries < 3 {
                reload(files, pane).chain(Task::done(Message::Ops(Msg::RenameNew(
                    pane,
                    path,
                    tries + 1,
                ))))
            } else {
                Task::none()
            }
        }
        Msg::RenameInput(v) => {
            if let Some(r) = files.ops.renaming.as_mut() {
                r.value = v;
            }
            Task::none()
        }
        Msg::RenameCommit => commit_renaming(files),
        Msg::RenameCancel => cancel_rename(files, true),
        Msg::Renamed(pane, Ok(path)) => {
            reload(files, pane).chain(Task::done(Message::Ops(Msg::Select(pane, vec![path]))))
        }
        Msg::Renamed(_, Err(e)) => {
            say_danger(files, e);
            Task::none()
        }
        Msg::RenamedMany(pane, done, failed) => {
            if failed == 0 {
                files
                    .toasts
                    .push(toast(tr!("files-renamed-many", count = done)).success());
            } else {
                say_danger(
                    files,
                    tr!("files-renamed-some", done = done - failed, failed = failed),
                );
            }
            reload(files, pane)
        }
        Msg::Select(pane, paths) => match files.panes.get_mut(&pane) {
            Some(p) => p.select_paths(&paths),
            None => Task::none(),
        },
        Msg::Batch(edit) => {
            if let Some(dialog_slot::Dialog::Ops(OpsDialog::RenameMany(r))) = files.dialog.as_mut()
            {
                r.edit(edit);
            }
            Task::none()
        }
        Msg::BatchSubmit => rename_many(files),
        Msg::Confirmed => {
            let Some(dialog_slot::Dialog::Ops(OpsDialog::Confirm(c))) = files.dialog.take() else {
                return Task::none();
            };
            match c.then {
                dialogs::Then::Delete(win, paths) => {
                    start(files, win, OpKind::Delete, paths, None, Asked::Nothing)
                }
                dialogs::Then::EmptyTrash(win) => start(
                    files,
                    win,
                    OpKind::EmptyTrash,
                    Vec::new(),
                    None,
                    Asked::Nothing,
                ),
            }
        }
        Msg::Undone(Ok(None)) => {
            say(files, tr!("files-nothing-to-undo"));
            Task::none()
        }
        Msg::Undone(Ok(Some(label))) => {
            files
                .toasts
                .push(toast(tr!("files-undid", label = label)).success());
            reload_all(files)
        }
        Msg::Undone(Err(e)) => {
            say_danger(files, e);
            Task::none()
        }
        Msg::Pasted(dest, clip) => pasted(files, dest, clip),
        Msg::Clipped { paths, cut } => {
            files.ops.cut = if cut {
                paths.iter().cloned().collect()
            } else {
                HashSet::new()
            };
            let text = match (cut, paths.as_slice()) {
                (true, [one]) => tr!("files-cut-one", name = base_name(one)),
                (true, _) => tr!("files-cut-many", count = paths.len()),
                (false, [one]) => tr!("files-copied-one", name = base_name(one)),
                (false, _) => tr!("files-copied-many", count = paths.len()),
            };
            say(files, text);
            Task::none()
        }
        Msg::Linked(pane, Ok(())) => reload(files, pane),
        Msg::Linked(_, Err(e)) => {
            say_danger(files, e);
            Task::none()
        }
        Msg::Templates(t) => {
            files.ops.templates = t;
            Task::none()
        }
        Msg::TrashCount(n) => {
            files.ops.trash_count = Some(n);
            Task::none()
        }
        Msg::Show(win, path) => match files.active_pane_of(win) {
            Some(p) => Task::done(Message::Pane(p, pane::Msg::Go(path))),
            None => Task::none(),
        },
    }
}

/// The window was closed: its panel's state goes with it (its jobs stay in the
/// queue and are reported like any other's).
pub fn window_closed(files: &mut Files, win: window::Id) {
    files.ops.panel.remove(&win);
}

/// List a pane's folder again (the Trash too).
fn reload(files: &mut Files, pane: PaneId) -> Task<Message> {
    match files.panes.get_mut(&pane) {
        Some(p) => p.reload(&files.prefs, &files.home),
        None => Task::none(),
    }
}

/// `reloadAll`: every pane, and the Trash's count.
fn reload_all(files: &mut Files) -> Task<Message> {
    let ids: Vec<PaneId> = files.panes.keys().copied().collect();
    let mut tasks: Vec<Task<Message>> = ids.into_iter().map(|p| reload(files, p)).collect();
    tasks.push(count_trash());
    Task::batch(tasks)
}

// ---- jobs ---------------------------------------------------------------------

/// Hand a job to the queue (`op_start`). The answer is `Started { token, id }`;
/// what to do then is kept under the token.
fn start(
    files: &mut Files,
    win: Option<window::Id>,
    kind: OpKind,
    sources: Vec<PathBuf>,
    dest: Option<PathBuf>,
    asked: Asked,
) -> Task<Message> {
    if sources.is_empty() && kind != OpKind::EmptyTrash {
        return Task::none();
    }
    let token = files.ops.token();
    files.ops.asked.insert(token, asked);
    let queue = files.ops.queue.clone();
    let window = win.map(key).unwrap_or_default();
    ewe::desktop::blocking(move || {
        queue.start(OpRequest {
            kind,
            sources,
            dest,
            window,
            trash_env: trash_env(),
        })
    })
    .map(move |id| Message::Ops(Msg::Started { token, id }))
}

/// A copy or move (`startOp`): the panel opens — unless every source is a card
/// (or an AppImage) landing in Applications: that is an install, and
/// Applications shows it ("Installing…" with Show).
fn start_transfer(
    files: &mut Files,
    win: Option<window::Id>,
    kind: OpKind,
    sources: Vec<PathBuf>,
    dest: PathBuf,
) -> Task<Message> {
    let into_apps = apps_dir(files).is_some_and(|d| d == dest);
    let cards = if into_apps {
        sources
            .iter()
            .filter(|p| batch::is_install_request(&base_name(p)))
            .count()
    } else {
        0
    };
    let asked = if cards > 0 && cards == sources.len() {
        Asked::Installing {
            win,
            count: cards,
            dest: dest.clone(),
        }
    } else {
        Asked::Panel(win)
    };
    start(files, win, kind, sources, Some(dest), asked)
}

fn started(files: &mut Files, token: u64, id: u64) -> Task<Message> {
    let asked = files.ops.asked.remove(&token).unwrap_or(Asked::Nothing);
    match asked {
        Asked::Nothing => Task::none(),
        Asked::Panel(win) => {
            if let Some(w) = win {
                files.ops.panel.insert(w);
            }
            Task::none()
        }
        Asked::ShotCopy(win) => {
            files.ops.panel.insert(win);
            Task::future(async move {
                // the old runShot's own wait (not motion): pause it 40 ms in
                tokio::time::sleep(Duration::from_millis(40)).await; // ewe-lint: allow
                Message::Ops(Msg::Pause(id))
            })
        }
        Asked::Installing { win, count, dest } => {
            let here = win.and_then(|w| active_path(files, w));
            if here.as_deref() != Some(dest.as_path()) {
                let text = if count == 1 {
                    tr!("files-installing-one")
                } else {
                    tr!("files-installing-many", count = count)
                };
                let mut t = toast(text);
                if let Some(w) = win.or_else(|| some_window(files)) {
                    t = t.action(tr!("files-show"), Message::Ops(Msg::Show(w, dest)));
                }
                files.toasts.push(t);
            }
            Task::none()
        }
        Asked::Trash { .. } => {
            // the job may be over before its id came back: look at what it said
            let ended = files
                .ops
                .jobs
                .iter()
                .find(|j| j.id == id && j.state.finished())
                .cloned();
            match ended {
                Some(job) => finish_trash(files, &job, asked),
                None => {
                    files.ops.watching.insert(id, asked);
                    Task::none()
                }
            }
        }
    }
}

/// The back end's events this area owns (`op-progress`).
pub fn on_event(files: &mut Files, event: &Event) -> Task<Message> {
    if event.name != "op-progress" {
        return Task::none();
    }
    let Some(job) = Job::from_payload(&event.payload) else {
        return Task::none();
    };
    let ends = job.state.finished() && files.ops.settled.insert(job.id);
    let was_waiting = files
        .ops
        .jobs
        .iter()
        .any(|j| j.id == job.id && j.state == JobState::Waiting);
    let asks = job.state == JobState::Waiting && job.conflict.is_some() && !was_waiting;
    files.ops.report(job.clone());
    if asks {
        // a clash: its card opens over the window, the keyboard on Replace
        return ewe::focus::to(dialogs::replace_id());
    }
    if !ends {
        return Task::none();
    }
    let mut tasks = vec![ended(files, &job)];
    if let Some(asked) = files.ops.watching.remove(&job.id) {
        tasks.push(finish_trash(files, &job, asked));
    }
    Task::batch(tasks)
}

/// A job ended (the old page's `op-progress` listener): list what it touched
/// again and say so.
fn ended(files: &mut Files, job: &Job) -> Task<Message> {
    match job.state {
        JobState::Done => {
            let mut tasks = Vec::new();
            if !matches!(job.kind, OpKind::Copy | OpKind::Move) {
                tasks.push(count_trash());
            }
            let dest = job
                .results
                .first()
                .and_then(|r| Path::new(r).parent())
                .map(Path::to_path_buf);
            let every = matches!(job.kind, OpKind::Restore | OpKind::Move);
            let ids: Vec<PaneId> = files
                .panes
                .iter()
                .filter(|(_, p)| every || p.is_trash() || Some(&p.path) == dest.as_ref())
                .map(|(id, _)| *id)
                .collect();
            for p in ids {
                tasks.push(reload(files, p));
            }
            // cards and AppImages that landed in Applications: "Installing…" was
            // said, the tile shows it
            let apps = apps_dir(files);
            let installs = !job.results.is_empty()
                && job.results.iter().all(|r| {
                    let r = Path::new(r);
                    batch::is_install_request(&base_name(r))
                        && apps.as_deref().is_some_and(|a| r.parent() == Some(a))
                });
            if matches!(job.kind, OpKind::Copy | OpKind::Move) && !installs {
                let n = job.results.len();
                let one = job.results.first().map(|r| base_name(Path::new(r)));
                let text = match (job.kind, n, one) {
                    (OpKind::Copy, 1, Some(name)) => tr!("files-copied-one", name = name),
                    (OpKind::Copy, _, _) => tr!("files-copied-many", count = n),
                    (_, 1, Some(name)) => tr!("files-moved-one", name = name),
                    _ => tr!("files-moved-many", count = n),
                };
                let mut t = toast(text).success();
                if job.undoable {
                    t = t.action(tr!("files-undo"), Message::Ops(Msg::UndoJob(job.id)));
                }
                files.toasts.push(t);
            }
            Task::batch(tasks)
        }
        // a Trash job's failure is said by its own toast (finish_trash)
        JobState::Failed if job.kind != OpKind::Trash => {
            let text = job
                .error
                .clone()
                .unwrap_or_else(|| tr!("files-op-went-wrong"));
            say_danger(files, text);
            Task::none()
        }
        _ => Task::none(),
    }
}

/// The Trash job's ONE toast, with Undo (or why it failed).
fn finish_trash(files: &mut Files, job: &Job, asked: Asked) -> Task<Message> {
    let Asked::Trash { pane, paths, text } = asked else {
        return Task::none();
    };
    match job.state {
        JobState::Done => {
            if let Some(p) = pane.and_then(|id| files.panes.get_mut(&id)) {
                p.forget(&paths, &files.prefs);
            }
            let t = toast(text)
                .success()
                .action(tr!("files-undo"), Message::Ops(Msg::UndoJob(job.id)));
            files.toasts.push(t);
        }
        JobState::Failed => {
            let text = job
                .error
                .clone()
                .unwrap_or_else(|| tr!("files-trash-failed"));
            say_danger(files, text);
        }
        _ => {}
    }
    Task::none()
}

// ---- Trash, Delete --------------------------------------------------------------

/// Del / Move to Trash (`trashSelected`): an installed app's folder goes to eep
/// (`devices::Msg::RemoveApps`), the rest to the Trash with ONE toast. In the
/// Trash view it is Delete forever.
fn trash_paths(files: &mut Files, pane: PaneId, chosen: Vec<PathBuf>) -> Task<Message> {
    if chosen.is_empty() {
        return Task::none();
    }
    let Some(p) = files.panes.get(&pane) else {
        return Task::none();
    };
    if p.is_trash() {
        // the selection IS trash: Del there is Delete forever
        let win = window_of(files, pane);
        return confirm_delete(files, win, chosen);
    }
    move_to_trash(files, Some(pane), chosen)
}

/// The pane that shows `paths` (the first of them), outside the Trash: whose
/// rows go when the job is done. The active pane of the focused window first.
fn pane_showing(files: &Files, paths: &[PathBuf]) -> Option<PaneId> {
    let first = paths.first()?;
    let shows = |id: &PaneId| {
        files
            .panes
            .get(id)
            .is_some_and(|p| !p.is_trash() && p.rows.iter().any(|r| r.path == *first))
    };
    some_window(files)
        .and_then(|w| files.active_pane_of(w))
        .filter(shows)
        .or_else(|| files.panes.keys().find(|id| shows(id)).copied())
}

/// Move `chosen` to the Trash — whatever pane is active (a drop on the Trash
/// place while the Trash view is open is still a move to the Trash, never
/// "Delete forever": the dropped files came from another pane, window or app).
/// An installed app's folder goes to eep instead; the rest to the Trash with
/// ONE toast.
fn move_to_trash(files: &mut Files, pane: Option<PaneId>, chosen: Vec<PathBuf>) -> Task<Message> {
    let (folders, paths): (Vec<PathBuf>, Vec<PathBuf>) =
        chosen.into_iter().partition(|c| app_folder_at(files, c));
    let mut tasks = Vec::new();
    if !folders.is_empty() {
        tasks.push(Task::done(Message::Devices(devices::Msg::RemoveApps(
            folders,
        ))));
    }
    if paths.is_empty() {
        return Task::batch(tasks);
    }
    let win = pane
        .and_then(|p| window_of(files, p))
        .or_else(|| some_window(files));
    let rows: Vec<&Row> = paths.iter().filter_map(|p| row_at(files, p)).collect();
    let first = name_of(files, &paths[0]);
    let text = if rows.len() == paths.len() && removes_apps(files, &rows) {
        let n = paths.len();
        let pending = rows.iter().all(|r| {
            !matches!(
                devices::standing(files, &r.path),
                devices::Standing::Ready | devices::Standing::Updating
            )
        });
        let system = rows
            .iter()
            .all(|r| r.app.as_ref().is_some_and(|a| a.system));
        match (pending, system, n) {
            (true, _, 1) => tr!("files-cancelled-one", name = first),
            (true, _, _) => tr!("files-cancelled-many", count = n),
            (_, true, 1) => tr!("files-hid-one", name = first),
            (_, true, _) => tr!("files-hid-many", count = n),
            (_, _, 1) => tr!("files-removed-one", name = first),
            _ => tr!("files-removed-many", count = n),
        }
    } else if paths.len() == 1 {
        tr!("files-trashed-one", name = first)
    } else {
        tr!("files-trashed-many", count = paths.len())
    };
    let asked = Asked::Trash {
        pane,
        paths: paths.clone(),
        text,
    };
    tasks.push(start(files, win, OpKind::Trash, paths, None, asked));
    Task::batch(tasks)
}

/// Move `paths` of pane `pane` to the Trash the way Del does — the journal
/// (Undo), the one toast ("Hid X", "Cancelled installing X" for cards in
/// Applications). The devices area's Hide app / Cancel install come here.
pub fn trash_in(files: &mut Files, pane: PaneId, paths: Vec<PathBuf>) -> Task<Message> {
    trash_paths(files, pane, paths)
}

/// Shift+Del (`confirmDelete`): app folders to eep, the rest after a Confirm.
fn confirm_delete(
    files: &mut Files,
    win: Option<window::Id>,
    chosen: Vec<PathBuf>,
) -> Task<Message> {
    let (folders, paths): (Vec<PathBuf>, Vec<PathBuf>) =
        chosen.into_iter().partition(|c| app_folder_at(files, c));
    let task = if folders.is_empty() {
        Task::none()
    } else {
        Task::done(Message::Devices(devices::Msg::RemoveApps(folders)))
    };
    if paths.is_empty() {
        return task;
    }
    let title = if paths.len() == 1 {
        tr!("files-delete-one-title", name = name_of(files, &paths[0]))
    } else {
        tr!("files-delete-many-title", count = paths.len())
    };
    files.show_dialog(
        dialog_slot::Dialog::Ops(OpsDialog::Confirm(Confirm {
            title,
            description: tr!("files-cannot-undo"),
            action: tr!("files-delete-forever"),
            then: dialogs::Then::Delete(win, paths),
        })),
        win,
    );
    task
}

/// Empty Trash… (`emptyTrash`).
fn empty_trash(files: &mut Files, win: window::Id) -> Task<Message> {
    let count = files.ops.trash_count.unwrap_or(0);
    files.show_dialog(
        dialog_slot::Dialog::Ops(OpsDialog::Confirm(Confirm {
            title: tr!("files-empty-trash-title"),
            description: tr!("files-empty-trash-desc", count = count),
            action: tr!("files-empty-trash"),
            then: dialogs::Then::EmptyTrash(Some(win)),
        })),
        Some(win),
    );
    Task::none()
}

// ---- undo ---------------------------------------------------------------------

/// Ctrl+Z (`None`: the latest change) or a toast's Undo (`Some(job)`: that
/// job's change alone — the one the toast speaks of, not whatever came after).
fn undo(files: &mut Files, job: Option<u64>) -> Task<Message> {
    let queue = files.ops.queue.clone();
    ewe::desktop::blocking(move || {
        match job {
            Some(id) => queue.undo_job(id),
            None => queue.undo(),
        }
        .map(|r| r.map(|(label, _)| label))
        .map_err(|e| fs::error_message(&e))
    })
    .map(|r| Message::Ops(Msg::Undone(r)))
}

// ---- the clipboard ------------------------------------------------------------

/// Ctrl+X / Ctrl+C (`setClip`).
fn set_clip(files: &mut Files, pane: PaneId, cut: bool) -> Task<Message> {
    let paths = selected(files, pane);
    if paths.is_empty() {
        return Task::none();
    }
    if cut
        && paths
            .iter()
            .any(|p| in_apps(files, p) && batch::is_card(&base_name(p)))
    {
        // cut + paste would uninstall the app on the way
        say(files, tr!("files-apps-stay-remove"));
        return Task::none();
    }
    if paths.iter().any(|p| app_folder_at(files, p)) {
        // an installed app's folder holds the whole app, root's: not copied about
        say(files, tr!("files-apps-stay"));
        return Task::none();
    }
    clipboard::copy_files(paths.clone(), cut).map(move |()| {
        Message::Ops(Msg::Clipped {
            paths: paths.clone(),
            cut,
        })
    })
}

fn paste_into(dest: PathBuf) -> Task<Message> {
    clipboard::paste_files().map(move |clip| Message::Ops(Msg::Pasted(dest.clone(), clip)))
}

/// What the clipboard held, pasted into `dest` (`pasteInto`): a cut moves,
/// and then the clipboard is cleared — the paths it named are being moved
/// away (0.7.0 put them back as a copy, of files that were no longer there;
/// Nautilus clears).
fn pasted(files: &mut Files, dest: PathBuf, clip: Option<FilesClip>) -> Task<Message> {
    let Some(clip) = clip.filter(|c| !c.paths.is_empty()) else {
        say(files, tr!("files-nothing-to-paste"));
        return Task::none();
    };
    let win = some_window(files);
    let kind = if clip.cut { OpKind::Move } else { OpKind::Copy };
    let mut tasks = vec![start_transfer(files, win, kind, clip.paths, dest)];
    if clip.cut {
        files.ops.cut.clear();
        tasks.push(clipboard::clear().discard());
    }
    Task::batch(tasks)
}

/// Copy path(s): the selection's, else the folder's.
fn copy_path(files: &mut Files, pane: PaneId) -> Task<Message> {
    let Some(p) = files.panes.get(&pane) else {
        return Task::none();
    };
    let paths = p.selected_paths();
    let text = if paths.is_empty() {
        p.path.to_string_lossy().into_owned()
    } else {
        paths
            .iter()
            .map(|p| p.to_string_lossy())
            .collect::<Vec<_>>()
            .join("\n")
    };
    say(files, tr!("files-path-copied"));
    clipboard::copy_text(text).discard()
}

/// Drops and pastes from other apps (`dropOn`).
fn transfer(files: &mut Files, paths: Vec<PathBuf>, dest: PathBuf, copy: bool) -> Task<Message> {
    if dest.as_os_str() == TRASH {
        // never through the active pane's "Del in the Trash = Delete forever":
        // what was dropped is not the Trash's selection
        let pane = pane_showing(files, &paths);
        return move_to_trash(files, pane, paths);
    }
    let sources: Vec<PathBuf> = paths
        .into_iter()
        .filter(|p| p.parent() != Some(dest.as_path()) && *p != dest)
        .collect();
    if sources.is_empty() {
        return Task::none();
    }
    if sources.iter().any(|p| app_folder_at(files, p)) {
        say(files, tr!("files-apps-stay"));
        return Task::none();
    }
    // an app dragged out of Applications is copied: moving its card away would
    // uninstall it by accident (only the Trash removes an app)
    let apps = sources
        .iter()
        .any(|p| in_apps(files, p) && batch::is_card(&base_name(p)));
    let kind = if copy || apps {
        OpKind::Copy
    } else {
        OpKind::Move
    };
    let win = some_window(files);
    start_transfer(files, win, kind, sources, dest)
}

// ---- new, rename, links ---------------------------------------------------------

/// New folder (`newFolder`) / New file (`newFile`), then its name inline.
fn new_entry(
    files: &mut Files,
    pane: PaneId,
    template: Option<PathBuf>,
    folder: bool,
) -> Task<Message> {
    let Some(p) = files.panes.get(&pane) else {
        return Task::none();
    };
    if p.is_trash() || !p.listed {
        return Task::none();
    }
    let base = match (&template, folder) {
        (_, true) => tr!("files-new-folder-name"),
        (Some(t), false) => base_name(t),
        (None, false) => tr!("files-new-file-name"),
    };
    let name = batch::unique_name(p.rows.iter().map(|r| r.name.as_str()), &base);
    let dir = p.path.clone();
    let queue = files.ops.queue.clone();
    ewe::desktop::blocking(move || make_entry(&queue, &dir, &name, template.as_deref(), folder))
        .map(move |r| Message::Ops(Msg::Created(pane, r)))
}

/// Make the folder (or the file, empty or a template's copy) and record its
/// undo (`make_folder` / `make_file`: a template's copy is not undone).
fn make_entry(
    queue: &Ops,
    dir: &Path,
    name: &str,
    template: Option<&Path>,
    folder: bool,
) -> Result<PathBuf, String> {
    let made = if folder {
        fs::mkdir(dir, name)
    } else {
        fs::create_file(dir, name, template)
    };
    let path = made.map_err(|e| fs::error_message(&e))?;
    if folder || template.is_none() {
        queue.push_undo(UndoRecord {
            label: if folder {
                format!("New folder “{name}”")
            } else {
                format!("New file “{name}”")
            },
            actions: vec![UndoAction::RemoveEmpty { path: path.clone() }],
        });
    }
    Ok(path)
}

/// Rename one row and record its undo (`rename_entry`).
fn rename_one(queue: &Ops, from: &Path, name: &str) -> Result<PathBuf, String> {
    let to = fs::rename(from, name).map_err(|e| fs::error_message(&e))?;
    if to != from {
        queue.push_undo(UndoRecord {
            label: format!("Rename to “{name}”"),
            actions: vec![UndoAction::Rename {
                from: to.clone(),
                to: from.to_path_buf(),
            }],
        });
    }
    Ok(to)
}

/// Rename many, one after the other: how many failed.
fn rename_all(queue: &Ops, pairs: &[(PathBuf, String)]) -> usize {
    pairs
        .iter()
        .filter(|(from, name)| rename_one(queue, from, name).is_err())
        .count()
}

/// A link to each target in `dir`, each undoable (`make_link`).
fn link_all(queue: &Ops, targets: &[PathBuf], dir: &Path) -> Result<(), String> {
    for t in targets {
        let link = fs::create_link(t, dir).map_err(|e| fs::error_message(&e))?;
        queue.push_undo(UndoRecord {
            label: "Create link".into(),
            actions: vec![UndoAction::RemoveTree { path: link }],
        });
    }
    Ok(())
}

/// F2: inline for one row, Rename many for several; nothing for apps (an app is
/// called what its card says inside) or in the Trash.
fn rename(files: &mut Files, pane: PaneId) -> Task<Message> {
    let Some(p) = files.panes.get(&pane) else {
        return Task::none();
    };
    let sel = p.selected();
    if sel.is_empty() || p.is_trash() || removes_apps(files, &sel) {
        return Task::none();
    }
    if sel.len() > 1 {
        let entries = sel
            .iter()
            .map(|r| dialogs::RenameEntry {
                path: r.path.clone(),
                name: r.name.clone(),
                dir: r.dir,
            })
            .collect();
        let win = crate::view::menus::window_of(files, pane);
        files.show_dialog(
            dialog_slot::Dialog::Ops(OpsDialog::RenameMany(RenameMany::new(pane, entries))),
            win,
        );
        return Task::none();
    }
    let path = sel[0].path.clone();
    begin_rename(files, pane, &path)
}

/// Open the name field on a row: its value set once, the name without its
/// extension selected.
fn begin_rename(files: &mut Files, pane: PaneId, path: &Path) -> Task<Message> {
    let Some(p) = files.panes.get_mut(&pane) else {
        return Task::none();
    };
    if p.is_trash() {
        return Task::none();
    }
    let Some(row) = p.rows.iter().find(|r| r.path == path).cloned() else {
        return Task::none();
    };
    let reveal = p.select_paths(std::slice::from_ref(&row.path));
    let card = row.app.is_some();
    let value = if card {
        batch::card_stem(&row.name).to_string()
    } else {
        row.name.clone()
    };
    let end = match row.name.rfind('.') {
        Some(i) if i > 0 && !row.dir && !card => row.name[..i].chars().count(),
        _ => value.chars().count(),
    };
    files.ops.renaming = Some(Renaming {
        pane,
        path: row.path.clone(),
        name: row.name.clone(),
        value,
        card,
    });
    let id = rename_id(pane);
    Task::batch([
        reveal,
        ewe::focus::to(id.clone()).chain(ewe::iced::advanced::widget::operate(
            operation::text_input::select_range(id, 0, end),
        )),
    ])
}

/// Enter (or a press outside) in the name field (`commitRename`).
fn commit_rename(files: &mut Files, r: Renaming) -> Task<Message> {
    let typed = r.value.trim();
    if typed.is_empty() {
        return Task::none();
    }
    // an eep card keeps its .eep (the field shows the name without it)
    let next = if r.card {
        batch::card_file_name(typed)
    } else {
        typed.to_string()
    };
    if next == r.name {
        return Task::none();
    }
    if !batch::is_file_name(&next) {
        say_danger(files, tr!("files-name-slash"));
        return Task::none();
    }
    let queue = files.ops.queue.clone();
    let pane = r.pane;
    let from = r.path;
    ewe::desktop::blocking(move || rename_one(&queue, &from, &next))
        .map(move |r| Message::Ops(Msg::Renamed(pane, r)))
}

/// Rename many's Rename (`renameMany`): one after the other, each undoable.
fn rename_many(files: &mut Files) -> Task<Message> {
    let Some(dialog_slot::Dialog::Ops(OpsDialog::RenameMany(r))) = files.dialog.as_ref() else {
        return Task::none();
    };
    let pairs = r.pairs();
    if pairs.is_empty() || r.problems() > 0 {
        return Task::none();
    }
    let pane = r.pane;
    files.dialog = None;
    let queue = files.ops.queue.clone();
    ewe::desktop::blocking(move || (pairs.len(), rename_all(&queue, &pairs)))
        .map(move |(n, failed)| Message::Ops(Msg::RenamedMany(pane, n, failed)))
}

/// Create link(s) to the selection in the pane's folder.
fn create_links(files: &mut Files, pane: PaneId) -> Task<Message> {
    let Some(p) = files.panes.get(&pane) else {
        return Task::none();
    };
    if p.is_trash() {
        return Task::none();
    }
    let targets = p.selected_paths();
    if targets.is_empty() {
        return Task::none();
    }
    let dir = p.path.clone();
    let queue = files.ops.queue.clone();
    ewe::desktop::blocking(move || link_all(&queue, &targets, &dir))
        .map(move |r| Message::Ops(Msg::Linked(pane, r)))
}

// ---- views --------------------------------------------------------------------

/// The panel (a popover under the Operations button); `None` while closed or empty.
pub fn panel<'a>(files: &'a Files, window: window::Id) -> Option<Element<'a, Message>> {
    panel::view(files, window)
}

/// The Operations button of the top bar; `None` while the window has no jobs.
pub fn button<'a>(files: &'a Files, window: window::Id) -> Option<Element<'a, Message>> {
    panel::button(files, window)
}

/// The clash the window's oldest waiting job asks about, as a modal dialog.
pub fn conflict<'a>(
    files: &'a Files,
    window: window::Id,
) -> Option<ewe::widget::Dialog<'a, Message>> {
    let job = files.ops.waiting_in(window)?;
    Some(dialogs::conflict(job, files.ops.for_all))
}

/// The inline name field, when `row` of `pane` is being renamed: `centered` in a
/// tile (two lines tall), at the left in a list row.
pub fn rename_field<'a>(
    files: &'a Files,
    pane: PaneId,
    row: &Row,
    centered: bool,
) -> Option<Element<'a, Message>> {
    let r = files.ops.renaming.as_ref()?;
    (r.pane == pane && r.path == row.path).then(|| dialogs::rename_field(r, centered))
}

// ---- --shot= ------------------------------------------------------------------

/// The scenes of this area (`runShot` in App.tsx): `copy`, `conflict`, `trash`,
/// `rename` (Rename many over a select-all) and `ops-preview`. `None` for a
/// scene that is not ours.
pub fn shot(
    files: &mut Files,
    win: window::Id,
    pane: PaneId,
    scene: &str,
) -> Option<Task<Message>> {
    let docs = files.home.join("Documents");
    let pick = |files: &Files, name: &str| -> Option<PathBuf> {
        let rows = &files.panes.get(&pane)?.rows;
        rows.iter()
            .find(|r| r.name == name)
            .or_else(|| rows.iter().find(|r| !r.dir))
            .or_else(|| rows.first())
            .map(|r| r.path.clone())
    };
    Some(match scene {
        "copy" => match pick(files, "archlinux-2026.11.iso") {
            Some(src) => start(
                files,
                Some(win),
                OpKind::Copy,
                vec![src],
                Some(docs),
                Asked::ShotCopy(win),
            ),
            None => Task::none(),
        },
        "conflict" => match pick(files, "Reports.zip") {
            Some(src) => start_transfer(files, Some(win), OpKind::Copy, vec![src], docs),
            None => Task::none(),
        },
        "trash" => Task::done(Message::Pane(pane, pane::Msg::Go(PathBuf::from(TRASH)))),
        "rename" => {
            if let Some(p) = files.panes.get_mut(&pane) {
                p.selection.select_all(p.rows.len());
            }
            Task::future(async move {
                tokio::time::sleep(Duration::from_millis(100)).await; // ewe-lint: allow
                Message::Ops(Msg::Rename(pane))
            })
        }
        "ops-preview" => {
            let mut tasks = vec![Task::done(Message::Pane(
                pane,
                pane::Msg::SetView(crate::model::View::List),
            ))];
            if !files.prefs.preview {
                tasks.push(Task::done(Message::Win(win, WinMsg::TogglePreview)));
            }
            if let Some(src) = pick(files, "archlinux-2026.11.iso") {
                if let Some(p) = files.panes.get_mut(&pane) {
                    tasks.push(p.select_paths(std::slice::from_ref(&src)));
                }
                tasks.push(start(
                    files,
                    Some(win),
                    OpKind::Copy,
                    vec![src],
                    Some(docs),
                    Asked::ShotCopy(win),
                ));
            }
            Task::batch(tasks)
        }
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue() -> Ops {
        Ops::new(std::sync::Arc::new(|_, _| {}))
    }

    #[test]
    fn a_window_names_itself_the_same_way_each_time() {
        let w = window::Id::unique();
        assert_eq!(key(w), key(w));
        assert_ne!(key(w), key(window::Id::unique()));
    }

    #[test]
    fn new_folders_and_files_are_made_and_undone() {
        let dir = tempfile::tempdir().unwrap();
        let q = queue();
        let folder = make_entry(&q, dir.path(), "New folder", None, true).unwrap();
        assert!(folder.is_dir());
        assert_eq!(q.undo_label().as_deref(), Some("New folder “New folder”"));
        let file = make_entry(&q, dir.path(), "New file", None, false).unwrap();
        assert!(file.is_file());
        assert!(
            make_entry(&q, dir.path(), "New file", None, false).is_err(),
            "a name that is taken is refused, not overwritten"
        );
        // a template's copy is a file with content: not undone as "new"
        let tpl = dir.path().join("Letter.odt");
        std::fs::write(&tpl, "x").unwrap();
        let sub = dir.path().join("sub");
        std::fs::create_dir(&sub).unwrap();
        let copy = make_entry(&q, &sub, "Letter.odt", Some(&tpl), false).unwrap();
        assert_eq!(std::fs::read_to_string(copy).unwrap(), "x");
        assert_eq!(q.undo_label().as_deref(), Some("New file “New file”"));
        q.undo().unwrap();
        assert!(!file.exists());
        q.undo().unwrap();
        assert!(!folder.exists());
    }

    #[test]
    fn renames_are_undoable_one_by_one() {
        let dir = tempfile::tempdir().unwrap();
        let q = queue();
        let a = dir.path().join("a.txt");
        let b = dir.path().join("b.txt");
        std::fs::write(&a, "a").unwrap();
        std::fs::write(&b, "b").unwrap();
        let to = rename_one(&q, &a, "notes.txt").unwrap();
        assert_eq!(to, dir.path().join("notes.txt"));
        assert_eq!(q.undo_label().as_deref(), Some("Rename to “notes.txt”"));
        let failed = rename_all(
            &q,
            &[
                (b.clone(), "x-b.txt".into()),
                (dir.path().join("gone.txt"), "y.txt".into()),
            ],
        );
        assert_eq!(failed, 1, "a row that is gone fails, the rest are renamed");
        assert!(dir.path().join("x-b.txt").exists());
        q.undo().unwrap();
        assert!(b.exists(), "Ctrl+Z takes the last rename back first");
        q.undo().unwrap();
        assert!(a.exists());
    }

    #[test]
    fn links_are_made_next_to_the_folder_and_undone() {
        let dir = tempfile::tempdir().unwrap();
        let q = queue();
        let t = dir.path().join("report.txt");
        std::fs::write(&t, "r").unwrap();
        link_all(&q, std::slice::from_ref(&t), dir.path()).unwrap();
        let link = dir.path().join("Link to report.txt");
        assert_eq!(std::fs::read_link(&link).unwrap(), t);
        q.undo().unwrap();
        assert!(std::fs::symlink_metadata(&link).is_err());
    }
}
