//! **Seam: menus** (phase 2b, with [`super::dialogs`]). Every context menu of the
//! old `App.tsx`: entry (a file, a folder, several, a Trash row, an app in
//! Applications), background (a folder, the Trash, Applications), sort, place /
//! device, tab, and the ⋯ menus (the compact header's and the narrow toolbar's).
//! Menus are data: a [`MenuKind`] names one, [`build`] turns it into libewe's
//! `menu()`.
//!
//! Toolbar menus open themselves (`menu_button`). The right-click menus are the
//! app's state (`files.menu`): a row, the pane's background, a place, a device
//! or a tab chip asks with a right press ([`Msg::RowPress`] …) and the menu
//! opens at the pointer through libewe's `menu_at` layer over the window
//! ([`layer`]); the Menu key and Shift+F10 open the selection's menu under its
//! row ([`cursor_id`]). Items that need a dialog send `Message::Dialog(..)`;
//! items that act on files send the other areas' entry points.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use ewe::app::{App as _, Core};
use ewe::iced::widget::Id;
use ewe::iced::{Task, window};
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{Menu, MenuAt, MenuItem, ToastId, menu, menu_at, menu_item, toast};

use crate::app::{Files, Message, TabId, WinMsg};
use crate::model::pane::{Mode, Msg as PaneMsg};
use crate::model::{FileKind, PaneId, Row, Sort, View};
use crate::services::phone::{self, Phone, SendOutcome};
use crate::services::tools::{self, Template, Tools};
use crate::view::devices::{self as devices_view, Standing};
use crate::view::dialogs::{self, Dialog};
use crate::view::{look, ops};

/// Which menu.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuKind {
    /// The toolbar's sort button.
    Sort(PaneId),
    /// The narrow toolbar's ⋯ (new folder, grid / list, sort, hidden).
    PaneMore(PaneId),
    /// The compact header's ⋯ (split, preview, operations, new window).
    More(window::Id),
    // ---- the right-click menus ----
    /// The pane's selection: a row was right-clicked (or the Menu key).
    Entry(PaneId),
    /// The pane's background (no row under the pointer).
    Background(PaneId),
    /// A place row, by its index in `files.places`.
    Place(usize),
    /// A device row, by its id.
    Device(String),
    /// A tab chip.
    Tab(window::Id, TabId),
}

/// The menu that is open (one in the app at a time).
#[derive(Debug, Clone, PartialEq)]
pub struct Open {
    pub kind: MenuKind,
    /// The window it is in.
    pub window: window::Id,
    /// Where it opens: at the pointer, a point, or under a widget.
    pub at: MenuAt,
    /// Opened from the keyboard: its first item takes the focus.
    pub keyboard: bool,
}

/// What the menus do.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// Open a menu where it naturally goes (under the ⋯ for `More`, under the
    /// selection for `Entry`, at the pointer for the rest).
    Open(MenuKind),
    Close,
    // ---- the area's own messages below ----
    /// Open a menu at a place (`--shot=menu` at a point, the keyboard's under a row).
    OpenAt {
        kind: MenuKind,
        at: MenuAt,
        keyboard: bool,
    },
    /// A row was right-clicked: it becomes the selection unless it is in it, its
    /// pane the active one, and its menu opens at the pointer.
    RowPress(PaneId, usize),
    /// The pane's background was right-clicked: the selection goes.
    BackgroundPress(PaneId),
    PlacePress(window::Id, usize),
    DevicePress(window::Id, String),
    TabPress(window::Id, TabId),
    /// The Menu key or Shift+F10: the active pane's selection (else its background).
    Key(window::Id),
    /// Open in new tab (`activate` false: behind the open one).
    OpenTab(window::Id, PathBuf, bool),
    /// Open in new window.
    OpenWindow(PathBuf),
    /// Duplicate tab / Split view / Move to new window / Close other tabs.
    DuplicateTab(window::Id, TabId),
    SplitTab(window::Id, TabId),
    TabToWindow(window::Id, TabId),
    CloseOtherTabs(window::Id, TabId),
    /// Open in Terminal.
    Terminal(PathBuf),
    /// Set as wallpaper.
    Wallpaper(PathBuf),
    /// Copy path (a folder's background): the text to the clipboard.
    CopyText(String),
    /// Keep in your account… / Sync settings… (ewe Sync).
    SyncKeep(PathBuf),
    SyncSettings,
    /// Send to <phone>.
    SendTo(Phone, Vec<PathBuf>),
    Sent(Phone, usize, Option<ToastId>, SendOutcome),
    /// The back end answered: tools, templates, phones in reach.
    Tools(Tools),
    Templates(Vec<Template>),
    Phones(Vec<Phone>),
    /// A detached action finished: `Err` is said in a toast, `Ok(Some(text))` too.
    Done(Result<Option<String>, String>),
}

/// What the menus keep beside `files.menu`: what the computer has (asked
/// once), the Templates folder, the phones in reach (asked as a menu opens).
#[derive(Debug, Default)]
pub struct State {
    pub tools: Tools,
    pub templates: Vec<Template>,
    pub phones: Vec<Phone>,
    /// When a menu or a dialog last closed: the Esc that closed it reaches the
    /// shortcut map too (Esc is global), and must not clear the selection.
    pub closed: Option<Instant>,
}

impl State {
    /// The Esc that closed a menu or a dialog, arriving at the shortcut map
    /// right after (one event, two listeners).
    pub fn swallows_escape(&self) -> bool {
        // not a clock: one key press arrives twice within a frame
        const SAME_PRESS: Duration = Duration::from_millis(150); // ewe-lint: allow
        self.closed.is_some_and(|t| t.elapsed() < SAME_PRESS)
    }
}

/// Ask for the tools and the templates (once, at start-up).
pub fn load(home: PathBuf) -> Task<Message> {
    Task::batch([
        ewe::desktop::blocking(tools::probe).map(|t| Message::Menu(Msg::Tools(t))),
        ewe::desktop::blocking(move || tools::templates(&home))
            .map(|t| Message::Menu(Msg::Templates(t))),
    ])
}

