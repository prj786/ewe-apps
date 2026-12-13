//! The office slice: Word documents to HTML (headings, lists, tables, pictures,
//! footnotes, page breaks, links), the HTML engine's gate (no network),
//! spreadsheets (xlsx, ods, xls) and their number formats, CSV/TSV in any
//! encoding (0.8.1's csv.ts cases), and the views' flags, settings and keys
//! under ewe::test (no task is run). Documents are built here, in memory.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ewe::iced::Size;
use ewe::iced::keyboard::{Key, Modifiers, key::Named};
use ewe::test;
use ewe_viewer_next::app::{Message, TabMsg, View, Viewer};
use ewe_viewer_next::view::office::{docx, grid, sheet};

const SIZE: Size = Size::new(1280.0, 720.0);
const W: &str = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const REL: &str = "http://schemas.openxmlformats.org/package/2006/relationships";
const T: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

/// A red 1×1 PNG.
const PNG: &[u8] = &[
    0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0x00, 0x00, 0x00, 0x0d, 0x49, 0x48, 0x44, 0x52,
    0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01, 0x08, 0x02, 0x00, 0x00, 0x00, 0x90, 0x77, 0x53,
    0xde, 0x00, 0x00, 0x00, 0x0c, 0x49, 0x44, 0x41, 0x54, 0x78, 0x9c, 0x63, 0xf8, 0xcf, 0xc0, 0x00,
    0x00, 0x03, 0x01, 0x01, 0x00, 0xc9, 0xfe, 0x92, 0xef, 0x00, 0x00, 0x00, 0x00, 0x49, 0x45, 0x4e,
    0x44, 0xae, 0x42, 0x60, 0x82,
];

fn core() -> ewe::app::Core {
    test::core::<Viewer>()
}

fn zip(path: &Path, parts: &[(&str, &[u8])]) {
    let f = std::fs::File::create(path).unwrap();
    let mut z = zip::ZipWriter::new(f);
    for (name, body) in parts {
        z.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        z.write_all(body).unwrap();
    }
    z.finish().unwrap();
}

fn rels(items: &[(&str, &str, &str)]) -> String {
    let mut s = format!("<Relationships xmlns=\"{REL}\">");
    for (id, kind, target) in items {
        let ext = if target.starts_with("http") {
            " TargetMode=\"External\""
        } else {
            ""
        };
        s.push_str(&format!(
            "<Relationship Id=\"{id}\" Type=\"{T}/{kind}\" Target=\"{target}\"{ext}/>"
        ));
    }
    s + "</Relationships>"
}

/// A Word document with this body, its styles, numbering, footnotes and a picture.
fn word(dir: &Path, body: &str) -> PathBuf {
    let doc = format!(
        "<w:document xmlns:w=\"{W}\" xmlns:r=\"{R}\" \
         xmlns:wp=\"http://schemas.openxmlformats.org/drawingml/2006/wordprocessingDrawing\" \
         xmlns:a=\"http://schemas.openxmlformats.org/drawingml/2006/main\" \
         xmlns:pic=\"http://schemas.openxmlformats.org/drawingml/2006/picture\"><w:body>{body}\
         <w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1440\" w:right=\"1440\" w:bottom=\"1440\" w:left=\"1440\" w:header=\"708\" w:footer=\"708\"/></w:sectPr>\
         </w:body></w:document>"
    );
    let styles = format!(
        "<w:styles xmlns:w=\"{W}\">\
         <w:docDefaults><w:rPrDefault><w:rPr><w:sz w:val=\"22\"/></w:rPr></w:rPrDefault></w:docDefaults>\
         <w:style w:type=\"paragraph\" w:default=\"1\" w:styleId=\"Normal\"><w:name w:val=\"Normal\"/></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Heading1\"><w:name w:val=\"heading 1\"/><w:basedOn w:val=\"Normal\"/>\
           <w:pPr><w:spacing w:before=\"240\" w:after=\"120\"/></w:pPr><w:rPr><w:b/><w:sz w:val=\"32\"/><w:color w:val=\"2F5496\"/></w:rPr></w:style>\
         <w:style w:type=\"paragraph\" w:styleId=\"Heading2\"><w:name w:val=\"heading 2\"/><w:basedOn w:val=\"Heading1\"/>\
           <w:rPr><w:sz w:val=\"26\"/></w:rPr></w:style>\
         <w:style w:type=\"table\" w:styleId=\"TableGrid\"><w:name w:val=\"Table Grid\"/><w:tblPr><w:tblBorders>\
           <w:top w:val=\"single\" w:sz=\"4\" w:color=\"auto\"/><w:left w:val=\"single\" w:sz=\"4\"/><w:bottom w:val=\"single\" w:sz=\"4\"/>\
           <w:right w:val=\"single\" w:sz=\"4\"/><w:insideH w:val=\"single\" w:sz=\"4\"/><w:insideV w:val=\"single\" w:sz=\"4\"/>\
         </w:tblBorders><w:tblCellMar><w:left w:w=\"108\" w:type=\"dxa\"/><w:right w:w=\"108\" w:type=\"dxa\"/></w:tblCellMar></w:tblPr></w:style>\
         </w:styles>"
    );
    let numbering = format!(
        "<w:numbering xmlns:w=\"{W}\">\
         <w:abstractNum w:abstractNumId=\"0\"><w:lvl w:ilvl=\"0\"><w:start w:val=\"1\"/><w:numFmt w:val=\"decimal\"/><w:lvlText w:val=\"%1.\"/>\
           <w:pPr><w:ind w:left=\"720\" w:hanging=\"360\"/></w:pPr></w:lvl>\
           <w:lvl w:ilvl=\"1\"><w:start w:val=\"1\"/><w:numFmt w:val=\"lowerLetter\"/><w:lvlText w:val=\"%1.%2)\"/></w:lvl></w:abstractNum>\
         <w:abstractNum w:abstractNumId=\"1\"><w:lvl w:ilvl=\"0\"><w:numFmt w:val=\"bullet\"/><w:lvlText w:val=\"\u{f0b7}\"/></w:lvl></w:abstractNum>\
         <w:num w:numId=\"1\"><w:abstractNumId w:val=\"0\"/></w:num><w:num w:numId=\"2\"><w:abstractNumId w:val=\"1\"/></w:num>\
         </w:numbering>"
    );
    let footnotes = format!(
        "<w:footnotes xmlns:w=\"{W}\">\
         <w:footnote w:type=\"separator\" w:id=\"-1\"><w:p><w:r><w:separator/></w:r></w:p></w:footnote>\
         <w:footnote w:id=\"1\"><w:p><w:r><w:footnoteRef/></w:r><w:r><w:t xml:space=\"preserve\"> Counted at dusk.</w:t></w:r></w:p></w:footnote>\
         </w:footnotes>"
    );
    let doc_rels = rels(&[
        ("rId1", "styles", "styles.xml"),
        ("rId2", "numbering", "numbering.xml"),
        ("rId3", "footnotes", "footnotes.xml"),
        ("rId4", "image", "media/dot.png"),
        ("rId5", "hyperlink", "https://ewe.example/flock"),
        ("rId6", "image", "https://tracker.example/pixel.png"),
    ]);
    let path = dir.join("doc.docx");
    zip(
        &path,
        &[
            (
                "_rels/.rels",
                rels(&[("rId1", "officeDocument", "word/document.xml")]).as_bytes(),
            ),
            ("word/document.xml", doc.as_bytes()),
            ("word/_rels/document.xml.rels", doc_rels.as_bytes()),
            ("word/styles.xml", styles.as_bytes()),
            ("word/numbering.xml", numbering.as_bytes()),
            ("word/footnotes.xml", footnotes.as_bytes()),
            ("word/media/dot.png", PNG),
        ],
    );
    path
}

