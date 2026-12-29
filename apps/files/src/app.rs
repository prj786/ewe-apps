//! The app: windows, tabs, panes, the places panel, keys, prefs, thumbnails, and
//! the seams the phase-2 work plugs into. See "Architecture" in
//! `docs/FILES-LIBEWE.md` for the map; the short version:
//!
//! - [`Message`] is a tree. Every window's chrome speaks `Win(id, WinMsg)`, every
//!   pane `Pane(PaneId, pane::Msg)`, the places panel `Places(id, PlacesMsg)`,
//!   the shortcut map `Key(Action)` (resolved against the focused window), the
//!   back end's events `Event`, and each phase-2 area has one arm —
//!   `Ops(ops::Msg)`, `Dialog(dialogs::Msg)`, `Menu(menus::Msg)`,
//!   `Look(look::Msg)`, `Devices(devices::Msg)` — routed to its module's `update`.
//! - Panes are global (`panes: HashMap<PaneId, Pane>`); a window's tabs name
//!   them. A pane id is unique in the process: watch keys and list ids use it.
//! - Nothing here touches the disk: every call is a `Task` (`ewe::desktop::blocking`
//!   or the GLib thread) whose answer is a message.

use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::Duration;

use ewe::app::{App, Args, Core, MAIN, Settings, Window, WindowSpec};
use ewe::iced::{Size, Subscription, Task, keyboard, window};
use ewe::prelude::*;
use ewe::shortcuts::{Shortcut, Shortcuts};
use ewe::tr;
use ewe::widget::{ToastEvent, Toasts, toast};
use ewe_files_core::devices::Device;
use ewe_files_core::places::Place;

use crate::model::format::PathRoot;
use crate::model::pane::{self, Pane, PaneId, TRASH};
use crate::model::{Prefs, Row};
use crate::services::events::Event;
use crate::services::launch::{Launch, Open};
use crate::services::thumbs::{Loaded, Thumbs, Want};
use crate::services::{events, glib, thumbs};
use crate::view::devices as devices_view;
use crate::view::{dialogs, dnd, look, menus, ops};

/// The window's first size (the old `SPEC`).
pub const WINDOW: Size = Size::new(1100.0, 700.0);

/// How long the first window waits for the prefs and the launch paths' `stat`s
/// before it is made when they land instead (`init`): a local disk answers in
/// microseconds, a hung mount never. Not a motion duration.
const START_WAIT: Duration = Duration::from_millis(50); // ewe-lint: allow

/// A tab's id, unique in the process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TabId(pub u64);

/// One tab: one pane, or two side by side.
#[derive(Debug, Clone, PartialEq)]
pub struct Tab {
    pub id: TabId,
    pub panes: Vec<PaneId>,
    /// Which pane is the active one in a split tab.
    pub active: usize,
    pub title: String,
}

impl Tab {
    pub fn active_pane(&self) -> PaneId {
        self.panes[self.active.min(self.panes.len() - 1)]
    }
    pub fn is_split(&self) -> bool {
        self.panes.len() > 1
    }
}

/// One window's own state.
#[derive(Debug, Clone, PartialEq)]
pub struct Win {
    pub tabs: Vec<Tab>,
    pub active: TabId,
    /// Compact windows: the places panel floats over the pane this session.
    pub places_drawer: bool,
    /// Compact windows: the preview floats over the pane this session.
    pub preview_overlay: bool,
    pub size: Size,
    /// The window's scale factor (1 until the compositor says).
    pub scale: f32,
}

impl Win {
    pub fn tab(&self) -> &Tab {
        self.tabs
            .iter()
            .find(|t| t.id == self.active)
            .unwrap_or(&self.tabs[0])
    }
    pub fn tab_mut(&mut self) -> &mut Tab {
        let i = self
            .tabs
            .iter()
            .position(|t| t.id == self.active)
            .unwrap_or(0);
        &mut self.tabs[i]
    }
    pub fn active_pane(&self) -> PaneId {
        self.tab().active_pane()
    }
    /// The window's width tier (`winSize` in App.tsx).
    pub fn tier(&self) -> Tier {
        Tier::of(self.size.width)
    }
}

/// The window tiers of files.css: wide ≥ 1100, medium 760–1100, compact < 760
/// (places as a drawer, the preview as an overlay, the header folded into ⋯),
/// tiny < 480 (the tab strip scrolls).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tier {
    Tiny,
    Compact,
    Medium,
    Wide,
}

impl Tier {
    // the breakpoints are the stylesheet's container queries, in CSS pixels
    pub const COMPACT: f32 = 760.0; // ewe-lint: allow
    pub const MEDIUM: f32 = 1100.0; // ewe-lint: allow
    pub const TINY: f32 = 480.0; // ewe-lint: allow

    pub fn of(width: f32) -> Tier {
        if width < Self::TINY {
            Tier::Tiny
        } else if width < Self::COMPACT {
            Tier::Compact
        } else if width < Self::MEDIUM {
            Tier::Medium
        } else {
            Tier::Wide
        }
    }
    pub fn compact(self) -> bool {
        matches!(self, Tier::Tiny | Tier::Compact)
    }
}

/// What the window's chrome does.
#[derive(Debug, Clone, PartialEq)]
pub enum WinMsg {
    NewTab,
    CloseTab(TabId),
    SelectTab(TabId),
    NextTab,
    PrevTab,
    /// The pane that was clicked in a split tab becomes the active one.
    ActivatePane(PaneId),
    TogglePlaces,
    TogglePreview,
    ToggleSplit,
    NewWindow,
    /// A click outside the places drawer or the preview overlay closes them.
    CloseOverlays,
}

/// What the places panel does.
#[derive(Debug, Clone, PartialEq)]
pub enum PlacesMsg {
    /// A place row, by its id (`Place.id`).
    Open(String),
    /// A device row: phase 2 (devices) mounts; now it opens a mounted one.
    Device(String),
    /// The plug button: Connect to a server… (a dialog, phase 2).
    Connect,
}

/// The shortcut map's actions, resolved against the focused window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Back,
    Forward,
    Up,
    Home,
    Reload,
    ToggleHidden,
    EditPath,
    Filter,
    ViewGrid,
    ViewList,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Split,
    Preview,
    NewTab,
    CloseTab,
    NewWindow,
    NextTab,
    PrevTab,
    Open,
    SelectAll,
    Escape,
    /// Arrows and Home/End from outside the list (the list handles its own).
    Move(ewe::selection::Step, bool),
    // ---- phase-2 contract: the keys of the other areas (routed in `act`) ----
    /// F2 (ops): rename the selection (inline for one, Rename many for several).
    Rename,
    /// Del (ops): move the selection to the Trash.
    Trash,
    /// Shift+Del (ops): delete the selection forever (asks first).
    DeleteForever,
    /// Ctrl+X / Ctrl+C / Ctrl+V (ops): the files clipboard.
    Cut,
    Copy,
    Paste,
    /// Ctrl+Z (ops): undo the last operation.
    Undo,
    /// Ctrl+Shift+N (ops): a new folder, named inline.
    NewFolder,
    /// Alt+Enter (dialogs): Properties of the selection, or of the folder.
    Properties,
    /// Space (look): quick look at the selected file.
    QuickLook,
    /// Ctrl+Shift+F (look): search from this folder.
    Search,
    /// The Menu key / Shift+F10 (menus): the selection's menu, else the background's.
    Menu,
}

