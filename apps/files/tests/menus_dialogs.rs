//! ewe Files' menus and dialogs under `ewe::test` (phase 2b): right presses on
//! rows, the background, places and tabs; the Menu key and Shift+F10; the
//! Properties, Open with, Compress and archive cards and their keys; the launch
//! flags. No task runs: answers the back end would give are fed as messages.

use std::path::PathBuf;
use std::sync::Arc;

use ewe::app::App;
use ewe::iced::keyboard::{Key, Modifiers, key::Named};
use ewe::iced::{Event, Point, Size, mouse};
use ewe::test::{self, Named as N};
use ewe::widget::MenuAt;
use ewe_files::app::Action;
use ewe_files::model::pane::{Msg as PaneMsg, Pane, PaneId};
use ewe_files::model::{Prefs, Row, View};
use ewe_files::view::dialogs::{self, Dialog, Msg as DMsg, Shared, open_with};
use ewe_files::view::menus::{self, MenuKind, Msg as MMsg};
use ewe_files::{Files, Message};
use ewe_files_core::places::Place;

const HOME: &str = "/home/me";

fn rows() -> Vec<Row> {
    let mut v = Vec::new();
    for d in ["Desktop", "Documents", "Downloads", "Music", "Pictures"] {
        v.push(Row::demo(
            &format!("{HOME}/{d}"),
            true,
            0,
            1_764_951_840_000,
        ));
    }
    for (name, size) in [
        ("archlinux-2026.11.iso", 1_468_006_400),
        ("budget.csv", 19),
        ("README.md", 66),
        ("Reports.zip", 376),
        ("sunset.png", 26_600),
    ] {
        v.push(Row::demo(
            &format!("{HOME}/{name}"),
            false,
            size,
            1_764_951_840_000,
        ));
    }
    v
}

fn places() -> Vec<Place> {
    let place =
        |id: &str, label: &str, path: String, group: &'static str, icon: &'static str| Place {
            id: id.into(),
            label: label.into(),
            path,
            group,
            icon,
            state: "ready",
            mount: None,
            sync: None,
        };
    vec![
        place("home", "Home", HOME.into(), "places", "house"),
        place(
            "documents",
            "Documents",
            format!("{HOME}/Documents"),
            "places",
            "file",
        ),
        place("trash", "Trash", "trash://".into(), "other", "trash-2"),
    ]
}

fn files_at(path: &str, rows: Vec<Row>) -> (Files, ewe::app::Core) {
    ewe_files::i18n();
    let core = test::core_sized::<Files>(Size::new(1280.0, 720.0));
    let prefs = Prefs {
        view: View::List,
        ..Prefs::default()
    };
    let pane = Pane::demo(PaneId(1), path, rows, &prefs);
    let app = Files::new(prefs, PathBuf::from(HOME))
        .with_window(
            core.window.expect("a main window"),
            pane,
            Size::new(1280.0, 720.0),
        )
        .with_places(places());
    (app, core)
}

fn files() -> (Files, ewe::app::Core) {
    files_at(HOME, rows())
}

fn index_of(app: &Files, name: &str) -> usize {
    app.panes[&PaneId(1)]
        .rows
        .iter()
        .position(|r| r.name == name)
        .expect("a fixture row")
}

fn select(app: &mut Files, name: &str) {
    let i = index_of(app, name);
    app.panes
        .get_mut(&PaneId(1))
        .unwrap()
        .selection
        .select_only(i);
}

/// Feed `msg` and whatever it leads to that is a plain message (no task runs).
fn send(app: &mut Files, core: &ewe::app::Core, msg: Message) {
    let _ = app.update(core, msg);
}

fn right_press(ui: &mut test::Ui<'_, Message>, at: Point) {
    ui.point_at(at.x, at.y);
    let _ = ui.simulate([
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
    ]);
}