fn p(style: Option<&str>, num: Option<(u32, u32)>, runs: &str) -> String {
    let mut ppr = String::new();
    if let Some(s) = style {
        ppr.push_str(&format!("<w:pStyle w:val=\"{s}\"/>"));
    }
    if let Some((id, lvl)) = num {
        ppr.push_str(&format!(
            "<w:numPr><w:ilvl w:val=\"{lvl}\"/><w:numId w:val=\"{id}\"/></w:numPr>"
        ));
    }
    format!("<w:p><w:pPr>{ppr}</w:pPr>{runs}</w:p>")
}

fn r(text: &str) -> String {
    format!("<w:r><w:t xml:space=\"preserve\">{text}</w:t></w:r>")
}

fn inline_picture(rid: &str, attr: &str) -> String {
    format!(
        "<w:r><w:drawing><wp:inline><wp:extent cx=\"952500\" cy=\"476250\"/><a:graphic><a:graphicData>\
         <pic:pic><pic:blipFill><a:blip r:{attr}=\"{rid}\"/></pic:blipFill></pic:pic></a:graphicData></a:graphic></wp:inline></w:drawing></w:r>"
    )
}

fn convert(path: &Path) -> ewe_office::docx::Html {
    ewe_office::docx::convert(path, &ewe_office::docx::Page::default()).unwrap()
}

#[test]
fn word_headings_lists_and_runs() {
    let dir = tempfile::tempdir().unwrap();
    let body = [
        p(Some("Heading1"), None, &r("Flock report")),
        p(Some("Heading2"), None, &r("Summary")),
        p(
            None,
            None,
            "<w:r><w:rPr><w:b/><w:i/><w:u w:val=\"single\"/></w:rPr><w:t>Bold</w:t></w:r><w:r><w:rPr><w:vertAlign w:val=\"superscript\"/></w:rPr><w:t>2</w:t></w:r>",
        ),
        p(None, Some((1, 0)), &r("Count the sheep")),
        p(None, Some((1, 1)), &r("North field")),
        p(None, Some((1, 0)), &r("Shear in May")),
        p(None, Some((2, 0)), &r("A bullet")),
    ]
    .concat();
    let html = convert(&word(dir.path(), &body)).html;
    // headings: the style's run properties on the spans, through basedOn
    assert!(html.contains(
        "<p class=\"docx-heading\" style=\"margin-top:12pt;margin-bottom:6pt;\"><span style=\"font-weight:bold;font-size:16pt;color:#2F5496;\">Flock report</span></p>"
    ), "{html}");
    assert!(
        html.contains("font-weight:bold;font-size:13pt;color:#2F5496;\">Summary"),
        "Heading2 is based on Heading1: {html}"
    );
    // direct run properties over the document's defaults
    assert!(html.contains(
        "<span style=\"font-weight:bold;font-style:italic;text-decoration:underline;font-size:11pt;\">Bold</span>"
    ));
    assert!(html.contains("vertical-align:super;font-size:7.26pt;"));
    // lists: counters per level, the level's indents, a bullet from Symbol
    let labels: Vec<&str> = html
        .split("class=\"docx-num\"")
        .skip(1)
        .map(|s| {
            let a = s.find('>').unwrap() + 1;
            let b = s[a..].find('<').unwrap() + a;
            s[a..b].trim_end_matches('\u{a0}')
        })
        .collect();
    assert_eq!(labels, ["1.", "1.a)", "2.", "•"]);
    assert!(
        html.contains("margin-left:18pt;"),
        "left 720 − hanging 360 twips"
    );
}

