//! The devices area under `ewe::test`: device rows (Connect, away, the eject
//! button), Connect to a server, Sign in, the server's question, Applications
//! (rings, "Installing 43%", the status line, opening an app), the Install view,
//! Make an app's "Which one starts…?", FileManager1's launches. No task runs:
//! nothing is mounted, installed or started.

use std::path::{Path, PathBuf};

use ewe::app::App;
use ewe::iced::keyboard::{Modifiers, key::Named};
use ewe::iced::{Size, window};
use ewe::test;
use ewe_app_core::eep::{Activity, AppCard};
use ewe_files::model::pane::{Pane, PaneId};
use ewe_files::model::{FileKind, Prefs, Row, View};
use ewe_files::services::events::Event;
use ewe_files::view::devices::{
    self, DevicesDialog, InstallAt, InstallMsg, Msg as DevMsg, Standing, Tools,
};
use ewe_files::view::dialogs::Dialog;
use ewe_files::{Files, Message};
use ewe_files_core::devices::Device;
use ewe_files_core::places::Place;

const HOME: &str = "/home/me";
const APPS: &str = "/home/me/Applications";
const T: i64 = 1_764_951_840_000;

fn place(id: &str, label: &str, path: &str, group: &'static str, icon: &'static str) -> Place {
    Place {
        id: id.into(),
        label: label.into(),
        path: path.into(),
        group,
        icon,
        state: "ready",
        mount: None,
        sync: None,
    }
}

fn places() -> Vec<Place> {
    vec![
        place("home", "Home", HOME, "places", "house"),
        place("applications", "Applications", APPS, "places", "app-window"),
        place("trash", "Trash", "trash://", "other", "trash-2"),
    ]
}

fn app_row(name: &str, id: &str, ready: bool, system: bool) -> Row {
    let path = format!("{APPS}/{name}.eep");
    Row {
        display: name.into(),
        kind: FileKind::App,
        app: Some(AppCard {
            name: name.into(),
            id: id.into(),
            version: "1.0".into(),
            kind: "gui".into(),
            icon: false,
            system,
            from: if system {
                "pacman".into()
            } else {
                String::new()
            },
            ready,
            bundle: false,
        }),
        ..Row::demo(&path, false, 400, T)
    }
}

fn activity(id: &str, state: &str, done: u64, total: u64) -> Activity {
    serde_json::from_value(serde_json::json!({
        "id": id, "name": id, "card": format!("{APPS}/{id}.eep"), "what": "install",
        "state": state, "done": done, "total": total, "download": 276_824_064u64,
        "error": if state == "failed" { Some("it was not installed (no network)") } else { None },
    }))
    .unwrap()
}

/// Applications with an app in every standing, eep's activity already in.
fn applications(view: View) -> (Files, ewe::app::Core) {
    ewe_files::i18n();
    let core = test::core_sized::<Files>(Size::new(1280.0, 720.0));
    let prefs = Prefs {
        view,
        ..Prefs::default()
    };
    let rows = vec![
        app_row("Blender", "blender", true, false),
        app_row("GIMP", "sys-gimp", true, true),
        app_row("Obsidian", "obsidian", false, false),
        app_row("Zed", "zed", false, false),
        app_row("Krita", "krita", false, false),
        app_row("Inkscape", "inkscape", false, false),
    ];
    let pane = Pane::demo(PaneId(1), APPS, rows, &prefs);
    let mut app = Files::new(prefs, PathBuf::from(HOME))
        .with_window(core.window.unwrap(), pane, Size::new(1280.0, 720.0))
        .with_places(places());
    app.devices_state.apps.tools = Tools {
        eep: true,
        eep_archives: true,
        komble: true,
    };
    let list = vec![
        activity("obsidian", "downloading", 43, 100),
        activity("zed", "downloading", 0, 0),
        activity("inkscape", "failed", 0, 0),
    ];
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::Activity {
            list,
            initial: false,
        }),
    );
    // the tiles follow once the folder is listed again (no task runs here)
    let _ = app.update(&core, Message::Devices(DevMsg::TilesFollow));
    (app, core)
}

