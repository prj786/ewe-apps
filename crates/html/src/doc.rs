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

/// Parse `text`, then resolve and lay it out; every request goes through
/// `gate` (which answers at once, so a few rounds take everything in).
pub fn load(markup: Markup, text: &str, frame: &Frame, gate: Arc<Gate>) -> HtmlDocument {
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
    let mut doc = match markup {
        Markup::Xhtml => HtmlDocument::from_xml(text, config),
        Markup::Html => HtmlDocument::from_html(text, config),
    };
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
    doc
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
