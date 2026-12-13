//! The PDF engine of one tab: poppler documents on worker threads (two that draw
//! pages, one for everything else: the document's facts, text, links, search),
//! each with its own `Document` (poppler is not thread-safe; a 300-page text PDF
//! opens in a few milliseconds). Pages are drawn at the device scale; the draw
//! queue is newest-first and forgets: a job whose page left the view
//! ([`Engine::want`]) is answered `None` without drawing, so a fling through 300
//! pages never builds a backlog. Answers come back as `Task`s.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};

use ewe::iced::Task;
use ewe_poppler::{Document, Link, Meta, OpenError, OutlineItem, PageText, Pixels, Rect};

/// Workers that draw pages.
const DRAWERS: usize = 2;

/// One drawn page: page index, device px per point × 100, rotation, night.
pub type Key = (usize, u32, u32, bool);

/// What the document says when it opens.
#[derive(Debug, Clone)]
pub struct Info {
    /// Page sizes in points, unrotated.
    pub sizes: Vec<(f32, f32)>,
    pub meta: Meta,
    pub outline: Vec<OutlineItem>,
}

/// A search's answer: every hit as (page, its bands on the page).
#[derive(Debug, Clone, Default)]
pub struct Hits {
    pub hits: Vec<(usize, Vec<Rect>)>,
}

type Job = Box<dyn FnOnce(&mut Worker) + Send>;
type Draw = (Key, tokio::sync::oneshot::Sender<Option<Pixels>>);

struct Worker {
    doc: Document,
    texts: Vec<Option<Arc<PageText>>>,
}

impl Worker {
    fn text(&mut self, page: usize) -> Option<Arc<PageText>> {
        if page >= self.texts.len() {
            return None;
        }
        if self.texts[page].is_none() {
            self.texts[page] = self.doc.text(page).map(Arc::new);
        }
        self.texts[page].clone()
    }
}

#[derive(Default)]
struct Queues {
    draws: Vec<Draw>,
    wanted: HashSet<Key>,
    jobs: std::collections::VecDeque<Job>,
    closed: bool,
}

struct Shared {
    q: Mutex<Queues>,
    draw_ready: Condvar,
    job_ready: Condvar,
}

/// A tab's engine; dropping it ends its workers.
pub struct Engine {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Engine")
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        let mut q = self.shared.q.lock().unwrap_or_else(|e| e.into_inner());
        q.closed = true;
        q.draws.clear();
        q.jobs.clear();
        self.shared.draw_ready.notify_all();
        self.shared.job_ready.notify_all();
    }
}

fn lock(s: &Shared) -> std::sync::MutexGuard<'_, Queues> {
    s.q.lock().unwrap_or_else(|e| e.into_inner())
}

/// Turn a page's pixels into night colours: `invert(1) hue-rotate(180deg)`.
pub fn night(px: &mut Pixels) {
    for p in px.rgba.as_chunks_mut::<4>().0 {
        let (r, g, b) = (
            255.0 - p[0] as f32,
            255.0 - p[1] as f32,
            255.0 - p[2] as f32,
        );
        p[0] = (-0.574 * r + 1.43 * g + 0.144 * b).clamp(0.0, 255.0) as u8;
        p[1] = (0.426 * r + 0.43 * g + 0.144 * b).clamp(0.0, 255.0) as u8;
        p[2] = (0.426 * r + 1.43 * g - 0.856 * b).clamp(0.0, 255.0) as u8;
    }
}

