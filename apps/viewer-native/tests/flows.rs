//! ewe Viewer's flows under ewe::test: the start screen, tabs and their keys,
//! the launch flags reaching each view, the PDF view's paging, zoom, find and
//! memory — with no task run (the simulator never runs them).

use std::path::PathBuf;

use ewe::iced::Size;
use ewe::iced::keyboard::{Key, Modifiers, key::Named};
use ewe::test;
use ewe_viewer_core::files::RecentDoc;
use ewe_viewer_next::app::{Message, TabMsg, View, Viewer};
use ewe_viewer_next::view::pdf::{self, Mode, Side, Zoom};

const SIZE: Size = Size::new(1280.0, 720.0);

fn core() -> ewe::app::Core {
    test::core::<Viewer>()
}

fn key(app: &mut Viewer, k: Key, letter: Option<char>, mods: Modifiers) {
    let _ = ewe::app::App::update(app, &core(), Message::Key(k, letter, mods, false));
}

fn ch(c: &str) -> Key {
    Key::Character(c.into())
}

#[test]
fn the_start_screen_offers_open_and_the_recent_documents() {
    let pin = test::dark();
    let mut app = Viewer::new(SIZE);
    app.recents = vec![RecentDoc {
        path: "/tmp/guide.pdf".into(),
        name: "guide.pdf".into(),
        mime: Some("application/pdf".into()),
        opened: 0,
        size: 35_848,
    }];
    let core = core();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Open a document"));
    assert!(ui.has_text("Recent"));
    assert!(ui.has_text("guide.pdf"));
    assert!(ui.has_text("PDF · 35.8 KB"));
    ui.click_text("Open…");
    assert!(matches!(ui.messages().last(), Some(Message::Browse)));
}

#[test]
fn files_open_in_tabs_and_the_keys_move_between_them() {
    let mut app = Viewer::new(SIZE);
    let a = PathBuf::from("/tmp/a.pdf");
    let b = PathBuf::from("/tmp/b.png");
    let c = PathBuf::from("/tmp/c.rs");
    let _ = app.open(vec![a.clone(), b.clone(), c.clone()], Vec::new());
    assert_eq!(app.tabs.len(), 3);
    assert_eq!(app.current().unwrap().path, a, "the first new tab is shown");
    assert!(matches!(app.tabs[0].view, View::Pdf(_)));
    assert!(matches!(app.tabs[1].view, View::Image(_)));
    assert!(matches!(app.tabs[2].view, View::Text(_)));
    // a path already open selects its tab, no second tab
    let _ = app.open(vec![c.clone()], Vec::new());
    assert_eq!(app.tabs.len(), 3);
    assert_eq!(app.current().unwrap().path, c);
    key(&mut app, Key::Named(Named::Tab), None, Modifiers::CTRL);
    assert_eq!(app.current().unwrap().path, a, "Ctrl+Tab wraps around");
    key(
        &mut app,
        Key::Named(Named::Tab),
        None,
        Modifiers::CTRL | Modifiers::SHIFT,
    );
    assert_eq!(app.current().unwrap().path, c);
    key(&mut app, ch("2"), Some('2'), Modifiers::CTRL);
    assert_eq!(app.current().unwrap().path, b, "Ctrl+2");
    key(&mut app, ch("9"), Some('9'), Modifiers::CTRL);
    assert_eq!(app.current().unwrap().path, c, "Ctrl+9 is the last tab");
    key(&mut app, ch("w"), Some('w'), Modifiers::CTRL);
    assert_eq!(app.tabs.len(), 2);
    assert_eq!(app.current().unwrap().path, b, "the neighbour is shown");
    // a file that is not there closes its tab with a toast
    let id = app.tabs[0].id;
    let _ = ewe::app::App::update(&mut app, &core(), Message::Missing(id));
    assert_eq!(app.tabs.len(), 1);
}

#[test]
fn the_header_names_the_tabs_and_the_window_title_follows() {
    let pin = test::light();
    let mut app = Viewer::new(SIZE);
    let _ = app.open(
        vec!["/tmp/notes.md".into(), "/tmp/photo.jpg".into()],
        Vec::new(),
    );
    assert_eq!(ewe::app::App::title(&app), "notes.md — ewe Viewer");
    let core = core();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("notes.md"));
    assert!(ui.has_text("photo.jpg"));
    ui.click_text("photo.jpg");
    assert!(matches!(ui.messages().last(), Some(Message::Select(_))));
}

fn pdf_tab(app: &mut Viewer, flags: &[&str], pages: usize) -> u64 {
    let flags = flags.iter().map(|s| s.to_string()).collect();
    let _ = app.open(vec!["/tmp/guide.pdf".into()], flags);
    let id = app.current().unwrap().id;
    let info = pdf::engine::Info {
        sizes: vec![(595.0, 842.0); pages],
        meta: ewe_poppler::Meta {
            title: Some("The shepherd's guide".into()),
            ..Default::default()
        },
        outline: Vec::new(),
    };
    let _ = ewe::app::App::update(
        app,
        &core(),
        Message::Tab(
            id,
            Box::new(TabMsg::Pdf(pdf::Msg::Opened(Box::new(Ok(info))))),
        ),
    );
    id
}

