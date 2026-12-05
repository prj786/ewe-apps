//! **Seam: look** (phase 2d). The search panel and the results mode of a pane,
//! the quick look overlay (Space), and the preview pane's content (F9: images,
//! text, PDF pages, video and audio, the properties rows and the Open button).
//!
//! Phase 1 draws the preview pane's empty state ([`super::preview`]) and the
//! header's search button; the search panel, results, quick look and the
//! preview's content land here: state in [`State`], messages in [`Msg`],
//! `search-results` events in [`on_event`], the panel in [`search_bar`], the
//! overlay in [`quick_look`].

use ewe::app::Core;
use ewe::iced::Task;
use ewe::iced::window;
use ewe::prelude::*;

use crate::app::{Files, Message};
use crate::services::events::Event;

/// What the look area does.
#[derive(Debug, Clone, PartialEq)]
///
/// **Contract**: `ToggleSearch` (header button, Ctrl+Shift+F) and `QuickLook`
/// (Space, a menu) are sent by other areas; 2d adds its own below the line.
pub enum Msg {
    /// The header's search button.
    ToggleSearch(window::Id),
    /// Quick look at the pane's selected file.
    QuickLook(crate::model::PaneId),
    // ---- the area's own messages below ----
}

/// The look area's state.
#[derive(Debug, Default)]
pub struct State {
    pub search_open: bool,
}

pub fn update(files: &mut Files, _core: &Core, msg: Msg) -> Task<Message> {
    match msg {
        Msg::ToggleSearch(_) => {
            files.look.search_open = !files.look.search_open;
            files
                .toasts
                .push(ewe::widget::toast(ewe::tr!("files-soon")));
            Task::none()
        }
        Msg::QuickLook(_) => {
            files
                .toasts
                .push(ewe::widget::toast(ewe::tr!("files-soon")));
            Task::none()
        }
    }
}

/// The back end's events this area owns (`search-results`).
pub fn on_event(_files: &mut Files, _event: &Event) -> Task<Message> {
    Task::none()
}

/// The search panel over the panes; `None` while closed.
pub fn search_bar<'a>(_files: &'a Files, _window: window::Id) -> Option<Element<'a, Message>> {
    None
}

/// The quick look overlay; `None` while closed.
pub fn quick_look<'a>(_files: &'a Files, _window: window::Id) -> Option<Element<'a, Message>> {
    None
}
