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
/// `MediaThumbs`); `None` means "draw the glyph" — and ask for one, once: a
/// picture nobody asked for yet (`Images::state` says `None`) is wanted, one
/// that is loading is left alone.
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
        files.images.state(&want.source())
    } else {
        files.media.get(&row.path).cloned()
    };
    match state {
        Some(ImageState::Ready(_)) => state,
        // loading: wait; failed: the glyph stays (as the old `<img>`'s onerror did)
        Some(_) => None,
        None => {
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

    // a right press on no row: the background's menu (rows take theirs first);
    // a drop on no row: into the pane's folder
    let content = ewe::iced::widget::mouse_area(content)
        .on_right_press(Message::Menu(crate::view::menus::Msg::BackgroundPress(id)));
    let content = crate::view::dnd::pane_target(pane, content);
    let mut col = column![bar, divider().full()];
    // search results (look): what was looked for, and "Back to the folder"
    if let Some(strip) = crate::view::look::search::strip(files, pane) {
        col = col.push(strip);
    }
    col.push(container(content).width(Length::Fill).height(Length::Fill))
        .push(divider().full())
        .push(status::view(files, pane, active && split))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Prefs, Row};
    use crate::services::thumbs::{self, Want};
    use std::path::PathBuf;

    /// A folder with one undecodable picture burnt a core: `thumb_state` asked
    /// again on every redraw while the picture was loading or had failed, and
    /// every ask redrew. One ask per file, none after its answer.
    #[test]
    fn a_thumbnail_is_asked_for_once_until_it_answers_and_never_after_a_failure() {
        crate::i18n();
        let mut files = Files::new(Prefs::default(), PathBuf::from("/h"));
        let picture = Row::demo("/h/broken.png", false, 10, 1);
        let clip = Row::demo("/h/clip.mp4", false, 10, 1);
        let _ = thumbs::drain_wants();

        // never asked: one want each, and the glyph meanwhile
        assert!(thumb_state(&files, &picture, 16).is_none());
        assert!(thumb_state(&files, &clip, 16).is_none());
        let asked = thumbs::drain_wants();
        assert_eq!(asked.len(), 2, "{asked:?}");

        // asked (the loads started): no second want while they run
        let want = Want {
            path: picture.path.clone(),
            kind: picture.kind,
            px: 16,
        };
        let _ = files.images.load(want.source());
        let _ = files.media.load(&Want {
            path: clip.path.clone(),
            kind: clip.kind,
            px: 16,
        });
        for _ in 0..3 {
            assert!(thumb_state(&files, &picture, 16).is_none());
            assert!(thumb_state(&files, &clip, 16).is_none());
        }
        assert!(
            thumbs::drain_wants().is_empty(),
            "asked again while loading"
        );

        // the media one failed: the glyph stays, nothing is asked
        files.media.update(crate::services::thumbs::MediaLoaded {
            path: clip.path.clone(),
            png: None,
        });
        assert!(thumb_state(&files, &clip, 16).is_none());
        assert!(
            thumbs::drain_wants().is_empty(),
            "asked again after a failure"
        );
    }
}
