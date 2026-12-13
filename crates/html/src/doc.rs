//! Making, laying out and painting one Blitz document on the calling thread —
//! the part every user of the engine shares: the worker of Word documents
//! ([`crate::Engine`]) and a book's reader (`ewe-book`).

use std::sync::{Arc, LazyLock};

use anyrender::ImageRenderer;
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{BaseDocument, DocumentConfig, UserAgentStylesheet};
use blitz_html::HtmlDocument;
use blitz_traits::net::NetProvider;
use blitz_traits::shell::{ColorScheme, Viewport};

use crate::gate::Gate;
use crate::{MAX_TILE_PX, Rect, Tile};

/// How the text is parsed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Markup {
    Html,
    /// XHTML (EPUB): parsed as XML.
    Xhtml,
}

/// Where a document is laid out.
#[derive(Debug, Clone)]
pub struct Frame {
    /// The viewport in device px (the initial containing block is this ÷ `scale`).
    pub width: u32,
    pub height: u32,
    /// Device px per CSS px for the layout.
    pub scale: f32,
    pub dark: bool,
    /// What relative URLs resolve against.
    pub base_url: Option<String>,
}

/// What WebKitGTK assumes and Blitz does not: text without a `font-family` is
/// sans-serif (`WebKitSettings:default-font-family`), as 0.8.1 showed it.
fn webkit_defaults() -> UserAgentStylesheet {
    static SHEET: LazyLock<UserAgentStylesheet> =
        LazyLock::new(|| UserAgentStylesheet::parse("html { font-family: sans-serif; }"));
    SHEET.clone()
}

/// Elements nested deeper than this are refused before Blitz styles or lays
/// them out: its resolve recurses down the tree (`propagate_damage_flags`), and
/// 800 nested `<div>`s overflowed a 2 MiB stack — a crash that takes every tab
/// with it. The threads that run Blitz also get [`STACK`].
pub const MAX_DEPTH: usize = 512;

/// The stack every thread that parses, converts or lays out a document gets.
pub const STACK: usize = 64 << 20;

/// How deep the parsed DOM nests (walked with a stack of its own).
pub fn dom_depth(doc: &BaseDocument) -> usize {
    let mut max = 0;
    let mut stack = vec![(doc.root_node().id, 0usize)];
    while let Some((id, d)) = stack.pop() {
        max = max.max(d);
        if let Some(node) = doc.get_node(id) {
            stack.extend(node.children.iter().map(|c| (*c, d + 1)));
        }
    }
    max
}

/// Elements that never take children (HTML) or whose end tag is optional: a
/// sloppy page's unclosed `<p>`s are not nesting (the parser closes them).
const FLAT: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr", "p", "li", "dt", "dd", "option", "optgroup", "tr", "td", "th", "thead",
    "tbody", "tfoot", "colgroup", "rb", "rt", "rp", "rtc",
];
/// Elements whose content is text up to their own end tag (HTML).
const RAW: &[&str] = &[
    "script", "style", "textarea", "title", "xmp", "iframe", "noembed", "noframes",
];

/// How deep `text`'s elements nest, read off the markup before any parser
/// sees it (a parser — Blitz's too — recurses on what nests; 200 000 nested
/// `<div>`s fit in a few KB of zip). Stops counting past `limit`. Comments,
/// CDATA, processing instructions and the DOCTYPE are skipped; for HTML, the
/// [`FLAT`] elements do not count and [`RAW`] elements' text is skipped.
pub fn markup_depth(text: &str, markup: Markup, limit: usize) -> usize {
    let b = text.as_bytes();
    let html = markup == Markup::Html;
    let (mut i, mut depth, mut max) = (0usize, 0usize, 0usize);
    let find = |from: usize, needle: &[u8]| -> usize {
        b.get(from..)
            .and_then(|r| r.windows(needle.len()).position(|w| w == needle))
            .map_or(b.len(), |p| from + p + needle.len())
    };
    while let Some(lt) = b.get(i..).and_then(|r| r.iter().position(|c| *c == b'<')) {
        i += lt;
        let rest = &b[i..];
        if rest.starts_with(b"<!--") {
            i = find(i + 4, b"-->");
            continue;
        }
        if rest.starts_with(b"<![CDATA[") {
            i = find(i + 9, b"]]>");
            continue;
        }
        if rest.starts_with(b"<!") || rest.starts_with(b"<?") {
            i = find(i + 2, b">");
            continue;
        }
        let close = rest.get(1) == Some(&b'/');
        let name_from = i + 1 + usize::from(close);
        let name_len = b[name_from..]
            .iter()
            .position(|c| c.is_ascii_whitespace() || *c == b'>' || *c == b'/')
            .unwrap_or(b.len() - name_from);
        let name = text
            .get(name_from..name_from + name_len)
            .unwrap_or("")
            .to_ascii_lowercase();
        // the tag's end, quotes respected
        let mut q: Option<u8> = None;
        let mut end = b.len();
        for (k, c) in b[name_from + name_len..].iter().enumerate() {
            match (q, *c) {
                (Some(x), c) if c == x => q = None,
                (Some(_), _) => {}
                (None, b'"' | b'\'') => q = Some(*c),
                (None, b'>') => {
                    end = name_from + name_len + k + 1;
                    break;
                }
                _ => {}
            }
        }
        let empty = end >= 2 && b.get(end - 2) == Some(&b'/');
        i = end;
        if name.is_empty() || !name.as_bytes()[0].is_ascii_alphabetic() {
            continue;
        }
        let local = name.rsplit(':').next().unwrap_or(&name);
        if html && FLAT.contains(&local) {
            continue;
        }
        if close {
            depth = depth.saturating_sub(1);
        } else if !empty {
            if html && RAW.contains(&local) {
                // its text runs to its own end tag
                let end_tag = format!("</{local}");
                i = text
                    .get(i..)
                    .and_then(|r| r.to_ascii_lowercase().find(&end_tag))
                    .map_or(b.len(), |p| i + p);
                continue;
            }
            depth += 1;
            max = max.max(depth);
            if max > limit {
                return max;
            }
        }
    }
    max
}

