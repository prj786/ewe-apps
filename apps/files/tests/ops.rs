//! The operations area under `ewe::test`: the keys of the contract (F2, Del,
//! Shift+Del, Ctrl+X/C/V, Ctrl+Z, Ctrl+Shift+N), the queue's events as the back
//! end sends them, the panel, the clash card, the Trash view. No task runs:
//! what a task would answer is sent by hand, in the order (or out of the order)
//! the runtime may deliver it.

use std::path::PathBuf;

use ewe::app::App;
use ewe::iced::keyboard::{Key, Modifiers, key::Named};
use ewe::iced::{Size, window};
use ewe::test;
use ewe_files::app::Action;
use ewe_files::model::pane::{Pane, PaneId, TRASH};
use ewe_files::model::{Prefs, Row, View};
use ewe_files::services::clipboard::FilesClip;
use ewe_files::view::dialogs::Dialog;
use ewe_files::view::ops::{BatchEdit, Msg as Ops, OpsDialog};
use ewe_files::{Files, Message};
use ewe_files_core::places::Place;

const HOME: &str = "/home/me";

fn rows() -> Vec<Row> {
    let mut v: Vec<Row> = ["Desktop", "Documents", "Downloads"]
        .iter()
        .map(|d| Row::demo(&format!("{HOME}/{d}"), true, 0, 1_764_951_840_000))
        .collect();
    for (name, size) in [
        ("budget.csv", 19),
        ("README.md", 66),
        ("report-q3.txt", 23),
        ("Reports.zip", 376),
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

fn place(id: &str, label: &str, path: &str, group: &'static str) -> Place {
    Place {
        id: id.into(),
        label: label.into(),
        path: path.into(),
        group,
        icon: "folder",
        state: "ready",
        mount: None,
        sync: None,
    }
}

fn places() -> Vec<Place> {
    vec![
        place("home", "Home", HOME, "places"),
        place("applications", "Applications", "/Applications", "places"),
        place("trash", "Trash", TRASH, "other"),
    ]
}

fn app_at(path: &str, rows: Vec<Row>, view: View) -> (Files, ewe::app::Core) {
    ewe_files::i18n();
    let core = test::core_sized::<Files>(Size::new(1280.0, 720.0));
    let prefs = Prefs {
        view,
        ..Prefs::default()
    };
    let pane = Pane::demo(PaneId(1), path, rows, &prefs);
    let app = Files::new(prefs, PathBuf::from(HOME))
        .with_window(
            core.window.expect("a window"),
            pane,
            Size::new(1280.0, 720.0),
        )
        .with_places(places());
    (app, core)
}

fn files() -> (Files, ewe::app::Core) {
    app_at(HOME, rows(), View::List)
}

fn win(core: &ewe::app::Core) -> window::Id {
    core.window.expect("a window")
}

fn key(app: &Files, k: Key, m: Modifiers) -> Message {
    app.shortcuts()
        .dispatch(&k, m, false)
        .cloned()
        .unwrap_or_else(|| panic!("{k:?} {m:?} is mapped"))
}

fn ch(c: &str) -> Key {
    Key::Character(c.into())
}

fn select(app: &mut Files, core: &ewe::app::Core, names: &[&str]) {
    let paths: Vec<PathBuf> = names
        .iter()
        .map(|n| PathBuf::from(format!("{HOME}/{n}")))
        .collect();
    let _ = core;
    let p = app.panes.get_mut(&PaneId(1)).unwrap();
    let _ = p.select_paths(&paths);
}

/// An `op-progress` event as the back end emits it.
fn progress(
    win: window::Id,
    id: u64,
    kind: &str,
    state: &str,
    extra: serde_json::Value,
) -> Message {
    let mut p = serde_json::json!({
        "id": id, "kind": kind, "window": format!("{win:?}"), "state": state,
        "label": "Copying “archlinux-2026.11.iso” to “Documents”",
        "totalBytes": 1_468_006_400u64, "doneBytes": 186_000_000u64,
        "totalItems": 1, "doneItems": 0, "current": "/home/me/archlinux-2026.11.iso",
        "speed": 0, "eta": null, "error": null, "conflict": null,
        "results": [], "undoable": false, "started": 0
    });
    if let (Some(o), Some(e)) = (p.as_object_mut(), extra.as_object()) {
        for (k, v) in e {
            o.insert(k.clone(), v.clone());
        }
    }
    Message::Event(ewe_files::services::events::Event {
        name: "op-progress".into(),
        payload: p,
    })
}

#[test]
fn f2_names_one_row_inline_and_several_in_rename_many() {
    let (mut app, core) = files();
    select(&mut app, &core, &["README.md"]);
    let f2 = key(&app, Key::Named(Named::F2), Modifiers::empty());
    let _ = app.update(&core, f2.clone());
    let r = app.ops.renaming.clone().expect("the field is open");
    assert_eq!(r.value, "README.md", "the field starts with the whole name");
    assert_eq!(r.path, PathBuf::from(format!("{HOME}/README.md")));
    let _ = app.update(&core, Message::Ops(Ops::RenameCancel));

    select(
        &mut app,
        &core,
        &["budget.csv", "README.md", "report-q3.txt"],
    );
    let _ = app.update(&core, f2);
    assert!(app.ops.renaming.is_none());
    let Some(Dialog::Ops(OpsDialog::RenameMany(d))) = &app.dialog else {
        panic!("Rename many opens for several rows: {:?}", app.dialog);
    };
    assert_eq!(d.entries.len(), 3);
    let _ = app.update(
        &core,
        Message::Ops(Ops::Batch(BatchEdit::Prefix("x-".into()))),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    for word in [
        "Rename 3 items",
        "Numbering",
        "x-README.md",
        "Rename 3",
        "Cancel",
    ] {
        assert!(ui.has_text(word), "missing {word}");
    }
}

/// While a row is being renamed the window's keys are held (Del is the field's,
/// a letter is typed, not filtered) — but Esc always ends the rename and Enter
/// always commits it, also when the key reaches the shortcut map alone because
/// the field's row is scrolled out of the virtual list's window (the keyboard
/// was dead there: nothing could end the rename).
#[test]
fn the_rename_field_keeps_the_keys_and_esc_ends_it_from_anywhere() {
    let (mut app, core) = files();
    let w = win(&core);
    select(&mut app, &core, &["README.md"]);
    let _ = app.update(&core, Message::Ops(Ops::Rename(PaneId(1))));
    assert!(app.ops.renaming.is_some());
    // Del while typing a name is the field's, not Move to Trash
    let del = key(&app, Key::Named(Named::Delete), Modifiers::empty());
    let _ = app.update(&core, del);
    assert_eq!(app.ops.asking(), 0, "no job was asked for");
    let _ = app.update(&core, Message::TypeAhead(w, "x".into()));
    assert_eq!(
        app.panes[&PaneId(1)].filter,
        "",
        "letters are the field's too"
    );
    let tabs = app.windows[&w].tabs.len();
    let _ = app.update(&core, Message::Key(Action::NewTab));
    assert_eq!(app.windows[&w].tabs.len(), tabs, "Ctrl+T is held too");
    // the map's Esc (the field is off screen): the rename ends, the selection stays
    let _ = app.update(&core, Message::Key(Action::Escape));
    assert!(app.ops.renaming.is_none(), "Esc ends the rename");
    assert_eq!(
        app.panes[&PaneId(1)].selected()[0].name,
        "README.md",
        "the selection stays"
    );
    // the next Esc is the window's again
    let _ = app.update(&core, Message::Key(Action::Escape));
    assert!(app.panes[&PaneId(1)].selection.is_empty());

    // the field's own Esc (on screen): it says RenameCancel, and the global
    // Esc that echoes through the map is spent
    select(&mut app, &core, &["README.md"]);
    let _ = app.update(&core, Message::Ops(Ops::Rename(PaneId(1))));
    let _ = app.update(&core, Message::Ops(Ops::RenameCancel));
    assert!(app.ops.renaming.is_none());
    let _ = app.update(&core, Message::Key(Action::Escape));
    assert_eq!(app.panes[&PaneId(1)].selected()[0].name, "README.md");

    // the map's Enter (the field is off screen): the typed name is committed,
    // the row is not opened
    let _ = app.update(&core, Message::Ops(Ops::Rename(PaneId(1))));
    let _ = app.update(&core, Message::Ops(Ops::RenameInput("notes.md".into())));
    let _ = app.update(&core, Message::Key(Action::Open));
    assert!(app.ops.renaming.is_none(), "Enter commits the rename");
    assert!(app.toasts.is_empty());
    assert_eq!(app.panes[&PaneId(1)].selected()[0].name, "README.md");
}

#[test]
fn a_name_with_a_slash_is_refused_and_an_unchanged_one_is_left() {
    let (mut app, core) = files();
    select(&mut app, &core, &["README.md"]);
    let _ = app.update(&core, Message::Ops(Ops::Rename(PaneId(1))));
    let _ = app.update(&core, Message::Ops(Ops::RenameCommit));
    assert!(app.ops.renaming.is_none());
    assert!(app.toasts.is_empty(), "the same name is no rename");
    let _ = app.update(&core, Message::Ops(Ops::Rename(PaneId(1))));
    let _ = app.update(&core, Message::Ops(Ops::RenameInput("a/b".into())));
    let _ = app.update(&core, Message::Ops(Ops::RenameCommit));
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("A name cannot contain /"));
}

#[test]
fn a_new_folder_is_named_once_its_row_is_in() {
    let mut r = rows();
    r.push(Row::demo(&format!("{HOME}/New folder"), true, 0, 1));
    let (mut app, core) = app_at(HOME, r, View::Grid);
    let path = PathBuf::from(format!("{HOME}/New folder"));
    let _ = app.update(
        &core,
        Message::Ops(Ops::RenameNew(PaneId(1), path.clone(), 0)),
    );
    let r = app.ops.renaming.clone().expect("named inline");
    assert_eq!(r.value, "New folder");
    assert_eq!(app.panes[&PaneId(1)].selected()[0].path, path);
    // the field draws in the tile (a look at it: the scratchpad's new-ops/)
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    if let Ok(dir) = std::env::var("EWE_OPS_SNAPSHOTS") {
        let _ = ui.snapshot(PathBuf::from(dir).join("rename-tile-dark"));
    }
    assert!(ui.has_text("Desktop"));
}

#[test]
fn ctrl_shift_n_does_nothing_in_the_trash() {
    let (mut app, core) = app_at(TRASH, vec![], View::List);
    let n = key(&app, ch("n"), Modifiers::CTRL | Modifiers::SHIFT);
    let _ = app.update(&core, n);
    assert_eq!(app.ops.asking(), 0);
    assert!(app.ops.renaming.is_none());
}

/// A drop on the Trash place while the active pane shows the Trash: the dropped
/// files (another pane's, another app's) go to the Trash — the "Del in the
/// Trash = Delete forever" rule is the Trash's selection's alone.
#[test]
fn a_drop_on_the_trash_while_the_trash_is_shown_moves_to_the_trash() {
    let (mut app, core) = app_at(TRASH, vec![], View::List);
    let w = win(&core);
    let holiday = PathBuf::from("/home/me/Pictures/holiday.jpg");
    let _ = app.update(
        &core,
        Message::Ops(Ops::Transfer {
            paths: vec![holiday.clone()],
            dest: PathBuf::from(TRASH),
            copy: false,
        }),
    );
    assert!(app.dialog.is_none(), "no Delete forever: {:?}", app.dialog);
    assert_eq!(app.ops.asking(), 1, "a Trash job is asked for");
    // its one toast when the job is done, with Undo
    let _ = app.update(&core, Message::Ops(Ops::Started { token: 1, id: 9 }));
    let done = progress(
        w,
        9,
        "trash",
        "done",
        serde_json::json!({"results": ["/home/me/.local/share/Trash/files/holiday.jpg"], "undoable": true}),
    );
    let _ = app.update(&core, done);
    let mut ui = test::dark().app(&app, &core);
    assert!(ui.has_text("Moved “holiday.jpg” to Trash"));
    assert!(ui.has_text("Undo"));
}

/// The card of an app in Applications, ready.
fn app_card(name: &str) -> Row {
    let mut r = Row::demo(&format!("/Applications/{name}"), false, 10, 1);
    r.app = Some(ewe_app_core::eep::AppCard {
        name: name.trim_end_matches(".eep").into(),
        id: name.to_lowercase(),
        version: String::new(),
        kind: String::new(),
        icon: false,
        system: false,
        from: String::new(),
        ready: true,
        bundle: false,
    });
    r.display = name.trim_end_matches(".eep").into();
    r
}

/// The one toast of a Trash job dropped with `paths`, once the job is done.
fn trash_drop_toast(app: &mut Files, core: &ewe::app::Core, paths: Vec<PathBuf>) {
    let w = win(core);
    let _ = app.update(
        core,
        Message::Ops(Ops::Transfer {
            paths,
            dest: PathBuf::from(TRASH),
            copy: false,
        }),
    );
    assert_eq!(app.ops.asking(), 1, "a Trash job is asked for");
    let _ = app.update(core, Message::Ops(Ops::Started { token: 1, id: 9 }));
    let done = progress(
        w,
        9,
        "trash",
        "done",
        serde_json::json!({"results": [], "undoable": true}),
    );
    let _ = app.update(core, done);
}

/// A drop of an app's card on the Trash says what removing the app says; a
/// drop that also holds a file no pane shows is "Moved N items to Trash", not
/// "Removed N apps" (the rows are looked up by path in every pane, and every
/// path must have one before the words are the apps' words).
#[test]
fn a_dropped_card_on_the_trash_says_removed_and_a_mixed_drop_says_moved() {
    let (mut app, core) = app_at("/Applications", vec![app_card("GIMP.eep")], View::Grid);
    trash_drop_toast(
        &mut app,
        &core,
        vec![PathBuf::from("/Applications/GIMP.eep")],
    );
    {
        let mut ui = test::dark().app(&app, &core);
        assert!(ui.has_text("Removed GIMP"));
    }

    let (mut app, core) = app_at("/Applications", vec![app_card("GIMP.eep")], View::Grid);
    trash_drop_toast(
        &mut app,
        &core,
        vec![
            PathBuf::from("/Applications/GIMP.eep"),
            PathBuf::from("/home/me/Downloads/notes.txt"),
        ],
    );
    let mut ui = test::dark().app(&app, &core);
    assert!(ui.has_text("Moved 2 items to Trash"));
    assert!(!ui.has_text("Removed 2 apps"));
}

/// Del on the Trash's own selection stays Delete forever.
#[test]
fn delete_on_the_trash_selection_still_asks_to_delete_forever() {
    let trashed = Row::demo("/home/me/.local/share/Trash/files/old.txt", false, 3, 1);
    let (mut app, core) = app_at(TRASH, vec![trashed], View::List);
    app.panes
        .get_mut(&PaneId(1))
        .unwrap()
        .selection
        .select_only(0);
    let _ = app.update(&core, Message::Ops(Ops::Trash(PaneId(1))));
    assert!(matches!(
        app.dialog,
        Some(Dialog::Ops(OpsDialog::Confirm(_)))
    ));
    assert_eq!(app.ops.asking(), 0);
}

/// `dropOn` in 0.7.0: a drop onto the folder the files are in does nothing, a
/// Ctrl drop (copy) too — a paste is what makes "name (1)".
#[test]
fn a_drop_onto_the_files_own_folder_does_nothing_as_it_did() {
    let (mut app, core) = files();
    for copy in [false, true] {
        let _ = app.update(
            &core,
            Message::Ops(Ops::Transfer {
                paths: vec![PathBuf::from(format!("{HOME}/README.md"))],
                dest: PathBuf::from(HOME),
                copy,
            }),
        );
    }
    assert_eq!(app.ops.asking(), 0);
    assert_eq!(app.toasts.ids().count(), 0);
}

#[test]
fn delete_moves_to_the_trash_with_one_undo_toast_even_when_the_job_ends_first() {
    let (mut app, core) = files();
    let w = win(&core);
    select(&mut app, &core, &["budget.csv"]);
    let del = key(&app, Key::Named(Named::Delete), Modifiers::empty());
    let _ = app.update(&core, del);
    assert_eq!(app.ops.asking(), 1, "a Trash job was asked for");
    // the job is over before its id came back from the worker
    let done = progress(
        w,
        7,
        "trash",
        "done",
        serde_json::json!({"label": "Moving “budget.csv” to Trash", "results": ["/t/budget.csv"]}),
    );
    let _ = app.update(&core, done.clone());
    assert!(app.toasts.is_empty(), "nothing said before the id is known");
    let _ = app.update(&core, Message::Ops(Ops::Started { token: 1, id: 7 }));
    assert!(
        !app.panes[&PaneId(1)]
            .rows
            .iter()
            .any(|r| r.name == "budget.csv"),
        "the row goes at once"
    );
    // the same end reported again says nothing more
    let _ = app.update(&core, done);
    assert_eq!(app.toasts.ids().count(), 1, "ONE toast");
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Moved “budget.csv” to Trash"));
    assert!(ui.has_text("Undo"));
}

#[test]
fn a_trash_that_fails_says_why_once() {
    let (mut app, core) = files();
    let w = win(&core);
    select(&mut app, &core, &["budget.csv", "README.md"]);
    let _ = app.update(&core, Message::Ops(Ops::Trash(PaneId(1))));
    let _ = app.update(&core, Message::Ops(Ops::Started { token: 1, id: 3 }));
    let failed = progress(
        w,
        3,
        "trash",
        "failed",
        serde_json::json!({"error": "Permission denied"}),
    );
    let _ = app.update(&core, failed);
    assert_eq!(app.toasts.ids().count(), 1);
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Permission denied"));
}

#[test]
fn shift_delete_asks_first() {
    let (mut app, core) = files();
    select(&mut app, &core, &["budget.csv"]);
    let sd = key(&app, Key::Named(Named::Delete), Modifiers::SHIFT);
    let _ = app.update(&core, sd);
    assert_eq!(app.ops.asking(), 0, "nothing is deleted before the answer");
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Delete “budget.csv” forever?"));
    assert!(ui.has_text("This cannot be undone."));
    ui.click_text("Delete forever");
    let msgs = ui.messages();
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Ops(Ops::Confirmed))),
        "{msgs:?}"
    );
    let _ = app.update(&core, Message::Ops(Ops::Confirmed));
    assert!(app.dialog.is_none());
    assert_eq!(app.ops.asking(), 1, "the Delete job is asked for");
}

