//! **Devices and apps** (phase 2c). Drives, phones and servers (`mounts`): GIO's
//! volume monitor on the GLib thread, mount / unmount / eject with their results as
//! toasts, Connect to a server + Sign in + the server's questions through a
//! MountOperation, paired phones through KDE Connect's daemon (never started),
//! crumb roots for every mounted device, panes inside a device that went away
//! sent Home. `org.freedesktop.FileManager1` (Show in folder, from every app):
//! new windows. Applications and eep (`apps`, `install`): the card's own icon, the
//! ring and "Installing 43%" while eep fetches, Open / Install now / Try again,
//! the Install view (a card over a window, and the `--install=` window), Remove
//! app / Hide app / Cancel install, Make an app (+ "Which one starts…?"), Get apps.
//!
//! The back end starts in [`start`] (`services::devices`); its events land in
//! [`on_event`]; the entry points other areas send are [`Msg`] above the line.

mod apps;
mod install;
mod mounts;

use std::collections::HashMap;
use std::path::PathBuf;

use ewe::app::Core;
use ewe::iced::{Task, window};
use ewe::prelude::*;
use ewe::widget::toast;
use ewe_app_core::eep::Activity;

pub use apps::{
    AppState, Tools, app_state, apps_dir, forget_icons, in_apps, is_app_archive, kind_label,
    panes_inside, place_chip, row_icon, status, tile_icon, tile_label,
};
pub use install::{
    Card as InstallCard, INSTALL_SIZE, INSTALL_TITLE, ViewMsg as InstallMsg, Where as InstallAt,
};
pub use mounts::{Credentials, Field, Question, Scheme, device_row};

use crate::app::{Files, Message};
use crate::model::PaneId;
use crate::services::events::Event;
use crate::services::glib;
use crate::services::launch::{Launch, Open};
use crate::view::dialogs::Dialog;

/// What the devices area does.
///
/// **Contract** (phase 2): the variants above the line are the entry points the
/// places panel, the menus (2b) and the pane send; 2c adds its own below the line.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// A device row that is not mounted: mount it (phase 2).
    Mount(String),
    /// A place that is offline with a mount (Nextcloud, Google Drive): connect it.
    ConnectPlace(String),
    /// A device's menu: Unmount / Eject (Disconnect for a phone).
    Unmount(String),
    Eject(String),
    /// Connect to a server… (the plug button, a menu).
    Connect(ewe::iced::window::Id),
    /// An eep card or app folder was opened from a pane (Enter, a double click, Open).
    OpenApp {
        pane: crate::model::PaneId,
        path: std::path::PathBuf,
    },
    /// The Install view for a card (a card outside Applications, `--install=`).
    InstallApp(std::path::PathBuf),
    /// Remove app / Hide app / Cancel install (eep remove, or the card to the Trash).
    RemoveApps(Vec<std::path::PathBuf>),
    /// Make an app from an archive (eep add <archive>).
    MakeApp(std::path::PathBuf),
    /// Get apps… (Komble).
    GetApps,
    // ---- the area's own messages below ----
    /// A mount / unmount / eject / connect could not even start (its words).
    Started(Result<(), String>),
    /// The server got its answer.
    Replied,
    /// The Connect dialog: the kind of server, the address, Connect, Cancel.
    ConnectScheme(Scheme),
    ConnectUri(String),
    ConnectSubmit,
    ConnectCancel,
    /// The Sign in dialog: a field changed; Connect (`false`) or Cancel (`true`).
    Credential(Field),
    CredentialsReply(bool),
    /// The server's question: a choice, or `None` (Cancel).
    Answer(Option<i32>),
    /// Which of eep, its archives and Komble are there.
    Tools(Tools),
    /// What eep is installing (`eep-activity`; `initial`: the first read).
    Activity {
        list: Vec<Activity>,
        initial: bool,
    },
    /// The Applications panes are listed again: the tiles follow eep.
    TilesFollow,
    /// A card's icon was decoded (`None`: it has none, or it cannot be read).
    IconLoaded(PathBuf, (i64, bool), Option<apps::IconPair>),
    /// `eep open` started (or could not).
    OpenStarted(u64, Result<(), String>),
    /// `eep add` started (or could not).
    AddStarted(u64, Result<(), String>),
    /// A toast's Open: start the app of this card.
    StartApp(PathBuf, String),
    /// `eep remove` answered (the ids' names, eep's answer).
    Removed(
        HashMap<String, String>,
        Result<ewe_files_core::apps::Removed, String>,
    ),
    /// Cards went to the Trash (Hide app, Cancel install, Remove app).
    CardsTrashed {
        verb: &'static str,
        first: String,
        n: usize,
        result: Result<(), String>,
    },
    /// Komble did not open.
    Komble(Result<(), String>),
    /// The program dialog: a row chosen, Make the app, Cancel.
    ProgramPick(usize),
    ProgramTake,
    /// A double click on a program row: take that one.
    ProgramTakeAt(usize),
    ProgramClose,
    /// An Install view (the dialog or an `--install=` window).
    Install(InstallAt, InstallMsg),
    /// Show in folder from another app (FileManager1): `items` | `folders` | `properties`.
    ShowFromBus {
        kind: String,
        paths: Vec<PathBuf>,
    },
}

