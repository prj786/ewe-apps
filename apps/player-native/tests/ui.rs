//! ewe Player's window under `ewe::test` (no screen, no GStreamer, no bus): what the
//! start screen and the video view show, what their controls ask, the rules the video
//! player keeps (volume, subtitles and audio tracks by language, tiers, the error page),
//! and opening targets (folders, playlists, links) — 0.8.1's behaviour.

use ewe::iced::{Rectangle, Size};
use ewe::test;
use ewe_player_core::failure::FailureAction;
use ewe_player_core::media::{Kind, MediaItem};
use ewe_player_core::probe::ProbedStream;
use ewe_player_core::support::MediaSupport;
use ewe_player_native::app::{Key, Message, Page};
use ewe_player_native::state::{Fit, Mode, PlayerState, SubSize};
use ewe_player_native::video::session::{Event, StreamInfo};
use ewe_player_native::video::{Menu, Msg};
use ewe_player_native::{Player, video};

fn item(path: &str) -> MediaItem {
    ewe_player_core::media::to_media_item(path).expect("media")
}

fn player() -> Player {
    let mut p = Player::new(PlayerState::default(), Size::new(1280.0, 720.0));
    p.system_language = "en".into();
    p
}

/// A player showing `paths` as its queue (no session: tests start no GStreamer).
fn playing(paths: &[&str]) -> Player {
    let mut p = player();
    let _ = p.play_videos(paths.iter().map(|x| item(x)).collect(), false, Vec::new());
    p
}

fn video(p: &mut Player, msg: Msg) {
    let core = test::core::<Player>();
    let _ = ewe::app::App::update(p, &core, Message::Video(msg));
}

fn stream(id: &str, lang: Option<&str>, title: Option<&str>) -> StreamInfo {
    StreamInfo {
        id: id.into(),
        language: lang.map(Into::into),
        title: title.map(Into::into),
        codec: None,
    }
}

#[test]
fn the_start_screen_offers_what_0_8_1_did() {
    let p = player();
    assert_eq!(p.page(), Page::Start);
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    for words in [
        "ewe Player",
        "Video",
        "Music",
        "Open a video or a song, or drop one here.",
        "Open files…",
        "Open folder…",
        "Open URL…",
    ] {
        assert!(ui.has_text(words), "{words}");
    }
    ui.click_text("Open URL…");
    assert!(
        ui.messages()
            .iter()
            .any(|m| matches!(m, Message::UrlDialog(true)))
    );
}

#[test]
fn the_video_view_draws_the_bar_and_the_title() {
    let mut p = playing(&["/v/Sunrise Timelapse.mp4", "/v/Ocean Waves.webm"]);
    assert_eq!(p.page(), Page::Video);
    p.video.duration = 75.0;
    p.video.time = 30.0;
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    for words in ["Sunrise Timelapse", "1 of 2", "0:30", "1:15", "100 %", "1×"] {
        assert!(ui.has_text(words), "{words}");
    }
    // the time button flips to the remaining time
    ui.click_text("0:30");
    assert!(
        ui.messages()
            .iter()
            .any(|m| matches!(m, Message::Video(Msg::RemainingTime)))
    );
    video(&mut p, Msg::RemainingTime);
    assert_eq!(p.time_label(), "-0:45");
}

#[test]
fn the_narrow_bar_gives_up_the_time_speed_and_picture_buttons() {
    let mut p = playing(&["/v/a.mp4"]);
    p.video.duration = 75.0;
    video(
        &mut p,
        Msg::Stage(Rectangle::new(
            ewe::iced::Point::ORIGIN,
            Size::new(540.0, 400.0),
        )),
    );
    assert!(p.narrow_bar());
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    assert!(!ui.has_text("1:15"), "the time joins ⋯ below 560");
    assert!(!ui.has_text("1×"));
    drop(ui);
    // the mini window keeps its own rules
    p.mini = true;
    assert!(!p.narrow_bar());
}

