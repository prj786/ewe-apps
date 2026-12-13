//! Spreadsheets as text grids, the way 0.8.1's SheetView got them from SheetJS
//! (`XLSX.read(buffer, { dense: true, cellDates: true })` → each cell's `w`):
//! one [`Sheet`] per sheet in the workbook's order (hidden ones too), rows
//! by their absolute number from the first, at most [`MAX_ROWS`] + 1 rows
//! (the header and 5000 more) and [`MAX_COLS`] columns, every cell the text a
//! spreadsheet shows for it (numbers through their format, `TRUE`/`FALSE`,
//! `#DIV/0!`), trailing empty cells and rows dropped.
//!
//! - **xlsx / xlsm** (Office Open XML): the workbook, its relationships, the
//!   shared strings, the styles' number formats, each worksheet's rows read in
//!   bounded memory ([`crate::xml`]).
//! - **ods** (OpenDocument): `content.xml`'s tables; a cell shows its own
//!   paragraphs, as SheetJS takes them (the text LibreOffice wrote).
//! - **xls** (BIFF8, Excel 97–2003, and BIFF5): the `Workbook` stream of the
//!   compound file — strings (SST with its CONTINUE records), numbers, RKs,
//!   formulas' cached results, booleans and errors, through their XF's format.
//! - **csv / tsv**: [`crate::csv`] on the text the core decoded (any encoding).
//!
//! Everything here runs on a worker and returns plain data.

use std::collections::HashMap;
use std::io::Read;
use std::path::Path;

use crate::numfmt;

/// The rows a table shows (`MAX_ROWS`).
pub const MAX_ROWS: usize = 5000;
/// The columns a row keeps (`MAX_COLS`).
pub const MAX_COLS: usize = 256;
/// How much of a CSV is read (`readText(…, { max: 32 MB })`).
pub const CSV_MAX_BYTES: usize = 32 * 1024 * 1024;

/// One sheet as text.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<String>>,
    /// The widest row.
    pub columns: usize,
    /// Rows in the file (a CSV is counted to its end; a workbook's sheet is
    /// read as far as 0.8.1 read it, so this is `rows.len()` there).
    pub total: usize,
}

/// A right-aligned cell: `/^-?[\d.,]+%?$/`.
pub fn is_numeric(s: &str) -> bool {
    let s = s.strip_prefix('-').unwrap_or(s);
    let s = s.strip_suffix('%').unwrap_or(s);
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_digit() || b == b'.' || b == b',')
}

/// Builds a sheet from cells at absolute places.
#[derive(Debug, Default)]
struct Grid {
    rows: Vec<Vec<String>>,
}

impl Grid {
    fn set(&mut self, r: usize, c: usize, text: String) {
        if r > MAX_ROWS || c >= MAX_COLS || text.is_empty() {
            return;
        }
        if self.rows.len() <= r {
            self.rows.resize_with(r + 1, Vec::new);
        }
        let row = &mut self.rows[r];
        if row.len() <= c {
            row.resize(c + 1, String::new());
        }
        row[c] = text;
    }

    fn finish(mut self, name: String) -> Sheet {
        for row in &mut self.rows {
            while row.last().is_some_and(String::is_empty) {
                row.pop();
            }
        }
        while self.rows.last().is_some_and(Vec::is_empty) {
            self.rows.pop();
        }
        let columns = self.rows.iter().map(Vec::len).max().unwrap_or(0);
        Sheet {
            name,
            total: self.rows.len(),
            rows: self.rows,
            columns,
        }
    }
}

/// "B12" → (row 11, column 1).
fn cell_ref(r: &str) -> Option<(usize, usize)> {
    let letters = r.bytes().take_while(u8::is_ascii_alphabetic).count();
    if letters == 0 {
        return None;
    }
    let mut col = 0usize;
    for b in r[..letters].bytes() {
        col = col * 26 + (b.to_ascii_uppercase() - b'A' + 1) as usize;
    }
    let row: usize = r[letters..].trim_start_matches('$').parse().ok()?;
    Some((row.checked_sub(1)?, col - 1))
}

