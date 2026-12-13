//! HTML documents drawn on the CPU: Blitz (Stylo styles, Taffy lays out,
//! Parley shapes text) painting through anyrender_vello_cpu into RGBA tiles —
//! the engine of ewe Mail's spike (`spike/html-body`, docs/SPIKE-HTML.md),
//! grown into a worker that keeps documents alive.
//!
//! - **One thread for every document.** A Blitz document holds raw pointers
//!   (it is not `Send`), so documents are made, laid out, painted and dropped on
//!   one worker thread (started on first use), which also keeps the font
//!   collection warm: the system-font scan happens once per process, not per
//!   document. An [`Engine`] is a handle to one document there; dropping it lets
//!   the document go.
//! - **Paint what is asked, newest first.** [`Engine::paint`] queues a tile (a
//!   rectangle of the laid-out document in CSS px, at a scale); the queue is
//!   newest-first and forgets: a tile no longer [`Engine::want`]ed is answered
//!   `None` without painting, so a fling through a long document never builds a
//!   backlog. The layout is done once, at scale 1; tiles are painted at any
//!   scale from it (zoom and the screen's scale cost a paint, not a layout).
//! - **The gate.** Every request a document makes goes through [`Gate`]: Blitz
//!   has no network of its own (no `blitz-net`), so what the gate does not
//!   answer does not exist. It answers `data:` URLs and nothing else — no
//!   `http(s)`, no `file:`; what it refused is listed in [`Layout::blocked`].
//!
//! Answers are futures (`tokio::sync::oneshot`): an app awaits them in its own
//! runtime (iced's `Task::future`).

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};

use anyrender::ImageRenderer;
use anyrender_vello_cpu::VelloCpuImageRenderer;
use blitz_dom::{BaseDocument, DocumentConfig};
use blitz_html::HtmlDocument;
use blitz_traits::net::{Bytes, NetHandler, NetProvider, Request};
use blitz_traits::shell::{ColorScheme, Viewport};

/// A rectangle in CSS px from the document's top left.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

/// A link's box (one per line for a link that wraps).
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    pub href: String,
    pub rect: Rect,
}

/// What a laid-out document says about itself.
#[derive(Debug, Clone, Default)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    /// The boxes of the elements the job asked for ([`Job::boxes`]), in document order.
    pub boxes: Vec<Rect>,
    pub links: Vec<Link>,
    /// Where each element with an `id` starts (fragment links).
    pub anchors: HashMap<String, Rect>,
    /// What the gate refused.
    pub blocked: Vec<String>,
    /// Milliseconds: parse, then resolve + layout.
    pub ms_parse: f64,
    pub ms_layout: f64,
}

impl Layout {
    pub fn link_at(&self, x: f32, y: f32) -> Option<&str> {
        self.links
            .iter()
            .find(|l| l.rect.contains(x, y))
            .map(|l| l.href.as_str())
    }
}

/// Painted pixels: RGBA8, `width` × `height`.
#[derive(Debug, Clone)]
pub struct Tile {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// A document to lay out.
#[derive(Debug, Clone)]
pub struct Job {
    pub html: String,
    /// The layout width in CSS px (the initial containing block).
    pub width: f32,
    /// Elements whose boxes [`Layout::boxes`] reports: `tag.class` (`section.docx`).
    pub boxes: Vec<String>,
}

/// The only way out of a document: `data:` URLs, nothing else.
#[derive(Default)]
pub struct Gate {
    blocked: Mutex<Vec<String>>,
}

impl Gate {
    pub fn blocked(&self) -> Vec<String> {
        self.blocked.lock().map(|b| b.clone()).unwrap_or_default()
    }
}

impl NetProvider for Gate {
    fn fetch(&self, _doc_id: usize, request: Request, handler: Box<dyn NetHandler>) {
        let url = request.url.clone();
        if url.scheme() == "data" {
            match data_url::DataUrl::process(url.as_str())
                .ok()
                .and_then(|d| d.decode_to_vec().ok())
            {
                Some((body, _)) => handler.bytes(url.to_string(), Bytes::from(body)),
                None => handler.error(url.to_string(), "a damaged data: URL".into()),
            }
            return;
        }
        // http(s), file:, anything else: there is no network here
        if let Ok(mut b) = self.blocked.lock() {
            b.push(url.to_string());
        }
        handler.error(url.to_string(), "refused".into());
    }
}

/// Faces the app brings (its own font, embedded), added before the system's.
static FACES: OnceLock<&'static [&'static [u8]]> = OnceLock::new();

