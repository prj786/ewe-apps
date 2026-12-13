//! FictionBook 2 (`fb2.js` of foliate-js, what 0.8.1 read): every top-level
//! `<section>` of the first `<body>` becomes a section of XHTML, each further
//! body (the notes) one more, not in the reading order; pictures become
//! `data:` URLs from the book's `<binary>`s. The XHTML has the same elements
//! foliate made, so a place 0.8.1 remembered (a CFI) finds the same element.

use std::collections::HashMap;
use std::sync::Arc;

use roxmltree::Node;

use crate::book::{Book, Format, Info, Markup, OpenError, Section, Store, TocItem};
use crate::xml::{self, escape_attr, escape_text};

const XLINK: &str = "http://www.w3.org/1999/xlink";

/// foliate's FB2 stylesheet (`style` in fb2.js), served as `fb2/fb2.css` beside the sections.
pub const STYLE: &str = r#"@namespace epub "http://www.idpf.org/2007/ops";
body > img, section > img { display: block; margin: auto; }
.title h1 { text-align: center; }
body > section > .title, body.notesBodyType > .title { margin: 3em 0; }
body.notesBodyType > section .title h1 { text-align: start; }
body.notesBodyType > section .title { margin: 1em 0; }
p { text-indent: 1em; margin: 0; }
:not(p) + p, p:first-child { text-indent: 0; }
.poem p { text-indent: 0; margin: 1em 0; }
.text-author, .date { text-align: end; }
.text-author:before { content: "—"; }
table { border-collapse: collapse; }
td, th { padding: .25em; }
a[epub|type~="noteref"] { font-size: .75em; vertical-align: super; }
body:not(.notesBodyType) > .title, body:not(.notesBodyType) > .epigraph { margin: 3em 0; }
"#;

/// What an FB2 element becomes in a context (`STYLE`, `SECTION`, … in fb2.js).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Ctx {
    Style,
    Table,
    Tr,
    Poem,
    Section,
    Body,
    Title,
    TitleInBody,
    Stanza,
}

enum Rule {
    /// An element named so, its children read in that context (`None` = the same context).
    El(&'static str, Option<Ctx>, &'static [&'static str]),
    Image,
    Anchor,
    Stanza,
}

fn rule(ctx: Ctx, name: &str) -> Option<Rule> {
    use Rule::*;
    let style = Some(Ctx::Style);
    Some(match (ctx, name) {
        (Ctx::Style, "strong") => El("strong", None, &[]),
        (Ctx::Style, "emphasis") => El("em", None, &[]),
        (Ctx::Style, "style") => El("span", None, &[]),
        (Ctx::Style, "a") => Anchor,
        (Ctx::Style, "strikethrough") => El("s", None, &[]),
        (Ctx::Style, "sub") => El("sub", None, &[]),
        (Ctx::Style, "sup") => El("sup", None, &[]),
        (Ctx::Style, "code") => El("code", None, &[]),
        (Ctx::Style, "image") => Image,
        (Ctx::Table, "tr") => El("tr", Some(Ctx::Tr), &["align"]),
        (Ctx::Tr, "th") => El("th", style, &["colspan", "rowspan", "align", "valign"]),
        (Ctx::Tr, "td") => El("td", style, &["colspan", "rowspan", "align", "valign"]),
        (Ctx::Poem, "epigraph") => El("blockquote", Some(Ctx::Section), &[]),
        (Ctx::Poem, "subtitle") => El("h2", style, &[]),
        (Ctx::Poem, "text-author") => El("p", style, &[]),
        (Ctx::Poem, "date") => El("p", style, &[]),
        (Ctx::Poem, "stanza") => Stanza,
        (Ctx::Section, "title") => El("header", Some(Ctx::Title), &[]),
        (Ctx::Section, "epigraph") => El("blockquote", None, &[]),
        (Ctx::Section, "image") => Image,
        // `['aside']`: no child context, so only its text is kept
        (Ctx::Section, "annotation") => El("aside", Some(Ctx::Stanza), &[]),
        (Ctx::Section, "section") => El("section", None, &[]),
        (Ctx::Section, "p") => El("p", style, &[]),
        (Ctx::Section, "poem") => El("blockquote", Some(Ctx::Poem), &[]),
        (Ctx::Section, "subtitle") => El("h2", style, &[]),
        (Ctx::Section, "cite") => El("blockquote", None, &[]),
        (Ctx::Section, "empty-line") => El("br", Some(Ctx::Stanza), &[]),
        (Ctx::Section, "table") => El("table", Some(Ctx::Table), &[]),
        (Ctx::Section, "text-author") => El("p", style, &[]),
        (Ctx::Title | Ctx::TitleInBody, "p") => El("h1", style, &[]),
        (Ctx::Title | Ctx::TitleInBody, "empty-line") => El("br", Some(Ctx::Stanza), &[]),
        (Ctx::Body, "image") => Image,
        (Ctx::Body, "title") => El("section", Some(Ctx::TitleInBody), &[]),
        (Ctx::Body, "epigraph") => El("section", Some(Ctx::Section), &[]),
        (Ctx::Body, "section") => El("section", Some(Ctx::Section), &[]),
        _ => return None,
    })
}

struct Converter<'a> {
    bins: HashMap<&'a str, (&'a str, String)>,
}

