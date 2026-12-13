//! Web links in ewe Player on libewe: 0.8.1's `links.test.ts` and the failure cases of
//! `player.test.ts` (`codecWords`, `decodeFailureMessage`) ported as they were, then the
//! link flows of `VideoPlayer.tsx` through the window — resolved when current ("Getting
//! the video…"), `pick()`'s order through yt-dlp's answers, playlist pages → queue
//! entries, the hour's cache, the one fresh ask, the stall watchdog, the error pages and
//! their buttons.
//!
//! No network: yt-dlp is a FAKE (`EWE_PLAYER_YTDLP` → a script printing canned JSON for
//! each page), every link is on a loopback HTTP server of this test (curl asks it what a
//! link is), and the worker's answers are fed back the way the runtime would.

use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, OnceLock};

use ewe::iced::Size;
use ewe::test;
use ewe_player_core::failure::{
    FailureAction, FailureFacts, FailureKind, codec_words, decode_failure_message,
};
use ewe_player_core::links::{
    LinkEntry, ResolvedLink, is_direct_media_url, is_web, link_host, links_in_text,
};
use ewe_player_core::media::MediaItem;
use ewe_player_core::probe::ProbedStream;
use ewe_player_core::support::MediaSupport;
use ewe_player_native::Player;
use ewe_player_native::app::{Message, Page};
use ewe_player_native::state::PlayerState;
use ewe_player_native::video::links::{self, Msg as LinkMsg};
use ewe_player_native::video::session::Event;
use ewe_player_native::video::{Msg, links::STALL};

// ---------------------------------------------------------------------------------------
// links.test.ts
// ---------------------------------------------------------------------------------------

#[test]
fn knows_a_media_file_link_from_a_web_page() {
    assert!(is_direct_media_url(
        "https://example.com/live/master.m3u8?x=1"
    ));
    assert!(is_direct_media_url("https://cdn.example.com/a/b/Clip.MP4"));
    assert!(is_direct_media_url("https://example.com/stream.mpd"));
    assert!(is_direct_media_url("rtsp://cam.local/stream"));
    assert!(!is_direct_media_url(
        "https://www.youtube.com/watch?v=aqz-KE-bpKQ"
    ));
    assert!(!is_direct_media_url("https://vimeo.com/76979871"));
    assert!(!is_direct_media_url(
        "https://www.bbc.com/news/av/world-europe-59468682"
    ));
    assert!(!is_direct_media_url("https://example.com/page.html"));
    assert!(!is_direct_media_url("not a url"));
}

#[test]
fn names_the_site() {
    assert_eq!(
        link_host("https://www.youtube.com/watch?v=x"),
        "youtube.com"
    );
    assert_eq!(link_host("https://clips.twitch.tv/x"), "clips.twitch.tv");
    assert_eq!(link_host("nope"), "nope");
}

#[test]
fn opens_only_web_links_elsewhere() {
    assert!(is_web("https://youtube.com/watch?v=x"));
    assert!(!is_web("rtsp://cam/x"));
}

#[test]
fn finds_links_in_dropped_text() {
    assert_eq!(
        links_in_text(
            "# a comment\r\nhttps://youtu.be/x\nfile:///home/me/a.mp4\n  https://b.example/v  \n"
        ),
        vec!["https://youtu.be/x", "https://b.example/v"]
    );
    assert!(links_in_text("just words").is_empty());
}

// ---------------------------------------------------------------------------------------
// player.test.ts: codec words
// ---------------------------------------------------------------------------------------

fn probed(kind: &str, codec: &str) -> ProbedStream {
    ProbedStream {
        kind: kind.into(),
        codec: codec.into(),
        language: None,
        title: None,
    }
}

const WITH_LIBAV: MediaSupport = MediaSupport {
    libav: true,
    ytdlp: true,
    mpv: true,
};
const NO_LIBAV: MediaSupport = MediaSupport {
    libav: false,
    ytdlp: true,
    mpv: true,
};

/// `link({ … })` of the TS test: a YouTube page with no video, patched.
fn page_link(patch: impl FnOnce(&mut ResolvedLink)) -> ResolvedLink {
    let mut l = ResolvedLink {
        kind: "page".into(),
        url: "https://www.youtube.com/watch?v=x".into(),
        site: Some("youtube.com".into()),
        problem: Some("no-video".into()),
        ..Default::default()
    };
    patch(&mut l);
    l
}

/// `facts({ … })` of the TS test: Holiday.wmv, local, not probed, "not supported".
fn facts<'a>() -> FailureFacts<'a> {
    FailureFacts {
        name: "Holiday.wmv".into(),
        remote: false,
        streams: None,
        media_error_code: Some(4),
        support: Some(WITH_LIBAV),
        link: None,
    }
}

#[test]
fn names_codecs_and_knows_which_need_gst_libav() {
    assert_eq!(
        codec_words("hevc"),
        ("HEVC (H.265) video".to_string(), false)
    );
    assert!(codec_words("wmv2").1);
    assert!(!codec_words("pcm_s16le").1);
    assert!(codec_words("zork").0.contains("unknown"));
}

