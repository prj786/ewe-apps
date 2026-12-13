//! The reader: a book's sections parsed by Blitz (Stylo styles, Taffy lays
//! out, Parley shapes text), laid out into one tall column of the page's
//! width, cut into pages between lines, painted by vello_cpu into RGBA tiles.
//!
//! A Blitz document holds raw pointers (it is not `Send`): a [`Reader`] lives
//! and dies on one thread — the tab's book worker — keeps the last few laid-out
//! sections there, and answers with plain data ([`Laid`], [`Tile`], places).
//! One font collection per thread (`FontContext`): the system's fonts are
//! scanned once per worker, not per section.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use anyrender::ImageRenderer;
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{BaseDocument, DocumentConfig, LocalName, Node, NodeId, UserAgentStylesheet};
use blitz_html::HtmlDocument;
use blitz_traits::net::NetProvider;
use blitz_traits::shell::{ColorScheme, Viewport};

use crate::book::{Book, Info, Markup, OpenError, resolve};
use crate::cfi::{self, Cfi, Step};
use crate::gate::Gate;

/// How many laid-out sections a reader keeps (the one read and its neighbours).
const KEEP: usize = 3;

/// Paged or scrolled (`--flow=`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Flow {
    Paged,
    Scrolled,
}

/// The page colours (`THEMES` in EpubView.tsx), resolved (no "auto" here).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Paper {
    Light,
    Dark,
    Sepia,
}

impl Paper {
    /// Background, text, links — as 0.8.1 wrote them.
    pub fn colours(self) -> ([u8; 3], [u8; 3], [u8; 3]) {
        match self {
            Paper::Light => ([0xff, 0xff, 0xff], [0x1b, 0x1b, 0x1b], [0x1a, 0x5f, 0xb4]),
            Paper::Dark => ([0x1e, 0x1e, 0x1e], [0xe3, 0xe3, 0xe3], [0x99, 0xc1, 0xf1]),
            Paper::Sepia => ([0xf4, 0xec, 0xd8], [0x5b, 0x46, 0x36], [0x8b, 0x45, 0x13]),
        }
    }
}

fn css_colour(c: [u8; 3]) -> String {
    format!("rgb({}, {}, {})", c[0], c[1], c[2])
}

/// Everything a layout depends on.
#[derive(Debug, Clone, Copy)]
pub struct Look {
    pub flow: Flow,
    /// The column's width (CSS px).
    pub width: f32,
    /// Paged: a page's height; scrolled: the stage's (CSS px).
    pub height: f32,
    /// Paged: the tallest a picture may be.
    pub image_max: Option<f32>,
    /// The text size, % (`bookFont`).
    pub font: u32,
    pub paper: Paper,
    /// Device pixels per CSS px.
    pub scale: f32,
}

impl PartialEq for Look {
    fn eq(&self, o: &Look) -> bool {
        self.key() == o.key()
    }
}
impl Eq for Look {}
impl std::hash::Hash for Look {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.key().hash(h)
    }
}

impl Look {
    #[allow(clippy::type_complexity)]
    fn key(&self) -> (Flow, u32, u32, Option<u32>, u32, Paper, u32) {
        (
            self.flow,
            (self.width * 100.0).round() as u32,
            (self.height * 100.0).round() as u32,
            self.image_max.map(|m| (m * 100.0).round() as u32),
            self.font,
            self.paper,
            (self.scale * 100.0).round() as u32,
        )
    }