/// The id of the ⋯ button of a compact header (`--shot=more` opens under it).
pub fn more_id(win: window::Id) -> Id {
    Id::from(format!("fm-more-{win:?}"))
}

/// The id of a pane's cursor row (the Menu key opens the selection's menu under it).
pub fn cursor_id(pane: PaneId) -> Id {
    Id::from(format!("fm-cursor-{}", pane.0))
}

/// The window around `base`, with the open menu of window `win` over it.
pub fn layer<'a>(
    files: &'a Files,
    win: window::Id,
    base: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let open = files.menu.as_ref().filter(|m| m.window == win);
    let keyboard = open.is_some_and(|m| m.keyboard);
    menu_at(
        base,
        open.map(|m| (m.at.clone(), build(files, m.kind.clone()))),
    )
    .on_close(Message::Menu(Msg::Close))
    .from_keyboard(keyboard)
    .into()
}

/// The window a pane is shown in.
pub fn window_of(files: &Files, pane: PaneId) -> Option<window::Id> {
    files
        .windows
        .iter()
        .find(|(_, w)| w.tabs.iter().any(|t| t.panes.contains(&pane)))
        .map(|(id, _)| *id)
}

fn natural_at(kind: &MenuKind) -> MenuAt {
    match kind {
        MenuKind::More(win) => MenuAt::Widget(more_id(*win)),
        MenuKind::Entry(pane) => MenuAt::Widget(cursor_id(*pane)),
        _ => MenuAt::Pointer,
    }
}

fn kind_window(files: &Files, kind: &MenuKind) -> Option<window::Id> {
    match kind {
        MenuKind::Sort(p)
        | MenuKind::PaneMore(p)
        | MenuKind::Entry(p)
        | MenuKind::Background(p) => window_of(files, *p),
        MenuKind::More(w) | MenuKind::Tab(w, _) => Some(*w),
        MenuKind::Place(_) | MenuKind::Device(_) => files
            .focused
            .or_else(|| files.windows.keys().next().copied()),
    }
}

fn open(
    files: &mut Files,
    kind: MenuKind,
    at: MenuAt,
    keyboard: bool,
    window: Option<window::Id>,
) -> Task<Message> {
    let Some(window) = window.or_else(|| kind_window(files, &kind)) else {
        return Task::none();
    };
    // a menu of nothing (a phone that is away) does not open
    if !has_items(files, &kind) {
        files.menu = None;
        return Task::none();
    }
    let ask_phones = matches!(kind, MenuKind::Entry(_));
    files.menu = Some(Open {
        kind,
        window,
        at,
        keyboard,
    });
    if ask_phones {
        // who is in reach now (none without ewe Mobile): the menu shows the
        // last answer and takes the new one when it comes
        ewe::desktop::blocking(phone::status).map(|p| Message::Menu(Msg::Phones(p)))
    } else {
        Task::none()
    }
}

/// Whether a menu has anything in it (a phone that is away has nothing).
fn has_items(files: &Files, kind: &MenuKind) -> bool {
    match kind {
        MenuKind::Device(id) => files
            .devices
            .iter()
            .any(|d| d.id == *id && (d.mounted || d.can_mount)),
        MenuKind::Place(i) => *i < files.places.len(),
        MenuKind::Entry(p) => files.panes.get(p).is_some_and(|p| !p.selection.is_empty()),
        MenuKind::Background(p) | MenuKind::Sort(p) | MenuKind::PaneMore(p) => {
            files.panes.contains_key(p)
        }
        MenuKind::More(w) | MenuKind::Tab(w, _) => files.windows.contains_key(w),
    }
}

/// An item with a `check` in front when chosen, nothing otherwise (the old
/// menus' `p.view === 'grid' ? 'check' : null`).
fn check_item<'a>(label: String, on: bool, msg: Message) -> MenuItem<'a, Message> {
    let m = menu_item(label);
    if on { m.icon("check") } else { m }.on_press(msg)
}

fn say(files: &mut Files, text: String) {
    files.toasts.push(toast(text));
}