#[test]
fn volume_mute_fit_and_subtitle_size_are_prefs() {
    let mut p = playing(&["/v/a.mp4"]);
    video(&mut p, Msg::Volume(2.0));
    assert_eq!(p.state.video.volume, 1.5, "150 % at most");
    assert_eq!(p.video.osd.as_deref(), Some("Volume 150 %"));
    video(&mut p, Msg::VolumeBy(-0.05));
    assert!((p.state.video.volume - 1.45).abs() < 1e-9);
    video(&mut p, Msg::ToggleMute);
    assert!(p.state.video.muted);
    assert_eq!(p.video.osd.as_deref(), Some("Muted"));
    video(&mut p, Msg::Fit(Fit::Zoom));
    video(&mut p, Msg::SubSize(SubSize::Huge));
    assert_eq!(
        (p.state.video.fit, p.state.video.sub_size),
        (Fit::Zoom, SubSize::Huge)
    );
    video(&mut p, Msg::SpeedStep(true));
    assert_eq!(p.video.speed, 1.25);
    assert_eq!(p.video.osd.as_deref(), Some("1.25×"));
    video(&mut p, Msg::Rotate);
    video(&mut p, Msg::Rotate);
    assert_eq!(p.video.rotation, 180);
}

#[test]
fn sidecar_subtitles_come_on_by_themselves_only_for_foreign_sound() {
    let dir = tempfile::tempdir().unwrap();
    let v = dir.path().join("Film.mkv");
    std::fs::write(&v, b"x").unwrap();
    std::fs::write(
        dir.path().join("Film.srt"),
        "1\n00:00:01,000 --> 00:00:04,000\nHello\n\n",
    )
    .unwrap();
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../crates/core/tests/fixtures/text");
    std::fs::copy(
        fixtures.join("ru.cp1251.srt"),
        dir.path().join("Film.ru.srt"),
    )
    .unwrap();
    let video_path = v.to_string_lossy().into_owned();
    let tracks = video::read_sidecars(&video_path);
    assert_eq!(tracks.len(), 2);
    let ru = tracks
        .iter()
        .find(|t| t.label == "Русский")
        .expect("the Russian sidecar, by its name");
    match &ru.source {
        video::SubSource::File { encoding, cues, .. } => {
            assert_eq!(encoding, "windows-1251");
            assert!(
                cues.iter()
                    .any(|c| c.text.chars().any(|ch| ('а'..='я').contains(&ch))),
                "read as Cyrillic"
            );
        }
        other => panic!("{other:?}"),
    }
    // the sound in an unknown language: the untagged sidecar comes on
    let mut p = playing(&[&video_path]);
    video(
        &mut p,
        Msg::SidecarsRead(video_path.clone(), tracks.clone()),
    );
    let on = p.video.active_sub.clone().expect("on by itself");
    assert_eq!(
        p.video.subs.iter().find(|t| t.id == on).unwrap().label,
        "Subtitles (SRT)"
    );
    // English sound for an English reader: no subtitles
    let mut p = playing(&[&video_path]);
    p.video.sid = 7;
    video(
        &mut p,
        Msg::Event(
            7,
            Event::Streams {
                video: vec![stream("v", None, None)],
                audio: vec![stream("a", Some("eng"), None)],
                text: vec![],
            },
        ),
    );
    video(&mut p, Msg::SidecarsRead(video_path.clone(), tracks));
    assert_eq!(p.video.active_sub, None);
    // a hand pick stays
    video(&mut p, Msg::Sub(Some(on.clone())));
    assert_eq!(p.video.active_sub.as_ref(), Some(&on));
    video(&mut p, Msg::CycleSubs);
    assert_ne!(p.video.active_sub.as_ref(), Some(&on));
}

#[test]
fn the_preferred_audio_language_picks_the_track_and_the_menu_names_them() {
    let mut p = playing(&["/v/Two Languages.mkv"]);
    p.state.video.audio_language = "ru".into();
    p.video.sid = 3;
    let streams = Event::Streams {
        video: vec![stream("v0", None, None)],
        audio: vec![
            stream("a0", Some("eng"), Some("English")),
            stream("a1", Some("rus"), Some("Commentary")),
        ],
        text: vec![stream("t0", Some("eng"), None)],
    };
    video(&mut p, Msg::Event(3, streams));
    assert_eq!(p.video.active_audio.as_deref(), Some("a1"));
    // an embedded subtitle is a track too ("in the file")
    assert!(
        p.video
            .subs
            .iter()
            .any(|t| t.label == "English" && !t.is_file())
    );
    video(&mut p, Msg::OpenMenu(Menu::Audio));
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    for words in ["English", "Русский · Commentary", "Preferred language"] {
        assert!(ui.has_text(words), "{words}");
    }
}