/// The `--shot=` scene's steps (`runShot` in the old App.tsx).
#[derive(Debug, Clone, PartialEq)]
pub enum ShotStep {
    /// 600 ms after the first listing: put the window into the scene.
    Begin,
    /// A split scene's other pane goes to Documents.
    OtherPane,
    /// `--shot=scroll-list` / `scroll-grid`: one frame of the scrolling bench.
    Frame,
}

/// `--shot=scroll-list` / `scroll-grid`: the pane scrolls `STEP` rows per
/// frame for `FRAMES` frames and the run prints how long frames took and
/// how much CPU each cost (docs/FILES-LIBEWE.md, "Measured").
#[derive(Debug, Clone)]
pub struct Bench {
    pane: PaneId,
    index: usize,
    frames: Vec<std::time::Instant>,
    /// utime + stime of the process in clock ticks when the bench began.
    cpu_ticks: u64,
}

impl Bench {
    const FRAMES: usize = 240;
    const STEP: usize = 20;

    /// The process's CPU time so far, in clock ticks (`/proc/self/stat`).
    fn cpu_ticks() -> u64 {
        let stat = std::fs::read_to_string("/proc/self/stat").unwrap_or_default();
        // fields after the last ')' (the command name may hold spaces): state is
        // field 3, utime 14, stime 15
        let rest = stat.rsplit_once(')').map(|(_, r)| r).unwrap_or("");
        let f: Vec<&str> = rest.split_whitespace().collect();
        let tick = |i: usize| f.get(i).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        tick(11) + tick(12)
    }

    fn report(&self) -> String {
        let mut gaps: Vec<f64> = self
            .frames
            .windows(2)
            .map(|w| w[1].duration_since(w[0]).as_secs_f64() * 1000.0)
            .collect();
        gaps.sort_by(|a, b| a.total_cmp(b));
        let at = |q: f64| {
            gaps.get(((gaps.len() as f64 - 1.0) * q) as usize)
                .copied()
                .unwrap_or(0.0)
        };
        let ticks = Self::cpu_ticks().saturating_sub(self.cpu_ticks);
        // CLK_TCK is 100 on Linux: a tick is 10 ms
        let cpu_ms = ticks as f64 * 10.0 / self.frames.len().max(1) as f64;
        format!(
            "scroll frames={} interval_ms median={:.1} p95={:.1} max={:.1} cpu_ms_per_frame={:.1}",
            self.frames.len(),
            at(0.5),
            at(0.95),
            at(1.0),
            cpu_ms
        )
    }
}

/// Everything that can happen.
#[derive(Debug, Clone)]
pub enum Message {
    Win(window::Id, WinMsg),
    Pane(PaneId, pane::Msg),
    Places(window::Id, PlacesMsg),
    Key(Action),
    /// A letter typed over the list of the focused window: type-ahead.
    TypeAhead(window::Id, String),
    /// A window got or lost the keyboard.
    WindowFocus(window::Id, bool),
    /// The compositor sized a window: the tiers and the panels follow it.
    WindowResized(window::Id, Size),
    /// A window's scale factor (device pixels per logical pixel): thumbnails
    /// are decoded for it.
    WindowRescaled(window::Id, f32),
    /// The back end spoke (`fs-changed`, `devices-changed`, `op-progress`…).
    Event(Event),
    PlacesLoaded(Vec<Place>),
    DevicesLoaded(Vec<Device>),
    /// A listing landed somewhere: the next frame is "painted".
    Listed,
    Painted,
    /// Rows in view need these thumbnails.
    ThumbsWanted(Vec<Want>),
    /// A thumbnail was decoded (or could not be).
    Thumb(Loaded),
    /// Open this file with its default app.
    OpenFile(PathBuf),
    /// The prefs and the first launch's arguments, read off the UI thread
    /// (`init`): the first window is made with them.
    Started(Box<(Prefs, Launch)>),
    /// A second launch's arguments, read off the UI thread (`is_dir` on each
    /// path): what it asks for.
    Activated(Launch),
    Opened(Result<(), String>),
    PrefsSaved,
    Toast(ToastEvent),
    Shot(ShotStep),
    // ---- phase-2 seams: one arm each, routed to the module's update ----------
    Ops(ops::Msg),
    Dialog(dialogs::Msg),
    Menu(menus::Msg),
    Look(look::Msg),
    Devices(devices_view::Msg),
    /// Drag and drop (view::dnd): a drop landed.
    Dnd(dnd::Msg),
}

/// ewe Files.
pub struct Files {
    pub prefs: Prefs,
    pub home: PathBuf,
    pub windows: HashMap<window::Id, Win>,
    pub panes: HashMap<PaneId, Pane>,
    next_pane: u64,
    next_tab: u64,
    /// The window with the keyboard (shortcuts go to its active pane).
    pub focused: Option<window::Id>,
    /// The first window (the runtime's main one): `title()` names it.
    pub main: Option<window::Id>,
    pub places: Vec<Place>,
    pub devices: Vec<Device>,
    /// Thumbnails: pictures and media, bounded, what is on screen kept.
    pub thumbs: Thumbs,
    pub toasts: Toasts<Message>,
    paint_pending: bool,
    /// Launches for windows asked for but not open yet (`window_opened` takes them).
    pending_windows: VecDeque<Launch>,
    /// The first window is made (`Started` landed).
    started: bool,
    /// Second launches that came before it.
    early_launches: Vec<Launch>,
    shot: Option<String>,
    shot_started: bool,
    bench: Option<Bench>,
    pub shot_size: (Option<f32>, Option<f32>),
    // ---- phase-2 state, one slot each --------------------------------------
    pub ops: ops::State,
    pub dialog: Option<dialogs::Dialog>,
    /// The window the dialog is over: only that one draws it and gives it its
    /// keys ([`Files::show_dialog`]; one set without a window goes over the
    /// window with the keyboard, [`Files::dialog_window`]).
    pub dialog_at: Option<window::Id>,
    pub menu: Option<menus::Open>,
    pub look: look::State,
    pub devices_state: devices_view::State,
    /// The menus' own state (tools, templates, phones; 2b).
    pub menu_state: menus::State,
}

impl Files {
    /// An app around these prefs with no window yet (tests and shots add one
    /// with [`Files::with_window`]). Nothing is read from disk.
    pub fn new(prefs: Prefs, home: PathBuf) -> Files {
        Files {
            prefs,
            home,
            windows: HashMap::new(),
            panes: HashMap::new(),
            next_pane: 1,
            next_tab: 1,
            focused: None,
            main: None,
            places: Vec::new(),
            devices: Vec::new(),
            thumbs: Thumbs::default(),
            toasts: Toasts::new(),
            paint_pending: false,
            pending_windows: VecDeque::new(),
            started: true,
            early_launches: Vec::new(),
            shot: None,
            shot_started: false,
            bench: None,
            shot_size: (None, None),
            ops: ops::State::default(),
            dialog: None,
            dialog_at: None,
            menu: None,
            look: look::State::default(),
            devices_state: devices_view::State::default(),
            menu_state: menus::State::default(),
        }
    }

    /// The same, with a window whose first tab holds `pane` already listed
    /// (tests, screenshots).
    pub fn with_window(mut self, id: window::Id, pane: Pane, size: Size) -> Files {
        let pane_id = pane.id;
        self.next_pane = self.next_pane.max(pane_id.0 + 1);
        let title = pane.title(&self.home, &self.place_labels());
        self.panes.insert(pane_id, pane);
        let tab = Tab {
            id: self.new_tab_id(),
            panes: vec![pane_id],
            active: 0,
            title,
        };
        self.windows.insert(
            id,
            Win {
                active: tab.id,
                tabs: vec![tab],
                places_drawer: false,
                preview_overlay: false,
                size,
                scale: 1.0,
            },
        );
        self.focused.get_or_insert(id);
        self.main.get_or_insert(id);
        self
    }

