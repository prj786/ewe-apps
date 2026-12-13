//! Books: EPUB and FB2 read by `ewe-book` (Blitz on the caller's thread, as
//! the tab's worker runs it) and the book view under ewe::test — chapters from
//! the zip, the gate refusing the network, pages that do not move for a given
//! size, the contents, the place kept as a CFI and found again, the launch
//! flags, Kindle books, FB2 and its notes.

use std::io::Write;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ewe::iced::Size;
use ewe::iced::keyboard::{Key, Modifiers, key::Named};
use ewe::test;
use ewe_book::engine::paginate;
use ewe_book::{Flow, LinkTo, Look, OpenError, Paper, Place, Reader, Target, cfi, frame};
use ewe_viewer_next::app::{Message, TabMsg, View, Viewer};
use ewe_viewer_next::view::book::{self, BookView, Theme};

const SIZE: Size = Size::new(1280.0, 720.0);

fn png(w: u32, h: u32) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([90, 140, 90]));
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    out.into_inner()
}

fn words(n: usize, seed: usize) -> String {
    const W: &[&str] = &[
        "wool", "meadow", "flock", "shepherd", "grass", "fold", "lamb", "hill", "dog", "gate",
        "morning", "rain", "stone", "wall", "bell",
    ];
    (0..n)
        .map(|i| W[(i * 7 + seed * 3) % W.len()])
        .collect::<Vec<_>>()
        .join(" ")
}

