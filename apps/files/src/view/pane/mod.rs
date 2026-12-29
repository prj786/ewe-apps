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
use crate::services::icons;
use crate::style;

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

/// The thumbnail a row draws at `px` logical pixels (pictures from libewe's
/// `Images`, the rest from the core's generator, both in `files.thumbs`);
/// `None` means "draw the glyph". What is missing is asked for once, in device
/// pixels (the window's scale: a 72px tile on a scale-2 screen wants the 256px
/// thumbnail), for the row's file as it was listed (`mtime`, size).
pub fn thumb_state(
    files: &Files,
    row: &crate::model::Row,
    px: u32,
) -> Option<ewe::widget::ImageState> {
    ask_thumb(files, row, px, row.kind.wants_thumbnail())
}

/// The icon theme's picture of a row in a `side` × `side` box: a folder in the
/// accent, a file in the colours of its type — half there when it was cut, a
/// little back when it is hidden. `None` (no icon theme, or not drawn yet)
/// means "draw the glyph".
pub fn theme_picture<'a>(
    files: &Files,
    row: &crate::model::Row,
    side: f32,
) -> Option<Element<'a, Message>> {
    let picture = icons::picture(row.theme_icon(), side, files.thumb_scale())?;
    Some(
        ewe::iced::widget::image(picture)
            .width(side)
            .height(side)
            .content_fit(ewe::iced::ContentFit::Contain)
            .opacity(style::picture_opacity(
                files.ops.is_cut(&row.path),
                row.hidden,
            ))
            .into(),
    )
}

/// The grid's tiles: the same, and a PDF's first page too (0.7.0 drew it on
/// tiles only; the list's rows and Properties keep the glyph).
pub fn tile_thumb_state(
    files: &Files,
    row: &crate::model::Row,
    px: u32,
) -> Option<ewe::widget::ImageState> {
    ask_thumb(
        files,
        row,
        px,
        row.kind.wants_thumbnail() || row.kind == crate::model::FileKind::Pdf,
    )
}

fn ask_thumb(
    files: &Files,
    row: &crate::model::Row,
    px: u32,
    wanted: bool,
) -> Option<ewe::widget::ImageState> {
    if !wanted {
        return None;
    }
    files.thumbs.show(crate::services::thumbs::Want {
        path: row.path.clone(),
        kind: row.kind,
        px: (px as f32 * files.thumb_scale()).ceil() as u32,
        stamp: (row.mtime, row.size),
    })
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
    use crate::services::thumbs::{self, Loaded};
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
        let _ = files.thumbs.wanted(asked.clone());
        for _ in 0..3 {
            assert!(thumb_state(&files, &picture, 16).is_none());
            assert!(thumb_state(&files, &clip, 16).is_none());
        }
        assert!(
            thumbs::drain_wants().is_empty(),
            "asked again while loading"
        );

        // both failed: the glyph stays, nothing is asked
        let pic = asked.iter().find(|w| w.path == picture.path).unwrap();
        let vid = asked.iter().find(|w| w.path == clip.path).unwrap();
        files
            .thumbs
            .loaded(Loaded::Picture(ewe::widget::ImageLoaded {
                source: pic.source(),
                result: Err(ewe::widget::ImageError::Unsupported),
            }));
        files.thumbs.loaded(Loaded::Media(
            crate::services::thumbs::MediaKey {
                path: vid.path.clone(),
                stamp: vid.stamp,
                px: ewe_app_core::thumbs::size_dir(vid.px).1,
            },
            None,
        ));
        assert!(thumb_state(&files, &picture, 16).is_none());
        assert!(thumb_state(&files, &clip, 16).is_none());
        assert!(
            thumbs::drain_wants().is_empty(),
            "asked again after a failure"
        );
    }

    /// A PDF's first page is the grid's (0.7.0's tiles); the list's 16px rows
    /// and Properties keep the glyph and never start poppler.
    #[test]
    fn a_pdf_is_a_tile_thumbnail_only() {
        crate::i18n();
        let files = Files::new(Prefs::default(), PathBuf::from("/h"));
        let doc = Row::demo("/h/report.pdf", false, 10, 1);
        let _ = thumbs::drain_wants();
        assert!(thumb_state(&files, &doc, 16).is_none());
        assert!(thumbs::drain_wants().is_empty(), "the list asked for a PDF");
        assert!(tile_thumb_state(&files, &doc, 72).is_none());
        let asked = thumbs::drain_wants();
        assert_eq!(asked.len(), 1);
        assert_eq!(asked[0].kind, crate::model::FileKind::Pdf);
        assert_eq!(asked[0].px, 72);
    }

    /// A scale-2 window asks for thumbnails in device pixels.
    #[test]
    fn thumbnails_are_asked_for_in_device_pixels() {
        let prefs = Prefs::default();
        let win = window::Id::unique();
        let mut files = Files::new(prefs.clone(), PathBuf::from("/h")).with_window(
            win,
            crate::model::Pane::demo(crate::model::PaneId(1), "/h", vec![], &prefs),
            Size::new(1280.0, 720.0),
        );
        let row = Row::demo("/h/a.png", false, 10, 1);
        let _ = thumbs::drain_wants();
        let _ = thumb_state(&files, &row, 72);
        assert_eq!(thumbs::drain_wants()[0].px, 72);
        files.windows.get_mut(&win).unwrap().scale = 2.0;
        let _ = thumb_state(&files, &row, 72);
        let w = thumbs::drain_wants().remove(0);
        assert_eq!(w.px, 144);
        assert_eq!(
            w.source(),
            ewe::widget::ImageSource::thumbnail("/h/a.png", ewe::widget::ThumbSize::Large)
        );
    }
}