    /// The same, with these places.
    pub fn with_places(mut self, places: Vec<Place>) -> Files {
        self.places = places;
        self
    }

    /// Add a pane to a window's tab (tests, screenshots: a split tab).
    pub fn with_split(mut self, id: window::Id, pane: Pane) -> Files {
        let pane_id = pane.id;
        self.next_pane = self.next_pane.max(pane_id.0 + 1);
        self.panes.insert(pane_id, pane);
        if let Some(w) = self.windows.get_mut(&id) {
            let tab = w.tab_mut();
            tab.panes.push(pane_id);
            tab.active = 1;
        }
        self
    }

    fn new_pane_id(&mut self) -> PaneId {
        let id = PaneId(self.next_pane);
        self.next_pane += 1;
        id
    }

    fn new_tab_id(&mut self) -> TabId {
        let id = TabId(self.next_tab);
        self.next_tab += 1;
        id
    }

    /// Every place's path and label, then every mounted device's (tab titles:
    /// `titleFor` asked the places, then the device roots).
    pub fn place_labels(&self) -> Vec<(PathBuf, String)> {
        self.places
            .iter()
            .map(|p| (PathBuf::from(&p.path), p.label.clone()))
            .chain(self.roots().into_iter().map(|r| (r.path, r.label)))
            .collect()
    }

    /// The scale thumbnails are decoded for: the sharpest window's (a picture
    /// decoded for scale 2 also serves a scale-1 window).
    pub fn thumb_scale(&self) -> f32 {
        self.windows.values().map(|w| w.scale).fold(1.0, f32::max)
    }

    /// Mounted devices as crumb roots ("Pixel › DCIM").
    pub fn roots(&self) -> Vec<PathRoot> {
        self.devices
            .iter()
            .filter(|d| d.mounted)
            .filter_map(|d| {
                d.path
                    .as_ref()
                    .filter(|p| p.as_str() != "/")
                    .map(|p| PathRoot {
                        label: d.label.clone(),
                        path: PathBuf::from(p),
                    })
            })
            .collect()
    }

    pub fn win(&self, id: window::Id) -> Option<&Win> {
        self.windows.get(&id)
    }

    /// The window with the keyboard: the focused one, else the first one
    /// opened, else any (what views and back-end answers ask: no `Core`).
    pub fn key_window(&self) -> Option<window::Id> {
        let open = |id: &window::Id| self.windows.contains_key(id);
        self.focused
            .filter(open)
            .or(self.main.filter(open))
            .or_else(|| self.windows.keys().next().copied())
    }

    /// Open dialog `d` over window `win` (the one with the keyboard when
    /// `None`). There is one dialog slot: a dialog opened in another window
    /// takes it there.
    pub fn show_dialog(&mut self, d: dialogs::Dialog, win: Option<window::Id>) {
        self.dialog_at = win
            .filter(|id| self.windows.contains_key(id))
            .or_else(|| self.key_window());
        self.dialog = Some(d);
    }

    /// The window the open dialog is over (`None` while none is open).
    pub fn dialog_window(&self) -> Option<window::Id> {
        self.dialog.as_ref()?;
        self.dialog_at
            .filter(|id| self.windows.contains_key(id))
            .or_else(|| self.key_window())
    }

    /// Whether the open dialog is over window `id`: only that one draws it,
    /// and only that one's keys stop at it (the others go on as they are).
    pub fn dialog_over(&self, id: window::Id) -> bool {
        self.dialog_window() == Some(id)
    }

    /// Whether the open menu is window `id`'s.
    pub fn menu_over(&self, id: window::Id) -> bool {
        self.menu.as_ref().is_some_and(|m| m.window == id)
    }

    /// After every message: a dialog set without a window stays where it
    /// opened (the window with the keyboard then), not wherever the keyboard
    /// goes next; none open, no window kept.
    fn settle_dialog(&mut self) {
        if self.dialog.is_none() {
            self.dialog_at = None;
        } else if !self
            .dialog_at
            .is_some_and(|id| self.windows.contains_key(&id))
        {
            self.dialog_at = self.key_window();
        }
    }

    /// The focused window, else the main one.
    pub fn focused_window(&self, core: &Core) -> Option<window::Id> {
        self.focused
            .filter(|id| self.windows.contains_key(id))
            .or(core.window)
            .filter(|id| self.windows.contains_key(id))
    }

    /// The active pane of a window.
    pub fn active_pane_of(&self, id: window::Id) -> Option<PaneId> {
        self.windows.get(&id).map(Win::active_pane)
    }

    fn pane_path(&self, id: PaneId) -> PathBuf {
        self.panes
            .get(&id)
            .map(|p| p.path.clone())
            .unwrap_or_else(|| self.home.clone())
    }

    /// A folder to open a new tab or window from: the pane's, Home for the Trash.
    fn folder_from(&self, id: PaneId) -> PathBuf {
        let p = self.pane_path(id);
        if p.as_os_str() == TRASH || p.as_os_str().is_empty() {
            self.home.clone()
        } else {
            p
        }
    }

    /// Make a pane at `path` (listed by the returned task).
    fn open_pane(&mut self, open: &Open) -> (PaneId, Task<Message>) {
        let id = self.new_pane_id();
        let mut pane = Pane::new(id, open.folder.clone());
        let task = pane.go(open.folder.clone(), true, &self.prefs, &self.home);
        let select = pane.select_paths(&open.select);
        self.panes.insert(id, pane);
        (id, Task::batch([task, select]))
    }

    /// Open a tab in a window.
    fn open_tab(&mut self, win_id: window::Id, open: &Open, activate: bool) -> Task<Message> {
        let (pane, task) = self.open_pane(open);
        let title = self.panes[&pane].title(&self.home, &self.place_labels());
        let tab = Tab {
            id: self.new_tab_id(),
            panes: vec![pane],
            active: 0,
            title,
        };
        let tab_id = tab.id;
        if let Some(w) = self.windows.get_mut(&win_id) {
            w.tabs.push(tab);
            if activate {
                w.active = tab_id;
            }
        }
        task
    }

    /// Open in new tab (a menu): a tab at `folder`, behind the open one unless `activate`.
    pub fn open_tab_at(
        &mut self,
        win_id: window::Id,
        folder: PathBuf,
        activate: bool,
    ) -> Task<Message> {
        self.open_tab(
            win_id,
            &Open {
                folder,
                select: Vec::new(),
            },
            activate,
        )
    }

    /// Open in new window (a menu): a window with these folders as tabs.
    pub fn open_window_at(&mut self, core: &Core, folders: Vec<PathBuf>) -> Task<Message> {
        self.pending_windows.push_back(Launch {
            opens: folders
                .into_iter()
                .map(|folder| Open {
                    folder,
                    select: Vec::new(),
                })
                .collect(),
            ..Default::default()
        });
        core.open_window(WindowSpec::new(MAIN).size(WINDOW).min_size(None))
    }