/// Where an app card stands (`appStanding` in @ewe/shared): what its tile, its
/// list row, its menu (Open / Install now / Try again · Remove app / Hide app /
/// Cancel install) and the Applications place say. **Contract**: the menus (2b)
/// and the pane read it; 2c computes it from eep's activity.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    Ready,
    Updating,
    Waiting,
    Installing,
    Finishing,
    Failed,
}

/// How the app card (or app folder) at `path` stands now: `Ready` for anything
/// that is not an app in Applications.
pub fn standing(files: &Files, path: &std::path::Path) -> Standing {
    apps::row_at(files, path)
        .and_then(|r| app_state(files, r))
        .map(|s| s.standing)
        .unwrap_or(Standing::Ready)
}

/// Whether this eep makes an app of an archive (the menus' "Make an app").
pub fn takes_archives(files: &Files) -> bool {
    files.devices_state.apps.tools.eep_archives
}

/// Whether Komble is there (the menus' "Get apps…").
pub fn has_komble(files: &Files) -> bool {
    files.devices_state.apps.tools.komble
}

/// The devices area's dialogs (credentials, question, install, program), shown
/// through `dialogs::Dialog::Devices`.
#[derive(Debug, Clone, PartialEq)]
pub enum DevicesDialog {
    /// "Sign in": what the server asked for.
    Credentials(Credentials),
    /// "A question from the server".
    Question(Question),
    /// Make an app: "Which one starts <name>?".
    Program(apps::Program),
    /// The Install view of a card. It is not a libewe dialog: [`draws_own`] says
    /// so, `dialogs::view` leaves it out and [`overlay`] draws it.
    Install(Box<install::View>),
}

/// Whether a dialog of this area is drawn by the area itself ([`overlay`]), not
/// by `dialogs::view`'s modal.
pub fn draws_own(d: &DevicesDialog) -> bool {
    matches!(d, DevicesDialog::Install(_))
}

/// The card of a devices dialog (called by `dialogs::view`).
pub fn dialog<'a>(files: &'a Files, d: &'a DevicesDialog) -> ewe::widget::Dialog<'a, Message> {
    let _ = files;
    match d {
        DevicesDialog::Credentials(c) => mounts::credentials_dialog(c),
        DevicesDialog::Question(q) => mounts::question_dialog(q),
        DevicesDialog::Program(p) => apps::program_dialog(p),
        // drawn by `overlay` (`draws_own`); a modal never shows this
        DevicesDialog::Install(v) => ewe::widget::dialog(
            v.name()
                .map(str::to_string)
                .unwrap_or_else(|| INSTALL_TITLE.to_string()),
        )
        .on_close(Message::Devices(Msg::Install(
            InstallAt::Dialog,
            InstallMsg::Close,
        ))),
    }
}

/// "Connect to a server" (`dialogs::Dialog::Connect`, drawn here).
pub fn connect_dialog(files: &Files) -> ewe::widget::Dialog<'_, Message> {
    mounts::connect_dialog(files)
}

/// The Install view over window `win`, when it is open there (`view/mod.rs`
/// layers it): it is in the one dialog slot, so over that slot's window only.
pub fn overlay(files: &Files, win: window::Id) -> Option<Element<'_, Message>> {
    if !files.dialog_over(win) {
        return None;
    }
    install::overlay(files)
}