#[test]
fn asks_for_gst_libav_only_when_it_really_is_missing() {
    let wmv = [probed("video", "wmv2"), probed("audio", "wmav2")];
    let msg = decode_failure_message(&FailureFacts {
        streams: Some(&wmv),
        support: Some(NO_LIBAV),
        ..facts()
    });
    assert_eq!(msg.title, "Cannot play Holiday.wmv");
    assert_eq!(msg.kind, FailureKind::Libav);
    assert_eq!(
        msg.detail,
        "It uses Windows Media video and Windows Media audio. Decoding it needs gst-libav (FFmpeg codecs for GStreamer), which is not installed. Install it with Komble or `sudo pacman -S gst-libav`."
    );
    assert_eq!(msg.actions, vec![FailureAction::OpenWith]);
    let unknown = decode_failure_message(&FailureFacts {
        name: "x.bin".into(),
        streams: Some(&[]),
        support: Some(NO_LIBAV),
        ..facts()
    });
    assert_eq!(unknown.kind, FailureKind::Libav);
    assert!(unknown.detail.contains("gst-libav"));
}

#[test]
fn names_the_codec_when_the_decoder_is_there_and_refused() {
    let wmv = [probed("video", "wmv2"), probed("audio", "wmav2")];
    let msg = decode_failure_message(&FailureFacts {
        streams: Some(&wmv),
        ..facts()
    });
    assert_eq!(msg.kind, FailureKind::Codec);
    assert_eq!(
        msg.detail,
        "It uses Windows Media video and Windows Media audio. The decoder for it on this machine refused the file."
    );
    assert!(!msg.detail.contains("gst-libav"));
    // support unknown: no package is blamed either
    let unknown = decode_failure_message(&FailureFacts {
        streams: Some(&wmv),
        support: None,
        ..facts()
    });
    assert_eq!(unknown.kind, FailureKind::Codec);
    let h264 = [probed("video", "h264")];
    let stream = decode_failure_message(&FailureFacts {
        name: "clip".into(),
        remote: true,
        streams: Some(&h264),
        ..facts()
    });
    assert_eq!(
        stream.detail,
        "It uses H.264 video. The decoder for it on this machine refused the stream."
    );
    assert_eq!(
        stream.actions,
        vec![FailureAction::Mpv, FailureAction::Browser]
    );
}

#[test]
fn never_blames_gstreamer_for_a_web_page() {
    let no_video = page_link(|_| {});
    let page = decode_failure_message(&FailureFacts {
        name: "watch".into(),
        remote: true,
        link: Some(&no_video),
        ..facts()
    });
    assert_eq!(page.title, "This is a web page, not a video file");
    assert_eq!(page.kind, FailureKind::Page);
    assert!(!page.detail.contains("GStreamer") && !page.detail.contains("gst-libav"));
    assert_eq!(page.actions, vec![FailureAction::Browser]);

    let no_tool = page_link(|l| l.problem = Some("no-ytdlp".into()));
    let no_tool = decode_failure_message(&FailureFacts {
        name: "watch".into(),
        remote: true,
        link: Some(&no_tool),
        ..facts()
    });
    assert_eq!(no_tool.kind, FailureKind::NeedsYtdlp);
    assert!(no_tool.detail.contains("sudo pacman -S yt-dlp"));

    let drm = page_link(|l| {
        l.problem = Some("drm".into());
        l.site = Some("vimeo.com".into());
    });
    let drm = decode_failure_message(&FailureFacts {
        remote: true,
        link: Some(&drm),
        ..facts()
    });
    assert_eq!(
        drm.detail,
        "vimeo.com protects it with DRM, so it plays only on the site itself."
    );

    let failed = page_link(|l| {
        l.kind = "failed".into();
        l.problem = Some("error".into());
        l.message = Some("This video is private.".into());
    });
    let failed = decode_failure_message(&FailureFacts {
        remote: true,
        link: Some(&failed),
        ..facts()
    });
    assert_eq!(failed.title, "Could not get the video");
    assert_eq!(failed.detail, "This video is private.");
    assert_eq!(
        failed.actions,
        vec![FailureAction::Retry, FailureAction::Browser]
    );

    let pieces = page_link(|l| l.problem = Some("unplayable".into()));
    let pieces = decode_failure_message(&FailureFacts {
        name: "Talk".into(),
        remote: true,
        link: Some(&pieces),
        ..facts()
    });
    assert_eq!(pieces.actions[0], FailureAction::Mpv);
}

#[test]
fn says_what_it_can_when_nothing_is_known() {
    assert_eq!(
        decode_failure_message(&facts()).detail,
        "GStreamer on this machine could not open it."
    );
    assert!(
        decode_failure_message(&FailureFacts {
            streams: Some(&[]),
            ..facts()
        })
        .detail
        .contains("may be damaged")
    );
    assert_eq!(
        decode_failure_message(&FailureFacts {
            media_error_code: Some(2),
            ..facts()
        })
        .kind,
        FailureKind::Network
    );
    let remote = decode_failure_message(&FailureFacts {
        remote: true,
        media_error_code: Some(2),
        ..facts()
    });
    assert_eq!(
        remote.actions,
        vec![FailureAction::Retry, FailureAction::Browser]
    );
    let direct = page_link(|l| {
        l.kind = "direct".into();
        l.problem = None;
    });
    assert_eq!(
        decode_failure_message(&FailureFacts {
            remote: true,
            link: Some(&direct),
            ..facts()
        })
        .detail,
        "The address did not answer with a video or sound ewe Player can play."
    );
}

// ---------------------------------------------------------------------------------------
// The fixture: a loopback web server and a fake yt-dlp
// ---------------------------------------------------------------------------------------

