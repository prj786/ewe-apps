//! The look area under `ewe::test`: quick look's keys (Space, ← →, Home, End,
//! Esc), the search bar's field and the pane's results, the preview pane's
//! details. No task runs: answers that would come from workers are handed to
//! `update` by the test.

use std::path::PathBuf;

use ewe::app::App;
use ewe::iced::keyboard::{Key, Modifiers, key::Named};
use ewe::iced::{Size, window};
use ewe::test::{self, Named as N};
use ewe_files::app::Action;
use ewe_files::model::pane::{Mode, Pane, PaneId};
use ewe_files::model::{Prefs, Row, View};
use ewe_files::services::events::Event;
use ewe_files::view::look::{self, Msg, Shared};
use ewe_files::{Files, Message};

const HOME: &str = "/home/me";

fn rows() -> Vec<Row> {
    let mut v = Vec::new();
    for d in ["Documents", "Music"] {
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
        ("report-q3.txt", 23),
        ("Reports.zip", 376),
        ("sunset.png", 26_600),
    ] {
        v.push(Row::demo(
            &format!("{HOME}/{name}"),
            false,
            size,
            1_764_491_520_000,
        ));
    }
    v
}

fn files(view: View) -> (Files, ewe::app::Core) {
    ewe_files::i18n();
    let core = test::core_sized::<Files>(Size::new(1280.0, 720.0));
    let prefs = Prefs {
        view,
        ..Prefs::default()
    };
    let pane = Pane::demo(PaneId(1), HOME, rows(), &prefs);
    let app = Files::new(prefs, PathBuf::from(HOME)).with_window(
        core.window.expect("a main window"),
        pane,
        Size::new(1280.0, 720.0),
    );
    (app, core)
}

fn win(core: &ewe::app::Core) -> window::Id {
    core.window.expect("a main window")
}

fn dispatch(app: &Files, key: &Key, modifiers: Modifiers) -> Option<Message> {
    app.shortcuts().dispatch(key, modifiers, false).cloned()
}

fn select(app: &mut Files, name: &str) {
    let pane = app.panes.get_mut(&PaneId(1)).unwrap();
    let i = pane.rows.iter().position(|r| r.name == name).unwrap();
    pane.selection.select_only(i);
}

fn looking_at(app: &Files, core: &ewe::app::Core) -> Option<String> {
    look::looking_at(app, win(core)).map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
}

/// The look messages a key press over the window sends.
fn press(
    app: &Files,
    core: &ewe::app::Core,
    key: impl Into<ewe::iced::keyboard::Key>,
) -> Vec<Message> {
    let mut ui = test::dark().app(app, core);
    ui.press(key);
    ui.messages()
}

#[test]
fn space_opens_quick_look_on_the_selected_file() {
    let (mut app, core) = files(View::List);
    select(&mut app, "README.md");
    let space =
        dispatch(&app, &Key::Named(Named::Space), Modifiers::empty()).expect("Space is mapped");
    assert!(matches!(space, Message::Key(Action::QuickLook)));
    let _ = app.update(&core, space);
    assert!(app.look.viewing(win(&core)));
    assert_eq!(looking_at(&app, &core).as_deref(), Some("README.md"));
    let mut ui = test::dark().app(&app, &core);
    // budget.csv, README.md, report-q3.txt, sunset.png: the viewable four
    assert!(ui.has_text("README.md"));
    assert!(ui.has_text("2 of 4 · 66 B"));
}

#[test]
fn arrows_home_and_end_step_through_the_folder_and_follow_in_the_pane() {
    let (mut app, core) = files(View::List);
    select(&mut app, "README.md");
    let _ = app.update(&core, Message::Look(Msg::QuickLook(PaneId(1))));
    let w = win(&core);

    let msgs = press(&app, &core, N::ArrowRight);
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Look(Msg::Step(id, 1)) if *id == w)),
        "→ steps: {msgs:?}"
    );
    assert!(
        !msgs.iter().any(|m| matches!(
            m,
            Message::Pane(..) | Message::Key(..) | Message::TypeAhead(..)
        )),
        "the keys stay with the look: {msgs:?}"
    );
    for m in msgs {
        let _ = app.update(&core, m);
    }
    assert_eq!(looking_at(&app, &core).as_deref(), Some("report-q3.txt"));
    let selected: Vec<String> = app.panes[&PaneId(1)]
        .selected()
        .iter()
        .map(|r| r.name.clone())
        .collect();
    assert_eq!(selected, ["report-q3.txt"], "the pane's selection follows");

    for (key, name) in [
        (Key::Named(Named::ArrowLeft), "README.md"),
        (Key::Named(Named::ArrowUp), "budget.csv"),
        (Key::Named(Named::ArrowUp), "sunset.png"), // it wraps
        (Key::Named(Named::Home), "budget.csv"),
        (Key::Named(Named::End), "sunset.png"),
        (Key::Named(Named::ArrowDown), "budget.csv"),
    ] {
        for m in press(&app, &core, key.clone()) {
            let _ = app.update(&core, m);
        }
        assert_eq!(
            looking_at(&app, &core).as_deref(),
            Some(name),
            "after {key:?}"
        );
    }
}