    /// The style the reader adds after the book's own (`bookCss` + what the
    /// paginator set on `html`, `body` and pictures): the book's styles win on
    /// layout; colours, the text size and the spacing are ours.
    pub fn css(&self) -> String {
        let (bg, fg, link) = self.paper.colours();
        let (bg, fg, link) = (css_colour(bg), css_colour(fg), css_colour(link));
        let scheme = if self.paper == Paper::Dark {
            "dark"
        } else {
            "light"
        };
        let font = self.font;
        let pictures = match self.image_max {
            Some(m) => format!(
                "img, svg, video {{ max-width: 100% !important; max-height: {m:.0}px !important; object-fit: contain; box-sizing: border-box; }}"
            ),
            None => "img, svg, video { max-width: 100% !important; object-fit: contain; }".into(),
        };
        format!(
            r#"@namespace epub "http://www.idpf.org/2007/ops";
html {{ color-scheme: {scheme}; }}
html, body {{ background: {bg} !important; color: {fg} !important; }}
body {{ font-size: {font}% !important; }}
a:link, a:visited {{ color: {link}; }}
p, li, blockquote, dd {{ line-height: 1.5; hyphens: auto; widows: 2; orphans: 2; }}
[align="left"] {{ text-align: left; }} [align="right"] {{ text-align: right; }} [align="center"] {{ text-align: center; }}
pre {{ white-space: pre-wrap !important; }}
{pictures}
aside[epub|type~="footnote"], aside[epub|type~="endnote"], aside[epub|type~="note"], aside[epub|type~="rearnote"] {{ display: none; }}
html:root {{ box-sizing: border-box !important; padding: 0 !important; margin: 0 !important; border: 0 !important; width: auto !important; height: auto !important; max-width: none !important; max-height: none !important; min-width: 0 !important; min-height: 0 !important; overflow-wrap: break-word !important; position: static !important; }}
html:root > body {{ max-width: none !important; max-height: none !important; margin: 0 !important; }}
"#
        )
    }
}

/// Where a link goes.
#[derive(Debug, Clone, PartialEq)]
pub enum LinkTo {
    /// A place in the book: the section and the fragment.
    Section(usize, Option<String>),
    /// A web page or an e-mail (`http`, `https`, `mailto`).
    Web(String),
    /// A note the book hides (a footnote): its words.
    Note(String),
    /// Somewhere this reader does not go (a picture, a file outside the book).
    Nowhere,
}

/// A link's box in CSS px from the top of the section.
#[derive(Debug, Clone, PartialEq)]
pub struct LinkBox {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub to: LinkTo,
}

/// One section laid out.
#[derive(Debug, Clone, PartialEq)]
pub struct Laid {
    pub section: usize,
    /// The column's height (CSS px).
    pub height: f32,
    /// Paged: each page's `[start, end)` down the column; scrolled: one.
    pub pages: Vec<(f32, f32)>,
    pub links: Vec<LinkBox>,
    /// The contents' fragments in this section → where they are.
    pub anchors: HashMap<String, f32>,
}

impl Laid {
    /// The page holding `y`.
    pub fn page_at(&self, y: f32) -> usize {
        self.pages
            .iter()
            .rposition(|(s, _)| *s <= y + 0.5)
            .unwrap_or(0)
    }

    pub fn link_at(&self, x: f32, y: f32) -> Option<&LinkTo> {
        self.links
            .iter()
            .find(|l| x >= l.x && x < l.x + l.w && y >= l.y && y < l.y + l.h)
            .map(|l| &l.to)
    }
}

/// A painted stretch of a section: `width` × `height` device pixels, RGBA8.
#[derive(Clone)]
pub struct Tile {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl std::fmt::Debug for Tile {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Tile({}×{})", self.width, self.height)
    }
}

/// Where to go in a section.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    Start,
    End,
    /// `#id` (or a contents entry's mark in an FB2).
    Fragment(String),
    Cfi(Cfi),
}

/// What a target turned out to be.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    /// This far down the section (CSS px).
    At(f32),
    /// A hidden note: its words (the section is not left).
    Note(String),
}

/// A stretch the page cutter must not split: a line of text, a picture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Atom {
    pub top: f32,
    pub bottom: f32,
    /// A heading's line: it goes to the next page with what follows it.
    pub keep_next: bool,
}

