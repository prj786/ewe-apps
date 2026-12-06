//! ewe Files under `ewe::test`: the window with a listed folder, clicks and keys,
//! and what `update` does. No task runs, so nothing is read or written anywhere.

use std::path::PathBuf;

use ewe::app::App;
use ewe::iced::keyboard::{Key, Modifiers, key::Named};
use ewe::iced::{Size, window};
use ewe::test::{self, Named as N};
use ewe_files::app::{Action, Tab, WinMsg};
use ewe_files::model::pane::{Msg as PaneMsg, Pane, PaneId};
use ewe_files::model::{Prefs, Row, View};
use ewe_files::{Files, Message};
use ewe_files_core::places::Place;

const HOME: &str = "/home/me";

fn rows() -> Vec<Row> {
    let mut v = Vec::new();
    for d in [
        "Desktop",
        "Documents",
        "Downloads",
        "Music",
        "Pictures",
        "Projects",
        "Public",
        "Templates",
        "Videos",
    ] {
        v.push(Row::demo(
            &format!("{HOME}/{d}"),
            true,
            0,
            1_764_951_840_000,
        ));
    }
    v.push(Row::demo(
        &format!("{HOME}/archlinux-2026.11.iso"),
        false,
        1_468_006_400,
        1_764_951_840_000,
    ));
    v.push(Row::demo(
        &format!("{HOME}/budget.csv"),
        false,
        19,
        1_764_951_840_000,
    ));
    v.push(Row::demo(
        &format!("{HOME}/README.md"),
        false,
        66,
        1_764_491_520_000,
    ));
    v.push(Row::demo(
        &format!("{HOME}/report-q3.txt"),
        false,
        23,
        1_764_951_840_000,
    ));
    v.push(Row::demo(
        &format!("{HOME}/Reports.zip"),
        false,
        376,
        1_764_951_840_000,
    ));
    v.push(Row::demo(
        &format!("{HOME}/sunset.png"),
        false,
        26_600,
        1_764_491_520_000,
    ));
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

/// The app with the fixture home listed in one tab, in a 1280 × 720 window.
fn files(view: View) -> (Files, ewe::app::Core) {
    ewe_files::i18n();
    let core = test::core_sized::<Files>(Size::new(1280.0, 720.0));
    let prefs = Prefs {
        view,
        ..Prefs::default()
    };
    let pane = Pane::demo(PaneId(1), HOME, rows(), &prefs);
    let app = Files::new(prefs, PathBuf::from(HOME))
        .with_window(
            core.window.expect("a main window"),
            pane,
            Size::new(1280.0, 720.0),
        )
        .with_places(places());
    (app, core)
}

fn win(core: &ewe::app::Core) -> window::Id {
    core.window.expect("a main window")
}

fn dispatch(app: &Files, keys: &Key, modifiers: Modifiers) -> Option<Message> {
    app.shortcuts().dispatch(keys, modifiers, false).cloned()
}

#[test]
fn the_window_shows_places_tabs_and_the_folder() {
    let pin = test::dark();
    let (app, core) = files(View::List);
    let mut ui = pin.app(&app, &core);
    for word in [
        "Places",
        "Home",
        "Documents",
        "Trash",
        "Name",
        "Modified",
        "Size",
        "Type",
        "sunset.png",
        "Disk image",
        "1.5 GB",
    ] {
        assert!(ui.has_text(word), "missing {word}");
    }
    assert!(ui.has_text("9 folders, 6 files · 14.8 GB free"));
}

#[test]
fn a_click_on_a_place_opens_it() {
    let pin = test::dark();
    let (app, core) = files(View::List);
    let mut ui = pin.app(&app, &core);
    ui.click_text("Documents");
    let messages = ui.messages();
    assert!(
        matches!(
            &messages[..],
            [Message::Places(_, ewe_files::app::PlacesMsg::Open(id))] if id == "documents"
        ),
        "{messages:?}"
    );
}

#[test]
fn clicking_a_column_header_sorts_by_it() {
    let pin = test::dark();
    let (mut app, core) = files(View::List);
    let mut ui = pin.app(&app, &core);
    ui.click_text("Size");
    let messages = ui.messages();
    assert!(
        matches!(
            &messages[..],
            [Message::Pane(
                PaneId(1),
                PaneMsg::SortColumn(ewe_files::model::Sort::Size)
            )]
        ),
        "{messages:?}"
    );
    let _ = app.update(&core, messages[0].clone());
    let pane = &app.panes[&PaneId(1)];
    assert_eq!(
        pane.rows[9].name, "budget.csv",
        "the smallest file first after the folders"
    );
    let _ = app.update(
        &core,
        Message::Pane(PaneId(1), PaneMsg::SortColumn(ewe_files::model::Sort::Size)),
    );
    assert_eq!(
        app.panes[&PaneId(1)].rows[9].name,
        "archlinux-2026.11.iso",
        "a second click flips the order"
    );
}

#[test]
fn arrows_from_outside_the_list_move_the_selection() {
    let (mut app, core) = files(View::List);
    let down =
        dispatch(&app, &Key::Named(Named::ArrowDown), Modifiers::empty()).expect("Down is mapped");
    let _ = app.update(&core, down.clone());
    assert_eq!(app.panes[&PaneId(1)].selected()[0].name, "Desktop");
    let _ = app.update(&core, down);
    assert_eq!(app.panes[&PaneId(1)].selected()[0].name, "Documents");
    let shift_down = dispatch(&app, &Key::Named(Named::ArrowDown), Modifiers::SHIFT)
        .expect("Shift+Down is mapped");
    let _ = app.update(&core, shift_down);
    let names: Vec<&str> = app.panes[&PaneId(1)]
        .selected()
        .iter()
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(
        names,
        ["Documents", "Downloads"],
        "Shift extends from the anchor"
    );
    let all =
        dispatch(&app, &Key::Character("a".into()), Modifiers::CTRL).expect("Ctrl+A is mapped");
    let _ = app.update(&core, all);
    assert_eq!(app.panes[&PaneId(1)].selection.len(), 15);
    let esc =
        dispatch(&app, &Key::Named(Named::Escape), Modifiers::empty()).expect("Esc is mapped");
    let _ = app.update(&core, esc);
    assert!(app.panes[&PaneId(1)].selection.is_empty());
}

#[test]
fn enter_on_a_folder_goes_into_it_and_backspace_comes_back() {
    let (mut app, core) = files(View::Grid);
    let _ = app.update(
        &core,
        Message::Pane(
            PaneId(1),
            PaneMsg::Pick(ewe::selection::Pick::Move(1, Modifiers::empty())),
        ),
    );
    let enter =
        dispatch(&app, &Key::Named(Named::Enter), Modifiers::empty()).expect("Enter is mapped");
    let _ = app.update(&core, enter);
    assert_eq!(
        app.panes[&PaneId(1)].path,
        PathBuf::from(format!("{HOME}/Documents"))
    );
    assert_eq!(app.win(win(&core)).unwrap().tab().title, "Documents");
    let back = dispatch(&app, &Key::Named(Named::Backspace), Modifiers::empty())
        .expect("Backspace is mapped");
    let _ = app.update(&core, back);
    assert_eq!(app.panes[&PaneId(1)].path, PathBuf::from(HOME));
    let up = dispatch(&app, &Key::Named(Named::ArrowUp), Modifiers::ALT).expect("Alt+Up is mapped");
    let _ = app.update(&core, up);
    assert_eq!(app.panes[&PaneId(1)].path, PathBuf::from("/home"));
}

#[test]
fn tabs_open_close_and_cycle_with_the_keys() {
    let (mut app, core) = files(View::List);
    let id = win(&core);
    let new_tab =
        dispatch(&app, &Key::Character("t".into()), Modifiers::CTRL).expect("Ctrl+T is mapped");
    let _ = app.update(&core, new_tab.clone());
    let _ = app.update(&core, new_tab);
    let w = app.win(id).unwrap();
    assert_eq!(w.tabs.len(), 3);
    assert_eq!(w.active, w.tabs[2].id, "the new tab is the open one");
    let next =
        dispatch(&app, &Key::Named(Named::Tab), Modifiers::CTRL).expect("Ctrl+Tab is mapped");
    let _ = app.update(&core, next);
    assert_eq!(
        app.win(id).unwrap().active,
        app.win(id).unwrap().tabs[0].id,
        "it wraps around"
    );
    let prev = dispatch(
        &app,
        &Key::Named(Named::Tab),
        Modifiers::CTRL | Modifiers::SHIFT,
    )
    .expect("Ctrl+Shift+Tab");
    let _ = app.update(&core, prev);
    assert_eq!(app.win(id).unwrap().active, app.win(id).unwrap().tabs[2].id);
    let close =
        dispatch(&app, &Key::Character("w".into()), Modifiers::CTRL).expect("Ctrl+W is mapped");
    let _ = app.update(&core, close);
    let w = app.win(id).unwrap();
    assert_eq!(w.tabs.len(), 2);
    assert_eq!(w.active, w.tabs[1].id, "the neighbour takes over");
    let first: Tab = w.tabs[0].clone();
    let _ = app.update(&core, Message::Win(id, WinMsg::SelectTab(first.id)));
    assert_eq!(app.win(id).unwrap().active, first.id);
}

#[test]
fn ctrl_1_and_2_switch_the_view_and_remember_it_for_the_folder() {
    let (mut app, core) = files(View::Grid);
    let list =
        dispatch(&app, &Key::Character("2".into()), Modifiers::CTRL).expect("Ctrl+2 is mapped");
    let _ = app.update(&core, list);
    assert_eq!(app.prefs.view_for(HOME).view, View::List);
    let grid =
        dispatch(&app, &Key::Character("1".into()), Modifiers::CTRL).expect("Ctrl+1 is mapped");
    let _ = app.update(&core, grid);
    assert_eq!(app.prefs.view_for(HOME).view, View::Grid);
    let zoom =
        dispatch(&app, &Key::Character("=".into()), Modifiers::CTRL).expect("Ctrl+= is mapped");
    let _ = app.update(&core, zoom);
    assert_eq!(app.prefs.view_for(HOME).zoom, 112);
}

#[test]
fn f3_splits_and_the_other_pane_is_the_active_one() {
    let (mut app, core) = files(View::List);
    let id = win(&core);
    let split = dispatch(&app, &Key::Named(Named::F3), Modifiers::empty()).expect("F3 is mapped");
    let _ = app.update(&core, split.clone());
    let w = app.win(id).unwrap();
    assert!(w.tab().is_split());
    assert_eq!(w.tab().active, 1);
    let _ = app.update(&core, Message::Win(id, WinMsg::ActivatePane(PaneId(1))));
    assert_eq!(app.win(id).unwrap().tab().active, 0);
    let _ = app.update(&core, split);
    let w = app.win(id).unwrap();
    assert!(!w.tab().is_split());
    assert_eq!(w.tab().panes, vec![PaneId(1)], "the active pane stays");
    assert_eq!(app.panes.len(), 1, "the other pane is gone");
}

#[test]
fn f9_shows_the_preview_with_its_empty_state() {
    let pin = test::dark();
    let (mut app, core) = files(View::List);
    let preview = dispatch(&app, &Key::Named(Named::F9), Modifiers::empty()).expect("F9 is mapped");
    let _ = app.update(&core, preview);
    assert!(app.prefs.preview);
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Nothing selected"));
    assert!(ui.has_text("Select one file to see it here."));
    assert!(!ui.has_text("Type"), "a 900px pane drops the Type column");
}

#[test]
fn a_compact_window_folds_places_into_a_drawer() {
    let pin = test::dark();
    ewe_files::i18n();
    let core = test::core_sized::<Files>(Size::new(700.0, 600.0));
    let id = win(&core);
    let prefs = Prefs::default();
    let pane = Pane::demo(PaneId(1), HOME, rows(), &prefs);
    let mut app = Files::new(prefs, PathBuf::from(HOME))
        .with_window(id, pane, Size::new(700.0, 600.0))
        .with_places(places());
    let mut ui = pin.app(&app, &core);
    assert!(!ui.has_text("Places"), "no places column under 760px");
    assert!(!ui.has_text("Modified"), "a 700px pane drops Modified");
    drop(ui);
    let _ = app.update(&core, Message::Win(id, WinMsg::TogglePlaces));
    assert!(app.win(id).unwrap().places_drawer);
    assert!(app.prefs.places, "the saved pref is untouched");
    let mut ui = test::dark().app(&app, &core);
    assert!(ui.has_text("Places"));
    drop(ui);
    let esc =
        dispatch(&app, &Key::Named(Named::Escape), Modifiers::empty()).expect("Esc is mapped");
    let _ = app.update(&core, esc);
    assert!(!app.win(id).unwrap().places_drawer);
}

#[test]
fn type_ahead_filters_and_esc_clears() {
    let (mut app, core) = files(View::List);
    let id = win(&core);
    let _ = app.update(&core, Message::TypeAhead(id, "re".into()));
    let pane = &app.panes[&PaneId(1)];
    assert_eq!(pane.filter, "re");
    let names: Vec<&str> = pane.rows.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(
        names,
        ["Pictures", "README.md", "report-q3.txt", "Reports.zip"]
    );
    let _ = app.update(&core, Message::Key(Action::Escape));
    assert_eq!(app.panes[&PaneId(1)].rows.len(), 15);
}

#[test]
fn the_filter_field_and_the_path_field_send_their_messages() {
    let pin = test::dark();
    let (app, core) = files(View::List);
    let mut ui = pin.app(&app, &core);
    ui.click_id(app.panes[&PaneId(1)].filter_id());
    ui.type_text("x");
    ui.press(N::Enter);
    let messages = ui.messages();
    assert!(
        matches!(messages.first(), Some(Message::Pane(PaneId(1), PaneMsg::Filter(t))) if t == "x"),
        "{messages:?}"
    );
    assert!(
        matches!(
            messages.last(),
            Some(Message::Pane(PaneId(1), PaneMsg::FilterSubmit))
        ),
        "{messages:?}"
    );
}

#[test]
fn georgian_reads_georgian() {
    let pin = test::dark();
    test::language("ka");
    let (app, core) = files(View::List);
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("სახელი"));
    test::language("en");
}