#[test]
fn a_right_press_on_a_row_selects_it_and_opens_its_menu_at_the_pointer() {
    let pin = test::dark();
    let (mut app, core) = files();
    let msgs = {
        let mut ui = pin.app(&app, &core);
        let at = ui
            .raw()
            .find("budget.csv")
            .expect("the row")
            .bounds()
            .center();
        right_press(&mut ui, at);
        ui.messages()
    };
    let i = index_of(&app, "budget.csv");
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Menu(MMsg::RowPress(PaneId(1), j)) if *j == i)),
        "{msgs:?}"
    );
    send(&mut app, &core, Message::Menu(MMsg::RowPress(PaneId(1), i)));
    let open = app.menu.clone().expect("open");
    assert_eq!(open.kind, MenuKind::Entry(PaneId(1)));
    assert_eq!(open.at, MenuAt::Pointer);
    assert!(!open.keyboard);
    assert_eq!(
        app.panes[&PaneId(1)].selection.only(),
        Some(i),
        "the row is the selection"
    );

    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    for word in [
        "Open",
        "Quick look",
        "Open with…",
        "Compress…",
        "Cut",
        "Copy",
        "Rename",
        "Create link",
        "Copy path",
        "Move to Trash",
        "Delete forever",
        "Properties",
    ] {
        assert!(ui.has_text(word), "the entry menu has {word}");
    }
    assert!(!ui.has_text("Open in new tab"), "a file has no tab to open");
    ui.click_text("Compress…");
    let msgs = ui.messages();
    assert!(
        matches!(
            &msgs[..],
            [
                Message::Dialog(DMsg::Open(Dialog::Compress(_))),
                Message::Menu(MMsg::Close)
            ]
        ),
        "the item, then the close: {msgs:?}"
    );
}

#[test]
fn a_folder_offers_tabs_windows_and_a_terminal() {
    let (mut app, core) = files();
    let i = index_of(&app, "Documents");
    send(&mut app, &core, Message::Menu(MMsg::RowPress(PaneId(1), i)));
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    for word in [
        "Open in new tab",
        "Open in new window",
        "Paste into folder",
        "Open in Terminal",
    ] {
        assert!(ui.has_text(word), "{word}");
    }
    assert!(!ui.has_text("Open with…"), "a folder opens itself");
}

#[test]
fn a_right_press_on_the_background_clears_the_selection_and_opens_its_menu() {
    let pin = test::dark();
    let (mut app, core) = files();
    select(&mut app, "budget.csv");
    let msgs = {
        let mut ui = pin.app(&app, &core);
        right_press(&mut ui, Point::new(700.0, 640.0));
        ui.messages()
    };
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Menu(MMsg::BackgroundPress(PaneId(1))))),
        "{msgs:?}"
    );
    send(
        &mut app,
        &core,
        Message::Menu(MMsg::BackgroundPress(PaneId(1))),
    );
    assert!(app.panes[&PaneId(1)].selection.is_empty());
    assert_eq!(
        app.menu.as_ref().map(|m| m.kind.clone()),
        Some(MenuKind::Background(PaneId(1)))
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    for word in [
        "New folder",
        "New file",
        "Paste",
        "Select all",
        "Show hidden files",
        "View",
        "Open in Terminal",
        "Copy path",
        "Properties",
    ] {
        assert!(ui.has_text(word), "{word}");
    }
    // New file ▸ Empty file
    ui.click_text("New file");
    assert!(ui.has_text("Empty file"), "the submenu opened");
    ui.click_text("Empty file");
    let msgs = ui.messages();
    assert!(
        matches!(
            &msgs[..],
            [
                Message::Ops(ewe_files::view::ops::Msg::NewFile(PaneId(1), None)),
                Message::Menu(MMsg::Close)
            ]
        ),
        "{msgs:?}"
    );
}