/// What the area remembers about a job goes with the job, and a window's panel
/// state with the window (neither grew without bound before).
#[test]
fn a_dismissed_job_and_a_closed_window_are_forgotten() {
    let (mut app, core) = files();
    let w = win(&core);
    let _ = app.update(&core, progress(w, 4, "copy", "done", serde_json::json!({})));
    assert!(app.ops.remembers(4));
    let _ = app.update(&core, Message::Ops(Ops::Dismiss(4)));
    assert!(!app.ops.remembers(4));
    let _ = app.update(&core, progress(w, 5, "copy", "done", serde_json::json!({})));
    let _ = app.update(&core, Message::Ops(Ops::ClearFinished(w)));
    assert!(!app.ops.remembers(5));
    let _ = app.update(&core, Message::Ops(Ops::SetPanel(w, true)));
    assert!(app.ops.panel_open(w));
    ewe_files::view::ops::window_closed(&mut app, w);
    assert!(!app.ops.panel_open(w));
}

#[test]
fn empty_trash_says_how_many_go() {
    let (mut app, core) = app_at(TRASH, vec![], View::List);
    let _ = app.update(&core, Message::Ops(Ops::TrashCount(3)));
    let _ = app.update(&core, Message::Ops(Ops::EmptyTrash(win(&core))));
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Empty Trash?"));
    assert!(ui.has_text("3 items will be deleted for good."));
    drop(ui);
    let _ = app.update(&core, Message::Ops(Ops::TrashCount(1)));
    let _ = app.update(&core, Message::Ops(Ops::EmptyTrash(win(&core))));
    let mut ui = test::dark().app(&app, &core);
    assert!(ui.has_text("1 item will be deleted for good."));
}

