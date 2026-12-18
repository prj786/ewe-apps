//! **Seam: dialogs** (phase 2b, with [`super::menus`]). One [`Dialog`] variant
//! per dialog of the old `dialogs.tsx` — Properties (+ permissions + live size,
//! [`props`]), Open with ([`open_with`]), Compress, the archive's card, Extract
//! to and Run ([`forms`]) — and the slots the other areas fill (Connect, the
//! operations' and the devices' own). The app shows at most one:
//! `files.dialog`, drawn with libewe's `modal` over ONE window — the one it
//! was opened in (`files.dialog_at`, set by `Files::show_dialog`); the app's
//! other windows go on without it.
//!
//! How to add one: a variant here (with its own state), its words in the
//! catalogue, its `view` arm in [`view`], its messages in [`Msg`] and their
//! handling in [`update`]. Open it with `files.show_dialog`, never by setting
//! `files.dialog` alone. Keys inside a dialog stay with it: `app.rs` ignores
//! the shortcut map of the window it is over.
//!
//! Opening a file routes here too ([`open_file`]): archives open their card,
//! programs and AppImages the Run dialog, the rest the default app (and Open
//! with when there is none). So do `--open-with=<path>` and `--properties`
//! ([`launch`]).

pub mod forms;
mod grid;
pub mod open_with;
pub mod props;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::Ordering;

use ewe::app::Core;
use ewe::iced::{Task, window};
use ewe::tr;
use ewe::widget::{Dialog as DialogCard, toast};

pub use forms::{Archive, Compress, ExtractTo, Format, Run};
pub use open_with::OpenWith;
pub use props::Props;

use crate::app::{Files, Message};
use crate::model::pane::Mode;
use crate::model::{FileKind, PaneId};
use crate::services::events::Event;
use crate::services::launch::Launch;

/// A value shared with the back end's answer: compared by identity (`Stat`,
/// `ArchiveListing` and friends have no `PartialEq`, and need none here).
#[derive(Debug)]
pub struct Shared<T>(pub Arc<T>);

impl<T> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(self.0.clone())
    }
}

impl<T> PartialEq for Shared<T> {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

/// A file's type: GIO's content type and its words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mime {
    pub content_type: String,
    pub description: String,
}

impl Default for Mime {
    /// A file whose type could not be asked: GIO's catch-all.
    fn default() -> Self {
        Mime {
            content_type: "application/octet-stream".into(),
            description: String::new(),
        }
    }
}

impl From<ewe_app_core::mime::MimeInfo> for Mime {
    fn from(m: ewe_app_core::mime::MimeInfo) -> Self {
        Mime {
            content_type: m.content_type,
            description: m.description,
        }
    }
}

/// `.muted` (a dialog's small print): `text-muted`, 12px on the body's 18px line.
pub(crate) fn muted<'a>(words: String) -> ewe::Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    ewe::widget::text(words)
        .size(s.font_s)
        .line_height(ewe::iced::widget::text::LineHeight::Absolute(
            s.line_md.into(),
        ))
        .class(ewe::theme::Text::Muted)
        .width(ewe::iced::Length::Fill)
        .into()
}

/// Which dialog is open.
///
/// **Contract** (phase 2): the variants are what other areas open; they open
/// them with the constructors below, not the fields. The operations' and the
/// devices' own dialogs live in their modules and come through `Ops` / `Devices`.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    /// Connect to a server… (the plug button) — drawn by the devices area (2c).
    Connect,
    /// Properties (About, Permissions, Open with) of one or more paths.
    Properties(Props),
    /// Open with… for paths (also `--open-with=<path>`).
    OpenWith(OpenWith),
    /// Compress… the paths into an archive in the pane's folder.
    Compress(Compress),
    /// An archive opened: its listing, Extract here / to….
    Archive(Archive),
    /// A program or AppImage was opened: Run / Run in a terminal / Install with Komble.
    Run(Run),
    /// A typed folder: where an archive is extracted to (the old `PathDialog`).
    Path(ExtractTo),
    /// The operations area's dialogs (conflict, confirm, rename many).
    Ops(crate::view::ops::OpsDialog),
    /// The devices area's dialogs (credentials, question, install, program).
    Devices(crate::view::devices::DevicesDialog),
}

