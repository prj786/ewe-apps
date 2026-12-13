//! ewe Player's music side: the engine against real GStreamer (a fake sink: nothing is
//! heard), the scan of a generated library (tags, covers beside the songs and in them,
//! the index Shaun reads, the incremental rescan), the views and their rules (sort,
//! search, the pages, the narrow tiers), the queue and the gapless plan, playlists
//! saved and read back, and MPRIS for music on a private bus — 0.8.1's behaviour
//! (`MusicView.tsx`, `audio.ts`, `music.ts`).

use std::path::Path;
use std::sync::mpsc;
use std::sync::{Arc, Once};
use std::time::{Duration, Instant};

use ewe::iced::Size;
use ewe::test;
use ewe_player_core::library::Track;
use ewe_player_core::media::{MediaItem, RepeatMode};
use ewe_player_native::Player;
use ewe_player_native::app::{Key, Message, Page};
use ewe_player_native::music::art::{self, Want};
use ewe_player_native::music::engine::{self, Engine, Event};
use ewe_player_native::music::library::{self, Catalog};
use ewe_player_native::music::{List, Msg, Nav, View, nav_for, playlists};
use ewe_player_native::state::{Mode, MusicView, PlayerState};

static SETUP: Once = Once::new();

/// Every test's first call: the environment set once, before any test starts a
/// thread (GStreamer reads it): no sound, and the caches, data and state of a
/// throwaway home — never the person's.
fn setup() {
    SETUP.call_once(|| {
        // cargo's scratch folder for this package's tests: kept between runs, so
        // GStreamer's registry is built once and not on every run (seconds)
        let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join("ewe-player-music");
        let _ = std::fs::create_dir_all(&root);
        // SAFETY: inside the Once, before any test of this binary does anything else
        unsafe {
            std::env::set_var("EWE_PLAYER_AUDIO", "fake");
            std::env::set_var("ICED_TEST_BACKEND", "tiny-skia");
            std::env::set_var("XDG_CACHE_HOME", root.join("cache"));
            std::env::set_var("XDG_DATA_HOME", root.join("data"));
            std::env::set_var("XDG_STATE_HOME", root.join("state"));
            std::env::set_var(
                "GST_PLUGIN_FEATURE_RANK",
                "pulsesink:NONE,alsasink:NONE,pipewiresink:NONE",
            );
            std::env::set_var("GST_REGISTRY", root.join("gst-registry.bin"));
        }
    });
}

/// A WAV of `secs` seconds of a tone (16-bit mono, 44.1 kHz).
fn wav(path: &Path, secs: f64, freq: f64) {
    let rate = 44100u32;
    let n = (secs * rate as f64) as u32;
    let mut data = Vec::with_capacity(n as usize * 2);
    for i in 0..n {
        let v = (i as f64 / rate as f64 * freq * std::f64::consts::TAU).sin() * 8000.0;
        data.extend_from_slice(&(v as i16).to_le_bytes());
    }
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&(data.len() as u32).to_le_bytes());
    b.extend_from_slice(&data);
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).unwrap();
    }
    std::fs::write(path, b).unwrap();
}

/// A tagged song (ID3v2 in a WAV, as lofty writes it), with an embedded front cover
/// when `picture` is given.
fn song(path: &Path, title: &str, artist: &str, album: &str, n: u32, picture: Option<Vec<u8>>) {
    use lofty::config::WriteOptions;
    use lofty::picture::{MimeType, Picture, PictureType};
    use lofty::tag::{Accessor, ItemKey, Tag, TagExt, TagType};
    wav(path, 0.3, 440.0);
    let mut tag = Tag::new(TagType::Id3v2);
    tag.set_title(title.into());
    tag.set_artist(artist.into());
    tag.set_album(album.into());
    tag.set_track(n);
    tag.insert_text(ItemKey::RecordingDate, "2024".into());
    if let Some(bytes) = picture {
        tag.push_picture(Picture::new_unchecked(
            PictureType::CoverFront,
            Some(MimeType::Png),
            None,
            bytes,
        ));
    }
    tag.save_to_path(path, WriteOptions::default()).unwrap();
}

fn png(side: u32, rgb: [u8; 3]) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(side, side, image::Rgb(rgb));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn track(path: &str, artist: &str, album: &str, n: u32, title: &str) -> Track {
    Track {
        path: path.into(),
        mtime: 0.0,
        size: 0,
        title: title.into(),
        artist: artist.into(),
        album: album.into(),
        album_artist: String::new(),
        track: Some(n),
        disc: None,
        year: Some(2024),
        duration: Some(30.0),
        genre: String::new(),
        cover: false,
    }
}

/// Three artists, four albums, eight songs (the shots' library in miniature).
fn library() -> Catalog {
    let tracks = vec![
        track(
            "/m/q/nd/1.mp3",
            "The Quiet Hours",
            "Night Drive",
            1,
            "Night Drive",
        ),
        track(
            "/m/q/nd/2.mp3",
            "The Quiet Hours",
            "Night Drive",
            2,
            "City Lights",
        ),
        track(
            "/m/q/nd/3.mp3",
            "The Quiet Hours",
            "Night Drive",
            3,
            "Last Train",
        ),
        track(
            "/m/q/mo/1.flac",
            "The Quiet Hours",
            "Morning",
            1,
            "First Light",
        ),
        track("/m/q/mo/2.flac", "The Quiet Hours", "Morning", 2, "Coffee"),
        track("/m/n/mt/1.ogg", "Nino Beridze", "Mtebi", 1, "მთები"),
        track("/m/n/mt/2.ogg", "Nino Beridze", "Mtebi", 2, "Tbilisi"),
        track("/m/v/f/1.mp3", "Anna Field", "", 1, "Rain"),
    ];
    Catalog::build(
        vec!["/m".into()],
        tracks,
        vec!["/m/Playlists/Road Trip.m3u".into()],
        false,
    )
}

