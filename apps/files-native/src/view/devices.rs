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
pub enum Msg {
    /// A device row that is not mounted: mount it (phase 2).
    Mount(String),
    /// A place that is offline with a mount (Nextcloud, Google Drive): connect it.
    ConnectPlace(String),
}

/// The devices area's state (mount asks, phones, eep activity).
#[derive(Debug, Default)]
pub struct State {}

pub fn update(files: &mut Files, _core: &Core, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Mount(_) | Msg::ConnectPlace(_) => {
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