#[test]
fn cut_rows_fade_and_a_paste_moves_them() {
    let (mut app, core) = files();
    select(&mut app, &core, &["budget.csv"]);
    let x = key(&app, ch("x"), Modifiers::CTRL);
    let _ = app.update(&core, x);
    let budget = PathBuf::from(format!("{HOME}/budget.csv"));
    // the clipboard took them
    let _ = app.update(
        &core,
        Message::Ops(Ops::Clipped {
            paths: vec![budget.clone()],
            cut: true,
        }),
    );
    assert!(app.ops.is_cut(&budget));
    {
        let mut ui = test::dark().app(&app, &core);
        assert!(ui.has_text("Cut “budget.csv”"));
    }
    let v = key(&app, ch("v"), Modifiers::CTRL);
    let _ = app.update(&core, v);
    let docs = PathBuf::from(format!("{HOME}/Documents"));
    let _ = app.update(
        &core,
        Message::Ops(Ops::Pasted(
            docs,
            Some(FilesClip {
                paths: vec![budget.clone()],
                cut: true,
            }),
        )),
    );
    assert!(!app.ops.is_cut(&budget), "pasted: no longer cut");
    assert_eq!(app.ops.asking(), 1, "a Move was asked for");
    let _ = app.update(&core, Message::Ops(Ops::Pasted(PathBuf::from(HOME), None)));
    let mut ui = test::dark().app(&app, &core);
    assert!(ui.has_text("Nothing to paste"));
}