    /// A window's state from a launch: one tab per folder.
    fn make_window(&mut self, win_id: window::Id, launch: &Launch, size: Size) -> Task<Message> {
        self.windows.insert(
            win_id,
            Win {
                tabs: Vec::new(),
                active: TabId(0),
                places_drawer: false,
                preview_overlay: false,
                size,
                scale: 1.0,
            },
        );
        // thumbnails at the screen's sharpness (a Rescaled event follows changes)
        let mut tasks =
            vec![window::scale_factor(win_id).map(move |f| Message::WindowRescaled(win_id, f))];
        for (i, open) in launch.opens.iter().enumerate() {
            tasks.push(self.open_tab(win_id, open, i == 0));
        }
        Task::batch(tasks)
    }

    /// Open a window for `launch` (a second launch, FileManager1's Show in folder).
    pub fn open_window_with(&mut self, core: &Core, launch: Launch) -> Task<Message> {
        self.pending_windows.push_back(launch);
        core.open_window(WindowSpec::new(MAIN).size(WINDOW).min_size(None))
    }

    /// The prefs and the first launch are in (`init` read them off the UI
    /// thread): make the first window — a folder window, or the `--install=`
    /// window — and open what the launch asks for over it; then the second
    /// launches that came meanwhile.
    fn started(&mut self, core: &Core, (prefs, launch): (Prefs, Launch)) -> Task<Message> {
        self.prefs = prefs;
        self.shot = launch.shot.clone();
        self.shot_size = launch.shot_size;
        self.started = true;
        let mut tasks = Vec::new();
        if let Some(id) = core.window {
            tasks.push(match launch.install.clone() {
                Some(card) => devices_view::install_launch(self, id, card),
                None => self.make_window(id, &launch, core.window_size),
            });
            tasks.push(dialogs::launch(self, core, &launch));
        }
        for early in std::mem::take(&mut self.early_launches) {
            tasks.push(self.activated(core, early));
        }
        Task::batch(tasks)
    }

    /// What a second launch asked for (`activate`, parsed off the UI thread):
    /// `--tab` opens tabs in the focused window, `--install=` its small window,
    /// anything else a window.
    pub fn activated(&mut self, core: &Core, launch: Launch) -> Task<Message> {
        if launch.tab
            && let Some(win_id) = self.focused_window(core)
        {
            let mut tasks = Vec::new();
            for open in &launch.opens {
                tasks.push(self.open_tab(win_id, open, true));
            }
            return Task::batch([Task::batch(tasks), window::gain_focus(win_id)]);
        }
        if let Some(card) = launch.install.clone() {
            return devices_view::open_install_window(self, core, card);
        }
        self.open_window_with(core, launch)
    }

    fn drop_pane(&mut self, id: PaneId) {
        crate::services::watch::set(id, None);
        self.panes.remove(&id);
    }

    fn close_tab(&mut self, core: &Core, win_id: window::Id, tab: TabId) -> Task<Message> {
        let Some(w) = self.windows.get_mut(&win_id) else {
            return Task::none();
        };
        let Some(i) = w.tabs.iter().position(|t| t.id == tab) else {
            return Task::none();
        };
        if w.tabs.len() == 1 {
            return core.close_window(win_id);
        }
        let gone = w.tabs.remove(i);
        if w.active == tab {
            w.active = w
                .tabs
                .get(i)
                .or_else(|| w.tabs.get(i.wrapping_sub(1)))
                .map(|t| t.id)
                .unwrap_or(w.tabs[0].id);
        }
        for p in gone.panes {
            self.drop_pane(p);
        }
        Task::none()
    }

    fn step_tab(&mut self, win_id: window::Id, delta: i64) {
        let Some(w) = self.windows.get_mut(&win_id) else {
            return;
        };
        let n = w.tabs.len() as i64;
        let i = w.tabs.iter().position(|t| t.id == w.active).unwrap_or(0) as i64;
        w.active = w.tabs[((i + delta).rem_euclid(n)) as usize].id;
    }

    /// The pane's width and the places / preview columns for a window.
    pub fn layout(&self, win: &Win) -> crate::view::Layout {
        crate::view::Layout::of(self, win)
    }

    fn toggle_split(&mut self, win_id: window::Id) -> Task<Message> {
        let Some(w) = self.windows.get(&win_id) else {
            return Task::none();
        };
        let layout = self.layout(w);
        let tab = w.tab().clone();
        if tab.is_split() {
            let keep = tab.active_pane();
            let drop: Vec<PaneId> = tab.panes.iter().copied().filter(|p| *p != keep).collect();
            for p in drop {
                self.drop_pane(p);
            }
            let w = self.windows.get_mut(&win_id).expect("checked");
            let t = w.tab_mut();
            t.panes = vec![keep];
            t.active = 0;
            return Task::none();
        }
        if layout.main_width < 2.0 * crate::view::Layout::PANE_MIN {
            self.toasts.push(toast(tr!("files-no-room-split")));
            return Task::none();
        }
        let folder = self.folder_from(tab.active_pane());
        let (pane, task) = self.open_pane(&Open {
            folder,
            select: Vec::new(),
        });
        let w = self.windows.get_mut(&win_id).expect("checked");
        let t = w.tab_mut();
        t.panes.push(pane);
        t.active = 1;
        task
    }

    fn save_prefs(&self) -> Task<Message> {
        let prefs = self.prefs.clone();
        ewe::desktop::blocking(move || {
            let _ = prefs.save(&ewe::desktop::app_state());
        })
        .map(|_| Message::PrefsSaved)
    }

    /// Refresh the tab titles after a pane moved.
    pub fn retitle(&mut self) {
        let labels = self.place_labels();
        let home = self.home.clone();
        let titles: HashMap<PaneId, String> = self
            .panes
            .iter()
            .map(|(id, p)| (*id, p.title(&home, &labels)))
            .collect();
        for w in self.windows.values_mut() {
            for t in &mut w.tabs {
                if let Some(title) = titles.get(&t.active_pane()) {
                    t.title = title.clone();
                }
            }
        }
    }

    fn update_pane(&mut self, id: PaneId, msg: pane::Msg) -> Task<Message> {
        let Some(pane) = self.panes.get_mut(&id) else {
            return Task::none();
        };
        let sorts_everyone = matches!(msg, pane::Msg::ToggleHidden);
        let (task, prefs_changed) = pane.update(msg, &mut self.prefs, &self.home);
        self.retitle();
        if !prefs_changed {
            return task;
        }
        // another pane on the same folder follows a sort or view change; a
        // hidden toggle lists every pane again (it is global)
        let mut tasks = vec![task, self.save_prefs()];
        let others: Vec<PaneId> = self.panes.keys().copied().filter(|p| *p != id).collect();
        for other in others {
            let pane = self.panes.get_mut(&other).expect("listed");
            if sorts_everyone {
                tasks.push(pane.reload(&self.prefs, &self.home));
            } else {
                pane.rebuild(&self.prefs);
            }
        }
        Task::batch(tasks)
    }