pub fn update(files: &mut Files, core: &Core, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Open(kind) => {
            let at = natural_at(&kind);
            let keyboard = matches!(kind, MenuKind::Entry(_));
            open(files, kind, at, keyboard, None)
        }
        Msg::OpenAt { kind, at, keyboard } => open(files, kind, at, keyboard, None),
        Msg::Close => {
            if files.menu.take().is_some() {
                files.menu_state.closed = Some(Instant::now());
            }
            Task::none()
        }
        Msg::RowPress(pane, i) => {
            let win = window_of(files, pane);
            let Some(p) = files.panes.get_mut(&pane) else {
                return Task::none();
            };
            if i >= p.rows.len() {
                return Task::none();
            }
            if !p.selection.is_selected(i) {
                p.selection.select_only(i);
            } else {
                p.selection.set_focus(Some(i));
            }
            let activate = match win {
                Some(w) => files.update(core, Message::Win(w, WinMsg::ActivatePane(pane))),
                None => Task::none(),
            };
            Task::batch([
                activate,
                open(files, MenuKind::Entry(pane), MenuAt::Pointer, false, win),
            ])
        }
        Msg::BackgroundPress(pane) => {
            let win = window_of(files, pane);
            if let Some(p) = files.panes.get_mut(&pane) {
                p.selection.clear();
            }
            let activate = match win {
                Some(w) => files.update(core, Message::Win(w, WinMsg::ActivatePane(pane))),
                None => Task::none(),
            };
            Task::batch([
                activate,
                open(
                    files,
                    MenuKind::Background(pane),
                    MenuAt::Pointer,
                    false,
                    win,
                ),
            ])
        }
        Msg::PlacePress(win, i) => {
            open(files, MenuKind::Place(i), MenuAt::Pointer, false, Some(win))
        }
        Msg::DevicePress(win, id) => open(
            files,
            MenuKind::Device(id),
            MenuAt::Pointer,
            false,
            Some(win),
        ),
        Msg::TabPress(win, tab) => open(
            files,
            MenuKind::Tab(win, tab),
            MenuAt::Pointer,
            false,
            Some(win),
        ),
        Msg::Key(win) => {
            let Some(pane) = files.active_pane_of(win) else {
                return Task::none();
            };
            let has_selection = files
                .panes
                .get(&pane)
                .is_some_and(|p| !p.selection.is_empty());
            if has_selection {
                open(
                    files,
                    MenuKind::Entry(pane),
                    MenuAt::Widget(cursor_id(pane)),
                    true,
                    Some(win),
                )
            } else {
                open(
                    files,
                    MenuKind::Background(pane),
                    MenuAt::Pointer,
                    true,
                    Some(win),
                )
            }
        }
        Msg::OpenTab(win, path, activate) => files.open_tab_at(win, path, activate),
        Msg::OpenWindow(path) => files.open_window_at(core, vec![path]),
        Msg::DuplicateTab(win, tab) => {
            let Some(path) = tab_path(files, win, tab) else {
                return Task::none();
            };
            files.open_tab_at(win, path, true)
        }
        Msg::SplitTab(win, tab) => {
            let select = files.update(core, Message::Win(win, WinMsg::SelectTab(tab)));
            let split = files.update(core, Message::Win(win, WinMsg::ToggleSplit));
            Task::batch([select, split])
        }
        Msg::TabToWindow(win, tab) => {
            let Some(path) = tab_path(files, win, tab) else {
                return Task::none();
            };
            let opened = files.open_window_at(core, vec![path]);
            let closed = files.update(core, Message::Win(win, WinMsg::CloseTab(tab)));
            Task::batch([opened, closed])
        }
        Msg::CloseOtherTabs(win, tab) => {
            let others: Vec<TabId> = files
                .win(win)
                .map(|w| w.tabs.iter().map(|t| t.id).filter(|t| *t != tab).collect())
                .unwrap_or_default();
            let mut tasks = vec![files.update(core, Message::Win(win, WinMsg::SelectTab(tab)))];
            for t in others {
                tasks.push(files.update(core, Message::Win(win, WinMsg::CloseTab(t))));
            }
            Task::batch(tasks)
        }
        Msg::Terminal(path) => {
            ewe::desktop::blocking(move || ewe_files_core::misc::open_terminal(&path).map(|_| None))
                .map(|r| Message::Menu(Msg::Done(r)))
        }
        Msg::Wallpaper(path) => ewe::desktop::blocking(move || {
            ewe_files_core::misc::set_wallpaper(&path).map(|()| Some(tr!("files-wallpaper-set")))
        })
        .map(|r| Message::Menu(Msg::Done(r))),
        Msg::CopyText(text) => {
            say(files, tr!("files-path-copied"));
            ewe::iced::clipboard::write(text)
        }
        Msg::SyncKeep(path) => ewe::desktop::blocking(move || {
            let p = path.to_string_lossy().into_owned();
            if ewe_files_core::misc::ewe_sync(&["--add-folder", &p]) {
                Ok(Some(tr!("files-sync-opening")))
            } else {
                Err(tr!("files-sync-could-not-open"))
            }
        })
        .map(|r| Message::Menu(Msg::Done(r))),
        Msg::SyncSettings => ewe::desktop::blocking(|| {
            if ewe_files_core::misc::ewe_sync(&["--pane", "folders"]) {
                Ok(None)
            } else {
                Err(tr!("files-sync-missing"))
            }
        })
        .map(|r| Message::Menu(Msg::Done(r))),
        Msg::SendTo(phone, paths) => {
            let wait = files
                .toasts
                .push(toast(tr!("files-sending-to", name = phone.name.clone())).busy());
            let asked = paths.len();
            let id = phone.id.clone();
            ewe::desktop::blocking(move || phone::send(&id, &paths))
                .map(move |o| Message::Menu(Msg::Sent(phone.clone(), asked, Some(wait), o)))
        }
        Msg::Sent(phone, asked, wait, outcome) => {
            if let Some(w) = wait {
                files.toasts.dismiss(w);
            }
            let name = if outcome.name.is_empty() {
                phone.name.clone()
            } else {
                outcome.name.clone()
            };
            let (text, kind) = send_words(&outcome, &name, asked);
            let t = toast(text);
            files.toasts.push(match kind {
                Tone::Success => t.success(),
                Tone::Danger => t.danger(),
                Tone::Info => t,
            });
            Task::none()
        }
        Msg::Tools(t) => {
            files.menu_state.tools = t;
            Task::none()
        }
        Msg::Templates(t) => {
            files.menu_state.templates = t;
            Task::none()
        }
        Msg::Phones(p) => {
            files.menu_state.phones = p;
            Task::none()
        }
        Msg::Done(result) => {
            match result {
                Ok(Some(text)) => files.toasts.push(toast(text).success()),
                Ok(None) => return Task::none(),
                Err(e) => files.toasts.push(toast(e).danger()),
            };
            Task::none()
        }
    }
}

/// How a send went, in words (`sendToast` in @ewe/shared).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Success,
    Danger,
    Info,
}

pub fn send_words(outcome: &SendOutcome, name: &str, asked: usize) -> (String, Tone) {
    let to = if name.is_empty() {
        tr!("files-your-phone")
    } else {
        name.to_string()
    };
    if !outcome.ok || outcome.sent == 0 {
        let text = if outcome.message.is_empty() {
            tr!("files-send-failed", name = to)
        } else {
            outcome.message.clone()
        };
        return (text, Tone::Danger);
    }
    let sent = if outcome.sent == 1 {
        tr!("files-sent-one", name = to)
    } else {
        tr!("files-sent-many", count = outcome.sent, name = to)
    };
    if outcome.failed > 0 {
        let text = tr!(
            "files-sent-some",
            sent = sent,
            failed = outcome.failed,
            asked = asked
        );
        return (text, Tone::Info);
    }
    (sent, Tone::Success)
}

fn tab_path(files: &Files, win: window::Id, tab: TabId) -> Option<PathBuf> {
    let w = files.win(win)?;
    let t = w.tabs.iter().find(|t| t.id == tab)?;
    files.panes.get(&t.active_pane()).map(|p| p.path.clone())
}