#[test]
fn the_menu_key_and_shift_f10_open_the_selection_menu_under_its_row() {
    let (mut app, core) = files();
    select(&mut app, "budget.csv");
    for (key, mods) in [
        (Key::Named(Named::ContextMenu), Modifiers::empty()),
        (Key::Named(Named::F10), Modifiers::SHIFT),
    ] {
        app.menu = None;
        let msg = app
            .shortcuts()
            .dispatch(&key, mods, false)
            .cloned()
            .expect("a shortcut");
        assert!(matches!(msg, Message::Key(Action::Menu)), "{msg:?}");
        send(&mut app, &core, msg);
        let open = app.menu.clone().expect("open");
        assert_eq!(open.kind, MenuKind::Entry(PaneId(1)));
        assert_eq!(open.at, MenuAt::Widget(menus::cursor_id(PaneId(1))));
        assert!(open.keyboard, "the keyboard's menu focuses its first item");
    }
    // the keyboard walks it: Enter takes Open (the first item), then it closes
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    ui.press(N::Enter);
    let msgs = ui.messages();
    let i = index_of(&app, "budget.csv");
    assert!(
        matches!(
            &msgs[..],
            [Message::Pane(PaneId(1), PaneMsg::Activate(j)), Message::Menu(MMsg::Close)] if *j == i
        ),
        "{msgs:?}"
    );
    // nothing selected: the background's menu
    app.menu = None;
    app.panes.get_mut(&PaneId(1)).unwrap().selection.clear();
    send(&mut app, &core, Message::Key(Action::Menu));
    assert_eq!(
        app.menu.as_ref().map(|m| m.kind.clone()),
        Some(MenuKind::Background(PaneId(1)))
    );
}

#[test]
fn esc_closes_a_menu_without_clearing_the_selection() {
    let (mut app, core) = files();
    let i = index_of(&app, "budget.csv");
    send(&mut app, &core, Message::Menu(MMsg::RowPress(PaneId(1), i)));
    let msgs = {
        let pin = test::dark();
        let mut ui = pin.app(&app, &core);
        ui.press(N::Escape);
        ui.messages()
    };
    assert!(
        matches!(&msgs[..], [Message::Menu(MMsg::Close)]),
        "{msgs:?}"
    );
    send(&mut app, &core, msgs[0].clone());
    assert!(app.menu.is_none());
    // that press was the menu's: libewe's overlay spends it and the runtime
    // sends no `Key(Escape)` for it (shortcuts::spend), so the selection stays
    assert_eq!(app.panes[&PaneId(1)].selection.only(), Some(i));
    // the next Esc is the pane's: it clears the selection
    send(&mut app, &core, Message::Key(Action::Escape));
    assert_eq!(app.panes[&PaneId(1)].selection.only(), None);
}

#[test]
fn trash_rows_restore_or_go_for_good() {
    let (mut app, core) = files_at("trash://", rows());
    let i = index_of(&app, "budget.csv");
    send(&mut app, &core, Message::Menu(MMsg::RowPress(PaneId(1), i)));
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    for word in ["Restore", "Delete forever", "Properties"] {
        assert!(ui.has_text(word), "{word}");
    }
    assert!(!ui.has_text("Cut"), "nothing else");
}

#[test]
fn places_and_tabs_have_their_menus() {
    let pin = test::dark();
    let (mut app, core) = files();
    let w = core.window.unwrap();
    let msgs = {
        let mut ui = pin.app(&app, &core);
        let at = ui
            .raw()
            .find("Documents")
            .expect("the place")
            .bounds()
            .center();
        right_press(&mut ui, at);
        ui.messages()
    };
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Menu(MMsg::PlacePress(_, id)) if id == "documents")),
        "{msgs:?}"
    );
    send(
        &mut app,
        &core,
        Message::Menu(MMsg::PlacePress(w, "documents".into())),
    );
    {
        let pin = test::dark();
        let mut ui = pin.app(&app, &core);
        for word in ["Open in new tab", "Open in new window", "Properties"] {
            assert!(ui.has_text(word), "{word}");
        }
    }
    // the places are computed again while the menu is open (a mount came):
    // the menu is still the Documents row's, not whatever sits at its index now
    let mut reordered = places();
    reordered.reverse();
    send(&mut app, &core, Message::PlacesLoaded(reordered));
    assert!(
        matches!(&app.menu, Some(m) if m.kind == MenuKind::Place("documents".into())),
        "{:?}",
        app.menu
    );
    {
        let pin = test::dark();
        let mut ui = pin.app(&app, &core);
        assert!(ui.has_text("Open in new tab"));
        ui.click_text("Open in new tab");
        let msgs = ui.messages();
        assert!(
            msgs.iter().any(
                |m| matches!(m, Message::Menu(MMsg::OpenTab(_, p, _)) if p.ends_with("Documents"))
            ),
            "{msgs:?}"
        );
    }
    send(&mut app, &core, Message::Menu(MMsg::Close));
    let tab = app.win(w).unwrap().tabs[0].id;
    send(&mut app, &core, Message::Menu(MMsg::TabPress(w, tab)));
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    for word in [
        "Duplicate tab",
        "Split view",
        "Move to new window",
        "Close tab",
        "Close other tabs",
    ] {
        assert!(ui.has_text(word), "{word}");
    }
}