/// Cut a column `total` tall into pages at most `page` tall, between atoms:
/// a line or a picture that would cross a page's bottom starts the next page
/// (one taller than a page is cut); a heading is not left alone at a bottom;
/// the space after a cut (a paragraph's margin) is not carried over.
pub fn paginate(atoms: &[Atom], total: f32, page: f32) -> Vec<(f32, f32)> {
    let page = page.max(16.0);
    let mut sorted: Vec<Atom> = atoms.iter().copied().filter(|a| a.bottom > a.top).collect();
    sorted.sort_by(|a, b| a.top.total_cmp(&b.top));
    let mut pages = Vec::new();
    let mut start = 0.0f32;
    let mut guard = 0;
    while start < total - 0.5 && guard < 100_000 {
        guard += 1;
        let limit = start + page;
        if limit >= total {
            pages.push((start, total));
            break;
        }
        let mut cut = limit;
        // move the cut up to the top of anything it would split, until nothing is split
        for _ in 0..64 {
            let crossing = sorted
                .iter()
                .filter(|a| a.top < cut - 0.01 && a.bottom > cut + 0.01 && a.top > start + 0.5)
                .map(|a| a.top)
                .fold(f32::INFINITY, f32::min);
            if crossing.is_finite() {
                cut = crossing;
            } else {
                break;
            }
        }
        // keep a heading with what follows it
        if let Some(last) = sorted
            .iter()
            .filter(|a| a.bottom <= cut + 0.01 && a.top >= start)
            .max_by(|a, b| a.bottom.total_cmp(&b.bottom))
            && last.keep_next
            && last.top > start + page * 0.25
        {
            let heading_top = sorted
                .iter()
                .filter(|a| a.keep_next && a.bottom <= cut + 0.01 && a.top >= start)
                .filter(|a| a.bottom >= last.top - 0.01)
                .map(|a| a.top)
                .fold(last.top, f32::min);
            cut = heading_top;
        }
        if cut <= start + 0.5 {
            cut = limit;
        }
        pages.push((start, cut));
        // the next page starts at the first thing at or after the cut
        let next = sorted
            .iter()
            .filter(|a| a.bottom > cut + 0.01)
            .map(|a| a.top.max(cut))
            .fold(f32::INFINITY, f32::min);
        start = if next.is_finite() { next } else { total };
    }
    if pages.is_empty() {
        pages.push((0.0, total.max(1.0)));
    }
    pages
}

/// A line's or a picture's owner, for the place at a page's top.
#[derive(Debug, Clone, Copy)]
enum Owner {
    Line { root: NodeId, line: usize },
    Block(NodeId),
}

struct Doc {
    section: usize,
    look: Look,
    html: HtmlDocument,
    laid: Arc<Laid>,
    atoms: Vec<(Atom, Owner)>,
    used: u64,
}

thread_local! {
    static FONTS: blitz_dom::FontContext = blitz_dom::FontContext::default();
}

/// What WebKitGTK assumes and Blitz does not: text without a `font-family` is
/// sans-serif (`WebKitSettings:default-font-family`), as 0.8.1 showed it.
fn webkit_defaults() -> UserAgentStylesheet {
    static SHEET: std::sync::LazyLock<UserAgentStylesheet> = std::sync::LazyLock::new(|| {
        UserAgentStylesheet::parse("html { font-family: sans-serif; }")
    });
    SHEET.clone()
}

/// A book open on this thread.
pub struct Reader {
    book: Book,
    gate: Arc<Gate>,
    docs: Vec<Doc>,
    tick: u64,
}

impl std::fmt::Debug for Reader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Reader({} sections)", self.book.info.sections.len())
    }
}

impl Reader {
    pub fn open(path: &Path) -> Result<Reader, OpenError> {
        let book = Book::open(path)?;
        Ok(Reader::new(book))
    }

    pub fn new(book: Book) -> Reader {
        let gate = Arc::new(Gate::new(book.store.clone(), Arc::new(book.fonts.clone())));
        Reader {
            book,
            gate,
            docs: Vec::new(),
            tick: 0,
        }
    }

    pub fn info(&self) -> &Info {
        &self.book.info
    }

    /// What the gate refused so far (every URL that tried to leave the book).
    pub fn refused(&self) -> Vec<String> {
        self.gate.refused()
    }

    /// Requests answered from the book (or `data:`) so far.
    pub fn answered(&self) -> usize {
        self.gate.answered()
    }

    /// Drop the laid-out sections (a new look makes them useless).
    pub fn forget(&mut self, keep: &Look) {
        self.docs.retain(|d| d.look == *keep);
    }