#[test]
fn word_tables_pictures_footnotes_links_and_pages() {
    let dir = tempfile::tempdir().unwrap();
    let cell = |props: &str, text: &str| {
        format!(
            "<w:tc><w:tcPr>{props}</w:tcPr>{}</w:tc>",
            p(None, None, &r(text))
        )
    };
    let table = format!(
        "<w:tbl><w:tblPr><w:tblStyle w:val=\"TableGrid\"/></w:tblPr><w:tblGrid><w:gridCol w:w=\"2000\"/><w:gridCol w:w=\"3000\"/></w:tblGrid>\
         <w:tr>{}</w:tr><w:tr>{}{}</w:tr><w:tr>{}{}</w:tr></w:tbl>",
        cell(
            "<w:gridSpan w:val=\"2\"/><w:shd w:fill=\"D9E2F3\"/>",
            "Field and sheep"
        ),
        cell("<w:vMerge w:val=\"restart\"/>", "North"),
        cell("", "42"),
        cell("<w:vMerge/>", ""),
        cell("", "17"),
    );
    let body = [
        p(
            None,
            None,
            &format!("{}<w:r><w:footnoteReference w:id=\"1\"/></w:r>", r("Sheep")),
        ),
        table,
        p(None, None, &inline_picture("rId4", "embed")),
        p(None, None, &inline_picture("rId6", "link")),
        p(
            None,
            None,
            &format!(
                "<w:hyperlink r:id=\"rId5\">{}</w:hyperlink>{}<w:r><w:br w:type=\"page\"/></w:r>{}",
                r("the flock"),
                r(" and then"),
                r("page two")
            ),
        ),
    ]
    .concat();
    let out = convert(&word(dir.path(), &body));
    let html = &out.html;
    assert_eq!(out.pages.len(), 2, "a page break starts a page");
    assert!((out.pages[0].0 - 793.7).abs() < 0.1, "A4 from w:pgSz");
    // the table: grid widths, a span, a merge, the style's borders and cell margins
    assert!(html.contains("<col style=\"width:100pt\"><col style=\"width:150pt\">"));
    assert!(html.contains("colspan=\"2\""));
    assert!(html.contains("rowspan=\"2\""));
    assert!(html.contains("background-color:#D9E2F3;"));
    assert!(html.contains("border-top:0.5pt solid black;"));
    assert!(html.contains("padding:0pt 5.4pt 0pt 5.4pt;"));
    assert_eq!(
        html.matches("<td").count(),
        4,
        "the continued merge has no cell"
    );
    // the picture from the package as data, its size from wp:extent (EMU)
    assert!(html.contains("<img src=\"data:image/png;base64,iVBORw0KGgo"));
    assert!(html.contains("width:75pt;height:37.5pt"));
    // a picture on the web stays a link (the gate refuses it)
    assert!(html.contains("<img src=\"https://tracker.example/pixel.png\""));
    // the footnote: its mark, and its text at the foot of its page
    assert!(html.contains("<sup class=\"docx-noteref\">1</sup>"));
    let foot = html
        .find("<ol class=\"docx-footnotes\"><li value=\"1\">")
        .unwrap();
    assert!(html[foot..].contains("Counted at dusk."));
    assert!(
        foot < html.find("page two").unwrap(),
        "on the page that cites it"
    );
    assert!(html.contains("<a href=\"https://ewe.example/flock\">"));

    // laid out: two pages, the link where it is drawn, the network refused
    let (layout, tiles) = ewe_html::render_once(
        &ewe_html::Job {
            html: out.html.clone(),
            width: 794.0,
            boxes: vec!["section.docx".into()],
        },
        1.0,
        1024.0,
    )
    .expect("laid out");
    assert_eq!(layout.boxes.len(), 2);
    assert!(layout.boxes[0].h >= 1122.0, "a page is at least its paper");
    assert!(
        layout
            .blocked
            .iter()
            .any(|b| b.starts_with("https://tracker.example/")),
        "the gate refused {:?}",
        layout.blocked
    );
    assert!(layout.blocked.iter().all(|b| !b.starts_with("data:")));
    let link = layout
        .links
        .iter()
        .find(|l| l.href == "https://ewe.example/flock")
        .unwrap();
    assert!(link.rect.y < layout.boxes[0].y + layout.boxes[0].h);
    // the embedded picture is painted (red), the page is paper
    let red = tiles.iter().any(|(_, t)| {
        t.rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[0] > 200 && p[1] < 60 && p[2] < 60)
    });
    assert!(red);
}

#[test]
fn not_a_word_document_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("x.docx");
    std::fs::write(&path, b"plain text").unwrap();
    let e = ewe_office::docx::convert(&path, &Default::default()).unwrap_err();
    assert_eq!(e, "This file is not a Word document.");
}

// ---------------------------------------------------------------------------
// spreadsheets
// ---------------------------------------------------------------------------

const S: &str = "http://schemas.openxmlformats.org/spreadsheetml/2006/main";