#[test]
fn apps_stay_in_applications() {
    let card = |name: &str, bundle: bool| {
        let mut r = Row::demo(&format!("/Applications/{name}"), false, 10, 1);
        r.app = Some(ewe_app_core::eep::AppCard {
            name: name.trim_end_matches(".eep").into(),
            id: name.to_lowercase(),
            version: String::new(),
            kind: String::new(),
            icon: false,
            system: false,
            from: String::new(),
            ready: true,
            bundle,
        });
        r
    };
    let (mut app, core) = app_at(
        "/Applications",
        vec![card("GIMP.eep", false), card("Krita.eep", true)],
        View::Grid,
    );
    let _ = app
        .panes
        .get_mut(&PaneId(1))
        .unwrap()
        .select_paths(&[PathBuf::from("/Applications/GIMP.eep")]);
    let x = key(&app, ch("x"), Modifiers::CTRL);
    let _ = app.update(&core, x);
    {
        let mut ui = test::dark().app(&app, &core);
        assert!(ui.has_text("Apps stay in Applications. To remove one, use Remove app."));
    }
    // an app's card dragged out is copied, never moved: a job is asked for
    let _ = app.update(
        &core,
        Message::Ops(Ops::Transfer {
            paths: vec![PathBuf::from("/Applications/GIMP.eep")],
            dest: PathBuf::from(HOME),
            copy: false,
        }),
    );
    assert_eq!(app.ops.asking(), 1);
    // an installed app's folder is never copied about
    let _ = app
        .panes
        .get_mut(&PaneId(1))
        .unwrap()
        .select_paths(&[PathBuf::from("/Applications/Krita.eep")]);
    let c = key(&app, ch("c"), Modifiers::CTRL);
    let _ = app.update(&core, c);
    let mut ui = test::dark().app(&app, &core);
    assert!(ui.has_text("Apps stay in Applications"));
}