// ---------------------------------------------------------------------------
// The menus
// ---------------------------------------------------------------------------

/// The items of a menu.
pub fn build<'a>(files: &'a Files, kind: MenuKind) -> Menu<'a, Message> {
    match kind {
        MenuKind::Sort(pane) => sort_menu(files, pane),
        MenuKind::PaneMore(pane) => pane_more_menu(files, pane, true),
        MenuKind::More(win) => more_menu(files, win),
        MenuKind::Entry(pane) => entry_menu(files, pane),
        MenuKind::Background(pane) => background_menu(files, pane),
        MenuKind::Place(i) => place_menu(files, i),
        MenuKind::Device(id) => device_menu(files, &id),
        MenuKind::Tab(win, tab) => tab_menu(files, win, tab),
    }
}

/// An item with an icon (the old `item(id, label, icon, run)`).
fn item<'a>(label: String, icon: &'a str, msg: Message) -> MenuItem<'a, Message> {
    menu_item(label).icon(icon).on_press(msg)
}

/// The Applications folder (`places::apps_dir`, as the places list says).
pub fn apps_dir(files: &Files) -> Option<PathBuf> {
    files
        .places
        .iter()
        .find(|p| p.id == "applications")
        .map(|p| PathBuf::from(&p.path))
}

/// A card or app folder right in Applications.
pub fn in_apps(files: &Files, path: &Path) -> bool {
    apps_dir(files).is_some_and(|d| path.parent() == Some(d.as_path()))
}

/// Every row is an app's card in Applications (`removesApps`).
pub fn removes_apps(files: &Files, rows: &[&Row]) -> bool {
    !rows.is_empty()
        && rows
            .iter()
            .all(|r| r.app.is_some() && in_apps(files, &r.path))
}

/// The other pane of a split tab, as the menus offer it ("Open in the other pane").
fn other_pane(files: &Files, pane: PaneId) -> Option<PaneId> {
    let win = window_of(files, pane)?;
    let tab = files.win(win)?.tab();
    if !tab.is_split() || !tab.panes.contains(&pane) {
        return None;
    }
    tab.panes.iter().copied().find(|p| *p != pane)
}

/// The kinds a quick look shows (`VIEWABLE_KINDS`).
fn viewable(kind: FileKind) -> bool {
    matches!(
        kind,
        FileKind::Image
            | FileKind::Video
            | FileKind::Audio
            | FileKind::Text
            | FileKind::Code
            | FileKind::Pdf
    )
}

/// An AppImage, by its name.
pub fn is_app_image(name: &str) -> bool {
    name.to_lowercase().ends_with(".appimage")
}

/// An archive eep makes an app of (`isAppArchive`): a name, then one of these.
pub fn is_app_archive(name: &str) -> bool {
    let lower = name.to_lowercase();
    [
        ".tar.gz", ".tgz", ".tar.xz", ".txz", ".tar.zst", ".tzst", ".tar.bz2", ".tbz2", ".zip",
    ]
    .iter()
    .any(|ext| lower.len() > ext.len() && lower.ends_with(ext))
}

/// What ewe Sync offers for a folder (`syncAction`): its settings inside a
/// synced folder, "Keep in your account…" for a folder of home that holds none.
fn sync_item<'a>(files: &'a Files, path: &Path) -> Option<MenuItem<'a, Message>> {
    if !files.menu_state.tools.ewe_sync {
        return None;
    }
    let inside = |p: &Path, root: &Path| p == root || p.starts_with(root);
    let synced = |pl: &ewe_files_core::places::Place| pl.sync.is_some();
    if files
        .places
        .iter()
        .any(|pl| synced(pl) && inside(path, Path::new(&pl.path)))
    {
        return Some(item(
            tr!("files-sync-settings"),
            "refresh-cw",
            Message::Menu(Msg::SyncSettings),
        ));
    }
    let home = &files.home;
    if home.as_os_str().is_empty() || home == Path::new("/") || path == home || !inside(path, home)
    {
        return None;
    }
    if files
        .places
        .iter()
        .any(|pl| synced(pl) && inside(Path::new(&pl.path), path))
    {
        return None;
    }
    Some(item(
        tr!("files-sync-keep"),
        "cloud",
        Message::Menu(Msg::SyncKeep(path.to_path_buf())),
    ))
}

/// "Send to <phone>": one item for one phone, a submenu for several; none
/// without files or phones.
fn send_items<'a>(
    files: &'a Files,
    paths: Vec<PathBuf>,
    m: Menu<'a, Message>,
) -> Menu<'a, Message> {
    let phones = &files.menu_state.phones;
    if paths.is_empty() || phones.is_empty() {
        return m;
    }
    let send = |p: &Phone, label: String| {
        item(
            label,
            "smartphone",
            Message::Menu(Msg::SendTo(p.clone(), paths.clone())),
        )
    };
    if let [only] = phones.as_slice() {
        return m.item(send(only, tr!("files-send-to", name = only.name.clone())));
    }
    let mut sub = menu();
    for p in phones {
        sub = sub.item(send(p, p.name.clone()));
    }
    m.item(
        menu_item(tr!("files-send-to-phone"))
            .icon("smartphone")
            .submenu(sub),
    )
}