fn workbook(dir: &Path) -> PathBuf {
    let wb = format!(
        "<workbook xmlns=\"{S}\" xmlns:r=\"{R}\"><workbookPr/><sheets>\
         <sheet name=\"Flock\" sheetId=\"1\" r:id=\"rId1\"/><sheet name=\"Notes\" sheetId=\"2\" r:id=\"rId2\" state=\"hidden\"/></sheets></workbook>"
    );
    let wb_rels = rels(&[
        ("rId1", "worksheet", "worksheets/sheet1.xml"),
        ("rId2", "worksheet", "worksheets/sheet2.xml"),
        ("rId3", "sharedStrings", "sharedStrings.xml"),
        ("rId4", "styles", "styles.xml"),
    ]);
    // a run with an edge space says xml:space="preserve", as Excel writes it (calamine
    // trims a run without it, as XML says; SheetJS kept the space)
    let sst = format!(
        "<sst xmlns=\"{S}\"><si><t>Month</t></si><si><r><t xml:space=\"preserve\">Wool </t></r><r><t>(kg)</t></r><rPh><t>x</t></rPh></si><si><t>Price</t></si></sst>"
    );
    let styles = format!(
        "<styleSheet xmlns=\"{S}\"><numFmts><numFmt numFmtId=\"164\" formatCode=\"0.00\"/><numFmt numFmtId=\"165\" formatCode=\"#,##0 &quot;kg&quot;\"/></numFmts>\
         <cellXfs><xf numFmtId=\"0\"/><xf numFmtId=\"164\"/><xf numFmtId=\"14\"/><xf numFmtId=\"9\"/><xf numFmtId=\"165\"/></cellXfs></styleSheet>"
    );
    let sheet1 = format!(
        "<worksheet xmlns=\"{S}\"><sheetData>\
         <row r=\"1\"><c r=\"A1\" t=\"s\"><v>0</v></c><c r=\"B1\" t=\"s\"><v>1</v></c><c r=\"C1\" t=\"s\"><v>2</v></c><c r=\"D1\" t=\"inlineStr\"><is><t>When</t></is></c></row>\
         <row r=\"2\"><c r=\"A2\" t=\"inlineStr\"><is><t>January</t></is></c><c r=\"B2\" s=\"4\"><v>1234.4</v></c><c r=\"C2\" s=\"1\"><v>6.1</v></c><c r=\"D2\" s=\"2\"><v>45356</v></c></row>\
         <row r=\"3\"><c r=\"A3\" t=\"b\"><v>1</v></c><c r=\"B3\" t=\"e\"><v>#DIV/0!</v></c><c r=\"C3\" s=\"3\"><v>0.256</v></c><c r=\"D3\"><f>A1</f></c></row>\
         <row r=\"5\"><c r=\"C5\"><v>6.10</v></c><c r=\"E5\" t=\"str\"><f>x</f><v>formula text</v></c></row>\
         </sheetData></worksheet>"
    );
    let sheet2 = format!(
        "<worksheet xmlns=\"{S}\"><sheetData><row r=\"1\"><c r=\"A1\" t=\"inlineStr\"><is><t>Shear in May</t></is></c></row></sheetData></worksheet>"
    );
    let path = dir.join("flock.xlsx");
    zip(
        &path,
        &[
            (
                "_rels/.rels",
                rels(&[("rId1", "officeDocument", "xl/workbook.xml")]).as_bytes(),
            ),
            ("xl/workbook.xml", wb.as_bytes()),
            ("xl/_rels/workbook.xml.rels", wb_rels.as_bytes()),
            ("xl/sharedStrings.xml", sst.as_bytes()),
            ("xl/styles.xml", styles.as_bytes()),
            ("xl/worksheets/sheet1.xml", sheet1.as_bytes()),
            ("xl/worksheets/sheet2.xml", sheet2.as_bytes()),
        ],
    );
    path
}

fn texts(rows: &[Vec<String>]) -> Vec<Vec<&str>> {
    rows.iter()
        .map(|r| r.iter().map(String::as_str).collect())
        .collect()
}

#[test]
fn xlsx_cells_show_what_a_spreadsheet_shows() {
    let dir = tempfile::tempdir().unwrap();
    let sheets = ewe_office::sheet::read(&workbook(dir.path())).unwrap();
    assert_eq!(sheets.len(), 2, "hidden sheets are sheets too");
    assert_eq!(sheets[0].name, "Flock");
    assert_eq!(
        texts(&sheets[0].rows),
        vec![
            vec!["Month", "Wool (kg)", "Price", "When"],
            vec!["January", "1,234 kg", "6.10", "3/5/24"],
            vec!["TRUE", "#DIV/0!", "26%"],
            vec![],
            vec!["", "", "6.1", "", "formula text"],
        ]
    );
    assert_eq!(sheets[0].columns, 5);
    assert_eq!(sheets[1].rows, vec![vec!["Shear in May".to_string()]]);
}