/// Two windows of the app: what is over one — a dialog, toasts — is drawn in
/// that one only, and the other keeps its keys (0.9.1 drew a folder's
/// Properties in every window at once).
#[test]
fn a_dialog_shows_over_the_window_it_was_opened_in_only() {
    let _pin = test::dark();
    let (mut app, mut core) = files();
    let size = Size::new(1280.0, 720.0);
    let first = core.window.expect("the main window");
    let second = ewe::iced::window::Id::unique();
    let pane = Pane::demo(PaneId(2), HOME, rows(), &app.prefs);
    app = app.with_window(second, pane, size);
    core.windows
        .push(ewe::app::Window::new(second, ewe::app::MAIN, size));
    let shows = |app: &Files, core: &ewe::app::Core, id, text: &str| {
        test::simulator_sized(size, ewe_files::view::window(app, core, id)).has_text(text)
    };
    // Alt+Enter in the second window: Properties of its folder, there only
    send(&mut app, &core, Message::WindowFocus(second, true));
    send(
        &mut app,
        &core,
        Message::Dialog(DMsg::PropertiesOf(PaneId(2))),
    );
    assert_eq!(app.dialog_window(), Some(second));
    assert!(shows(&app, &core, second, "Permissions"));
    assert!(
        !shows(&app, &core, first, "Permissions"),
        "the other window goes on without it"
    );
    // the keyboard goes to the first window: the dialog stays where it is,
    // and the first window's shortcuts work (a new tab there)
    send(&mut app, &core, Message::WindowFocus(first, true));
    assert_eq!(app.dialog_window(), Some(second));
    let tabs = app.windows[&first].tabs.len();
    send(&mut app, &core, Message::Key(Action::NewTab));
    assert_eq!(app.windows[&first].tabs.len(), tabs + 1);
    assert_eq!(app.windows[&second].tabs.len(), 1);
    // a toast is said in the window with the keyboard, not in both
    app.toasts.push(ewe::widget::toast("Copied 3 items"));
    assert!(shows(&app, &core, first, "Copied 3 items"));
    assert!(!shows(&app, &core, second, "Copied 3 items"));
    // the window it is over closes: it goes with it
    core.windows.retain(|w| w.id != second);
    let _ = app.window_closed(&core, ewe::app::Window::new(second, ewe::app::MAIN, size));
    assert!(app.dialog.is_none());
    assert_eq!(app.dialog_window(), None);
}

