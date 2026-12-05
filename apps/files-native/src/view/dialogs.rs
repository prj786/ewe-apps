//! **Seam: dialogs** (phase 2b, with [`super::menus`]). One [`Dialog`] variant
//! per dialog of the old `dialogs.tsx` (properties + permissions + live size,
//! open with, connect to server + credentials, rename many, compress, run,
//! archive, path, confirm) and the Install view. The window shows at most one:
//! `files.dialog`, drawn with libewe's `modal` over the window.
//!
//! How to add one: a variant here (with its own state), its words in the
//! catalogue, its `view` arm in [`view`], its messages in [`Msg`] and their
//! handling in [`update`]. Keys inside a dialog stay with it: `app.rs` ignores
//! the shortcut map while `files.dialog` is `Some`.

use ewe::app::Core;
use ewe::iced::Task;
use ewe::widget::{Dialog as DialogCard, alert_dialog};

use std::path::PathBuf;

use crate::app::{Files, Message};
use crate::model::PaneId;

/// Which dialog is open.
///
/// **Contract** (phase 2): the variants are what other areas open; 2b fills each
/// one's state (add fields to a variant freely — openers use the constructors
/// below, not the fields). The operations' and the devices' own dialogs live in
/// their modules and come through `Ops` / `Devices`.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    /// Connect to a server… (the plug button) — drawn by the devices area (2c).
    Connect,
    /// Properties (About, Permissions, Open with) of one or more paths.
    Properties { paths: Vec<PathBuf> },
    /// Open with… for paths (also `--open-with=<path>`).
    OpenWith { paths: Vec<PathBuf> },
    /// Compress… the paths into an archive in the pane's folder.
    Compress { paths: Vec<PathBuf>, pane: PaneId },
    /// An archive opened: its listing, Extract here / to….
    Archive { path: PathBuf, pane: PaneId },
    /// A program or AppImage was opened: Run / Run in a terminal / Install with Komble.
    Run { path: PathBuf },
    /// Go to a typed path (the compact window's path dialog).
    Path { pane: PaneId },
    /// The operations area's dialogs (conflict, confirm, rename many).
    Ops(crate::view::ops::OpsDialog),
    /// The devices area's dialogs (credentials, question, install, program).
    Devices(crate::view::devices::DevicesDialog),
}

impl Dialog {
    pub fn properties(paths: Vec<PathBuf>) -> Dialog {
        Dialog::Properties { paths }
    }
    pub fn open_with(paths: Vec<PathBuf>) -> Dialog {
        Dialog::OpenWith { paths }
    }
    pub fn compress(paths: Vec<PathBuf>, pane: PaneId) -> Dialog {
        Dialog::Compress { paths, pane }
    }
    pub fn archive(path: PathBuf, pane: PaneId) -> Dialog {
        Dialog::Archive { path, pane }
    }
    pub fn run(path: PathBuf) -> Dialog {
        Dialog::Run { path }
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
}

pub fn update(files: &mut Files, _core: &Core, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Open(d) => {
            files.dialog = Some(d);
            Task::none()
        }
        Msg::Close => {
            files.dialog = None;
            Task::none()
        }
        Msg::PropertiesOf(_) => {
            files
                .toasts
                .push(ewe::widget::toast(ewe::tr!("files-soon")));
            Task::none()
        }
    }
}

/// The open dialog's card, for `modal(base, dialogs::view(files))`.
pub fn view(files: &Files) -> Option<DialogCard<'_, Message>> {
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
        Dialog::Properties { .. }
        | Dialog::OpenWith { .. }
        | Dialog::Compress { .. }
        | Dialog::Archive { .. }
        | Dialog::Run { .. }
        | Dialog::Path { .. } => alert_dialog(ewe::tr!("files-connect-title"))
            .description(ewe::tr!("files-soon"))
            .secondary_action(ewe::tr!("libewe-close"), Message::Dialog(Msg::Close))
            .on_close(Message::Dialog(Msg::Close)),
    })
}