fn home_window() -> (Files, ewe::app::Core) {
    ewe_files::i18n();
    let core = test::core_sized::<Files>(Size::new(1280.0, 720.0));
    let prefs = Prefs::default();
    let rows = vec![
        Row::demo(&format!("{HOME}/Documents"), true, 0, T),
        Row::demo(&format!("{HOME}/notes.txt"), false, 10, T),
    ];
    let pane = Pane::demo(PaneId(1), HOME, rows, &prefs);
    let app = Files::new(prefs, PathBuf::from(HOME))
        .with_window(core.window.unwrap(), pane, Size::new(1280.0, 720.0))
        .with_places(places());
    (app, core)
}

fn win(core: &ewe::app::Core) -> window::Id {
    core.window.unwrap()
}

fn phone(id: &str, label: &str, mounted: bool, away: bool) -> Device {
    Device {
        id: id.into(),
        label: label.into(),
        icon: "smartphone",
        kind: "phone",
        path: mounted.then(|| format!("/run/user/1000/{id}/storage/emulated/0")),
        uri: None,
        mounted,
        can_mount: !mounted && !away,
        can_unmount: mounted,
        can_eject: false,
        removable: true,
        size: None,
        away,
    }
}

fn event(name: &str, payload: serde_json::Value) -> Message {
    Message::Event(Event {
        name: name.into(),
        payload,
    })
}

// ---- Applications ------------------------------------------------------------

#[test]
fn applications_shows_how_every_app_stands() {
    let pin = test::dark();
    let (app, core) = applications(View::Grid);
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Installing 43%"));
    assert!(ui.has_text("Installing…"));
    assert!(ui.has_text("Waiting…"));
    assert!(ui.has_text("Not installed"));
    assert!(ui.has_text("6 apps · 3 installing · 1 not installed · 14.8 GB free"));
    // two apps are being installed: the place says how many
    assert!(ui.has_text("2"));
}

#[test]
fn the_list_says_it_in_the_type_column() {
    let pin = test::dark();
    let (app, core) = applications(View::List);
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Installing 43%"));
    assert!(ui.has_text("App"));
    assert!(ui.has_text("Not installed"));
}

#[test]
fn standing_follows_eep() {
    let (app, _core) = applications(View::Grid);
    let at = |n: &str| devices::standing(&app, Path::new(&format!("{APPS}/{n}.eep")));
    assert_eq!(at("Blender"), Standing::Ready);
    assert_eq!(at("GIMP"), Standing::Ready);
    assert_eq!(at("Obsidian"), Standing::Installing);
    assert_eq!(at("Zed"), Standing::Installing);
    assert_eq!(at("Krita"), Standing::Waiting);
    assert_eq!(at("Inkscape"), Standing::Failed);
    // a card outside Applications is not an app being installed
    assert_eq!(
        devices::standing(&app, Path::new("/home/me/Downloads/X.eep")),
        Standing::Ready
    );
}

#[test]
fn enter_on_an_app_opens_it_through_the_devices_area() {
    let (mut app, core) = applications(View::Grid);
    app.panes
        .get_mut(&PaneId(1))
        .unwrap()
        .selection
        .select_only(0);
    let msg = app
        .shortcuts()
        .dispatch(
            &ewe::iced::keyboard::Key::Named(Named::Enter),
            Modifiers::empty(),
            false,
        )
        .cloned()
        .unwrap();
    let _ = app.update(&core, msg);
    // the pane hands the card to the devices area (a Task: Message::Devices(OpenApp))
    let blender = PathBuf::from(format!("{APPS}/Blender.eep"));
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::OpenApp {
            pane: PaneId(1),
            path: blender,
        }),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Opening Blender…"));
}

#[test]
fn an_app_that_is_installing_says_how_far() {
    let (mut app, core) = applications(View::Grid);
    for (name, words) in [
        ("Obsidian", "Obsidian is still installing (43%)"),
        ("Zed", "Zed is still installing"),
    ] {
        let _ = app.update(
            &core,
            Message::Devices(DevMsg::OpenApp {
                pane: PaneId(1),
                path: PathBuf::from(format!("{APPS}/{name}.eep")),
            }),
        );
        let pin = test::dark();
        let mut ui = pin.app(&app, &core);
        assert!(ui.has_text(words), "{words}");
    }
    // failed: eep is asked again
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::OpenApp {
            pane: PaneId(1),
            path: PathBuf::from(format!("{APPS}/Inkscape.eep")),
        }),
    );
    assert_eq!(
        app.devices_state
            .apps
            .background
            .values()
            .collect::<Vec<_>>(),
        vec!["Inkscape"]
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Installing Inkscape…"));
}