/// Give documents the app's own faces — libewe embeds Geist as static TTFs
/// (`ewe::font::FILES`), while the system's copy is a variable WOFF2 the font
/// scan cannot read. Call once, before the first document.
pub fn add_faces(faces: &'static [&'static [u8]]) {
    let _ = FACES.set(faces);
}

thread_local! {
    /// One font collection for the worker: fonts are scanned once.
    static FONTS: blitz_dom::FontContext = {
        let mut ctx = blitz_dom::FontContext::default();
        for face in FACES.get().copied().unwrap_or_default() {
            let data: Arc<dyn AsRef<[u8]> + Send + Sync> = Arc::new(*face);
            ctx.collection
                .register_fonts(parley::fontique::Blob::new(data), None);
        }
        ctx
    };
}

/// Parse and lay out a document on this thread.
fn open(job: &Job) -> (HtmlDocument, Layout) {
    let gate = Arc::new(Gate::default());
    let t0 = std::time::Instant::now();
    let w = job.width.max(1.0).round() as u32;
    let mut doc = HtmlDocument::from_html(
        &job.html,
        DocumentConfig {
            viewport: Some(Viewport::new(w, 800, 1.0, ColorScheme::Light)),
            base_url: Some("about:blank".into()),
            net_provider: Some(gate.clone() as Arc<dyn NetProvider>),
            font_ctx: Some(FONTS.with(|f| f.clone())),
            ..Default::default()
        },
    );
    let ms_parse = t0.elapsed().as_secs_f64() * 1000.0;
    let t1 = std::time::Instant::now();
    let base: &mut BaseDocument = &mut doc;
    // the gate answers at once: the resources are queued, resolving takes them in
    base.resolve_at_time_origin();
    base.handle_messages();
    base.resolve_at_frame_time();
    let ms_layout = t1.elapsed().as_secs_f64() * 1000.0;
    let mut layout = measure(base, &job.boxes);
    layout.blocked = gate.blocked();
    layout.ms_parse = ms_parse;
    layout.ms_layout = ms_layout;
    (doc, layout)
}

fn rect_of(b: &blitz_dom::BoundingRect) -> Rect {
    Rect {
        x: b.x as f32,
        y: b.y as f32,
        w: b.width as f32,
        h: b.height as f32,
    }
}