impl Dialog {
    pub fn properties(paths: Vec<PathBuf>) -> Dialog {
        Dialog::Properties(Props::new(paths))
    }
    pub fn open_with(paths: Vec<PathBuf>) -> Dialog {
        Dialog::OpenWith(OpenWith::new(paths))
    }
    pub fn compress(paths: Vec<PathBuf>, pane: PaneId) -> Dialog {
        Dialog::Compress(Compress::new(paths, pane))
    }
    pub fn archive(path: PathBuf, pane: PaneId) -> Dialog {
        Dialog::Archive(Archive {
            path,
            pane,
            listing: None,
            busy: false,
        })
    }
    pub fn run(path: PathBuf) -> Dialog {
        Dialog::Run(Run { path, pane: None })
    }
    /// Extract to: the other pane's folder, else the archive's, as the start.
    pub fn extract_to(files: &Files, archive: PathBuf, pane: PaneId) -> Dialog {
        let other = crate::view::menus::window_of(files, pane)
            .and_then(|w| files.win(w))
            .map(|w| w.tab().clone())
            .filter(|t| t.is_split())
            .and_then(|t| t.panes.iter().copied().find(|p| *p != pane))
            .and_then(|p| files.panes.get(&p))
            .filter(|p| p.mode() == Mode::Folder)
            .map(|p| p.path.clone());
        let start = other
            .or_else(|| archive.parent().map(Path::to_path_buf))
            .unwrap_or_else(|| files.home.clone());
        Dialog::Path(ExtractTo {
            archive,
            pane,
            value: start.to_string_lossy().into_owned(),
        })
    }
}

/// What the dialogs do.
///
/// **Contract**: `Open`, `Close`, `PropertiesOf` (Alt+Enter: the pane's selection,
/// else its folder) are sent by other areas; 2b adds its own below the line.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Open(Dialog),
    Close,
    PropertiesOf(PaneId),
    // ---- the area's own messages below ----
    Props(props::Msg),
    OpenWith(open_with::Msg),
    Form(forms::Msg),
    /// Extract here (a menu's item; the archive's card has its own).
    ExtractHere(PathBuf, PaneId),
    /// A file was handed to its default app (`Err`: there is none, or it failed).
    Launched(PathBuf, Result<(), String>),
}

/// Stop what the open dialog keeps running (the size count).
fn leave(files: &mut Files) {
    if let Some(Dialog::Properties(p)) = &files.dialog {
        p.stop.0.store(true, Ordering::Relaxed);
    }
}

/// Open `d` over window `win` (the one with the keyboard when `None`).
fn open(files: &mut Files, mut d: Dialog, win: Option<window::Id>) -> Task<Message> {
    leave(files);
    let task = match &mut d {
        // the old card took the focus itself: no ring on its first
        // control (the sections) until the keyboard moves
        Dialog::Properties(p) => Task::batch([props::start(p), ewe::focus::clear()]),
        Dialog::OpenWith(ow) => open_with::start(&ow.paths),
        Dialog::Archive(a) => forms::list(a.path.clone()),
        Dialog::Run(r) => {
            if r.pane.is_none() {
                r.pane = files.focused.and_then(|w| files.active_pane_of(w));
            }
            Task::none()
        }
        _ => Task::none(),
    };
    files.menu = None;
    files.show_dialog(d, win);
    task
}

pub fn update(files: &mut Files, core: &Core, msg: Msg) -> Task<Message> {
    match msg {
        // a menu's item opens it over the menu's window
        Msg::Open(d) => {
            let win = files.menu.as_ref().map(|m| m.window);
            open(files, d, win)
        }
        Msg::Close => {
            leave(files);
            files.dialog = None;
            Task::none()
        }
        Msg::PropertiesOf(pane) => {
            let Some(p) = files.panes.get(&pane) else {
                return Task::none();
            };
            let mut paths = p.selected_paths();
            if paths.is_empty() {
                paths.push(p.path.clone());
            }
            let win = crate::view::menus::window_of(files, pane);
            open(files, Dialog::properties(paths), win)
        }
        Msg::Props(m) => props::update(files, m),
        Msg::OpenWith(m) => open_with::update(files, m),
        Msg::Form(m) => forms::update(files, core, m),
        Msg::ExtractHere(path, pane) => forms::extract(files, path, None, pane),
        Msg::Launched(_, Ok(())) => Task::none(),
        Msg::Launched(path, Err(e)) => {
            // no app for it (or it failed): say so, and offer the others
            files.toasts.push(toast(e).danger());
            update(files, core, Msg::Open(Dialog::open_with(vec![path])))
        }
    }
}