/// An `--install=` window's whole view (`view/mod.rs` asks first).
pub fn install_window(files: &Files, id: window::Id) -> Option<Element<'_, Message>> {
    install::window_view(files, id)
}

/// The title of an `--install=` window.
pub fn install_window_title(files: &Files, id: window::Id) -> Option<String> {
    install::window_title(files, id)
}

/// The devices area's state.
#[derive(Debug, Default)]
pub struct State {
    /// Device id → where it was mounted, while it is being disconnected.
    pub leaving: HashMap<String, PathBuf>,
    /// The Connect dialog's form while it is open.
    pub connect: Option<mounts::ConnectForm>,
    /// eep: tools, activity, icons, requests.
    pub apps: apps::Apps,
    /// The `--install=` windows.
    pub windows: HashMap<window::Id, install::View>,
    /// `--shot=connect-as:`: what to answer the server's ask with.
    pub shot_answer: Option<(String, String)>,
    /// Cards of Install windows asked for and not open yet.
    pub pending_windows: std::collections::VecDeque<PathBuf>,
}

/// The active pane of the focused window.
pub(crate) fn focused_pane(files: &Files) -> Option<PaneId> {
    files
        .focused
        .filter(|id| files.windows.contains_key(id))
        .or_else(|| files.windows.keys().next().copied())
        .and_then(|id| files.active_pane_of(id))
}

pub fn update(files: &mut Files, core: &Core, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Mount(id) => mounts::mount(files, id),
        Msg::Unmount(id) => mounts::unmount(files, id, false),
        Msg::Eject(id) => mounts::unmount(files, id, true),
        Msg::ConnectPlace(id) => mounts::connect_place(files, id),
        Msg::Connect(_) => {
            files.devices_state.connect = Some(mounts::ConnectForm::default());
            install::leave(files);
            files.show_dialog(Dialog::Connect, None);
            Task::none()
        }
        Msg::Started(Ok(())) | Msg::Replied => Task::none(),
        Msg::Started(Err(e)) => {
            files.toasts.push(toast(e).danger());
            Task::none()
        }
        Msg::ConnectScheme(k) => {
            let form = files.devices_state.connect.clone().unwrap_or_default();
            files.devices_state.connect = Some(form.with_scheme(k));
            Task::none()
        }
        Msg::ConnectUri(u) => {
            let form = files
                .devices_state
                .connect
                .get_or_insert_with(Default::default);
            form.uri = u;
            Task::none()
        }
        Msg::ConnectSubmit => mounts::connect_submit(files),
        Msg::ConnectCancel => {
            files.devices_state.connect = None;
            if files.dialog == Some(Dialog::Connect) {
                files.dialog = None;
            }
            Task::none()
        }
        Msg::Credential(f) => {
            mounts::edit_credentials(files, f);
            Task::none()
        }
        Msg::CredentialsReply(cancel) => mounts::reply_credentials(files, cancel),
        Msg::Answer(choice) => mounts::answer(files, choice),
        Msg::Tools(t) => {
            files.devices_state.apps.tools = t;
            Task::none()
        }
        Msg::Activity { list, initial } => apps::on_activity(files, list, initial),
        Msg::TilesFollow => {
            apps::tiles_follow(files);
            Task::none()
        }
        Msg::IconLoaded(path, stamp, pair) => {
            apps::icon_loaded(files, path, stamp, pair);
            Task::none()
        }
        Msg::OpenApp { path, .. } => apps::open_app(files, path),
        Msg::InstallApp(path) => install::open_dialog(files, path),
        Msg::StartApp(card, name) => apps::start_app(files, card, name),
        Msg::OpenStarted(id, r) => apps::open_started(files, id, r),
        Msg::AddStarted(id, r) => apps::add_started(files, id, r),
        Msg::MakeApp(path) => apps::make_app(files, path, None, None),
        Msg::RemoveApps(paths) => apps::remove_apps(files, paths),
        Msg::Removed(names, r) => apps::removed(files, names, r),
        Msg::CardsTrashed {
            verb,
            first,
            n,
            result,
        } => apps::cards_trashed(files, verb, first, n, result),
        Msg::GetApps => apps::get_apps(),
        Msg::Komble(Ok(())) => Task::none(),
        Msg::Komble(Err(e)) => {
            files.toasts.push(toast(e).danger());
            Task::none()
        }
        Msg::ProgramPick(i) => {
            if let Some(Dialog::Devices(DevicesDialog::Program(p))) = files.dialog.as_mut() {
                p.chosen = i.min(p.programs.len().saturating_sub(1));
            }
            Task::none()
        }
        Msg::ProgramTake => {
            let Some(Dialog::Devices(DevicesDialog::Program(p))) = files.dialog.take() else {
                return Task::none();
            };
            let program = p.programs.get(p.chosen).cloned();
            apps::make_app(files, p.archive, program, Some(p.name))
        }
        Msg::ProgramTakeAt(i) => {
            if let Some(Dialog::Devices(DevicesDialog::Program(p))) = files.dialog.as_mut() {
                p.chosen = i.min(p.programs.len().saturating_sub(1));
            }
            update(files, core, Msg::ProgramTake)
        }
        Msg::ProgramClose => {
            if matches!(
                files.dialog,
                Some(Dialog::Devices(DevicesDialog::Program(_)))
            ) {
                files.dialog = None;
            }
            Task::none()
        }
        Msg::Install(at, m) => install::update(files, core, at, m),
        Msg::ShowFromBus { kind, paths } => show_from_bus(files, core, &kind, paths),
    }
}