/// Boxes, links and anchors, with the document scrolled to its top.
fn measure(doc: &mut BaseDocument, wanted: &[String]) -> Layout {
    doc.set_viewport_scroll(blitz_dom::Point { x: 0.0, y: 0.0 });
    let root = doc.root_element();
    let size = root.final_layout().size;
    let wanted: Vec<(&str, &str)> = wanted
        .iter()
        .map(|w| w.split_once('.').unwrap_or((w.as_str(), "")))
        .collect();
    let mut out = Layout {
        width: size.width,
        height: size.height,
        ..Layout::default()
    };
    // document order: a stack walked children-first in reverse
    let mut stack = vec![doc.root_node().id];
    while let Some(id) = stack.pop() {
        let Some(node) = doc.get_node(id) else {
            continue;
        };
        stack.extend(node.children.iter().rev().copied());
        let Some(el) = node.element_data() else {
            continue;
        };
        let tag = &*el.name.local;
        let attr = |name: &str| {
            el.attrs()
                .iter()
                .find(|a| &*a.name.local == name)
                .map(|a| a.value.to_string())
        };
        if !wanted.is_empty() {
            let classes = attr("class").unwrap_or_default();
            if wanted.iter().any(|(t, c)| {
                (*t == tag || t.is_empty())
                    && (c.is_empty() || classes.split_whitespace().any(|x| x == *c))
            }) && let Some(r) = doc.get_client_bounding_rect(id)
            {
                out.boxes.push(rect_of(&r));
            }
        }
        if let Some(anchor) = attr("id")
            && let Some(r) = doc.get_client_bounding_rect(id)
        {
            out.anchors.entry(anchor).or_insert_with(|| rect_of(&r));
        }
        if tag == "a"
            && let Some(href) = attr("href")
        {
            let mut rects = doc.node_client_rects(id);
            // a link around a picture: its own box may be empty, its child's is not
            if rects.iter().all(|r| r.width <= 0.0 || r.height <= 0.0) {
                for c in node.children.iter() {
                    rects.extend(doc.node_client_rects(*c));
                }
            }
            for r in rects {
                if r.width > 0.0 && r.height > 0.0 {
                    out.links.push(Link {
                        href: href.clone(),
                        rect: rect_of(&r),
                    });
                }
            }
        }
    }
    out
}

/// vello_cpu's scene is `u16`-sized: a tile is never taller or wider than this.
pub const MAX_TILE_PX: u32 = 8192;

/// Paint one rectangle of a laid-out document at `scale` (device px per CSS px).
fn paint_rect(
    doc: &mut BaseDocument,
    renderer: &mut Option<VelloCpuImageRenderer>,
    r: Rect,
    scale: f32,
) -> Tile {
    let pw = ((r.w * scale).round() as u32).clamp(1, MAX_TILE_PX);
    let ph = ((r.h * scale).round() as u32).clamp(1, MAX_TILE_PX);
    doc.set_viewport_scroll(blitz_dom::Point {
        x: r.x as f64,
        y: r.y as f64,
    });
    let renderer = renderer.get_or_insert_with(|| VelloCpuImageRenderer::new(pw, ph));
    renderer.resize(pw, ph);
    let mut rgba = Vec::with_capacity((pw * ph * 4) as usize);
    renderer.render_to_vec(
        |scene| blitz_paint::paint_scene(scene, doc, scale as f64, pw, ph, 0, 0),
        &mut rgba,
    );
    doc.set_viewport_scroll(blitz_dom::Point { x: 0.0, y: 0.0 });
    Tile {
        width: pw,
        height: ph,
        rgba,
    }
}

/// Lay out and paint a whole document on this thread, in tiles of `tile` CSS
/// px (tests, one-off pictures).
pub fn render_once(job: &Job, scale: f32, tile: f32) -> (Layout, Vec<(Rect, Tile)>) {
    let (mut doc, layout) = open(job);
    let mut renderer = None;
    let mut tiles = Vec::new();
    let mut y = 0.0;
    while y < layout.height {
        let r = Rect {
            x: 0.0,
            y,
            w: layout.width,
            h: tile.min(layout.height - y),
        };
        tiles.push((r, paint_rect(&mut doc, &mut renderer, r, scale)));
        y += tile;
    }
    (layout, tiles)
}

// ---------------------------------------------------------------------------
// The worker
// ---------------------------------------------------------------------------

/// A tile: its rectangle in whole CSS px and the scale × 100.
pub type TileKey = (i32, i32, i32, i32, u32);

type DocId = u64;
type Work = Box<dyn FnOnce(&mut Docs) + Send>;
type Draw = (DocId, TileKey, tokio::sync::oneshot::Sender<Option<Tile>>);

/// The worker's documents (they never leave its thread).
pub struct Docs {
    docs: HashMap<DocId, HtmlDocument>,
    renderer: Option<VelloCpuImageRenderer>,
}

#[derive(Default)]
struct Queues {
    jobs: VecDeque<Work>,
    draws: Vec<Draw>,
    wanted: HashMap<DocId, HashSet<TileKey>>,
}