/// Window `win` closed with the dialog over it. A dialog someone waits on —
/// the devices' (a server's password or question, an install eep runs, the
/// program to make an app of) — moves to the window with the keyboard; the
/// rest go with the window (what they kept running stops).
pub fn window_closed(files: &mut Files, win: window::Id) {
    if files.dialog.is_none() || files.dialog_at != Some(win) {
        return;
    }
    if matches!(files.dialog, Some(Dialog::Devices(_))) {
        files.dialog_at = files.key_window();
        return;
    }
    leave(files);
    files.dialog = None;
    files.dialog_at = None;
}

/// The back end's events this area owns (`size-progress`).
pub fn on_event(files: &mut Files, event: &Event) -> Task<Message> {
    if event.name == "size-progress"
        && let Some((id, c)) = props::counted(&event.payload)
    {
        return props::update(files, props::Msg::Counted(id, c));
    }
    Task::none()
}

/// A file was opened (Enter, a double click, Open): an archive shows its card,
/// a program or an AppImage the Run dialog, an app card goes to the devices
/// area, the rest to its default app (`open` in the old App.tsx).
pub fn open_file(files: &mut Files, core: &Core, path: PathBuf) -> Task<Message> {
    // the pane it was opened from: the focused window's, else any that shows it
    let focused = files.focused.and_then(|w| files.active_pane_of(w));
    let pane = focused
        .filter(|p| {
            files
                .panes
                .get(p)
                .is_some_and(|p| p.rows.iter().any(|r| r.path == path))
        })
        .or_else(|| {
            files
                .panes
                .iter()
                .find(|(_, p)| p.rows.iter().any(|r| r.path == path))
                .map(|(id, _)| *id)
        });
    let row = pane.and_then(|p| files.panes.get(&p)).and_then(|p| {
        let trash = p.is_trash();
        p.rows
            .iter()
            .find(|r| r.path == path)
            .map(|r| (r.clone(), trash))
    });
    if let (Some(pane), Some((row, trash))) = (pane, row) {
        if trash {
            files.toasts.push(toast(tr!("files-restore-first")));
            return Task::none();
        }
        if row.app.is_some()
            || (crate::view::menus::is_app_image(&row.name)
                && crate::view::menus::in_apps(files, &row.path))
        {
            return Task::done(Message::Devices(crate::view::devices::Msg::OpenApp {
                pane,
                path,
            }));
        }
        let kind = row.kind;
        if kind == FileKind::Archive {
            return update(files, core, Msg::Open(Dialog::archive(path, pane)));
        }
        let exec = row.is_executable()
            && matches!(
                kind,
                FileKind::Other | FileKind::Executable | FileKind::Package | FileKind::Code
            );
        if exec || (kind == FileKind::Package && crate::view::menus::is_app_image(&row.name)) {
            return update(
                files,
                core,
                Msg::Open(Dialog::Run(Run {
                    path,
                    pane: Some(pane),
                })),
            );
        }
    }
    let uri = path.to_string_lossy().into_owned();
    crate::services::glib::try_call(move || ewe_app_core::mime::launch(None, &[uri]))
        .map(move |r| Message::Dialog(Msg::Launched(path.clone(), r)))
}