#[test]
fn a_file_row_dragged_onto_a_folder_row_drops_into_it() {
    use ewe::iced::{Event, Point, mouse};
    let pin = test::dark();
    let (app, core) = files(View::List);
    let mut ui = pin.app(&app, &core);
    // the list at 1280×720: budget.csv is the 11th row, Documents the 2nd
    // (rows are control-lg tall under the header); the press lands on a row,
    // the move goes past the drag threshold, the release on the folder
    let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
    let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
    let mut go = |x: f32, y: f32, event: Option<Event>| {
        // the simulator's cursor moves with point_at; the event is what widgets see
        ui.point_at(x, y);
        ui.simulate(
            event
                .into_iter()
                .chain([Event::Mouse(mouse::Event::CursorMoved {
                    position: Point::new(x, y),
                })]),
        );
    };
    go(300.0, 467.0, None);
    go(300.0, 467.0, Some(press));
    go(300.0, 455.0, None);
    go(300.0, 300.0, None);
    go(300.0, 179.0, None);
    ui.simulate([release]);
    let messages = ui.messages();
    let drop = messages.iter().find_map(|m| match m {
        Message::Dnd(ewe_files::view::dnd::Msg::Drop { paths, dest, copy }) => {
            Some((paths.clone(), dest.clone(), *copy))
        }
        _ => None,
    });
    assert_eq!(
        drop,
        Some((
            vec![PathBuf::from(format!("{HOME}/budget.csv"))],
            Some(PathBuf::from(format!("{HOME}/Documents"))),
            false
        )),
        "{messages:?}"
    );
}
