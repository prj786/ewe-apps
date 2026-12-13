use super::*;

/// A two-page PDF (612 × 792 points): page 1 says "Hello shepherd" with a web
/// link over it and a link to page 2 below; page 2 says "Second page"; one
/// outline entry "Second" goes to page 2. Written by hand so the tests need
/// nothing but poppler.
pub fn sample_pdf() -> Vec<u8> {
    let c1 =
        "BT /F1 24 Tf 72 700 Td (Hello shepherd) Tj ET\nBT /F1 12 Tf 72 605 Td (to two) Tj ET\n";
    let c2 = "BT /F1 24 Tf 72 700 Td (Second page) Tj ET\n";
    let objects = [
        "<< /Type /Catalog /Pages 2 0 R /Outlines 9 0 R >>".to_string(),
        "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 5 0 R /Resources << /Font << /F1 7 0 R >> >> /Annots [8 0 R 11 0 R] >>".to_string(),
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Contents 6 0 R /Resources << /Font << /F1 7 0 R >> >> >>".to_string(),
        format!("<< /Length {} >>\nstream\n{c1}endstream", c1.len()),
        format!("<< /Length {} >>\nstream\n{c2}endstream", c2.len()),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
        "<< /Type /Annot /Subtype /Link /Rect [72 690 300 730] /Border [0 0 0] /A << /S /URI /URI (https://example.org/ewe) >> >>".to_string(),
        "<< /Type /Outlines /First 10 0 R /Last 10 0 R /Count 1 >>".to_string(),
        "<< /Title (Second) /Parent 9 0 R /Dest [4 0 R /XYZ 0 792 0] >>".to_string(),
        "<< /Type /Annot /Subtype /Link /Rect [72 600 200 620] /Border [0 0 0] /Dest [4 0 R /XYZ 0 500 0] >>".to_string(),
    ];
    let mut out = b"%PDF-1.4\n".to_vec();
    let mut offsets = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        offsets.push(out.len());
        out.extend_from_slice(format!("{} 0 obj\n{o}\nendobj\n", i + 1).as_bytes());
    }
    let xref = out.len();
    out.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for o in offsets {
        out.extend_from_slice(format!("{o:010} 00000 n \n").as_bytes());
    }
    out.extend_from_slice(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info << /Title (Sample) /Author (ewe) >> >>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    out
}

fn sample() -> Option<(tempfile::TempDir, Document)> {
    if !available() {
        eprintln!("skipped: no poppler-glib");
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("sample doc.pdf");
    std::fs::write(&path, sample_pdf()).unwrap();
    let doc = Document::open(&path, None).expect("opens");
    Some((dir, doc))
}

#[test]
fn pages_sizes_and_meta() {
    let Some((_d, doc)) = sample() else { return };
    assert_eq!(doc.pages(), 2);
    assert_eq!(doc.page_size(0), Some((612.0, 792.0)));
    assert_eq!(doc.page_size(2), None);
    let m = doc.meta();
    assert_eq!(m.title.as_deref(), Some("Sample"));
    assert_eq!(m.author.as_deref(), Some("ewe"));
    assert_eq!(m.version.as_deref(), Some("PDF-1.4"));
}

#[test]
fn render_at_a_scale_and_turned() {
    let Some((_d, doc)) = sample() else { return };
    let px = doc.render(0, 0.5, 0).unwrap();
    assert_eq!((px.width, px.height), (306, 396));
    assert_eq!(px.rgba.len(), 306 * 396 * 4);
    assert_eq!(&px.rgba[..4], &[255, 255, 255, 255], "white paper");
    // some ink where the heading is (72 pt in, 92 pt down → 36, 46 at half size)
    let ink = (40..60).any(|y| {
        (36..120).any(|x| {
            let i = ((y * 306 + x) * 4) as usize;
            px.rgba[i] < 128
        })
    });
    assert!(ink, "the text is drawn");
    let turned = doc.render(0, 0.5, 90).unwrap();
    assert_eq!((turned.width, turned.height), (396, 306));
    let fit = doc.render_fit(0, None, 128).unwrap();
    assert_eq!(fit.height, 128);
}

#[test]
fn text_layout_find_and_the_char_under_a_point() {
    let Some((_d, doc)) = sample() else { return };
    let t = doc.text(0).unwrap();
    assert!(t.text().contains("Hello shepherd"), "{:?}", t.text());
    assert_eq!(t.chars.len(), t.rects.len());
    let hits = find(&t, "SHEPHERD");
    assert_eq!(hits.len(), 1);
    let r = run_rects(&t, hits[0].clone());
    assert_eq!(r.len(), 1, "one line, one band");
    assert!(r[0].x0 > 72.0 && r[0].y0 > 60.0 && r[0].y1 < 110.0, "{r:?}");
    let i = char_at(&t, r[0].x0 + 2.0, (r[0].y0 + r[0].y1) / 2.0).unwrap();
    assert_eq!(t.chars[i], 's');
    assert!(find(&t, "").is_empty());
}

#[test]
fn links_and_outline() {
    let Some((_d, doc)) = sample() else { return };
    let links = doc.links(0);
    assert_eq!(links.len(), 2, "{links:?}");
    let web = links
        .iter()
        .find(|l| matches!(&l.target, Target::Uri(u) if u == "https://example.org/ewe"))
        .expect("the web link");
    // PDF space [72 690 300 730] from the bottom → 62..102 from the top
    assert!((web.area.y0 - 62.0).abs() < 0.5 && (web.area.y1 - 102.0).abs() < 0.5);
    let to_two = links
        .iter()
        .find(|l| matches!(l.target, Target::Page(1, _)))
        .expect("the link to page 2");
    assert!(matches!(to_two.target, Target::Page(1, Some(top)) if (top - 292.0).abs() < 0.5));
    let outline = doc.outline();
    assert_eq!(outline.len(), 1);
    assert_eq!(outline[0].title, "Second");
    assert!(matches!(outline[0].target, Some(Target::Page(1, _))));
}

#[test]
fn not_a_pdf_and_a_missing_file_are_errors() {
    if !available() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let junk = dir.path().join("junk.pdf");
    std::fs::write(&junk, b"no pdf here").unwrap();
    assert!(matches!(
        Document::open(&junk, None),
        Err(OpenError::Failed(_))
    ));
    assert!(Document::open(&dir.path().join("gone.pdf"), None).is_err());
}