/// FileManager1: ShowItems selects the items in their folders, ShowFolders opens
/// the folders, ShowItemProperties shows the items' Properties — each in a new
/// window (`--select`, `--folders`, `--properties` of the old app).
fn show_from_bus(files: &mut Files, core: &Core, kind: &str, paths: Vec<PathBuf>) -> Task<Message> {
    if paths.is_empty() {
        return Task::none();
    }
    let launch = launch_for(kind, &paths);
    let open = files.open_window_with(core, launch);
    if kind == "properties" {
        return Task::batch([
            open,
            Task::done(Message::Dialog(crate::view::dialogs::Msg::Open(
                Dialog::properties(paths),
            ))),
        ]);
    }
    open
}

/// What a FileManager1 call opens: folders as tabs, or items selected in theirs.
pub fn launch_for(kind: &str, paths: &[PathBuf]) -> Launch {
    let mut opens: Vec<Open> = Vec::new();
    for p in paths {
        if kind == "folders" {
            opens.push(Open {
                folder: p.clone(),
                select: Vec::new(),
            });
            continue;
        }
        let folder = p
            .parent()
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        match opens.iter_mut().find(|o| o.folder == folder) {
            Some(o) => o.select.push(p.clone()),
            None => opens.push(Open {
                folder,
                select: vec![p.clone()],
            }),
        }
    }
    Launch {
        opens,
        properties: kind == "properties",
        ..Default::default()
    }
}