    fn doc(&mut self, section: usize, look: &Look) -> Result<usize, String> {
        self.tick += 1;
        if let Some(i) = self
            .docs
            .iter()
            .position(|d| d.section == section && d.look == *look)
        {
            self.docs[i].used = self.tick;
            return Ok(i);
        }
        let doc = self.build(section, look)?;
        if self.docs.len() >= KEEP
            && let Some(old) = self
                .docs
                .iter()
                .enumerate()
                .min_by_key(|(_, d)| d.used)
                .map(|(i, _)| i)
        {
            self.docs.swap_remove(old);
        }
        self.docs.push(doc);
        Ok(self.docs.len() - 1)
    }

    fn build(&mut self, section: usize, look: &Look) -> Result<Doc, String> {
        let info = &self.book.info;
        let sec = info
            .sections
            .get(section)
            .ok_or_else(|| "There is no such part of the book.".to_string())?;
        let bytes = self
            .book
            .store
            .read(&sec.path)
            .ok_or_else(|| format!("{} is missing from the book.", sec.path))?;
        let text = crate::xml::decode(&bytes);
        let text = with_style(&text, &look.css(), sec.markup);
        let scale = look.scale.max(0.5);
        let pw = (look.width * scale).round().max(1.0) as u32;
        let ph = (look.height * scale).round().max(1.0) as u32;
        let scheme = if look.paper == Paper::Dark {
            ColorScheme::Dark
        } else {
            ColorScheme::Light
        };
        let config = DocumentConfig {
            viewport: Some(Viewport::new(pw, ph, scale, scheme)),
            base_url: info.url_of(section).map(|u| u.to_string()),
            net_provider: Some(self.gate.clone() as Arc<dyn NetProvider>),
            font_ctx: Some(FONTS.with(|f| f.clone())),
            ua_stylesheets: vec![UserAgentStylesheet::default_sheet(), webkit_defaults()],
            ..Default::default()
        };
        let mut html = match sec.markup {
            Markup::Xhtml => HtmlDocument::from_xml(&text, config),
            Markup::Html => HtmlDocument::from_html(&text, config),
        };
        // the gate answers at once: the resources are queued, resolving takes them in
        {
            let base: &mut BaseDocument = &mut html;
            base.resolve_at_time_origin();
            for _ in 0..4 {
                base.handle_messages();
                base.resolve_at_frame_time();
                if !base.has_pending_critical_resources() {
                    break;
                }
            }
        }
        let base: &BaseDocument = &html;
        let height = base.root_element().final_layout().size.height.max(1.0);
        let atoms = collect_atoms(base);
        let pages = match look.flow {
            Flow::Paged => {
                let only: Vec<Atom> = atoms.iter().map(|(a, _)| *a).collect();
                paginate(&only, height, look.height)
            }
            Flow::Scrolled => vec![(0.0, height)],
        };
        let links = collect_links(base, info, section);
        let anchors = info
            .toc_flat()
            .into_iter()
            .filter_map(|(_, t)| t.target.as_ref())
            .filter(|(s, f)| *s == section && f.is_some())
            .filter_map(|(_, f)| {
                let f = f.as_ref()?;
                let y = fragment_node(base, f).and_then(|n| node_top(base, n))?;
                Some((f.clone(), y))
            })
            .collect();
        Ok(Doc {
            section,
            look: *look,
            laid: Arc::new(Laid {
                section,
                height,
                pages,
                links,
                anchors,
            }),
            atoms,
            html,
            used: self.tick,
        })
    }

    /// Lay `section` out (or find it laid out).
    pub fn layout(&mut self, section: usize, look: &Look) -> Result<Arc<Laid>, String> {
        let i = self.doc(section, look)?;
        Ok(self.docs[i].laid.clone())
    }

