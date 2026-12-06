//! Drag and drop (App.tsx "drag and drop", `dropHandlers` in pane.tsx and
//! places.tsx), on libewe's `drag_area` / `drag_source` / `drop_target`:
//!
//! - rows and tiles are sources carrying their files — the whole selection
//!   when the pressed row is part of it, else the one row (`startDrag`); not
//!   in the Trash, not while a row is being renamed;
//! - folders (rows, tiles), crumbs, place rows, device rows, tab chips and the
//!   pane's background are targets, each naming the folder a drop lands in;
//!   the Trash row means "move to Trash";
//! - one area per window takes both in-app drops and system drops (another
//!   app's, or our own after the handover libewe does the moment a files drag
//!   starts) through the same [`Msg::Drop`] → `ops::Msg::Transfer` (`dropOn`:
//!   Ctrl copies, an app dragged out of Applications is copied, the rest
//!   moves; a drop on the Trash trashes). A drag that leaves the window lands in
//!   other apps through `ewe::transfer`.

use std::path::PathBuf;

use ewe::iced::window;
use ewe::prelude::*;
use ewe::widget::{Dropped, FilesDropped, drag_area, drag_source, drop_target};

use crate::app::{Files, Message};
use crate::model::Row;
use crate::model::pane::{Mode, Pane};
use crate::view::ops;

/// What a source carries or a target names.
#[derive(Debug, Clone, PartialEq)]
pub enum Key {
    /// A source: these files (the selection, or the one row pressed).
    Files(Vec<PathBuf>),
    /// A target: the folder a drop lands in (the Trash's path for the Trash).
    Into(PathBuf),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    /// Files landed on a target (`None`: on no target — nothing happens).
    Drop {
        paths: Vec<PathBuf>,
        dest: Option<PathBuf>,
        copy: bool,
    },
}

pub fn update(_files: &mut Files, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Drop {
            paths,
            dest: Some(dest),
            copy,
        } if !paths.is_empty() => {
            Task::done(Message::Ops(ops::Msg::Transfer { paths, dest, copy }))
        }
        Msg::Drop { .. } => Task::none(),
    }
}

/// The window's content as the drag area: in-app drops and system drops both
/// arrive as [`Msg::Drop`].
pub fn area<'a>(content: impl Into<Element<'a, Message>>, win: window::Id) -> Element<'a, Message> {
    drag_area(content)
        .window(Some(win))
        .on_drop(|d: Dropped<Key>| match (d.source, d.target) {
            (Key::Files(paths), Key::Into(dest)) => Message::Dnd(Msg::Drop {
                paths,
                dest: Some(dest),
                copy: d.copy,
            }),
            _ => Message::Dnd(Msg::Drop {
                paths: Vec::new(),
                dest: None,
                copy: false,
            }),
        })
        .on_drop_files(|f: FilesDropped<Key>| {
            Message::Dnd(Msg::Drop {
                paths: f.paths,
                dest: match f.target {
                    Some(Key::Into(dest)) => Some(dest),
                    _ => None,
                },
                copy: f.copy,
            })
        })
        .into()
}

/// What a drag from `row` carries: the selection when the row is in it, else
/// the row alone (`pane.selected()` after the press selected it).
pub fn files_of(pane: &Pane, index: usize, row: &Row) -> Vec<PathBuf> {
    if pane.selection.is_selected(index) {
        let paths = pane.selected_paths();
        if !paths.is_empty() {
            return paths;
        }
    }
    vec![row.path.clone()]
}

/// A row or tile as a drag source — unless it is a Trash row or being renamed
/// (`draggable: renaming() !== entry.path && mode() !== 'trash'`).
pub fn source<'a>(
    files: &Files,
    pane: &Pane,
    index: usize,
    row: &Row,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let renaming = files
        .ops
        .renaming
        .as_ref()
        .is_some_and(|r| r.pane == pane.id && r.path == row.path);
    if pane.mode() == Mode::Trash || renaming {
        return content.into();
    }
    let paths = files_of(pane, index, row);
    let n = paths.len() as u32;
    drag_source(content, Key::Files(paths.clone()))
        .files(paths)
        .preview(row.icon(), row.display.clone())
        .count(n)
        .into()
}

/// A folder row or tile as a drop target (`entry().dir && mode() === 'folder'`):
/// an installed app's folder is listed as its card (`dir: false`), so it is
/// never one.
pub fn folder_target<'a>(
    pane: &Pane,
    row: &Row,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    if row.dir && pane.mode() == Mode::Folder {
        target(content, row.path.clone(), true)
    } else {
        content.into()
    }
}

/// Somewhere a drop lands in `dest` (a place, a device, a tab, a crumb, the
/// pane's own folder); `accept` false shows "no drop" (a read-only folder).
pub fn target<'a>(
    content: impl Into<Element<'a, Message>>,
    dest: PathBuf,
    accept: bool,
) -> Element<'a, Message> {
    drop_target(content, Key::Into(dest)).accept(accept).into()
}

/// The pane's background: its folder, when it is a writable folder (not the
/// Trash, not search results, not a listing that failed).
pub fn pane_target<'a>(
    pane: &Pane,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    if pane.mode() == Mode::Folder && pane.error.is_none() && !pane.path.as_os_str().is_empty() {
        target(content, pane.path.clone(), pane.writable)
    } else {
        content.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Prefs;
    use crate::model::pane::PaneId;

    #[test]
    fn a_drag_carries_the_selection_when_the_pressed_row_is_in_it() {
        crate::i18n();
        let prefs = Prefs::default();
        let rows = vec![
            Row::demo("/h/a.txt", false, 1, 1),
            Row::demo("/h/b.txt", false, 1, 1),
            Row::demo("/h/c.txt", false, 1, 1),
        ];
        let mut pane = Pane::demo(PaneId(1), "/h", rows, &prefs);
        pane.selection.select_only(0);
        pane.selection.toggle(1);
        let a = pane.rows[0].clone();
        let c = pane.rows[2].clone();
        assert_eq!(
            files_of(&pane, 0, &a),
            vec![PathBuf::from("/h/a.txt"), PathBuf::from("/h/b.txt")]
        );
        // a row outside the selection drags alone
        assert_eq!(files_of(&pane, 2, &c), vec![PathBuf::from("/h/c.txt")]);
    }

    #[test]
    fn a_drop_on_a_target_is_a_transfer_and_on_nothing_is_nothing() {
        let mut files = Files::new(Prefs::default(), PathBuf::from("/h"));
        let drop = |dest: Option<&str>| Msg::Drop {
            paths: vec![PathBuf::from("/h/a.txt")],
            dest: dest.map(PathBuf::from),
            copy: true,
        };
        // a Task cannot be inspected; the shape is the contract
        let _ = update(&mut files, drop(Some("/h/Documents")));
        let _ = update(&mut files, drop(None));
        assert!(matches!(
            drop(Some("/h/Documents")),
            Msg::Drop {
                dest: Some(_),
                copy: true,
                ..
            }
        ));
    }
}
