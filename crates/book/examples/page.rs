//! Paint one screen of a book into a PNG, as the paged view would place it:
//! `cargo run -p ewe-book --example page -- BOOK OUT.png [section] [screen] [width] [height] [light|dark|sepia] [scrolled]`.
//! Prints the section's pages, what the gate refused and the times as one JSON line.

use std::time::Instant;

use ewe_book::engine::{Flow, Look, Paper, Reader};
use ewe_book::frame;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let book = &a[0];
    let out = &a[1];
    let section: usize = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
    let screen: usize = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    let w: f32 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(1280.0);
    let h: f32 = a.get(5).and_then(|s| s.parse().ok()).unwrap_or(637.0);
    let paper = match a.get(6).map(String::as_str) {
        Some("light") => Paper::Light,
        Some("sepia") => Paper::Sepia,
        _ => Paper::Dark,
    };
    let scrolled = a.get(7).is_some_and(|s| s == "scrolled");
    let t0 = Instant::now();
    let mut r = Reader::open(std::path::Path::new(book)).expect("open");
    let t_open = t0.elapsed().as_secs_f64() * 1000.0;
    let (bg, _, _) = paper.colours();
    let mut canvas =
        image::RgbaImage::from_pixel(w as u32, h as u32, image::Rgba([bg[0], bg[1], bg[2], 255]));
    let t1 = Instant::now();
    if scrolled {
        let (x, cw) = frame::scrolled(w);
        let look = Look {
            flow: Flow::Scrolled,
            width: cw,
            height: h,
            image_max: None,
            font: 100,
            paper,
            scale: 1.0,
        };
        let laid = r.layout(section, &look).expect("layout");
        let t_layout = t1.elapsed().as_secs_f64() * 1000.0;
        let tile = r
            .paint(section, &look, 0.0, (h - frame::MARGIN).min(laid.height))
            .unwrap();
        blit(&mut canvas, &tile, x as i64, frame::MARGIN as i64);
        println!(
            "{{\"height\":{},\"open_ms\":{t_open:.1},\"layout_ms\":{t_layout:.1},\"refused\":{:?}}}",
            laid.height,
            r.refused()
        );
    } else {
        let f = frame::paged(w, h);
        let look = Look {
            flow: Flow::Paged,
            width: f.column_width,
            height: f.height,
            image_max: Some(f.image_max),
            font: 100,
            paper,
            scale: 1.0,
        };
        let laid = r.layout(section, &look).expect("layout");
        let t_layout = t1.elapsed().as_secs_f64() * 1000.0;
        let per = f.columns.len();
        let t2 = Instant::now();
        for (i, x) in f.columns.iter().enumerate() {
            let p = screen * per + i;
            let Some((s, e)) = laid.pages.get(p).copied() else {
                continue;
            };
            let tile = r.paint(section, &look, s, e - s).unwrap();
            blit(&mut canvas, &tile, *x as i64, f.top as i64);
        }
        let t_paint = t2.elapsed().as_secs_f64() * 1000.0;
        println!(
            "{{\"pages\":{},\"height\":{},\"open_ms\":{t_open:.1},\"layout_ms\":{t_layout:.1},\"paint_ms\":{t_paint:.1},\"links\":{},\"refused\":{:?},\"cfi\":{:?}}}",
            laid.pages.len(),
            laid.height,
            laid.links.len(),
            r.refused(),
            r.cfi_at(
                section,
                &look,
                laid.pages.get(screen * per).map_or(0.0, |p| p.0)
            )
        );
    }
    canvas.save(out).expect("save");
}

fn blit(canvas: &mut image::RgbaImage, t: &ewe_book::Tile, x: i64, y: i64) {
    for ty in 0..t.height as i64 {
        for tx in 0..t.width as i64 {
            let (cx, cy) = (x + tx, y + ty);
            if cx < 0 || cy < 0 || cx >= canvas.width() as i64 || cy >= canvas.height() as i64 {
                continue;
            }
            let i = ((ty * t.width as i64 + tx) * 4) as usize;
            canvas.put_pixel(
                cx as u32,
                cy as u32,
                image::Rgba([t.rgba[i], t.rgba[i + 1], t.rgba[i + 2], 255]),
            );
        }
    }
}