#[test]
fn alt_enter_shows_the_properties_of_the_selection() {
    let (mut app, core) = files();
    select(&mut app, "budget.csv");
    let msg = app
        .shortcuts()
        .dispatch(&Key::Named(Named::Enter), Modifiers::ALT, false)
        .cloned()
        .expect("Alt+Enter");
    send(&mut app, &core, msg);
    send(
        &mut app,
        &core,
        Message::Dialog(DMsg::PropertiesOf(PaneId(1))),
    );
    let Some(Dialog::Properties(p)) = &app.dialog else {
        panic!("properties: {:?}", app.dialog);
    };
    assert_eq!(p.paths, vec![PathBuf::from(format!("{HOME}/budget.csv"))]);
    // the back end's answers
    let stat = ewe_files_core::props::Stat {
        path: format!("{HOME}/budget.csv"),
        name: "budget.csv".into(),
        dir: false,
        link: None,
        size: 19,
        mode: 0o100644,
        uid: 1000,
        gid: 1000,
        owner: "me".into(),
        group: "me".into(),
        accessed: 1_764_951_840_000,
        modified: 1_764_951_840_000,
        changed: 1_764_951_840_000,
        links: 1,
        inode: 1,
        device: 1,
        mount: "/".into(),
        free: Some(14_800_000_000),
        total: Some(16_500_000_000),
        mine: true,
    };
    send(
        &mut app,
        &core,
        Message::Dialog(DMsg::Props(dialogs::props::Msg::Stat(Ok(Shared(
            Arc::new(stat),
        ))))),
    );
    send(
        &mut app,
        &core,
        Message::Dialog(DMsg::Props(dialogs::props::Msg::Mime(dialogs::Mime {
            content_type: "text/csv".into(),
            description: "CSV document".into(),
        }))),
    );
    {
        let pin = test::dark();
        let mut ui = pin.app(&app, &core);
        for word in [
            "budget.csv",
            "CSV document",
            "About",
            "Permissions",
            "Open with",
            "Size",
            "19 B",
            "Where",
            "Type",
            "Modified",
            "On",
            "Done",
        ] {
            assert!(ui.has_text(word), "{word}");
        }
        ui.click_text("Permissions");
        let msgs = ui.messages();
        assert!(
            matches!(
                &msgs[..],
                [Message::Dialog(DMsg::Props(dialogs::props::Msg::Section(
                    dialogs::props::Section::Permissions
                )))]
            ),
            "{msgs:?}"
        );
        send(&mut app, &core, msgs[0].clone());
    }
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    for word in [
        "Owner",
        "Group",
        "Others",
        "rw-r--r-- (644)",
        "Read and write",
        "Can run",
    ] {
        assert!(ui.has_text(word), "{word}");
    }
    // Esc closes the card
    ui.press(N::Escape);
    let msgs = ui.messages();
    assert!(
        matches!(&msgs[..], [Message::Dialog(DMsg::Close)]),
        "{msgs:?}"
    );
}

#[test]
fn open_with_moves_with_the_arrows_and_opens_with_enter() {
    let (mut app, core) = files();
    let paths = vec![PathBuf::from(format!("{HOME}/Reports.zip"))];
    send(
        &mut app,
        &core,
        Message::Dialog(DMsg::Open(Dialog::open_with(paths))),
    );
    let ow = |m| Message::Dialog(DMsg::OpenWith(m));
    send(
        &mut app,
        &core,
        ow(open_with::Msg::Mime(dialogs::Mime {
            content_type: "application/zip".into(),
            description: "Zip archive".into(),
        })),
    );
    let app_row = |id: &str, name: &str, default: bool| open_with::AppRow {
        id: id.into(),
        name: name.into(),
        default,
        icon: None,
    };
    send(
        &mut app,
        &core,
        ow(open_with::Msg::Apps(vec![
            app_row("engrampa.desktop", "Engrampa Archive Manager", true),
            app_row("ewe-files-app.desktop", "ewe Files", false),
        ])),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    for word in [
        "Open with",
        "Choose an app for “Reports.zip”.",
        "Engrampa Archive Manager",
        "Default",
        "ewe Files",
        "Other apps…",
        "Always use this app for Zip archive files",
        "Cancel",
        "Open",
    ] {
        assert!(ui.has_text(word), "{word}");
    }
    ui.press(N::ArrowDown);
    let msgs = ui.messages();
    let pick = msgs
        .iter()
        .find(|m| matches!(m, Message::Dialog(DMsg::OpenWith(open_with::Msg::Pick(_)))))
        .cloned()
        .unwrap_or_else(|| panic!("↓ picks: {msgs:?}"));
    send(&mut app, &core, pick);
    let Some(Dialog::OpenWith(state)) = &app.dialog else {
        panic!()
    };
    assert_eq!(state.chosen().map(|a| a.name.as_str()), Some("ewe Files"));
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    ui.press(N::Enter);
    let msgs = ui.messages();
    assert!(
        msgs.iter().any(|m| matches!(
            m,
            Message::Dialog(DMsg::OpenWith(
                open_with::Msg::Take(1) | open_with::Msg::Open
            ))
        )),
        "Enter opens: {msgs:?}"
    );
}

#[test]
fn compress_names_the_archive_and_enter_creates_it() {
    let (mut app, core) = files();
    let paths = vec![PathBuf::from(format!("{HOME}/budget.csv"))];
    send(
        &mut app,
        &core,
        Message::Dialog(DMsg::Open(Dialog::compress(paths, PaneId(1)))),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    for word in [
        "Compress",
        "1 item into one archive, next to them.",
        ".zip",
        ".tar.gz",
        "Opens everywhere.",
        "Create",
    ] {
        assert!(ui.has_text(word), "{word}");
    }
    assert!(!ui.has_text(".7z"), "no 7z without 7-Zip");
    let _ = ui.type_text("x");
    ui.press(N::Enter);
    let msgs = ui.messages();
    assert!(
        msgs.iter().any(|m| matches!(
            m,
            Message::Dialog(DMsg::Form(dialogs::forms::Msg::Name(n))) if n == "budget.csvx"
        )),
        "the field types: {msgs:?}"
    );
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Dialog(DMsg::Form(dialogs::forms::Msg::Create)))),
        "Enter creates: {msgs:?}"
    );
}