/// The back end's events this area owns (`devices-changed` is routed by `app.rs`
/// to [`changed`]).
pub fn on_event(files: &mut Files, event: &Event) -> Task<Message> {
    let p = &event.payload;
    match event.name.as_str() {
        "device-result" => mounts::on_result(files, p),
        "mount-ask" => match Credentials::from_payload(p) {
            // `--shot=connect-as:…`: the scene answers for the person
            Some(mut c) if files.devices_state.shot_answer.is_some() => {
                let (user, password) = files.devices_state.shot_answer.take().unwrap_or_default();
                c.user = user;
                c.password = password;
                files.show_dialog(Dialog::Devices(DevicesDialog::Credentials(c)), None);
                mounts::reply_credentials(files, false)
            }
            Some(c) => {
                install::leave(files);
                let focus = c.needs_user && !c.anonymous_ok;
                files.show_dialog(Dialog::Devices(DevicesDialog::Credentials(c)), None);
                if focus {
                    ewe::focus::to(mounts::user_field_id())
                } else {
                    Task::none()
                }
            }
            None => Task::none(),
        },
        "mount-question" => match Question::from_payload(p) {
            Some(q) => {
                install::leave(files);
                files.show_dialog(Dialog::Devices(DevicesDialog::Question(q)), None);
                Task::none()
            }
            None => Task::none(),
        },
        "eep-activity" => {
            let list: Vec<Activity> = serde_json::from_value(p.clone()).unwrap_or_default();
            apps::on_activity(files, list, false)
        }
        "eep-open" => apps::on_eep_open(files, p),
        "eep-add" => match apps::Added::from_payload(p) {
            Some(r) => apps::on_added(files, r),
            None => Task::none(),
        },
        "app-icon" => {
            let Some(path) = p["path"].as_str().map(PathBuf::from) else {
                return Task::none();
            };
            // the stamp of the row that asked, never looked up again here: two
            // panes that disagree about a card's mtime asked for one each
            let stamp = (
                p["mtime"].as_i64().unwrap_or_default(),
                p["bundle"].as_bool().unwrap_or_default(),
            );
            ewe::desktop::blocking(move || {
                let pair = apps::decode_icon(&path);
                (path, pair)
            })
            .map(move |(path, pair)| Message::Devices(Msg::IconLoaded(path, stamp, pair)))
        }
        "fm1" => {
            let kind = p["kind"].as_str().unwrap_or("").to_string();
            let paths = p["paths"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|x| x.as_str().map(PathBuf::from))
                        .collect()
                })
                .unwrap_or_default();
            Task::done(Message::Devices(Msg::ShowFromBus { kind, paths }))
        }
        _ => Task::none(),
    }
}

/// Start the area's back end (once) and read what it knows: the devices, eep's
/// tools and activity.
pub fn start() -> Task<Message> {
    crate::services::devices::start();
    Task::batch([refresh(), apps::probe_tools(), apps::read_activity()])
}

/// Read the devices (volumes, mounts, phones) on the GLib thread.
pub fn refresh() -> Task<Message> {
    glib::call_or_default(|| {
        crate::services::devices::monitor();
        let mut all = ewe_files_core::devices::list();
        all.extend(ewe_files_core::phones::list());
        all
    })
    .map(Message::DevicesLoaded)
}

/// `devices-changed`: the devices again, and the places (a mount under
/// `/run/media` or GVFS is a place too).
pub fn changed() -> Task<Message> {
    Task::batch([
        refresh(),
        ewe::desktop::blocking(|| {
            ewe_files_core::places::compute(&ewe_files_core::places::system_env())
        })
        .map(Message::PlacesLoaded),
    ])
}

/// The shortcut map while an Install view has the keyboard: Esc closes it,
/// nothing else reaches the folder under it. `None`: not this area's key.
pub fn act(files: &Files, action: crate::app::Action) -> Option<Task<Message>> {
    // Make an app's programs: ↑ ↓ choose (Enter is the dialog's primary button)
    // — in the window the dialog is over; another window's keys are its own
    let over_key_window = files.key_window().is_some_and(|w| files.dialog_over(w));
    if over_key_window
        && let Some(Dialog::Devices(DevicesDialog::Program(p))) = files.dialog.as_ref()
        && let crate::app::Action::Move(step, _) = action
    {
        let i = match step {
            ewe::selection::Step::Previous => p.chosen.saturating_sub(1),
            ewe::selection::Step::First => 0,
            ewe::selection::Step::Last => p.programs.len().saturating_sub(1),
            _ => p.chosen + 1,
        };
        return Some(Task::done(Message::Devices(Msg::ProgramPick(i))));
    }
    let at = install::escape(files, files.focused)?;
    Some(match action {
        crate::app::Action::Escape => {
            Task::done(Message::Devices(Msg::Install(at, InstallMsg::Close)))
        }
        crate::app::Action::Open => match install::enter(files, at) {
            Some(m) => Task::done(Message::Devices(Msg::Install(at, m))),
            None => Task::none(),
        },
        _ => Task::none(),
    })
}

/// A launch with `--install=<card>` is an Install window, not a folder window:
/// the first window becomes one (`init`).
/// The Install view of a card over the focused window (a bare `.eep` launch
/// argument, as 0.7.0's applyLaunch opened it).
pub fn install_dialog(files: &mut Files, card: PathBuf) -> Task<Message> {
    install::open_dialog(files, card)
}