#[test]
fn ods_tables_with_repeats_and_spaces() {
    let dir = tempfile::tempdir().unwrap();
    let content = "<office:document-content xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
        xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\">\
        <office:body><office:spreadsheet><table:table table:name=\"Flock\">\
        <table:table-row><table:table-cell office:value-type=\"string\"><text:p>Two<text:s text:c=\"2\"/>spaces</text:p></table:table-cell>\
          <table:table-cell table:number-columns-repeated=\"2\" office:value-type=\"float\" office:value=\"3\"><text:p>3.00</text:p></table:table-cell></table:table-row>\
        <table:table-row table:number-rows-repeated=\"2\"><table:table-cell><text:p>again</text:p></table:table-cell></table:table-row>\
        <table:table-row table:number-rows-repeated=\"1048570\"><table:table-cell table:number-columns-repeated=\"16384\"/></table:table-row>\
        </table:table><table:table table:name=\"Empty\"/></office:spreadsheet></office:body></office:document-content>";
    let path = dir.path().join("flock.ods");
    zip(
        &path,
        &[
            (
                "mimetype",
                b"application/vnd.oasis.opendocument.spreadsheet",
            ),
            ("content.xml", content.as_bytes()),
        ],
    );
    let sheets = ewe_office::sheet::read(&path).unwrap();
    assert_eq!(sheets.len(), 2);
    assert_eq!(
        texts(&sheets[0].rows),
        vec![
            vec!["Two  spaces", "3.00", "3.00"],
            vec!["again"],
            vec!["again"]
        ]
    );
    assert!(sheets[1].rows.is_empty());
}

/// A BIFF8 record.
fn rec(kind: u16, body: &[u8]) -> Vec<u8> {
    let mut v = kind.to_le_bytes().to_vec();
    v.extend_from_slice(&(body.len() as u16).to_le_bytes());
    v.extend_from_slice(body);
    v
}

fn cell(r: u16, c: u16, xf: u16) -> Vec<u8> {
    [r.to_le_bytes(), c.to_le_bytes(), xf.to_le_bytes()].concat()
}

#[test]
fn xls_workbooks_through_biff8() {
    let bof = |kind: u16| {
        rec(
            0x0809,
            &[0x00, 0x06, kind as u8, (kind >> 8) as u8, 0, 0, 0, 0],
        )
    };
    // globals: a format, three XFs, the sheet, the strings (the second crosses a CONTINUE)
    let mut globals = bof(0x0005);
    let mut fmt = 164u16.to_le_bytes().to_vec();
    fmt.extend_from_slice(&3u16.to_le_bytes());
    fmt.push(0);
    fmt.extend_from_slice(b"0.0");
    globals.extend(rec(0x041E, &fmt));
    for f in [0u16, 164, 14] {
        let mut xf = vec![0, 0];
        xf.extend_from_slice(&f.to_le_bytes());
        xf.extend_from_slice(&[0; 16]);
        globals.extend(rec(0x00E0, &xf));
    }
    let bound_at = globals.len() + 4;
    let mut bound = vec![0, 0, 0, 0, 0, 0];
    bound.extend_from_slice(&[5, 0]);
    bound.extend_from_slice(b"Flock");
    globals.extend(rec(0x0085, &bound));
    let mut sst = 2u32.to_le_bytes().to_vec();
    sst.extend_from_slice(&2u32.to_le_bytes());
    sst.extend_from_slice(&[5, 0, 0]);
    sst.extend_from_slice(b"Sheep");
    sst.extend_from_slice(&[6, 0, 0]);
    sst.extend_from_slice(b"Nor");
    globals.extend(rec(0x00FC, &sst));
    // the rest of "North!" after the boundary, in UTF-16 this time
    let mut cont = vec![1u8];
    for ch in "th!".encode_utf16() {
        cont.extend_from_slice(&ch.to_le_bytes());
    }
    globals.extend(rec(0x003C, &cont));
    globals.extend(rec(0x000A, &[]));
    let sheet_at = globals.len() as u32;
    globals[bound_at..bound_at + 4].copy_from_slice(&sheet_at.to_le_bytes());
    let mut s = bof(0x0010);
    s.extend(rec(
        0x00FD,
        &[cell(0, 0, 0), 0u32.to_le_bytes().to_vec()].concat(),
    ));
    s.extend(rec(
        0x00FD,
        &[cell(0, 1, 0), 1u32.to_le_bytes().to_vec()].concat(),
    ));
    s.extend(rec(
        0x0203,
        &[cell(1, 0, 1), 1.25f64.to_le_bytes().to_vec()].concat(),
    ));
    s.extend(rec(
        0x027E,
        &[cell(1, 1, 0), ((42u32 << 2) | 2).to_le_bytes().to_vec()].concat(),
    ));
    s.extend(rec(0x0205, &[cell(2, 0, 0), vec![1, 0]].concat()));
    let mut f = cell(2, 1, 0);
    f.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0xFF, 0xFF]);
    f.extend_from_slice(&[0; 6]);
    s.extend(rec(0x0006, &f));
    let mut st = 2u16.to_le_bytes().to_vec();
    st.push(0);
    st.extend_from_slice(b"hi");
    s.extend(rec(0x0207, &st));
    s.extend(rec(
        0x0203,
        &[cell(3, 0, 2), 45356f64.to_le_bytes().to_vec()].concat(),
    ));
    s.extend(rec(0x000A, &[]));
    globals.extend(s);

    let sheets = ewe_office::sheet::biff_sheets(&globals).unwrap();
    assert_eq!(sheets[0].name, "Flock");
    assert_eq!(
        texts(&sheets[0].rows),
        vec![
            vec!["Sheep", "North!"],
            vec!["1.3", "42"],
            vec!["TRUE", "hi"],
            vec!["3/5/24"],
        ]
    );

    // and the same stream in a compound file, as Excel writes it
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("flock.xls");
    let mut cf = cfb::create(&path).unwrap();
    cf.create_stream("/Workbook")
        .unwrap()
        .write_all(&globals)
        .unwrap();
    cf.flush().unwrap();
    drop(cf);
    let sheets = ewe_office::sheet::read(&path).unwrap();
    assert_eq!(sheets[0].rows[1], vec!["1.3", "42"]);
}