#[test]
fn an_archive_lists_its_files_and_enter_extracts_it_here() {
    let (mut app, core) = files();
    let path = PathBuf::from(format!("{HOME}/Reports.zip"));
    send(&mut app, &core, Message::OpenFile(path.clone()));
    assert!(
        matches!(&app.dialog, Some(Dialog::Archive(_))),
        "an archive opens its card"
    );
    let listing = ewe_files_core::archive::ArchiveListing {
        path: path.to_string_lossy().into_owned(),
        count: 2,
        size: 6,
        entries: vec![
            ewe_files_core::archive::ArchiveEntry {
                name: "report-1.txt".into(),
                dir: false,
                size: 3,
            },
            ewe_files_core::archive::ArchiveEntry {
                name: "report-2.txt".into(),
                dir: false,
                size: 3,
            },
        ],
        truncated: false,
        root: None,
    };
    send(
        &mut app,
        &core,
        Message::Dialog(DMsg::Form(dialogs::forms::Msg::Listed(
            path.clone(),
            Ok(Shared(Arc::new(listing))),
        ))),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    for word in [
        "Reports.zip",
        "2 files · 6 B unpacked",
        "report-1.txt",
        "report-2.txt",
        "Extract here makes a folder named after the archive.",
        "Open with…",
        "Extract to…",
        "Extract here",
    ] {
        assert!(ui.has_text(word), "{word}");
    }
    ui.press(N::Enter);
    let msgs = ui.messages();
    assert!(
        msgs.iter().any(|m| matches!(m, Message::Dialog(DMsg::Form(dialogs::forms::Msg::ExtractHere(p, PaneId(1)))) if *p == path)),
        "{msgs:?}"
    );
}

#[test]
fn launch_flags_open_their_dialogs() {
    let (mut app, core) = files();
    let args = ewe::app::Args::parse(
        vec![
            "--properties".to_string(),
            format!("--select={HOME}/budget.csv"),
        ],
        PathBuf::from(HOME),
    );
    let launch = ewe_files::services::launch::Launch::parse(&args, &PathBuf::from(HOME), |_| false);
    let _ = dialogs::launch(&mut app, &core, &launch);
    assert!(
        matches!(&app.dialog, Some(Dialog::Properties(p)) if p.paths == vec![PathBuf::from(format!("{HOME}/budget.csv"))]),
        "{:?}",
        app.dialog
    );
    let args = ewe::app::Args::parse(
        vec![format!("--open-with={HOME}/README.md")],
        PathBuf::from(HOME),
    );
    let launch = ewe_files::services::launch::Launch::parse(&args, &PathBuf::from(HOME), |_| false);
    let _ = dialogs::launch(&mut app, &core, &launch);
    assert!(
        matches!(&app.dialog, Some(Dialog::OpenWith(_))),
        "{:?}",
        app.dialog
    );
}