    fn act(&mut self, core: &Core, action: Action) -> Task<Message> {
        if let Some(task) = devices_view::act(self, action) {
            return task;
        }
        let Some(win_id) = self.focused_window(core) else {
            return Task::none();
        };
        // a dialog or a menu over ANOTHER window leaves this one's keys alone
        if self.dialog_over(win_id) || self.menu_over(win_id) || self.look.viewing(win_id) {
            return Task::none();
        }
        if let Some(task) = ops::intercept(self, win_id, action) {
            return task;
        }
        let pane = self.active_pane_of(win_id);
        let pane_msg = |m: pane::Msg| Message::Pane(pane.expect("a window has a pane"), m);
        let msg = match action {
            Action::Back => pane_msg(pane::Msg::Back),
            Action::Forward => pane_msg(pane::Msg::Forward),
            Action::Up => pane_msg(pane::Msg::Up),
            Action::Home => pane_msg(pane::Msg::Home),
            Action::Reload => pane_msg(pane::Msg::Reload),
            Action::ToggleHidden => pane_msg(pane::Msg::ToggleHidden),
            Action::EditPath => pane_msg(pane::Msg::EditPath),
            Action::Filter => pane_msg(pane::Msg::FilterOpen),
            Action::ViewGrid => pane_msg(pane::Msg::SetView(crate::model::View::Grid)),
            Action::ViewList => pane_msg(pane::Msg::SetView(crate::model::View::List)),
            Action::ZoomIn => pane_msg(pane::Msg::Zoom(1)),
            Action::ZoomOut => pane_msg(pane::Msg::Zoom(-1)),
            Action::ZoomReset => pane_msg(pane::Msg::ZoomReset),
            Action::Open => pane_msg(pane::Msg::OpenSelected),
            Action::SelectAll => pane_msg(pane::Msg::SelectAll),
            Action::Split => Message::Win(win_id, WinMsg::ToggleSplit),
            Action::Preview => Message::Win(win_id, WinMsg::TogglePreview),
            Action::NewTab => Message::Win(win_id, WinMsg::NewTab),
            Action::CloseTab => {
                let tab = self.windows[&win_id].active;
                Message::Win(win_id, WinMsg::CloseTab(tab))
            }
            Action::NewWindow => Message::Win(win_id, WinMsg::NewWindow),
            Action::NextTab => Message::Win(win_id, WinMsg::NextTab),
            Action::PrevTab => Message::Win(win_id, WinMsg::PrevTab),
            // the phase-2 areas' keys: each goes to its area's entry point
            Action::Rename
            | Action::Trash
            | Action::DeleteForever
            | Action::Cut
            | Action::Copy
            | Action::Paste
            | Action::NewFolder => {
                let Some(pane) = pane else {
                    return Task::none();
                };
                Message::Ops(match action {
                    Action::Rename => crate::view::ops::Msg::Rename(pane),
                    Action::Trash => crate::view::ops::Msg::Trash(pane),
                    Action::DeleteForever => crate::view::ops::Msg::DeleteForever(pane),
                    Action::Cut => crate::view::ops::Msg::Cut(pane),
                    Action::Copy => crate::view::ops::Msg::Copy(pane),
                    Action::Paste => crate::view::ops::Msg::Paste(pane),
                    _ => crate::view::ops::Msg::NewFolder(pane),
                })
            }
            Action::Undo => Message::Ops(crate::view::ops::Msg::Undo(win_id)),
            Action::Properties => {
                let Some(pane) = pane else {
                    return Task::none();
                };
                Message::Dialog(crate::view::dialogs::Msg::PropertiesOf(pane))
            }
            Action::QuickLook => {
                let Some(pane) = pane else {
                    return Task::none();
                };
                Message::Look(crate::view::look::Msg::QuickLook(pane))
            }
            // Ctrl+Shift+F opens the bar (the header's button toggles it)
            Action::Search => Message::Look(crate::view::look::Msg::OpenSearch(win_id)),
            Action::Menu => Message::Menu(menus::Msg::Key(win_id)),
            Action::Escape => {
                let w = self.windows.get_mut(&win_id).expect("focused");
                if w.places_drawer || w.preview_overlay {
                    w.places_drawer = false;
                    w.preview_overlay = false;
                    return Task::none();
                }
                pane_msg(pane::Msg::Escape)
            }
            Action::Move(step, shift) => {
                let Some(p) = pane.and_then(|p| self.panes.get(&p)) else {
                    return Task::none();
                };
                let len = p.rows.len();
                let target = step.target(
                    p.selection.focus().or(p.selection.anchor()),
                    len,
                    1.max(len / 20),
                );
                let Some(target) = target else {
                    return Task::none();
                };
                let mods = if shift {
                    keyboard::Modifiers::SHIFT
                } else {
                    keyboard::Modifiers::empty()
                };
                pane_msg(pane::Msg::Pick(ewe::selection::Pick::Move(target, mods)))
            }
        };
        self.update(core, msg)
    }

    fn update_win(&mut self, core: &Core, win_id: window::Id, msg: WinMsg) -> Task<Message> {
        if !self.windows.contains_key(&win_id) {
            return Task::none();
        }
        match msg {
            WinMsg::NewTab => {
                let folder = self.folder_from(self.windows[&win_id].active_pane());
                self.open_tab(
                    win_id,
                    &Open {
                        folder,
                        select: Vec::new(),
                    },
                    true,
                )
            }
            WinMsg::CloseTab(tab) => self.close_tab(core, win_id, tab),
            WinMsg::SelectTab(tab) => {
                let w = self.windows.get_mut(&win_id).expect("checked");
                if w.tabs.iter().any(|t| t.id == tab) {
                    w.active = tab;
                }
                Task::none()
            }
            WinMsg::NextTab => {
                self.step_tab(win_id, 1);
                Task::none()
            }
            WinMsg::PrevTab => {
                self.step_tab(win_id, -1);
                Task::none()
            }
            WinMsg::ActivatePane(pane) => {
                let w = self.windows.get_mut(&win_id).expect("checked");
                let t = w.tab_mut();
                if let Some(i) = t.panes.iter().position(|p| *p == pane) {
                    t.active = i;
                }
                self.retitle();
                Task::none()
            }
            WinMsg::TogglePlaces => {
                let compact = self.layout(&self.windows[&win_id]).tier.compact();
                let w = self.windows.get_mut(&win_id).expect("checked");
                if compact {
                    w.places_drawer = !w.places_drawer;
                    Task::none()
                } else {
                    self.prefs.places = !self.prefs.places;
                    self.save_prefs()
                }
            }
            WinMsg::TogglePreview => {
                let compact = self.layout(&self.windows[&win_id]).tier.compact();
                let w = self.windows.get_mut(&win_id).expect("checked");
                if compact {
                    w.preview_overlay = !w.preview_overlay;
                    Task::none()
                } else {
                    self.prefs.preview = !self.prefs.preview;
                    self.save_prefs()
                }
            }
            WinMsg::ToggleSplit => self.toggle_split(win_id),
            WinMsg::NewWindow => {
                let folder = self.folder_from(self.windows[&win_id].active_pane());
                self.pending_windows.push_back(Launch {
                    opens: vec![Open {
                        folder,
                        select: Vec::new(),
                    }],
                    ..Default::default()
                });
                core.open_window(WindowSpec::new(MAIN).size(WINDOW).min_size(None))
            }
            WinMsg::CloseOverlays => {
                let w = self.windows.get_mut(&win_id).expect("checked");
                w.places_drawer = false;
                w.preview_overlay = false;
                Task::none()
            }
        }
    }