struct Fixture {
    /// `http://127.0.0.1:<port>`
    base: String,
    /// the fake yt-dlp
    ytdlp: PathBuf,
    _dir: tempfile::TempDir,
}

/// Every test that runs the worker's ask (it reads `EWE_PLAYER_YTDLP`) holds this.
fn env_lock() -> MutexGuard<'static, ()> {
    static LOCK: Mutex<()> = Mutex::new(());
    LOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// A server that answers every request at once: `/media/…` as `video/mp4`, anything
/// else as an HTML page (what curl sees of a YouTube watch page).
fn serve() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
    let base = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut reader = BufReader::new(&stream);
            let mut first = String::new();
            let _ = reader.read_line(&mut first);
            loop {
                let mut line = String::new();
                if reader.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
            }
            let path = first.split_whitespace().nth(1).unwrap_or("/");
            let (ct, body): (&str, &[u8]) = if path.starts_with("/media/") {
                ("video/mp4", b"\0\0\0\x18ftypmp42")
            } else {
                (
                    "text/html; charset=utf-8",
                    b"<!doctype html><title>a page</title>",
                )
            };
            let mut s = &stream;
            let _ = write!(
                s,
                "HTTP/1.1 200 OK\r\nContent-Type: {ct}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(body);
        }
    });
    base
}

fn fixture() -> &'static Fixture {
    static F: OnceLock<Fixture> = OnceLock::new();
    F.get_or_init(|| {
        let base = serve();
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let m = |p: &str| format!("{base}/media/{p}");
        let write = |name: &str, v: serde_json::Value| {
            std::fs::write(d.join(name), v.to_string()).unwrap();
        };
        // YouTube's shape: an HLS master of video-only variants + audio renditions,
        // DASH https pieces, the progressive `18`, storyboards
        let master = m("hls_variant/index.m3u8");
        write(
            "hls.json",
            serde_json::json!({
                "title": "Big Buck Bunny", "duration": 635,
                "thumbnail": format!("{base}/thumb.webp"), "webpage_url_domain": "youtube.com",
                "formats": [
                    {"format_id": "sb0", "ext": "mhtml", "protocol": "mhtml", "vcodec": "none", "acodec": "none", "url": m("sb")},
                    {"format_id": "233", "protocol": "m3u8_native", "vcodec": "none", "manifest_url": master, "url": m("233")},
                    {"format_id": "140", "protocol": "https", "vcodec": "none", "acodec": "mp4a.40.2", "url": m("140")},
                    {"format_id": "18", "protocol": "https", "ext": "mp4", "height": 360, "vcodec": "avc1.42001E", "acodec": "mp4a.40.2", "url": m("18.mp4")},
                    {"format_id": "312", "protocol": "m3u8_native", "ext": "mp4", "height": 1080, "vcodec": "avc1.64002A", "acodec": "none", "manifest_url": master, "url": m("312")},
                    {"format_id": "137", "protocol": "https", "ext": "mp4", "height": 1080, "vcodec": "avc1.640028", "acodec": "none", "url": m("137")}
                ]
            }),
        );
        // a Twitch clip: progressive files only, codecs unsaid; the tallest ≤ 1080 wins
        write(
            "clip.json",
            serde_json::json!({"title": "EA Play", "duration": 32.1, "formats": [
                {"protocol": "https", "ext": "mp4", "height": 2160, "url": m("2160.mp4")},
                {"protocol": "https", "ext": "mp4", "height": 1080, "url": m("1080.mp4")},
                {"protocol": "https", "ext": "mp4", "height": 720, "url": m("720.mp4")}
            ]}),
        );
        // a BBC page: one video as a playlist of a full entry, DASH only
        write(
            "dash.json",
            serde_json::json!({"_type": "playlist", "title": "Page", "entries": [
                {"title": "A national hero", "duration": 125, "formats": [
                    {"protocol": "http_dash_segments", "vcodec": "avc3", "acodec": "none", "manifest_url": m("x.mpd"), "url": m("x.mpd")},
                    {"protocol": "http_dash_segments", "vcodec": "none", "acodec": "mp4a", "manifest_url": m("x.mpd"), "url": m("x.mpd")}
                ]}
            ]}),
        );
        // separate video + audio files only: a remux nobody does → mpv
        write(
            "split.json",
            serde_json::json!({"title": "A talk", "formats": [
                {"protocol": "https", "vcodec": "avc1", "acodec": "none", "url": m("v")},
                {"protocol": "https", "vcodec": "none", "acodec": "opus", "url": m("a")}
            ]}),
        );
        write(
            "drm.json",
            serde_json::json!({"title": "Locked", "_has_drm": true, "webpage_url_domain": "vimeo.com", "formats": [
                {"protocol": "m3u8_native", "vcodec": "avc1", "acodec": "none", "has_drm": true, "manifest_url": m("x.m3u8")}
            ]}),
        );
        // a playlist page: flat entries
        write(
            "list.json",
            serde_json::json!({"_type": "playlist", "title": "Talks", "entries": [
                {"url": format!("{base}/watch/hls"), "title": "One", "duration": 61.0},
                {"url": format!("{base}/watch/clip"), "title": ""}
            ]}),
        );
        std::fs::write(
            d.join("private.err"),
            "WARNING: x\nERROR: [youtube] abc123: Private video. Sign in if you've been granted access to this video. Use --cookies-from-browser or --cookies for the authentication.\n",
        )
        .unwrap();
        // the fake: the page's last path segment names its answer; a count of the asks
        let ytdlp = d.join("yt-dlp");
        std::fs::write(
            &ytdlp,
            format!(
                "#!/bin/sh\nfor a in \"$@\"; do url=$a; done\nname=${{url##*/}}\nname=${{name%%\\?*}}\n\
                 echo \"$url\" >> '{dir}/asked'\n\
                 if [ -f '{dir}/'\"$name.json\" ]; then cat '{dir}/'\"$name.json\"; exit 0; fi\n\
                 if [ -f '{dir}/'\"$name.err\" ]; then cat '{dir}/'\"$name.err\" >&2; exit 1; fi\n\
                 echo \"ERROR: Unsupported URL: $url\" >&2; exit 1\n",
                dir = d.display()
            ),
        )
        .unwrap();
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&ytdlp, std::fs::Permissions::from_mode(0o755)).unwrap();
        Fixture {
            base,
            ytdlp,
            _dir: dir,
        }
    })
}