#[test]
fn esc_and_space_close_and_the_window_keys_rest_while_it_is_open() {
    let (mut app, core) = files(View::List);
    select(&mut app, "sunset.png");
    let _ = app.update(&core, Message::Look(Msg::QuickLook(PaneId(1))));
    // F3 (a global key) does nothing behind the look (`onKey` returned)
    let _ = app.update(&core, Message::Key(Action::Split));
    assert!(!app.windows[&win(&core)].tab().is_split());
    let letters = {
        let mut ui = test::dark().app(&app, &core);
        ui.type_text("a");
        ui.messages()
    };
    assert!(
        !letters.iter().any(|m| matches!(m, Message::TypeAhead(..))),
        "a letter does not type into the filter behind the look"
    );

    let msgs = press(&app, &core, N::Escape);
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Look(Msg::Close(_))))
    );
    for m in msgs {
        let _ = app.update(&core, m);
    }
    assert!(!app.look.viewing(win(&core)));

    let _ = app.update(&core, Message::Look(Msg::QuickLook(PaneId(1))));
    let msgs = press(&app, &core, N::Space);
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Look(Msg::Close(_))))
    );
}

#[test]
fn folders_and_files_it_cannot_show_open_no_look() {
    let (mut app, core) = files(View::List);
    select(&mut app, "Documents");
    let _ = app.update(&core, Message::Look(Msg::QuickLook(PaneId(1))));
    assert!(!app.look.viewing(win(&core)), "a folder: nothing");
    select(&mut app, "archlinux-2026.11.iso");
    let _ = app.update(&core, Message::Look(Msg::QuickLook(PaneId(1))));
    assert!(
        !app.look.viewing(win(&core)),
        "a disk image opens in its app instead"
    );
}

#[test]
fn a_text_file_shows_its_lines_and_markdown_switches_to_its_source() {
    let (mut app, core) = files(View::List);
    let dir = tempfile::tempdir().unwrap();
    let md = dir.path().join("README.md");
    std::fs::write(
        &md,
        "# Project notes\n\nA small **README** for the fixture.\n",
    )
    .unwrap();
    select(&mut app, "README.md");
    let _ = app.update(&core, Message::Look(Msg::QuickLook(PaneId(1))));
    let seq = app.look.viewers[&win(&core)].seq;
    let text = look::viewer::read_text(&md).unwrap();
    let _ = app.update(
        &core,
        Message::Look(Msg::Text(win(&core), seq, Ok(Shared::new(text)))),
    );
    let mut ui = test::dark().app(&app, &core);
    // the sheet's own words (rich text and the code view are drawn, not
    // `text` widgets the simulator reads): the Preview / Source switch
    assert!(ui.has_text("Preview"));
    ui.click_text("Source");
    let msgs = ui.messages();
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Look(Msg::MarkdownSource(_, true))))
    );
    for m in msgs {
        let _ = app.update(&core, m);
    }
    assert!(app.look.viewers[&win(&core)].md_source);
    // an answer for a file the look has left is dropped
    let _ = app.update(&core, Message::Look(Msg::Step(win(&core), 1)));
    let stale = look::viewer::read_text(&md).unwrap();
    let _ = app.update(
        &core,
        Message::Look(Msg::Text(win(&core), seq, Ok(Shared::new(stale)))),
    );
    assert!(matches!(
        app.look.viewers[&win(&core)].content,
        look::viewer::Content::Loading
    ));
}