/// Parse `text`, then resolve and lay it out; every request goes through
/// `gate` (which answers at once, so a few rounds take everything in). A
/// document nested deeper than [`MAX_DEPTH`] is refused before it is styled.
pub fn load(
    markup: Markup,
    text: &str,
    frame: &Frame,
    gate: Arc<Gate>,
) -> Result<HtmlDocument, String> {
    let config = DocumentConfig {
        viewport: Some(Viewport::new(
            frame.width.max(1),
            frame.height.max(1),
            frame.scale,
            if frame.dark {
                ColorScheme::Dark
            } else {
                ColorScheme::Light
            },
        )),
        base_url: Some(
            frame
                .base_url
                .clone()
                .unwrap_or_else(|| "about:blank".into()),
        ),
        net_provider: Some(gate as Arc<dyn NetProvider>),
        font_ctx: Some(crate::fonts::context()),
        ua_stylesheets: vec![UserAgentStylesheet::default_sheet(), webkit_defaults()],
        ..Default::default()
    };
    // refused before any parser sees it (parsers recurse on what nests), and
    // the parsed tree checked again (what the markup count could not see)
    if markup_depth(text, markup, MAX_DEPTH) > MAX_DEPTH {
        return Err("This is nested too deeply to show.".into());
    }
    let mut doc = match markup {
        Markup::Xhtml => HtmlDocument::from_xml(text, config),
        Markup::Html => HtmlDocument::from_html(text, config),
    };
    if dom_depth(&doc) > MAX_DEPTH {
        return Err("This is nested too deeply to show.".into());
    }
    {
        let base: &mut BaseDocument = &mut doc;
        base.resolve_at_time_origin();
        for _ in 0..4 {
            base.handle_messages();
            base.resolve_at_frame_time();
            if !base.has_pending_critical_resources() {
                break;
            }
        }
    }
    Ok(doc)
}

/// The painter a thread keeps between drawings.
pub type Renderer = VelloCpuImageRenderer;

/// Paint one rectangle of a laid-out document at `scale` (device px per CSS
/// px), reusing `renderer`; a side is never more than [`MAX_TILE_PX`].
pub fn paint(
    doc: &mut BaseDocument,
    renderer: &mut Option<VelloCpuImageRenderer>,
    r: Rect,
    scale: f32,
) -> Tile {
    let pw = ((r.w * scale).round() as u32).clamp(1, MAX_TILE_PX);
    let ph = ((r.h * scale).round() as u32).clamp(1, MAX_TILE_PX);
    doc.set_viewport_scroll(blitz_dom::Point {
        x: f64::from(r.x),
        y: f64::from(r.y),
    });
    let renderer = renderer.get_or_insert_with(|| VelloCpuImageRenderer::new(pw, ph));
    renderer.resize(pw, ph);
    let mut rgba = Vec::with_capacity((pw * ph * 4) as usize);
    renderer.render_to_vec(
        |scene| blitz_paint::paint_scene(scene, doc, f64::from(scale), pw, ph, 0, 0),
        &mut rgba,
    );
    doc.set_viewport_scroll(blitz_dom::Point { x: 0.0, y: 0.0 });
    Tile {
        width: pw,
        height: ph,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_markup_depth_is_read_without_a_parser() {
        let d = |t: &str, m| markup_depth(t, m, 10_000);
        assert_eq!(d("<a><b><c/></b><d>x</d></a>", Markup::Xhtml), 2);
        assert_eq!(
            d(
                "<!-- <a><a><a> --><![CDATA[<b><b>]]><?pi <c>?><a x='>'>y</a>",
                Markup::Xhtml
            ),
            1
        );
        // HTML: void elements, unclosed paragraphs and raw text do not nest
        assert_eq!(
            d(
                "<html><body><p>a<p>b<br><img src=x><div><script>if (a<b) { '<div><div>' }</script></div>",
                Markup::Html
            ),
            3
        );
        assert_eq!(d(&"<div>".repeat(600), Markup::Html), 600);
        // it stops counting past the limit
        assert_eq!(
            markup_depth(&"<div>".repeat(200_000), Markup::Html, 512),
            513
        );
    }
}