    fn update_places(&mut self, win_id: window::Id, msg: PlacesMsg) -> Task<Message> {
        let Some(pane) = self.active_pane_of(win_id) else {
            return Task::none();
        };
        if let Some(w) = self.windows.get_mut(&win_id) {
            w.places_drawer = false;
        }
        match msg {
            PlacesMsg::Open(id) => {
                let Some(place) = self.places.iter().find(|p| p.id == id).cloned() else {
                    return Task::none();
                };
                match place.state {
                    "ready" => self.update_pane(pane, pane::Msg::Go(PathBuf::from(place.path))),
                    "setup" => {
                        self.toasts.push(toast(tr!("files-place-setup")));
                        Task::none()
                    }
                    _ => Task::done(Message::Devices(devices_view::Msg::ConnectPlace(place.id))),
                }
            }
            PlacesMsg::Device(id) => {
                let Some(d) = self.devices.iter().find(|d| d.id == id).cloned() else {
                    return Task::none();
                };
                match (d.mounted, d.path) {
                    (true, Some(path)) => {
                        self.update_pane(pane, pane::Msg::Go(PathBuf::from(path)))
                    }
                    _ => Task::done(Message::Devices(devices_view::Msg::Mount(id))),
                }
            }
            PlacesMsg::Connect => Task::done(Message::Dialog(dialogs::Msg::Open(
                dialogs::Dialog::Connect,
            ))),
        }
    }

    fn on_event(&mut self, event: Event) -> Task<Message> {
        match event.name.as_str() {
            "fs-changed" => {
                let key = event.payload["key"].as_str().unwrap_or("");
                match crate::services::watch::pane_of(key) {
                    Some(id) => self.update_pane(id, pane::Msg::Changed),
                    None => Task::none(),
                }
            }
            "devices-changed" => devices_view::changed(),
            _ => Task::batch([
                ops::on_event(self, &event),
                look::on_event(self, &event),
                devices_view::on_event(self, &event),
                dialogs::on_event(self, &event),
            ]),
        }
    }

    /// `--shot=<scene>`: put the window into the scene (`runShot` in App.tsx).
    fn shot(&mut self, core: &Core, step: ShotStep) -> Task<Message> {
        let Some(scene) = self.shot.clone() else {
            return Task::none();
        };
        let Some(win_id) = core.window else {
            return Task::none();
        };
        let pane = self.active_pane_of(win_id).expect("a window has a pane");
        let first = self.panes[&pane]
            .rows
            .iter()
            .position(|r| !r.dir)
            .or(Some(0))
            .filter(|_| !self.panes[&pane].rows.is_empty());
        let select_first = |files: &mut Files| {
            if let Some(i) = first {
                files
                    .panes
                    .get_mut(&pane)
                    .expect("pane")
                    .selection
                    .select_only(i);
            }
        };
        let documents = self.home.join("Documents");
        let list = pane::Msg::SetView(crate::model::View::List);
        let grid = pane::Msg::SetView(crate::model::View::Grid);
        let later = |step: ShotStep| {
            Task::future(async move {
                // the old runShot's own waits, not motion: 600 ms, then 400 ms
                tokio::time::sleep(Duration::from_millis(400)).await; // ewe-lint: allow
                Message::Shot(step)
            })
        };
        if step == ShotStep::Begin
            && let Some(t) = ops::shot(self, win_id, pane, &scene)
        {
            return t;
        }
        match (scene.as_str(), step) {
            ("list", ShotStep::Begin) => {
                let t = self.update_pane(pane, list);
                select_first(self);
                t
            }
            ("grid", ShotStep::Begin) => self.update_pane(pane, grid),
            ("split", ShotStep::Begin) => {
                Task::batch([self.toggle_split(win_id), later(ShotStep::OtherPane)])
            }
            ("split-list", ShotStep::Begin) => {
                let t = self.update_pane(pane, list);
                self.prefs.set(
                    &documents.to_string_lossy(),
                    crate::model::prefs::PrefPatch::view(crate::model::View::List),
                );
                Task::batch([t, self.toggle_split(win_id), later(ShotStep::OtherPane)])
            }
            (_, ShotStep::OtherPane) => {
                // the pane that was there goes to Documents; the new one (active) stays
                let tab = self.windows[&win_id].tab();
                let other = tab.panes.get(1 - tab.active.min(1)).copied();
                match other {
                    Some(o) => self.update_pane(o, pane::Msg::Go(documents)),
                    None => Task::none(),
                }
            }
            ("preview", ShotStep::Begin) => {
                // `pane.selected()[0] ?? first`: a `--select=` row stays
                if self.panes[&pane].selection.is_empty() {
                    select_first(self);
                }
                self.update_win(core, win_id, WinMsg::TogglePreview)
            }
            ("grid-preview", ShotStep::Begin) => {
                let t = self.update_pane(pane, grid);
                select_first(self);
                Task::batch([t, self.update_win(core, win_id, WinMsg::TogglePreview)])
            }
            ("places", ShotStep::Begin) => {
                let compact = self.layout(&self.windows[&win_id]).tier.compact();
                let w = self.windows.get_mut(&win_id).expect("main");
                if compact {
                    w.places_drawer = true;
                }
                Task::none()
            }
            ("tabs", ShotStep::Begin) => {
                let mut tasks = Vec::new();
                for name in ["Documents", "Pictures", "Music", "Downloads"] {
                    tasks.push(self.open_tab(
                        win_id,
                        &Open {
                            folder: self.home.join(name),
                            select: Vec::new(),
                        },
                        name == "Music",
                    ));
                }
                Task::batch(tasks)
            }
            ("more", ShotStep::Begin) => Task::done(Message::Menu(menus::Msg::Open(
                menus::MenuKind::More(win_id),
            ))),
            ("scroll-list" | "scroll-grid", ShotStep::Begin) => {
                let t = self.update_pane(pane, if scene == "scroll-list" { list } else { grid });
                self.bench = Some(Bench {
                    pane,
                    index: 0,
                    frames: Vec::with_capacity(Bench::FRAMES + 1),
                    cpu_ticks: Bench::cpu_ticks(),
                });
                Task::batch([t, Task::done(Message::Shot(ShotStep::Frame))])
            }
            (_, ShotStep::Frame) => {
                let Some(b) = self.bench.as_mut() else {
                    return Task::none();
                };
                b.frames.push(std::time::Instant::now());
                if b.frames.len() > Bench::FRAMES {
                    let line = b.report();
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs_f64() * 1000.0)
                        .unwrap_or(0.0);
                    eprintln!("trace {now:.1} {line}");
                    self.bench = None;
                    return Task::none();
                }
                b.index += Bench::STEP;
                let id = self.panes[&b.pane].list_id();
                ewe::widget::virtual_list::scroll_to(id, b.index)
            }
            (scene, ShotStep::Begin) if dialogs::SCENES.contains(&scene) => {
                dialogs::shot(self, core, scene, win_id, pane)
            }
            (scene, ShotStep::Begin) => devices_view::shot(self, scene, pane)
                .or_else(|| look::shot(self, win_id, pane, scene))
                .unwrap_or_else(Task::none),
        }
    }
}

impl App for Files {
    type Message = Message;
    const ID: &'static str = "ewe-files-app";
    const NAME: &'static str = "ewe Files";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");

    fn settings() -> Settings {
        // no minimum: Hyprland gives a tiled window its tile's size whatever it
        // asks for (AGENTS.md, "A window has no minimum size")
        devices_view::settings(Settings {
            size: WINDOW,
            min_size: None,
            ..Settings::default()
        })
    }

