//! A book's worker: one thread per tab that owns the [`Reader`] — the book's
//! files and its laid-out sections, Blitz documents that may not leave the
//! thread. Everything the view asks for is a job on it and comes back as a
//! `Task`. Layouts, places and CFIs go first, in order; drawings after them,
//! the newest asked first, and a drawing nobody wants any more
//! ([`Worker::want`]) is answered `None` without painting, so paging fast
//! never builds a backlog.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex};

use ewe::iced::Task;
use ewe_book::{Info, Laid, Look, OpenError, Place, Reader, Target, Tile};

/// A drawing: the look's generation, the section, its top and height (× 100).
pub type DrawKey = (u64, usize, u32, u32);

type Job = Box<dyn FnOnce(&mut Reader) + Send>;
type Draw = (DrawKey, Look, tokio::sync::oneshot::Sender<Option<Tile>>);

#[derive(Default)]
struct Queues {
    jobs: VecDeque<Job>,
    draws: Vec<Draw>,
    /// What can wait for the drawings (the neighbouring sections' layouts).
    idle: VecDeque<Job>,
    wanted: HashSet<DrawKey>,
    closed: bool,
}

struct Shared {
    q: Mutex<Queues>,
    ready: Condvar,
}

fn lock(s: &Shared) -> std::sync::MutexGuard<'_, Queues> {
    s.q.lock().unwrap_or_else(|e| e.into_inner())
}

/// A tab's worker; dropping it ends the thread (and the book's documents).
pub struct Worker {
    shared: Arc<Shared>,
}

impl std::fmt::Debug for Worker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Worker")
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let mut q = lock(&self.shared);
        q.closed = true;
        q.jobs.clear();
        q.draws.clear();
        q.idle.clear();
        self.shared.ready.notify_all();
    }
}

impl Worker {
    /// Open the book on a new thread; the task answers what it is.
    pub fn open(path: PathBuf) -> (Worker, Task<Result<Arc<Info>, OpenError>>) {
        let shared = Arc::new(Shared {
            q: Mutex::new(Queues::default()),
            ready: Condvar::new(),
        });
        let (tx, rx) = tokio::sync::oneshot::channel();
        let s = shared.clone();
        let spawned = std::thread::Builder::new()
            .name("viewer-book".into())
            // Blitz recurses down a section's tree (its depth is capped at
            // ewe_html::doc::MAX_DEPTH; the stack has room well past it)
            .stack_size(ewe_html::doc::STACK)
            .spawn(move || {
                // a panic in a crafted book costs this tab's answer, not the app
                // (crate::work): opening, every job and every drawing are caught
                use std::panic::{AssertUnwindSafe, catch_unwind};
                let opened = catch_unwind(AssertUnwindSafe(|| Reader::open(&path)))
                    .unwrap_or_else(|p| Err(OpenError::Damaged(crate::work::words(p))));
                let mut reader = match opened {
                    Ok(r) => r,
                    Err(e) => {
                        let _ = tx.send(Err(e));
                        return;
                    }
                };
                let _ = tx.send(Ok(Arc::new(reader.info().clone())));
                loop {
                    enum Work {
                        Job(Job),
                        Draw(Draw),
                    }
                    let work = {
                        let mut q = lock(&s);
                        loop {
                            if q.closed {
                                return;
                            }
                            if let Some(j) = q.jobs.pop_front() {
                                break Work::Job(j);
                            }
                            if let Some(d) = q.draws.pop() {
                                break Work::Draw(d);
                            }
                            if let Some(j) = q.idle.pop_front() {
                                break Work::Job(j);
                            }
                            q = s.ready.wait(q).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    match work {
                        // the job's answer is dropped: the view hears None
                        Work::Job(j) => {
                            let _ = catch_unwind(AssertUnwindSafe(|| j(&mut reader)));
                        }
                        Work::Draw((key, look, reply)) => {
                            if !lock(&s).wanted.contains(&key) {
                                let _ = reply.send(None);
                                continue;
                            }
                            let (_, section, top, h) = key;
                            let tile = catch_unwind(AssertUnwindSafe(|| {
                                reader.paint(section, &look, top as f32 / 100.0, h as f32 / 100.0)
                            }))
                            .ok()
                            .flatten();
                            let _ = reply.send(tile);
                        }
                    }
                }
            });
        if spawned.is_err() {
            return (
                Worker { shared },
                Task::done(Err(OpenError::Io(
                    "could not start the book's worker".into(),
                ))),
            );
        }
        let task = Task::future(async move {
            rx.await
                .unwrap_or_else(|_| Err(OpenError::Io("the book's worker stopped".into())))
        });
        (Worker { shared }, task)
    }

    fn call<T: Send + 'static>(
        &self,
        f: impl FnOnce(&mut Reader) -> T + Send + 'static,
    ) -> Task<Option<T>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        lock(&self.shared).jobs.push_back(Box::new(move |r| {
            let _ = tx.send(f(r));
        }));
        self.shared.ready.notify_one();
        Task::future(async move { rx.await.ok() })
    }

    /// Lay a section out at a look.
    pub fn layout(&self, section: usize, look: Look) -> Task<Option<Result<Arc<Laid>, String>>> {
        self.call(move |r| r.layout(section, &look))
    }

    /// Lay a section out when nothing else is waiting (a neighbour, ahead of a turn).
    pub fn layout_later(
        &self,
        section: usize,
        look: Look,
    ) -> Task<Option<Result<Arc<Laid>, String>>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        lock(&self.shared).idle.push_back(Box::new(move |r| {
            let _ = tx.send(r.layout(section, &look));
        }));
        self.shared.ready.notify_one();
        Task::future(async move { rx.await.ok() })
    }

    /// Where a target is in a section.
    pub fn locate(&self, section: usize, look: Look, target: Target) -> Task<Option<Place>> {
        self.call(move |r| r.locate(section, &look, &target))
            .map(Option::flatten)
    }

    /// The place `y` down a section, as a CFI.
    pub fn cfi(&self, section: usize, look: Look, y: f32) -> Task<Option<String>> {
        self.call(move |r| r.cfi_at(section, &look, y))
            .map(Option::flatten)
    }

    /// Let go of what was laid out at other looks.
    pub fn forget(&self, look: Look) {
        let mut q = lock(&self.shared);
        q.draws.clear();
        q.idle.clear();
        q.jobs.push_back(Box::new(move |r| r.forget(&look)));
        drop(q);
        self.shared.ready.notify_one();
    }

    /// The drawings in view now: any other is let go.
    pub fn want(&self, keys: impl IntoIterator<Item = DrawKey>) {
        lock(&self.shared).wanted = keys.into_iter().collect();
    }

    /// Draw a stretch of a section (newest asked first); `None` when it left the view first.
    pub fn draw(&self, key: DrawKey, look: Look) -> Task<Option<Tile>> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        {
            let mut q = lock(&self.shared);
            q.wanted.insert(key);
            q.draws.push((key, look, tx));
        }
        self.shared.ready.notify_one();
        Task::future(async move { rx.await.ok().flatten() })
    }
}
