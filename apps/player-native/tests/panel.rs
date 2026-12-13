//! The panel slice under `ewe::test` (no screen, no GStreamer, no bus): the playlist
//! panel (`Playlist.tsx`: play, remove, reorder, "In this folder", Add the whole folder,
//! Add files…, the page under 530 px), the start screen's recents with resume marks,
//! the drop hint and what a drop opens, and 0.8.1's prefs imported once.

use ewe::iced::keyboard::{Key, key::Named};
use ewe::iced::{Point, Rectangle, Size};
use ewe::test;
use ewe_player_core::media::{MediaItem, SavedPosition};
use ewe_player_core::recents::RecentItem;
use ewe_player_native::app::{Message, Opened, Page};
use ewe_player_native::playlist::{Msg, drop::Event};
use ewe_player_native::state::PlayerState;
use ewe_player_native::video::Msg as V;
use ewe_player_native::{Player, start};

fn item(path: &str) -> MediaItem {
    ewe_player_core::media::to_media_item(path).expect("media")
}

fn items(paths: &[&str]) -> Vec<MediaItem> {
    paths.iter().map(|p| item(p)).collect()
}

fn sized(w: f32, h: f32) -> Player {
    let mut p = Player::new(PlayerState::default(), Size::new(w, h));
    p.system_language = "en".into();
    p
}

/// A player with `queue`, `folder` ("In this folder") and the panel open.
fn with_panel(queue: &[&str], folder: &[&str]) -> Player {
    let mut p = sized(1280.0, 720.0);
    let _ = p.play_videos(items(queue), false, items(folder));
    p.state.video.panel = true;
    p
}

fn send(p: &mut Player, m: Message) {
    let core = test::core::<Player>();
    let _ = ewe::app::App::update(p, &core, m);
}

fn panel(p: &mut Player, m: Msg) {
    send(p, Message::Panel(m));
}

fn playing(p: &Player) -> String {
    p.item().map(|i| i.name.clone()).unwrap_or_default()
}

fn names(p: &Player) -> Vec<String> {
    p.video.queue.iter().map(|i| i.name.clone()).collect()
}

const DIR: [&str; 4] = [
    "/v/Broken.mp4",
    "/v/Ocean Waves.webm",
    "/v/Sunrise Timelapse.mp4",
    "/v/Two Languages.mkv",
];

#[test]
fn the_panel_shows_the_queue_the_actions_and_the_folder() {
    let p = with_panel(&["/v/Sunrise Timelapse.mp4"], &DIR);
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    for words in [
        "Playlist",
        "1",
        "Sunrise Timelapse",
        "Add files…",
        "Add the whole folder",
        "In this folder",
        "Broken",
        "Ocean Waves",
        "Two Languages",
    ] {
        assert!(ui.has_text(words), "{words}");
    }
    ui.click_text("Add the whole folder");
    ui.click_text("Add files…");
    let msgs = ui.messages();
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Panel(Msg::AddFolder)))
    );
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Panel(Msg::AddFiles)))
    );

    // the whole folder: the siblings not queued, at the end; nothing reloads
    let mut p = p;
    panel(&mut p, Msg::AddFolder);
    assert_eq!(
        names(&p),
        [
            "Sunrise Timelapse.mp4",
            "Broken.mp4",
            "Ocean Waves.webm",
            "Two Languages.mkv"
        ]
    );
    assert_eq!(playing(&p), "Sunrise Timelapse.mp4");
    let mut ui = test::dark().app(&p, &core);
    assert!(!ui.has_text("Add the whole folder"), "nothing left to add");
}

#[test]
fn a_click_on_a_name_plays_it_and_a_sibling_joins_the_queue() {
    let mut p = with_panel(&["/v/Sunrise Timelapse.mp4"], &DIR);
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    // "Ocean Waves" is a sibling (the queue holds only Sunrise Timelapse)
    ui.click_text("Ocean Waves");
    let msgs = ui.messages();
    let add = msgs
        .iter()
        .find_map(|m| match m {
            Message::Panel(Msg::AddSibling(path)) => Some(path.clone()),
            _ => None,
        })
        .expect("AddSibling");
    assert_eq!(add, "/v/Ocean Waves.webm");
    panel(&mut p, Msg::AddSibling(add.clone()));
    assert_eq!(names(&p), ["Sunrise Timelapse.mp4", "Ocean Waves.webm"]);
    assert_eq!(playing(&p), "Ocean Waves.webm", "queued and played");
    // again: it is queued already, so it is played where it is (no second copy)
    panel(&mut p, Msg::Play(0));
    panel(&mut p, Msg::AddSibling(add));
    assert_eq!(p.video.queue.len(), 2);
    assert_eq!(playing(&p), "Ocean Waves.webm");

    // the queue's own names play their item
    let mut ui = test::dark().app(&p, &core);
    ui.click_text("Sunrise Timelapse");
    assert!(
        ui.messages()
            .iter()
            .any(|m| matches!(m, Message::Panel(Msg::Play(0))))
    );
}

