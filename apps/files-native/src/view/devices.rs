//! **Seam: devices and apps** (phase 2c). The volume monitor on the GLib thread
//! (`ewe-files-core::devices::init` there, its `devices-changed` on the event
//! bus), mount / unmount / eject, Connect to server + credentials
//! (`mount-ask` / `mount-question`), phones (`ewe-files-core::phones`), the
//! FileManager1 D-Bus service, Applications (eep activity rings, the Install
//! view, the `--install=` window).
//!
//! Phase 1 reads the device list once on the GLib thread ([`refresh`]) and
//! shows the rows; the actions land in [`update`], the events in [`on_event`].

use ewe::app::Core;
use ewe::iced::Task;

use crate::app::{Files, Message};
use crate::services::events::Event;
use crate::services::glib;

/// What the devices area does.
#[derive(Debug, Clone, PartialEq)]
///
/// **Contract** (phase 2): the variants above the line are the entry points the
/// places panel, the menus (2b) and the pane send; 2c adds its own below the line.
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

/// How the app card (or app folder) at `path` stands now.
pub fn standing(_files: &Files, _path: &std::path::Path) -> Standing {
    Standing::Ready
}

/// The devices area's dialogs (credentials, question, install, program), shown
/// through `dialogs::Dialog::Devices`. Phase 2c adds the variants and [`dialog`]'s arms.
#[derive(Debug, Clone, PartialEq)]
pub enum DevicesDialog {}

/// The card of a devices dialog (called by `dialogs::view`).
pub fn dialog<'a>(_files: &'a Files, d: &'a DevicesDialog) -> ewe::widget::Dialog<'a, Message> {
    match *d {}
}

/// The devices area's state (mount asks, phones, eep activity).
#[derive(Debug, Default)]
pub struct State {}

pub fn update(files: &mut Files, _core: &Core, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Mount(_)
        | Msg::ConnectPlace(_)
        | Msg::Unmount(_)
        | Msg::Eject(_)
        | Msg::Connect(_)
        | Msg::OpenApp { .. }
        | Msg::InstallApp(_)
        | Msg::RemoveApps(_)
        | Msg::MakeApp(_)
        | Msg::GetApps => {
            files
                .toasts
                .push(ewe::widget::toast(ewe::tr!("files-soon")));
            Task::none()
        }
    }
}

/// The back end's events this area owns (`device-result`, `mount-ask`,
/// `mount-question`, `eep-activity`, `eep-add`, `fm1`).
pub fn on_event(_files: &mut Files, _event: &Event) -> Task<Message> {
    Task::none()
}

/// Read the devices (volumes, mounts, phones) on the GLib thread.
pub fn refresh() -> Task<Message> {
    glib::call(|| {
        use std::sync::Once;
        static INIT: Once = Once::new();
        INIT.call_once(|| ewe_files_core::devices::init(crate::services::events::emitter()));
        let mut all = ewe_files_core::devices::list();
        all.extend(ewe_files_core::phones::list());
        all
    })
    .map(Message::DevicesLoaded)
}