    /// Paint `height` CSS px of `section` from `top` down.
    pub fn paint(&mut self, section: usize, look: &Look, top: f32, height: f32) -> Option<Tile> {
        let i = self.doc(section, look).ok()?;
        let scale = look.scale.max(0.5);
        let pw = (look.width * scale).round().max(1.0) as u32;
        let ph = (height * scale).round().max(1.0) as u32;
        let base: &mut BaseDocument = &mut self.docs[i].html;
        base.set_viewport_scroll(blitz_dom::Point {
            x: 0.0,
            y: f64::from(top),
        });
        let mut renderer = VelloCpuImageRenderer::new(pw, ph);
        let mut rgba = Vec::with_capacity((pw * ph * 4) as usize);
        renderer.render_to_vec(
            |scene| blitz_paint::paint_scene(scene, base, f64::from(scale), pw, ph, 0, 0),
            &mut rgba,
        );
        base.set_viewport_scroll(blitz_dom::Point { x: 0.0, y: 0.0 });
        Some(Tile {
            width: pw,
            height: ph,
            rgba,
        })
    }

    /// Where `target` is in `section`.
    pub fn locate(&mut self, section: usize, look: &Look, target: &Target) -> Option<Place> {
        let i = self.doc(section, look).ok()?;
        let d = &self.docs[i];
        let base: &BaseDocument = &d.html;
        match target {
            Target::Start => Some(Place::At(0.0)),
            Target::End => Some(Place::At(d.laid.pages.last().map_or(0.0, |(s, _)| *s))),
            Target::Fragment(f) => {
                let n = fragment_node(base, f)?;
                if hidden(base, n) {
                    let words = crate::xml::squash(&base.get_node(n)?.text_content());
                    return Some(Place::Note(clip(&words, 600)));
                }
                Some(Place::At(node_top(base, n).unwrap_or(0.0)))
            }
            Target::Cfi(c) => Some(Place::At(cfi_y(base, c).unwrap_or(0.0))),
        }
    }

    /// The place at `y` down `section` as a CFI (0.8.1 reads it too).
    pub fn cfi_at(&mut self, section: usize, look: &Look, y: f32) -> Option<String> {
        let i = self.doc(section, look).ok()?;
        let d = &self.docs[i];
        let base: &BaseDocument = &d.html;
        // the first line or picture at or below y
        let (_, owner) = d
            .atoms
            .iter()
            .filter(|(a, _)| a.bottom > y + 0.5)
            .min_by(|(a, _), (b, _)| a.top.total_cmp(&b.top))?;
        let (node, offset) = match *owner {
            Owner::Block(n) => (n, None),
            Owner::Line { root, line } => {
                let r = base.get_node(root)?;
                let tl = r.element_data()?.inline_layout_data.as_ref()?;
                let start = tl.layout.lines().nth(line)?.text_range().start;
                match tl
                    .offset_map
                    .source_position(start, parley_web::Affinity::Downstream)
                {
                    Some((n, off)) => (n, Some(off)),
                    None => (root, None),
                }
            }
        };
        let (steps, offset) = cfi_path(base, node, offset)?;
        let sec = self.book.info.sections.get(section)?;
        Some(cfi::write(
            self.book.info.spine_step,
            section,
            sec.itemref_id.as_deref(),
            &steps,
            offset,
        ))
    }
}

fn clip(s: &str, n: usize) -> String {
    if s.chars().count() <= n {
        return s.to_string();
    }
    let mut out: String = s.chars().take(n).collect();
    out.push('…');
    out
}

/// The book's markup with our `<style>` after its own (before `</head>`).
fn with_style(text: &str, css: &str, markup: Markup) -> String {
    let style = match markup {
        Markup::Xhtml => format!("<style type=\"text/css\">{css}</style>"),
        Markup::Html => format!("<style>{css}</style>"),
    };
    let lower = text.to_ascii_lowercase();
    let insert = |at: usize, what: &str, skip: usize| {
        let mut out = String::with_capacity(text.len() + what.len());
        out.push_str(&text[..at]);
        out.push_str(what);
        out.push_str(&text[at + skip..]);
        out
    };
    if let Some(at) = lower.find("</head") {
        return insert(at, &style, 0);
    }
    // an empty `<head/>`: open it (a new element would move the body's place in a CFI)
    if let Some(at) = lower.find("<head")
        && lower[at + 5..].starts_with(|c: char| c == '/' || c == '>' || c.is_whitespace())
        && let Some(end) = lower[at..].find('>').map(|e| at + e)
        && lower[..end].ends_with('/')
    {
        let open = format!("{}>{style}</head>", text[at..end - 1].trim_end());
        return insert(at, &open, end + 1 - at);
    }
    // no head: after everything in the body (last in the cascade, no place moved)
    if let Some(at) = lower.rfind("</body") {
        return insert(at, &style, 0);
    }
    text.to_string()
}