fn pdf_of(app: &Viewer) -> &pdf::PdfView {
    match &app.current().unwrap().view {
        View::Pdf(v) => v,
        _ => panic!("not a PDF tab"),
    }
}

#[test]
fn pdf_launch_flags_set_the_page_zoom_mode_sidebar_and_night() {
    let mut app = Viewer::new(SIZE);
    pdf_tab(
        &mut app,
        &[
            "--page=5",
            "--zoom=page-fit",
            "--mode=two",
            "--sidebar=contents",
            "--night",
        ],
        12,
    );
    let v = pdf_of(&app);
    assert_eq!(v.page, 4);
    assert_eq!(v.zoom, Zoom::PageFit);
    assert_eq!(v.mode, Mode::Two);
    assert_eq!(v.side, Side::Outline);
    assert!(v.night);
    assert_eq!(
        app.current().unwrap().title,
        "The shepherd's guide",
        "the PDF's Title names the tab"
    );
    // where you are is remembered (page, zoom, mode)
    let p = app
        .memory
        .position(std::path::Path::new("/tmp/guide.pdf"))
        .unwrap();
    assert_eq!(
        (p.page, p.zoom.as_deref(), p.mode.as_deref()),
        (Some(5), Some("page-fit"), Some("two"))
    );
}

#[test]
fn pdf_keys_page_zoom_and_rotate() {
    let mut app = Viewer::new(SIZE);
    pdf_tab(&mut app, &["--zoom=1.5"], 10);
    assert_eq!(pdf_of(&app).zoom, Zoom::Factor(1.5));
    key(&mut app, ch("j"), Some('j'), Modifiers::empty());
    key(&mut app, ch("j"), Some('j'), Modifiers::empty());
    assert_eq!(pdf_of(&app).page, 2);
    key(&mut app, Key::Named(Named::End), None, Modifiers::empty());
    assert_eq!(pdf_of(&app).page, 9);
    key(&mut app, ch("k"), Some('k'), Modifiers::empty());
    assert_eq!(pdf_of(&app).page, 8);
    key(&mut app, Key::Named(Named::Home), None, Modifiers::empty());
    assert_eq!(pdf_of(&app).page, 0);
    key(&mut app, ch("+"), None, Modifiers::empty());
    assert_eq!(pdf_of(&app).zoom, Zoom::Factor(1.75), "the next zoom step");
    key(&mut app, ch("w"), Some('w'), Modifiers::empty());
    assert_eq!(pdf_of(&app).zoom, Zoom::PageWidth);
    key(&mut app, ch("r"), Some('r'), Modifiers::empty());
    assert_eq!(pdf_of(&app).rotation, 90);
    key(&mut app, ch("R"), Some('r'), Modifiers::SHIFT);
    assert_eq!(pdf_of(&app).rotation, 0);
    key(&mut app, ch("t"), Some('t'), Modifiers::empty());
    assert_eq!(pdf_of(&app).side, Side::Thumbs);
    key(&mut app, ch("i"), Some('i'), Modifiers::empty());
    assert!(pdf_of(&app).night);
    assert!(app.settings.pdf_night, "night mode is a setting");
}

#[test]
fn ctrl_and_the_wheel_zoom_the_pdf() {
    use ewe::iced::mouse::{self, ScrollDelta};
    let mut app = Viewer::new(SIZE);
    let id = pdf_tab(&mut app, &["--zoom=1.5"], 10);
    let send = |app: &mut Viewer, m: pdf::Msg| {
        let _ = ewe::app::App::update(app, &core(), Message::Tab(id, Box::new(TabMsg::Pdf(m))));
    };
    // no Ctrl: the wheel is the strip's (it scrolls), nothing zooms
    let wheel = |y: f32| {
        ewe::iced::Event::Mouse(mouse::Event::WheelScrolled {
            delta: ScrollDelta::Lines { x: 0.0, y },
        })
    };
    let core = core();
    {
        let mut ui = test::dark().app(&app, &core);
        ui.point_at(500.0, 400.0);
        ui.simulate([wheel(1.0)]);
        assert!(!ui.messages().iter().any(|m| matches!(
            m,
            Message::Tab(_, t) if matches!(**t, TabMsg::Pdf(pdf::Msg::ZoomWheel(_)))
        )));
    }
    // Ctrl held: the layer over the strip takes the wheel
    send(&mut app, pdf::Msg::Ctrl(true));
    let msgs = {
        let mut ui = test::dark().app(&app, &core);
        ui.point_at(500.0, 400.0);
        ui.simulate([wheel(1.0)]);
        ui.messages()
    };
    let zooms: Vec<_> = msgs
        .into_iter()
        .filter(|m| {
            matches!(m, Message::Tab(_, t) if matches!(**t, TabMsg::Pdf(pdf::Msg::ZoomWheel(_))))
        })
        .collect();
    assert_eq!(zooms.len(), 1, "the wheel went to the zoom, not the strip");
    for m in zooms {
        let _ = ewe::app::App::update(&mut app, &core, m);
    }
    assert_eq!(pdf_of(&app).zoom, Zoom::Factor(1.75), "up zooms in a step");
    send(
        &mut app,
        pdf::Msg::ZoomWheel(ScrollDelta::Lines { x: 0.0, y: -1.0 }),
    );
    send(
        &mut app,
        pdf::Msg::ZoomWheel(ScrollDelta::Lines { x: 0.0, y: -1.0 }),
    );
    assert_eq!(pdf_of(&app).zoom, Zoom::Factor(1.25), "down zooms out");
    send(&mut app, pdf::Msg::Ctrl(false));
    assert!(!pdf_of(&app).ctrl);
}