/// A page of the server whose fake yt-dlp answer is `name` (`hls`, `clip`, `list` …).
fn page(name: &str) -> String {
    format!("{}/watch/{name}", fixture().base)
}

/// What the worker answers for `url`, with yt-dlp being `ytdlp` (the fake by default).
fn ask_with(url: &str, ytdlp: Option<&str>) -> ResolvedLink {
    let _env = env_lock();
    let fake = fixture().ytdlp.to_string_lossy().into_owned();
    // SAFETY: every reader of the variable in this binary holds `env_lock`
    unsafe { std::env::set_var("EWE_PLAYER_YTDLP", ytdlp.unwrap_or(&fake)) };
    links::ask(url)
}

fn ask(url: &str) -> ResolvedLink {
    ask_with(url, None)
}

/// How many times the fake yt-dlp was asked about `url` (tests run side by side: by link).
fn asked(url: &str) -> usize {
    let f = fixture()._dir.path().join("asked");
    std::fs::read_to_string(f).map_or(0, |s| s.lines().filter(|l| *l == url).count())
}

// ---------------------------------------------------------------------------------------
// The window
// ---------------------------------------------------------------------------------------

/// What the machine has, in these tests: no mpv.
const SUPPORT: MediaSupport = MediaSupport {
    libav: true,
    ytdlp: true,
    mpv: false,
};

fn player() -> Player {
    let mut p = Player::new(PlayerState::default(), Size::new(1280.0, 720.0));
    p.system_language = "en".into();
    p.support = Some(SUPPORT);
    p
}

fn item(url: &str) -> MediaItem {
    ewe_player_core::media::to_media_item(url).expect("a link")
}

fn playing(urls: &[&str]) -> Player {
    let mut p = player();
    let _ = p.play_videos(urls.iter().map(|u| item(u)).collect(), false, Vec::new());
    p
}

fn send(p: &mut Player, msg: Msg) {
    let core = test::core::<Player>();
    let _ = ewe::app::App::update(p, &core, Message::Video(msg));
}

/// The worker's answer for the ask out for `url`, as the runtime hands it back.
fn answer(p: &mut Player, url: &str, r: ResolvedLink) {
    let seq = p.video.links.asking(url).expect("an ask is out");
    send(
        p,
        Msg::Link(LinkMsg::Resolved(seq, url.into(), Box::new(r))),
    );
}

fn shows(p: &Player, words: &[&str]) {
    let core = test::core::<Player>();
    let mut ui = test::dark().app(p, &core);
    for w in words {
        assert!(ui.has_text(w), "the window shows {w:?}");
    }
}

fn hides(p: &Player, words: &[&str]) {
    let core = test::core::<Player>();
    let mut ui = test::dark().app(p, &core);
    for w in words {
        assert!(!ui.has_text(w), "the window does not show {w:?}");
    }
}

fn current_link(p: &Player) -> Option<&ResolvedLink> {
    let it = p.item()?;
    p.video
        .link
        .as_ref()
        .filter(|(path, _)| *path == it.path)
        .map(|(_, l)| l)
}

/// The session failed (no GStreamer in tests: the "session" is id 0).
fn session_error(p: &mut Player) {
    let sid = p.video.sid;
    send(
        p,
        Msg::Event(
            sid,
            Event::Error {
                message: "Internal data stream error".into(),
                code: 2,
            },
        ),
    );
}

// ---------------------------------------------------------------------------------------
// pick() through the worker: what plays for each kind of page
// ---------------------------------------------------------------------------------------