#[test]
fn csv_in_any_encoding_and_tsv_by_name() {
    let dir = tempfile::tempdir().unwrap();
    // Excel's CSV in the legacy code page: Windows-1251, semicolons
    let (text, _, _) =
        encoding_rs::WINDOWS_1251.encode("Имя;Город\nИван;Москва\nПётр;\"Тверь; центр\"\n");
    let path = dir.path().join("люди.ru.csv");
    std::fs::write(&path, &text).unwrap();
    let (sh, enc) = ewe_office::sheet::read_csv(&path).unwrap();
    assert_eq!(enc, "windows-1251");
    assert_eq!(
        texts(&sh.rows),
        vec![
            vec!["Имя", "Город"],
            vec!["Иван", "Москва"],
            vec!["Пётр", "Тверь; центр"]
        ]
    );
    let path = dir.path().join("t.tsv");
    std::fs::write(&path, "a,b\tc\n1,5\t2\n").unwrap();
    let (sh, _) = ewe_office::sheet::read_csv(&path).unwrap();
    assert_eq!(texts(&sh.rows), vec![vec!["a,b", "c"], vec!["1,5", "2"]]);
    // csv.ts' cases, through the crate the view uses
    let t = ewe_office::csv::parse(
        "name,note\n\"Smith, John\",\"said \"\"hi\"\"\nthen left\"\n",
        None,
    );
    assert_eq!(t.rows[1], vec!["Smith, John", "said \"hi\"\nthen left"]);
    assert_eq!(ewe_office::csv::guess_delimiter("\"x, y\";b\n1;2", 20), ';');
    assert_eq!(
        ewe_office::csv::parse("\n", None).rows,
        vec![vec![String::new()]]
    );
    assert_eq!(ewe_office::csv::column_name(702), "AAA");
}

#[test]
fn a_big_csv_keeps_its_first_rows_and_counts_the_rest() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("big.csv");
    let mut f = std::fs::File::create(&path).unwrap();
    writeln!(f, "n,square").unwrap();
    for i in 0..12_000 {
        writeln!(f, "{i},{}", i * i).unwrap();
    }
    drop(f);
    let (sh, _) = ewe_office::sheet::read_csv(&path).unwrap();
    assert_eq!(sh.rows.len(), 5001, "the header and 5000 rows are kept");
    assert_eq!(sh.total, 12_001);
}

// ---------------------------------------------------------------------------
// the views
// ---------------------------------------------------------------------------

fn sheet_view(app: &Viewer) -> &sheet::SheetView {
    match &app.current().unwrap().view {
        View::Sheet(v) => v,
        _ => panic!("not a sheet"),
    }
}

#[test]
fn a_workbook_opens_on_its_sheet_with_the_header_frozen() {
    let dir = tempfile::tempdir().unwrap();
    let path = workbook(dir.path());
    let mut app = Viewer::new(SIZE);
    let _ = app.open(vec![path.clone()], vec!["--sheet=2".into()]);
    assert_eq!(sheet_view(&app).sheet, 1, "--sheet=N is 1-based");
    assert!(
        sheet_view(&app).header,
        "the first row is the header by default"
    );
    let id = app.current().unwrap().id;
    {
        let core = core();
        let mut ui = test::dark().app(&app, &core);
        assert!(ui.has_text("Reading the table"));
    }
    let book = sheet::read(&path, false, grid::Metrics::from_tokens()).unwrap();
    assert_eq!(book.widths[0][0].len(), 5);
    let m = grid::Metrics::from_tokens();
    assert!(book.widths[0].iter().flatten().all(|w| *w <= m.max_cell));
    assert!(book.rownum[0] >= m.min_rownum);
    let _ = ewe::app::App::update(
        &mut app,
        &core(),
        Message::Tab(
            id,
            Box::new(TabMsg::Sheet(sheet::Msg::Loaded(
                1,
                Box::new(Ok(Arc::new(book))),
            ))),
        ),
    );
    let core = core();
    {
        let mut ui = test::dark().app(&app, &core);
        assert!(ui.has_text("First row is the header"));
        assert!(ui.has_text("Plain rows"));
        assert!(ui.has_text("Flock"), "a tab per sheet");
        assert!(ui.has_text("Notes"));
        let size = std::fs::metadata(&path).unwrap().len();
        assert!(
            ui.has_text(&format!(
                "{} · 1 rows × 1 columns",
                ewe_viewer_next::view::format::bytes(size)
            )),
            "the meta line of Notes"
        );
        ui.click_text("Flock");
    }
    // Tab and Shift+Tab step through the sheets
    let _ = ewe::app::App::update(
        &mut app,
        &core,
        Message::Key(Key::Named(Named::Tab), None, Modifiers::empty(), false),
    );
    assert_eq!(sheet_view(&app).sheet, 0);
    let _ = ewe::app::App::update(
        &mut app,
        &core,
        Message::Key(Key::Named(Named::Tab), None, Modifiers::SHIFT, false),
    );
    assert_eq!(sheet_view(&app).sheet, 1);
    // "Plain rows" is remembered
    let _ = ewe::app::App::update(
        &mut app,
        &core,
        Message::Tab(id, Box::new(TabMsg::Sheet(sheet::Msg::Header(false)))),
    );
    assert!(!app.settings.sheet_header);
    let mut app2 = Viewer::new(SIZE);
    app2.settings.sheet_header = false;
    let _ = app2.open(vec![path.clone()], Vec::new());
    assert!(!sheet_view(&app2).header);
}

