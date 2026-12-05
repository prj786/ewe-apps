//! **Seam: operations** (phase 2a). The queue (`ewe-files-core::ops`), its panel
//! popover under the toolbar button, conflicts, undo, the files clipboard, the
//! Trash view, New folder / file + templates, inline rename and Rename many,
//! Delete / Trash confirmations.
//!
//! How to grow it: add variants to [`Msg`], state to [`State`], match the
//! back end's events (`op-progress`, …) in [`on_event`], draw the panel in
//! [`panel`] and the toolbar button in [`button`]. `app.rs` routes
//! `Message::Ops(msg)` here and nowhere else.

use ewe::app::Core;
use ewe::iced::Task;
use ewe::iced::window;
use ewe::prelude::*;

use std::path::PathBuf;

use crate::app::{Files, Message};
use crate::model::PaneId;
use crate::services::events::Event;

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
    /// Ctrl+Z.
    Undo(window::Id),
    /// Copy or move paths into a folder (drops, pastes from other apps).
    Transfer {
        paths: Vec<PathBuf>,
        dest: PathBuf,
        copy: bool,
    },
    /// The Operations button: show or hide the panel.
    TogglePanel(window::Id),
    // ---- the area's own messages below ----
}

/// The operations area's dialogs (conflict, confirm, rename many), shown through
/// `dialogs::Dialog::Ops`. Phase 2a adds the variants and [`dialog`]'s arms.
#[derive(Debug, Clone, PartialEq)]
pub enum OpsDialog {}

/// The card of an operations dialog (called by `dialogs::view`).
pub fn dialog<'a>(_files: &'a Files, d: &'a OpsDialog) -> ewe::widget::Dialog<'a, Message> {
    match *d {}
}

/// The operations area's state: the queue as last reported, the panel.
#[derive(Debug, Default)]
pub struct State {
    pub panel_open: bool,
}

impl State {
    /// Whether anything is in the queue (the toolbar button shows then).
    pub fn has_jobs(&self) -> bool {
        false
    }
    /// Whether a job is running (the button's icon turns).
    pub fn running(&self) -> bool {
        false
    }
}

pub fn update(files: &mut Files, _core: &Core, msg: Msg) -> Task<Message> {
    match msg {
        Msg::NewFolder(_)
        | Msg::NewFile(..)
        | Msg::Rename(_)
        | Msg::Cut(_)
        | Msg::Copy(_)
        | Msg::Paste(_)
        | Msg::PasteInto(_)
        | Msg::CopyPath(_)
        | Msg::CreateLink(_)
        | Msg::Trash(_)
        | Msg::DeleteForever(_)
        | Msg::Restore(_)
        | Msg::EmptyTrash(_)
        | Msg::Undo(_)
        | Msg::Transfer { .. } => {
            files
                .toasts
                .push(ewe::widget::toast(ewe::tr!("files-soon")));
            Task::none()
        }
        Msg::TogglePanel(_) => {
            files.ops.panel_open = !files.ops.panel_open;
            Task::none()
        }
    }
}

/// The back end's events this area owns (`op-progress`, …).
pub fn on_event(_files: &mut Files, _event: &Event) -> Task<Message> {
    Task::none()
}

/// The panel (a popover under the Operations button); `None` while closed or empty.
pub fn panel<'a>(_files: &'a Files, _window: window::Id) -> Option<Element<'a, Message>> {
    None
}

/// The Operations button of the top bar; `None` while the queue is empty.
pub fn button<'a>(files: &'a Files, window: window::Id) -> Option<Element<'a, Message>> {
    if !files.ops.has_jobs() {
        return None;
    }
    let icon = if files.ops.running() {
        "refresh-cw"
    } else {
        "circle-check"
    };
    Some(
        ewe::widget::icon_button(icon, ewe::tr!("files-operations"))
            .selected(files.ops.panel_open)
            .on_press(Message::Ops(Msg::TogglePanel(window)))
            .into(),
    )
}