fn player_sized(size: Size) -> Player {
    setup();
    let mut p = Player::new(PlayerState::default(), size);
    p.state.mode = Mode::Music;
    p
}

fn player() -> Player {
    player_sized(Size::new(1280.0, 720.0))
}

fn send(p: &mut Player, msg: Msg) {
    let core = test::core::<Player>();
    let _ = ewe::app::App::update(p, &core, Message::Music(msg));
}

/// A player in the music view with `library()` in.
fn with_library(size: Size) -> Player {
    let mut p = player_sized(size);
    send(&mut p, Msg::Library(Arc::new(library()), true));
    p
}

fn titles(p: &Player) -> Vec<String> {
    p.music.queue.iter().map(|t| t.title.clone()).collect()
}

// ---------------------------------------------------------------------------
// The engine
// ---------------------------------------------------------------------------

fn engine() -> (Engine, mpsc::Receiver<Event>) {
    setup();
    let (tx, rx) = mpsc::channel();
    let tx = std::sync::Mutex::new(tx);
    let e = Engine::new(Arc::new(move |ev| {
        let _ = tx.lock().unwrap().send(ev);
    }));
    (e, rx)
}

/// Events until `until` matches (or the time runs out).
fn wait_for(rx: &mpsc::Receiver<Event>, secs: f64, until: impl Fn(&Event) -> bool) -> Vec<Event> {
    let end = Instant::now() + Duration::from_secs_f64(secs);
    let mut seen = Vec::new();
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(e) => {
                let done = until(&e);
                seen.push(e);
                if done {
                    break;
                }
            }
            Err(_) => break,
        }
    }
    seen
}

fn s(p: &Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn gapless_the_next_song_follows_with_no_hole() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    let b = dir.path().join("b.wav");
    let c = dir.path().join("c.wav");
    wav(&a, 2.0, 440.0);
    wav(&b, 1.5, 550.0);
    wav(&c, 1.2, 660.0);
    let (e, rx) = engine();
    let (ta, tb, tc) = (
        engine::next_token(),
        engine::next_token(),
        engine::next_token(),
    );
    // what the app does: the song, the next one planned; after each start the plan
    // moves on (a token already handed over is never handed over again)
    e.load(s(&a), ta, true, &[(s(&b).into(), tb)]);
    let seen = wait_for(&rx, 8.0, |ev| matches!(ev, Event::Started(t) if *t == ta));
    assert!(seen.contains(&Event::Started(ta)), "{seen:?}");
    let t0 = Instant::now();
    e.set_upcoming(&[(s(&b).into(), tb), (s(&c).into(), tc)]);
    let seen = wait_for(&rx, 8.0, |ev| matches!(ev, Event::Started(t) if *t == tb));
    let at_b = t0.elapsed().as_secs_f64();
    assert!(seen.contains(&Event::Started(tb)), "{seen:?}");
    assert!(
        !seen.iter().any(|ev| matches!(ev, Event::Ended(_))),
        "no end between two songs: {seen:?}"
    );
    assert!(
        at_b > 1.7,
        "b starts when a ends ({at_b:.2} s), not when a's file was read"
    );
    e.set_upcoming(&[(s(&c).into(), tc)]);
    let seen = wait_for(&rx, 8.0, |ev| matches!(ev, Event::Ended(_)));
    let positions: Vec<f64> = seen
        .iter()
        .filter_map(|ev| match ev {
            Event::Position(t, p) if *t == tb => Some(*p),
            _ => None,
        })
        .collect();
    assert!(
        !positions.is_empty() && positions.iter().all(|p| *p < 1.6),
        "b's positions are b's own: {positions:?}"
    );
    assert!(seen.contains(&Event::Started(tc)), "{seen:?}");
    assert_eq!(
        seen.iter()
            .filter(|ev| matches!(ev, Event::Started(_)))
            .count(),
        1,
        "c once: {seen:?}"
    );
    assert_eq!(seen.last(), Some(&Event::Ended(tc)), "{seen:?}");
    let took = t0.elapsed().as_secs_f64();
    let gap = e.max_gap();
    eprintln!(
        "three songs (4.7 s) in {took:.2} s, {} buffers, largest hole {gap:?}",
        e.buffers()
    );
    assert!(e.buffers() > 10);
    assert!(gap < Duration::from_millis(1), "gapless: {gap:?}");
    // the songs follow each other in real time (a busy test machine adds a little)
    assert!(took < 4.7 + 1.5, "{took}");
}