#[test]
fn enter_plays_and_delete_removes_the_focused_row() {
    let p = with_panel(&["/v/a.mp4", "/v/Second Clip.mkv", "/v/c.mp4"], &[]);
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    // a press on the row focuses it without a ring; Delete then removes it
    ui.click_text("Second Clip");
    ui.press(Key::Named(Named::Delete));
    ui.press(Key::Named(Named::Enter));
    let msgs = ui.messages();
    assert!(
        msgs.iter()
            .any(|m| matches!(m, Message::Panel(Msg::Remove(1))))
    );
    assert!(
        msgs.iter()
            .filter(|m| matches!(m, Message::Panel(Msg::Play(1))))
            .count()
            >= 2,
        "the click and Enter both play it"
    );
    // a key with no row focused is not the panel's
    let mut ui = test::dark().app(&p, &core);
    ui.press(Key::Named(Named::Delete));
    assert!(
        !ui.messages()
            .iter()
            .any(|m| matches!(m, Message::Panel(Msg::Remove(_))))
    );
}

#[test]
fn removing_keeps_the_item_playing_or_plays_the_next_and_empty_is_the_start() {
    let mut p = with_panel(&["/v/a.mp4", "/v/b.mp4", "/v/c.mp4"], &[]);
    panel(&mut p, Msg::Play(1));
    assert_eq!(playing(&p), "b.mp4");
    // before the one playing: it keeps playing, one place up
    panel(&mut p, Msg::Remove(0));
    assert_eq!(
        (names(&p), p.video.index),
        (vec!["b.mp4".into(), "c.mp4".into()], 0)
    );
    assert_eq!(playing(&p), "b.mp4");
    // the one playing: the next takes its place and plays
    panel(&mut p, Msg::Remove(0));
    assert_eq!(playing(&p), "c.mp4");
    assert!(p.video.autoplay);
    // the last of the queue playing: the one before it plays
    let mut q = with_panel(&["/v/a.mp4", "/v/b.mp4"], &[]);
    panel(&mut q, Msg::Play(1));
    panel(&mut q, Msg::Remove(1));
    assert_eq!(playing(&q), "a.mp4");
    // nothing left: the start screen
    panel(&mut p, Msg::Remove(0));
    assert!(p.video.queue.is_empty());
    assert_eq!(p.page(), Page::Start);
    // out of range: nothing
    panel(&mut q, Msg::Remove(7));
    assert_eq!(names(&q), ["a.mp4"]);
}

#[test]
fn a_moved_row_takes_the_item_playing_with_it() {
    let mut p = with_panel(&["/v/a.mp4", "/v/b.mp4", "/v/c.mp4", "/v/d.mp4"], &[]);
    panel(&mut p, Msg::Play(1));
    // the one playing moves: the index follows it
    panel(&mut p, Msg::Reorder(1, 3));
    assert_eq!(names(&p), ["a.mp4", "c.mp4", "d.mp4", "b.mp4"]);
    assert_eq!((p.video.index, playing(&p)), (3, "b.mp4".into()));
    // another row moves past it: still the same item
    panel(&mut p, Msg::Reorder(0, 3));
    assert_eq!(names(&p), ["c.mp4", "d.mp4", "b.mp4", "a.mp4"]);
    assert_eq!(playing(&p), "b.mp4");
    panel(&mut p, Msg::Reorder(3, 0));
    assert_eq!(names(&p), ["a.mp4", "c.mp4", "d.mp4", "b.mp4"]);
    assert_eq!(playing(&p), "b.mp4");
    // nonsense moves nothing
    panel(&mut p, Msg::Reorder(9, 0));
    panel(&mut p, Msg::Reorder(2, 2));
    assert_eq!(names(&p), ["a.mp4", "c.mp4", "d.mp4", "b.mp4"]);
}