#[test]
fn undo_says_what_it_took_back() {
    let (mut app, core) = files();
    let z = key(&app, ch("z"), Modifiers::CTRL);
    let _ = app.update(&core, z);
    let _ = app.update(&core, Message::Ops(Ops::Undone(Ok(None))));
    {
        let mut ui = test::dark().app(&app, &core);
        assert!(ui.has_text("Nothing to undo"));
    }
    let _ = app.update(
        &core,
        Message::Ops(Ops::Undone(Ok(Some("Rename to “notes.txt”".into())))),
    );
    let mut ui = test::dark().app(&app, &core);
    assert!(ui.has_text("Undid: Rename to “notes.txt”"));
}

#[test]
fn the_panel_lists_the_windows_jobs_and_closes_outside() {
    let (mut app, core) = files();
    let w = win(&core);
    let _ = app.update(
        &core,
        progress(w, 4, "copy", "paused", serde_json::json!({})),
    );
    assert!(app.ops.has_jobs_in(w));
    assert!(app.ops.running_in(w));
    let _ = app.update(&core, Message::Ops(Ops::SetPanel(w, true)));
    {
        let mut ui = test::dark().app(&app, &core);
        for word in [
            "Operations",
            "Copying “archlinux-2026.11.iso” to “Documents”",
            "186 MB of 1.5 GB · paused",
            "archlinux-2026.11.iso",
        ] {
            assert!(ui.has_text(word), "missing {word}");
        }
        assert!(!ui.has_text("Clear finished"), "nothing has finished");
    }
    let _ = app.update(
        &core,
        progress(
            w,
            4,
            "copy",
            "done",
            serde_json::json!({"results": ["/home/me/Documents/archlinux-2026.11.iso"], "undoable": true}),
        ),
    );
    {
        let mut ui = test::dark().app(&app, &core);
        assert!(ui.has_text("1.5 GB · done"));
        assert!(
            ui.has_text("Copied “archlinux-2026.11.iso”"),
            "the end is said"
        );
        ui.click_text("Clear finished");
        let msgs = ui.messages();
        assert!(
            msgs.iter()
                .any(|m| matches!(m, Message::Ops(Ops::ClearFinished(x)) if *x == w)),
            "{msgs:?}"
        );
    }
    let _ = app.update(&core, Message::Ops(Ops::ClearFinished(w)));
    assert!(!app.ops.has_jobs_in(w));
    let _ = app.update(&core, Message::Ops(Ops::PanelOutside(w)));
    assert!(!app.ops.panel_open(w));
}