#[test]
fn without_eep_a_card_says_what_is_missing() {
    let (mut app, core) = applications(View::Grid);
    app.devices_state.apps.tools.eep = false;
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::OpenApp {
            pane: PaneId(1),
            path: PathBuf::from(format!("{APPS}/Blender.eep")),
        }),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("To open Blender, update ewe: it brings eep, the app manager"));
}

#[test]
fn a_new_set_of_installs_waits_for_the_listing() {
    let (mut app, core) = applications(View::Grid);
    // Obsidian is done (its card became its folder): eep no longer names it
    let _ = app.update(
        &core,
        event(
            "eep-activity",
            serde_json::json!([activity("zed", "downloading", 5, 10)]),
        ),
    );
    // the tiles still show what they showed until the folder is in
    assert_eq!(
        devices::standing(&app, Path::new(&format!("{APPS}/Obsidian.eep"))),
        Standing::Installing
    );
    let _ = app.update(&core, Message::Devices(DevMsg::TilesFollow));
    assert_eq!(
        devices::standing(&app, Path::new(&format!("{APPS}/Obsidian.eep"))),
        Standing::Waiting
    );
    // the same set again: the tiles take it at once
    let _ = app.update(
        &core,
        event(
            "eep-activity",
            serde_json::json!([activity("zed", "downloading", 9, 10)]),
        ),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Installing 90%"));
}

#[test]
fn make_an_app_asks_which_program_and_takes_one() {
    let (mut app, core) = home_window();
    app.devices_state.apps.tools.eep = true;
    let archive = PathBuf::from("/home/me/Downloads/Antigravity.tar.gz");
    let _ = app.update(&core, Message::Devices(DevMsg::MakeApp(archive.clone())));
    {
        let pin = test::dark();
        let mut ui = pin.app(&app, &core);
        assert!(ui.has_text("Making Antigravity an app…"));
    }
    // the request's id is 1 (the first of this app)
    let _ = app.update(
        &core,
        event(
            "eep-add",
            serde_json::json!({
                "id": 1, "ok": false, "error": "more than one program",
                "choose": ["Antigravity/antigravity", "Antigravity/bin/antigravity-tunnel"],
            }),
        ),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Which one starts Antigravity?"));
    assert!(ui.has_text("“Antigravity.tar.gz” has more than one program."));
    assert!(ui.has_text("Antigravity/bin/antigravity-tunnel"));
    ui.click_text("Antigravity/bin/antigravity-tunnel");
    let msgs = ui.messages();
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Devices(DevMsg::ProgramPick(1)))),
        "{msgs:?}"
    );
    let _ = app.update(&core, Message::Devices(DevMsg::ProgramPick(1)));
    match &app.dialog {
        Some(Dialog::Devices(DevicesDialog::Program(p))) => assert_eq!(p.chosen, 1),
        d => panic!("{d:?}"),
    }
    let _ = app.update(&core, Message::Devices(DevMsg::ProgramTake));
    assert!(app.dialog.is_none());
}

#[test]
fn an_archive_that_became_an_app_says_so_with_open() {
    let (mut app, core) = home_window();
    app.devices_state.apps.tools.eep = true;
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::MakeApp(PathBuf::from(
            "/home/me/Downloads/tool.zip",
        ))),
    );
    let _ = app.update(
        &core,
        event(
            "eep-add",
            serde_json::json!({ "id": 1, "ok": true, "card": "/home/me/Applications/Tool.eep", "name": "Tool" }),
        ),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Tool is in Applications"));
    assert!(ui.has_text("Open"));
}

// ---- The Install view --------------------------------------------------------

fn firefox_card() -> ewe_files::view::devices::InstallCard {
    ewe_files::view::devices::InstallCard {
        path: PathBuf::from("/home/me/Downloads/Firefox.eep"),
        app: AppCard {
            name: "Firefox".into(),
            id: "firefox".into(),
            version: "145.0.1".into(),
            kind: "gui".into(),
            icon: false,
            system: false,
            from: String::new(),
            ready: false,
            bundle: false,
        },
        info: Some(serde_json::json!({ "ok": true, "ready": false, "download": 276_824_064u64 })),
        icon: None,
    }
}