fn layout_kids(n: &Node) -> Vec<NodeId> {
    match n.layout_children.borrow().as_ref() {
        Some(k) => k.iter().copied().collect(),
        None => n.children.iter().copied().collect(),
    }
}

fn tag(n: &Node) -> Option<&str> {
    n.element_data().map(|e| &*e.name.local)
}

const BLOCKS: &[&str] = &[
    "img", "svg", "video", "canvas", "object", "embed", "iframe", "hr", "tr", "math",
];

/// Every line of text and every picture-like box, with what owns it.
fn collect_atoms(doc: &BaseDocument) -> Vec<(Atom, Owner)> {
    let mut out = Vec::new();
    let Some(root) = doc.try_root_element() else {
        return out;
    };
    let mut stack = vec![(root.id, false)];
    while let Some((id, heading)) = stack.pop() {
        let Some(node) = doc.get_node(id) else {
            continue;
        };
        let name = tag(node);
        let heading = heading || matches!(name, Some("h1" | "h2" | "h3" | "h4" | "h5" | "h6"));
        if let Some(tl) = node
            .element_data()
            .and_then(|e| e.inline_layout_data.as_ref())
        {
            let pos = node.absolute_position(0.0, 0.0);
            let ul = node.unrounded_layout();
            let origin = pos.y + ul.padding.top + ul.border.top + tl.block_offset;
            let scale = tl.layout.scale().max(0.01);
            for (i, line) in tl.layout.lines().enumerate() {
                let m = line.metrics();
                out.push((
                    Atom {
                        top: origin + m.block_min_coord / scale,
                        bottom: origin + m.block_max_coord / scale,
                        keep_next: heading,
                    },
                    Owner::Line { root: id, line: i },
                ));
            }
        } else if name.is_some_and(|n| BLOCKS.contains(&n)) {
            let pos = node.absolute_position(0.0, 0.0);
            let h = node.final_layout().size.height;
            if h > 0.0 {
                out.push((
                    Atom {
                        top: pos.y,
                        bottom: pos.y + h,
                        keep_next: false,
                    },
                    Owner::Block(id),
                ));
            }
        }
        for k in layout_kids(node).into_iter().rev() {
            stack.push((k, heading));
        }
    }
    out
}

/// The element a fragment names: an `id`, a named anchor, or an FB2
/// contents mark (`data-foliate-id`).
fn fragment_node(doc: &BaseDocument, f: &str) -> Option<NodeId> {
    if let Some(n) = doc.get_fragment_target(f) {
        return Some(n);
    }
    let root = doc.try_root_element()?;
    let mut stack = vec![root.id];
    while let Some(id) = stack.pop() {
        let node = doc.get_node(id)?;
        if node.attr(LocalName::from("data-foliate-id")) == Some(f) {
            return Some(id);
        }
        stack.extend(node.children.iter().rev().copied());
    }
    None
}

/// Whether a node is not drawn (it or an ancestor has `display: none`, or was never styled).
fn hidden(doc: &BaseDocument, mut id: NodeId) -> bool {
    loop {
        let Some(n) = doc.get_node(id) else {
            return true;
        };
        if n.is_element() {
            match n.display_style() {
                None => return true,
                Some(d) if d.is_none() => return true,
                _ => {}
            }
        }
        match n.parent {
            Some(p) => id = p,
            None => return false,
        }
    }
}

/// A node's top down the section (CSS px), viewport scrolled to the top.
fn node_top(doc: &BaseDocument, id: NodeId) -> Option<f32> {
    let rects = doc.node_client_rects(id);
    if let Some(r) = rects.iter().find(|r| r.width > 0.0 || r.height > 0.0) {
        return Some(r.y as f32);
    }
    // an empty anchor (`<a id="x"/>`): where it sits in its line, else its box
    if let Some(r) = rects.first()
        && r.y > 0.0
    {
        return Some(r.y as f32);
    }
    let n = doc.get_node(id)?;
    // the first child that has a box
    for c in n.children.iter() {
        if let Some(y) = node_top(doc, *c)
            && y > 0.0
        {
            return Some(y);
        }
    }
    Some(n.absolute_position(0.0, 0.0).y)
}

