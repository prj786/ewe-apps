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

use crate::app::{Files, Message};
use crate::model::PaneId;
use crate::services::events::Event;

/// What the operations area does.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// The toolbar's New folder (a pane asked).
    NewFolder(PaneId),
    /// The Operations button: show or hide the panel.
    TogglePanel(window::Id),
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
        Msg::NewFolder(_pane) => {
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