#[test]
fn the_engine_pauses_seeks_and_says_what_broke() {
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a.wav");
    wav(&a, 3.0, 440.0);
    let broken = dir.path().join("broken.mp3");
    std::fs::write(&broken, b"not a song at all, not even close").unwrap();
    let (e, rx) = engine();
    let t = engine::next_token();
    e.load(s(&a), t, false, &[]);
    let seen = wait_for(&rx, 15.0, |ev| matches!(ev, Event::Duration(..)));
    assert!(
        seen.iter()
            .any(|ev| matches!(ev, Event::Duration(x, d) if *x == t && (*d - 3.0).abs() < 0.1)),
        "{seen:?}"
    );
    assert!(
        !seen.contains(&Event::Playing(true)),
        "loaded paused: {seen:?}"
    );
    e.seek(2.0);
    e.play();
    let seen = wait_for(
        &rx,
        5.0,
        |ev| matches!(ev, Event::Position(_, p) if *p >= 2.0),
    );
    assert!(seen.contains(&Event::Playing(true)), "{seen:?}");
    e.pause();
    let seen = wait_for(&rx, 5.0, |ev| matches!(ev, Event::Playing(false)));
    assert!(seen.contains(&Event::Playing(false)), "{seen:?}");
    let tb = engine::next_token();
    e.load(s(&broken), tb, true, &[]);
    let seen = wait_for(&rx, 5.0, |ev| matches!(ev, Event::Error { .. }));
    assert!(
        seen.iter()
            .any(|ev| matches!(ev, Event::Error { token, .. } if *token == tb)),
        "{seen:?}"
    );
}

// ---------------------------------------------------------------------------
// The library: scan, index, covers
// ---------------------------------------------------------------------------

#[test]
fn a_generated_library_scans_with_tags_covers_and_an_incremental_rescan() {
    setup();
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Music");
    let a = root.join("Band/Album");
    song(&a.join("01 - Song.wav"), "Song", "Band", "Album", 1, None);
    song(&a.join("02 - Other.wav"), "Other", "Band", "Album", 2, None);
    std::fs::write(a.join("cover.png"), png(40, [200, 60, 20])).unwrap();
    let solo = root.join("Solo/Single");
    song(
        &solo.join("x.wav"),
        "Embedded",
        "Solo",
        "Single",
        1,
        Some(png(30, [10, 120, 200])),
    );
    std::fs::create_dir_all(root.join("Loose")).unwrap();
    std::fs::write(root.join("Loose/12. Twelve.mp3"), b"no mp3 here").unwrap();
    std::fs::create_dir_all(root.join("Playlists")).unwrap();
    std::fs::write(
        root.join("Playlists/Mix.m3u"),
        "#EXTM3U\n../Band/Album/01 - Song.wav\n",
    )
    .unwrap();

    let roots = vec![root.clone()];
    let c = library::scan(&roots, &[]);
    assert!(c.loaded && !c.scanning);
    assert_eq!(c.tracks.len(), 4, "{:?}", c.tracks);
    let names: Vec<&str> = c.tracks.iter().map(|t| t.title.as_str()).collect();
    // "" (the loose song: no artist) sorts first, then Band, then Solo
    assert_eq!(names, ["Twelve", "Song", "Other", "Embedded"]);
    assert_eq!(c.albums.len(), 3);
    assert_eq!(c.artists.len(), 3);
    assert_eq!(c.playlists.len(), 1);
    let song_t = &c.tracks[c.find(s(&a.join("01 - Song.wav"))).unwrap()];
    assert_eq!(
        (song_t.artist.as_str(), song_t.track, song_t.year),
        ("Band", Some(1), Some(2024))
    );
    assert!(song_t.cover, "a cover.png beside it counts");
    assert!(song_t.duration.unwrap() > 0.2);
    let embedded = &c.tracks[c.find(s(&solo.join("x.wav"))).unwrap()];
    assert!(embedded.cover, "an embedded picture counts");
    let loose = &c.tracks[0];
    assert!(!loose.cover && loose.duration.is_none());

    // the index: the same file and shape the Tauri Player wrote (Shaun reads it)
    let index = ewe_player_core::library::index_path();
    let json: serde_json::Value = serde_json::from_slice(&std::fs::read(&index).unwrap()).unwrap();
    assert_eq!(json["version"], 1);
    assert_eq!(json["tracks"].as_array().unwrap().len(), 4);
    assert!(
        json["tracks"][0].get("albumArtist").is_some(),
        "camelCase fields"
    );
    assert_eq!(json["playlists"].as_array().unwrap().len(), 1);
    let read = library::read_index(&roots);
    assert_eq!(read.tracks, c.tracks);
    assert!(
        read.scanning,
        "the index is read before the scan that follows it"
    );

    // unchanged files are reused as they are (even doctored); a changed one is read again
    let mut known = c.tracks.clone();
    for t in &mut known {
        t.title = "KEEP".into();
    }
    let again = library::scan(&roots, &known);
    assert!(again.tracks.iter().all(|t| t.title == "KEEP"));
    assert!(!again.changed, "nothing read again: the covers stay");
    std::fs::write(
        root.join("Loose/12. Twelve.mp3"),
        b"longer bytes than before",
    )
    .unwrap();
    let third = library::scan(&roots, &known);
    assert!(third.changed);
    let titles: Vec<&str> = third.tracks.iter().map(|t| t.title.as_str()).collect();
    assert_eq!(titles.iter().filter(|t| **t == "KEEP").count(), 3);
    assert!(titles.contains(&"Twelve"));

    // covers: beside the song and inside it, cut to size with round corners
    let w = Want::new(s(&a.join("01 - Song.wav")), 32.0, 4.0);
    let (_, bytes) = art::decode(&w).expect("the sidecar cover");
    assert_eq!(bytes, 64 * 64 * 4, "decoded at twice the size drawn");
    assert!(art::decode(&Want::new(s(&solo.join("x.wav")), 48.0, 24.0)).is_some());
    assert!(art::decode(&Want::new(&loose.path, 32.0, 4.0)).is_none());
    // MPRIS' art file: once, in the cache, named by the path's MD5
    let url = art::art_file(s(&a.join("01 - Song.wav"))).expect("art file");
    assert!(
        url.starts_with("file://") && url.contains("/ewe-player/art/") && url.ends_with(".png"),
        "{url}"
    );
    let name = url
        .rsplit('/')
        .next()
        .unwrap()
        .trim_end_matches(".png")
        .to_string();
    assert_eq!(name.len(), 32);
    let file = ewe_player_core::library::index_path()
        .parent()
        .unwrap()
        .join("art")
        .join(format!("{name}.png"));
    let first = std::fs::metadata(&file).unwrap().modified().unwrap();
    std::thread::sleep(Duration::from_millis(20));
    assert_eq!(art::art_file(s(&a.join("01 - Song.wav"))).unwrap(), url);
    assert_eq!(
        std::fs::metadata(&file).unwrap().modified().unwrap(),
        first,
        "not written again"
    );
}