/// `--open-with=<path>` and `--properties` (with `--select=`): the dialog over
/// the window that launch opened.
pub fn launch(files: &mut Files, core: &Core, launch: &Launch) -> Task<Message> {
    if let Some(p) = &launch.open_with {
        return update(files, core, Msg::Open(Dialog::open_with(vec![p.clone()])));
    }
    // a file given bare (no --select): as 0.7.0's applyLaunch — an archive opens
    // its card, a `.eep` the Install view ("a card is never handed back to its
    // own handler: that is who sent it here"), anything else its default app
    if !launch.properties && !launch.bare.is_empty() {
        let mut tasks = Vec::new();
        let mut dialog_shown = false;
        for p in &launch.bare {
            let name = crate::model::format::base_name(p);
            let card = name.to_ascii_lowercase().ends_with(".eep");
            let pane = files
                .panes
                .iter()
                .find(|(_, pane)| Some(pane.path.as_path()) == p.parent())
                .map(|(id, _)| *id);
            if card && !dialog_shown {
                dialog_shown = true;
                tasks.push(crate::view::devices::install_dialog(files, p.clone()));
            } else if card {
                // one Install view at a time (the old page kept the last)
            } else if FileKind::of_name(&name) == FileKind::Archive
                && !dialog_shown
                && let Some(pane) = pane
            {
                dialog_shown = true;
                tasks.push(update(
                    files,
                    core,
                    Msg::Open(Dialog::archive(p.clone(), pane)),
                ));
            } else {
                tasks.push(Task::done(Message::OpenFile(p.clone())));
            }
        }
        return Task::batch(tasks);
    }
    if launch.properties {
        let mut paths: Vec<PathBuf> = launch.opens.iter().flat_map(|o| o.select.clone()).collect();
        if paths.is_empty() {
            paths = launch.opens.iter().map(|o| o.folder.clone()).collect();
        }
        if !paths.is_empty() {
            return update(files, core, Msg::Open(Dialog::properties(paths)));
        }
    }
    Task::none()
}

/// The `--shot=` scenes of this area, from the active pane of the main window.
pub const SCENES: [&str; 6] = [
    "menu",
    "properties",
    "openwith",
    "compress",
    "archive",
    "app-menu",
];

/// Put the window into scene `scene` (`runShot` in the old App.tsx).
pub fn shot(
    files: &mut Files,
    core: &Core,
    scene: &str,
    win: window::Id,
    pane: PaneId,
) -> Task<Message> {
    use crate::view::menus::{self, MenuKind};
    let Some(p) = files.panes.get(&pane) else {
        return Task::none();
    };
    let first = p
        .rows
        .iter()
        .position(|r| !r.dir)
        .or((!p.rows.is_empty()).then_some(0));
    let pick = |name: &str| p.rows.iter().position(|r| r.name == name).or(first);
    let index = match scene {
        "archive" => pick("Reports.zip"),
        "app-menu" => p
            .selection
            .first()
            .or_else(|| p.rows.iter().position(|r| r.app.is_some())),
        _ => first,
    };
    let Some(i) = index else {
        return Task::none();
    };
    let path = p.rows[i].path.clone();
    if let Some(p) = files.panes.get_mut(&pane) {
        p.selection.select_only(i);
    }
    // the old shots opened menus at (420, 230)
    let at = ewe::widget::MenuAt::Point(ewe::iced::Point::new(420.0, 230.0)); // ewe-lint: allow
    match scene {
        "menu" | "app-menu" => menus::update(
            files,
            core,
            menus::Msg::OpenAt {
                kind: MenuKind::Entry(pane),
                at,
                keyboard: false,
            },
        ),
        "properties" => update(files, core, Msg::Open(Dialog::properties(vec![path]))),
        "openwith" => update(files, core, Msg::Open(Dialog::open_with(vec![path]))),
        "compress" => update(files, core, Msg::Open(Dialog::compress(vec![path], pane))),
        "archive" => update(files, core, Msg::Open(Dialog::archive(path, pane))),
        _ => {
            let _ = win;
            Task::none()
        }
    }
}

/// The open dialog's card over window `win`, for
/// `modal(base, dialogs::view(files, win))`: `None` in every other window.
pub fn view(files: &Files, win: window::Id) -> Option<DialogCard<'_, Message>> {
    if !files.dialog_over(win) {
        return None;
    }
    let d = files.dialog.as_ref()?;
    // the Install view draws itself (`devices::overlay`), it is no libewe dialog
    if let Dialog::Devices(dd) = d
        && crate::view::devices::draws_own(dd)
    {
        return None;
    }
    Some(match d {
        Dialog::Ops(d) => crate::view::ops::dialog(files, d),
        Dialog::Devices(d) => crate::view::devices::dialog(files, d),
        Dialog::Connect => crate::view::devices::connect_dialog(files),
        Dialog::Properties(p) => props::view(files, p),
        Dialog::OpenWith(ow) => open_with::view(files, ow),
        Dialog::Compress(c) => forms::compress_view(files, c),
        Dialog::Archive(a) => forms::archive_view(files, a),
        Dialog::Run(r) => forms::run_view(files, r),
        Dialog::Path(p) => forms::path_view(files, p),
    })
}