    fn init(core: &Core) -> (Self, Task<Message>) {
        glib::start();
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("/"));
        let mut app = Files::new(Prefs::default(), home.clone());
        app.started = false;
        app.focused = core.window;
        app.main = core.window;
        // The prefs file and which launch paths are folders: a `stat` each,
        // answered at once on a local disk — but on a hung mount one never
        // answers. They are read on a helper thread and the first window waits
        // for them a moment (`START_WAIT`), so a normal start makes the window
        // and asks for its folder right here; a launch that is not in by then
        // makes the window when it lands (`Started`). Making the first window
        // always through `Started` cost a turn of the event loop before the
        // first listing even started (~140 ms to the painted folder).
        let args = core.args.clone();
        let start_home = home.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let prefs = Prefs::load(&ewe::desktop::app_state());
            let launch = Launch::parse(&args, &start_home, |p| p.is_dir());
            let _ = tx.send(Box::new((prefs, launch)));
        });
        let mut tasks = match rx.recv_timeout(START_WAIT) {
            Ok(started) => vec![app.started(core, *started)],
            Err(_) => {
                let fallback = home.clone();
                vec![
                    ewe::desktop::blocking(move || {
                        rx.recv().unwrap_or_else(|_| {
                            // the helper died: start at home with the defaults
                            let none = ewe::app::Args::parse(Vec::new(), fallback.clone());
                            Box::new((Prefs::default(), Launch::parse(&none, &fallback, |_| true)))
                        })
                    })
                    .map(Message::Started),
                ]
            }
        };
        tasks.push(menus::load(home.clone()));
        tasks.push(
            ewe::desktop::blocking(|| {
                ewe_files_core::places::compute(&ewe_files_core::places::system_env())
            })
            .map(Message::PlacesLoaded),
        );
        tasks.push(devices_view::start());
        tasks.push(ops::init(&home));
        ewe_app_core::trace::mark("window");
        (app, Task::batch(tasks))
    }

    fn update(&mut self, core: &Core, message: Message) -> Task<Message> {
        let task = match message {
            Message::Win(id, msg) => self.update_win(core, id, msg),
            Message::Pane(id, msg) => self.update_pane(id, msg),
            Message::Places(id, msg) => self.update_places(id, msg),
            Message::Key(action) => self.act(core, action),
            Message::TypeAhead(id, text) => match self.active_pane_of(id) {
                Some(pane)
                    if !self.dialog_over(id)
                        && !self.menu_over(id)
                        && !ops::holds_keys(self, id) =>
                {
                    self.update_pane(pane, pane::Msg::TypeAhead(text))
                }
                _ => Task::none(),
            },
            Message::WindowFocus(id, focused) => {
                if focused {
                    self.focused = Some(id);
                }
                Task::none()
            }
            Message::WindowResized(id, size) => {
                if let Some(w) = self.windows.get_mut(&id) {
                    w.size = size;
                }
                Task::none()
            }
            Message::WindowRescaled(id, scale) => {
                if let Some(w) = self.windows.get_mut(&id) {
                    w.scale = scale;
                }
                Task::none()
            }
            Message::Event(e) => self.on_event(e),
            Message::PlacesLoaded(places) => {
                self.places = places;
                self.retitle();
                Task::none()
            }
            Message::DevicesLoaded(devices) => {
                self.devices = devices;
                self.retitle();
                Task::none()
            }
            Message::Listed => {
                self.paint_pending = true;
                match self.shot.take() {
                    Some(scene) => {
                        self.shot = Some(scene);
                        // the scene is set up once, 600 ms after the first listing
                        if !self.shot_started {
                            self.shot_started = true;
                            return Task::future(async {
                                tokio::time::sleep(Duration::from_millis(600)).await; // ewe-lint: allow
                                Message::Shot(ShotStep::Begin)
                            });
                        }
                        Task::none()
                    }
                    None => Task::none(),
                }
            }
            Message::Painted => {
                if self.paint_pending {
                    self.paint_pending = false;
                    ewe_app_core::trace::mark("painted");
                }
                Task::none()
            }
            Message::ThumbsWanted(wants) => self.thumbs.wanted(wants).map(Message::Thumb),
            Message::Thumb(loaded) => {
                self.thumbs.loaded(loaded);
                Task::none()
            }
            Message::OpenFile(path) => dialogs::open_file(self, core, path),
            Message::Started(started) => self.started(core, *started),
            Message::Activated(launch) if !self.started => {
                // a second launch before the first window is made waits for it
                self.early_launches.push(launch);
                Task::none()
            }
            Message::Activated(launch) => self.activated(core, launch),
            Message::Opened(result) => {
                if let Err(e) = result {
                    self.toasts.push(toast(e).danger());
                }
                Task::none()
            }
            Message::PrefsSaved => Task::none(),
            Message::Toast(event) => match self.toasts.update(event) {
                Some(m) => Task::done(m),
                None => Task::none(),
            },
            Message::Shot(step) => self.shot(core, step),
            Message::Ops(msg) => ops::update(self, core, msg),
            Message::Dialog(msg) => dialogs::update(self, core, msg),
            Message::Menu(msg) => menus::update(self, core, msg),
            Message::Look(msg) => look::update(self, core, msg),
            Message::Dnd(msg) => dnd::update(self, msg),
            Message::Devices(msg) => devices_view::update(self, core, msg),
        };
        self.settle_dialog();
        task
    }

    fn view<'a>(&'a self, core: &'a Core) -> Element<'a, Message> {
        match core.window {
            Some(id) => crate::view::window(self, core, id),
            None => ewe::widget::space().into(),
        }
    }

    fn view_window<'a>(&'a self, core: &'a Core, window: &'a Window) -> Element<'a, Message> {
        crate::view::window(self, core, window.id)
    }

    fn title(&self) -> String {
        // the runtime asks this for the main window only (the others go
        // through `window_title`): the first window opened, never whichever
        // the map yields first
        if let Some(t) = self
            .main
            .and_then(|id| devices_view::install_window_title(self, id))
        {
            return t;
        }
        match self.main.and_then(|id| self.windows.get(&id)) {
            Some(w) if !w.tabs.is_empty() => format!("{} — {}", w.tab().title, Self::NAME),
            _ => Self::NAME.to_string(),
        }
    }

    fn window_title(&self, _core: &Core, window: &Window) -> String {
        if let Some(t) = devices_view::install_window_title(self, window.id) {
            return t;
        }
        match self.windows.get(&window.id) {
            Some(w) if !w.tabs.is_empty() => format!("{} — {}", w.tab().title, Self::NAME),
            _ => Self::NAME.to_string(),
        }
    }

    fn activate(&mut self, _core: &Core, args: Args) -> Task<Message> {
        // which paths are folders is a `stat` each — on a hung mount one that
        // never answers: off the UI thread, then `Activated`
        let home = self.home.clone();
        ewe::desktop::blocking(move || Launch::parse(&args, &home, |p| p.is_dir()))
            .map(Message::Activated)
    }

    fn window_opened(&mut self, core: &Core, window: &Window) -> Task<Message> {
        // the first window is made by `Started` (whenever it lands, before or
        // after this), as a folder window or the `--install=` one
        if self.windows.contains_key(&window.id) || self.main == Some(window.id) {
            return Task::none();
        }
        if let Some(task) = devices_view::window_opened(self, window) {
            return task;
        }
        let launch = self.pending_windows.pop_front().unwrap_or_else(|| Launch {
            opens: vec![Open {
                folder: self.home.clone(),
                select: Vec::new(),
            }],
            ..Default::default()
        });
        self.focused = Some(window.id);
        let made = self.make_window(window.id, &launch, window.size);
        Task::batch([made, dialogs::launch(self, core, &launch)])
    }

    fn window_closed(&mut self, _core: &Core, window: Window) -> Task<Message> {
        devices_view::window_closed(self, window.id);
        look::forget_window(self, window.id);
        ops::window_closed(self, window.id);
        if let Some(w) = self.windows.remove(&window.id) {
            for t in w.tabs {
                for p in t.panes {
                    self.drop_pane(p);
                }
            }
        }
        if self.menu_over(window.id) {
            self.menu = None;
        }
        // the dialog over it goes with it, unless someone waits on its answer
        dialogs::window_closed(self, window.id);
        Task::none()
    }

    /// Another scheme or accent has its own icons: every picture made from the
    /// last ones is made again (libewe looks the files up anew).
    fn icons_changed(&mut self, _core: &Core) -> Task<Message> {
        crate::services::icons::forget();
        devices_view::forget_icons(self);
        self.look.peeks = Default::default();
        Task::none()
    }

    fn shortcuts(&self) -> Shortcuts<Message> {
        use ewe::selection::Step;
        let k = |keys: &str, a: Action| Shortcut::new(keys, Message::Key(a));
        Shortcuts::new([
            k("Alt+Up", Action::Up),
            k("Alt+Left", Action::Back),
            k("Alt+Right", Action::Forward),
            k("Alt+Home", Action::Home),
            k("Backspace", Action::Back),
            k("Ctrl+H", Action::ToggleHidden),
            k("Ctrl+L", Action::EditPath).global(),
            k("Ctrl+F", Action::Filter),
            k("Ctrl+1", Action::ViewGrid),
            k("Ctrl+2", Action::ViewList),
            k("Ctrl+=", Action::ZoomIn),
            k("Ctrl++", Action::ZoomIn),
            k("Ctrl+-", Action::ZoomOut),
            k("Ctrl+0", Action::ZoomReset),
            k("F5", Action::Reload),
            k("Ctrl+R", Action::Reload),
            k("F3", Action::Split).global(),
            k("F9", Action::Preview).global(),
            k("Ctrl+T", Action::NewTab).global(),
            k("Ctrl+W", Action::CloseTab).global(),
            k("Ctrl+N", Action::NewWindow).global(),
            k("Ctrl+Tab", Action::NextTab).global(),
            k("Ctrl+Shift+Tab", Action::PrevTab).global(),
            k("Enter", Action::Open),
            k("Ctrl+A", Action::SelectAll),
            k("Esc", Action::Escape).global(),
            k("Down", Action::Move(Step::Next, false)),
            k("Up", Action::Move(Step::Previous, false)),
            k("Shift+Down", Action::Move(Step::Next, true)),
            k("Shift+Up", Action::Move(Step::Previous, true)),
            k("Home", Action::Move(Step::First, false)),
            k("End", Action::Move(Step::Last, false)),
            k("Shift+Home", Action::Move(Step::First, true)),
            k("Shift+End", Action::Move(Step::Last, true)),
            // phase-2 contract (Nemo's keys, as the old onKey had them)
            k("F2", Action::Rename),
            k("Delete", Action::Trash),
            k("Shift+Delete", Action::DeleteForever),
            k("Ctrl+X", Action::Cut),
            k("Ctrl+C", Action::Copy),
            k("Ctrl+V", Action::Paste),
            k("Ctrl+Z", Action::Undo),
            k("Ctrl+Shift+N", Action::NewFolder),
            k("Alt+Enter", Action::Properties),
            k("Space", Action::QuickLook),
            k("Ctrl+Shift+F", Action::Search),
            k("ContextMenu", Action::Menu),
            k("Shift+F10", Action::Menu),
        ])
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            events::subscription().map(Message::Event),
            thumbs::subscription().map(Message::ThumbsWanted),
            self.toasts.subscription().map(Message::Toast),
            window::events().filter_map(|(id, e)| match e {
                window::Event::Focused => Some(Message::WindowFocus(id, true)),
                window::Event::Unfocused => Some(Message::WindowFocus(id, false)),
                window::Event::Resized(size) => Some(Message::WindowResized(id, size)),
                window::Event::Rescaled(f) => Some(Message::WindowRescaled(id, f)),
                _ => None,
            }),
            ewe::iced::event::listen_with(type_ahead),
            look::subscription(),
        ];
        if self.paint_pending {
            // one frame after a listing: the mark that says "painted"
            subs.push(window::frames().map(|_| Message::Painted));
        }
        if self.bench.is_some() {
            // the scrolling bench: one step per frame
            subs.push(window::frames().map(|_| Message::Shot(ShotStep::Frame)));
        }
        Subscription::batch(subs)
    }
}

