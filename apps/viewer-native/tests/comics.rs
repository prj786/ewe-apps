//! Comics on real archives: the pages in reading order (natural order, junk
//! left out), one page or a spread (the cover alone, right to left), the keys,
//! a click on either half, the wheel, `--page=` / `--spread`, pages decoded on
//! the workers at the stage's size and only the ones near kept.

use std::io::Write;
use std::path::{Path, PathBuf};

use ewe::iced::keyboard::{Key, Modifiers, key::Named};
use ewe::iced::mouse::ScrollDelta;
use ewe::iced::{Point, Size, Task};
use ewe::test;
use ewe_viewer_core::memory::Memory;
use ewe_viewer_next::app::{Ctx, Out};
use ewe_viewer_next::settings::Settings;
use ewe_viewer_next::view::Press;
use ewe_viewer_next::view::comic::{self, Fit, Msg};

const SIZE: Size = Size::new(1280.0, 720.0);

fn png(w: u32, h: u32, shade: u8) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(w, h, image::Rgb([shade, 0, 255 - shade]));
    let mut out = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .unwrap();
    out
}

/// Twelve pages (400 × 600) named out of order, a broken page 7, and junk
/// a reader must skip.
fn cbz(dir: &Path) -> PathBuf {
    let path = dir.join("flock.cbz");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    let opts =
        zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut order: Vec<u32> = (1..=12).collect();
    order.reverse();
    order.swap(2, 7);
    for n in order {
        z.start_file(format!("Flock/page {n}.png"), opts).unwrap();
        if n == 7 {
            z.write_all(b"not a picture").unwrap();
        } else {
            z.write_all(&png(400, 600, (n * 20) as u8)).unwrap();
        }
    }
    for junk in [
        "__MACOSX/Flock/._page 1.png",
        "Flock/.hidden.png",
        "Flock/notes.txt",
    ] {
        z.start_file(junk, opts).unwrap();
        z.write_all(b"x").unwrap();
    }
    z.finish().unwrap();
    path
}

/// Run a task to its end and take what it gave.
fn run<T: Send + 'static>(task: Task<T>) -> Vec<T> {
    use futures_lite::StreamExt;
    let Some(stream) = iced_runtime::task::into_stream(task) else {
        return Vec::new();
    };
    futures_lite::future::block_on(
        stream
            .filter_map(|a| match a {
                iced_runtime::Action::Output(t) => Some(t),
                _ => None,
            })
            .collect(),
    )
}

/// A comic view alone, driven as the app drives it — but what it asks of the
/// app (remember, settings, recents) is only recorded here, never carried out:
/// a test must not write the person's recently-used.xbel or state.
struct Harness {
    view: comic::ComicView,
    memory: Memory,
    settings: Settings,
    outs: Vec<Out>,
}

fn ctx<'a>(memory: &'a Memory, settings: &'a Settings) -> Ctx<'a> {
    Ctx {
        size: Size::new(SIZE.width, SIZE.height - 40.0),
        scale: 1.0,
        memory,
        settings,
        active: true,
        phones: &[],
    }
}

impl Harness {
    fn open(path: &Path, flags: &[&str]) -> Harness {
        let (memory, settings) = (Memory::new(), Settings::default());
        let flags = flags.iter().map(|s| s.to_string()).collect();
        let (view, _list) =
            comic::ComicView::new(path.to_path_buf(), flags, &ctx(&memory, &settings));
        let mut h = Harness {
            view,
            memory,
            settings,
            outs: Vec::new(),
        };
        // the listing, as the worker answers it
        h.send(Msg::Listed(comic::listing(path)));
        h
    }

    /// Update the view and run what it asked for (the decoders) until it settles.
    fn send(&mut self, first: Msg) {
        let mut queue = vec![first];
        let mut rounds = 0;
        while let Some(m) = queue.pop() {
            rounds += 1;
            assert!(rounds < 500, "it never settled");
            let mut outs = Vec::new();
            let task = self
                .view
                .update(m, &ctx(&self.memory, &self.settings), &mut outs);
            self.take(outs);
            queue.extend(run(task));
        }
    }