#[test]
fn the_install_view_shows_the_app_over_install() {
    let (mut app, core) = home_window();
    app.devices_state.apps.tools.eep = true;
    let card = PathBuf::from("/home/me/Downloads/Firefox.eep");
    let _ = app.update(&core, Message::Devices(DevMsg::InstallApp(card)));
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::Install(
            InstallAt::Dialog,
            InstallMsg::Loaded(Ok(Box::new(firefox_card()))),
        )),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Firefox"));
    assert!(ui.has_text("Version 145.0.1 · 277 MB to download"));
    assert!(ui.has_text("Install"));
    assert!(ui.has_text("Not now"));
    ui.click_text("Install");
    let msgs = ui.messages();
    assert!(
        msgs.iter().any(|m| matches!(
            m,
            Message::Devices(DevMsg::Install(InstallAt::Dialog, InstallMsg::Install))
        )),
        "{msgs:?}"
    );
}

#[test]
fn installing_shows_the_bar_and_hide_keeps_it_going() {
    let (mut app, core) = home_window();
    app.devices_state.apps.tools.eep = true;
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::InstallApp(PathBuf::from(
            "/home/me/Downloads/Firefox.eep",
        ))),
    );
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::Install(
            InstallAt::Dialog,
            InstallMsg::Loaded(Ok(Box::new(firefox_card()))),
        )),
    );
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::Install(InstallAt::Dialog, InstallMsg::Install)),
    );
    let _ = app.update(
        &core,
        event(
            "eep-activity",
            serde_json::json!([activity("firefox", "downloading", 43, 100)]),
        ),
    );
    {
        let pin = test::dark();
        let mut ui = pin.app(&app, &core);
        assert!(ui.has_text("Installing… 43% · 119 MB of 277 MB"));
        assert!(ui.has_text("Hide"));
        assert!(ui.has_text("Cancel"));
    }
    // Esc hides it; the install goes on and its end is told
    let msg = app
        .shortcuts()
        .dispatch(
            &ewe::iced::keyboard::Key::Named(Named::Escape),
            Modifiers::empty(),
            false,
        )
        .cloned()
        .unwrap();
    let _ = app.update(&core, msg);
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::Install(InstallAt::Dialog, InstallMsg::Close)),
    );
    assert!(app.dialog.is_none());
    let _ = app.update(
        &core,
        event(
            "eep-add",
            serde_json::json!({ "id": 1, "ok": true, "card": "/home/me/Applications/Firefox.eep" }),
        ),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Firefox is installed"));
}

#[test]
fn a_failed_install_offers_try_again_with_eeps_words() {
    let (mut app, core) = home_window();
    app.devices_state.apps.tools.eep = true;
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::InstallApp(PathBuf::from(
            "/home/me/Downloads/Firefox.eep",
        ))),
    );
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::Install(
            InstallAt::Dialog,
            InstallMsg::Loaded(Ok(Box::new(firefox_card()))),
        )),
    );
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::Install(InstallAt::Dialog, InstallMsg::Install)),
    );
    let _ = app.update(
        &core,
        event(
            "eep-add",
            serde_json::json!({ "id": 1, "ok": false, "error": "the download broke off" }),
        ),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("It could not be installed"));
    assert!(ui.has_text("The download broke off"));
    assert!(ui.has_text("Try again"));
}

#[test]
fn the_install_window_is_titled_for_the_hyprland_rule() {
    let (mut app, core) = home_window();
    let id = window::Id::unique();
    let _ = devices::install_launch(&mut app, id, PathBuf::from("/x/Firefox.eep"));
    let w = ewe::app::Window::new(id, "install", Size::new(400.0, 380.0));
    assert_eq!(app.window_title(&core, &w), "Install an app");
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::Install(
            InstallAt::Window(id),
            InstallMsg::Loaded(Ok(Box::new(firefox_card()))),
        )),
    );
    assert_eq!(app.window_title(&core, &w), "Install Firefox");
    assert_eq!(devices::INSTALL_SIZE, Size::new(400.0, 380.0));
}

// ---- Devices -----------------------------------------------------------------