// ---------------------------------------------------------------------------
// The views
// ---------------------------------------------------------------------------

#[test]
fn the_pages_show_what_0_8_1_showed() {
    let mut p = with_library(Size::new(1280.0, 720.0));
    assert_eq!(p.page(), Page::Music);
    let core = test::core::<Player>();
    {
        let mut ui = test::dark().app(&p, &core);
        for words in [
            "Albums",
            "Artists",
            "Songs",
            "Playlists",
            "Queue",
            "Rescan",
            "/m",
            "Night Drive",
            "Mtebi",
            "Unknown album",
            "Anna Field",
            "The Quiet Hours",
        ] {
            assert!(ui.has_text(words), "{words}");
        }
        // the counts: 4 albums, 3 artists, 8 songs, 1 playlist, an empty queue
        for n in ["4", "3", "8", "1", "0"] {
            assert!(ui.has_text(n), "count {n}");
        }
        assert!(
            !ui.has_text("Now playing"),
            "nothing queued: no Now playing tab"
        );
        ui.click_text("Artists");
        assert!(
            ui.messages()
                .iter()
                .any(|m| matches!(m, Message::Music(Msg::Nav(MusicView::Artists))))
        );
    }
    send(&mut p, Msg::Nav(MusicView::Artists));
    {
        let mut ui = test::dark().app(&p, &core);
        assert!(ui.has_text("2 albums · 5 songs"), "The Quiet Hours");
        assert!(ui.has_text("1 album · 1 song"));
    }
    // an album's page: its header and its songs with their own numbers
    let nd = p
        .music
        .lib
        .albums
        .iter()
        .position(|a| a.title == "Night Drive")
        .unwrap();
    send(&mut p, Msg::OpenAlbum(nd));
    assert!(matches!(p.music.view, View::Album(_)));
    {
        let mut ui = test::dark().app(&p, &core);
        for words in [
            "Album",
            "The Quiet Hours · 2024 · 3 songs · 1:30",
            "Play",
            "Shuffle",
            "Add to queue",
            "Last Train",
            "0:30",
        ] {
            assert!(ui.has_text(words), "{words}");
        }
        ui.click_text("Add to queue");
        assert!(
            ui.messages()
                .iter()
                .any(|m| matches!(m, Message::Music(Msg::AddAlbum(a)) if *a == nd))
        );
    }
    send(&mut p, Msg::Back);
    assert_eq!(p.music.view, View::Main(MusicView::Albums));
    // Songs, in compareTracks order
    send(&mut p, Msg::Nav(MusicView::Songs));
    assert_eq!(p.state.music.view, MusicView::Songs, "the page is a pref");
    // the queue and playlists pages say what is missing
    send(&mut p, Msg::Nav(MusicView::Queue));
    {
        let mut ui = test::dark().app(&p, &core);
        assert!(ui.has_text("The queue is empty. Play an album or add files."));
    }
    send(&mut p, Msg::Nav(MusicView::Playlists));
    {
        let mut ui = test::dark().app(&p, &core);
        assert!(ui.has_text("Open playlist…") && ui.has_text("Save queue as playlist…"));
        assert!(ui.has_text("Road Trip") && ui.has_text("/m/Playlists/Road Trip.m3u"));
    }
}

#[test]
fn search_finds_every_word_and_enter_plays_what_it_found() {
    let mut p = with_library(Size::new(1280.0, 720.0));
    send(&mut p, Msg::Query("quiet  light".into()));
    let found: Vec<&str> = p
        .music
        .found
        .iter()
        .map(|&i| p.music.lib.tracks[i].title.as_str())
        .collect();
    assert_eq!(
        found,
        ["First Light", "City Lights"],
        "every word, anywhere"
    );
    let core = test::core::<Player>();
    {
        let mut ui = test::dark().app(&p, &core);
        assert!(ui.has_text("Search") && ui.has_text("City Lights") && !ui.has_text("Rain"));
    }
    send(&mut p, Msg::SearchSubmit);
    assert_eq!(titles(&p), ["First Light", "City Lights"]);
    send(&mut p, Msg::Query("zzz".into()));
    {
        let mut ui = test::dark().app(&p, &core);
        assert!(ui.has_text("Nothing matches “zzz”"));
    }
    // Esc clears it (the field's own Esc, or the page's)
    let _ = p.update_music(Msg::Nav(MusicView::Albums));
    send(&mut p, Msg::Query("rain".into()));
    let _ = p.music_key(Key::Escape);
    assert!(p.music.query.is_empty() && p.music.found.is_empty());
}

