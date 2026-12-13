//! Word documents (DOCX) to HTML, for the HTML engine to lay out as pages —
//! the way 0.8.1's docx-preview drew them, so the same document looks the same:
//!
//! - one `<section class="docx">` per page, the page's size and margins from
//!   the section properties (`w:pgSz`, `w:pgMar`), its header and footer; a new
//!   page at a section break, an explicit page break (`w:br w:type="page"`,
//!   the paragraph split there) and `w:pageBreakBefore` — not where Word's
//!   layout happened to break (`lastRenderedPageBreak` is ignored, as
//!   docx-preview ignores it by default); a page is at least its height and
//!   grows with what it holds;
//! - paragraph properties on the `<p>` (alignment, indents, spacing, line
//!   height, shading, borders), run properties on its `<span>`s (font, size,
//!   bold, italic, underline, strike, colour, highlight, super/subscript, caps)
//!   — styles resolved through `basedOn`, the document defaults and the theme's
//!   fonts; the page's own font where the document sets none (docx-preview
//!   inherited the app's);
//! - lists from `numbering.xml` (decimal, letters, roman, bullets) with their
//!   counters, tables (grid widths, cell widths, spans, vertical merges,
//!   borders, shading, cell margins), pictures from the package as `data:`
//!   URLs (an external picture stays a link the engine's gate refuses),
//!   hyperlinks and bookmarks, footnotes at the foot of the page that cites
//!   them and endnotes after the last page, fields shown as their results,
//!   deletions left out (`renderChanges: false`).
//!
//! No JavaScript, no network: the converter reads the zip and writes a string.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::io::Read;
use std::path::Path;

use base64::Engine as _;

/// What the page around the document gives it (docx-preview inherited the
/// app's text): a family, a size and a line height in CSS px.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub family: String,
    pub font_px: f32,
    pub line_px: f32,
    /// A page's corners (`.docx-wrapper > section.docx { border-radius: slight }`).
    pub radius_px: f32,
}

impl Default for Page {
    fn default() -> Self {
        Page {
            family: "Geist".into(),
            font_px: 13.0,
            line_px: 18.0,
            radius_px: 4.0,
        }
    }
}

/// A converted document.
#[derive(Debug, Clone, Default)]
pub struct Html {
    pub html: String,
    /// Each page's size in CSS px (a page may grow taller with its content).
    pub pages: Vec<(f32, f32)>,
    /// The document's title (`docProps/core.xml`), when it has one.
    pub title: Option<String>,
}

const PX_PER_PT: f32 = 96.0 / 72.0;
/// The most of one part that is read (a crafted 4 GB part of a small zip is not).
const PARTS_LIMIT: u64 = 64 * 1024 * 1024;
/// The most picture bytes inlined into one document (as data: URLs); past it a
/// picture keeps its place, blank.
const IMAGE_BUDGET: usize = 64 * 1024 * 1024;

fn twips_pt(t: i64) -> f32 {
    t as f32 / 20.0
}

fn emu_pt(e: i64) -> f32 {
    e as f32 / 12700.0
}

// ---------------------------------------------------------------------------
// XML helpers
// ---------------------------------------------------------------------------

type Node<'a, 'i> = roxmltree::Node<'a, 'i>;

fn is_rel_ns(ns: Option<&str>) -> bool {
    ns.is_some_and(|n| n.contains("relationships"))
}

/// A `w:` attribute (any namespace but the relationships one).
fn a<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attributes()
        .find(|x| x.name() == name && !is_rel_ns(x.namespace()))
        .map(|x| x.value())
}

/// An `r:` attribute.
fn r<'a>(n: Node<'a, '_>, name: &str) -> Option<&'a str> {
    n.attributes()
        .find(|x| x.name() == name && is_rel_ns(x.namespace()))
        .map(|x| x.value())
}

fn child<'a, 'i>(n: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    n.children().find(|c| c.tag_name().name() == name)
}

fn children<'a, 'i: 'a>(n: Node<'a, 'i>, name: &'a str) -> impl Iterator<Item = Node<'a, 'i>> + 'a {
    n.children().filter(move |c| c.tag_name().name() == name)
}

fn num(v: Option<&str>) -> Option<i64> {
    let v = v?.trim();
    v.parse::<i64>()
        .ok()
        .or_else(|| v.parse::<f64>().ok().map(|f| f as i64))
}

/// `w:val` as an on/off (absent = on: `<w:b/>`).
fn on(n: Option<Node>) -> Option<bool> {
    n.map(|n| !matches!(a(n, "val"), Some("0" | "false" | "off" | "none")))
}

fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            c => o.push(c),
        }
    }
    o
}

fn hex_color(v: &str) -> Option<String> {
    let v = v.trim();
    (v.len() == 6 && v.chars().all(|c| c.is_ascii_hexdigit())).then(|| format!("#{v}"))
}

fn highlight_color(v: &str) -> Option<&'static str> {
    Some(match v {
        "yellow" => "yellow",
        "green" => "lime",
        "cyan" => "aqua",
        "magenta" => "fuchsia",
        "blue" => "blue",
        "red" => "red",
        "darkBlue" => "navy",
        "darkCyan" => "teal",
        "darkGreen" => "green",
        "darkMagenta" => "purple",
        "darkRed" => "maroon",
        "darkYellow" => "olive",
        "darkGray" => "gray",
        "lightGray" => "silver",
        "black" => "black",
        "white" => "white",
        _ => return None,
    })
}

/// A font family as CSS, with the metric-compatible faces Arch carries.
fn family_css(name: &str) -> String {
    let fallback = match name {
        "Calibri" => ", 'Carlito'",
        "Cambria" => ", 'Caladea'",
        "Arial" | "Helvetica" => ", 'Liberation Sans', 'Arimo'",
        "Times New Roman" | "Times" => ", 'Liberation Serif', 'Tinos'",
        "Courier New" | "Courier" => ", 'Liberation Mono', 'Cousine'",
        _ => "",
    };
    let generic = {
        let l = name.to_ascii_lowercase();
        if l.contains("mono") || l.contains("courier") || l.contains("consol") {
            "monospace"
        } else if l.contains("times")
            || l.contains("cambria")
            || l.contains("georgia")
            || l.contains("garamond")
            || l.contains("serif") && !l.contains("sans")
        {
            "serif"
        } else {
            "sans-serif"
        }
    };
    format!("'{}'{fallback}, {generic}", name.replace('\'', ""))
}

// ---------------------------------------------------------------------------
// Properties
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, PartialEq)]
struct RunProps {
    bold: Option<bool>,
    italic: Option<bool>,
    underline: Option<bool>,
    strike: Option<bool>,
    /// Half-points.
    size: Option<i64>,
    color: Option<String>,
    highlight: Option<String>,
    font: Option<String>,
    /// "superscript" / "subscript" / "baseline".
    valign: Option<String>,
    caps: Option<bool>,
    small_caps: Option<bool>,
    hidden: Option<bool>,
    /// Twips.
    spacing: Option<i64>,
}

impl RunProps {
    fn over(&mut self, o: &RunProps) {
        macro_rules! take {
            ($($f:ident),*) => { $( if o.$f.is_some() { self.$f = o.$f.clone(); } )* };
        }
        take!(
            bold, italic, underline, strike, size, color, highlight, font, valign, caps,
            small_caps, hidden, spacing
        );
    }