/// Read a workbook (xlsx, xlsm, ods, xls), by what the file is rather than its name.
pub fn read(path: &Path) -> Result<Vec<Sheet>, String> {
    let mut head = [0u8; 8];
    let n = std::fs::File::open(path)
        .and_then(|mut f| f.read(&mut head))
        .map_err(|e| e.to_string())?;
    let head = &head[..n];
    if head.starts_with(b"PK") {
        let file = std::fs::File::open(path).map_err(|e| e.to_string())?;
        let mut zip = zip::ZipArchive::new(file).map_err(|_| not_a_workbook())?;
        if zip.by_name("content.xml").is_ok() {
            return ods(&mut zip);
        }
        return xlsx(&mut zip);
    }
    if head.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        return xls(path);
    }
    Err(not_a_workbook())
}

fn not_a_workbook() -> String {
    "This file is not a spreadsheet ewe Viewer can read.".into()
}

/// A CSV / TSV (`.tsv` = tabs; else the delimiter is guessed): its sheet,
/// the encoding it was read in.
pub fn read_csv(path: &Path) -> Result<(Sheet, String), String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    let mut bytes = Vec::with_capacity((size as usize).min(CSV_MAX_BYTES));
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(CSV_MAX_BYTES as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let complete = bytes.len() as u64 >= size;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // CSV from Excel is often in the system's legacy code page: the core decodes it
    let hint = ewe_app_core::text::language_in_name(&name).or_else(ewe_app_core::text::locale_hint);
    let decoded = ewe_app_core::text::decode_with(&bytes, None, hint.as_deref(), complete);
    let tsv = name.to_ascii_lowercase().ends_with(".tsv");
    let table = crate::csv::parse_bounded(
        &decoded.text,
        if tsv { Some('\t') } else { None },
        MAX_ROWS + 1,
    );
    Ok((
        Sheet {
            name,
            rows: table.rows,
            columns: table.columns,
            total: table.total,
        },
        decoded.encoding,
    ))
}

// ---------------------------------------------------------------------------
// xlsx / xlsm
// ---------------------------------------------------------------------------

type Zip = zip::ZipArchive<std::fs::File>;

/// Parts are never read past this (a zip bomb stays a small one).
const PART_LIMIT: u64 = 512 * 1024 * 1024;

fn part(zip: &mut Zip, name: &str) -> Option<String> {
    let name = name.trim_start_matches('/');
    let mut f = zip.by_name(name).ok()?;
    let mut s = String::new();
    (&mut f).take(PART_LIMIT).read_to_string(&mut s).ok()?;
    Some(s)
}

/// A relationships part: id → (type, target resolved against `base`).
fn rels(zip: &mut Zip, rels_path: &str, base: &str) -> HashMap<String, (String, String)> {
    let Some(text) = part(zip, rels_path) else {
        return HashMap::new();
    };
    let Ok(doc) = roxmltree::Document::parse(&text) else {
        return HashMap::new();
    };
    doc.descendants()
        .filter(|n| n.tag_name().name() == "Relationship")
        .filter_map(|n| {
            let id = n.attribute("Id")?.to_string();
            let ty = n.attribute("Type").unwrap_or("").to_string();
            let target = n.attribute("Target")?;
            Some((id, (ty, resolve(base, target))))
        })
        .collect()
}

