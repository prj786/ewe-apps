//! Print a Word document (0.8.1: `window.print()` printed the document itself).
//! The pages are painted on the HTML worker at 150 dpi (what 0.8.1's PDF print
//! used), a page taller than its paper cut into sheets of the paper's height,
//! written into a small PDF (one picture per sheet, Flate) in a private copy
//! and handed to [`crate::print`] — the app's one way to the print portal, which
//! refuses in tests and scenes and removes the copy when it is done.

use std::io::Write as _;

use ewe::iced::Task;
use ewe_html::{Engine, MAX_TILE_PX, Rect, Tile};

/// 150 dpi over CSS's 96.
const SCALE: f32 = 150.0 / 96.0;
/// Points per CSS px.
const PT: f32 = 0.75;

/// One sheet of paper: its size in points and its picture (RGBA, top to bottom).
pub struct Sheet {
    pub width_pt: f32,
    pub height_pt: f32,
    pub tile: Tile,
}

/// Paint `pages` (CSS px rects of the laid-out document; `paper` = each page's
/// own height, a taller page is cut) and print them.
pub fn print(
    engine: &Engine,
    pages: Vec<Rect>,
    paper: Vec<f32>,
    title: String,
) -> Task<Result<(), String>> {
    if crate::print::refused() {
        return Task::done(Err(crate::print::REFUSED.into()));
    }
    // the sheets to paint, each at most what one paint can hold
    let max_css = MAX_TILE_PX as f32 / SCALE;
    let mut cuts: Vec<(Rect, f32)> = Vec::new();
    for (i, p) in pages.iter().enumerate() {
        let sheet_h = paper
            .get(i)
            .copied()
            .filter(|h| *h > 0.0)
            .unwrap_or(p.h)
            .min(max_css);
        let mut y = 0.0;
        while y < p.h - 0.5 {
            let h = sheet_h.min(p.h - y);
            cuts.push((
                Rect {
                    x: p.x,
                    y: p.y + y,
                    w: p.w,
                    h,
                },
                sheet_h,
            ));
            y += sheet_h;
        }
    }
    let paints: Vec<_> = cuts
        .iter()
        .map(|(r, _)| engine.paint_now(*r, SCALE))
        .collect();
    Task::future(async move {
        let mut sheets = Vec::with_capacity(paints.len());
        for (fut, (r, sheet_h)) in paints.into_iter().zip(cuts) {
            let tile = fut
                .await
                .ok_or_else(|| "Could not print: the page was not drawn".to_string())?;
            sheets.push(Sheet {
                width_pt: r.w * PT,
                height_pt: sheet_h * PT,
                tile,
            });
        }
        let pdf = pdf(&sheets);
        let (copy, mut file) =
            crate::print::private_copy().map_err(|e| format!("Could not print: {e}"))?;
        file.write_all(&pdf)
            .map_err(|e| format!("Could not print: {e}"))?;
        drop(file);
        let path = copy.path().to_path_buf();
        // cancelled is fine; the copy goes when the portal is done with it
        crate::print::print(title, path, Some(copy))
            .await
            .map(|_| ())
            .map_err(|e| format!("Could not print: {e}"))
    })
}

/// A PDF of one picture per sheet (RGB, Flate), the picture filling the sheet's
/// width from its top.
pub fn pdf(sheets: &[Sheet]) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    let mut offsets: Vec<usize> = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let n = sheets.len();
    // 1 catalog, 2 pages, then per sheet: page, contents, image
    let obj = |out: &mut Vec<u8>, offsets: &mut Vec<usize>, body: &[u8]| {
        offsets.push(out.len());
        let id = offsets.len();
        out.extend_from_slice(format!("{id} 0 obj\n").as_bytes());
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    obj(&mut out, &mut offsets, b"<< /Type /Catalog /Pages 2 0 R >>");
    let kids: Vec<String> = (0..n).map(|i| format!("{} 0 R", 3 + i * 3)).collect();
    obj(
        &mut out,
        &mut offsets,
        format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")).as_bytes(),
    );
    for (i, s) in sheets.iter().enumerate() {
        let (page, contents, image) = (3 + i * 3, 4 + i * 3, 5 + i * 3);
        let _ = page;
        let t = &s.tile;
        // the picture's height on the sheet (the last cut of a page is shorter)
        let img_h = s.width_pt * t.height as f32 / t.width.max(1) as f32;
        obj(
            &mut out,
            &mut offsets,
            format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w:.2} {h:.2}] /Resources << /XObject << /P {image} 0 R >> >> /Contents {contents} 0 R >>",
                w = s.width_pt,
                h = s.height_pt,
            )
            .as_bytes(),
        );
        let draw = format!(
            "q {w:.2} 0 0 {ih:.2} 0 {y:.2} cm /P Do Q",
            w = s.width_pt,
            ih = img_h,
            y = s.height_pt - img_h,
        );
        obj(
            &mut out,
            &mut offsets,
            format!("<< /Length {} >>\nstream\n{draw}\nendstream", draw.len()).as_bytes(),
        );
        // RGBA (premultiplied) over white → RGB
        let mut rgb = Vec::with_capacity((t.width * t.height * 3) as usize);
        for p in t.rgba.as_chunks::<4>().0 {
            let a = 255 - p[3] as u16;
            for c in &p[..3] {
                rgb.push((*c as u16 + a).min(255) as u8);
            }
        }
        let mut z = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        let _ = z.write_all(&rgb);
        let data = z.finish().unwrap_or_default();
        let mut body = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
            t.width,
            t.height,
            data.len()
        )
        .into_bytes();
        body.extend_from_slice(&data);
        body.extend_from_slice(b"\nendstream");
        obj(&mut out, &mut offsets, &body);
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", offsets.len() + 1).as_bytes(),
    );
    for o in &offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
            offsets.len() + 1
        )
        .as_bytes(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pdf_of_two_sheets() {
        let white = |w: u32, h: u32| Tile {
            width: w,
            height: h,
            rgba: vec![255; (w * h * 4) as usize],
        };
        let bytes = pdf(&[
            Sheet {
                width_pt: 595.0,
                height_pt: 842.0,
                tile: white(20, 28),
            },
            Sheet {
                width_pt: 595.0,
                height_pt: 842.0,
                tile: white(20, 10),
            },
        ]);
        let find = |needle: &[u8]| bytes.windows(needle.len()).rposition(|w| w == needle);
        assert!(bytes.starts_with(b"%PDF-1.4"));
        assert!(find(b"/Count 2").is_some());
        assert!(find(b"/MediaBox [0 0 595.00 842.00]").is_some());
        assert!(bytes.ends_with(b"%%EOF\n"));
        // the xref points at itself
        let sx = find(b"startxref\n").unwrap() + 10;
        let line: Vec<u8> = bytes[sx..]
            .iter()
            .copied()
            .take_while(|b| *b != b'\n')
            .collect();
        let at: usize = String::from_utf8(line).unwrap().parse().unwrap();
        assert!(bytes[at..].starts_with(b"xref"));
    }
}