#[test]
fn a_damaged_table_says_what_went_wrong() {
    let pin = test::light();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.xlsx");
    std::fs::write(&path, b"PK\x03\x04 not really").unwrap();
    let err = sheet::read(&path, false, grid::Metrics::from_tokens()).unwrap_err();
    let mut app = Viewer::new(SIZE);
    let _ = app.open(vec![path], Vec::new());
    let id = app.current().unwrap().id;
    let _ = ewe::app::App::update(
        &mut app,
        &core(),
        Message::Tab(
            id,
            Box::new(TabMsg::Sheet(sheet::Msg::Loaded(
                1,
                Box::new(Err(err.clone())),
            ))),
        ),
    );
    let core = core();
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("Could not read this table"));
    assert!(ui.has_text(&err));
}

#[test]
fn a_word_document_zooms_in_docx_previews_steps_and_remembers() {
    let pin = test::dark();
    let mut app = Viewer::new(SIZE);
    app.settings.docx_zoom = 150;
    let _ = app.open(vec!["/tmp/report.docx".into()], Vec::new());
    let zoom = |app: &Viewer| match &app.current().unwrap().view {
        View::Docx(v) => v.zoom,
        _ => panic!("not a Word document"),
    };
    assert_eq!(zoom(&app), 150, "docxZoom is remembered");
    let core = core();
    let ctrl = |app: &mut Viewer, c: &str| {
        let _ = ewe::app::App::update(
            app,
            &core,
            Message::Key(
                Key::Character(c.into()),
                c.chars().next(),
                Modifiers::CTRL,
                false,
            ),
        );
    };
    ctrl(&mut app, "=");
    assert_eq!(zoom(&app), 175);
    assert_eq!(app.settings.docx_zoom, 175);
    ctrl(&mut app, "-");
    ctrl(&mut app, "-");
    assert_eq!(zoom(&app), 125);
    ctrl(&mut app, "0");
    assert_eq!(zoom(&app), 100);
    assert_eq!(docx::step(200, 1), 200);
    let mut ui = pin.app(&app, &core);
    assert!(ui.has_text("100%"));
    assert!(ui.has_text("report.docx"));
}

#[test]
fn wrapped_cells_grow_their_rows_and_long_ones_keep_to_the_cell() {
    let rows = |r: &[&[&str]]| -> Vec<Vec<String>> {
        r.iter()
            .map(|r| r.iter().map(|c| c.to_string()).collect())
            .collect()
    };
    let long = "a note that goes on and on, far past what a cell of two hundred and twenty-four pixels holds";
    let sh = ewe_office::sheet::Sheet {
        name: "Notes".into(),
        rows: rows(&[
            &["Name", "Note"],
            &["a", "first line\nsecond line"],
            &["b", "short"],
            &["c", long],
        ]),
        columns: 2,
        total: 4,
    };
    let m = grid::Metrics::from_tokens();
    let w = sheet::column_widths(&sh, true, m);
    assert_eq!(w[1], m.max_cell, "a long cell is held to max-width");
    assert!(w[0] < m.max_cell);
    let h = sheet::row_heights(&sh, &w, true, m);
    assert_eq!(h.len(), 3, "the header row stays one line, out of the body");
    assert_eq!(h[0], 2.0 * m.line + 2.0 * m.pad_y + m.border);
    assert_eq!(h[1], m.row());
    assert!(h[2] >= h[0], "the long note wraps to two lines or more");
    assert_eq!(
        grid::one_line("first line\nsecond  line "),
        "first line second line"
    );
}

#[test]
fn a_word_document_prints_through_the_one_print_path_which_refuses_in_tests() {
    use futures_lite::StreamExt;
    // the Word print goes through ewe_viewer_next::print like a PDF's: in a test
    // (and a --shot= scene) it is refused before a page is painted or the
    // session bus is reached
    ewe_viewer_next::print::refuse_all();
    let (engine, _) = ewe_html::Engine::open(|| Err("not needed".into()));
    let task = ewe_viewer_next::view::office::print::print(
        &engine,
        vec![ewe_html::Rect {
            x: 0.0,
            y: 0.0,
            w: 794.0,
            h: 1123.0,
        }],
        vec![1123.0],
        "report.docx".into(),
    );
    let out: Vec<Result<(), String>> = iced_runtime::task::into_stream(task)
        .map(|s| {
            futures_lite::future::block_on(
                s.filter_map(|a| match a {
                    iced_runtime::Action::Output(t) => Some(t),
                    _ => None,
                })
                .collect(),
            )
        })
        .unwrap_or_default();
    assert_eq!(out, vec![Err(ewe_viewer_next::print::REFUSED.to_string())]);
}

// ---------------------------------------------------------------------------
// Crafted files (the security review of 2b55415): each answers, none kills the app
// ---------------------------------------------------------------------------

/// A workbook whose one worksheet is `sheet` (the review's probe shape).
fn crafted_workbook(dir: &Path, name: &str, sheet: &[u8]) -> PathBuf {
    let p = dir.join(name);
    let wb = format!(
        "<workbook xmlns=\"{S}\" xmlns:r=\"{R}\"><sheets><sheet name=\"S\" sheetId=\"1\" r:id=\"rId1\"/></sheets></workbook>"
    );
    zip(
        &p,
        &[
            (
                "_rels/.rels",
                rels(&[("r1", "officeDocument", "xl/workbook.xml")]).as_bytes(),
            ),
            ("xl/workbook.xml", wb.as_bytes()),
            (
                "xl/_rels/workbook.xml.rels",
                rels(&[("rId1", "worksheet", "worksheets/sheet1.xml")]).as_bytes(),
            ),
            ("xl/worksheets/sheet1.xml", sheet),
        ],
    );
    p
}