#[test]
fn a_clash_asks_over_its_window_and_holds_the_keys() {
    let (mut app, core) = files();
    let w = win(&core);
    let clash = serde_json::json!({
        "label": "Copying “Reports.zip” to “Documents”",
        "conflict": {
            "source": "/home/me/Reports.zip", "dest": "/home/me/Documents/Reports.zip",
            "sourceSize": 376, "destSize": 376, "sourceMtime": 1_764_951_840_000i64,
            "destMtime": 1_764_951_840_000i64, "dir": false
        }
    });
    let _ = app.update(&core, progress(w, 5, "copy", "waiting", clash));
    {
        let mut ui = test::dark().app(&app, &core);
        for word in [
            "Replace “Reports.zip”?",
            "A file with that name is already there.",
            "Already there",
            "Copying in",
            "Do this for every clash in this operation",
            "Stop",
            "Skip",
            "Keep both",
            "Replace",
        ] {
            assert!(ui.has_text(word), "missing {word}");
        }
        ui.click_text("Do this for every clash in this operation");
        let msgs = ui.messages();
        assert!(
            msgs.iter()
                .any(|m| matches!(m, Message::Ops(Ops::ForAll(true)))),
            "{msgs:?}"
        );
    }
    // the window's keys wait for the answer
    select(&mut app, &core, &["budget.csv"]);
    let del = key(&app, Key::Named(Named::Delete), Modifiers::empty());
    let _ = app.update(&core, del);
    assert_eq!(app.ops.asking(), 0);
    let _ = app.update(
        &core,
        Message::Ops(Ops::Resolve {
            id: 5,
            choice: ewe_files_core::ops::Resolution::KeepBoth,
        }),
    );
    let mut ui = test::dark().app(&app, &core);
    assert!(
        !ui.has_text("Replace “Reports.zip”?"),
        "answered: the card goes"
    );
}