/// The menu of a pane's selection (`entryMenu`).
pub fn entry_menu<'a>(files: &'a Files, pane_id: PaneId) -> Menu<'a, Message> {
    let Some(pane) = files.panes.get(&pane_id) else {
        return menu();
    };
    let sel = pane.selected();
    let Some(cursor) = pane
        .selection
        .focus()
        .filter(|i| pane.selection.is_selected(*i))
        .or_else(|| pane.selection.first())
    else {
        return menu();
    };
    let Some(entry) = pane.rows.get(cursor) else {
        return menu();
    };
    let paths: Vec<PathBuf> = sel.iter().map(|r| r.path.clone()).collect();
    let many = paths.len() > 1;
    let props = || {
        item(
            tr!("files-properties"),
            "info",
            Message::Dialog(dialogs::Msg::Open(Dialog::properties(paths.clone()))),
        )
        .shortcut(["Alt", "Enter"])
    };
    let mut m = menu();

    if pane.mode() == Mode::Trash {
        return m
            .item(item(
                tr!("files-restore"),
                "rotate-ccw",
                Message::Ops(ops::Msg::Restore(pane_id)),
            ))
            .item(
                item(
                    tr!("files-delete-forever"),
                    "trash-2",
                    Message::Ops(ops::Msg::DeleteForever(pane_id)),
                )
                .danger(),
            )
            .divider()
            .item(item(
                tr!("files-properties"),
                "info",
                Message::Dialog(dialogs::Msg::Open(Dialog::properties(paths.clone()))),
            ));
    }

    if removes_apps(files, &sel) {
        // Applications: these are apps, not files
        let standing = devices_view::standing(files, &entry.path);
        let pending = !matches!(standing, Standing::Ready | Standing::Updating);
        let busy = matches!(standing, Standing::Installing | Standing::Finishing);
        let open_app = Message::Devices(devices_view::Msg::OpenApp {
            pane: pane_id,
            path: entry.path.clone(),
        });
        m = if pending {
            let label = if standing == Standing::Failed {
                tr!("files-try-again")
            } else {
                tr!("files-install-now")
            };
            m.item(item(label, "download", open_app).disabled(many || busy))
        } else {
            m.item(item(tr!("files-open"), "external-link", open_app).disabled(many))
        };
        let n = sel.len();
        let all_pending = sel.iter().all(|r| {
            !matches!(
                devices_view::standing(files, &r.path),
                Standing::Ready | Standing::Updating
            )
        });
        let all_system = sel.iter().all(|r| r.app.as_ref().is_some_and(|a| a.system));
        let removal = match (all_pending, all_system, n) {
            (true, _, 1) => tr!("files-cancel-install"),
            (true, _, _) => tr!("files-cancel-installs", count = n),
            (_, true, 1) => tr!("files-hide-app"),
            (_, true, _) => tr!("files-hide-apps", count = n),
            (_, _, 1) => tr!("files-remove-app"),
            _ => tr!("files-remove-apps", count = n),
        };
        return m
            .divider()
            .item(
                item(
                    removal,
                    "trash-2",
                    Message::Devices(devices_view::Msg::RemoveApps(paths.clone())),
                )
                .shortcut(["Del"])
                .danger(),
            )
            .divider()
            .item(props());
    }

    let kind = entry.kind;
    m = m.item(
        item(
            tr!("files-open"),
            if entry.dir {
                "folder-open"
            } else {
                "external-link"
            },
            Message::Pane(pane_id, PaneMsg::Activate(cursor)),
        )
        .disabled(many),
    );
    if entry.dir {
        let win = window_of(files, pane_id);
        if let Some(win) = win {
            m = m
                .item(
                    item(
                        tr!("files-open-in-new-tab"),
                        "plus",
                        Message::Menu(Msg::OpenTab(win, entry.path.clone(), false)),
                    )
                    .disabled(many),
                )
                .item(
                    item(
                        tr!("files-open-in-new-window"),
                        "app-window",
                        Message::Menu(Msg::OpenWindow(entry.path.clone())),
                    )
                    .disabled(many),
                );
        }
        if let Some(other) = other_pane(files, pane_id)
            && !many
        {
            m = m.item(item(
                tr!("files-open-in-other-pane"),
                "columns-2",
                Message::Pane(other, PaneMsg::Go(entry.path.clone())),
            ));
        }
    } else {
        if !many && viewable(kind) {
            m = m.item(
                item(
                    tr!("files-quick-look"),
                    "eye",
                    Message::Look(look::Msg::QuickLook(pane_id)),
                )
                .shortcut(["Space"]),
            );
        }
        if entry.app.is_none() {
            m = m.item(item(
                tr!("files-open-with"),
                "app-window",
                Message::Dialog(dialogs::Msg::Open(Dialog::open_with(paths.clone()))),
            ));
        }
        if !many && kind == FileKind::Archive {
            m = m
                .item(item(
                    tr!("files-extract-here"),
                    "archive",
                    Message::Dialog(dialogs::Msg::ExtractHere(entry.path.clone(), pane_id)),
                ))
                .item(item(
                    tr!("files-extract-to"),
                    "folder-open",
                    Message::Dialog(dialogs::Msg::Open(Dialog::extract_to(
                        files,
                        entry.path.clone(),
                        pane_id,
                    ))),
                ));
        }
        if !many && is_app_archive(&entry.name) && files.menu_state.tools.eep_archives {
            m = m.item(item(
                tr!("files-make-app"),
                "package",
                Message::Devices(devices_view::Msg::MakeApp(entry.path.clone())),
            ));
        }
        if !many && (entry.is_executable() || is_app_image(&entry.name)) {
            m = m.item(item(
                tr!("files-run"),
                "play",
                Message::Dialog(dialogs::Msg::Open(Dialog::run(entry.path.clone()))),
            ));
        }
        if !many
            && matches!(kind, FileKind::Image | FileKind::Video)
            && files.menu_state.tools.ewe_conf
        {
            m = m.item(item(
                tr!("files-set-wallpaper"),
                "image",
                Message::Menu(Msg::Wallpaper(entry.path.clone())),
            ));
        }
    }
    m = m.item(item(
        tr!("files-compress"),
        "archive",
        Message::Dialog(dialogs::Msg::Open(Dialog::compress(paths.clone(), pane_id))),
    ));
    let sendable: Vec<PathBuf> = sel
        .iter()
        .filter(|r| !r.dir && r.path.is_absolute())
        .map(|r| r.path.clone())
        .collect();
    m = send_items(files, sendable, m);
    m = m
        .divider()
        .item(
            item(
                tr!("files-cut"),
                "scissors",
                Message::Ops(ops::Msg::Cut(pane_id)),
            )
            .shortcut(["Ctrl", "X"]),
        )
        .item(
            item(
                tr!("files-copy"),
                "copy",
                Message::Ops(ops::Msg::Copy(pane_id)),
            )
            .shortcut(["Ctrl", "C"]),
        );
    if entry.dir && !many {
        m = m.item(item(
            tr!("files-paste-into"),
            "clipboard",
            Message::Ops(ops::Msg::PasteInto(entry.path.clone())),
        ));
    }
    if let Some(other) = other_pane(files, pane_id)
        && let Some(op) = files.panes.get(&other)
        && op.mode() == Mode::Folder
    {
        let name = crate::model::format::base_name(&op.path);
        let name = if name.is_empty() {
            "/".to_string()
        } else {
            name
        };
        let transfer = |copy: bool| {
            Message::Ops(ops::Msg::Transfer {
                paths: paths.clone(),
                dest: op.path.clone(),
                copy,
            })
        };
        m = m
            .item(item(
                tr!("files-copy-to", name = name.clone()),
                "columns-2",
                transfer(true),
            ))
            .item(item(
                tr!("files-move-to", name = name),
                "columns-2",
                transfer(false),
            ));
    }
    m = m.divider();
    m = if many {
        m.item(
            item(
                tr!("files-rename-many"),
                "square-pen",
                Message::Ops(ops::Msg::Rename(pane_id)),
            )
            .shortcut(["F2"]),
        )
    } else {
        m.item(
            item(
                tr!("files-rename"),
                "pencil",
                Message::Ops(ops::Msg::Rename(pane_id)),
            )
            .shortcut(["F2"])
            // search results and the Trash have no rename in place
            .disabled(pane.mode() != Mode::Folder),
        )
    };
    m = m
        .item(item(
            if many {
                tr!("files-create-links")
            } else {
                tr!("files-create-link")
            },
            "link",
            Message::Ops(ops::Msg::CreateLink(pane_id)),
        ))
        .item(item(
            if many {
                tr!("files-copy-paths")
            } else {
                tr!("files-copy-path")
            },
            "copy",
            Message::Ops(ops::Msg::CopyPath(pane_id)),
        ));
    if entry.dir && !many {
        m = m.item(item(
            tr!("files-open-terminal"),
            "terminal",
            Message::Menu(Msg::Terminal(entry.path.clone())),
        ));
        if let Some(sync) = sync_item(files, &entry.path) {
            m = m.divider().item(sync);
        }
    }
    m.divider()
        .item(
            item(
                tr!("files-move-to-trash"),
                "trash-2",
                Message::Ops(ops::Msg::Trash(pane_id)),
            )
            .shortcut(["Del"])
            .danger(),
        )
        .item(
            item(
                tr!("files-delete-forever"),
                "trash-2",
                Message::Ops(ops::Msg::DeleteForever(pane_id)),
            )
            .shortcut(["Shift", "Del"])
            .danger(),
        )
        .divider()
        .item(props())
}