    fn css(&self, out: &mut String) {
        if self.bold == Some(true) {
            out.push_str("font-weight:bold;");
        } else if self.bold == Some(false) {
            out.push_str("font-weight:normal;");
        }
        if self.italic == Some(true) {
            out.push_str("font-style:italic;");
        }
        let mut deco = Vec::new();
        if self.underline == Some(true) {
            deco.push("underline");
        }
        if self.strike == Some(true) {
            deco.push("line-through");
        }
        if !deco.is_empty() {
            let _ = write!(out, "text-decoration:{};", deco.join(" "));
        }
        let mut size = self.size.map(|s| s as f32 / 2.0);
        if let Some(v) = &self.valign
            && v != "baseline"
        {
            let _ = write!(
                out,
                "vertical-align:{};",
                if v == "superscript" { "super" } else { "sub" }
            );
            size = Some(size.map_or(0.0, |s| s * 0.66));
            if size == Some(0.0) {
                out.push_str("font-size:smaller;");
                size = None;
            }
        }
        if let Some(s) = size {
            let _ = write!(out, "font-size:{s}pt;");
        }
        if let Some(c) = &self.color {
            let _ = write!(out, "color:{c};");
        }
        if let Some(h) = &self.highlight {
            let _ = write!(out, "background-color:{h};");
        }
        if let Some(f) = &self.font {
            let _ = write!(out, "font-family:{};", family_css(f));
        }
        if self.caps == Some(true) {
            out.push_str("text-transform:uppercase;");
        }
        if self.small_caps == Some(true) {
            out.push_str("font-variant:small-caps;");
        }
        if self.hidden == Some(true) {
            out.push_str("display:none;");
        }
        if let Some(sp) = self.spacing.filter(|s| *s != 0) {
            let _ = write!(out, "letter-spacing:{}pt;", twips_pt(sp));
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Border {
    width_pt: f32,
    style: &'static str,
    color: String,
}

impl Border {
    fn css(&self) -> String {
        if self.style == "none" {
            "none".into()
        } else {
            format!("{}pt {} {}", self.width_pt, self.style, self.color)
        }
    }
}

fn border(n: Node) -> Border {
    let val = a(n, "val").unwrap_or("single");
    let style = match val {
        "nil" | "none" => "none",
        "double" => "double",
        "dotted" => "dotted",
        "dashed" | "dashSmallGap" | "dotDash" | "dotDotDash" => "dashed",
        "inset" => "inset",
        "outset" => "outset",
        _ => "solid",
    };
    let sz = num(a(n, "sz")).unwrap_or(4);
    Border {
        width_pt: (sz as f32 / 8.0).max(0.25),
        style,
        color: a(n, "color")
            .and_then(hex_color)
            .unwrap_or_else(|| "black".into()),
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Borders {
    top: Option<Border>,
    left: Option<Border>,
    bottom: Option<Border>,
    right: Option<Border>,
    inside_h: Option<Border>,
    inside_v: Option<Border>,
}

impl Borders {
    fn read(n: Node) -> Borders {
        let get = |names: &[&str]| {
            n.children()
                .find(|c| names.contains(&c.tag_name().name()))
                .map(border)
        };
        Borders {
            top: get(&["top"]),
            left: get(&["left", "start"]),
            bottom: get(&["bottom"]),
            right: get(&["right", "end"]),
            inside_h: get(&["insideH"]),
            inside_v: get(&["insideV"]),
        }
    }

    fn over(&mut self, o: &Borders) {
        for (mine, theirs) in [
            (&mut self.top, &o.top),
            (&mut self.left, &o.left),
            (&mut self.bottom, &o.bottom),
            (&mut self.right, &o.right),
            (&mut self.inside_h, &o.inside_h),
            (&mut self.inside_v, &o.inside_v),
        ] {
            if theirs.is_some() {
                *mine = theirs.clone();
            }
        }
    }

    fn css(&self, out: &mut String) {
        for (side, b) in [
            ("top", &self.top),
            ("left", &self.left),
            ("bottom", &self.bottom),
            ("right", &self.right),
        ] {
            if let Some(b) = b {
                let _ = write!(out, "border-{side}:{};", b.css());
            }
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
struct ParaProps {
    align: Option<String>,
    left: Option<i64>,
    right: Option<i64>,
    first: Option<i64>,
    hanging: Option<i64>,
    before: Option<i64>,
    after: Option<i64>,
    /// (value, rule): 240ths of a line for "auto", twips otherwise.
    line: Option<(i64, String)>,
    num: Option<(String, usize)>,
    break_before: Option<bool>,
    shading: Option<String>,
    borders: Option<Borders>,
}

impl ParaProps {
    fn over(&mut self, o: &ParaProps) {
        macro_rules! take {
            ($($f:ident),*) => { $( if o.$f.is_some() { self.$f = o.$f.clone(); } )* };
        }
        take!(
            align,
            left,
            right,
            first,
            hanging,
            before,
            after,
            line,
            num,
            break_before,
            shading
        );
        if let Some(b) = &o.borders {
            self.borders.get_or_insert_with(Borders::default).over(b);
        }
    }

    fn css(&self, out: &mut String, list: bool) {
        if let Some(al) = &self.align {
            let v = match al.as_str() {
                "center" => "center",
                "right" | "end" => "right",
                "both" | "distribute" | "lowKashida" | "mediumKashida" | "highKashida" => "justify",
                _ => "left",
            };
            let _ = write!(out, "text-align:{v};");
        }
        let hanging = self.hanging.unwrap_or(0);
        let left = self.left.unwrap_or(0) - if list { hanging } else { 0 };
        if left != 0 {
            let _ = write!(out, "margin-left:{}pt;", twips_pt(left));
        }
        if let Some(rt) = self.right.filter(|v| *v != 0) {
            let _ = write!(out, "margin-right:{}pt;", twips_pt(rt));
        }
        if !list {
            let indent = self.first.unwrap_or(0) - hanging;
            if indent != 0 {
                let _ = write!(out, "text-indent:{}pt;", twips_pt(indent));
            }
        }
        if let Some(b) = self.before.filter(|v| *v != 0) {
            let _ = write!(out, "margin-top:{}pt;", twips_pt(b));
        }
        if let Some(b) = self.after.filter(|v| *v != 0) {
            let _ = write!(out, "margin-bottom:{}pt;", twips_pt(b));
        }
        if let Some((v, rule)) = &self.line {
            match rule.as_str() {
                "exact" | "atLeast" => {
                    let _ = write!(out, "line-height:{}pt;", twips_pt(*v));
                }
                _ => {
                    let _ = write!(out, "line-height:{};", *v as f32 / 240.0);
                }
            }
        }
        if let Some(s) = &self.shading {
            let _ = write!(out, "background-color:{s};");
        }
        if let Some(b) = &self.borders {
            b.css(out);
        }
    }
}

fn shading(n: Option<Node>) -> Option<String> {
    let n = n?;
    a(n, "fill").and_then(hex_color)
}

fn run_props(n: Option<Node>, theme: &Theme) -> RunProps {
    let Some(n) = n else {
        return RunProps::default();
    };
    let mut p = RunProps {
        bold: on(child(n, "b")),
        italic: on(child(n, "i")),
        strike: on(child(n, "strike")).or(on(child(n, "dstrike"))),
        caps: on(child(n, "caps")),
        small_caps: on(child(n, "smallCaps")),
        hidden: on(child(n, "vanish")),
        ..RunProps::default()
    };
    if let Some(u) = child(n, "u") {
        p.underline = Some(!matches!(a(u, "val"), Some("none" | "0")));
    }
    p.size = child(n, "sz").and_then(|s| num(a(s, "val")));
    p.color = child(n, "color")
        .and_then(|c| a(c, "val"))
        .and_then(hex_color);
    p.highlight = child(n, "highlight")
        .and_then(|h| a(h, "val"))
        .and_then(highlight_color)
        .map(str::to_string)
        .or_else(|| shading(child(n, "shd")));
    p.valign = child(n, "vertAlign")
        .and_then(|v| a(v, "val"))
        .map(str::to_string);
    p.spacing = child(n, "spacing").and_then(|s| num(a(s, "val")));
    if let Some(f) = child(n, "rFonts") {
        p.font = a(f, "ascii")
            .or_else(|| a(f, "hAnsi"))
            .map(str::to_string)
            .or_else(|| {
                a(f, "asciiTheme")
                    .or_else(|| a(f, "hAnsiTheme"))
                    .and_then(|t| theme.font(t))
            });
    }
    p
}

fn para_props(n: Option<Node>) -> ParaProps {
    let Some(n) = n else {
        return ParaProps::default();
    };
    let mut p = ParaProps {
        align: child(n, "jc").and_then(|j| a(j, "val")).map(str::to_string),
        break_before: on(child(n, "pageBreakBefore")),
        shading: shading(child(n, "shd")),
        borders: child(n, "pBdr").map(Borders::read),
        ..ParaProps::default()
    };
    if let Some(ind) = child(n, "ind") {
        p.left = num(a(ind, "left").or_else(|| a(ind, "start")));
        p.right = num(a(ind, "right").or_else(|| a(ind, "end")));
        p.first = num(a(ind, "firstLine"));
        p.hanging = num(a(ind, "hanging"));
    }
    if let Some(sp) = child(n, "spacing") {
        p.before = num(a(sp, "before"));
        p.after = num(a(sp, "after"));
        if let Some(l) = num(a(sp, "line")) {
            p.line = Some((l, a(sp, "lineRule").unwrap_or("auto").to_string()));
        }
    }
    if let Some(np) = child(n, "numPr") {
        let id = child(np, "numId")
            .and_then(|x| a(x, "val"))
            .map(str::to_string);
        let lvl = child(np, "ilvl")
            .and_then(|x| num(a(x, "val")))
            .unwrap_or(0)
            .clamp(0, 8) as usize;
        if let Some(id) = id {
            p.num = Some((id, lvl));
        }
    }
    p
}

#[derive(Debug, Clone, Default)]
struct TableProps {
    borders: Borders,
    /// Cell margins in twips: top, left, bottom, right.
    margins: [Option<i64>; 4],
}

/// The margins `o` sets, over `m`.
fn over_margins(m: &mut [Option<i64>; 4], o: &[Option<i64>; 4]) {
    for (mine, theirs) in m.iter_mut().zip(o) {
        if theirs.is_some() {
            *mine = *theirs;
        }
    }
}

fn margins(n: Node) -> [Option<i64>; 4] {
    let get = |names: &[&str]| {
        n.children()
            .find(|c| names.contains(&c.tag_name().name()))
            .and_then(|c| num(a(c, "w")))
    };
    [
        get(&["top"]),
        get(&["left", "start"]),
        get(&["bottom"]),
        get(&["right", "end"]),
    ]
}

// ---------------------------------------------------------------------------
// Styles, theme, numbering
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
struct Theme {
    major: Option<String>,
    minor: Option<String>,
}

impl Theme {
    fn font(&self, t: &str) -> Option<String> {
        if t.starts_with("major") {
            self.major.clone()
        } else if t.starts_with("minor") {
            self.minor.clone()
        } else {
            None
        }
    }
}

#[derive(Debug, Default, Clone)]
struct Style {
    based_on: Option<String>,
    ppr: ParaProps,
    rpr: RunProps,
    table: Option<TableProps>,
    name: String,
}

#[derive(Debug, Default)]
struct Styles {
    styles: HashMap<String, Style>,
    default_para: Option<String>,
    default_table: Option<String>,
    doc_ppr: ParaProps,
    doc_rpr: RunProps,
}

impl Styles {
    fn read(xml: Option<&str>, theme: &Theme) -> Styles {
        let mut s = Styles::default();
        let Some(doc) = xml.and_then(|x| crate::xml::parse(x).ok()) else {
            return s;
        };
        let root = doc.root_element();
        if let Some(dd) = child(root, "docDefaults") {
            s.doc_rpr = run_props(child(dd, "rPrDefault").and_then(|r| child(r, "rPr")), theme);
            s.doc_ppr = para_props(child(dd, "pPrDefault").and_then(|p| child(p, "pPr")));
        }
        for st in children(root, "style") {
            let Some(id) = a(st, "styleId") else { continue };
            let kind = a(st, "type").unwrap_or("paragraph");
            let default = matches!(a(st, "default"), Some("1" | "true"));
            if default && kind == "paragraph" {
                s.default_para = Some(id.to_string());
            }
            if default && kind == "table" {
                s.default_table = Some(id.to_string());
            }
            let table = (kind == "table").then(|| {
                let tp = child(st, "tblPr");
                TableProps {
                    borders: tp
                        .and_then(|t| child(t, "tblBorders"))
                        .map(Borders::read)
                        .unwrap_or_default(),
                    margins: tp
                        .and_then(|t| child(t, "tblCellMar"))
                        .map(margins)
                        .unwrap_or_default(),
                }
            });
            s.styles.insert(
                id.to_string(),
                Style {
                    based_on: child(st, "basedOn")
                        .and_then(|b| a(b, "val"))
                        .map(str::to_string),
                    ppr: para_props(child(st, "pPr")),
                    rpr: run_props(child(st, "rPr"), theme),
                    table,
                    name: child(st, "name")
                        .and_then(|n| a(n, "val"))
                        .unwrap_or("")
                        .to_string(),
                },
            );
        }
        s
    }

    /// A style and its ancestors, the farthest first.
    fn chain(&self, id: &str) -> Vec<&Style> {
        let mut out = Vec::new();
        let mut cur = Some(id.to_string());
        while let Some(c) = cur {
            let Some(st) = self.styles.get(&c) else { break };
            if out.len() > 16 {
                break;
            }
            out.push(st);
            cur = st.based_on.clone();
        }
        out.reverse();
        out
    }

    fn para(&self, id: Option<&str>) -> (ParaProps, RunProps) {
        let mut p = self.doc_ppr.clone();
        let mut r = RunProps::default();
        let id = id.or(self.default_para.as_deref());
        if let Some(id) = id {
            for st in self.chain(id) {
                p.over(&st.ppr);
                r.over(&st.rpr);
            }
        }
        (p, r)
    }

    fn run(&self, id: Option<&str>) -> RunProps {
        let mut r = RunProps::default();
        if let Some(id) = id {
            for st in self.chain(id) {
                r.over(&st.rpr);
            }
        }
        r
    }

    fn table(&self, id: Option<&str>) -> TableProps {
        let mut t = TableProps::default();
        let ids = [self.default_table.as_deref(), id];
        for id in ids.into_iter().flatten() {
            for st in self.chain(id) {
                if let Some(tp) = &st.table {
                    t.borders.over(&tp.borders);
                    over_margins(&mut t.margins, &tp.margins);
                }
            }
        }
        t
    }

    fn heading_level(&self, id: Option<&str>) -> Option<usize> {
        let st = self.styles.get(id?)?;
        let n = st.name.to_ascii_lowercase();
        n.strip_prefix("heading ")
            .and_then(|l| l.trim().parse().ok())
            .or_else(|| (n == "title").then_some(0))
    }
}

#[derive(Debug, Clone, Default)]
struct Level {
    format: String,
    text: String,
    start: i64,
    ppr: ParaProps,
    suffix: String,
}

#[derive(Debug, Default)]
struct Numbering {
    /// numId → (abstract id, level overrides of the start).
    nums: HashMap<String, (String, HashMap<usize, i64>)>,
    abstracts: HashMap<String, Vec<Level>>,
    /// Running counters per abstract list.
    counters: HashMap<String, [i64; 9]>,
    /// Lists whose overrides were applied once.
    started: HashMap<String, bool>,
}

impl Numbering {
    fn read(xml: Option<&str>) -> Numbering {
        let mut n = Numbering::default();
        let Some(doc) = xml.and_then(|x| crate::xml::parse(x).ok()) else {
            return n;
        };
        let root = doc.root_element();
        for ab in children(root, "abstractNum") {
            let Some(id) = a(ab, "abstractNumId") else {
                continue;
            };
            let mut levels = vec![Level::default(); 9];
            for lvl in children(ab, "lvl") {
                let i = num(a(lvl, "ilvl")).unwrap_or(0).clamp(0, 8) as usize;
                levels[i] = Level {
                    format: child(lvl, "numFmt")
                        .and_then(|f| a(f, "val"))
                        .unwrap_or("decimal")
                        .to_string(),
                    text: child(lvl, "lvlText")
                        .and_then(|t| a(t, "val"))
                        .unwrap_or("")
                        .to_string(),
                    start: child(lvl, "start")
                        .and_then(|s| num(a(s, "val")))
                        .unwrap_or(1),
                    ppr: para_props(child(lvl, "pPr")),
                    suffix: child(lvl, "suff")
                        .and_then(|s| a(s, "val"))
                        .unwrap_or("tab")
                        .to_string(),
                };
            }
            n.abstracts.insert(id.to_string(), levels);
        }
        for nm in children(root, "num") {
            let Some(id) = a(nm, "numId") else { continue };
            let Some(abs) = child(nm, "abstractNumId").and_then(|x| a(x, "val")) else {
                continue;
            };
            let mut over = HashMap::new();
            for o in children(nm, "lvlOverride") {
                if let (Some(l), Some(s)) = (
                    num(a(o, "ilvl")),
                    child(o, "startOverride").and_then(|s| num(a(s, "val"))),
                ) {
                    over.insert(l.clamp(0, 8) as usize, s);
                }
            }
            n.nums.insert(id.to_string(), (abs.to_string(), over));
        }
        n
    }

    fn level(&self, num_id: &str, lvl: usize) -> Option<&Level> {
        let (abs, _) = self.nums.get(num_id)?;
        self.abstracts.get(abs)?.get(lvl)
    }

    /// The next label of this list at this level ("1.", "a)", "•").
    fn next(&mut self, num_id: &str, lvl: usize) -> Option<String> {
        let (abs, over) = self.nums.get(num_id)?.clone();
        let levels = self.abstracts.get(&abs)?.clone();
        let level = levels.get(lvl)?;
        if level.format == "none" {
            return Some(String::new());
        }
        let first_time = !self.started.contains_key(num_id);
        self.started.insert(num_id.to_string(), true);
        let counters = self.counters.entry(abs.clone()).or_insert_with(|| {
            let mut c = [0; 9];
            for (i, l) in levels.iter().enumerate() {
                c[i] = l.start - 1;
            }
            c
        });
        if first_time {
            for (l, s) in &over {
                counters[*l] = s - 1;
            }
        }
        counters[lvl] += 1;
        for (i, l) in levels.iter().enumerate().skip(lvl + 1) {
            counters[i] = l.start - 1;
        }
        if level.format == "bullet" {
            return Some(bullet(&level.text));
        }
        let mut out = level.text.clone();
        for (i, l) in levels.iter().enumerate().take(lvl + 1) {
            let v = counters[i].max(levels[i].start);
            out = out.replace(&format!("%{}", i + 1), &number_as(v, &l.format));
        }
        Some(out)
    }
}

/// Symbol / Wingdings bullets in Unicode.
fn bullet(text: &str) -> String {
    text.chars()
        .map(|c| match c as u32 {
            0xF0B7 | 0xB7 => '•',
            0xF0A7 => '▪',
            0xF0A8 => '◦',
            0xF0D8 => '➢',
            0xF0FC => '✓',
            0xF076 => '❖',
            0xF06E => '■',
            0xF06F => '□',
            0xF071 => '❑',
            0xF0E0 => '→',
            0xF000..=0xF0FF => '•',
            _ => c,
        })
        .collect()
}

fn roman(mut v: i64) -> String {
    let table = [
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut s = String::new();
    for (n, r) in table {
        while v >= n {
            s.push_str(r);
            v -= n;
        }
    }
    s
}

fn letters(v: i64) -> String {
    // a…z, aa…zz (Word repeats the letter)
    if v <= 0 {
        return String::new();
    }
    let ch = (b'a' + ((v - 1) % 26) as u8) as char;
    ch.to_string().repeat(((v - 1) / 26 + 1) as usize)
}

fn number_as(v: i64, format: &str) -> String {
    match format {
        "lowerLetter" => letters(v),
        "upperLetter" => letters(v).to_uppercase(),
        "lowerRoman" => roman(v),
        "upperRoman" => roman(v).to_uppercase(),
        "decimalZero" => format!("{v:02}"),
        _ => v.to_string(),
    }
}

// ---------------------------------------------------------------------------
// The package
// ---------------------------------------------------------------------------

struct Package {
    zip: zip::ZipArchive<std::io::Cursor<Vec<u8>>>,
}

impl Package {
    fn text(&mut self, name: &str) -> Option<String> {
        let mut f = self.zip.by_name(name.trim_start_matches('/')).ok()?;
        let mut s = String::new();
        (&mut f).take(PARTS_LIMIT).read_to_string(&mut s).ok()?;
        Some(s)
    }

    fn bytes(&mut self, name: &str) -> Option<Vec<u8>> {
        let mut f = self.zip.by_name(name.trim_start_matches('/')).ok()?;
        let mut b = Vec::new();
        (&mut f).take(PARTS_LIMIT).read_to_end(&mut b).ok()?;
        Some(b)
    }

    /// A part's relationships: id → (type, target, external).
    fn rels(&mut self, part: &str) -> HashMap<String, (String, String, bool)> {
        let (dir, file) = part.rsplit_once('/').unwrap_or(("", part));
        let path = if dir.is_empty() {
            format!("_rels/{file}.rels")
        } else {
            format!("{dir}/_rels/{file}.rels")
        };
        let Some(text) = self.text(&path) else {
            return HashMap::new();
        };
        let Ok(doc) = crate::xml::parse(&text) else {
            return HashMap::new();
        };
        doc.descendants()
            .filter(|n| n.tag_name().name() == "Relationship")
            .filter_map(|n| {
                let external = n.attribute("TargetMode") == Some("External");
                let target = n.attribute("Target")?;
                Some((
                    n.attribute("Id")?.to_string(),
                    (
                        n.attribute("Type").unwrap_or("").to_string(),
                        if external {
                            target.to_string()
                        } else {
                            crate::sheet::resolve(dir, target)
                        },
                        external,
                    ),
                ))
            })
            .collect()
    }
}

fn mime_of(name: &str) -> Option<&'static str> {
    let ext = name.rsplit('.').next()?.to_ascii_lowercase();
    Some(match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" | "jpe" => "image/jpeg",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "tif" | "tiff" => "image/tiff",
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// The writer
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct SectionProps {
    width: f32,
    height: f32,
    /// top, right, bottom, left (pt)
    margin: [f32; 4],
    header_dist: f32,
    footer_dist: f32,
    header: Option<String>,
    footer: Option<String>,
    first_header: Option<String>,
    first_footer: Option<String>,
    title_page: bool,
}

fn section_props(n: Option<Node>, rels: &HashMap<String, (String, String, bool)>) -> SectionProps {
    // Letter in twips, Word's 1-inch margins
    let mut s = SectionProps {
        width: 612.0,
        height: 792.0,
        margin: [72.0; 4],
        header_dist: 36.0,
        footer_dist: 36.0,
        ..SectionProps::default()
    };
    let Some(n) = n else { return s };
    if let Some(sz) = child(n, "pgSz") {
        let (w, h) = (num(a(sz, "w")), num(a(sz, "h")));
        let landscape = a(sz, "orient") == Some("landscape");
        if let Some(w) = w {
            s.width = twips_pt(w);
        }
        if let Some(h) = h {
            s.height = twips_pt(h);
        }
        if landscape && s.height > s.width {
            std::mem::swap(&mut s.width, &mut s.height);
        }
    }
    if let Some(m) = child(n, "pgMar") {
        let g = |k: &str, d: f32| num(a(m, k)).map_or(d, twips_pt);
        s.margin = [
            g("top", 72.0).abs(),
            g("right", 72.0),
            g("bottom", 72.0).abs(),
            g("left", 72.0),
        ];
        s.header_dist = g("header", 36.0);
        s.footer_dist = g("footer", 36.0);
    }
    s.title_page = on(child(n, "titlePg")).unwrap_or(false);
    for (tag, slot_default, slot_first) in [("headerReference", 0, 1), ("footerReference", 2, 3)] {
        for h in children(n, tag) {
            let Some(target) = r(h, "id").and_then(|id| rels.get(id)).map(|x| x.1.clone()) else {
                continue;
            };
            let kind = a(h, "type").unwrap_or("default");
            let slot = match kind {
                "first" => slot_first,
                "default" => slot_default,
                _ => continue,
            };
            match slot {
                0 => s.header = Some(target),
                1 => s.first_header = Some(target),
                2 => s.footer = Some(target),
                _ => s.first_footer = Some(target),
            }
        }
    }
    s
}

struct Writer<'p> {
    pkg: &'p mut Package,
    styles: Styles,
    theme: Theme,
    numbering: Numbering,
    /// The document part's relationships.
    rels: HashMap<String, (String, String, bool)>,
    footnotes: HashMap<String, String>,
    endnotes: HashMap<String, String>,
    /// Footnotes cited on the page being written (numbered from 1 over the document).
    page_notes: Vec<(usize, String)>,
    note_no: usize,
    end_notes: Vec<(usize, String)>,
    end_no: usize,
    /// Pages written: (html, section props, page index in its section).
    pages: Vec<(String, SectionProps, usize)>,
    cur: String,
    cur_section: SectionProps,
    cur_index: usize,
    /// The current page has something on it.
    filled: bool,
    images: usize,
    /// Picture bytes inlined so far, and how many may be ([`IMAGE_BUDGET`]).
    image_bytes: usize,
    image_budget: usize,
}

/// A paragraph cut at its page breaks: the pieces (the first goes on the current page).
type Pieces = Vec<String>;

impl Writer<'_> {
    fn new_page(&mut self) {
        let html = std::mem::take(&mut self.cur);
        let notes = std::mem::take(&mut self.page_notes);
        let mut html = html;
        if !notes.is_empty() {
            html.push_str(&notes_html(&notes, "docx-footnotes"));
        }
        self.pages
            .push((html, self.cur_section.clone(), self.cur_index));
        self.cur_index += 1;
        self.filled = false;
    }

    fn blocks(&mut self, parent: Node, out_pieces: bool) -> Pieces {
        let mut pieces: Pieces = vec![String::new()];
        for n in parent.children() {
            match n.tag_name().name() {
                "p" => {
                    let ps = self.paragraph(n);
                    append(&mut pieces, ps);
                }
                "tbl" => {
                    let t = self.table(n);
                    pieces.last_mut().expect("a piece").push_str(&t);
                }
                "sdt" => {
                    if let Some(c) = child(n, "sdtContent") {
                        let ps = self.blocks(c, out_pieces);
                        append(&mut pieces, ps);
                    }
                }
                "customXml" | "smartTag" | "ins" => {
                    let ps = self.blocks(n, out_pieces);
                    append(&mut pieces, ps);
                }
                "AlternateContent" => {
                    if let Some(c) = child(n, "Choice").or_else(|| child(n, "Fallback")) {
                        let ps = self.blocks(c, out_pieces);
                        append(&mut pieces, ps);
                    }
                }
                "bookmarkStart" => {
                    if let Some(name) = a(n, "name") {
                        let _ = write!(
                            pieces.last_mut().expect("a piece"),
                            "<a id=\"{}\"></a>",
                            esc(name)
                        );
                    }
                }
                _ => {}
            }
        }
        if !out_pieces {
            let joined = pieces.join("");
            return vec![joined];
        }
        pieces
    }

    /// The body: sections and pages.
    fn body(&mut self, body: Node) {
        // the blocks of each section, its properties last
        let mut sections: Vec<(Vec<Node>, Option<Node>)> = vec![(Vec::new(), None)];
        for n in body.children().filter(|n| n.is_element()) {
            if n.tag_name().name() == "sectPr" {
                sections.last_mut().expect("a section").1 = Some(n);
                continue;
            }
            let ends = n.tag_name().name() == "p"
                && child(n, "pPr").and_then(|p| child(p, "sectPr")).is_some();
            sections.last_mut().expect("a section").0.push(n);
            if ends {
                let sp = child(n, "pPr").and_then(|p| child(p, "sectPr"));
                sections.last_mut().expect("a section").1 = sp;
                sections.push((Vec::new(), None));
            }
        }
        if sections.len() > 1
            && sections
                .last()
                .is_some_and(|s| s.0.is_empty() && s.1.is_none())
        {
            sections.pop();
        }
        let n_sections = sections.len();
        for (si, (blocks, props)) in sections.into_iter().enumerate() {
            let sp = section_props(props, &self.rels);
            if si > 0 {
                self.new_page();
            }
            self.cur_section = sp;
            self.cur_index = 0;
            for n in blocks {
                match n.tag_name().name() {
                    "p" => {
                        let pp = child(n, "pPr");
                        let style = pp
                            .and_then(|p| child(p, "pStyle"))
                            .and_then(|s| a(s, "val"));
                        let (sp, _) = self.styles.para(style);
                        let direct = para_props(pp);
                        let breaks = direct.break_before.or(sp.break_before) == Some(true);
                        if breaks && self.filled {
                            self.new_page();
                        }
                        let pieces = self.paragraph(n);
                        self.place(pieces);
                    }
                    "tbl" => {
                        let t = self.table(n);
                        self.cur.push_str(&t);
                        self.filled = true;
                    }
                    _ => {
                        let pieces = self.blocks_of(n);
                        self.place(pieces);
                    }
                }
            }
            if si + 1 == n_sections {
                // endnotes after the last page's text
                if !self.end_notes.is_empty() {
                    let notes = std::mem::take(&mut self.end_notes);
                    self.cur.push_str(&notes_html(&notes, "docx-endnotes"));
                }
                self.new_page();
            }
        }
    }

    fn blocks_of(&mut self, n: Node) -> Pieces {
        // a single non-paragraph block (sdt, customXml…) as its own parent
        let doc_like = n;
        match n.tag_name().name() {
            "sdt" => child(doc_like, "sdtContent")
                .map(|c| self.blocks(c, true))
                .unwrap_or_default(),
            "customXml" | "ins" => self.blocks(doc_like, true),
            "AlternateContent" => child(n, "Choice")
                .or_else(|| child(n, "Fallback"))
                .map(|c| self.blocks(c, true))
                .unwrap_or_default(),
            "bookmarkStart" => vec![
                a(n, "name")
                    .map(|name| format!("<a id=\"{}\"></a>", esc(name)))
                    .unwrap_or_default(),
            ],
            _ => Vec::new(),
        }
    }

    fn place(&mut self, pieces: Pieces) {
        for (i, p) in pieces.into_iter().enumerate() {
            if i > 0 {
                self.new_page();
            }
            if !p.is_empty() {
                self.cur.push_str(&p);
                self.filled = true;
            }
        }
    }

    fn paragraph(&mut self, p: Node) -> Pieces {
        let pp = child(p, "pPr");
        let style = pp
            .and_then(|x| child(x, "pStyle"))
            .and_then(|s| a(s, "val"));
        let (mut props, style_rpr) = self.styles.para(style);
        let direct = para_props(pp);
        let mut run_base = self.styles.doc_rpr.clone();
        run_base.over(&style_rpr);
        // a list's indents come from its level unless the paragraph says otherwise
        let numbered = direct.num.clone().or_else(|| props.num.clone());
        let mut label = None;
        if let Some((id, lvl)) = &numbered
            && id != "0"
            && let Some(level) = self.numbering.level(id, *lvl).cloned()
        {
            props.over(&level.ppr);
            label = self.numbering.next(id, *lvl).map(|t| (t, level.suffix));
        }
        props.over(&direct);
        let heading = self
            .styles
            .heading_level(style.or(self.styles.default_para.as_deref()));
        let list = label.is_some();
        let mut css = String::new();
        props.css(&mut css, list);
        let class = match heading {
            Some(0) => " class=\"docx-title\"",
            Some(_) => " class=\"docx-heading\"",
            None => "",
        };
        let open = |css: &str| {
            if css.is_empty() {
                format!("<p{class}>")
            } else {
                format!("<p{class} style=\"{css}\">")
            }
        };
        let mut pieces: Pieces = vec![String::new()];
        self.inline(p, &run_base, &mut pieces);
        let mut out: Pieces = Vec::new();
        for (i, body) in pieces.into_iter().enumerate() {
            let mut s = String::new();
            match (&label, i) {
                (Some((text, suffix)), 0) => {
                    let hang = twips_pt(props.hanging.unwrap_or(0).max(0));
                    s.push_str(&open(&format!("{css}display:flex;")));
                    let mut label_css = String::new();
                    let mut lr = run_base.clone();
                    lr.underline = None;
                    lr.css(&mut label_css);
                    let gap = if suffix == "nothing" {
                        ""
                    } else if suffix == "space" {
                        " "
                    } else {
                        "\u{a0}"
                    };
                    let _ = write!(
                        s,
                        "<span class=\"docx-num\" style=\"flex:none;min-width:{hang}pt;{label_css}\">{}{gap}</span><span style=\"flex:1 1 0;min-width:0;white-space:normal\">{body}</span></p>",
                        esc(text)
                    );
                }
                _ => {
                    s.push_str(&open(&css));
                    s.push_str(&body);
                    s.push_str("</p>");
                }
            }
            out.push(s);
        }
        out
    }

    /// The runs, links and fields of a paragraph (or of a hyperlink in one).
    fn inline(&mut self, n: Node, base: &RunProps, pieces: &mut Pieces) {
        for c in n.children() {
            match c.tag_name().name() {
                "r" => self.run(c, base, pieces),
                "hyperlink" => {
                    let href = r(c, "id")
                        .and_then(|id| self.rels.get(id))
                        .map(|x| x.1.clone())
                        .or_else(|| a(c, "anchor").map(|x| format!("#{x}")));
                    match href {
                        Some(h) => {
                            let _ = write!(
                                pieces.last_mut().expect("a piece"),
                                "<a href=\"{}\">",
                                esc(&h)
                            );
                            self.inline(c, base, pieces);
                            pieces.last_mut().expect("a piece").push_str("</a>");
                        }
                        None => self.inline(c, base, pieces),
                    }
                }
                "fldSimple" => {
                    let instr = a(c, "instr").unwrap_or("").trim().to_string();
                    let link = instr
                        .strip_prefix("HYPERLINK")
                        .map(|x| x.trim().trim_matches('"').to_string());
                    if let Some(h) = link {
                        let _ = write!(
                            pieces.last_mut().expect("a piece"),
                            "<a href=\"{}\">",
                            esc(&h)
                        );
                        self.inline(c, base, pieces);
                        pieces.last_mut().expect("a piece").push_str("</a>");
                    } else {
                        self.inline(c, base, pieces);
                    }
                }
                "ins" | "smartTag" | "customXml" => self.inline(c, base, pieces),
                "sdt" => {
                    if let Some(cc) = child(c, "sdtContent") {
                        self.inline(cc, base, pieces);
                    }
                }
                "bookmarkStart" => {
                    if let Some(name) = a(c, "name") {
                        let _ = write!(
                            pieces.last_mut().expect("a piece"),
                            "<a id=\"{}\"></a>",
                            esc(name)
                        );
                    }
                }
                "AlternateContent" => {
                    if let Some(x) = child(c, "Choice").or_else(|| child(c, "Fallback")) {
                        self.inline(x, base, pieces);
                    }
                }
                // deletions, comments, proofing marks: not shown
                _ => {}
            }
        }
    }

    fn run(&mut self, r_node: Node, base: &RunProps, pieces: &mut Pieces) {
        let rpr = child(r_node, "rPr");
        let rstyle = rpr
            .and_then(|x| child(x, "rStyle"))
            .and_then(|s| a(s, "val"));
        let mut props = base.clone();
        props.over(&self.styles.run(rstyle));
        props.over(&run_props(rpr, &self.theme));
        let mut css = String::new();
        props.css(&mut css);
        let open = if css.is_empty() {
            "<span>".to_string()
        } else {
            format!("<span style=\"{css}\">")
        };
        let mut text = String::new();
        let flush = |text: &mut String, pieces: &mut Pieces| {
            if !text.is_empty() {
                let cur = pieces.last_mut().expect("a piece");
                cur.push_str(&open);
                cur.push_str(&esc(text));
                cur.push_str("</span>");
                text.clear();
            }
        };
        for c in r_node.children() {
            match c.tag_name().name() {
                "t" => text.push_str(c.text().unwrap_or("")),
                "tab" | "ptab" => {
                    flush(&mut text, pieces);
                    pieces
                        .last_mut()
                        .expect("a piece")
                        .push_str("<span class=\"docx-tab\" style=\"display:inline-block;width:36pt\"></span>");
                }
                "br" | "cr" => {
                    flush(&mut text, pieces);
                    if a(c, "type") == Some("page") {
                        pieces.push(String::new());
                    } else {
                        pieces.last_mut().expect("a piece").push_str("<br>");
                    }
                }
                "noBreakHyphen" => text.push('\u{2011}'),
                "softHyphen" => text.push('\u{ad}'),
                "sym" => {
                    let ch = a(c, "char")
                        .and_then(|h| u32::from_str_radix(h, 16).ok())
                        .and_then(char::from_u32)
                        .map(|c| bullet(&c.to_string()))
                        .unwrap_or_default();
                    text.push_str(&ch);
                }
                "drawing" => {
                    flush(&mut text, pieces);
                    let img = self.drawing(c);
                    pieces.last_mut().expect("a piece").push_str(&img);
                }
                "pict" | "object" => {
                    flush(&mut text, pieces);
                    let img = self.vml(c);
                    pieces.last_mut().expect("a piece").push_str(&img);
                }
                "AlternateContent" => {
                    flush(&mut text, pieces);
                    if let Some(x) = child(c, "Choice").or_else(|| child(c, "Fallback")) {
                        for d in x.children() {
                            match d.tag_name().name() {
                                "drawing" => {
                                    let img = self.drawing(d);
                                    pieces.last_mut().expect("a piece").push_str(&img);
                                }
                                "pict" => {
                                    let img = self.vml(d);
                                    pieces.last_mut().expect("a piece").push_str(&img);
                                }
                                _ => {}
                            }
                        }
                    }
                }
                "footnoteReference" | "endnoteReference" => {
                    flush(&mut text, pieces);
                    let foot = c.tag_name().name() == "footnoteReference";
                    let Some(id) = a(c, "id") else { continue };
                    let body = if foot {
                        self.footnotes.get(id).cloned()
                    } else {
                        self.endnotes.get(id).cloned()
                    };
                    let Some(body) = body else { continue };
                    let n = if foot {
                        self.note_no += 1;
                        self.page_notes.push((self.note_no, body));
                        self.note_no
                    } else {
                        self.end_no += 1;
                        self.end_notes.push((self.end_no, body));
                        self.end_no
                    };
                    let _ = write!(
                        pieces.last_mut().expect("a piece"),
                        "<sup class=\"docx-noteref\">{n}</sup>"
                    );
                }
                // instrText, delText, fldChar, lastRenderedPageBreak…: nothing to show
                _ => {}
            }
        }
        flush(&mut text, pieces);
    }

    fn image(&mut self, rid: Option<&str>, w_pt: f32, h_pt: f32) -> String {
        let Some((_, target, external)) = rid.and_then(|id| self.rels.get(id)).cloned() else {
            return String::new();
        };
        let size = if w_pt > 0.0 && h_pt > 0.0 {
            format!(" style=\"width:{w_pt}pt;height:{h_pt}pt\"")
        } else {
            String::new()
        };
        if external {
            // a picture on the web: the engine's gate refuses it (no network)
            return format!("<img src=\"{}\"{size}>", esc(&target));
        }
        let Some(mime) = mime_of(&target) else {
            // EMF/WMF: nothing a page can draw (docx-preview drew nothing either)
            return format!(
                "<span style=\"display:inline-block;width:{w_pt}pt;height:{h_pt}pt\"></span>"
            );
        };
        let blank = || {
            format!("<span style=\"display:inline-block;width:{w_pt}pt;height:{h_pt}pt\"></span>")
        };
        if self.image_bytes >= self.image_budget {
            return blank();
        }
        let Some(bytes) = self.pkg.bytes(&target) else {
            return String::new();
        };
        if self.image_bytes + bytes.len() > self.image_budget {
            self.image_bytes = self.image_budget;
            return blank();
        }
        self.image_bytes += bytes.len();
        self.images += 1;
        let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
        format!("<img src=\"data:{mime};base64,{b64}\"{size}>")
    }

    fn drawing(&mut self, d: Node) -> String {
        let Some(holder) = d
            .children()
            .find(|c| matches!(c.tag_name().name(), "inline" | "anchor"))
        else {
            return String::new();
        };
        let (w, h) = child(holder, "extent")
            .map(|e| {
                (
                    emu_pt(num(a(e, "cx")).unwrap_or(0)),
                    emu_pt(num(a(e, "cy")).unwrap_or(0)),
                )
            })
            .unwrap_or((0.0, 0.0));
        let blip = holder
            .descendants()
            .find(|n| n.tag_name().name() == "blip")
            .and_then(|b| r(b, "embed").or_else(|| r(b, "link")));
        if blip.is_some() {
            let img = self.image(blip, w, h);
            if holder.tag_name().name() == "anchor" {
                // a floating picture: on its own line, as docx-preview placed it without wrapping
                return format!("<span style=\"display:block\">{img}</span>");
            }
            return img;
        }
        // a text box: its paragraphs in a block of the shape's size
        if let Some(tx) = holder
            .descendants()
            .find(|n| n.tag_name().name() == "txbxContent")
        {
            let inner = self.blocks(tx, false).join("");
            return format!(
                "<span style=\"display:inline-block;vertical-align:top;width:{w}pt;min-height:{h}pt\">{inner}</span>"
            );
        }
        String::new()
    }

    fn vml(&mut self, p: Node) -> String {
        let Some(img) = p.descendants().find(|n| n.tag_name().name() == "imagedata") else {
            if let Some(tx) = p
                .descendants()
                .find(|n| n.tag_name().name() == "txbxContent")
            {
                let inner = self.blocks(tx, false).join("");
                return format!("<span style=\"display:inline-block\">{inner}</span>");
            }
            return String::new();
        };
        let style = p
            .descendants()
            .find(|n| n.tag_name().name() == "shape")
            .and_then(|s| s.attribute("style"))
            .unwrap_or("");
        let dim = |k: &str| -> f32 {
            style
                .split(';')
                .find_map(|kv| {
                    let (key, v) = kv.split_once(':')?;
                    (key.trim() == k).then(|| {
                        let v = v.trim();
                        let n: f32 = v.trim_end_matches(char::is_alphabetic).parse().ok()?;
                        Some(if v.ends_with("in") {
                            n * 72.0
                        } else if v.ends_with("px") {
                            n * 0.75
                        } else {
                            n
                        })
                    })?
                })
                .unwrap_or(0.0)
        };
        let (w, h) = (dim("width"), dim("height"));
        self.image(r(img, "id"), w, h)
    }

    fn table(&mut self, t: Node) -> String {
        let tp = child(t, "tblPr");
        let style = tp
            .and_then(|x| child(x, "tblStyle"))
            .and_then(|s| a(s, "val"));
        let mut props = self.styles.table(style);
        if let Some(b) = tp.and_then(|x| child(x, "tblBorders")) {
            props.borders.over(&Borders::read(b));
        }
        if let Some(m) = tp.and_then(|x| child(x, "tblCellMar")) {
            let m = margins(m);
            over_margins(&mut props.margins, &m);
        }
        let grid: Vec<f32> = child(t, "tblGrid")
            .map(|g| {
                children(g, "gridCol")
                    .map(|c| twips_pt(num(a(c, "w")).unwrap_or(0)))
                    .collect()
            })
            .unwrap_or_default();
        let mut css = String::from("border-collapse:collapse;");
        if let Some(w) = tp.and_then(|x| child(x, "tblW")) {
            let v = num(a(w, "w")).unwrap_or(0);
            match a(w, "type") {
                Some("pct") => {
                    let pct = a(w, "w")
                        .filter(|x| x.ends_with('%'))
                        .and_then(|x| x.trim_end_matches('%').parse::<f32>().ok())
                        .unwrap_or(v as f32 / 50.0);
                    let _ = write!(css, "width:{pct}%;");
                }
                Some("dxa") if v > 0 => {
                    let _ = write!(css, "width:{}pt;", twips_pt(v));
                }
                _ => {}
            }
        }
        if let Some(jc) = tp.and_then(|x| child(x, "jc")).and_then(|j| a(j, "val")) {
            match jc {
                "center" => css.push_str("margin-left:auto;margin-right:auto;"),
                "right" | "end" => css.push_str("margin-left:auto;"),
                _ => {}
            }
        }
        if let Some(ind) = tp
            .and_then(|x| child(x, "tblInd"))
            .and_then(|i| num(a(i, "w")))
            .filter(|v| *v != 0)
        {
            let _ = write!(css, "margin-left:{}pt;", twips_pt(ind));
        }
        if tp
            .and_then(|x| child(x, "tblLayout"))
            .and_then(|l| a(l, "type"))
            == Some("fixed")
        {
            css.push_str("table-layout:fixed;");
        }
        let outer = Borders {
            top: props.borders.top.clone(),
            left: props.borders.left.clone(),
            bottom: props.borders.bottom.clone(),
            right: props.borders.right.clone(),
            ..Borders::default()
        };
        outer.css(&mut css);

        // rows: (cells as (grid col, span, vmerge, node)), with the rowspans worked out
        struct Cell<'a, 'i> {
            col: usize,
            span: usize,
            vmerge: Option<bool>,
            node: Node<'a, 'i>,
            rows: usize,
        }
        let mut rows: Vec<(Node, Vec<Cell>)> = Vec::new();
        for tr in t.children().filter(|n| n.tag_name().name() == "tr") {
            let before = child(tr, "trPr")
                .and_then(|p| child(p, "gridBefore"))
                .and_then(|g| num(a(g, "val")))
                .unwrap_or(0)
                .max(0) as usize;
            let mut col = before;
            let mut cells = Vec::new();
            let tcs = tr.children().flat_map(|c| match c.tag_name().name() {
                "tc" => vec![c],
                "sdt" => child(c, "sdtContent")
                    .map(|s| children(s, "tc").collect())
                    .unwrap_or_default(),
                _ => vec![],
            });
            for tc in tcs {
                let pr = child(tc, "tcPr");
                let span = pr
                    .and_then(|p| child(p, "gridSpan"))
                    .and_then(|g| num(a(g, "val")))
                    .unwrap_or(1)
                    .max(1) as usize;
                let vmerge = pr
                    .and_then(|p| child(p, "vMerge"))
                    .map(|v| a(v, "val") == Some("restart"));
                cells.push(Cell {
                    col,
                    span,
                    vmerge,
                    node: tc,
                    rows: 1,
                });
                col += span;
            }
            rows.push((tr, cells));
        }
        // a continued merge adds a row to the cell that started it
        for ri in 0..rows.len() {
            for ci in 0..rows[ri].1.len() {
                if rows[ri].1[ci].vmerge != Some(true) {
                    continue;
                }
                let col = rows[ri].1[ci].col;
                let mut extra = 0;
                for next in rows.iter().skip(ri + 1) {
                    if next
                        .1
                        .iter()
                        .any(|c| c.col == col && c.vmerge == Some(false))
                    {
                        extra += 1;
                    } else {
                        break;
                    }
                }
                rows[ri].1[ci].rows += extra;
            }
        }
        let mut html = format!("<table style=\"{css}\">");
        if !grid.is_empty() {
            html.push_str("<colgroup>");
            for w in &grid {
                let _ = write!(html, "<col style=\"width:{w}pt\">");
            }
            html.push_str("</colgroup>");
        }
        let n_rows = rows.len();
        for (ri, (tr, cells)) in rows.iter().enumerate() {
            let mut tr_css = String::new();
            if let Some(h) = child(*tr, "trPr")
                .and_then(|p| child(p, "trHeight"))
                .and_then(|h| num(a(h, "val")))
            {
                let _ = write!(tr_css, "height:{}pt;", twips_pt(h));
            }
            if tr_css.is_empty() {
                html.push_str("<tr>");
            } else {
                let _ = write!(html, "<tr style=\"{tr_css}\">");
            }
            let last_col = cells.iter().map(|c| c.col + c.span).max().unwrap_or(0);
            for cell in cells {
                if cell.vmerge == Some(false) {
                    continue;
                }
                let pr = child(cell.node, "tcPr");
                let mut c = String::new();
                // margins: the table's, then the cell's
                let mut m = props.margins;
                if let Some(cm) = pr.and_then(|p| child(p, "tcMar")) {
                    let cm = margins(cm);
                    over_margins(&mut m, &cm);
                }
                if m.iter().any(Option::is_some) {
                    let v = |k: usize| m[k].map_or(0.0, twips_pt);
                    let _ = write!(c, "padding:{}pt {}pt {}pt {}pt;", v(0), v(3), v(2), v(1));
                }
                // the inside lines between cells, the table's own at its edges
                let mut b = Borders {
                    top: if ri == 0 {
                        props.borders.top.clone()
                    } else {
                        props.borders.inside_h.clone()
                    },
                    bottom: if ri + cell.rows >= n_rows {
                        props.borders.bottom.clone()
                    } else {
                        props.borders.inside_h.clone()
                    },
                    left: if cell.col == 0 {
                        props.borders.left.clone()
                    } else {
                        props.borders.inside_v.clone()
                    },
                    right: if cell.col + cell.span >= last_col {
                        props.borders.right.clone()
                    } else {
                        props.borders.inside_v.clone()
                    },
                    ..Borders::default()
                };
                if let Some(tb) = pr.and_then(|p| child(p, "tcBorders")) {
                    b.over(&Borders::read(tb));
                }
                b.css(&mut c);
                if let Some(s) = shading(pr.and_then(|p| child(p, "shd"))) {
                    let _ = write!(c, "background-color:{s};");
                }
                if let Some(v) = pr
                    .and_then(|p| child(p, "vAlign"))
                    .and_then(|v| a(v, "val"))
                {
                    let v = match v {
                        "center" => "middle",
                        "bottom" => "bottom",
                        _ => "top",
                    };
                    let _ = write!(c, "vertical-align:{v};");
                }
                let width = pr.and_then(|p| child(p, "tcW")).and_then(|w| {
                    (a(w, "type") == Some("dxa"))
                        .then(|| num(a(w, "w")))
                        .flatten()
                        .filter(|v| *v > 0)
                        .map(twips_pt)
                });
                let width = width.or_else(|| {
                    let s: f32 = grid.iter().skip(cell.col).take(cell.span).sum();
                    (s > 0.0).then_some(s)
                });
                if let Some(w) = width {
                    let _ = write!(c, "width:{w}pt;");
                }
                let mut attrs = String::new();
                if cell.span > 1 {
                    let _ = write!(attrs, " colspan=\"{}\"", cell.span);
                }
                if cell.rows > 1 {
                    let _ = write!(attrs, " rowspan=\"{}\"", cell.rows);
                }
                if !c.is_empty() {
                    let _ = write!(attrs, " style=\"{c}\"");
                }
                let inner = self.blocks(cell.node, false).join("");
                let _ = write!(html, "<td{attrs}>{inner}</td>");
            }
            html.push_str("</tr>");
        }
        html.push_str("</table>");
        html
    }

    /// A header or footer part's blocks.
    fn part_blocks(&mut self, part: &str) -> String {
        let Some(xml) = self.pkg.text(part) else {
            return String::new();
        };
        let Ok(doc) = crate::xml::parse(&xml) else {
            return String::new();
        };
        // its pictures and links are its own part's relationships
        let rels = self.pkg.rels(part);
        let saved = std::mem::replace(&mut self.rels, rels);
        let notes = std::mem::take(&mut self.page_notes);
        let html = self.blocks(doc.root_element(), false).join("");
        self.page_notes = notes;
        self.rels = saved;
        html
    }
}

fn append(pieces: &mut Pieces, more: Pieces) {
    let mut it = more.into_iter();
    if let Some(first) = it.next() {
        pieces.last_mut().expect("a piece").push_str(&first);
    }
    pieces.extend(it);
}

fn notes_html(notes: &[(usize, String)], class: &str) -> String {
    let mut s = format!("<ol class=\"{class}\">");
    for (n, body) in notes {
        let _ = write!(s, "<li value=\"{n}\">{body}</li>");
    }
    s.push_str("</ol>");
    s
}

/// The notes of a footnotes/endnotes part, written once as HTML (by id).
fn notes_of(w: &mut Writer, part: Option<String>, tag: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Some(xml) = part.and_then(|p| w.pkg.text(&p)) else {
        return out;
    };
    let Ok(doc) = crate::xml::parse(&xml) else {
        return out;
    };
    for n in doc
        .root_element()
        .children()
        .filter(|n| n.tag_name().name() == tag)
    {
        if matches!(
            a(n, "type"),
            Some("separator" | "continuationSeparator" | "continuationNotice")
        ) {
            continue;
        }
        let Some(id) = a(n, "id") else { continue };
        let saved = std::mem::take(&mut w.page_notes);
        let html = w.blocks(n, false).join("");
        w.page_notes = saved;
        out.insert(id.to_string(), html);
    }
    out
}

/// The style sheet docx-preview gave every document (`renderDefaultStyle`),
/// the page's inherited text, and the port's page boxes.
fn base_css(page: &Page) -> String {
    format!(
        "html,body{{margin:0;padding:0;background:transparent}}\
body{{font-family:{family};font-size:{font}px;line-height:{line}px}}\
.docx-wrapper{{display:flex;flex-direction:column;align-items:flex-start}}\
section.docx{{box-sizing:border-box;display:flex;flex-direction:column;flex-wrap:nowrap;position:relative;overflow:hidden;background:white;color:black;flex:none;border-radius:{radius}px}}\
section.docx>article{{margin-bottom:auto;z-index:1}}\
section.docx>header,section.docx>footer{{z-index:1}}\
.docx table{{border-collapse:collapse}}\
.docx td,.docx th{{vertical-align:top;padding:1px}}\
.docx p{{margin:0;min-height:1em}}\
.docx span{{white-space:pre-wrap;overflow-wrap:break-word}}\
.docx a{{color:inherit;text-decoration:inherit}}\
.docx ol.docx-footnotes,.docx ol.docx-endnotes{{margin:0;padding-left:2em}}\
.docx img{{vertical-align:baseline}}",
        family = family_css(&page.family),
        font = page.font_px,
        line = page.line_px,
        radius = page.radius_px,
    )
}

/// Convert a DOCX file.
pub fn convert(path: &Path, page: &Page) -> Result<Html, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    convert_bytes(bytes, page)
}

/// Convert a DOCX from its bytes.
pub fn convert_bytes(bytes: Vec<u8>, page: &Page) -> Result<Html, String> {
    convert_bytes_budget(bytes, page, IMAGE_BUDGET)
}

/// [`convert_bytes`] with its own budget for inlined pictures (tests).
#[doc(hidden)]
pub fn convert_bytes_budget(
    bytes: Vec<u8>,
    page: &Page,
    image_budget: usize,
) -> Result<Html, String> {
    let zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
        .map_err(|_| "This file is not a Word document.".to_string())?;
    let mut pkg = Package { zip };
    let root_rels = pkg.rels("");
    let main = root_rels
        .values()
        .find(|(t, _, _)| t.ends_with("/officeDocument"))
        .map(|(_, p, _)| p.clone())
        .unwrap_or_else(|| "word/document.xml".into());
    let xml = pkg
        .text(&main)
        .ok_or_else(|| "This file is not a Word document.".to_string())?;
    let doc = crate::xml::parse(&xml).map_err(|e| {
        if e.contains("nested too deeply") {
            "This document is nested too deeply to show.".to_string()
        } else {
            format!("The document is damaged ({e}).")
        }
    })?;
    let rels = pkg.rels(&main);
    let find = |kind: &str| {
        rels.values()
            .find(|(t, _, _)| t.ends_with(kind))
            .map(|(_, p, _)| p.clone())
    };
    let theme = {
        let mut t = Theme::default();
        if let Some(x) = find("/theme").and_then(|p| pkg.text(&p))
            && let Ok(d) = crate::xml::parse(&x)
        {
            for (tag, slot) in [("majorFont", 0), ("minorFont", 1)] {
                let face = d
                    .descendants()
                    .find(|n| n.tag_name().name() == tag)
                    .and_then(|n| child(n, "latin"))
                    .and_then(|l| l.attribute("typeface"))
                    .filter(|f| !f.is_empty())
                    .map(str::to_string);
                if slot == 0 {
                    t.major = face;
                } else {
                    t.minor = face;
                }
            }
        }
        t
    };
    let styles_xml = find("/styles").and_then(|p| pkg.text(&p));
    let numbering_xml = find("/numbering").and_then(|p| pkg.text(&p));
    let footnotes_part = find("/footnotes");
    let endnotes_part = find("/endnotes");
    let title = pkg.text("docProps/core.xml").and_then(|x| {
        let d = crate::xml::parse(&x).ok()?;
        d.descendants()
            .find(|n| n.tag_name().name() == "title")
            .and_then(|n| n.text())
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_string)
    });
    let styles = Styles::read(styles_xml.as_deref(), &theme);
    let numbering = Numbering::read(numbering_xml.as_deref());
    let mut w = Writer {
        pkg: &mut pkg,
        styles,
        theme,
        numbering,
        rels,
        footnotes: HashMap::new(),
        endnotes: HashMap::new(),
        page_notes: Vec::new(),
        note_no: 0,
        end_notes: Vec::new(),
        end_no: 0,
        pages: Vec::new(),
        cur: String::new(),
        cur_section: SectionProps::default(),
        cur_index: 0,
        filled: false,
        images: 0,
        image_bytes: 0,
        image_budget,
    };
    w.footnotes = notes_of(&mut w, footnotes_part, "footnote");
    w.endnotes = notes_of(&mut w, endnotes_part, "endnote");
    let body = doc
        .root_element()
        .children()
        .find(|n| n.tag_name().name() == "body")
        .ok_or_else(|| "The document has no body.".to_string())?;
    w.body(body);

    let mut html = String::with_capacity(xml.len());
    let _ = write!(
        html,
        "<!DOCTYPE html><html><head><meta charset=\"utf-8\"><style>{}</style></head><body><div class=\"docx-wrapper\">",
        base_css(page)
    );
    let mut sizes = Vec::new();
    let pages = std::mem::take(&mut w.pages);
    for (content, sp, index) in pages {
        let [top, right, bottom, left] = sp.margin;
        let first = index == 0 && sp.title_page;
        let header = if first {
            sp.first_header.clone()
        } else {
            sp.header.clone()
        };
        let footer = if first {
            sp.first_footer.clone()
        } else {
            sp.footer.clone()
        };
        let _ = write!(
            html,
            "<section class=\"docx\" style=\"padding:{top}pt {right}pt {bottom}pt {left}pt;width:{}pt;min-height:{}pt\">",
            sp.width, sp.height
        );
        if let Some(h) = header {
            let inner = w.part_blocks(&h);
            let _ = write!(
                html,
                "<header style=\"margin-top:{}pt;min-height:{}pt\">{inner}</header>",
                sp.header_dist - top,
                (top - sp.header_dist).max(0.0)
            );
        }
        let _ = write!(html, "<article>{content}</article>");
        if let Some(f) = footer {
            let inner = w.part_blocks(&f);
            let _ = write!(
                html,
                "<footer style=\"margin-bottom:{}pt;min-height:{}pt\">{inner}</footer>",
                sp.footer_dist - bottom,
                (bottom - sp.footer_dist).max(0.0)
            );
        }
        html.push_str("</section>");
        sizes.push((sp.width * PX_PER_PT, sp.height * PX_PER_PT));
    }
    html.push_str("</div></body></html>");
    Ok(Html {
        html,
        pages: sizes,
        title,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(number_as(4, "lowerRoman"), "iv");
        assert_eq!(number_as(14, "upperRoman"), "XIV");
        assert_eq!(number_as(28, "lowerLetter"), "bb");
        assert_eq!(number_as(3, "upperLetter"), "C");
        assert_eq!(bullet("\u{f0b7}"), "•");
        assert_eq!(family_css("Calibri"), "'Calibri', 'Carlito', sans-serif");
        assert!(family_css("Times New Roman").ends_with("serif"));
    }
}