/// Every `a[href]`'s boxes (one per line), and where it goes.
fn collect_links(doc: &BaseDocument, info: &Info, section: usize) -> Vec<LinkBox> {
    let mut out = Vec::new();
    let Some(path) = info.sections.get(section).map(|s| s.path.clone()) else {
        return out;
    };
    let Some(root) = doc.try_root_element() else {
        return out;
    };
    let mut stack = vec![root.id];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get_node(id) else {
            continue;
        };
        stack.extend(node.children.iter().copied());
        if tag(node) != Some("a") {
            continue;
        }
        let Some(href) = node.attr(LocalName::from("href")) else {
            continue;
        };
        let to = match resolve(&path, href) {
            Some((p, frag)) => match info.section_of(&p) {
                Some(s) if s == section => match &frag {
                    Some(f) => match fragment_node(doc, f) {
                        Some(n) if hidden(doc, n) => LinkTo::Note(clip(
                            &crate::xml::squash(
                                &doc.get_node(n)
                                    .map(|n| n.text_content())
                                    .unwrap_or_default(),
                            ),
                            600,
                        )),
                        // not here: an FB2 note lives in another section
                        None => match info.ids.get(f) {
                            Some(other) => LinkTo::Section(*other, frag),
                            None => LinkTo::Section(s, frag),
                        },
                        _ => LinkTo::Section(s, frag),
                    },
                    None => LinkTo::Section(s, None),
                },
                Some(s) => LinkTo::Section(s, frag),
                None => LinkTo::Nowhere,
            },
            None => {
                let lower = href.trim().to_ascii_lowercase();
                if lower.starts_with("http://")
                    || lower.starts_with("https://")
                    || lower.starts_with("mailto:")
                {
                    LinkTo::Web(href.trim().to_string())
                } else {
                    LinkTo::Nowhere
                }
            }
        };
        let mut rects = doc.node_client_rects(id);
        if rects.iter().all(|r| r.width <= 0.0 || r.height <= 0.0) {
            for c in node.children.iter() {
                rects.extend(doc.node_client_rects(*c));
            }
        }
        for r in rects {
            if r.width > 0.0 && r.height > 0.0 {
                out.push(LinkBox {
                    x: r.x as f32,
                    y: r.y as f32,
                    w: r.width as f32,
                    h: r.height as f32,
                    to: to.clone(),
                });
            }
        }
    }
    out
}

fn element_children(doc: &BaseDocument, id: NodeId) -> Vec<NodeId> {
    doc.get_node(id)
        .map(|n| {
            n.children
                .iter()
                .copied()
                .filter(|c| doc.get_node(*c).is_some_and(|c| c.is_element()))
                .collect()
        })
        .unwrap_or_default()
}

fn utf16_len(s: &str) -> u32 {
    s.encode_utf16().count() as u32
}

/// A node (and a byte offset in it, for text) as CFI steps from the root
/// element and a UTF-16 offset.
fn cfi_path(
    doc: &BaseDocument,
    node: NodeId,
    offset: Option<usize>,
) -> Option<(Vec<Step>, Option<u32>)> {
    let root = doc.try_root_element()?.id;
    let n = doc.get_node(node)?;
    let mut steps = Vec::new();
    let mut out_offset = None;
    let mut el = node;
    if let Some(text) = n.text_data() {
        // the text step: the run of text between two elements, and the offset in it
        let parent = n.parent?;
        let p = doc.get_node(parent)?;
        let mut elements = 0u32;
        let mut run = 0u32;
        for c in p.children.iter() {
            let cn = doc.get_node(*c)?;
            if *c == node {
                let local = offset.unwrap_or(0).min(text.content.len());
                let local = text.content.floor_char_boundary(local);
                out_offset = Some(run + utf16_len(&text.content[..local]));
                break;
            }
            if cn.is_element() {
                elements += 1;
                run = 0;
            } else if let Some(t) = cn.text_data() {
                run += utf16_len(&t.content);
            }
        }
        steps.push(Step {
            index: 2 * elements + 1,
            id: None,
        });
        el = parent;
    }
    // element steps up to the root element
    while el != root {
        let e = doc.get_node(el)?;
        let parent = e.parent?;
        let i = element_children(doc, parent)
            .iter()
            .position(|c| *c == el)?;
        steps.push(Step {
            index: 2 * (i as u32 + 1),
            id: e
                .attr(LocalName::from("id"))
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        });
        el = parent;
    }
    steps.reverse();
    Some((steps, out_offset))
}