#[test]
fn add_files_appends_to_the_queue() {
    let mut p = with_panel(&["/v/a.mp4"], &[]);
    let o = Opened {
        items: items(&["/v/b.mkv", "/m/song.mp3"]),
        append: true,
        folder: Vec::new(),
        problems: Vec::new(),
        asked: 2,
    };
    panel(&mut p, Msg::Added(Box::new(o)));
    assert_eq!(names(&p), ["a.mp4", "b.mkv", "song.mp3"]);
    assert_eq!(playing(&p), "a.mp4", "the one playing goes on");
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    assert!(ui.has_text("Added 2 items"));
}

#[test]
fn the_close_button_and_the_bar_button_close_the_panel() {
    let mut p = with_panel(&["/v/a.mp4"], &[]);
    panel(&mut p, Msg::Close);
    assert!(!p.state.video.panel);
    // closing a closed panel does not open it
    panel(&mut p, Msg::Close);
    assert!(!p.state.video.panel);
}

#[test]
fn under_530_the_panel_is_a_page_over_the_video() {
    let mut wide = with_panel(&["/v/a.mp4"], &[]);
    assert!(!wide.panel_is_page());
    let mut narrow = sized(500.0, 600.0);
    let _ = narrow.play_videos(items(&["/v/a.mp4"]), false, Vec::new());
    narrow.state.video.panel = true;
    assert!(narrow.panel_is_page());
    let core = test::core_sized::<Player>(Size::new(500.0, 600.0));
    let mut ui = test::dark().simulator_sized(Size::new(500.0, 600.0), {
        use ewe::app::App;
        narrow.view(&core)
    });
    assert!(ui.has_text("Playlist"));
    drop(ui);
    // the stage under the page has no width: the bar's tiers never see it
    send(
        &mut narrow,
        Message::Video(V::Stage(Rectangle::new(
            Point::ORIGIN,
            Size::new(0.0, 560.0),
        ))),
    );
    assert_eq!(narrow.video.stage.width, 0);
    // a wide window keeps the column beside the stage
    send(
        &mut wide,
        Message::Video(V::Stage(Rectangle::new(
            Point::new(0.0, 40.0),
            Size::new(1280.0 - 296.0 - 1.0, 680.0),
        ))),
    );
    assert!(!wide.narrow_bar());
}

fn recent(path: &str, modified: &str) -> RecentItem {
    RecentItem {
        path: path.into(),
        name: path.rsplit('/').next().unwrap().into(),
        mime: None,
        modified: modified.into(),
    }
}

#[test]
fn recents_show_videos_with_resume_marks_and_songs() {
    let mut p = sized(1280.0, 720.0);
    assert_eq!(p.page(), Page::Start);
    p.state.positions.insert(
        "/v/Sunrise Timelapse.mp4".into(),
        SavedPosition {
            position: 30.0,
            duration: 75.0,
            at: 0.0,
        },
    );
    let list = vec![
        recent("/v/Ocean Waves.webm", "2026-12-13T10:00:00Z"),
        recent("/v/Sunrise Timelapse.mp4", "2026-12-11T10:00:00Z"),
        recent("/m/01 Night Drive.mp3", "2026-12-10T10:00:00Z"),
        recent("/d/notes.txt", "2026-12-09T10:00:00Z"),
    ];
    send(&mut p, Message::Start(start::Msg::Recents(list)));
    assert_eq!(p.start.videos().count(), 2);
    assert_eq!(p.start.songs().count(), 1);
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    for words in [
        "Recent videos",
        "Ocean Waves",
        "Sunrise Timelapse",
        "Continue at 0:30",
        "Recent songs",
        "01 Night Drive",
    ] {
        assert!(ui.has_text(words), "{words}");
    }
    assert!(!ui.has_text("notes"), "not media");
    ui.click_text("Continue at 0:30");
    ui.click_text("01 Night Drive");
    let opened: Vec<String> = ui
        .messages()
        .into_iter()
        .filter_map(|m| match m {
            Message::Start(start::Msg::Open(path)) => Some(path),
            _ => None,
        })
        .collect();
    assert_eq!(
        opened,
        ["/v/Sunrise Timelapse.mp4", "/m/01 Night Drive.mp3"]
    );
    // the tiles' thumbnails are asked for at the tiles' size (six 189 px columns at 1280)
    let wants = ewe_player_native::pictures::wanted(&p);
    assert_eq!(wants.len(), 2);
    assert_eq!(wants[0].source, "/v/Ocean Waves.webm");
    assert_eq!((wants[0].width, wants[0].height), (173, 98));
    // one that failed is an answer: the glyph stays and it is not asked for again
    send(&mut p, Message::Picture(wants[0].key(), None));
    assert!(p.pictures.answered(&wants[0]));
    assert!(p.picture(&wants[0]).is_none());
    assert_eq!(ewe_player_native::pictures::wanted(&p).len(), 1);
    // one that came is the tile's
    let h = ewe::iced::widget::image::Handle::from_rgba(1, 1, vec![0, 0, 0, 255]);
    send(&mut p, Message::Picture(wants[1].key(), Some(h)));
    assert!(p.picture(&wants[1]).is_some());
    assert!(ewe_player_native::pictures::wanted(&p).is_empty());
}