#[test]
fn the_subtitle_menu_has_every_item() {
    let mut p = playing(&["/v/a.mp4"]);
    video(&mut p, Msg::OpenMenu(Menu::Subs));
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    for words in [
        "Off",
        "Preferred language",
        "Load subtitles…",
        "Subtitle encoding",
        "Size",
        "Position",
    ] {
        assert!(ui.has_text(words), "{words}");
    }
}

#[test]
fn a_file_that_does_not_play_says_why() {
    let mut p = playing(&["/v/Broken.mp4"]);
    let support = MediaSupport {
        libav: true,
        ytdlp: false,
        mpv: false,
    };
    video(
        &mut p,
        Msg::Explained(
            "/v/Broken.mp4".into(),
            Some(Vec::<ProbedStream>::new()),
            support,
            Some(4),
        ),
    );
    let f = p.failure().expect("the error page");
    assert_eq!(f.title, "Cannot play Broken.mp4");
    assert_eq!(f.actions, vec![FailureAction::OpenWith]);
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    assert!(ui.has_text("Cannot play Broken.mp4"));
    assert!(ui.has_text("Open with another app"));
    // a late answer for another file lands nowhere
    let mut q = playing(&["/v/Other.mp4"]);
    video(
        &mut q,
        Msg::Explained("/v/Broken.mp4".into(), None, support, Some(4)),
    );
    assert!(q.failure().is_none());
}

#[test]
fn a_late_session_event_never_lands_on_the_next_file() {
    let mut p = playing(&["/v/a.mp4", "/v/b.mp4"]);
    p.video.sid = 5;
    video(&mut p, Msg::Event(4, Event::Duration(999.0)));
    assert_eq!(p.video.duration, 0.0);
    video(&mut p, Msg::Event(5, Event::Duration(75.0)));
    assert_eq!(p.video.duration, 75.0);
    video(&mut p, Msg::Next);
    assert_eq!(p.video.index, 1);
    assert_eq!(p.video.duration, 0.0, "a fresh start");
}

#[test]
fn keys_reach_the_video_only_when_nothing_covers_it() {
    let mut p = playing(&["/v/a.mp4"]);
    let core = test::core::<Player>();
    let map = ewe::app::App::shortcuts(&p);
    let space = map.dispatch(
        &ewe::iced::keyboard::Key::Named(ewe::iced::keyboard::key::Named::Space),
        Default::default(),
        false,
    );
    assert!(matches!(space, Some(Message::Key(Key::Toggle))));
    let l = map.dispatch(
        &ewe::iced::keyboard::Key::Character("l".into()),
        Default::default(),
        false,
    );
    assert!(matches!(l, Some(Message::Key(Key::Forward10))));
    let ctrl_l = map.dispatch(
        &ewe::iced::keyboard::Key::Character("l".into()),
        ewe::iced::keyboard::Modifiers::CTRL,
        false,
    );
    assert!(matches!(ctrl_l, Some(Message::UrlDialog(true))));
    // with the URL dialog open, R does not rotate the video
    let _ = ewe::app::App::update(&mut p, &core, Message::UrlDialog(true));
    let _ = ewe::app::App::update(&mut p, &core, Message::Key(Key::Rotate));
    assert_eq!(p.video.rotation, 0);
}