#[test]
fn an_empty_library_says_where_songs_go() {
    let mut p = player();
    send(
        &mut p,
        Msg::Library(
            Arc::new(Catalog::build(
                vec!["/home/x/Music".into()],
                Vec::new(),
                Vec::new(),
                false,
            )),
            true,
        ),
    );
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    for words in [
        "No music yet",
        "Put songs in ~/Music and they show up here.",
        "Open folder",
        "Rescan",
        "Play files…",
    ] {
        assert!(ui.has_text(words), "{words}");
    }
}

#[test]
fn the_narrow_tiers_fold_the_nav_and_the_bar() {
    assert_eq!(nav_for(1280.0), Nav::Column);
    assert_eq!(nav_for(720.0), Nav::Column);
    assert_eq!(nav_for(719.0), Nav::Rail);
    assert_eq!(nav_for(520.0), Nav::Rail);
    assert_eq!(nav_for(519.0), Nav::Top);
    // the songs in order: Rain, მთები, Tbilisi, First Light, Coffee, Night Drive, City
    // Lights, Last Train
    let play = |p: &mut Player| send(p, Msg::PlayFrom(List::Songs, 6));
    // the column: labels and the Rescan button
    let mut p = with_library(Size::new(800.0, 600.0));
    play(&mut p);
    let core = test::core_sized::<Player>(Size::new(800.0, 600.0));
    {
        let mut ui = test::dark().app(&p, &core);
        assert!(ui.has_text("Artists") && ui.has_text("Rescan") && ui.has_text("Night Drive"));
    }
    // the rail: icons only (the labels are hints)
    let mut p = with_library(Size::new(700.0, 600.0));
    play(&mut p);
    let core = test::core_sized::<Player>(Size::new(700.0, 600.0));
    {
        let mut ui = test::dark().app(&p, &core);
        assert!(!ui.has_text("Artists") && !ui.has_text("Rescan"));
        assert!(ui.has_text("City Lights"), "the bar still names the song");
    }
    // the segmented control over the list; Rescan in ⋯
    let mut p = with_library(Size::new(500.0, 600.0));
    play(&mut p);
    let core = test::core_sized::<Player>(Size::new(500.0, 600.0));
    {
        let mut ui = test::dark().app(&p, &core);
        assert!(ui.has_text("Artists") && ui.has_text("Queue"));
        assert!(ui.has_text("City Lights"));
    }
    send(&mut p, Msg::Menu(true));
    {
        let mut ui = test::dark().app(&p, &core);
        assert!(ui.has_text("Rescan the music folder"));
        assert!(ui.has_text("Save queue as playlist…") && ui.has_text("Clear queue"));
    }
    // under 420 the bar is the transport alone: the song's name is in Now playing
    let mut p = with_library(Size::new(400.0, 600.0));
    play(&mut p);
    let core = test::core_sized::<Player>(Size::new(400.0, 600.0));
    {
        let mut ui = test::dark().app(&p, &core);
        assert!(!ui.has_text("City Lights"), "the album page shows no song");
    }
}

// ---------------------------------------------------------------------------
// The queue and the gapless plan
// ---------------------------------------------------------------------------

#[test]
fn playing_a_list_plans_the_next_two_and_moves_on_gaplessly() {
    let mut p = with_library(Size::new(1280.0, 720.0));
    send(&mut p, Msg::PlayFrom(List::Songs, 1));
    assert_eq!(p.music.queue.len(), 8);
    assert_eq!(p.music.index, 1);
    assert_ne!(p.music.token(), 0);
    let plan: Vec<usize> = p.music.planned().iter().map(|(j, _, _)| *j).collect();
    assert_eq!(plan, [2, 3]);
    assert_eq!(p.state.music.queue.len(), 8, "the queue is a pref");
    let (_, _, next_token) = p.music.planned()[0].clone();
    let (_, _, after_token) = p.music.planned()[1].clone();
    // the engine switched to the planned song
    send(&mut p, Msg::Engine(Event::Started(next_token)));
    assert_eq!(p.music.index, 2);
    assert_eq!(p.music.token(), next_token);
    assert_eq!(
        p.music.planned()[0].2,
        after_token,
        "a song still planned keeps its token"
    );
    assert_eq!(p.state.music.index, 2);
    // a late event of the song before is dropped
    send(&mut p, Msg::Engine(Event::Position(next_token - 1, 25.0)));
    assert_eq!(p.music.time, 0.0);
    send(&mut p, Msg::Engine(Event::Position(next_token, 12.5)));
    assert_eq!(p.music.time, 12.5);
    // at the end of the queue with repeat off: nothing is planned, the end stops
    send(&mut p, Msg::PlayFrom(List::Queue, 7));
    assert!(p.music.planned().is_empty());
    let t = p.music.token();
    send(&mut p, Msg::Engine(Event::Playing(true)));
    send(&mut p, Msg::Engine(Event::Ended(t)));
    assert!(p.music.ended() && !p.music.playing);
    // repeat all wraps; repeat one plans the same song again
    send(&mut p, Msg::Repeat(RepeatMode::All));
    assert_eq!(p.state.music.repeat, RepeatMode::All);
    send(&mut p, Msg::Toggle);
    let plan: Vec<usize> = p.music.planned().iter().map(|(j, _, _)| *j).collect();
    assert_eq!(plan, [0, 1]);
    send(&mut p, Msg::CycleRepeat);
    assert_eq!(p.state.music.repeat, RepeatMode::One);
    let plan: Vec<usize> = p.music.planned().iter().map(|(j, _, _)| *j).collect();
    assert_eq!(plan, [7, 7]);
    send(&mut p, Msg::CycleRepeat);
    assert_eq!(p.state.music.repeat, RepeatMode::Off);
}

