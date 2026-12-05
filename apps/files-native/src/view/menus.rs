//! **Seam: menus** (phase 2b, with [`super::dialogs`]). Every context menu of the
//! old `App.tsx`: entry, background, sort, place / device, tab, and the ⋯ menus
//! (the compact header's and the narrow toolbar's). Menus are data: a
//! [`MenuKind`] names one, [`build`] turns it into libewe's `menu()` for a
//! `menu_button` (a toolbar button) or a `context_menu` (a right click).
//!
//! The sort and ⋯ menus are built in phase 1 (they are toolbar buttons); the
//! right-click menus get their `MenuKind` variants and `build` arms in phase 2.
//! Right-click wiring: wrap the pane's content in
//! `context_menu(content, build(files, MenuKind::Background(pane)))`.

use ewe::app::Core;
use ewe::iced::Task;
use ewe::iced::window;
use ewe::widget::{Menu, menu, menu_item};

use crate::app::{Files, Message, WinMsg};
use crate::model::pane::Msg as PaneMsg;
use crate::model::{PaneId, Sort, View};

/// Which menu.
#[derive(Debug, Clone, PartialEq)]
pub enum MenuKind {
    /// The toolbar's sort button.
    Sort(PaneId),
    /// The narrow toolbar's ⋯ (new folder, grid / list, sort, hidden).
    PaneMore(PaneId),
    /// The compact header's ⋯ (split, preview, operations, new window).
    More(window::Id),
}

/// A menu that `--shot=more` opened by message (toolbar menus open themselves).
#[derive(Debug, Clone, PartialEq)]
pub struct Open {
    pub kind: MenuKind,
}

/// What the menus do.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Open(MenuKind),
    Close,
}

pub fn update(files: &mut Files, _core: &Core, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Open(kind) => {
            files.menu = Some(Open { kind });
            Task::none()
        }
        Msg::Close => {
            files.menu = None;
            Task::none()
        }
    }
}

/// The items of a menu.
pub fn build<'a>(files: &'a Files, kind: MenuKind) -> Menu<'a, Message> {
    match kind {
        MenuKind::Sort(pane) => sort_menu(files, pane),
        MenuKind::PaneMore(pane) => pane_more_menu(files, pane, true),
        MenuKind::More(win) => more_menu(files, win),
    }
}

/// Sort by name / modified / size / type, Descending.
pub fn sort_menu<'a>(files: &'a Files, pane: PaneId) -> Menu<'a, Message> {
    let Some(p) = files.panes.get(&pane) else {
        return menu();
    };
    let vp = p.prefs(&files.prefs);
    let mut m = menu();
    for s in Sort::ALL {
        m = m.item(
            menu_item(ewe::tr!(s.sort_by_id()))
                .checked(vp.sort == s)
                .on_press(Message::Pane(pane, PaneMsg::SetSort(s))),
        );
    }
    m.divider().item(
        menu_item(ewe::tr!("files-descending"))
            .checked(vp.desc)
            .on_press(Message::Pane(pane, PaneMsg::ToggleDesc)),
    )
}

/// The narrow and medium toolbars' ⋯: New folder (narrow only), Grid, List,
/// the sorts, Descending, hidden files.
pub fn pane_more_menu<'a>(
    files: &'a Files,
    pane: PaneId,
    with_new_folder: bool,
) -> Menu<'a, Message> {
    let Some(p) = files.panes.get(&pane) else {
        return menu();
    };
    let vp = p.prefs(&files.prefs);
    let mut m = menu();
    if with_new_folder {
        m = m.item(
            menu_item(ewe::tr!("files-new-folder"))
                .icon("folder-plus")
                .shortcut(["Ctrl", "Shift", "N"])
                .disabled(!p.writable || p.is_trash())
                .on_press(Message::Pane(pane, PaneMsg::NewFolder)),
        );
    }
    m = m
        .item(
            menu_item(ewe::tr!("files-grid"))
                .icon(if vp.view == View::Grid {
                    "check"
                } else {
                    "layout-grid"
                })
                .shortcut(["Ctrl", "1"])
                .on_press(Message::Pane(pane, PaneMsg::SetView(View::Grid))),
        )
        .item(
            menu_item(ewe::tr!("files-list"))
                .icon(if vp.view == View::List {
                    "check"
                } else {
                    "list"
                })
                .shortcut(["Ctrl", "2"])
                .on_press(Message::Pane(pane, PaneMsg::SetView(View::List))),
        )
        .divider();
    for s in Sort::ALL {
        m = m.item(
            menu_item(ewe::tr!(s.sort_by_id()))
                .checked(vp.sort == s)
                .on_press(Message::Pane(pane, PaneMsg::SetSort(s))),
        );
    }
    m.item(
        menu_item(ewe::tr!("files-descending"))
            .checked(vp.desc)
            .on_press(Message::Pane(pane, PaneMsg::ToggleDesc)),
    )
    .divider()
    .item(
        menu_item(if vp.hidden {
            ewe::tr!("files-hide-hidden")
        } else {
            ewe::tr!("files-show-hidden")
        })
        .icon(if vp.hidden { "eye-off" } else { "eye" })
        .shortcut(["Ctrl", "H"])
        .on_press(Message::Pane(pane, PaneMsg::ToggleHidden)),
    )
}

/// The compact header's ⋯: Split view, Preview, Operations, New window.
pub fn more_menu<'a>(files: &'a Files, win: window::Id) -> Menu<'a, Message> {
    let Some(w) = files.win(win) else {
        return menu();
    };
    let split = w.tab().is_split();
    let preview = w.preview_overlay;
    let mut m = menu()
        .item(
            menu_item(if split {
                ewe::tr!("files-close-split")
            } else {
                ewe::tr!("files-split-view")
            })
            .icon("columns-2")
            .shortcut(["F3"])
            .on_press(Message::Win(win, WinMsg::ToggleSplit)),
        )
        .item(
            menu_item(if preview {
                ewe::tr!("files-hide-preview")
            } else {
                ewe::tr!("files-preview")
            })
            .icon("panel-right")
            .shortcut(["F9"])
            .on_press(Message::Win(win, WinMsg::TogglePreview)),
        );
    if files.ops.has_jobs() {
        m = m.item(
            menu_item(ewe::tr!("files-operations"))
                .icon(if files.ops.running() {
                    "refresh-cw"
                } else {
                    "circle-check"
                })
                .on_press(Message::Ops(super::ops::Msg::TogglePanel(win))),
        );
    }
    m.divider().item(
        menu_item(ewe::tr!("files-new-window"))
            .icon("app-window")
            .shortcut(["Ctrl", "N"])
            .on_press(Message::Win(win, WinMsg::NewWindow)),
    )
}
