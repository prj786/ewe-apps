//! The devices area in Georgian, in a process of its own: the language is
//! process-wide, and the English tests of `devices.rs` run beside each other.

use std::path::PathBuf;

use ewe::app::App;
use ewe::iced::Size;
use ewe::test;
use ewe_app_core::eep::AppCard;
use ewe_files::model::pane::{Pane, PaneId};
use ewe_files::model::{FileKind, Prefs, Row};
use ewe_files::view::devices::Msg as DevMsg;
use ewe_files::{Files, Message};
use ewe_files_core::places::Place;

#[test]
fn georgian_says_installing_in_georgian() {
    ewe_files::i18n();
    let pin = test::dark();
    test::language("ka");
    let core = test::core_sized::<Files>(Size::new(1280.0, 720.0));
    let prefs = Prefs::default();
    let row = Row {
        display: "Obsidian".into(),
        kind: FileKind::App,
        app: Some(AppCard {
            name: "Obsidian".into(),
            id: "obsidian".into(),
            version: String::new(),
            kind: "gui".into(),
            icon: false,
            system: false,
            from: String::new(),
            ready: false,
            bundle: false,
        }),
        ..Row::demo("/h/Applications/Obsidian.eep", false, 400, 1)
    };
    let pane = Pane::demo(PaneId(1), "/h/Applications", vec![row], &prefs);
    let mut app = Files::new(prefs, PathBuf::from("/h"))
        .with_window(core.window.unwrap(), pane, Size::new(1280.0, 720.0))
        .with_places(vec![Place {
            id: "applications".into(),
            label: "Applications".into(),
            path: "/h/Applications".into(),
            group: "places",
            icon: "app-window",
            state: "ready",
            mount: None,
            sync: None,
        }]);
    let list = serde_json::from_value(serde_json::json!([{
        "id": "obsidian", "name": "Obsidian", "what": "install", "state": "downloading",
        "done": 43, "total": 100, "download": 1000,
    }]))
    .unwrap();
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::Activity {
            list,
            initial: false,
        }),
    );
    let _ = app.update(&core, Message::Devices(DevMsg::TilesFollow));
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("ყენდება 43%"));
}