pub fn install_launch(files: &mut Files, id: window::Id, card: PathBuf) -> Task<Message> {
    install::open_window(files, id, card)
}

/// A second launch with `--install=<card>`: a small window of its own.
pub fn open_install_window(files: &mut Files, core: &Core, card: PathBuf) -> Task<Message> {
    files.devices_state.pending_windows.push_back(card);
    core.open_window(install::window_spec())
}

/// A window opened: an Install window takes the card it was opened for.
/// `None`: not one of this area's windows.
pub fn window_opened(files: &mut Files, window: &ewe::app::Window) -> Option<Task<Message>> {
    if window.kind != install::KIND {
        return None;
    }
    let card = files.devices_state.pending_windows.pop_front()?;
    Some(install::open_window(files, window.id, card))
}

/// The first window's settings: an `--install=` launch is the small window.
pub fn settings(settings: ewe::app::Settings) -> ewe::app::Settings {
    if std::env::args().any(|a| a.starts_with("--install=")) {
        ewe::app::Settings {
            size: INSTALL_SIZE,
            remember_windows: false,
            ..settings
        }
    } else {
        settings
    }
}

/// An `--install=` window closed.
pub fn window_closed(files: &mut Files, id: window::Id) {
    files.devices_state.windows.remove(&id);
}

/// `--shot=<scene>` of this area: `applications` (the place opened), `open` (the
/// `--select=`ed row opened: an app starts, a card asks to be installed),
/// `install` (the Install view of the selected card, or the first card),
/// `make-app` (Make an app on the selected archive). `None`: not this area's.
pub fn shot(files: &mut Files, scene: &str, pane: PaneId) -> Option<Task<Message>> {
    let p = files.panes.get(&pane)?;
    let selected = p.only_selected().cloned();
    match scene {
        "applications" => {
            let dir = apps_dir(files)?.to_path_buf();
            Some(Task::done(Message::Pane(
                pane,
                crate::model::pane::Msg::Go(dir),
            )))
        }
        "open" => {
            let row = selected.or_else(|| p.rows.iter().find(|r| !r.dir).cloned())?;
            Some(Task::done(Message::Pane(
                pane,
                crate::model::pane::Msg::Activate(p.rows.iter().position(|r| r.path == row.path)?),
            )))
        }
        "install" => {
            let row = selected.or_else(|| p.rows.iter().find(|r| r.app.is_some()).cloned())?;
            Some(install::open_dialog(files, row.path))
        }
        "make-app" => {
            let row = selected?;
            Some(apps::make_app(files, row.path, None, None))
        }
        // the port's own scenes (the old app had none): the Connect dialog, a
        // connection to an address (`connect:<uri>`: the server's questions show),
        // the first phone in reach connected, the first mounted phone disconnected
        "connect" => Some(Task::done(Message::Devices(Msg::Connect(
            files
                .focused
                .or_else(|| files.windows.keys().next().copied())?,
        )))),
        "connect-phone" | "eject-phone" => {
            let eject = scene == "eject-phone";
            let d = files.devices.iter().find(|d| {
                d.id.starts_with(ewe_files_core::phones::PREFIX)
                    && if eject { d.mounted } else { d.can_mount }
            })?;
            Some(Task::done(Message::Devices(if eject {
                Msg::Unmount(d.id.clone())
            } else {
                Msg::Mount(d.id.clone())
            })))
        }
        // `connect-as:<user>:<password>:<uri>`: the server's ask is answered with
        // these (the reply goes back to GIO: `mount_reply` on the GLib thread)
        _ if scene.starts_with("connect-as:") => {
            let mut parts = scene["connect-as:".len()..].splitn(3, ':');
            let (user, password, uri) = (parts.next()?, parts.next()?, parts.next()?);
            files.devices_state.shot_answer = Some((user.to_string(), password.to_string()));
            files.devices_state.connect = Some(mounts::ConnectForm {
                scheme: Scheme::Ftp,
                uri: uri.to_string(),
            });
            Some(mounts::connect_submit(files))
        }
        _ => {
            let uri = scene.strip_prefix("connect:")?.to_string();
            files.devices_state.connect = Some(mounts::ConnectForm {
                scheme: Scheme::Ftp,
                uri,
            });
            Some(mounts::connect_submit(files))
        }
    }
}