#[test]
fn stray_end_tags_in_a_worksheet_do_not_panic() {
    // 1.1 KB: `</a></b>` before the root aborted 0.8.1-port builds ("the root count")
    let dir = tempfile::tempdir().unwrap();
    for (i, sheet) in [
        &br#"<?xml version="1.0"?></a></b><worksheet><sheetData><row r="1"><c r="A1" t="str"><v>x</v></c></row></sheetData></worksheet>"#[..],
        &br#"<?xml version="1.0"?></a><row r="1"><c r="A1" t="str"><v>x</v></c></row><worksheet><sheetData><row r="2"><c r="A2" t="str"><v>y</v></c></row></sheetData></worksheet>"#[..],
    ]
    .into_iter()
    .enumerate()
    {
        let p = crafted_workbook(dir.path(), &format!("stray{i}.xlsx"), sheet);
        let r = std::panic::catch_unwind(|| ewe_office::sheet::read(&p));
        assert!(r.is_ok(), "reading stray{i}.xlsx panicked");
    }
}

/// A Word document whose body is `body` (the review's probe shape).
fn crafted_docx(dir: &Path, name: &str, body: &str) -> PathBuf {
    let p = dir.join(name);
    let doc = format!("<w:document xmlns:w=\"{W}\"><w:body>{body}</w:body></w:document>");
    zip(
        &p,
        &[
            (
                "_rels/.rels",
                rels(&[("r1", "officeDocument", "word/document.xml")]).as_bytes(),
            ),
            ("word/document.xml", doc.as_bytes()),
        ],
    );
    p
}

#[test]
fn deeply_nested_word_documents_are_refused_not_a_crash() {
    // ~10 000 nested <w:sdt><w:sdtContent> (blocks) or <w:smartTag> (runs) recursed
    // the converter off a 2 MiB stack on the shared HTML worker: every Word tab
    // and the app gone. Refused by depth before converting; shown on 2 MiB.
    let dir = tempfile::tempdir().unwrap();
    let blocks = format!(
        "{}<w:p><w:r><w:t>deep</w:t></w:r></w:p>{}",
        "<w:sdt><w:sdtContent>".repeat(10_000),
        "</w:sdtContent></w:sdt>".repeat(10_000)
    );
    let runs = format!(
        "<w:p>{}<w:r><w:t>deep</w:t></w:r>{}</w:p>",
        "<w:smartTag>".repeat(20_000),
        "</w:smartTag>".repeat(20_000)
    );
    for (name, body) in [("blocks.docx", blocks), ("runs.docx", runs)] {
        let p = crafted_docx(dir.path(), name, &body);
        let r = std::thread::Builder::new()
            .stack_size(2 << 20)
            .spawn(move || ewe_office::docx::convert(&p, &Default::default()).map(|h| h.html.len()))
            .unwrap()
            .join()
            .expect("the thread lived");
        assert_eq!(
            r,
            Err("This document is nested too deeply to show.".to_string()),
            "{name}"
        );
    }
    // a few levels are fine
    let p = crafted_docx(
        dir.path(),
        "fine.docx",
        "<w:sdt><w:sdtContent><w:p><w:r><w:t>fine</w:t></w:r></w:p></w:sdtContent></w:sdt>",
    );
    assert!(ewe_office::docx::convert(&p, &Default::default()).is_ok());
}

#[test]
fn inlined_pictures_stop_at_their_budget() {
    // a small zip can hold many big pictures (each inlined as a data: URL): past
    // the budget a picture keeps its place, blank (64 MB in the app; here one
    // picture's bytes)
    let dir = tempfile::tempdir().unwrap();
    let pic = inline_picture("rId4", "embed");
    let path = word(
        dir.path(),
        &format!("{}{}", p(None, None, &pic), p(None, None, &pic)),
    );
    let bytes = std::fs::read(&path).unwrap();
    let all =
        ewe_office::docx::convert_bytes_budget(bytes.clone(), &Default::default(), usize::MAX)
            .unwrap();
    assert_eq!(all.html.matches("data:image/png;base64").count(), 2);
    let one =
        ewe_office::docx::convert_bytes_budget(bytes, &Default::default(), PNG.len()).unwrap();
    assert_eq!(one.html.matches("data:image/png;base64").count(), 1);
    assert!(
        one.html.contains("display:inline-block"),
        "the second keeps its place"
    );
}

#[test]
fn a_row_of_very_many_cells_keeps_its_first_columns() {
    // the review: one row of 2 000 000 cells went into memory whole (626 MB);
    // calamine streams the cells and the grid keeps 256 columns (here 100 000)
    let dir = tempfile::tempdir().unwrap();
    let mut sheet = String::from("<worksheet><sheetData><row r=\"1\">");
    for _ in 0..100_000 {
        sheet.push_str("<c t=\"str\"><v>abcdefghij</v></c>");
    }
    sheet.push_str("</row></sheetData></worksheet>");
    let p = crafted_workbook(dir.path(), "bigrow.xlsx", sheet.as_bytes());
    let sheets = ewe_office::sheet::read(&p).unwrap();
    assert_eq!(sheets[0].rows.len(), 1);
    assert_eq!(sheets[0].rows[0].len(), ewe_office::sheet::MAX_COLS);
}