#[test]
fn next_previous_shuffle_and_remove_keep_the_song_playing_in_place() {
    let mut p = with_library(Size::new(1280.0, 720.0));
    send(&mut p, Msg::PlayFrom(List::Songs, 0));
    send(&mut p, Msg::Next);
    assert_eq!(p.music.index, 1);
    // Previous within 3 s goes back; later it starts the song again
    send(&mut p, Msg::Previous);
    assert_eq!(p.music.index, 0);
    let t = p.music.token();
    send(&mut p, Msg::Engine(Event::Position(t, 10.0)));
    send(&mut p, Msg::Previous);
    assert_eq!((p.music.index, p.music.time), (0, 0.0));
    // Next on the last song wraps (a person pressed it)
    send(&mut p, Msg::PlayFrom(List::Queue, 7));
    send(&mut p, Msg::Next);
    assert_eq!(p.music.index, 0);
    // shuffle: the song playing leads, every song once; off: the library's order
    send(&mut p, Msg::PlayFrom(List::Queue, 3));
    let playing = p.music.current().unwrap().path.clone();
    send(&mut p, Msg::Shuffle(true));
    assert!(p.state.music.shuffle);
    assert_eq!(p.music.index, 0);
    assert_eq!(p.music.current().unwrap().path, playing);
    let mut paths: Vec<String> = p.music.queue.iter().map(|t| t.path.clone()).collect();
    paths.sort();
    let mut all: Vec<String> = p.music.lib.tracks.iter().map(|t| t.path.clone()).collect();
    all.sort();
    assert_eq!(paths, all);
    send(&mut p, Msg::Shuffle(false));
    assert_eq!(p.music.current().unwrap().path, playing);
    assert_eq!(p.music.index, 3);
    // a list played with shuffle on starts with the song asked for
    send(&mut p, Msg::Shuffle(true));
    send(&mut p, Msg::PlayFrom(List::Songs, 5));
    assert_eq!(p.music.index, 0);
    assert_eq!(
        p.music.current().unwrap().title,
        p.music.lib.tracks[5].title
    );
    send(&mut p, Msg::Shuffle(false));
    // remove: before the song playing, the song playing, after it
    send(&mut p, Msg::PlayFrom(List::Songs, 3));
    send(&mut p, Msg::Remove(1));
    assert_eq!(p.music.index, 2);
    assert_eq!(p.music.queue.len(), 7);
    let next_title = p.music.queue[3].title.clone();
    send(&mut p, Msg::Remove(2));
    assert_eq!(
        p.music.current().unwrap().title,
        next_title,
        "the next takes its place"
    );
    send(&mut p, Msg::Remove(5));
    assert_eq!(p.music.queue.len(), 5);
    // Clear queue
    send(&mut p, Msg::ClearQueue);
    assert!(p.music.queue.is_empty() && p.music.token() == 0);
    assert!(p.state.music.queue.is_empty());
}

#[test]
fn songs_asked_for_open_their_album_or_now_playing_or_join_the_queue() {
    let mut p = with_library(Size::new(1280.0, 720.0));
    // one song of the library: its album, from there
    send(
        &mut p,
        Msg::Resolved {
            paths: vec!["/m/q/nd/2.mp3".into()],
            read: Vec::new(),
            append: false,
        },
    );
    assert_eq!(titles(&p), ["Night Drive", "City Lights", "Last Train"]);
    assert_eq!(p.music.index, 1);
    assert!(matches!(&p.music.view, View::Album(k) if k.contains("night drive")));
    // songs from outside the library: Now playing
    let outside = track("/elsewhere/x.mp3", "Someone", "Else", 1, "Outside");
    send(
        &mut p,
        Msg::Resolved {
            paths: vec!["/elsewhere/x.mp3".into()],
            read: vec![outside],
            append: false,
        },
    );
    assert_eq!(titles(&p), ["Outside"]);
    assert_eq!(p.music.view, View::Now);
    // --enqueue: added after
    send(
        &mut p,
        Msg::Resolved {
            paths: vec!["/m/n/mt/1.ogg".into(), "/m/n/mt/2.ogg".into()],
            read: Vec::new(),
            append: true,
        },
    );
    assert_eq!(titles(&p), ["Outside", "მთები", "Tbilisi"]);
    assert_eq!(p.music.index, 0, "the song playing goes on");
    // a request before the library is read waits for it
    let mut q = player();
    let item = MediaItem {
        path: "/m/q/mo/2.flac".into(),
        name: "2.flac".into(),
        kind: ewe_player_core::media::Kind::Audio,
        remote: false,
        title: None,
        thumbnail: None,
        duration: None,
    };
    let _ = q.music.request(vec![item], false);
    assert!(q.music.queue.is_empty());
    let core = test::core::<Player>();
    let task = ewe::app::App::update(
        &mut q,
        &core,
        Message::Music(Msg::Library(Arc::new(library()), false)),
    );
    drop(task);
    // the pending request became a task (the Resolved message); run its rule by hand
    send(
        &mut q,
        Msg::Resolved {
            paths: vec!["/m/q/mo/2.flac".into()],
            read: Vec::new(),
            append: false,
        },
    );
    assert_eq!(titles(&q), ["First Light", "Coffee"]);
}