    fn key(&mut self, key: Key, letter: Option<char>) {
        let p = Press {
            key,
            letter,
            mods: Modifiers::empty(),
            captured: false,
        };
        let mut outs = Vec::new();
        let task = self
            .view
            .key(&p, &ctx(&self.memory, &self.settings), &mut outs);
        self.take(outs);
        for m in task.map(run).unwrap_or_default() {
            self.send(m);
        }
    }

    fn take(&mut self, outs: Vec<Out>) {
        for o in outs {
            match &o {
                Out::Settings(s) => self.settings = s.clone(),
                Out::Remember(p, pos) => self.memory.remember(p, pos.clone(), 0),
                _ => {}
            }
            self.outs.push(o);
        }
    }
}

#[test]
fn the_pages_come_in_reading_order() {
    let dir = tempfile::tempdir().unwrap();
    let path = cbz(dir.path());
    let h = Harness::open(&path, &[]);
    let v = &h.view;
    let names: Vec<&str> = v.pages.iter().map(String::as_str).collect();
    let want: Vec<String> = (1..=12).map(|n| format!("Flock/page {n}.png")).collect();
    assert_eq!(names, want.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(v.source, "zip");
    assert_eq!(v.page, 1);
    assert_eq!(v.shown(), vec![1]);
    // the page in view and the ones ahead are decoded, fitted into the stage
    assert!(v.cached().contains(&1) && v.cached().contains(&3));
    // a recent document (asked of the app)
    assert!(h.outs.contains(&Out::Recent(path.clone(), None)));
}

#[test]
fn a_page_is_decoded_at_the_size_it_is_shown() {
    let dir = tempfile::tempdir().unwrap();
    let path = cbz(dir.path());
    let small = comic::decode(&path, "Flock/page 3.png", "zip", (100, 100)).unwrap();
    assert_eq!((small.width, small.height), (67, 100));
    assert_eq!(small.natural, (400, 600));
    // never made larger than it is
    let big = comic::decode(&path, "Flock/page 3.png", "zip", (4000, 4000)).unwrap();
    assert_eq!((big.width, big.height), (400, 600));
    assert!(comic::decode(&path, "Flock/page 7.png", "zip", (100, 100)).is_err());
}

#[test]
fn a_spread_keeps_the_cover_alone_and_reads_right_to_left() {
    let dir = tempfile::tempdir().unwrap();
    let path = cbz(dir.path());
    let mut h = Harness::open(&path, &["--spread", "--page=5"]);
    let v = &h.view;
    assert!(v.spread);
    assert_eq!(v.page, 5);
    assert_eq!(v.shown(), vec![4, 5]);
    // → next spread, ← back
    h.key(Key::Named(Named::ArrowRight), None);
    assert_eq!(h.view.shown(), vec![6, 7]);
    h.key(Key::Named(Named::ArrowLeft), None);
    assert_eq!(h.view.shown(), vec![4, 5]);
    // right to left: the later page on the left, → goes back
    h.send(Msg::Rtl(true));
    assert_eq!(h.view.shown(), vec![5, 4]);
    h.key(Key::Named(Named::ArrowRight), None);
    assert_eq!(h.view.shown(), vec![3, 2]);
    h.key(Key::Named(Named::ArrowRight), None);
    assert_eq!(h.view.shown(), vec![1], "the cover alone");
    // no lone cover: 1–2
    h.send(Msg::Rtl(false));
    h.send(Msg::CoverAlone(false));
    assert_eq!(h.view.shown(), vec![1, 2]);
    // D: one page again; the settings remember all of it
    h.key(Key::Character("d".into()), Some('d'));
    assert!(!h.view.spread);
    assert!(!h.settings.comic_spread && !h.settings.comic_cover_alone);
}

#[test]
fn keys_clicks_and_the_wheel_turn_pages() {
    let dir = tempfile::tempdir().unwrap();
    let path = cbz(dir.path());
    let mut h = Harness::open(&path, &[]);
    h.key(Key::Named(Named::Space), None);
    h.key(Key::Character("j".into()), Some('j'));
    assert_eq!(h.view.page, 3);
    h.key(Key::Named(Named::Backspace), None);
    assert_eq!(h.view.page, 2);
    h.key(Key::Named(Named::End), None);
    assert_eq!(h.view.page, 12);
    h.key(Key::Named(Named::Home), None);
    assert_eq!(h.view.page, 1);
    // the right half goes on, the left half back; right to left the other way
    h.send(Msg::Pointer(Point::new(1000.0, 300.0)));
    h.send(Msg::Click);
    assert_eq!(h.view.page, 2);
    h.send(Msg::Pointer(Point::new(100.0, 300.0)));
    h.send(Msg::Click);
    assert_eq!(h.view.page, 1);
    h.send(Msg::Rtl(true));
    h.send(Msg::Click);
    assert_eq!(h.view.page, 2);
    h.send(Msg::Rtl(false));
    // a wheel notch is a page (fit page); fit width scrolls instead
    h.send(Msg::Wheel(ScrollDelta::Lines { x: 0.0, y: -1.0 }));
    assert_eq!(h.view.page, 3);
    h.key(Key::Character("w".into()), Some('w'));
    assert_eq!(h.view.fit, Fit::Width);
    assert_eq!(h.settings.comic_fit, "width");
    h.send(Msg::Wheel(ScrollDelta::Lines { x: 0.0, y: -1.0 }));
    assert_eq!(h.view.page, 3);
    // the page field
    h.send(Msg::PageInput("9x".into()));
    h.send(Msg::PageSubmit);
    assert_eq!(h.view.page, 9);
    // remembered
    let pos = h.memory.position(&path).unwrap();
    assert_eq!(pos.page, Some(9));
}

#[test]
fn only_the_pages_near_are_kept() {
    let dir = tempfile::tempdir().unwrap();
    let path = cbz(dir.path());
    let mut h = Harness::open(&path, &[]);
    for n in 1..=12 {
        h.send(Msg::Go(n));
    }
    let v = &h.view;
    assert_eq!(v.page, 12);
    assert!(
        v.cached().iter().all(|p| p.abs_diff(12) <= 6),
        "{:?}",
        v.cached()
    );
    assert!(v.cached_bytes() <= comic::CACHE_BYTES);
    // fitted into a 1280 × 720 stage: never the 400 × 600 page at full size
    // when the stage is smaller (here it is larger: the page's own size)
    assert!(v.failed.contains(&7), "the broken page says so");
}

#[test]
fn the_bar_and_the_options_read_as_0_8_1() {
    let dir = tempfile::tempdir().unwrap();
    let path = cbz(dir.path());
    let mut h = Harness::open(&path, &["--page=7"]);
    {
        let c = ctx(&h.memory, &h.settings);
        let mut ui = test::dark().simulator_sized(SIZE, h.view.view(c));
        assert!(ui.has_text("flock.cbz"));
        assert!(ui.has_text("12 pages"));
        assert!(ui.has_text("of 12"));
        assert!(ui.has_text("Fit page") && ui.has_text("Fit width"));
        assert!(ui.has_text("Page 7 could not be read"));
        assert!(!ui.has_text("Cover on its own"));
    }
    h.send(Msg::Spread);
    let c = ctx(&h.memory, &h.settings);
    let mut ui = test::light().simulator_sized(SIZE, h.view.view(c));
    assert!(ui.has_text("Cover on its own"));
    assert!(ui.has_text("Right to left"));
}

#[test]
fn an_archive_without_pages_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("empty.cbz");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
    z.start_file("readme.txt", zip::write::SimpleFileOptions::default())
        .unwrap();
    z.write_all(b"no pages").unwrap();
    z.finish().unwrap();
    let h = Harness::open(&path, &[]);
    let c = ctx(&h.memory, &h.settings);
    let mut ui = test::dark().simulator_sized(SIZE, h.view.view(c));
    assert!(ui.has_text("Could not open this comic"));
    assert!(ui.has_text("No pages were found in this archive."));
}