/// The menu of a pane's background (`backgroundMenu`).
pub fn background_menu<'a>(files: &'a Files, pane_id: PaneId) -> Menu<'a, Message> {
    let Some(pane) = files.panes.get(&pane_id) else {
        return menu();
    };
    let select_all = || {
        item(
            tr!("files-select-all"),
            "check",
            Message::Pane(pane_id, PaneMsg::SelectAll),
        )
        .shortcut(["Ctrl", "A"])
    };
    if pane.mode() == Mode::Trash {
        let win = window_of(files, pane_id);
        let mut empty = menu_item(tr!("files-empty-trash")).icon("trash-2").danger();
        empty = match win {
            Some(w) if !pane.rows.is_empty() => {
                empty.on_press(Message::Ops(ops::Msg::EmptyTrash(w)))
            }
            _ => empty.disabled(true),
        };
        return menu().item(empty).item(select_all());
    }
    let writable = pane.writable;
    let vp = pane.prefs(&files.prefs);
    let paste = || {
        item(
            tr!("files-paste"),
            "clipboard",
            Message::Ops(ops::Msg::Paste(pane_id)),
        )
        .shortcut(["Ctrl", "V"])
        .disabled(!writable)
    };
    let set_view = |v: View| Message::Pane(pane_id, PaneMsg::SetView(v));
    if apps_dir(files).as_deref() == Some(pane.path.as_path()) {
        // Applications: where apps come from, not "New folder"
        let mut m = menu();
        if files.menu_state.tools.komble {
            m = m
                .item(item(
                    tr!("files-get-apps"),
                    "download",
                    Message::Devices(devices_view::Msg::GetApps),
                ))
                .divider();
        }
        return m
            .item(paste())
            .item(select_all())
            .divider()
            .item(
                item(
                    tr!("files-grid"),
                    if vp.view == View::Grid {
                        "check"
                    } else {
                        "layout-grid"
                    },
                    set_view(View::Grid),
                )
                .shortcut(["Ctrl", "1"]),
            )
            .item(
                item(
                    tr!("files-list"),
                    if vp.view == View::List {
                        "check"
                    } else {
                        "list"
                    },
                    set_view(View::List),
                )
                .shortcut(["Ctrl", "2"]),
            )
            .item(
                item(
                    tr!("files-refresh"),
                    "refresh-cw",
                    Message::Pane(pane_id, PaneMsg::Reload),
                )
                .shortcut(["F5"]),
            );
    }

    let mut new_file = menu().item(item(
        tr!("files-empty-file"),
        "file",
        Message::Ops(ops::Msg::NewFile(pane_id, None)),
    ));
    if !files.menu_state.templates.is_empty() {
        new_file = new_file.divider();
        for t in &files.menu_state.templates {
            new_file = new_file.item(item(
                t.name.clone(),
                "file-text",
                Message::Ops(ops::Msg::NewFile(pane_id, Some(t.path.clone()))),
            ));
        }
    }
    let mut view = menu()
        .item(
            check_item(
                tr!("files-grid"),
                vp.view == View::Grid,
                set_view(View::Grid),
            )
            .shortcut(["Ctrl", "1"]),
        )
        .item(
            check_item(
                tr!("files-list"),
                vp.view == View::List,
                set_view(View::List),
            )
            .shortcut(["Ctrl", "2"]),
        )
        .divider();
    for s in Sort::ALL {
        view = view.item(check_item(
            tr!(s.sort_by_id()),
            vp.sort == s,
            Message::Pane(pane_id, PaneMsg::SetSort(s)),
        ));
    }
    view = view.item(check_item(
        tr!("files-descending"),
        vp.desc,
        Message::Pane(pane_id, PaneMsg::ToggleDesc),
    ));
    let folder = pane.path.clone();
    let mut m = menu()
        .item(
            item(
                tr!("files-new-folder"),
                "folder-plus",
                Message::Ops(ops::Msg::NewFolder(pane_id)),
            )
            .shortcut(["Ctrl", "Shift", "N"])
            .disabled(!writable || pane.mode() != Mode::Folder),
        )
        .item(
            menu_item(tr!("files-new-file"))
                .icon("file-plus")
                .disabled(!writable)
                .submenu(new_file),
        )
        .item(paste())
        .divider()
        .item(select_all())
        .item(
            item(
                if vp.hidden {
                    tr!("files-hide-hidden")
                } else {
                    tr!("files-show-hidden")
                },
                if vp.hidden { "eye-off" } else { "eye" },
                Message::Pane(pane_id, PaneMsg::ToggleHidden),
            )
            .shortcut(["Ctrl", "H"]),
        )
        .item(
            menu_item(tr!("files-view"))
                .icon(if vp.view == View::Grid {
                    "layout-grid"
                } else {
                    "list"
                })
                .submenu(view),
        )
        .divider()
        .item(item(
            tr!("files-open-terminal"),
            "terminal",
            Message::Menu(Msg::Terminal(folder.clone())),
        ))
        .item(item(
            tr!("files-copy-path"),
            "copy",
            Message::Menu(Msg::CopyText(folder.to_string_lossy().into_owned())),
        ))
        .item(item(
            tr!("files-properties"),
            "info",
            Message::Dialog(dialogs::Msg::Open(Dialog::properties(vec![folder.clone()]))),
        ));
    if let Some(sync) = sync_item(files, &folder) {
        m = m.divider().item(sync);
    }
    m
}