impl<'a> Converter<'a> {
    fn image_src(&self, n: Node<'_, '_>) -> String {
        let Some(href) = n.attribute((XLINK, "href")).or_else(|| n.attribute("href")) else {
            return "data:,".into();
        };
        let Some(id) = href.split('#').nth(1) else {
            return href.to_string();
        };
        match self.bins.get(id) {
            Some((mime, data)) => format!("data:{mime};base64,{data}"),
            None => href.to_string(),
        }
    }

    fn open(&self, n: Node<'_, '_>, name: &str, attrs: &[&str], out: &mut String) {
        out.push('<');
        out.push_str(name);
        if let Some(id) = n.attribute("id") {
            out.push_str(" id=\"");
            escape_attr(id, out);
            out.push('"');
        }
        out.push_str(" class=\"");
        escape_attr(n.tag_name().name(), out);
        out.push('"');
        for a in attrs {
            if let Some(v) = n.attribute(*a).filter(|v| !v.is_empty()) {
                out.push_str(&format!(" {a}=\""));
                escape_attr(v, out);
                out.push('"');
            }
        }
    }

    /// `convert(node, def)`: text as it is, an element by its rule, anything else dropped.
    fn convert(&self, n: Node<'_, '_>, ctx: Ctx, out: &mut String) {
        if n.is_text() {
            escape_text(n.text().unwrap_or_default(), out);
            return;
        }
        if !n.is_element() {
            return;
        }
        let Some(r) = rule(ctx, n.tag_name().name()) else {
            return;
        };
        match r {
            Rule::Image => {
                out.push_str("<img");
                for a in ["alt", "title"] {
                    if let Some(v) = n.attribute(a) {
                        out.push_str(&format!(" {a}=\""));
                        escape_attr(v, out);
                        out.push('"');
                    }
                }
                out.push_str(" src=\"");
                escape_attr(&self.image_src(n), out);
                out.push_str("\"/>");
            }
            Rule::Anchor => {
                self.open(n, "a", &[], out);
                let href = n
                    .attribute((XLINK, "href"))
                    .or_else(|| n.attribute("href"))
                    .unwrap_or_default();
                out.push_str(" href=\"");
                escape_attr(href, out);
                out.push('"');
                if n.attribute("type") == Some("note") {
                    out.push_str(" epub:type=\"noteref\"");
                }
                out.push('>');
                for c in n.children() {
                    self.convert(c, Ctx::Style, out);
                }
                out.push_str("</a>");
            }
            Rule::Stanza => {
                self.open(n, "p", &[], out);
                out.push('>');
                for c in n.children() {
                    match c.tag_name().name() {
                        "title" if c.is_element() => {
                            self.open(c, "header", &[], out);
                            out.push('>');
                            for t in c.children() {
                                match t.tag_name().name() {
                                    "p" if t.is_element() => {
                                        self.el(t, "strong", Ctx::Style, &[], out)
                                    }
                                    "empty-line" if t.is_element() => {
                                        self.el(t, "br", Ctx::Stanza, &[], out)
                                    }
                                    _ if t.is_text() => {
                                        escape_text(t.text().unwrap_or_default(), out)
                                    }
                                    _ => {}
                                }
                            }
                            out.push_str("</header>");
                        }
                        "subtitle" if c.is_element() => self.el(c, "p", Ctx::Style, &[], out),
                        _ if c.is_text() => escape_text(c.text().unwrap_or_default(), out),
                        _ => {}
                    }
                }
                for v in n
                    .children()
                    .filter(|c| c.is_element() && c.tag_name().name() == "v")
                {
                    escape_text(&xml::text_of(v), out);
                    out.push_str("<br/>");
                }
                out.push_str("</p>");
            }
            Rule::El(name, next, attrs) => self.el(n, name, next.unwrap_or(ctx), attrs, out),
        }
    }