struct Hub {
    q: Mutex<Queues>,
    ready: Condvar,
    next: Mutex<DocId>,
}

fn lock(h: &Hub) -> MutexGuard<'_, Queues> {
    h.q.lock().unwrap_or_else(|e| e.into_inner())
}

fn hub() -> &'static Hub {
    static HUB: OnceLock<&'static Hub> = OnceLock::new();
    HUB.get_or_init(|| {
        let hub: &'static Hub = Box::leak(Box::new(Hub {
            q: Mutex::new(Queues::default()),
            ready: Condvar::new(),
            next: Mutex::new(1),
        }));
        let _ = std::thread::Builder::new()
            .name("ewe-html".into())
            .spawn(move || worker(hub));
        hub
    })
}

fn worker(hub: &'static Hub) {
    let mut docs = Docs {
        docs: HashMap::new(),
        renderer: None,
    };
    loop {
        enum Next {
            Job(Work),
            Draw(Draw),
        }
        let next = {
            let mut q = lock(hub);
            loop {
                if let Some(j) = q.jobs.pop_front() {
                    break Next::Job(j);
                }
                if let Some(d) = q.draws.pop() {
                    break Next::Draw(d);
                }
                q = hub.ready.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        match next {
            Next::Job(j) => j(&mut docs),
            Next::Draw((id, key, reply)) => {
                let wanted = lock(hub).wanted.get(&id).is_some_and(|w| w.contains(&key));
                let Some(doc) = docs.docs.get_mut(&id).filter(|_| wanted) else {
                    let _ = reply.send(None);
                    continue;
                };
                let (x, y, w, h, s100) = key;
                let tile = paint_rect(
                    doc,
                    &mut docs.renderer,
                    Rect {
                        x: x as f32,
                        y: y as f32,
                        w: w as f32,
                        h: h as f32,
                    },
                    s100 as f32 / 100.0,
                );
                let _ = reply.send(Some(tile));
            }
        }
    }
}

/// A handle to one document on the worker; dropping it lets the document go.
pub struct Engine {
    id: DocId,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Engine({})", self.id)
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let id = self.id;
        let h = hub();
        {
            let mut q = lock(h);
            q.wanted.remove(&id);
            q.draws.retain(|d| d.0 != id);
            q.jobs.push_back(Box::new(move |docs: &mut Docs| {
                docs.docs.remove(&id);
            }));
        }
        h.ready.notify_one();
    }
}

impl Engine {
    /// Lay out `job` on the worker; the future answers its layout. The HTML is
    /// made by `make` on the worker too (a converter's output never crosses
    /// threads twice): `Err` from it is the answer.
    pub fn open(
        make: impl FnOnce() -> Result<Job, String> + Send + 'static,
    ) -> (
        Engine,
        impl std::future::Future<Output = Result<Layout, String>> + Send + 'static,
    ) {
        let h = hub();
        let id = {
            let mut n = h.next.lock().unwrap_or_else(|e| e.into_inner());
            *n += 1;
            *n
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        lock(h).jobs.push_back(Box::new(move |docs: &mut Docs| {
            let answer = make().map(|job| {
                let (doc, layout) = open(&job);
                docs.docs.insert(id, doc);
                layout
            });
            let _ = tx.send(answer);
        }));
        h.ready.notify_one();
        (Engine { id }, async move {
            rx.await
                .unwrap_or_else(|_| Err("the HTML worker is gone".into()))
        })
    }

    /// The tiles in view now: a paint of any other tile of this document is let go.
    pub fn want(&self, keys: impl IntoIterator<Item = TileKey>) {
        lock(hub())
            .wanted
            .insert(self.id, keys.into_iter().collect());
    }

    /// Paint a tile (newest asked first); `None` when it left the view first.
    pub fn paint(
        &self,
        key: TileKey,
    ) -> impl std::future::Future<Output = Option<Tile>> + Send + 'static {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let h = hub();
        {
            let mut q = lock(h);
            q.wanted.entry(self.id).or_default().insert(key);
            q.draws.push((self.id, key, tx));
        }
        h.ready.notify_one();
        async move { rx.await.ok().flatten() }
    }

    /// Paint a rectangle now, whatever is in view (print, a picture of a page).
    pub fn paint_now(
        &self,
        r: Rect,
        scale: f32,
    ) -> impl std::future::Future<Output = Option<Tile>> + Send + 'static {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let id = self.id;
        let h = hub();
        lock(h).jobs.push_back(Box::new(move |docs: &mut Docs| {
            let tile = docs
                .docs
                .get_mut(&id)
                .map(|d| paint_rect(d, &mut docs.renderer, r, scale));
            let _ = tx.send(tile);
        }));
        h.ready.notify_one();
        async move { rx.await.ok().flatten() }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(html: &str) -> Job {
        Job {
            html: html.into(),
            width: 300.0,
            boxes: vec!["section.page".into()],
        }
    }

    #[test]
    fn the_gate_refuses_the_network_and_answers_data() {
        // a red 1×1 PNG
        let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGP4z8AAAAMBAQDJ/pLvAAAAAElFTkSuQmCC";
        let html = format!(
            "<html><head><link rel=stylesheet href=\"https://example.com/a.css\"></head><body style=\"margin:0\">\
             <img src=\"http://example.com/track.png\" width=10 height=10>\
             <img src=\"file:///etc/passwd\">\
             <img src=\"data:image/png;base64,{png}\" style=\"width:20px;height:20px;display:block\">\
             <section class=\"page\" id=\"two\" style=\"height:50px\"><a href=\"https://ewe.example/\">a link</a></section></body></html>"
        );
        let (layout, tiles) = render_once(&job(&html), 1.0, 1024.0);
        let blocked = layout.blocked.join(" ");
        assert!(blocked.contains("https://example.com/a.css"), "{blocked}");
        assert!(
            blocked.contains("http://example.com/track.png"),
            "{blocked}"
        );
        assert!(blocked.contains("file:///etc/passwd"), "{blocked}");
        assert!(!blocked.contains("data:"), "{blocked}");
        assert_eq!(layout.boxes.len(), 1);
        assert!(layout.anchors.contains_key("two"));
        assert_eq!(layout.links.len(), 1);
        assert_eq!(
            layout.link_at(layout.links[0].rect.x + 1.0, layout.links[0].rect.y + 1.0),
            Some("https://ewe.example/")
        );
        // the data: picture is painted: a red pixel somewhere in the first tile
        let t = &tiles[0].1;
        let red = t
            .rgba
            .as_chunks::<4>()
            .0
            .iter()
            .any(|p| p[0] > 200 && p[1] < 60 && p[2] < 60 && p[3] > 200);
        assert!(red, "the data: picture was drawn");
    }

    #[test]
    fn the_worker_lays_out_paints_and_forgets() {
        let (engine, layout) = Engine::open(|| {
            Ok(job(
                "<body style=\"margin:0\"><section class=\"page\" style=\"width:100px;height:300px;background:white\"></section></body>",
            ))
        });
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("a runtime");
        let layout = rt.block_on(layout).expect("laid out");
        assert_eq!(layout.boxes[0].h, 300.0);
        let key = (0, 0, 100, 100, 200);
        let tile = rt.block_on(engine.paint(key)).expect("painted");
        assert_eq!((tile.width, tile.height), (200, 200));
        assert!(
            tile.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|p| *p == [255, 255, 255, 255])
        );
        // a tile nobody wants any more is answered without painting
        let other = (0, 100, 100, 100, 100);
        let pending = engine.paint(other);
        engine.want([key]);
        let answer = rt.block_on(pending);
        // it may have been painted before `want` came; either way it answers
        let _ = answer;
        let (_, bad) = Engine::open(|| Err("not a document".into()));
        assert_eq!(rt.block_on(bad).unwrap_err(), "not a document");
    }
}