#[test]
fn the_queue_comes_back_paused_and_the_keys_and_mpris_drive_it() {
    let mut state = PlayerState {
        mode: Mode::Music,
        ..Default::default()
    };
    state.music.queue = vec![
        "/m/q/nd/1.mp3".into(),
        "/m/gone.mp3".into(),
        "/m/q/nd/3.mp3".into(),
    ];
    state.music.index = 1;
    state.music.view = MusicView::Songs;
    setup();
    let mut p = Player::new(state, Size::new(1280.0, 720.0));
    send(&mut p, Msg::Library(Arc::new(library()), false));
    assert_eq!(
        titles(&p),
        ["Night Drive", "Last Train"],
        "what is gone is left out"
    );
    assert_eq!(p.music.index, 1);
    assert_eq!(p.music.token(), 0, "restored, not loaded: nothing plays");
    assert_eq!(p.music.view, View::Main(MusicView::Songs));
    assert!(!p.music.playing);
    // the keys
    let _ = p.music_key(Key::Next);
    assert_eq!(p.music.index, 0, "N wraps");
    let _ = p.music_key(Key::Louder);
    assert!((p.state.music.volume - 0.85).abs() < 1e-9);
    let _ = p.music_key(Key::Mute);
    assert_eq!(p.state.music.volume, 0.0);
    let _ = p.music_key(Key::Mute);
    assert_eq!(p.state.music.volume, 0.8);
    // MPRIS: repeat, shuffle, volume (≤ 1 here, as 0.8.1's music)
    use ewe_player_core::mpris::MprisCommand;
    let cmd = |action: &'static str, value: serde_json::Value| MprisCommand {
        action,
        value: Some(value),
    };
    let _ = p.music_mpris(&cmd("repeat", serde_json::json!("all")));
    assert_eq!(p.state.music.repeat, RepeatMode::All);
    let _ = p.music_mpris(&cmd("shuffle", serde_json::json!(true)));
    assert!(p.state.music.shuffle);
    let _ = p.music_mpris(&cmd("volume", serde_json::json!(1.4)));
    assert_eq!(p.state.music.volume, 1.0);
}

#[test]
fn a_playlist_saved_from_the_queue_reads_back_the_same() {
    setup();
    let dir = tempfile::tempdir().unwrap();
    let lists = dir.path().join("Music/Playlists");
    // a song inside the list's folder is written relative to it; others in full
    let a = lists.join("Band/a.wav");
    wav(&a, 0.2, 440.0);
    let mut first = track(s(&a), "Band", "Album", 1, "Song");
    first.duration = Some(61.6);
    let second = track("/elsewhere/b.mp3", "", "", 2, "Untitled");
    let entries = playlists::entries_of(&[first, second]);
    // no list ending: .m3u is added
    let name = playlists::save(lists.join("Road Trip"), &entries).unwrap();
    assert_eq!(name, "Road Trip.m3u");
    let path = lists.join("Road Trip.m3u");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(
        text.starts_with("#EXTM3U\n#EXTINF:62,Band - Song\n"),
        "{text}"
    );
    assert!(text.contains("\nBand/a.wav\n"), "relative: {text}");
    assert!(text.contains("\n/elsewhere/b.mp3\n"), "in full: {text}");
    let back = ewe_player_core::playlist::load(&path).unwrap();
    assert_eq!(back.len(), 2);
    assert_eq!(back[0].path, s(&a));
    assert_eq!(back[0].title.as_deref(), Some("Band - Song"));
    assert_eq!(back[1].path, "/elsewhere/b.mp3");
    assert_eq!(back[1].title.as_deref(), Some("Untitled"));
    // an .m3u8 name stays as it is
    assert_eq!(
        playlists::save(lists.join("x.m3u8"), &entries).unwrap(),
        "x.m3u8"
    );
}

// ---------------------------------------------------------------------------
// MPRIS on a private bus
// ---------------------------------------------------------------------------