#[test]
fn ctrl_shift_f_opens_the_bar_and_enter_searches_from_the_folder() {
    let (mut app, core) = files(View::List);
    let w = win(&core);
    let key = dispatch(
        &app,
        &Key::Character("f".into()),
        Modifiers::CTRL | Modifiers::SHIFT,
    )
    .expect("Ctrl+Shift+F is mapped");
    let _ = app.update(&core, key.clone());
    assert!(app.look.search_shown(w));
    // pressed again it stays open (only the header's button closes it)
    let _ = app.update(&core, key);
    assert!(app.look.search_shown(w));

    let mut ui = test::dark().app(&app, &core);
    assert!(ui.has_text("Search"));
    assert!(ui.has_text("Anything"));
    assert!(ui.has_text("Hidden files too"));
    ui.click_id(look::search::field_id(w));
    ui.type_text("report");
    ui.press(N::Enter);
    let msgs = ui.messages();
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Look(Msg::SearchSubmit(_))))
    );
    for m in msgs {
        let _ = app.update(&core, m);
    }
    let pane = &app.panes[&PaneId(1)];
    assert_eq!(pane.mode(), Mode::Search);
    let run = pane.searching().unwrap();
    assert_eq!(run.query.text, "report");
    assert_eq!(app.windows[&w].tab().title, "Search: report");

    let mut ui = test::dark().app(&app, &core);
    assert!(ui.has_text("Searching…"));
    assert!(ui.has_text("In Home and its folders: “report”"));
    assert!(ui.has_text("Back to the folder"));
    assert!(ui.has_text("Narrow down"));
    drop(ui);

    // the back end's batch lands in the pane: a Where column, the count
    let seq = run.seq;
    let _ = look::on_event(
        &mut app,
        &Event {
            name: "search-results".into(),
            payload: serde_json::json!({
                "id": 1, "window": format!("search/1/{seq}"), "done": true,
                "items": [{"name": "report-annual.txt", "path": format!("{HOME}/Documents/report-annual.txt"),
                           "kind": "file", "dir": false, "size": 2, "mtime": 1, "hidden": false,
                           "target": null, "mode": 420}]
            }),
        },
    );
    let mut ui = test::dark().app(&app, &core);
    assert!(ui.has_text("report-annual.txt"));
    assert!(ui.has_text("Where"));
    assert!(ui.has_text("~/Documents"));
    assert!(ui.has_text("1 result for “report”"));
}

#[test]
fn esc_in_the_field_closes_the_bar_and_the_folder_comes_back() {
    let (mut app, core) = files(View::List);
    let w = win(&core);
    let _ = app.update(&core, Message::Look(Msg::OpenSearch(w)));
    let _ = app.update(&core, Message::Look(Msg::SearchInput(w, "zip".into())));
    let _ = app.update(&core, Message::Look(Msg::SearchSubmit(w)));
    assert_eq!(app.panes[&PaneId(1)].mode(), Mode::Search);
    let mut ui = test::dark().app(&app, &core);
    ui.click_id(look::search::field_id(w));
    ui.press(N::Escape);
    let msgs = ui.messages();
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Look(Msg::SearchClose(_)))),
        "{msgs:?}"
    );
    for m in msgs {
        let _ = app.update(&core, m);
    }
    assert!(!app.look.search_shown(w));
    assert_eq!(app.panes[&PaneId(1)].mode(), Mode::Folder);
    assert_eq!(app.panes[&PaneId(1)].rows.len(), rows().len());
    assert_eq!(app.windows[&w].tab().title, "Home");
}

#[test]
fn the_preview_pane_names_the_file_and_its_details() {
    let (mut app, core) = files(View::List);
    let _ = app.update(&core, Message::Key(Action::Preview));
    select(&mut app, "budget.csv");
    let mut ui = test::dark().app(&app, &core);
    for word in [
        "budget.csv",
        "Type",
        "Text",
        "Size",
        "19 B",
        "Modified",
        "Open",
    ] {
        assert!(ui.has_text(word), "missing {word}");
    }
    ui.click_text("Open");
    let msgs = ui.messages();
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::OpenFile(p) if p.ends_with("budget.csv"))),
        "{msgs:?}"
    );
    // GIO's words replace the kind's once they land
    let row = app.panes[&PaneId(1)].only_selected().cloned().unwrap();
    let _ = app.update(
        &core,
        Message::Look(Msg::Peeked(Shared::new(look::peek::Peek {
            key: look::peek::Key::of(&row),
            stage: look::peek::Stage::Text("name,value".into()),
            mime: Some("CSV document".into()),
        }))),
    );
    let mut ui = test::dark().app(&app, &core);
    assert!(ui.has_text("CSV document"));
    assert!(ui.has_text("name,value"));
}