/// Where a CFI points down the section; as deep as its path still matches.
fn cfi_y(doc: &BaseDocument, c: &Cfi) -> Option<f32> {
    let mut at = doc.try_root_element()?.id;
    let mut text: Option<(NodeId, usize)> = None;
    let last = c.path.len().saturating_sub(1);
    for (k, st) in c.path.iter().enumerate() {
        if st.index.is_multiple_of(2) {
            let kids = element_children(doc, at);
            match kids.get((st.index / 2) as usize - 1) {
                Some(n) => at = *n,
                None => break,
            }
        } else if k == last {
            // a text run: find the node the offset falls in
            let want = c.offset.unwrap_or(0);
            let p = doc.get_node(at)?;
            let mut elements = 0u32;
            let mut seen = 0u32;
            for ch in p.children.iter() {
                let cn = doc.get_node(*ch)?;
                if cn.is_element() {
                    elements += 1;
                    seen = 0;
                    continue;
                }
                if 2 * elements + 1 != st.index {
                    continue;
                }
                if let Some(t) = cn.text_data() {
                    let len = utf16_len(&t.content);
                    if want <= seen + len {
                        // UTF-16 units to a byte offset
                        let mut units = 0u32;
                        let mut byte = t.content.len();
                        for (b, chr) in t.content.char_indices() {
                            if units >= want - seen {
                                byte = b;
                                break;
                            }
                            units += chr.len_utf16() as u32;
                        }
                        text = Some((*ch, byte));
                        break;
                    }
                    seen += len;
                }
            }
            break;
        } else {
            break;
        }
    }
    if let Some((node, byte)) = text
        && let Some(y) = text_y(doc, node, byte)
    {
        return Some(y);
    }
    node_top(doc, at)
}

/// The top of the line holding byte `byte` of text node `node`.
fn text_y(doc: &BaseDocument, node: NodeId, byte: usize) -> Option<f32> {
    let n = doc.get_node(node)?;
    let root = n.inline_root_ancestor()?;
    let tl = root.element_data()?.inline_layout_data.as_ref()?;
    let at = tl.offset_map.layout_offset(node, byte)?;
    let pos = root.absolute_position(0.0, 0.0);
    let ul = root.unrounded_layout();
    let origin = pos.y + ul.padding.top + ul.border.top + tl.block_offset;
    let scale = tl.layout.scale().max(0.01);
    let line = tl
        .layout
        .lines()
        .find(|l| l.text_range().end > at)
        .or_else(|| tl.layout.lines().last())?;
    Some(origin + line.metrics().block_min_coord / scale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn our_style_goes_after_the_books_own_and_moves_no_element() {
        let x = Markup::Xhtml;
        assert_eq!(
            with_style("<html><head><link/></head><body/></html>", "p{}", x),
            "<html><head><link/><style type=\"text/css\">p{}</style></head><body/></html>"
        );
        assert_eq!(
            with_style("<html><head /><body><p/></body></html>", "p{}", x),
            "<html><head><style type=\"text/css\">p{}</style></head><body><p/></body></html>"
        );
        assert_eq!(
            with_style("<html><body><p/></body></html>", "p{}", Markup::Html),
            "<html><body><p/><style>p{}</style></body></html>"
        );
        assert_eq!(
            with_style("<html><header/><body/></html>", "p{}", Markup::Html),
            "<html><header/><body/></html>",
            "a <header> is not a <head>"
        );
    }
}