#[test]
fn pdf_find_walks_its_hits_and_esc_closes_it() {
    let mut app = Viewer::new(SIZE);
    let id = pdf_tab(&mut app, &["--find=shepherd"], 12);
    let hits = pdf::engine::Hits {
        hits: vec![
            (
                1,
                vec![ewe_poppler::Rect {
                    x0: 72.0,
                    y0: 100.0,
                    x1: 140.0,
                    y1: 112.0,
                }],
            ),
            (
                4,
                vec![ewe_poppler::Rect {
                    x0: 72.0,
                    y0: 300.0,
                    x1: 140.0,
                    y1: 312.0,
                }],
            ),
            (
                8,
                vec![ewe_poppler::Rect {
                    x0: 72.0,
                    y0: 500.0,
                    x1: 140.0,
                    y1: 512.0,
                }],
            ),
        ],
    };
    // the search the flag started is the second (the first search is seq 1)
    let _ = ewe::app::App::update(
        &mut app,
        &core(),
        Message::Tab(id, Box::new(TabMsg::Pdf(pdf::Msg::Found(1, Some(hits))))),
    );
    assert_eq!(pdf_of(&app).page, 1, "the first hit is shown");
    let pin = test::dark();
    let core = core();
    {
        let mut ui = pin.app(&app, &core);
        assert!(ui.has_text("1 of 3"));
    }
    let _ = ewe::app::App::update(
        &mut app,
        &core,
        Message::Tab(id, Box::new(TabMsg::Pdf(pdf::Msg::FindNext(false)))),
    );
    assert_eq!(pdf_of(&app).page, 4);
    let _ = ewe::app::App::update(
        &mut app,
        &core,
        Message::Tab(id, Box::new(TabMsg::Pdf(pdf::Msg::FindNext(true)))),
    );
    let _ = ewe::app::App::update(
        &mut app,
        &core,
        Message::Tab(id, Box::new(TabMsg::Pdf(pdf::Msg::FindNext(true)))),
    );
    assert_eq!(
        pdf_of(&app).page,
        8,
        "back past the first wraps to the last"
    );
    key(
        &mut app,
        Key::Named(Named::Escape),
        None,
        Modifiers::empty(),
    );
    let pin = test::dark();
    let mut ui = pin.app(&app, &core);
    assert!(!ui.has_text("1 of 3"), "Esc closed the find bar");
}

#[test]
fn the_pdf_bar_folds_with_the_window() {
    for (width, has_modes, has_of) in [
        (1280.0, true, true),
        (700.0, false, true),
        (420.0, false, false),
    ] {
        let pin = test::dark();
        let mut app = Viewer::new(Size::new(width, 720.0));
        pdf_tab(&mut app, &[], 12);
        let core = core();
        let mut ui = pin.app(&app, &core);
        assert_eq!(ui.has_text("Two pages"), has_modes, "width {width}");
        assert_eq!(ui.has_text("of 12"), has_of, "width {width}");
    }
}

#[test]
fn picture_and_text_flags() {
    let mut app = Viewer::new(SIZE);
    let flags = vec![
        "--info".to_string(),
        "--slideshow".to_string(),
        "--zoom=200".to_string(),
    ];
    let _ = app.open(vec!["/tmp/pic.jpg".into()], flags);
    match &app.current().unwrap().view {
        View::Image(v) => {
            assert!(v.info && v.slideshow && v.fit);
        }
        _ => panic!("a picture"),
    }
    let _ = app.open(
        vec!["/tmp/notes-ru.txt".into()],
        vec!["--encoding=windows-1251".into()],
    );
    match &app.current().unwrap().view {
        View::Text(v) => assert_eq!(v.chosen.as_deref(), Some("windows-1251")),
        _ => panic!("text"),
    }
    let _ = app.open(vec!["/tmp/README.md".into()], vec!["--source".into()]);
    match &app.current().unwrap().view {
        View::Text(v) => assert!(v.markdown && v.source),
        _ => panic!("markdown"),
    }
    // what the Viewer does not show itself opens the "cannot show this" page
    let _ = app.open(vec!["/tmp/letter.odt".into()], Vec::new());
    assert!(matches!(app.current().unwrap().view, View::Other(_)));
}