#[test]
fn device_rows_connect_away_and_eject() {
    let (mut app, core) = home_window();
    app.devices = vec![
        phone("kdc:here1", "Stand-in Pixel", false, false),
        phone("kdc:away2", "Away Phone", false, true),
        phone("kdc:pixel8", "Pixel 8", true, false),
    ];
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Stand-in Pixel"));
    assert!(ui.has_text("Away Phone"));
    assert!(ui.has_text("Connect"));
    ui.click_text("Pixel 8");
    let msgs = ui.messages();
    assert!(msgs.iter().any(|m| matches!(
        m,
        Message::Places(_, ewe_files::app::PlacesMsg::Device(id)) if id == "kdc:pixel8"
    )));
}

#[test]
fn a_phone_that_is_away_says_so() {
    let (mut app, core) = home_window();
    app.devices = vec![phone("kdc:away2", "Away Phone", false, true)];
    let _ = app.update(&core, Message::Devices(DevMsg::Mount("kdc:away2".into())));
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(
        ui.has_text("Away Phone isn’t in reach. Unlock it and check that it is on the same Wi-Fi.")
    );
}

#[test]
fn a_mounted_device_is_a_crumb_root_and_a_tab_title() {
    let (mut app, core) = home_window();
    app.devices = vec![phone("kdc:pixel8", "Pixel 8", true, false)];
    let root = "/run/user/1000/kdc:pixel8/storage/emulated/0";
    let labels = app.place_labels();
    assert!(
        labels
            .iter()
            .any(|(p, l)| p == Path::new(root) && l == "Pixel 8")
    );
    let roots = app.roots();
    assert_eq!(roots[0].label, "Pixel 8");
    let _ = core;
}

#[test]
fn disconnecting_says_so_and_unmounted_panes_go_home() {
    let (mut app, core) = home_window();
    let root = "/run/user/1000/kdc:pixel8/storage/emulated/0";
    app.devices = vec![phone("kdc:pixel8", "Pixel 8", true, false)];
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::Unmount("kdc:pixel8".into())),
    );
    assert_eq!(
        app.devices_state
            .leaving
            .get("kdc:pixel8")
            .map(PathBuf::as_path),
        Some(Path::new(root))
    );
    let _ = app.update(
        &core,
        event(
            "device-result",
            serde_json::json!({ "id": "kdc:pixel8", "action": "unmount", "ok": true, "path": null }),
        ),
    );
    assert!(app.devices_state.leaving.is_empty());
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Disconnected"));
    assert_eq!(
        devices::panes_inside(&app, Path::new(root)),
        Vec::<PaneId>::new()
    );
}

#[test]
fn a_cancelled_password_dialog_says_nothing() {
    let (mut app, core) = home_window();
    let _ = app.update(
        &core,
        event(
            "device-result",
            serde_json::json!({ "id": "vol:x", "action": "mount", "ok": false, "cancelled": true, "error": "Password dialog cancelled" }),
        ),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(!ui.has_text("Password dialog cancelled"));
}

#[test]
fn connect_to_a_server_switches_the_kind_and_keeps_the_address() {
    let (mut app, core) = home_window();
    let _ = app.update(&core, Message::Devices(DevMsg::Connect(win(&core))));
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::ConnectUri("smb://nas/share".into())),
    );
    {
        let pin = test::dark();
        let mut ui = pin.app(&app, &core);
        assert!(ui.has_text("Connect to a server"));
        assert!(ui.has_text("For example smb://server/share"));
        assert!(ui.has_text("Windows share"));
        ui.click_text("SSH");
        let msgs = ui.messages();
        assert!(msgs.iter().any(|m| matches!(
            m,
            Message::Devices(DevMsg::ConnectScheme(devices::Scheme::Sftp))
        )));
    }
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::ConnectScheme(devices::Scheme::Sftp)),
    );
    {
        let pin = test::dark();
        let mut ui = pin.app(&app, &core);
        assert!(ui.has_text("For example sftp://user@host/folder"));
    }
    let _ = app.update(&core, Message::Devices(DevMsg::ConnectSubmit));
    assert!(app.dialog.is_none());
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Connecting to sftp://nas/share…"));
}