impl Engine {
    /// Open `path` on the workers; the task answers the document's facts.
    pub fn open(
        path: PathBuf,
        password: Option<String>,
    ) -> (Engine, Task<Result<Info, OpenError>>) {
        let shared = Arc::new(Shared {
            q: Mutex::new(Queues::default()),
            draw_ready: Condvar::new(),
            job_ready: Condvar::new(),
        });
        let (tx, rx) = tokio::sync::oneshot::channel();
        {
            let s = shared.clone();
            let (path, password) = (path.clone(), password.clone());
            std::thread::Builder::new()
                .name("viewer-pdf-text".into())
                .spawn(move || {
                    let doc = match Document::open(&path, password.as_deref()) {
                        Ok(d) => d,
                        Err(e) => {
                            let _ = tx.send(Err(e));
                            return;
                        }
                    };
                    let info = Info {
                        sizes: doc
                            .page_sizes()
                            .into_iter()
                            .map(|(w, h)| (w as f32, h as f32))
                            .collect(),
                        meta: doc.meta(),
                        outline: doc.outline(),
                    };
                    let n = doc.pages();
                    let _ = tx.send(Ok(info));
                    let mut w = Worker {
                        doc,
                        texts: vec![None; n],
                    };
                    loop {
                        let job = {
                            let mut q = lock(&s);
                            loop {
                                if q.closed {
                                    return;
                                }
                                if let Some(j) = q.jobs.pop_front() {
                                    break j;
                                }
                                q = s.job_ready.wait(q).unwrap_or_else(|e| e.into_inner());
                            }
                        };
                        job(&mut w);
                    }
                })
                .expect("the PDF text thread");
        }
        for n in 0..DRAWERS {
            let s = shared.clone();
            let (path, password) = (path.clone(), password.clone());
            let _ = std::thread::Builder::new()
                .name(format!("viewer-pdf-draw-{n}"))
                .spawn(move || {
                    let Ok(doc) = Document::open(&path, password.as_deref()) else {
                        return;
                    };
                    loop {
                        let (key, reply) = {
                            let mut q = lock(&s);
                            loop {
                                if q.closed {
                                    return;
                                }
                                if let Some(d) = q.draws.pop() {
                                    break d;
                                }
                                q = s.draw_ready.wait(q).unwrap_or_else(|e| e.into_inner());
                            }
                        };
                        if !lock(&s).wanted.contains(&key) {
                            let _ = reply.send(None);
                            continue;
                        }
                        let (page, s100, rotation, dark) = key;
                        let px =
                            doc.render(page, s100 as f64 / 100.0, rotation)
                                .ok()
                                .map(|mut p| {
                                    if dark {
                                        night(&mut p);
                                    }
                                    p
                                });
                        let _ = reply.send(px);
                    }
                });
        }
        let task = Task::future(async move {
            rx.await
                .unwrap_or_else(|_| Err(OpenError::Failed("the PDF thread is gone".into())))
        });
        (Engine { shared }, task)
    }

    /// The pages in view now: a draw for any other page is let go.
    pub fn want(&self, keys: impl IntoIterator<Item = Key>) {
        lock(&self.shared).wanted = keys.into_iter().collect();
    }

    /// Draw a page (newest asked first); `None` when it left the view first.
    pub fn draw(&self, key: Key) -> Task<Option<Pixels>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        {
            let mut q = lock(&self.shared);
            q.wanted.insert(key);
            q.draws.push((key, tx));
        }
        self.shared.draw_ready.notify_one();
        Task::future(async move { rx.await.ok().flatten() })
    }

    fn call<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Worker) -> T + Send + 'static,
    ) -> Task<Option<T>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        {
            let mut q = lock(&self.shared);
            q.jobs.push_back(Box::new(move |w| {
                let _ = tx.send(f(w));
            }));
        }
        self.shared.job_ready.notify_one();
        Task::future(async move { rx.await.ok() })
    }

    /// A page's text and links.
    pub fn page(&self, page: usize) -> Task<Option<(Arc<PageText>, Vec<Link>)>> {
        self.call(move |w| w.text(page).map(|t| (t, w.doc.links(page))))
            .map(Option::flatten)
    }

    /// Every hit of `needle`, page by page.
    pub fn find(&self, needle: String) -> Task<Option<Hits>> {
        self.call(move |w| {
            let mut out = Hits::default();
            for page in 0..w.texts.len() {
                let Some(t) = w.text(page) else { continue };
                for r in ewe_poppler::find(&t, &needle) {
                    out.hits.push((page, ewe_poppler::run_rects(&t, r)));
                }
            }
            out
        })
    }

    /// The text between two places (page, char), across pages (copy).
    pub fn copy(&self, from: (usize, usize), to: (usize, usize)) -> Task<Option<String>> {
        self.call(move |w| {
            let mut out = String::new();
            for page in from.0..=to.0 {
                let Some(t) = w.text(page) else { continue };
                let a = if page == from.0 { from.1 } else { 0 };
                let b = if page == to.0 {
                    (to.1 + 1).min(t.chars.len())
                } else {
                    t.chars.len()
                };
                if a < b {
                    out.extend(&t.chars[a..b]);
                }
                if page != to.0 && !out.ends_with('\n') {
                    out.push('\n');
                }
            }
            out
        })
    }
}
