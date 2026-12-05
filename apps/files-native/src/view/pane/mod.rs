//! One pane: the toolbar, the folder as a list or a grid (or its empty / error
//! state), and the status line.

pub mod grid;
pub mod list;
pub mod status;
pub mod toolbar;

use ewe::iced::window;
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{button, column, container, divider, empty_state};

use super::Layout;
use crate::app::{Files, Message};
use crate::model::pane::Msg;
use crate::model::{PaneId, View};

/// The toolbar's tiers by the pane's width (`tier()` in pane.tsx).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaneTier {
    Narrow,
    Medium,
    Wide,
}

impl PaneTier {
    pub const MEDIUM: f32 = 560.0; // ewe-lint: allow
    pub const WIDE: f32 = 860.0; // ewe-lint: allow

    pub fn of(width: f32) -> PaneTier {
        if width < Self::MEDIUM {
            PaneTier::Narrow
        } else if width < Self::WIDE {
            PaneTier::Medium
        } else {
            PaneTier::Wide
        }
    }
}

/// The thumbnail a row draws, by path (pictures from `Images`, the rest from
/// `MediaThumbs`); `None` means "draw the glyph" (and ask for one).
pub fn thumb_state(
    files: &Files,
    row: &crate::model::Row,
    px: u32,
) -> Option<ewe::widget::ImageState> {
    use crate::model::FileKind;
    use ewe::widget::ImageState;
    if !row.kind.wants_thumbnail() {
        return None;
    }
    let state = if row.kind == FileKind::Image {
        let want = crate::services::thumbs::Want {
            path: row.path.clone(),
            kind: row.kind,
            px,
        };
        files.images.get(&want.source())
    } else {
        match files.media.get(&row.path) {
            Some(s) => s.clone(),
            None => ImageState::Loading,
        }
    };
    match state {
        ImageState::Ready(_) => Some(state),
        _ => {
            crate::services::thumbs::want(&row.path, row.kind, px);
            None
        }
    }
}

pub fn view<'a>(
    files: &'a Files,
    win: window::Id,
    id: PaneId,
    layout: &Layout,
    active: bool,
    split: bool,
) -> Element<'a, Message> {
    let Some(pane) = files.panes.get(&id) else {
        return ewe::widget::space().into();
    };
    let t = ewe::theme::tokens();
    let s = &t.size;
    let tier = PaneTier::of(layout.pane_width);
    let vp = pane.prefs(&files.prefs);

    let bar = toolbar::view(files, win, pane, tier, active);

    let content: Element<'a, Message> = if let Some(error) = &pane.error {
        container(
            empty_state("circle-alert", error.clone())
                .description(pane.path.to_string_lossy().into_owned())
                .action(button(tr!("files-go-home")).on_press(Message::Pane(id, Msg::Home))),
        )
        .center_x(Length::Fill)
        .padding(Padding {
            top: s.space_xl,
            bottom: s.space_xl,
            left: s.space_md,
            right: s.space_md,
        })
        .into()
    } else if pane.listed && pane.rows.is_empty() && !pane.loading {
        let (glyph, title) = if !pane.filter.is_empty() {
            (
                "search",
                tr!("files-nothing-matches", query = pane.filter.clone()),
            )
        } else if let Some(run) = pane.searching() {
            // search results (look): still walking, or nothing at all
            let words = if run.done {
                "files-nothing-found"
            } else {
                "files-searching"
            };
            ("search", tr!(words))
        } else if pane.is_trash() {
            ("trash-2", tr!("files-trash-empty"))
        } else {
            ("folder-open", tr!("files-folder-empty"))
        };
        let mut e = empty_state(glyph, title);
        if pane.filter.is_empty()
            && pane.mode() == crate::model::pane::Mode::Folder
            && files
                .places
                .iter()
                .any(|p| p.id == "applications" && p.path == pane.path.to_string_lossy())
        {
            e = e.description(tr!("files-apps-hint"));
        }
        container(e)
            .center_x(Length::Fill)
            .padding(Padding {
                top: s.space_xl,
                bottom: s.space_xl,
                left: s.space_md,
                right: s.space_md,
            })
            .into()
    } else if vp.view == View::List {
        list::view(files, pane, &vp, layout)
    } else {
        grid::view(files, pane, &vp)
    };

    let mut col = column![bar, divider().full()];
    // search results (look): what was looked for, and "Back to the folder"
    if let Some(strip) = crate::view::look::search::strip(files, pane) {
        col = col.push(strip);
    }
    col.push(container(content).width(Length::Fill).height(Length::Fill))
        .push(divider().full())
        .push(status::view(pane, active && split))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}