#[test]
fn a_server_asks_for_a_password_and_gets_it() {
    let (mut app, core) = home_window();
    let _ = app.update(
        &core,
        event(
            "mount-ask",
            serde_json::json!({
                "id": 4, "message": "Password required for share “x” on nas",
                "defaultUser": "me", "defaultDomain": "WORKGROUP",
                "needsPassword": true, "needsUsername": true, "needsDomain": true,
                "anonymousOk": true, "canRemember": true,
            }),
        ),
    );
    {
        let pin = test::dark();
        let mut ui = pin.app(&app, &core);
        assert!(ui.has_text("Sign in"));
        assert!(ui.has_text("Password required for share “x” on nas"));
        assert!(ui.has_text("Connect without a name (guest)"));
        assert!(ui.has_text("Remember the password"));
        assert!(ui.has_text("User name"));
        assert!(ui.has_text("Domain"));
    }
    let _ = app.update(
        &core,
        Message::Devices(DevMsg::Credential(devices::Field::Password("pw".into()))),
    );
    match &app.dialog {
        Some(Dialog::Devices(DevicesDialog::Credentials(c))) => {
            assert_eq!(c.password, "pw");
            assert_eq!(c.user, "me");
        }
        d => panic!("{d:?}"),
    }
    let _ = app.update(&core, Message::Devices(DevMsg::CredentialsReply(false)));
    assert!(app.dialog.is_none());
}

#[test]
fn a_question_from_the_server_offers_its_choices() {
    let (mut app, core) = home_window();
    let _ = app.update(
        &core,
        event(
            "mount-question",
            serde_json::json!({ "id": 5, "message": "The identity of host cannot be verified.", "choices": ["Log In Anyway", "Cancel Login"] }),
        ),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("A question from the server"));
    assert!(ui.has_text("Log In Anyway"));
    ui.click_text("Cancel Login");
    let msgs = ui.messages();
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Devices(DevMsg::Answer(Some(1)))))
    );
}

// ---- FileManager1 ------------------------------------------------------------

#[test]
fn show_in_folder_selects_and_show_folders_opens() {
    let items = devices::launch_for(
        "items",
        &[
            PathBuf::from("/home/me/a.png"),
            PathBuf::from("/home/me/b.png"),
            PathBuf::from("/tmp/c"),
        ],
    );
    assert_eq!(items.opens.len(), 2);
    assert_eq!(items.opens[0].folder, PathBuf::from("/home/me"));
    assert_eq!(items.opens[0].select.len(), 2);
    assert!(!items.properties);
    let folders = devices::launch_for("folders", &[PathBuf::from("/home/me/Music")]);
    assert_eq!(folders.opens[0].folder, PathBuf::from("/home/me/Music"));
    assert!(folders.opens[0].select.is_empty());
    let props = devices::launch_for("properties", &[PathBuf::from("/home/me/a.png")]);
    assert!(props.properties);
    assert_eq!(props.opens[0].select, vec![PathBuf::from("/home/me/a.png")]);
}

#[test]
fn an_apps_properties_are_the_apps_not_its_card_files() {
    use ewe_files::view::dialogs::{Msg as DMsg, Shared, props};
    let (mut app, core) = applications(View::Grid);
    let path = PathBuf::from(format!("{APPS}/GIMP.eep"));
    let _ = app.update(
        &core,
        Message::Dialog(DMsg::Open(Dialog::properties(vec![path.clone()]))),
    );
    let stat = ewe_files_core::props::Stat {
        path: path.to_string_lossy().into_owned(),
        name: "GIMP.eep".into(),
        dir: false,
        link: None,
        size: 400,
        mode: 0o100644,
        uid: 1000,
        gid: 1000,
        owner: "me".into(),
        group: "me".into(),
        accessed: T,
        modified: T,
        changed: T,
        links: 1,
        inode: 1,
        device: 1,
        mount: "/".into(),
        free: None,
        total: None,
        mine: true,
    };
    let _ = app.update(
        &core,
        Message::Dialog(DMsg::Props(props::Msg::Stat(Ok(Shared(
            std::sync::Arc::new(stat),
        ))))),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    // the title is the app's name, as its tile says it, never the card's file name
    assert!(!ui.has_text("GIMP.eep"));
    for word in ["About", "Permissions", "Open with", "Size", "Done"] {
        assert!(ui.has_text(word), "{word}");
    }
}