#[test]
fn the_worker_picks_what_gstreamer_streams() {
    let base = &fixture().base;
    // HLS master before the progressive file (seeks, separate audio renditions)
    let r = ask(&page("hls"));
    assert_eq!(
        (r.kind.as_str(), r.route.as_deref()),
        ("stream", Some("hls"))
    );
    assert_eq!(r.url, format!("{base}/media/hls_variant/index.m3u8"));
    assert_eq!(r.title.as_deref(), Some("Big Buck Bunny"));
    assert_eq!(r.duration, Some(635.0));
    assert_eq!(r.site.as_deref(), Some("youtube.com"));
    assert_eq!(r.thumbnail, Some(format!("{base}/thumb.webp")));
    // progressive: the tallest up to 1080 lines
    let r = ask(&page("clip"));
    assert_eq!(r.route.as_deref(), Some("progressive"));
    assert_eq!(r.url, format!("{base}/media/1080.mp4"));
    // DASH when there is nothing else; a page of one video as a playlist
    let r = ask(&page("dash"));
    assert_eq!(
        (r.route.as_deref(), r.title.as_deref()),
        (Some("dash"), Some("A national hero"))
    );
    // split video + audio: unplayable (mpv); DRM: locked; a playlist: entries
    let r = ask(&page("split"));
    assert_eq!(
        (r.kind.as_str(), r.problem.as_deref()),
        ("failed", Some("unplayable"))
    );
    let r = ask(&page("drm"));
    assert_eq!(
        (r.kind.as_str(), r.problem.as_deref(), r.site.as_deref()),
        ("page", Some("drm"), Some("vimeo.com"))
    );
    let r = ask(&page("list"));
    assert_eq!(r.kind, "playlist");
    assert_eq!(
        r.entries,
        vec![
            LinkEntry {
                url: page("hls"),
                title: Some("One".into()),
                duration: Some(61.0),
            },
            LinkEntry {
                url: page("clip"),
                title: None,
                duration: None,
            },
        ]
    );
    // yt-dlp's own words, its advice cut; a site it does not know
    let r = ask(&page("private"));
    assert_eq!(
        (r.kind.as_str(), r.problem.as_deref()),
        ("failed", Some("error"))
    );
    assert_eq!(
        r.message.as_deref(),
        Some("Private video. Sign in if you've been granted access to this video.")
    );
    let r = ask(&page("nothing-here"));
    assert_eq!(
        (r.kind.as_str(), r.problem.as_deref()),
        ("page", Some("no-video"))
    );
}

#[test]
fn media_links_play_as_they_are() {
    let base = &fixture().base;
    // by the name: no question at all
    let named = format!("{base}/media/Clip.mp4?t=1");
    let r = ask(&named);
    assert_eq!(
        (r.kind.as_str(), r.route.as_deref()),
        ("direct", Some("file"))
    );
    let hls = format!("{base}/media/live/master.m3u8");
    assert_eq!(ask(&hls).route.as_deref(), Some("hls"));
    // by what the server answers (curl): video/mp4
    let typed = format!("{base}/media/stream");
    let r = ask(&typed);
    assert_eq!(
        (r.kind.as_str(), r.route.as_deref()),
        ("direct", Some("file"))
    );
    for u in [&named, &hls, &typed] {
        assert_eq!(asked(u), 0, "yt-dlp was never asked about {u}");
    }
    assert_eq!(asked(&page("clip-once")), 0);
    ask(&page("clip-once"));
    assert_eq!(asked(&page("clip-once")), 1, "a page is");

    // in the window: no ask, the session starts at once
    let url = format!("{base}/media/Clip.mp4");
    let p = playing(&[&url]);
    assert_eq!(p.video.resolving, None);
    assert_eq!(p.video.links.asking(&url), None);
    assert_eq!(current_link(&p).map(|l| l.kind.as_str()), Some("direct"));
}

#[test]
fn without_yt_dlp_a_page_says_so() {
    let r = ask_with(&page("hls"), Some("/nonexistent/yt-dlp"));
    assert_eq!(
        (r.kind.as_str(), r.problem.as_deref()),
        ("page", Some("no-ytdlp"))
    );
    let url = page("hls");
    let mut p = playing(&[&url]);
    answer(&mut p, &url, r);
    let f = p.failure().expect("the error page");
    assert_eq!(f.kind, FailureKind::NeedsYtdlp);
    shows(
        &p,
        &[
            "This is a web page, not a video file",
            "ewe Player gets the video out of a page with yt-dlp, which is not installed. Install it with Komble or `sudo pacman -S yt-dlp`.",
            "Open in ewe Browser",
        ],
    );
    hides(&p, &["Getting the video…", "Try again", "Open in mpv"]);
}

// ---------------------------------------------------------------------------------------
// The flows of VideoPlayer.tsx
// ---------------------------------------------------------------------------------------

#[test]
fn a_page_is_asked_about_only_when_current_and_says_getting_the_video() {
    let (one, two) = (page("hls"), page("clip"));
    let mut p = playing(&[&one, &two]);
    assert_eq!(p.page(), Page::Video);
    // the first is being asked about; the second is not yet
    assert_eq!(p.video.resolving.as_deref(), Some(one.as_str()));
    assert!(p.video.links.asking(&one).is_some());
    assert!(p.video.links.asking(&two).is_none());
    let host = link_host(&one);
    shows(&p, &["Getting the video…", &host]);
    assert!(p.failure().is_none());

    // the answer: the stream, its title and length into the queue
    answer(&mut p, &one, ask(&one));
    assert_eq!(p.video.resolving, None);
    let l = current_link(&p).expect("the link");
    assert_eq!(
        (l.kind.as_str(), l.route.as_deref()),
        ("stream", Some("hls"))
    );
    let it = p.item().unwrap();
    assert_eq!(it.title.as_deref(), Some("Big Buck Bunny"));
    assert_eq!(it.duration, Some(635.0));
    assert!(it.thumbnail.as_deref().unwrap().ends_with("/thumb.webp"));
    assert_eq!(p.title_of_item(), "Big Buck Bunny");
    hides(&p, &["Getting the video…"]);
    shows(&p, &["Big Buck Bunny", "1 of 2"]);

    // the next one is asked about when it becomes current
    send(&mut p, Msg::Next);
    assert_eq!(p.video.resolving.as_deref(), Some(two.as_str()));
    assert!(p.video.links.asking(&two).is_some());
}