    fn el(&self, n: Node<'_, '_>, name: &str, ctx: Ctx, attrs: &[&str], out: &mut String) {
        self.open(n, name, attrs, out);
        out.push('>');
        if ctx != Ctx::Stanza {
            for c in n.children() {
                self.convert(c, ctx, out);
            }
        } else {
            // a context with no rules: only the text is kept
            for c in n.children().filter(|c| c.is_text()) {
                escape_text(c.text().unwrap_or_default(), out);
            }
        }
        out.push_str("</");
        out.push_str(name);
        out.push('>');
    }
}

fn template(body_class: Option<&str>, html: &str) -> String {
    let class = body_class
        .map(|c| format!(" class=\"{c}\""))
        .unwrap_or_default();
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\">\n    <head><link href=\"fb2.css\" rel=\"stylesheet\" type=\"text/css\"/></head>\n    <body{class}>{html}</body>\n</html>"
    )
}

fn person(n: Node<'_, '_>) -> String {
    let part = |name: &str| {
        n.children()
            .find(|c| c.is_element() && c.tag_name().name() == name)
            .map(xml::text_of)
            .unwrap_or_default()
    };
    let nick = part("nickname");
    if !nick.is_empty() {
        return nick;
    }
    [part("first-name"), part("middle-name"), part("last-name")]
        .into_iter()
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

pub fn open(bytes: &[u8]) -> Result<Book, OpenError> {
    let text = xml::entities_as_numbers(&xml::decode(bytes)).into_owned();
    let doc = xml::parse(&text)
        .map_err(|_| OpenError::Damaged("This file is not a book that can be read.".into()))?;
    let root = doc.root_element();
    if root.tag_name().name() != "FictionBook" {
        return Err(OpenError::Damaged(
            "This file is not a book that can be read.".into(),
        ));
    }
    let find = |path: &[&str]| -> Option<Node> {
        let mut n = root;
        for p in path {
            n = n
                .children()
                .find(|c| c.is_element() && c.tag_name().name() == *p)?;
        }
        Some(n)
    };
    let title_info = find(&["description", "title-info"]);
    let title = find(&["description", "title-info", "book-title"])
        .map(xml::text_of)
        .filter(|s| !s.is_empty());
    let authors: Vec<String> = title_info
        .map(|t| {
            t.children()
                .filter(|c| c.is_element() && c.tag_name().name() == "author")
                .map(person)
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let language = find(&["description", "title-info", "lang"])
        .map(xml::text_of)
        .filter(|s| !s.is_empty());

    let conv = Converter {
        bins: root
            .children()
            .filter(|c| c.is_element() && c.tag_name().name() == "binary")
            .filter_map(|b| {
                Some((
                    b.attribute("id")?,
                    (
                        b.attribute("content-type").unwrap_or("image/jpeg"),
                        b.text()
                            .unwrap_or_default()
                            .chars()
                            .filter(|c| !c.is_whitespace())
                            .collect(),
                    ),
                ))
            })
            .collect(),
    };

    let bodies: Vec<Node> = root
        .children()
        .filter(|c| c.is_element() && c.tag_name().name() == "body")
        .collect();
    let Some(first) = bodies.first() else {
        return Err(OpenError::Damaged("This book has nothing to read.".into()));
    };
    let mut files: HashMap<String, Arc<Vec<u8>>> = HashMap::new();
    files.insert("fb2/fb2.css".into(), Arc::new(STYLE.as_bytes().to_vec()));
    let mut sections = Vec::new();
    let mut toc = Vec::new();
    let mut ids: HashMap<String, usize> = HashMap::new();
    let mut push = |html: String,
                    body_class: Option<&str>,
                    linear: bool,
                    label: String,
                    subs: Vec<TocItem>,
                    src_len: usize| {
        let i = sections.len();
        for (at, _) in html.match_indices(" id=\"") {
            let rest = &html[at + 5..];
            if let Some(end) = rest.find('"') {
                ids.entry(rest[..end].to_string()).or_insert(i);
            }
        }
        let path = format!("fb2/{i}.xhtml");
        let page = template(body_class, &html);
        // "don't count image data as it'd skew the size too much"
        let size = page.len().saturating_sub(src_len) as u64;
        files.insert(path.clone(), Arc::new(page.into_bytes()));
        sections.push(Section {
            path,
            markup: Markup::Xhtml,
            size: if linear { size } else { 0 },
            linear,
            itemref_id: None,
        });
        toc.push(TocItem {
            label,
            target: Some((i, None)),
            children: subs
                .into_iter()
                .map(|mut s| {
                    if let Some((_, f)) = &mut s.target {
                        s.target = Some((i, f.take()));
                    }
                    s
                })
                .collect(),
        });
    };

    // every child of the first body that converts is a section
    for el in first.children().filter(|c| c.is_element()) {
        let mut html = String::new();
        conv.convert(el, Ctx::Body, &mut html);
        if html.is_empty() {
            continue;
        }
        // the titles of its sections, marked as foliate marks them
        let mut subs = Vec::new();
        if el.tag_name().name() == "section" {
            let mut k = 0;
            for s in el
                .children()
                .filter(|c| c.is_element() && c.tag_name().name() == "section")
            {
                if let Some(t) = s
                    .children()
                    .find(|c| c.is_element() && c.tag_name().name() == "title")
                {
                    subs.push(TocItem {
                        label: xml::text_of(t),
                        target: Some((0, Some(k.to_string()))),
                        children: Vec::new(),
                    });
                    k += 1;
                }
            }
            if !subs.is_empty() {
                html = mark_titles(&html, subs.len());
            }
        }
        let label = first_title(el);
        let src_len = src_bytes(&html);
        push(html, None, true, label, subs, src_len);
    }
    // further bodies (the notes): one section each, not in the reading order
    for b in bodies.iter().skip(1) {
        let mut html = String::new();
        for c in b.children() {
            conv.convert(c, Ctx::Body, &mut html);
        }
        let label = first_title(*b);
        let src_len = src_bytes(&html);
        push(
            html,
            Some("notesBodyType"),
            false,
            label,
            Vec::new(),
            src_len,
        );
    }
    if sections.is_empty() {
        return Err(OpenError::Damaged("This book has nothing to read.".into()));
    }
    Ok(Book {
        info: Info {
            format: Format::Fb2,
            title,
            author: (!authors.is_empty()).then(|| authors.join(", ")),
            language,
            rtl: false,
            sections,
            toc,
            spine_step: 6,
            ids,
        },
        store: Arc::new(Store::Memory(files)),
        fonts: HashMap::new(),
    })
}

/// The label of a section: its first title, subtitle or paragraph.
fn first_title(el: Node<'_, '_>) -> String {
    el.descendants()
        .find(|c| c.is_element() && matches!(c.tag_name().name(), "title" | "subtitle" | "p"))
        .map(xml::text_of)
        .unwrap_or_default()
}

/// The bytes of the `src` values in `html` (pictures inline as `data:`).
fn src_bytes(html: &str) -> usize {
    html.match_indices(" src=\"")
        .map(|(i, m)| html[i + m.len()..].find('"').unwrap_or(0))
        .sum()
}

/// `data-foliate-id="k"` on the k-th `section > header.title` directly inside
/// the top section (`:scope > section > .title`), for the contents to find.
fn mark_titles(html: &str, n: usize) -> String {
    // the top element is `<section …>`; its direct child sections start at depth 1
    let mut out = String::with_capacity(html.len() + n * 24);
    let mut depth = 0i32;
    let mut k = 0;
    let mut i = 0;
    let bytes = html.as_bytes();
    let mut header_due: Vec<bool> = Vec::new();
    while i < bytes.len() {
        if html[i..].starts_with("</section>") {
            depth -= 1;
            header_due.pop();
            out.push_str("</section>");
            i += "</section>".len();
            continue;
        }
        if html[i..].starts_with("<section") {
            depth += 1;
            header_due.push(depth == 2);
            let end = html[i..].find('>').map_or(html.len(), |e| i + e + 1);
            out.push_str(&html[i..end]);
            i = end;
            continue;
        }
        if html[i..].starts_with("<header") && header_due.last().copied().unwrap_or(false) && k < n
        {
            // the first header of a depth-2 section is its title
            if let Some(d) = header_due.last_mut() {
                *d = false;
            }
            out.push_str(&format!("<header data-foliate-id=\"{k}\""));
            k += 1;
            i += "<header".len();
            continue;
        }
        let c = html[i..].chars().next().unwrap_or(' ');
        if c == '<' && !html[i..].starts_with("<header") {
            // another element at a depth-2 section's top: its title is not first
            if let Some(d) = header_due.last_mut()
                && !html[i..].starts_with("</")
            {
                *d = false;
            }
        }
        out.push(c);
        i += c.len_utf8();
    }
    out
}