#[test]
fn a_folder_over_a_folder_is_a_merge() {
    let (mut app, core) = files();
    let w = win(&core);
    let clash = serde_json::json!({
        "kind": "move",
        "conflict": {
            "source": "/home/me/Desktop", "dest": "/home/me/Documents/Desktop",
            "sourceSize": 0, "destSize": 0, "sourceMtime": 0, "destMtime": 0, "dir": true
        }
    });
    let _ = app.update(&core, progress(w, 6, "move", "waiting", clash));
    let mut ui = test::dark().app(&app, &core);
    assert!(ui.has_text("Merge folder “Desktop”?"));
    assert!(ui.has_text("Moving in"));
    assert!(ui.has_text("Merge"));
}

#[test]
fn the_trash_has_its_own_columns() {
    let t = |name: &str, original: &str, deleted: i64| {
        Row::from_trash(ewe_files_core::trash::TrashEntry {
            name: name.into(),
            path: format!("/home/me/.local/share/Trash/files/{name}"),
            original: original.into(),
            deleted,
            size: 6,
            dir: false,
            mtime: 1,
            mode: 0o644,
            app: None,
        })
    };
    let (mut app, core) = app_at(
        TRASH,
        vec![
            t(
                "old-notes.txt",
                "/home/me/Documents/old-notes.txt",
                1_796_126_400_000,
            ),
            t("draft.md", "/home/me/draft.md", 1_796_385_600_000),
        ],
        View::List,
    );
    {
        let mut ui = test::dark().app(&app, &core);
        for word in [
            "Name",
            "Original location",
            "Deleted",
            "Size",
            "~/Documents",
            "Home",
            "Dec 1, 2026",
            "6 B",
        ] {
            assert!(ui.has_text(word), "missing {word}");
        }
    }
    // Restore asks the queue
    let _ = app
        .panes
        .get_mut(&PaneId(1))
        .unwrap()
        .select_paths(&[PathBuf::from("/home/me/.local/share/Trash/files/draft.md")]);
    let _ = app.update(&core, Message::Ops(Ops::Restore(PaneId(1))));
    assert_eq!(app.ops.asking(), 1);
    // Del in the Trash is Delete forever, after a question
    let del = key(&app, Key::Named(Named::Delete), Modifiers::empty());
    let _ = app.update(&core, del);
    let mut ui = test::dark().app(&app, &core);
    assert!(ui.has_text("Delete “draft.md” forever?"));
}