#[test]
fn an_answer_is_kept_for_the_hour_and_used_when_the_link_comes_back() {
    let (one, two) = (page("hls"), page("clip"));
    let mut p = playing(&[&one, &two]);
    answer(&mut p, &one, ask(&one));
    send(&mut p, Msg::Next);
    answer(&mut p, &two, ask(&two));
    // back to the first: the kept answer, no ask, no "Getting the video…"
    send(&mut p, Msg::Goto(0));
    assert_eq!(p.video.links.asking(&one), None);
    assert_eq!(p.video.resolving, None);
    assert_eq!(current_link(&p).map(|l| l.kind.as_str()), Some("stream"));
    // a page with no video is kept too (it is an answer, not a failure)…
    let nothing = page("nothing-here");
    let mut q = playing(&[&nothing, &one]);
    answer(&mut q, &nothing, ask(&nothing));
    assert_eq!(q.failure().unwrap().kind, FailureKind::Page);
    send(&mut q, Msg::Next);
    send(&mut q, Msg::Goto(0));
    assert_eq!(q.video.links.asking(&nothing), None);
    assert_eq!(q.failure().unwrap().kind, FailureKind::Page);
    // …but a failed ask is not: it is asked again when it comes back
    let private = page("private");
    let mut r = playing(&[&private, &one]);
    answer(&mut r, &private, ask(&private));
    assert_eq!(r.failure().unwrap().title, "Could not get the video");
    send(&mut r, Msg::Next);
    send(&mut r, Msg::Goto(0));
    assert!(r.video.links.asking(&private).is_some());
}

#[test]
fn an_answer_for_a_link_no_longer_current_only_fills_the_cache() {
    let (one, two) = (page("hls"), page("clip"));
    let mut p = playing(&[&one, &two]);
    let late = ask(&one);
    send(&mut p, Msg::Next);
    assert_eq!(p.video.resolving.as_deref(), Some(two.as_str()));
    answer(&mut p, &one, late);
    // still asking about the second, nothing of the first on screen
    assert_eq!(p.video.resolving.as_deref(), Some(two.as_str()));
    assert!(current_link(&p).is_none());
    assert_eq!(p.title_of_item(), link_host(&two));
    // the first, when it comes back, plays from the cache
    send(&mut p, Msg::Goto(0));
    assert_eq!(p.video.links.asking(&one), None);
    assert_eq!(current_link(&p).map(|l| l.kind.as_str()), Some("stream"));
}

#[test]
fn a_link_asked_about_again_while_its_ask_is_out_waits_for_that_answer() {
    let (one, two) = (page("hls"), page("clip"));
    let mut p = playing(&[&one, &two]);
    let first = p.video.links.asking(&one).unwrap();
    send(&mut p, Msg::Next);
    send(&mut p, Msg::Goto(0));
    // one ask, still the same; "Getting the video…" again
    assert_eq!(p.video.links.asking(&one), Some(first));
    assert_eq!(p.video.resolving.as_deref(), Some(one.as_str()));
    answer(&mut p, &one, ask(&one));
    assert_eq!(current_link(&p).map(|l| l.kind.as_str()), Some("stream"));
}

#[test]
fn a_playlist_page_becomes_queue_entries_in_its_place() {
    let local = "/v/Intro.mp4";
    let list = page("list");
    let mut p = playing(&[local, &list]);
    send(&mut p, Msg::Next);
    answer(&mut p, &list, ask(&list));
    let paths: Vec<&str> = p.video.queue.iter().map(|i| i.path.as_str()).collect();
    assert_eq!(
        paths,
        vec![local, page("hls").as_str(), page("clip").as_str()]
    );
    assert_eq!(p.video.index, 1);
    let one = &p.video.queue[1];
    assert_eq!(
        (one.title.as_deref(), one.duration, one.remote),
        (Some("One"), Some(61.0), true)
    );
    assert_eq!(one.name, link_host(&page("hls")));
    // the first entry is current, and asked about
    assert!(p.video.links.asking(&page("hls")).is_some());
    shows(&p, &["2 videos from the playlist", "2 of 3"]);
}

#[test]
fn a_stream_that_fails_is_asked_for_again_once() {
    let url = page("hls");
    let mut p = playing(&[&url]);
    answer(&mut p, &url, ask(&url));
    let before = p.video.links.asking(&url);
    assert!(before.is_none());
    // the address expired: asked again, at once ("Getting the video…")
    session_error(&mut p);
    assert_eq!(p.video.links.retried_for(), Some(url.as_str()));
    assert!(p.video.links.asking(&url).is_some());
    assert_eq!(p.video.resolving.as_deref(), Some(url.as_str()));
    assert!(!p.video.explaining);
    answer(&mut p, &url, ask(&url));
    assert_eq!(current_link(&p).map(|l| l.kind.as_str()), Some("stream"));
    // it fails again: now the error page says why (ffprobe first)
    session_error(&mut p);
    assert!(p.video.explaining);
    assert!(p.video.links.asking(&url).is_none());
    send(&mut p, Msg::Explained(url.clone(), None, SUPPORT, Some(2)));
    let f = p.failure().expect("the error page");
    assert_eq!(f.title, "Cannot play Big Buck Bunny");
    assert_eq!(f.detail, "The connection broke while it was loading.");
    shows(
        &p,
        &[
            "Cannot play Big Buck Bunny",
            "The connection broke while it was loading.",
            "Try again",
            "Open in ewe Browser",
        ],
    );
}