/// The menu of a place row (`placeMenu` with a place).
pub fn place_menu<'a>(files: &'a Files, index: usize) -> Menu<'a, Message> {
    let Some(place) = files.places.get(index) else {
        return menu();
    };
    let Some(win) = files
        .focused
        .or_else(|| files.windows.keys().next().copied())
    else {
        return menu();
    };
    let path = PathBuf::from(&place.path);
    let mut m = menu()
        .item(item(
            tr!("files-open"),
            "folder-open",
            Message::Places(win, crate::app::PlacesMsg::Open(index)),
        ))
        .item(item(
            tr!("files-open-in-new-tab"),
            "plus",
            Message::Menu(Msg::OpenTab(win, path.clone(), false)),
        ))
        .item(item(
            tr!("files-open-in-new-window"),
            "app-window",
            Message::Menu(Msg::OpenWindow(path.clone())),
        ));
    if place.path == crate::model::pane::TRASH {
        m = m.divider().item(
            item(
                tr!("files-empty-trash"),
                "trash-2",
                Message::Ops(ops::Msg::EmptyTrash(win)),
            )
            .danger(),
        );
    } else {
        m = m.divider().item(item(
            tr!("files-properties"),
            "info",
            Message::Dialog(dialogs::Msg::Open(Dialog::properties(vec![path]))),
        ));
    }
    if let Some(d) = files
        .devices
        .iter()
        .find(|d| d.mounted && d.path.as_deref() == Some(place.path.as_str()))
    {
        m = device_actions(m, d);
    }
    m
}

fn device_actions<'a>(
    mut m: Menu<'a, Message>,
    d: &ewe_files_core::devices::Device,
) -> Menu<'a, Message> {
    if d.can_unmount {
        m = m.item(item(
            tr!("files-disconnect"),
            "eject",
            Message::Devices(devices_view::Msg::Unmount(d.id.clone())),
        ));
    }
    if d.can_eject {
        m = m.item(item(
            tr!("files-eject"),
            "eject",
            Message::Devices(devices_view::Msg::Eject(d.id.clone())),
        ));
    }
    m
}

/// The menu of a device row (`placeMenu` with a device); empty for a phone
/// that is away (nothing can be done to it), and then no menu opens.
pub fn device_menu<'a>(files: &'a Files, id: &str) -> Menu<'a, Message> {
    let Some(d) = files.devices.iter().find(|d| d.id == id) else {
        return menu();
    };
    let Some(win) = files
        .focused
        .or_else(|| files.windows.keys().next().copied())
    else {
        return menu();
    };
    let m = menu();
    if d.mounted {
        let m = m.item(item(
            tr!("files-open"),
            "folder-open",
            Message::Places(win, crate::app::PlacesMsg::Device(d.id.clone())),
        ));
        device_actions(m, d)
    } else if d.can_mount {
        m.item(item(
            tr!("files-connect"),
            "plug",
            Message::Devices(devices_view::Msg::Mount(d.id.clone())),
        ))
    } else {
        m
    }
}

/// The menu of a tab chip (`tabMenu`).
pub fn tab_menu<'a>(files: &'a Files, win: window::Id, tab: TabId) -> Menu<'a, Message> {
    let Some(w) = files.win(win) else {
        return menu();
    };
    let Some(t) = w.tabs.iter().find(|t| t.id == tab) else {
        return menu();
    };
    menu()
        .item(item(
            tr!("files-duplicate-tab"),
            "copy",
            Message::Menu(Msg::DuplicateTab(win, tab)),
        ))
        .item(
            item(
                if t.is_split() {
                    tr!("files-close-split")
                } else {
                    tr!("files-split-view")
                },
                "columns-2",
                Message::Menu(Msg::SplitTab(win, tab)),
            )
            .shortcut(["F3"]),
        )
        .item(item(
            tr!("files-move-to-new-window"),
            "app-window",
            Message::Menu(Msg::TabToWindow(win, tab)),
        ))
        .divider()
        .item(
            item(
                tr!("files-close-tab"),
                "x",
                Message::Win(win, WinMsg::CloseTab(tab)),
            )
            .shortcut(["Ctrl", "W"]),
        )
        .item(
            menu_item(tr!("files-close-other-tabs"))
                .on_press(Message::Menu(Msg::CloseOtherTabs(win, tab)))
                .disabled(w.tabs.len() < 2),
        )
}