/// MPRIS for music, end to end. Only on a PRIVATE bus: `dbus-run-session -- env
/// EWE_TEST_PRIVATE_BUS=1 cargo test -p ewe-player-next --test music -- --ignored`
/// (never the person's session: their players, the live shell).
#[test]
#[ignore = "needs a private session bus: see the doc comment"]
fn music_mpris_on_a_private_bus() {
    if std::env::var("EWE_TEST_PRIVATE_BUS").as_deref() != Ok("1") {
        eprintln!("skipped: not on a private bus");
        return;
    }
    setup();
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("Band/Album/01 Song.wav");
    song(&a, "Song", "Band", "Album", 1, None);
    std::fs::write(a.parent().unwrap().join("cover.png"), png(20, [1, 2, 3])).unwrap();
    let roots = vec![dir.path().to_path_buf()];
    let lib = library::scan(&roots, &[]);
    let mut p = player();
    p.mpris = Some(ewe_player_native::services::mpris::start(
        "ewe-player-next",
        "ewe Player",
    ));
    let up = Instant::now();
    while !p.mpris.as_ref().unwrap().is_up() && up.elapsed() < Duration::from_secs(5) {
        std::thread::sleep(Duration::from_millis(20));
    }
    send(&mut p, Msg::Library(Arc::new(lib), true));
    send(&mut p, Msg::PlayFrom(List::Songs, 0));
    // the art file comes from a worker in the app; here by hand
    let url = art::art_file(s(&a));
    send(&mut p, Msg::Art(s(&a).into(), url.clone()));
    send(&mut p, Msg::Repeat(RepeatMode::All));
    send(&mut p, Msg::Shuffle(true));
    send(&mut p, Msg::Volume(0.5));
    std::thread::sleep(Duration::from_millis(400));
    let ctl = |args: &[&str]| -> String {
        let out = std::process::Command::new("playerctl")
            .args(["-p", "ewe-player-next"])
            .args(args)
            .output()
            .expect("playerctl");
        String::from_utf8_lossy(&out.stdout).trim().to_string()
    };
    assert_eq!(ctl(&["metadata", "xesam:title"]), "Song");
    assert_eq!(ctl(&["metadata", "xesam:artist"]), "Band");
    assert_eq!(ctl(&["metadata", "xesam:album"]), "Album");
    let file_url = ctl(&["metadata", "xesam:url"]);
    assert!(
        file_url.starts_with("file://") && file_url.ends_with("01%20Song.wav"),
        "{file_url}"
    );
    assert_eq!(ctl(&["metadata", "mpris:artUrl"]), url.unwrap());
    let length: f64 = ctl(&["metadata", "mpris:length"]).parse().unwrap();
    assert!(length > 200_000.0, "microseconds: {length}");
    assert_eq!(ctl(&["loop"]), "Playlist");
    assert_eq!(ctl(&["shuffle"]), "On");
    assert_eq!(ctl(&["volume"]), "0.500000");
    eprintln!(
        "MPRIS for music: title, artist, album, url, artUrl, length, loop, shuffle, volume — ok"
    );
}

#[test]
fn a_song_that_does_not_play_says_so_in_the_bar_and_a_toast() {
    let mut p = with_library(Size::new(1280.0, 720.0));
    send(&mut p, Msg::PlayFrom(List::Songs, 4));
    let t = p.music.token();
    send(&mut p, Msg::Engine(Event::Playing(true)));
    // an error about another song is not this one's
    send(
        &mut p,
        Msg::Engine(Event::Error {
            token: t + 1000,
            code: 3,
            message: "x".into(),
        }),
    );
    assert!(p.music.error.is_none() && p.music.playing);
    send(
        &mut p,
        Msg::Engine(Event::Error {
            token: t,
            code: 3,
            message: "decoding failed".into(),
        }),
    );
    assert_eq!(p.music.error.as_deref(), Some("Cannot play Coffee"));
    assert!(!p.music.playing && p.music.ended());
    // the probe's answer turns into words (no ffprobe streams: the plain words)
    send(&mut p, Msg::Failed("/m/q/mo/2.flac".into(), None));
    let detail = p.music.error.clone().unwrap();
    assert!(
        !detail.is_empty() && detail != "Cannot play Coffee",
        "{detail}"
    );
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    assert!(ui.has_text(&detail), "the bar's error line");
    // Play starts it again
    drop(ui);
    send(&mut p, Msg::Toggle);
    assert_ne!(p.music.token(), t);
}

#[test]
fn fifty_thousand_songs_build_only_the_rows_in_view() {
    setup();
    let tracks: Vec<Track> = (0..50_000)
        .map(|i| {
            track(
                &format!("/big/{:03}/{i:05}.mp3", i / 12),
                &format!("Artist {:03}", i / 120),
                &format!("Album {:03}", i / 12),
                (i % 12) as u32 + 1,
                &format!("Song {i:05}"),
            )
        })
        .collect();
    let t0 = Instant::now();
    let c = Catalog::build(vec!["/big".into()], tracks, Vec::new(), false);
    let built = t0.elapsed();
    assert_eq!((c.albums.len(), c.artists.len()), (4167, 417));
    let mut p = player();
    send(&mut p, Msg::Library(Arc::new(c), true));
    send(&mut p, Msg::Nav(MusicView::Songs));
    let core = test::core::<Player>();
    let t0 = Instant::now();
    let mut ui = test::dark().app(&p, &core);
    let first = t0.elapsed();
    assert!(ui.has_text("Song 00000") && ui.has_text("Song 00010"));
    assert!(
        !ui.has_text("Song 00040"),
        "far below the window: not built"
    );
    assert!(!ui.has_text("Song 49999"));
    drop(ui);
    // scrolled to the middle: the rows there, and none of the top
    let h = ewe_player_native::music::rows::row_height();
    p.music.scroll = (25_000.0 * h, 500.0);
    let mut ui = test::dark().app(&p, &core);
    assert!(ui.has_text("Song 25000") && !ui.has_text("Song 00000"));
    drop(ui);
    // the album grid: 4167 tiles, a few rows of them built
    send(&mut p, Msg::Nav(MusicView::Albums));
    let t0 = Instant::now();
    let mut ui = test::dark().app(&p, &core);
    let grid = t0.elapsed();
    assert!(ui.has_text("Album 000") && !ui.has_text("Album 400"));
    // a search of 50 000 songs
    drop(ui);
    let t0 = Instant::now();
    send(&mut p, Msg::Query("song 4999".into()));
    let searched = t0.elapsed();
    // 04999, 14999, 24999, 34999, 44999 and 49990–49999
    assert_eq!(p.music.found.len(), 15);
    eprintln!(
        "50 000 songs: catalog {built:?} (a worker's), songs page {first:?}, album grid {grid:?}, search {searched:?} (debug build)"
    );
}