#[test]
fn a_media_link_that_fails_is_not_asked_about() {
    let url = format!("{}/media/Clip.mp4", fixture().base);
    let mut p = playing(&[&url]);
    session_error(&mut p);
    assert!(p.video.explaining, "straight to the error page");
    assert_eq!(p.video.links.retried_for(), None);
    let streams = [probed("video", "h264")];
    send(
        &mut p,
        Msg::Explained(url.clone(), Some(streams.to_vec()), SUPPORT, Some(3)),
    );
    let f = p.failure().unwrap();
    assert_eq!(
        f.detail,
        "It uses H.264 video. The decoder for it on this machine refused the stream."
    );
    // mpv is not on PATH here: only the browser
    assert_eq!(f.actions, vec![FailureAction::Mpv, FailureAction::Browser]);
    shows(&p, &["Open in ewe Browser"]);
    hides(&p, &["Open in mpv", "Open with another app"]);
}

#[test]
fn try_again_asks_afresh_and_drops_the_ask_it_replaces() {
    let url = page("private");
    let mut p = playing(&[&url]);
    let old = p.video.links.asking(&url).unwrap();
    let r = ask(&url);
    answer(&mut p, &url, r.clone());
    assert_eq!(p.failure().unwrap().title, "Could not get the video");
    shows(
        &p,
        &[
            "Could not get the video",
            "Private video. Sign in if you've been granted access to this video.",
            "Try again",
            "Open in ewe Browser",
        ],
    );
    // the button says Retry; Retry asks afresh
    {
        let core = test::core::<Player>();
        let mut ui = test::dark().app(&p, &core);
        ui.click_text("Try again");
        assert!(
            ui.messages()
                .iter()
                .any(|m| matches!(m, Message::Video(Msg::Failure(FailureAction::Retry))))
        );
    }
    send(&mut p, Msg::Retry);
    assert!(p.failure().is_none());
    let fresh = p.video.links.asking(&url).expect("asked afresh");
    assert_ne!(fresh, old);
    shows(&p, &["Getting the video…"]);
    // Try again while asking: the older ask's answer is dropped when it lands
    send(&mut p, Msg::Retry);
    let newest = p.video.links.asking(&url).unwrap();
    assert_ne!(newest, fresh);
    send(
        &mut p,
        Msg::Link(LinkMsg::Resolved(fresh, url.clone(), Box::new(r.clone()))),
    );
    assert!(p.failure().is_none(), "the replaced answer is dropped");
    assert_eq!(p.video.resolving.as_deref(), Some(url.as_str()));
    send(
        &mut p,
        Msg::Link(LinkMsg::Resolved(newest, url.clone(), Box::new(r))),
    );
    assert!(p.failure().is_some());
}

#[test]
fn try_again_allows_one_more_fresh_ask() {
    let url = page("hls");
    let mut p = playing(&[&url]);
    answer(&mut p, &url, ask(&url));
    session_error(&mut p);
    answer(&mut p, &url, ask(&url));
    session_error(&mut p);
    send(&mut p, Msg::Explained(url.clone(), None, SUPPORT, Some(2)));
    assert!(p.failure().is_some());
    send(&mut p, Msg::Retry);
    assert_eq!(p.video.links.retried_for(), None);
    answer(&mut p, &url, ask(&url));
    session_error(&mut p);
    assert!(
        p.video.links.asking(&url).is_some(),
        "asked for again once more"
    );
}

#[test]
fn the_stall_watchdog_asks_again_once_then_says_the_connection_broke() {
    assert_eq!(STALL.as_secs(), 20);
    let url = page("hls");
    let mut p = playing(&[&url]);
    answer(&mut p, &url, ask(&url));
    let watch = p.video.links.stall_watch();
    // an older watch is over
    send(&mut p, Msg::Link(LinkMsg::Stall(watch - 1)));
    assert!(p.video.links.asking(&url).is_none());
    // 20 s and nothing loaded: asked again
    send(&mut p, Msg::Link(LinkMsg::Stall(watch)));
    assert!(p.video.links.asking(&url).is_some());
    assert_eq!(p.video.links.retried_for(), Some(url.as_str()));
    answer(&mut p, &url, ask(&url));
    // stalled again: given up on, the session gone, the page after ffprobe
    let watch = p.video.links.stall_watch();
    send(&mut p, Msg::Link(LinkMsg::Stall(watch)));
    assert!(p.video.links.asking(&url).is_none());
    assert!(p.video.explaining);
    assert!(p.video.session.is_none());
    send(&mut p, Msg::Explained(url.clone(), None, SUPPORT, Some(2)));
    assert_eq!(
        p.failure().unwrap().detail,
        "The connection broke while it was loading."
    );
}