/// Sort by name / modified / size / type, Descending.
pub fn sort_menu<'a>(files: &'a Files, pane: PaneId) -> Menu<'a, Message> {
    let Some(p) = files.panes.get(&pane) else {
        return menu();
    };
    let vp = p.prefs(&files.prefs);
    let mut m = menu();
    for s in Sort::ALL {
        m = m.item(
            menu_item(ewe::tr!(s.sort_by_id()))
                .checked(vp.sort == s)
                .on_press(Message::Pane(pane, PaneMsg::SetSort(s))),
        );
    }
    m.divider().item(
        menu_item(ewe::tr!("files-descending"))
            .checked(vp.desc)
            .on_press(Message::Pane(pane, PaneMsg::ToggleDesc)),
    )
}

/// The narrow and medium toolbars' ⋯: New folder (narrow only), Grid, List,
/// the sorts, Descending, hidden files.
pub fn pane_more_menu<'a>(
    files: &'a Files,
    pane: PaneId,
    with_new_folder: bool,
) -> Menu<'a, Message> {
    let Some(p) = files.panes.get(&pane) else {
        return menu();
    };
    let vp = p.prefs(&files.prefs);
    let mut m = menu();
    if with_new_folder {
        m = m.item(
            menu_item(ewe::tr!("files-new-folder"))
                .icon("folder-plus")
                .shortcut(["Ctrl", "Shift", "N"])
                .disabled(!p.writable || p.is_trash())
                .on_press(Message::Pane(pane, PaneMsg::NewFolder)),
        );
    }
    m = m
        .item(
            menu_item(ewe::tr!("files-grid"))
                .icon(if vp.view == View::Grid {
                    "check"
                } else {
                    "layout-grid"
                })
                .shortcut(["Ctrl", "1"])
                .on_press(Message::Pane(pane, PaneMsg::SetView(View::Grid))),
        )
        .item(
            menu_item(ewe::tr!("files-list"))
                .icon(if vp.view == View::List {
                    "check"
                } else {
                    "list"
                })
                .shortcut(["Ctrl", "2"])
                .on_press(Message::Pane(pane, PaneMsg::SetView(View::List))),
        )
        .divider();
    for s in Sort::ALL {
        m = m.item(
            menu_item(ewe::tr!(s.sort_by_id()))
                .checked(vp.sort == s)
                .on_press(Message::Pane(pane, PaneMsg::SetSort(s))),
        );
    }
    m.item(
        menu_item(ewe::tr!("files-descending"))
            .checked(vp.desc)
            .on_press(Message::Pane(pane, PaneMsg::ToggleDesc)),
    )
    .divider()
    .item(
        menu_item(if vp.hidden {
            ewe::tr!("files-hide-hidden")
        } else {
            ewe::tr!("files-show-hidden")
        })
        .icon(if vp.hidden { "eye-off" } else { "eye" })
        .shortcut(["Ctrl", "H"])
        .on_press(Message::Pane(pane, PaneMsg::ToggleHidden)),
    )
}

/// The compact header's ⋯: Split view, Preview, Operations, New window.
pub fn more_menu<'a>(files: &'a Files, win: window::Id) -> Menu<'a, Message> {
    let Some(w) = files.win(win) else {
        return menu();
    };
    let split = w.tab().is_split();
    let preview = w.preview_overlay;
    let mut m = menu()
        .item(
            menu_item(if split {
                ewe::tr!("files-close-split")
            } else {
                ewe::tr!("files-split-view")
            })
            .icon("columns-2")
            .shortcut(["F3"])
            .on_press(Message::Win(win, WinMsg::ToggleSplit)),
        )
        .item(
            menu_item(if preview {
                ewe::tr!("files-hide-preview")
            } else {
                ewe::tr!("files-preview")
            })
            .icon("panel-right")
            .shortcut(["F9"])
            .on_press(Message::Win(win, WinMsg::TogglePreview)),
        );
    if files.ops.has_jobs() {
        m = m.item(
            menu_item(ewe::tr!("files-operations"))
                .icon(if files.ops.running() {
                    "refresh-cw"
                } else {
                    "circle-check"
                })
                .on_press(Message::Ops(super::ops::Msg::TogglePanel(win))),
        );
    }
    m.divider().item(
        menu_item(ewe::tr!("files-new-window"))
            .icon("app-window")
            .shortcut(["Ctrl", "N"])
            .on_press(Message::Win(win, WinMsg::NewWindow)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_archives_and_app_images_by_name() {
        assert!(is_app_archive("Antigravity.tar.gz"));
        assert!(is_app_archive("tool.ZIP"));
        assert!(!is_app_archive(".zip"));
        assert!(!is_app_archive("disk.7z"));
        assert!(!is_app_archive("notes.gz"));
        assert!(is_app_image("Krita-5.AppImage"));
        assert!(!is_app_image("Krita.tar"));
    }

    #[test]
    fn send_words_as_the_old_toasts() {
        let o = |ok, sent, failed, message: &str| SendOutcome {
            ok,
            name: "Pixel".into(),
            sent,
            failed,
            message: message.into(),
        };
        assert_eq!(
            send_words(&o(true, 1, 0, ""), "Pixel", 1),
            ("Sent to Pixel".into(), Tone::Success)
        );
        assert_eq!(
            send_words(&o(true, 3, 0, ""), "Pixel", 3).0,
            "Sent 3 files to Pixel"
        );
        assert_eq!(
            send_words(&o(true, 2, 1, ""), "Pixel", 3),
            (
                "Sent 2 files to Pixel; 1 of 3 could not be sent".into(),
                Tone::Info
            )
        );
        assert_eq!(
            send_words(&o(false, 0, 0, "Pixel is not in reach"), "Pixel", 1),
            ("Pixel is not in reach".into(), Tone::Danger)
        );
        assert_eq!(send_words(&o(true, 0, 1, ""), "Pixel", 1).1, Tone::Danger);
    }
}