#[test]
fn targets_expand_like_open_targets_did() {
    let dir = tempfile::tempdir().unwrap();
    for n in ["b.mkv", "a.MP4", "song.flac", ".hidden.mp4", "notes.txt"] {
        std::fs::write(dir.path().join(n), b"x").unwrap();
    }
    std::fs::write(
        dir.path().join("list.m3u"),
        "#EXTM3U\n#EXTINF:10,Clip\nb.mkv\n#EXTINF:300,A talk\nhttps://example.com/talk\n",
    )
    .unwrap();
    let d = dir.path().to_string_lossy().into_owned();
    let o = ewe_player_native::app::expand(std::slice::from_ref(&d), &[], false);
    let names: Vec<&str> = o.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(
        names,
        vec!["a.MP4", "b.mkv", "song.flac", "list.m3u"]
            .into_iter()
            .filter(|n| !n.ends_with(".m3u"))
            .collect::<Vec<_>>()
    );
    // one file: its folder's other media for "In this folder"
    let one = ewe_player_native::app::expand(&[format!("{d}/b.mkv")], &[], false);
    assert_eq!(one.items.len(), 1);
    assert_eq!(one.folder.len(), 3);
    // a list: its entries, a link's #EXTINF title kept
    let list = ewe_player_native::app::expand(
        &[format!("{d}/list.m3u")],
        &["https://cdn.example.com/x.mp4".into()],
        true,
    );
    assert_eq!(list.items.len(), 3);
    assert_eq!(list.items[1].title.as_deref(), Some("A talk"));
    assert!(list.items[2].remote && list.append);
    assert_eq!(list.items[0].kind, Kind::Video);
    let nothing = ewe_player_native::app::expand(&[format!("{d}/notes.txt")], &[], false);
    assert!(nothing.items.is_empty() && nothing.asked == 1);
}

#[test]
fn songs_go_to_the_music_view_and_enqueue_appends() {
    let mut p = player();
    let core = test::core::<Player>();
    let o = ewe_player_native::app::Opened {
        items: vec![item("/m/a.mp3"), item("/m/b.flac")],
        append: false,
        folder: vec![],
        problems: vec![],
        asked: 2,
    };
    let _ = ewe::app::App::update(&mut p, &core, Message::Opened(Box::new(o)));
    assert_eq!(p.state.mode, Mode::Music);
    // the songs wait for the library (tests/music.rs follows them from there)
    assert_eq!(p.music.waiting(), 1);
    let mut p = playing(&["/v/a.mp4"]);
    let more = ewe_player_native::app::Opened {
        items: vec![item("/v/b.mkv")],
        append: true,
        folder: vec![],
        problems: vec![],
        asked: 1,
    };
    let _ = ewe::app::App::update(&mut p, &core, Message::Opened(Box::new(more)));
    assert_eq!(p.video.queue.len(), 2);
    assert_eq!(p.video.index, 0, "--enqueue does not interrupt");
}

#[test]
fn a_window_without_a_wayland_surface_plays_the_sound_and_says_why() {
    // 0.8.1-port review: the window's handles were not Wayland's → nothing played, no word
    let mut p = playing(&["/v/Sunrise Timelapse.mp4"]);
    assert_eq!(p.video.sid, 0, "no handles yet: nothing starts");
    let core = test::core::<Player>();
    let _ = ewe::app::App::update(&mut p, &core, Message::NoSurface);
    assert!(p.no_surface);
    assert_ne!(p.video.sid, 0, "a session starts, with no host");
    assert_eq!(p.video.no_picture.as_deref(), Some(video::NOT_WAYLAND));
    let mut ui = test::dark().app(&p, &core);
    assert!(ui.has_text(video::NOT_WAYLAND));
}

#[test]
fn the_esc_that_closes_a_bar_menu_does_not_also_leave_fullscreen() {
    // review: libewe's spent key is crate-private; the runtime counts presses instead
    let mut p = playing(&["/v/a.mp4"]);
    p.fullscreen = true;
    let core = test::core::<Player>();
    p.video.menu = Some(Menu::Speed);
    // Esc closes the menu (the widget's on_close), then the same press reaches the map
    video(&mut p, Msg::CloseMenu);
    let t = ewe::app::App::update(&mut p, &core, Message::Key(Key::Escape));
    assert_eq!(
        t.units(),
        0,
        "the press was the menu's: nothing more happens"
    );
    // the next Esc is the window's: it leaves fullscreen
    ewe_player_native::runtime::heard_press();
    let t = ewe::app::App::update(&mut p, &core, Message::Key(Key::Escape));
    assert!(t.units() > 0, "the next press asks to leave fullscreen");
}