#[test]
fn only_eight_songs_and_no_sections_without_recents() {
    let mut p = sized(1280.0, 720.0);
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    assert!(!ui.has_text("Recent videos") && !ui.has_text("Recent songs"));
    drop(ui);
    let list = (1..=12)
        .map(|i| recent(&format!("/m/Song {i:02}.flac"), "2026-12-10T10:00:00Z"))
        .collect();
    send(&mut p, Message::Start(start::Msg::Recents(list)));
    let mut ui = test::dark().app(&p, &core);
    assert!(ui.has_text("Song 08"));
    assert!(!ui.has_text("Song 09"));
    assert!(!ui.has_text("Recent videos"));
}

#[test]
fn a_drag_over_the_window_says_drop_to_play_and_the_drop_opens_it() {
    let mut p = with_panel(&["/v/a.mp4"], &[]);
    send(&mut p, Message::Drop(Event::Hover(true)));
    assert!(p.dropping);
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    assert!(ui.has_text("Drop to play"));
    drop(ui);
    send(&mut p, Message::Drop(Event::Hover(false)));
    assert!(!p.dropping);
    // on the start screen too
    let mut s = sized(1280.0, 720.0);
    send(&mut s, Message::Drop(Event::Hover(true)));
    let mut ui = test::dark().app(&s, &core);
    assert!(ui.has_text("Drop to play") && ui.has_text("ewe Player"));
    drop(ui);
    // the drop: the hint goes; what it carries opens (on a worker: `open_targets`)
    send(
        &mut s,
        Message::Drop(Event::Dropped {
            paths: vec!["/v/a.mp4".into()],
            urls: vec!["https://example.org/watch".into()],
        }),
    );
    assert!(!s.dropping);
    // what the worker makes of a drop: a file and a link, a new queue
    let o = ewe_player_native::app::expand(
        &["/nonexistent/a.mp4".to_string()],
        &["https://example.org/a.mp4".to_string()],
        false,
    );
    assert!(!o.append);
    assert!(o.items.iter().any(|i| i.remote));
}

#[test]
fn the_import_reads_a_webkit_store_once() {
    use ewe::ewe_desktop::state::AppState;
    use ewe_player_native::import::{Outcome, load_in};
    let tmp = tempfile::tempdir().unwrap();
    // the store 0.8.1 leaves (WebKitGTK 4.1): ItemTable, the value in UTF-16LE
    let old = tmp.path().join("share/ewe-player");
    std::fs::create_dir_all(old.join("localstorage")).unwrap();
    let store = old.join("localstorage/tauri_localhost_0.localstorage");
    std::fs::copy(fixture(), &store).unwrap();
    let app = AppState::at(tmp.path().join("state/ewe-player-next"));
    let (s, outcome) = load_in(&app, &old);
    assert_eq!(outcome, Outcome::Imported(store));
    assert!(s.video.panel, "0.8.1 had the panel open");
    let pos = s
        .positions
        .get("/home/u/Videos/Sunrise Timelapse.mp4")
        .expect("the resume mark");
    assert!((pos.position - 10.256).abs() < 0.01 && pos.duration == 75.0);
    // and the start screen shows it
    let mut p = sized(1280.0, 720.0);
    p.state = s;
    send(
        &mut p,
        Message::Start(start::Msg::Recents(vec![recent(
            "/home/u/Videos/Sunrise Timelapse.mp4",
            "2026-12-11T10:00:00Z",
        )])),
    );
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    assert!(ui.has_text("Continue at 0:10"));
    // once
    assert_eq!(load_in(&app, &old).1, Outcome::Own);
}

/// A localStorage file as 0.8.1 wrote it in a fixture home (2026-12-13: `--scene=playlist`
/// and 14 s of Sunrise Timelapse), its home folder renamed to `/home/u`.
fn fixture() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/ewe-player-0.8.1.localstorage")
}