/// A part's target relative to the folder of the part that names it.
pub(crate) fn resolve(base: &str, target: &str) -> String {
    if let Some(abs) = target.strip_prefix('/') {
        return abs.to_string();
    }
    let mut parts: Vec<&str> = base.split('/').filter(|p| !p.is_empty()).collect();
    for seg in target.split('/') {
        match seg {
            ".." => {
                parts.pop();
            }
            "." | "" => {}
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn folder_of(part: &str) -> String {
    part.rsplit_once('/')
        .map_or(String::new(), |(d, _)| d.to_string())
}

fn rels_of(part: &str) -> String {
    match part.rsplit_once('/') {
        Some((d, f)) => format!("{d}/_rels/{f}.rels"),
        None => format!("_rels/{part}.rels"),
    }
}

/// The text of an `<si>` / `<is>`: its `t`s, not the phonetic runs.
fn rich_text(n: roxmltree::Node) -> String {
    let mut s = String::new();
    for d in n.descendants() {
        if d.tag_name().name() == "t" && !d.ancestors().any(|a| a.tag_name().name() == "rPh") {
            s.push_str(d.text().unwrap_or(""));
        }
    }
    s
}

struct Styles {
    /// xf index → format code.
    formats: Vec<String>,
}

fn styles(zip: &mut Zip, path: Option<&str>) -> Styles {
    let Some(text) = path.and_then(|p| part(zip, p)) else {
        return Styles {
            formats: Vec::new(),
        };
    };
    let Ok(doc) = roxmltree::Document::parse(&text) else {
        return Styles {
            formats: Vec::new(),
        };
    };
    let custom: HashMap<u32, String> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "numFmt")
        .filter_map(|n| {
            Some((
                n.attribute("numFmtId")?.parse().ok()?,
                n.attribute("formatCode")?.to_string(),
            ))
        })
        .collect();
    let formats = doc
        .descendants()
        .find(|n| n.tag_name().name() == "cellXfs")
        .map(|xfs| {
            xfs.children()
                .filter(|n| n.tag_name().name() == "xf")
                .map(|xf| {
                    let id: u32 = xf
                        .attribute("numFmtId")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0);
                    custom
                        .get(&id)
                        .cloned()
                        .or_else(|| numfmt::builtin(id).map(str::to_string))
                        .unwrap_or_else(|| "General".into())
                })
                .collect()
        })
        .unwrap_or_default();
    Styles { formats }
}

fn xlsx(zip: &mut Zip) -> Result<Vec<Sheet>, String> {
    let root = rels(zip, "_rels/.rels", "");
    let workbook = root
        .values()
        .find(|(t, _)| t.ends_with("/officeDocument"))
        .map(|(_, p)| p.clone())
        .unwrap_or_else(|| "xl/workbook.xml".into());
    let text = part(zip, &workbook).ok_or_else(not_a_workbook)?;
    let doc = roxmltree::Document::parse(&text).map_err(|_| not_a_workbook())?;
    let date1904 = doc
        .descendants()
        .find(|n| n.tag_name().name() == "workbookPr")
        .and_then(|n| n.attribute("date1904"))
        .is_some_and(|v| v == "1" || v == "true");
    let wb_rels = rels(zip, &rels_of(&workbook), &folder_of(&workbook));
    let sheets: Vec<(String, Option<String>)> = doc
        .descendants()
        .filter(|n| n.tag_name().name() == "sheet")
        .map(|n| {
            let name = n.attribute("name").unwrap_or("").to_string();
            let id = n
                .attributes()
                .find(|a| a.name() == "id")
                .map(|a| a.value().to_string());
            let target = id
                .and_then(|id| wb_rels.get(&id))
                .filter(|(t, _)| t.ends_with("/worksheet"))
                .map(|(_, p)| p.clone());
            (name, target)
        })
        .collect();
    let find = |kind: &str| {
        wb_rels
            .values()
            .find(|(t, _)| t.ends_with(kind))
            .map(|(_, p)| p.clone())
    };
    let styles = styles(zip, find("/styles").as_deref());
    // the sheets first: they say how many shared strings are needed
    let mut parsed = Vec::new();
    let mut max_sst: Option<usize> = None;
    for (name, target) in sheets {
        let xml = match target {
            Some(t) => match zip.by_name(&t) {
                Ok(f) => crate::xml::read_filtered(f, "row", MAX_ROWS + 1, true, PART_LIMIT)
                    .unwrap_or_default(),
                Err(_) => String::new(),
            },
            None => String::new(),
        };
        let cells = sheet_cells(&xml);
        for c in &cells {
            if let Raw::Shared(i) = c.raw {
                max_sst = Some(max_sst.map_or(i, |m| m.max(i)));
            }
        }
        parsed.push((name, cells));
    }
    let sst: Vec<String> = match (max_sst, find("/sharedStrings")) {
        (Some(max), Some(p)) => match zip.by_name(&p) {
            Ok(f) => {
                let xml = crate::xml::read_filtered(f, "si", max + 1, true, PART_LIMIT)
                    .unwrap_or_default();
                roxmltree::Document::parse(&xml)
                    .map(|d| {
                        d.root_element()
                            .children()
                            .filter(|n| n.tag_name().name() == "si")
                            .map(rich_text)
                            .collect()
                    })
                    .unwrap_or_default()
            }
            Err(_) => Vec::new(),
        },
        _ => Vec::new(),
    };
    Ok(parsed
        .into_iter()
        .map(|(name, cells)| {
            let mut g = Grid::default();
            for c in cells {
                let code = c
                    .style
                    .and_then(|s| styles.formats.get(s))
                    .map_or("General", String::as_str);
                let text = match c.raw {
                    Raw::Shared(i) => sst
                        .get(i)
                        .map(|s| numfmt::format_text(code, s))
                        .unwrap_or_default(),
                    Raw::Text(s) => numfmt::format_text(code, &s),
                    Raw::Number(v) => numfmt::format(code, v, date1904),
                    Raw::Date(v) => numfmt::format(
                        if numfmt::is_date_format(code) {
                            code
                        } else {
                            "m/d/yy"
                        },
                        v,
                        date1904,
                    ),
                    Raw::Bool(b) => if b { "TRUE" } else { "FALSE" }.into(),
                    Raw::Error(e) => e,
                };
                g.set(c.row, c.col, text);
            }
            g.finish(name)
        })
        .collect())
}

#[derive(Debug)]
enum Raw {
    Shared(usize),
    Text(String),
    Number(f64),
    Date(f64),
    Bool(bool),
    Error(String),
}

#[derive(Debug)]
struct Cell {
    row: usize,
    col: usize,
    style: Option<usize>,
    raw: Raw,
}

fn sheet_cells(xml: &str) -> Vec<Cell> {
    let Ok(doc) = roxmltree::Document::parse(xml) else {
        return Vec::new();
    };
    let Some(data) = doc
        .descendants()
        .find(|n| n.tag_name().name() == "sheetData")
    else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut next_row = 0usize;
    for row in data.children().filter(|n| n.tag_name().name() == "row") {
        let r = row
            .attribute("r")
            .and_then(|v| v.parse::<usize>().ok())
            .and_then(|r| r.checked_sub(1))
            .unwrap_or(next_row);
        next_row = r + 1;
        if r > MAX_ROWS {
            break;
        }
        let mut next_col = 0usize;
        for c in row.children().filter(|n| n.tag_name().name() == "c") {
            let (cr, cc) = c.attribute("r").and_then(cell_ref).unwrap_or((r, next_col));
            next_col = cc + 1;
            if cc >= MAX_COLS {
                continue;
            }
            let style = c.attribute("s").and_then(|s| s.parse().ok());
            let v = c
                .children()
                .find(|n| n.tag_name().name() == "v")
                .and_then(|n| n.text())
                .unwrap_or("");
            let raw = match c.attribute("t").unwrap_or("n") {
                "s" => match v.trim().parse() {
                    Ok(i) => Raw::Shared(i),
                    Err(_) => continue,
                },
                "inlineStr" => match c.children().find(|n| n.tag_name().name() == "is") {
                    Some(is) => Raw::Text(rich_text(is)),
                    None => continue,
                },
                "str" => Raw::Text(v.to_string()),
                "b" => Raw::Bool(v.trim() == "1" || v.trim() == "true"),
                "e" => Raw::Error(v.to_string()),
                "d" => match parse_iso(v.trim()) {
                    Some(dt) => Raw::Date(numfmt::serial_of(dt, false)),
                    None => Raw::Text(v.to_string()),
                },
                _ => {
                    if v.trim().is_empty() {
                        continue;
                    }
                    match v.trim().parse::<f64>() {
                        Ok(x) => Raw::Number(x),
                        Err(_) => Raw::Text(v.to_string()),
                    }
                }
            };
            out.push(Cell {
                row: cr,
                col: cc,
                style,
                raw,
            });
        }
    }
    out
}

fn parse_iso(s: &str) -> Option<chrono::NaiveDateTime> {
    let s = s.trim_end_matches('Z');
    for f in [
        "%Y-%m-%dT%H:%M:%S%.f",
        "%Y-%m-%dT%H:%M:%S",
        "%Y-%m-%dT%H:%M",
        "%Y-%m-%d %H:%M:%S",
    ] {
        if let Ok(dt) = chrono::NaiveDateTime::parse_from_str(s, f) {
            return Some(dt);
        }
    }
    chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d")
        .ok()
        .and_then(|d| d.and_hms_opt(0, 0, 0))
}

// ---------------------------------------------------------------------------
// ods
// ---------------------------------------------------------------------------

/// A paragraph's text with ODF's spaces (`text:s c`), tabs and line breaks.
fn odf_text(n: roxmltree::Node, out: &mut String) {
    for c in n.children() {
        if c.is_text() {
            out.push_str(c.text().unwrap_or(""));
            continue;
        }
        match c.tag_name().name() {
            "s" => {
                let k: usize = c
                    .attributes()
                    .find(|a| a.name() == "c")
                    .and_then(|a| a.value().parse().ok())
                    .unwrap_or(1);
                out.extend(std::iter::repeat_n(' ', k.min(1000)));
            }
            "tab" => out.push('\t'),
            "line-break" => out.push('\n'),
            "annotation" | "note" => {}
            _ => odf_text(c, out),
        }
    }
}

fn attr<'a>(n: roxmltree::Node<'a, '_>, local: &str) -> Option<&'a str> {
    n.attributes()
        .find(|a| a.name() == local)
        .map(|a| a.value())
}

fn ods(zip: &mut Zip) -> Result<Vec<Sheet>, String> {
    let f = zip.by_name("content.xml").map_err(|_| not_a_workbook())?;
    // every table keeps its first rows (row elements, repeats aside)
    let xml = crate::xml::read_filtered(f, "table-row", MAX_ROWS + 1, false, PART_LIMIT)
        .map_err(|e| e.to_string())?;
    let doc = roxmltree::Document::parse(&xml).map_err(|_| not_a_workbook())?;
    let mut out = Vec::new();
    for table in doc.descendants().filter(|n| {
        n.tag_name().name() == "table"
            && n.parent_element()
                .is_some_and(|p| p.tag_name().name() == "spreadsheet")
    }) {
        let name = attr(table, "name").unwrap_or("").to_string();
        let mut g = Grid::default();
        let mut r = 0usize;
        let rows = table
            .descendants()
            .filter(|n| n.tag_name().name() == "table-row");
        for row in rows {
            if r > MAX_ROWS {
                break;
            }
            let repeat: usize = attr(row, "number-rows-repeated")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1)
                .max(1);
            let mut cells: Vec<(usize, String)> = Vec::new();
            let mut c = 0usize;
            for cell in row
                .children()
                .filter(|n| matches!(n.tag_name().name(), "table-cell" | "covered-table-cell"))
            {
                let span: usize = attr(cell, "number-columns-repeated")
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1)
                    .max(1);
                let mut text = String::new();
                let mut first = true;
                for p in cell.children().filter(|n| n.tag_name().name() == "p") {
                    if !first {
                        text.push('\n');
                    }
                    first = false;
                    odf_text(p, &mut text);
                }
                if text.is_empty() {
                    text = match attr(cell, "value-type") {
                        Some("float" | "percentage" | "currency") => attr(cell, "value")
                            .and_then(|v| v.parse::<f64>().ok())
                            .map(numfmt::general)
                            .unwrap_or_default(),
                        Some("boolean") => match attr(cell, "boolean-value") {
                            Some("true") => "TRUE".into(),
                            Some(_) => "FALSE".into(),
                            None => String::new(),
                        },
                        Some("date") => attr(cell, "date-value").unwrap_or("").to_string(),
                        Some("time") => attr(cell, "time-value").unwrap_or("").to_string(),
                        _ => String::new(),
                    };
                }
                if !text.is_empty() {
                    for k in 0..span.min(MAX_COLS) {
                        if c + k < MAX_COLS {
                            cells.push((c + k, text.clone()));
                        }
                    }
                }
                c = c.saturating_add(span);
                if c >= MAX_COLS {
                    break;
                }
            }
            if cells.is_empty() {
                r = r.saturating_add(repeat);
                continue;
            }
            for _ in 0..repeat.min(MAX_ROWS + 1) {
                if r > MAX_ROWS {
                    break;
                }
                for (col, t) in &cells {
                    g.set(r, *col, t.clone());
                }
                r += 1;
            }
        }
        out.push(g.finish(name));
    }
    if out.is_empty() {
        return Err(not_a_workbook());
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// xls (BIFF8 / BIFF5 in a compound file)
// ---------------------------------------------------------------------------

/// The BIFF records the viewer reads.
mod rec {
    pub const BOF: u16 = 0x0809;
    pub const EOF: u16 = 0x000A;
    pub const BOUNDSHEET: u16 = 0x0085;
    pub const SST: u16 = 0x00FC;
    pub const CONTINUE: u16 = 0x003C;
    pub const LABELSST: u16 = 0x00FD;
    pub const LABEL: u16 = 0x0204;
    pub const RSTRING: u16 = 0x00D6;
    pub const NUMBER: u16 = 0x0203;
    pub const RK: u16 = 0x027E;
    pub const MULRK: u16 = 0x00BD;
    pub const BOOLERR: u16 = 0x0205;
    pub const FORMULA: u16 = 0x0006;
    pub const STRING: u16 = 0x0207;
    pub const FORMAT: u16 = 0x041E;
    pub const XF: u16 = 0x00E0;
    pub const DATEMODE: u16 = 0x0022;
    pub const CODEPAGE: u16 = 0x0042;
    pub const FILEPASS: u16 = 0x002F;
}

fn u16_at(b: &[u8], i: usize) -> u16 {
    b.get(i..i + 2)
        .map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}

fn u32_at(b: &[u8], i: usize) -> u32 {
    b.get(i..i + 4)
        .map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn f64_at(b: &[u8], i: usize) -> f64 {
    b.get(i..i + 8)
        .map_or(0.0, |s| f64::from_le_bytes(s.try_into().unwrap_or([0; 8])))
}

/// An RK number: 30 bits of a double's top or an integer, maybe ÷ 100.
fn rk(v: u32) -> f64 {
    let n = if v & 2 != 0 {
        ((v as i32) >> 2) as f64
    } else {
        f64::from_bits(((v & 0xFFFF_FFFC) as u64) << 32)
    };
    if v & 1 != 0 { n / 100.0 } else { n }
}

/// The records of a BIFF stream, CONTINUE records glued to the one before
/// (with their start offsets, for SST strings that cross them).
fn records(stream: &[u8]) -> Vec<(u16, Vec<u8>, Vec<usize>)> {
    let mut out: Vec<(u16, Vec<u8>, Vec<usize>)> = Vec::new();
    let mut i = 0;
    while i + 4 <= stream.len() {
        let kind = u16_at(stream, i);
        let len = u16_at(stream, i + 2) as usize;
        let body = stream.get(i + 4..i + 4 + len).unwrap_or(&[]).to_vec();
        i += 4 + len;
        if kind == rec::CONTINUE
            && let Some(last) = out.last_mut()
        {
            last.2.push(last.1.len());
            last.1.extend_from_slice(&body);
            continue;
        }
        out.push((kind, body, Vec::new()));
    }
    out
}

struct Biff {
    biff8: bool,
    codepage: &'static encoding_rs::Encoding,
}

impl Biff {
    /// A string with a 16-bit (or 8-bit) count at `i`; returns it and the next offset.
    fn string(&self, b: &[u8], i: usize, wide_len: bool, breaks: &[usize]) -> (String, usize) {
        let (n, mut at) = if wide_len {
            (u16_at(b, i) as usize, i + 2)
        } else {
            (b.get(i).copied().unwrap_or(0) as usize, i + 1)
        };
        if !self.biff8 {
            let bytes = b.get(at..at + n).unwrap_or(&[]);
            let (s, _, _) = self.codepage.decode(bytes);
            return (s.into_owned(), at + n);
        }
        let flags = b.get(at).copied().unwrap_or(0);
        at += 1;
        let runs = if flags & 0x08 != 0 {
            let r = u16_at(b, at) as usize;
            at += 2;
            r
        } else {
            0
        };
        let ext = if flags & 0x04 != 0 {
            let e = u32_at(b, at) as usize;
            at += 4;
            e
        } else {
            0
        };
        let mut wide = flags & 0x01 != 0;
        let mut s = String::with_capacity(n);
        let mut left = n;
        // the CONTINUE boundaries after the header, in order
        let mut next = breaks.partition_point(|b| *b <= at);
        while left > 0 && at < b.len() {
            // a CONTINUE boundary starts again with its own option byte
            if breaks.get(next) == Some(&at) {
                next += 1;
                wide = b[at] & 1 != 0;
                at += 1;
                continue;
            }
            if wide {
                let unit = u16_at(b, at);
                s.push(char::from_u32(unit as u32).unwrap_or('\u{fffd}'));
                at += 2;
            } else {
                s.push(b[at] as char);
                at += 1;
            }
            left -= 1;
        }
        (s, at + runs * 4 + ext)
    }
}

fn xls(path: &Path) -> Result<Vec<Sheet>, String> {
    let mut cf = cfb::open(path).map_err(|_| not_a_workbook())?;
    let mut stream = Vec::new();
    let name = if cf.exists("/Workbook") {
        "/Workbook"
    } else if cf.exists("/Book") {
        "/Book"
    } else {
        return Err(not_a_workbook());
    };
    cf.open_stream(name)
        .map_err(|e| e.to_string())?
        .take(PART_LIMIT)
        .read_to_end(&mut stream)
        .map_err(|e| e.to_string())?;
    biff_sheets(&stream)
}

/// The sheets of a BIFF workbook stream.
pub fn biff_sheets(stream: &[u8]) -> Result<Vec<Sheet>, String> {
    let recs = records(stream);
    let version = recs
        .first()
        .filter(|r| r.0 == rec::BOF || r.0 == 0x0409 || r.0 == 0x0209)
        .map_or(0, |r| u16_at(&r.1, 0));
    let mut biff = Biff {
        biff8: version == 0x0600,
        codepage: encoding_rs::WINDOWS_1252,
    };
    let mut date1904 = false;
    let mut formats: HashMap<u16, String> = HashMap::new();
    let mut xfs: Vec<u16> = Vec::new();
    let mut sst: Vec<String> = Vec::new();
    // (name, offset of its BOF in the stream)
    let mut bounds: Vec<(String, usize)> = Vec::new();
    // the workbook globals: up to the first EOF
    for (kind, body, breaks) in &recs {
        match *kind {
            rec::EOF => break,
            rec::FILEPASS => return Err("This workbook is protected with a password.".into()),
            rec::CODEPAGE => {
                let cp = u16_at(body, 0);
                biff.codepage = codepage(cp);
            }
            rec::DATEMODE => date1904 = u16_at(body, 0) == 1,
            rec::FORMAT => {
                let id = u16_at(body, 0);
                let (code, _) = biff.string(body, 2, biff.biff8, &[]);
                formats.insert(id, code);
            }
            rec::XF => xfs.push(u16_at(body, 2)),
            rec::BOUNDSHEET => {
                let at = u32_at(body, 0) as usize;
                let hidden_kind = body.get(5).copied().unwrap_or(0);
                let (name, _) = biff.string(body, 6, false, &[]);
                // worksheets and dialog sheets have cells; charts and macros none
                let _ = hidden_kind;
                bounds.push((name, at));
            }
            rec::SST if biff.biff8 => {
                let n = u32_at(body, 4) as usize;
                let mut at = 8;
                for _ in 0..n.min(10_000_000) {
                    if at >= body.len() {
                        break;
                    }
                    let (s, next) = biff.string(body, at, true, breaks);
                    sst.push(s);
                    at = next;
                }
            }
            _ => {}
        }
    }
    let format_of = |xf: u16| -> String {
        let id = xfs.get(xf as usize).copied().unwrap_or(0);
        formats
            .get(&id)
            .cloned()
            .or_else(|| numfmt::builtin(id as u32).map(str::to_string))
            .unwrap_or_else(|| "General".into())
    };
    let number = |xf: u16, v: f64| numfmt::format(&format_of(xf), v, date1904);
    let mut out = Vec::new();
    for (name, at) in bounds {
        let mut g = Grid::default();
        let mut pending_formula: Option<(usize, usize)> = None;
        let mut i = at;
        let mut first = true;
        while i + 4 <= stream.len() {
            let kind = u16_at(stream, i);
            let len = u16_at(stream, i + 2) as usize;
            let body = stream.get(i + 4..i + 4 + len).unwrap_or(&[]);
            i += 4 + len;
            if first {
                first = false;
                if kind != rec::BOF && kind != 0x0409 && kind != 0x0209 {
                    break;
                }
                continue;
            }
            let (r, c) = (u16_at(body, 0) as usize, u16_at(body, 2) as usize);
            let xf = u16_at(body, 4);
            match kind {
                rec::EOF => break,
                rec::LABELSST => {
                    let s = sst
                        .get(u32_at(body, 6) as usize)
                        .cloned()
                        .unwrap_or_default();
                    g.set(r, c, numfmt::format_text(&format_of(xf), &s));
                }
                rec::LABEL | rec::RSTRING => {
                    let (s, _) = biff.string(body, 6, true, &[]);
                    g.set(r, c, s);
                }
                rec::NUMBER => g.set(r, c, number(xf, f64_at(body, 6))),
                rec::RK => g.set(r, c, number(xf, rk(u32_at(body, 6)))),
                rec::MULRK => {
                    let last = u16_at(body, body.len().saturating_sub(2)) as usize;
                    for (k, col) in (c..=last).enumerate() {
                        let o = 4 + k * 6;
                        g.set(r, col, number(u16_at(body, o), rk(u32_at(body, o + 2))));
                    }
                }
                rec::BOOLERR => {
                    let v = body.get(6).copied().unwrap_or(0);
                    let text = if body.get(7) == Some(&1) {
                        error_text(v)
                    } else if v != 0 {
                        "TRUE".into()
                    } else {
                        "FALSE".into()
                    };
                    g.set(r, c, text);
                }
                rec::FORMULA => {
                    let res = body.get(6..14).unwrap_or(&[0; 8]);
                    if res[6] == 0xFF && res[7] == 0xFF {
                        match res[0] {
                            0 => pending_formula = Some((r, c)),
                            1 => g.set(r, c, if res[2] != 0 { "TRUE" } else { "FALSE" }.into()),
                            2 => g.set(r, c, error_text(res[2])),
                            _ => {}
                        }
                    } else {
                        g.set(r, c, number(xf, f64_at(body, 6)));
                    }
                }
                rec::STRING => {
                    if let Some((fr, fc)) = pending_formula.take() {
                        let (s, _) = biff.string(body, 0, true, &[]);
                        g.set(fr, fc, s);
                    }
                }
                _ => {}
            }
        }
        out.push(g.finish(name));
    }
    if out.is_empty() {
        return Err(not_a_workbook());
    }
    Ok(out)
}

fn error_text(code: u8) -> String {
    match code {
        0x00 => "#NULL!",
        0x07 => "#DIV/0!",
        0x0F => "#VALUE!",
        0x17 => "#REF!",
        0x1D => "#NAME?",
        0x24 => "#NUM!",
        0x2A => "#N/A",
        _ => "#ERR!",
    }
    .into()
}

fn codepage(cp: u16) -> &'static encoding_rs::Encoding {
    use encoding_rs::*;
    match cp {
        874 => WINDOWS_874,
        932 => SHIFT_JIS,
        936 => GBK,
        949 => EUC_KR,
        950 => BIG5,
        1250 => WINDOWS_1250,
        1251 => WINDOWS_1251,
        1253 => WINDOWS_1253,
        1254 => WINDOWS_1254,
        1255 => WINDOWS_1255,
        1256 => WINDOWS_1256,
        1257 => WINDOWS_1257,
        1258 => WINDOWS_1258,
        10000 => MACINTOSH,
        1200 => UTF_16LE,
        65001 => UTF_8,
        _ => WINDOWS_1252,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_lean_right() {
        for s in ["12", "-3.5", "1,234", "45%", "0.5"] {
            assert!(is_numeric(s), "{s}");
        }
        for s in ["", "-", "%", "12a", "1 2", "$5", "abc"] {
            assert!(!is_numeric(s), "{s}");
        }
    }

    #[test]
    fn cell_refs() {
        assert_eq!(cell_ref("A1"), Some((0, 0)));
        assert_eq!(cell_ref("B12"), Some((11, 1)));
        assert_eq!(cell_ref("AA3"), Some((2, 26)));
        assert_eq!(cell_ref("12"), None);
        assert_eq!(
            resolve("xl", "worksheets/sheet1.xml"),
            "xl/worksheets/sheet1.xml"
        );
        assert_eq!(
            resolve("xl", "/xl/sharedStrings.xml"),
            "xl/sharedStrings.xml"
        );
        assert_eq!(
            resolve("word", "../customXml/item1.xml"),
            "customXml/item1.xml"
        );
    }

    #[test]
    fn rk_numbers() {
        // integer 1234 ×4 + int flag
        assert_eq!(rk((1234 << 2) | 2), 1234.0);
        assert_eq!(rk((1234 << 2) | 3), 12.34);
        let bits = (1.5f64.to_bits() >> 32) as u32;
        assert_eq!(rk(bits), 1.5);
    }
}