/// An EPUB 3 with `chapters` chapters of `paras` paragraphs, a stylesheet, a
/// picture, a nav document, a footnote, and whatever `extra` adds to chapter 1.
fn epub(dir: &Path, name: &str, chapters: usize, paras: usize, extra: &str) -> PathBuf {
    let path = dir.join(name);
    let f = std::fs::File::create(&path).unwrap();
    let mut z = zip::ZipWriter::new(f);
    let o =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let put = |z: &mut zip::ZipWriter<std::fs::File>, n: &str, b: &[u8]| {
        z.start_file(n, o).unwrap();
        z.write_all(b).unwrap();
    };
    put(&mut z, "mimetype", b"application/epub+zip");
    put(
        &mut z,
        "META-INF/container.xml",
        br#"<?xml version="1.0"?><container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
    );
    put(
        &mut z,
        "OEBPS/style.css",
        b"body{line-height:1.5} h1{font-size:1.6em} .mark{color:#ff0000}",
    );
    put(&mut z, "OEBPS/images/sheep.png", &png(300, 200));
    let mut items = String::new();
    let mut spine = String::new();
    let mut nav = String::new();
    for c in 1..=chapters {
        let mut body = String::new();
        for p in 0..paras {
            let id = if p == paras / 2 { " id=\"middle\"" } else { "" };
            body.push_str(&format!("<p{id}>{}.</p>", words(60 + (p * 13) % 50, c + p)));
        }
        let more = if c == 1 { extra } else { "" };
        let x = format!(
            r##"<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>Chapter {c}</title><link rel="stylesheet" href="style.css"/>{more}</head><body><h1>Chapter&nbsp;{c}</h1><img src="images/sheep.png" alt="a sheep"/><p>A note<a epub:type="noteref" href="#n{c}">{c}</a> and the <a href="c{n}.xhtml#middle">next chapter</a> and <a href="https://example.org/">the web</a>.</p>{body}<aside epub:type="footnote" id="n{c}"><p>The note of chapter {c}.</p></aside></body></html>"##,
            n = c % chapters + 1
        );
        put(&mut z, &format!("OEBPS/c{c}.xhtml"), x.as_bytes());
        items.push_str(&format!(
            r#"<item id="c{c}" href="c{c}.xhtml" media-type="application/xhtml+xml"/>"#
        ));
        spine.push_str(&format!(r#"<itemref idref="c{c}"/>"#));
        nav.push_str(&format!(
            r##"<li><a href="c{c}.xhtml">Chapter {c}</a><ol><li><a href="c{c}.xhtml#middle">The middle</a></li></ol></li>"##
        ));
    }
    put(
        &mut z,
        "OEBPS/nav.xhtml",
        format!(r#"<?xml version="1.0" encoding="utf-8"?><html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops"><head><title>Contents</title></head><body><nav epub:type="toc"><ol>{nav}</ol></nav></body></html>"#).as_bytes(),
    );
    put(
        &mut z,
        "OEBPS/content.opf",
        format!(r#"<?xml version="1.0" encoding="utf-8"?><package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">urn:uuid:test-book</dc:identifier><dc:title>The Test Flock</dc:title><dc:creator>A. Shepherd</dc:creator><dc:creator>B. Dog</dc:creator><dc:language>en</dc:language></metadata><manifest><item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/><item id="css" href="style.css" media-type="text/css"/><item id="img" href="images/sheep.png" media-type="image/png"/>{items}</manifest><spine>{spine}</spine></package>"#).as_bytes(),
    );
    z.finish().unwrap();
    path
}

fn look(width: f32, height: f32, font: u32) -> Look {
    let f = frame::paged(width, height);
    Look {
        flow: Flow::Paged,
        width: f.column_width,
        height: f.height,
        image_max: Some(f.image_max),
        font,
        paper: Paper::Light,
        scale: 1.0,
    }
}

#[test]
fn an_epubs_chapters_come_from_the_zip_with_their_styles_and_pictures() {
    let dir = tempfile::tempdir().unwrap();
    let p = epub(dir.path(), "flock.epub", 3, 12, "");
    let mut r = Reader::open(&p).unwrap();
    let info = r.info().clone();
    assert_eq!(info.title.as_deref(), Some("The Test Flock"));
    assert_eq!(info.author.as_deref(), Some("A. Shepherd, B. Dog"));
    assert_eq!(info.sections.len(), 3);
    assert_eq!(info.sections[1].path, "OEBPS/c2.xhtml");
    assert!(info.sections.iter().all(|s| s.size > 0 && s.linear));
    assert_eq!(info.toc.len(), 3);
    assert_eq!(info.toc[0].label, "Chapter 1");
    assert_eq!(info.toc[2].target, Some((2, None)));
    assert_eq!(
        info.toc[1].children[0].target,
        Some((1, Some("middle".into())))
    );

    let l = look(1280.0, 637.0, 100);
    let laid = r.layout(0, &l).unwrap();
    assert!(laid.height > 1000.0, "{}", laid.height);
    assert!(laid.pages.len() >= 3);
    // the stylesheet and the picture were answered from the book, nothing refused
    assert!(r.answered() >= 2, "{}", r.answered());
    assert!(r.refused().is_empty(), "{:?}", r.refused());
    // a painted page is the page colour with ink on it
    let (s, e) = laid.pages[0];
    let tile = r.paint(0, &l, s, e - s).unwrap();
    assert_eq!(tile.width, l.width.round() as u32);
    let px = |x: u32, y: u32| {
        let i = ((y * tile.width + x) * 4) as usize;
        [tile.rgba[i], tile.rgba[i + 1], tile.rgba[i + 2]]
    };
    assert_eq!(px(tile.width - 2, 2), [0xff, 0xff, 0xff], "light paper");
    let inked = tile
        .rgba
        .chunks(4)
        .filter(|p| p[0] < 0x80 && p[1] < 0x80 && p[2] < 0x80)
        .count();
    assert!(inked > 500, "text is drawn ({inked} dark pixels)");
    let green = tile
        .rgba
        .chunks(4)
        .filter(|p| p[0] == 90 && p[1] == 140 && p[2] == 90)
        .count();
    assert!(
        green > 10_000,
        "the picture from the zip is drawn ({green})"
    );
}

#[test]
fn the_gate_refuses_the_network_and_files_outside_the_book() {
    // a listener the book points at: nothing may ever connect to it
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let port = listener.local_addr().unwrap().port();
    let extra = format!(
        r#"<link rel="stylesheet" href="http://127.0.0.1:{port}/remote.css"/><link rel="stylesheet" href="https://fonts.example/css2?family=Lato"/><style type="text/css">@import url("http://127.0.0.1:{port}/import.css"); @font-face {{ font-family: Far; src: url("https://fonts.example/far.woff2"); }} body {{ font-family: Far, serif; background-image: url("http://127.0.0.1:{port}/bg.png"); }}</style>"#
    );
    let dir = tempfile::tempdir().unwrap();
    let p = epub(dir.path(), "remote.epub", 1, 4, &extra);
    // remote and local pictures in the body too
    let mut r = Reader::open(&p).unwrap();
    let l = look(1280.0, 637.0, 100);
    let laid = r.layout(0, &l).unwrap();
    let (s, e) = laid.pages[0];
    let _ = r.paint(0, &l, s, e - s).unwrap();
    let refused = r.refused();
    for want in [
        format!("http://127.0.0.1:{port}/remote.css"),
        "https://fonts.example/css2?family=Lato".to_string(),
        format!("http://127.0.0.1:{port}/import.css"),
    ] {
        assert!(refused.contains(&want), "{want} not refused: {refused:?}");
    }
    assert!(
        refused
            .iter()
            .all(|u| !u.starts_with("book:") && !u.starts_with("data:")),
        "{refused:?}"
    );
    match listener.accept() {
        Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {}
        other => panic!("something reached the network: {other:?}"),
    }
    // the gate itself, for every scheme
    let book = ewe_book::Book::open(&p).unwrap();
    let gate = ewe_book::gate::new(book.store.clone(), Arc::new(Default::default()));
    for u in [
        "file:///etc/hostname",
        "https://example.org/a.png",
        "http://127.0.0.1:1/x",
        "ftp://example.org/x",
        "about:blank",
        "book://elsewhere/OEBPS/style.css",
    ] {
        assert!(
            gate.answer(&url::Url::parse(u).unwrap()).is_none(),
            "{u} was answered"
        );
    }
    assert!(
        gate.answer(&url::Url::parse("book://book/OEBPS/style.css").unwrap())
            .is_some()
    );
    assert!(
        gate.answer(&url::Url::parse("data:text/plain,hi").unwrap())
            .is_some()
    );
    assert_eq!(gate.refused().len(), 6);
}

#[test]
fn pages_are_cut_between_lines_and_do_not_move_for_a_size() {
    let dir = tempfile::tempdir().unwrap();
    let p = epub(dir.path(), "flock.epub", 2, 30, "");
    let l = look(1280.0, 637.0, 100);
    let a = Reader::open(&p).unwrap().layout(0, &l).unwrap();
    let b = Reader::open(&p).unwrap().layout(0, &l).unwrap();
    assert_eq!(a.pages, b.pages, "the same size gives the same pages");
    assert!(a.pages.len() > 5);
    for w in a.pages.windows(2) {
        assert!(w[0].0 < w[0].1 && w[0].1 <= w[1].0, "{:?}", a.pages);
    }
    for (s, e) in &a.pages {
        assert!(
            e - s <= l.height + 0.01,
            "a page taller than the column: {s}..{e}"
        );
    }
    // a narrower stage: one column, more pages; a larger text: more pages
    let one = look(700.0, 637.0, 100);
    assert_eq!(frame::paged(700.0, 637.0).columns.len(), 1);
    let narrow = Reader::open(&p).unwrap().layout(0, &one).unwrap();
    assert!(
        narrow.pages.len() > a.pages.len().div_ceil(2),
        "more screens"
    );
    let big = Reader::open(&p)
        .unwrap()
        .layout(0, &look(1280.0, 637.0, 150))
        .unwrap();
    assert!(big.pages.len() > a.pages.len());

    // the cutter itself: lines are never split, a heading goes with what follows
    let line = |t: f32| ewe_book::engine::Atom {
        top: t,
        bottom: t + 24.0,
        keep_next: false,
    };
    let mut atoms: Vec<_> = (0..40).map(|i| line(i as f32 * 24.0)).collect();
    let pages = paginate(&atoms, 960.0, 100.0);
    assert!(
        pages.iter().all(|(s, e)| ((e - s) % 24.0).abs() < 0.01),
        "{pages:?}"
    );
    atoms[3].keep_next = true; // a heading at 72..96, the page ends at 96
    let pages = paginate(&atoms, 960.0, 100.0);
    assert_eq!(pages[0], (0.0, 72.0), "the heading moves to the next page");
    assert_eq!(pages[1].0, 72.0);
}

#[test]
fn the_contents_and_links_find_their_places() {
    let dir = tempfile::tempdir().unwrap();
    let p = epub(dir.path(), "flock.epub", 3, 30, "");
    let mut r = Reader::open(&p).unwrap();
    let l = look(1280.0, 637.0, 100);
    let laid = r.layout(1, &l).unwrap();
    let middle = *laid
        .anchors
        .get("middle")
        .expect("the contents' anchor is measured");
    assert!(middle > 400.0, "{middle}");
    assert_eq!(
        r.locate(1, &l, &Target::Fragment("middle".into())),
        Some(Place::At(middle))
    );
    assert!(laid.page_at(middle) > 0);
    // the links of a section: the note it hides, the next chapter, the web
    let tos: Vec<&LinkTo> = laid.links.iter().map(|l| &l.to).collect();
    assert!(
        tos.contains(&&LinkTo::Note("The note of chapter 2.".into())),
        "{tos:?}"
    );
    assert!(
        tos.contains(&&LinkTo::Section(2, Some("middle".into()))),
        "{tos:?}"
    );
    assert!(
        tos.contains(&&LinkTo::Web("https://example.org/".into())),
        "{tos:?}"
    );
    // a link box is where its words are drawn
    let lb = laid
        .links
        .iter()
        .find(|l| matches!(l.to, LinkTo::Web(_)))
        .unwrap();
    assert_eq!(
        laid.link_at(lb.x + 1.0, lb.y + 1.0),
        Some(&LinkTo::Web("https://example.org/".into()))
    );
    // the hidden note, asked for by its fragment, comes back as words
    assert_eq!(
        r.locate(0, &l, &Target::Fragment("n1".into())),
        Some(Place::Note("The note of chapter 1.".into()))
    );
}

#[test]
fn the_place_is_kept_as_a_cfi_and_found_again() {
    let dir = tempfile::tempdir().unwrap();
    let p = epub(dir.path(), "flock.epub", 2, 40, "");
    let mut r = Reader::open(&p).unwrap();
    let l = look(1280.0, 637.0, 100);
    let laid = r.layout(1, &l).unwrap();
    for page in [0, 1, 3, laid.pages.len() - 1] {
        let at = laid.pages[page].0;
        let c = r.cfi_at(1, &l, at).unwrap();
        assert!(c.starts_with("epubcfi(/6/4!/4/"), "{c}");
        let parsed = cfi::parse(&c).unwrap();
        assert_eq!(parsed.section(), Some(1));
        let Some(Place::At(y)) = r.locate(1, &l, &Target::Cfi(parsed)) else {
            panic!("{c} not found");
        };
        assert_eq!(laid.page_at(y), page, "{c} → {y}");
    }
    // a larger text: the same words, on whichever page they now are
    let big = look(1280.0, 637.0, 150);
    let c = r.cfi_at(1, &l, laid.pages[4].0).unwrap();
    let Some(Place::At(y)) = r.locate(1, &big, &Target::Cfi(cfi::parse(&c).unwrap())) else {
        panic!()
    };
    let again = r.cfi_at(1, &big, y).unwrap();
    assert_eq!(
        cfi::parse(&again).unwrap().path[..2],
        cfi::parse(&c).unwrap().path[..2]
    );
    // what 0.8.1 wrote (a range over the page) finds its section and element
    let old = cfi::parse("epubcfi(/6/4!/4/20,/1:0,/1:40)").unwrap();
    let Some(Place::At(y)) = r.locate(1, &l, &Target::Cfi(old)) else {
        panic!()
    };
    assert!(y > 0.0);
}

#[test]
fn fb2_becomes_sections_with_its_notes_out_of_the_reading_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("flock.fb2");
    let body: String = (1..=3)
        .map(|c| {
            format!(
                "<section><title><p>Глава {c}</p></title><section><title><p>Part {c}a</p></title><p>{} <a l:href=\"#n{c}\" type=\"note\">{c}</a></p></section></section>",
                words(80, c)
            )
        })
        .collect();
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"windows-1251\"?><FictionBook xmlns=\"http://www.gribuser.ru/xml/fictionbook/2.0\" xmlns:l=\"http://www.w3.org/1999/xlink\"><description><title-info><author><first-name>Иван</first-name><last-name>Пастух</last-name></author><book-title>Отара</book-title><lang>ru</lang></title-info></description><body>{body}</body><body name=\"notes\"><section id=\"n1\"><p>Note one.</p></section></body></FictionBook>"
    );
    let (bytes, _, _) = encoding_rs::WINDOWS_1251.encode(&xml);
    std::fs::write(&path, &bytes).unwrap();
    let mut r = Reader::open(&path).unwrap();
    let info = r.info().clone();
    assert_eq!(info.title.as_deref(), Some("Отара"));
    assert_eq!(info.author.as_deref(), Some("Иван Пастух"));
    assert_eq!(info.sections.len(), 4);
    assert!(
        !info.sections[3].linear,
        "the notes are not in the reading order"
    );
    assert_eq!(info.toc[0].label, "Глава 1");
    assert_eq!(info.toc[1].children[0].label, "Part 2a");
    assert_eq!(info.toc[1].children[0].target, Some((1, Some("0".into()))));
    let l = look(1280.0, 637.0, 100);
    let laid = r.layout(1, &l).unwrap();
    assert!(
        laid.anchors.contains_key("0"),
        "the contents' mark is found"
    );
    // a note's link names only its id: it goes to the notes' section
    let first = r.layout(0, &l).unwrap();
    assert!(
        first
            .links
            .iter()
            .any(|k| k.to == LinkTo::Section(3, Some("n1".into()))),
        "{:?}",
        first.links
    );
    assert!(r.refused().is_empty(), "{:?}", r.refused());
}

#[test]
fn kindle_books_and_damaged_files_say_what_they_are() {
    let dir = tempfile::tempdir().unwrap();
    let mobi = dir.path().join("flock.mobi");
    let mut head = vec![0u8; 78];
    head[60..68].copy_from_slice(b"BOOKMOBI");
    std::fs::write(&mobi, &head).unwrap();
    assert_eq!(Reader::open(&mobi).unwrap_err(), OpenError::Kindle);
    let bad = dir.path().join("bad.epub");
    std::fs::write(&bad, b"PK\x03\x04 not really").unwrap();
    assert!(matches!(
        Reader::open(&bad).unwrap_err(),
        OpenError::Damaged(_)
    ));
    // the view: a Kindle book is the "cannot show this" page
    let mut app = Viewer::new(SIZE);
    let _ = app.open(vec![mobi], Vec::new());
    let View::Book(v) = &app.current().unwrap().view else {
        panic!("not a book tab")
    };
    assert!(matches!(v.status, book::Status::Kindle(_)));
}

// ── the view ──────────────────────────────────────────────────────────────

fn core() -> ewe::app::Core {
    test::core::<Viewer>()
}

fn book_of(app: &Viewer) -> &BookView {
    match &app.current().unwrap().view {
        View::Book(v) => v,
        _ => panic!("not a book tab"),
    }
}

fn send(app: &mut Viewer, m: book::Msg) {
    let id = app.current().unwrap().id;
    let _ = ewe::app::App::update(app, &core(), Message::Tab(id, Box::new(TabMsg::Book(m))));
}

/// Open `path` in a tab and feed the view what the worker would answer
/// (the simulator runs no task): the book, then the layouts it asks for.
fn book_tab(app: &mut Viewer, path: &Path, flags: &[&str]) -> Reader {
    let flags = flags.iter().map(|s| s.to_string()).collect();
    let _ = app.open(vec![path.to_path_buf()], flags);
    let mut r = Reader::open(path).unwrap();
    send(
        app,
        book::Msg::Opened(Box::new(Ok(Arc::new(r.info().clone())))),
    );
    settle(app, &mut r);
    r
}

/// Answer the layouts the view waits for, and the place it goes to.
fn settle(app: &mut Viewer, r: &mut Reader) {
    for _ in 0..4 {
        let ctx = app.ctx(true);
        let v = book_of(app);
        let look = v.look_for(&ctx);
        let generation = v.generation;
        let Some(section) = going(v) else { return };
        let laid = r.layout(section, &look);
        send(app, book::Msg::Laid(generation, section, Some(laid)));
        let v = book_of(app);
        if going(v).is_none() {
            return;
        }
        // a place to find: the worker's answer
        if let Some(t) = target(v) {
            let p = r.locate(section, &look, &t);
            send(app, book::Msg::Located(generation, section, p));
        }
    }
}

/// Answer the view's last "where is this" (the CFI it remembers).
fn answer_cfi(app: &mut Viewer, r: &mut Reader) {
    let ctx = app.ctx(true);
    let v = book_of(app);
    let look = v.look_for(&ctx);
    let (seq, section, top) = (v.cfi_seq(), v.section, v.top());
    let c = r.cfi_at(section, &look, top);
    send(app, book::Msg::Cfi(seq, c));
}

fn going(v: &BookView) -> Option<usize> {
    v.going_to().map(|g| g.0)
}

fn target(v: &BookView) -> Option<Target> {
    v.going_to().map(|g| g.1.clone())
}

#[test]
fn the_flags_choose_the_layout_the_colours_and_the_contents() {
    let dir = tempfile::tempdir().unwrap();
    let p = epub(dir.path(), "flock.epub", 3, 20, "");
    let mut app = Viewer::new(SIZE);
    let _r = book_tab(&mut app, &p, &["--flow=scrolled", "--theme=sepia", "--toc"]);
    let v = book_of(&app);
    assert_eq!(v.flow, Flow::Scrolled);
    assert_eq!(v.theme, Theme::Sepia);
    assert!(v.toc);
    assert!(v.ready());
    assert_eq!(
        app.current().unwrap().title,
        "The Test Flock",
        "the book's title names the tab"
    );
    let pin = test::dark();
    let core = core();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Contents"));
    assert!(ui.has_text("Chapter 2"));
    assert!(ui.has_text("Scroll"));
    assert!(ui.has_text("100%"));
    let ctx = app.ctx(true);
    let (fraction, loc, total, minutes) = book_of(&app).progress(&ctx).unwrap();
    let meta = format!(
        "A. Shepherd, B. Dog · {} of {total} · {}% · {} min left",
        loc + 1,
        (fraction * 100.0).round(),
        (minutes.round() as i64).max(1)
    );
    assert!(ui.has_text(&meta), "the author and where you are: {meta}");

    // without flags: the settings (0.8.1's defaults: pages, follow the desktop, no contents)
    let mut app = Viewer::new(SIZE);
    let _r = book_tab(&mut app, &p, &[]);
    let v = book_of(&app);
    assert_eq!(
        (v.flow, v.theme, v.toc, v.font),
        (Flow::Paged, Theme::Auto, false, 100)
    );
    app.settings.book_font = 135;
    app.settings.book_theme = "dark".into();
    app.settings.book_flow = "scrolled".into();
    let q = epub(dir.path(), "other.epub", 1, 4, "");
    let _r = book_tab(&mut app, &q, &[]);
    let v = book_of(&app);
    assert_eq!(
        (v.flow, v.theme, v.font),
        (Flow::Scrolled, Theme::Dark, 135)
    );
}

fn key(app: &mut Viewer, k: Key, letter: Option<char>, mods: Modifiers) {
    let _ = ewe::app::App::update(app, &core(), Message::Key(k, letter, mods, false));
}

#[test]
fn keys_turn_pages_across_chapters_and_step_the_text_size() {
    let dir = tempfile::tempdir().unwrap();
    let p = epub(dir.path(), "flock.epub", 3, 30, "");
    let mut app = Viewer::new(SIZE);
    let mut r = book_tab(&mut app, &p, &[]);
    let per = {
        let ctx = app.ctx(true);
        book_of(&app).per_screen(&ctx)
    };
    assert_eq!(per, 2, "two columns at 1280 × 720");
    assert_eq!((book_of(&app).section, book_of(&app).page), (0, 0));
    key(
        &mut app,
        Key::Named(Named::ArrowRight),
        None,
        Modifiers::empty(),
    );
    assert_eq!(book_of(&app).page, 2);
    key(
        &mut app,
        Key::Character("j".into()),
        Some('j'),
        Modifiers::empty(),
    );
    assert_eq!(book_of(&app).page, 4);
    key(&mut app, Key::Named(Named::Space), None, Modifiers::SHIFT);
    assert_eq!(book_of(&app).page, 2, "Shift+Space goes back");
    // to the end of the chapter, then into the next
    for _ in 0..100 {
        key(
            &mut app,
            Key::Named(Named::PageDown),
            None,
            Modifiers::empty(),
        );
        settle(&mut app, &mut r);
        if book_of(&app).section != 0 {
            break;
        }
    }
    assert_eq!(book_of(&app).section, 1, "past the end: the next chapter");
    assert_eq!(book_of(&app).page, 0);
    // back over the start: the previous chapter's last screen
    key(
        &mut app,
        Key::Character("k".into()),
        Some('k'),
        Modifiers::empty(),
    );
    settle(&mut app, &mut r);
    let v = book_of(&app);
    assert_eq!(v.section, 0);
    let last = v.laid[&0].pages.len() - 1;
    assert_eq!(v.page, last - last % per);
    // Home: the book's start
    key(&mut app, Key::Named(Named::Home), None, Modifiers::empty());
    settle(&mut app, &mut r);
    assert_eq!((book_of(&app).section, book_of(&app).page), (0, 0));
    // the text size steps and is a setting; Ctrl+0 is 100 %
    key(
        &mut app,
        Key::Character("=".into()),
        Some('='),
        Modifiers::CTRL,
    );
    settle(&mut app, &mut r);
    assert_eq!(book_of(&app).font, 110);
    assert_eq!(app.settings.book_font, 110);
    key(
        &mut app,
        Key::Character("-".into()),
        Some('-'),
        Modifiers::CTRL,
    );
    key(
        &mut app,
        Key::Character("-".into()),
        Some('-'),
        Modifiers::CTRL,
    );
    settle(&mut app, &mut r);
    assert_eq!(book_of(&app).font, 90);
    key(
        &mut app,
        Key::Character("0".into()),
        Some('0'),
        Modifiers::CTRL,
    );
    settle(&mut app, &mut r);
    assert_eq!(book_of(&app).font, 100);
    // T opens the contents and remembers it
    key(
        &mut app,
        Key::Character("t".into()),
        Some('t'),
        Modifiers::empty(),
    );
    assert!(book_of(&app).toc);
    assert!(app.settings.book_toc);
}

#[test]
fn the_contents_go_to_their_places_and_the_place_is_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let p = epub(dir.path(), "flock.epub", 3, 40, "");
    let mut app = Viewer::new(SIZE);
    let mut r = book_tab(&mut app, &p, &["--toc"]);
    send(&mut app, book::Msg::Go(2, Some("middle".into())));
    settle(&mut app, &mut r);
    let v = book_of(&app);
    assert_eq!(v.section, 2);
    assert!(v.page > 0, "the middle of chapter 3 is not its first page");
    let per = {
        let ctx = app.ctx(true);
        v.per_screen(&ctx)
    };
    let laid = &v.laid[&2];
    let at = laid.page_at(laid.anchors["middle"]);
    assert!(
        (v.page..v.page + per).contains(&at),
        "the middle is on the screen"
    );
    // the contents mark the entry the screen starts in (foliate's `TOCProgress`)
    let entry = v.current_entry().unwrap();
    let flat = v.info.as_ref().unwrap().toc_flat();
    let label = &flat[entry].1.label;
    assert!(label == "The middle" || label == "Chapter 3", "{label}");
    // the CFI the worker gives for this page is what positions.json keeps
    let ctx = app.ctx(true);
    let look = book_of(&app).look_for(&ctx);
    let top = book_of(&app).top();
    let c = r.cfi_at(2, &look, top).unwrap();
    let seq = cfi_seq(&app);
    send(&mut app, book::Msg::Cfi(seq, Some(c.clone())));
    let pos = app.memory.position(&p).unwrap();
    assert_eq!(pos.cfi.as_deref(), Some(c.as_str()));
    assert_eq!(pos.mode.as_deref(), Some("paged"));
    let page = book_of(&app).page;
    // a new tab of the same book (after a restart, the same window) opens there
    let mut again = Viewer::new(SIZE);
    again.memory = app.memory.clone();
    let _r = book_tab(&mut again, &p, &["--toc"]);
    let v = book_of(&again);
    assert_eq!((v.section, v.page), (2, page));
}

fn cfi_seq(app: &Viewer) -> u64 {
    book_of(app).cfi_seq()
}

#[test]
fn a_footnote_shows_its_words_and_esc_closes_them() {
    let dir = tempfile::tempdir().unwrap();
    let p = epub(dir.path(), "flock.epub", 2, 10, "");
    let mut app = Viewer::new(SIZE);
    let _r = book_tab(&mut app, &p, &[]);
    send(
        &mut app,
        book::Msg::Link(LinkTo::Note("The note of chapter 1.".into())),
    );
    assert_eq!(
        book_of(&app).note.as_deref(),
        Some("The note of chapter 1.")
    );
    {
        let pin = test::light();
        let core = core();
        let mut ui = pin.app(&app, &core);
        assert!(ui.has_text("The note of chapter 1."));
    }
    key(
        &mut app,
        Key::Named(Named::Escape),
        None,
        Modifiers::empty(),
    );
    assert_eq!(book_of(&app).note, None);
}

#[test]
fn a_narrow_window_folds_the_layout_and_the_text_size_into_more() {
    let dir = tempfile::tempdir().unwrap();
    let p = epub(dir.path(), "flock.epub", 1, 10, "");
    let mut app = Viewer::new(Size::new(420.0, 720.0));
    let _r = book_tab(&mut app, &p, &[]);
    let ctx = app.ctx(true);
    assert_eq!(
        book_of(&app).per_screen(&ctx),
        1,
        "one column when taller than wide"
    );
    let pin = test::dark();
    let core = core();
    let mut ui = pin.app(&app, &core);
    assert!(!ui.has_text("Scroll"), "the layout is in ⋯");
    assert!(!ui.has_text("100%"), "the text size is in ⋯");
    assert!(ui.has_text("The Test Flock"));
}

#[test]
fn text_size_steps_keep_the_place_and_do_not_creep() {
    let dir = tempfile::tempdir().unwrap();
    let p = epub(dir.path(), "flock.epub", 1, 60, "");
    let mut app = Viewer::new(SIZE);
    let mut r = book_tab(&mut app, &p, &[]);
    for _ in 0..5 {
        key(
            &mut app,
            Key::Named(Named::ArrowRight),
            None,
            Modifiers::empty(),
        );
    }
    answer_cfi(&mut app, &mut r);
    let (page, cfi) = (book_of(&app).page, book_of(&app).cfi.clone().unwrap());
    assert_eq!(page, 10);
    for d in ["=", "=", "-", "-", "=", "-"] {
        key(
            &mut app,
            Key::Character(d.into()),
            d.chars().next(),
            Modifiers::CTRL,
        );
        settle(&mut app, &mut r);
        answer_cfi(&mut app, &mut r);
    }
    let v = book_of(&app);
    assert_eq!(v.font, 100);
    assert_eq!(v.page, page, "back at 100 %, the same screen");
    assert_eq!(v.cfi.as_deref(), Some(cfi.as_str()));
}

// ---------------------------------------------------------------------------
// Crafted books (the security review of 2b55415)
// ---------------------------------------------------------------------------

/// A one-chapter EPUB whose chapter is `xhtml` (the review's probe shape).
fn crafted_epub(dir: &Path, xhtml: &str) -> PathBuf {
    let path = dir.join("crafted.epub");
    let f = std::fs::File::create(&path).unwrap();
    let mut z = zip::ZipWriter::new(f);
    let o = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (n, b) in [
        ("mimetype", &b"application/epub+zip"[..]),
        (
            "META-INF/container.xml",
            br#"<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/></rootfiles></container>"#,
        ),
        (
            "OEBPS/content.opf",
            br#"<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id"><metadata xmlns:dc="http://purl.org/dc/elements/1.1/"><dc:identifier id="id">x</dc:identifier><dc:title>T</dc:title></metadata><manifest><item id="c1" href="c1.xhtml" media-type="application/xhtml+xml"/></manifest><spine><itemref idref="c1"/></spine></package>"#,
        ),
        ("OEBPS/c1.xhtml", xhtml.as_bytes()),
    ] {
        z.start_file(n, o).unwrap();
        z.write_all(b).unwrap();
    }
    z.finish().unwrap();
    path
}

fn nested_divs(n: usize) -> String {
    format!(
        r#"<html xmlns="http://www.w3.org/1999/xhtml"><body>{}deep{}</body></html>"#,
        "<div>".repeat(n),
        "</div>".repeat(n)
    )
}

#[test]
fn a_deeply_nested_chapter_is_refused_not_a_crash() {
    // 800 nested <div>s overflowed the book worker's 2 MiB stack inside Blitz's
    // resolve (SIGSEGV: every tab gone). Refused before Blitz styles it — shown
    // here on a 2 MiB thread, as the worker had.
    let dir = tempfile::tempdir().unwrap();
    for n in [800, 20_000] {
        let p = crafted_epub(dir.path(), &nested_divs(n));
        let r = std::thread::Builder::new()
            .stack_size(2 << 20)
            .spawn(move || {
                let mut reader = Reader::open(&p).unwrap();
                reader
                    .layout(0, &look(600.0, 800.0, 100))
                    .map(|l| l.pages.len())
            })
            .unwrap()
            .join()
            .expect("the thread lived");
        let e = r.expect_err("refused");
        assert!(e.contains("nested too deeply"), "{e}");
    }
    // a chapter well inside the cap still reads
    let p = crafted_epub(dir.path(), &nested_divs(100));
    let mut reader = Reader::open(&p).unwrap();
    assert!(reader.layout(0, &look(600.0, 800.0, 100)).is_ok());
}