#[test]
fn the_stall_watchdog_leaves_a_link_that_loaded_and_what_is_not_current() {
    let url = page("hls");
    let mut p = playing(&[&url, "/v/Next.mp4"]);
    answer(&mut p, &url, ask(&url));
    // it prerolled: loading went fine
    let sid = p.video.sid;
    send(
        &mut p,
        Msg::Event(
            sid,
            Event::Ready {
                first_frame: std::time::Duration::ZERO,
                decoders: Vec::new(),
            },
        ),
    );
    let watch = p.video.links.stall_watch();
    send(&mut p, Msg::Link(LinkMsg::Stall(watch)));
    assert!(p.video.links.asking(&url).is_none());
    assert!(!p.video.explaining);
    // another item came: the watch of the link is over
    let mut q = playing(&[&url, "/v/Next.mp4"]);
    answer(&mut q, &url, ask(&url));
    let watch = q.video.links.stall_watch();
    send(&mut q, Msg::Next);
    send(&mut q, Msg::Link(LinkMsg::Stall(watch)));
    assert!(!q.video.explaining);
    assert!(q.failure().is_none());
}

#[test]
fn the_error_pages_of_links_and_their_buttons() {
    // DRM: locked, the site only
    let drm = page("drm");
    let mut p = playing(&[&drm]);
    answer(&mut p, &drm, ask(&drm));
    shows(
        &p,
        &[
            "This video is locked",
            "vimeo.com protects it with DRM, so it plays only on the site itself.",
            "Open in ewe Browser",
        ],
    );
    hides(&p, &["Try again", "Getting the video…"]);

    // a site yt-dlp does not know: a web page with no video
    let nothing = page("nothing-here");
    let mut p = playing(&[&nothing]);
    answer(&mut p, &nothing, ask(&nothing));
    shows(
        &p,
        &[
            "This is a web page, not a video file",
            "ewe Player found no video on it that it can play.",
        ],
    );

    // split pieces: mpv only when it is there; with a next item, Next is the primary
    let split = page("split");
    let mut p = playing(&[&split, "/v/Next.mp4"]);
    answer(&mut p, &split, ask(&split));
    let host = link_host(&split);
    shows(
        &p,
        &[
            "Cannot play A talk",
            &format!("{host} sends this video in a form ewe Player cannot stream."),
            "Open in ewe Browser",
            "Next",
        ],
    );
    hides(&p, &["Open in mpv"]);
    p.support = Some(MediaSupport {
        libav: true,
        ytdlp: true,
        mpv: true,
    });
    shows(&p, &["Open in mpv"]);
    let core = test::core::<Player>();
    let mut ui = test::dark().app(&p, &core);
    ui.click_text("Open in mpv");
    ui.click_text("Open in ewe Browser");
    let asked: Vec<FailureAction> = ui
        .messages()
        .into_iter()
        .filter_map(|m| match m {
            Message::Video(Msg::Failure(a)) => Some(a),
            _ => None,
        })
        .collect();
    assert_eq!(asked, vec![FailureAction::Mpv, FailureAction::Browser]);
}

#[test]
fn mpv_pauses_this_one_or_says_it_could_not_start() {
    let split = page("split");
    let mut p = playing(&[&split]);
    send(&mut p, Msg::Link(LinkMsg::InMpv(Ok(()))));
    send(
        &mut p,
        Msg::Link(LinkMsg::InMpv(Err("mpv is not installed".into()))),
    );
    shows(&p, &["Could not open mpv: mpv is not installed"]);
}

#[test]
fn a_local_file_is_never_asked_about() {
    let p = playing(&["/v/Sunrise Timelapse.mp4"]);
    assert_eq!(p.video.resolving, None);
    assert!(p.video.link.is_none());
    hides(&p, &["Getting the video…"]);
}

#[test]
fn a_source_that_gives_up_before_anything_loaded_is_a_broken_connection() {
    // souphttpsrc's own timeout on a server that never answers (2026-12-13, loopback)
    let timeout = "Internal data stream error. (../gstreamer/libs/gst/base/gstbasesrc.c(3187): gst_base_src_loop (): /GstPlayBin3:playbin3-0/GstURIDecodeBin3:uridecodebin3/GstURISourceBin:urisourcebin0/GstSoupHTTPSrc:souphttpsrc0:\nstreaming stopped, reason error (-5))";
    let decoder = "Internal data stream error. (gstvideodecoder.c: /GstPlayBin3:playbin3-0/GstURIDecodeBin3:uridecodebin3/GstDecodebin3:decodebin3-0/avdec_wmv2:avdec_wmv2-0)";
    let url = format!("{}/media/Clip.mp4", fixture().base);
    let mut p = playing(&[&url]);
    assert_eq!(p.link_error_code(4, timeout), 2);
    assert_eq!(
        p.link_error_code(4, decoder),
        4,
        "a decoder is no connection"
    );
    // once something loaded, the source's error is what it says
    let sid = p.video.sid;
    send(
        &mut p,
        Msg::Event(
            sid,
            Event::Ready {
                first_frame: std::time::Duration::ZERO,
                decoders: Vec::new(),
            },
        ),
    );
    assert_eq!(p.link_error_code(4, timeout), 4);
    // a file is never a connection
    let q = playing(&["/v/Holiday.wmv"]);
    assert_eq!(q.link_error_code(4, timeout), 4);
    // the source and its typefind both fail: one explanation
    let mut r = playing(&[&url]);
    session_error(&mut r);
    assert!(r.video.explaining);
    send(&mut r, Msg::Explained(url.clone(), None, SUPPORT, Some(2)));
    let first = r.failure().unwrap();
    session_error(&mut r);
    assert!(
        !r.video.explaining,
        "the page stays, nobody asks ffprobe again"
    );
    assert_eq!(r.failure().unwrap(), first);
    assert_eq!(
        first.actions,
        vec![FailureAction::Retry, FailureAction::Browser]
    );
}