/// A printable character no widget took, with no Ctrl or Alt: type-ahead into
/// the filter (`e.key.length === 1` in the old `onKey`).
fn type_ahead(
    event: ewe::iced::Event,
    status: ewe::iced::event::Status,
    window: window::Id,
) -> Option<Message> {
    if status == ewe::iced::event::Status::Captured {
        return None;
    }
    let ewe::iced::Event::Keyboard(keyboard::Event::KeyPressed {
        text: Some(text),
        modifiers,
        ..
    }) = event
    else {
        return None;
    };
    if modifiers.control() || modifiers.alt() || modifiers.logo() {
        return None;
    }
    let t = text.as_str();
    if t.chars().count() != 1 || t.chars().any(char::is_control) || t == " " {
        return None;
    }
    Some(Message::TypeAhead(window, t.to_string()))
}

/// Rows of a pane the preview pane shows (phase 2 fills the content in).
pub fn preview_row(files: &Files, win: &Win) -> Option<Row> {
    files
        .panes
        .get(&win.active_pane())
        .and_then(|p| p.only_selected().cloned())
}

/// The home folder as `Path` for views.
pub fn home(files: &Files) -> &Path {
    &files.home
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `init` reads nothing (the prefs file and the launch paths' `stat`s run
    /// on a worker): the first window is made when `Started` lands, the main
    /// window's `Opened` before that makes nothing, and a second launch that
    /// came first waits for it.
    #[test]
    fn the_first_window_is_made_when_the_prefs_and_the_launch_are_in() {
        crate::i18n();
        let core = ewe::test::core_sized::<Files>(Size::new(1280.0, 720.0));
        let main = core.window.expect("a main window");
        let mut app = Files::new(Prefs::default(), PathBuf::from("/h"));
        app.started = false;
        app.main = Some(main);
        app.focused = Some(main);
        let main_window = core.windows.first().cloned().expect("the main window");
        let _ = app.window_opened(&core, &main_window);
        assert!(app.windows.is_empty(), "made before the launch was read");
        let second = Launch {
            opens: vec![Open {
                folder: PathBuf::from("/h/Music"),
                select: Vec::new(),
            }],
            tab: true,
            ..Default::default()
        };
        let _ = app.update(&core, Message::Activated(second));
        assert!(app.windows.is_empty());
        let prefs = Prefs {
            view: crate::model::View::List,
            ..Prefs::default()
        };
        let first = Launch {
            opens: vec![Open {
                folder: PathBuf::from("/h/Documents"),
                select: Vec::new(),
            }],
            ..Default::default()
        };
        let _ = app.update(&core, Message::Started(Box::new((prefs, first))));
        assert_eq!(app.prefs.view, crate::model::View::List, "the prefs read");
        let w = app.windows.get(&main).expect("the first window");
        let folders: Vec<PathBuf> = w
            .tabs
            .iter()
            .map(|t| app.panes[&t.panes[0]].path.clone())
            .collect();
        assert_eq!(
            folders,
            vec![PathBuf::from("/h/Documents"), PathBuf::from("/h/Music")],
            "the first launch's folder, then the early second launch's tab"
        );
    }
}
