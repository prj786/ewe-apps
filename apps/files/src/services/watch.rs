//! Folder watches: `ewe-files-core`'s `Watches` (notify, 200 ms debounce, never
//! its own reads), one per pane, keyed by the pane's id. Changes arrive on the
//! event bus as `fs-changed {key, path}` → the pane lists again, keeping its
//! selection and scroll.
//!
//! Setting a watch is `inotify_add_watch` on the folder — a system call that
//! waits on the file system, and on a hung network mount waits for good. It
//! never runs on the UI thread: [`set`] hands the request to one worker thread
//! (`ewe-files-watch`), which applies them in the order they were made, so a
//! pane's "watch A" then "watch nothing" lands as such.

use std::path::{Path, PathBuf};
use std::sync::{OnceLock, mpsc};

use ewe_files_core::watch::Watches;

use super::events;
use crate::model::PaneId;

static WATCHES: OnceLock<Watches> = OnceLock::new();

fn watches() -> &'static Watches {
    WATCHES.get_or_init(Watches::default)
}

/// What the worker does, in order.
enum Job {
    Set(String, Option<PathBuf>),
    /// Tests: answer once everything before it was applied.
    Flush(mpsc::Sender<()>),
    /// Tests: a slow file system.
    #[cfg(test)]
    Stall(std::time::Duration),
}

fn worker() -> &'static mpsc::Sender<Job> {
    static TX: OnceLock<mpsc::Sender<Job>> = OnceLock::new();
    TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("ewe-files-watch".into())
            .spawn(move || {
                while let Ok(job) = rx.recv() {
                    match job {
                        Job::Set(key, path) => {
                            watches().set(&key, path.as_deref(), events::emitter());
                        }
                        Job::Flush(done) => {
                            let _ = done.send(());
                        }
                        #[cfg(test)]
                        Job::Stall(d) => std::thread::sleep(d),
                    }
                }
            })
            .expect("the watch thread");
        tx
    })
}

/// The watch key of a pane.
pub fn key(pane: PaneId) -> String {
    format!("pane/{}", pane.0)
}

/// Watch `path` for this pane (`None` stops its watch). Returns at once: the
/// watch is set on the worker.
pub fn set(pane: PaneId, path: Option<&Path>) {
    let _ = worker().send(Job::Set(key(pane), path.map(Path::to_path_buf)));
}

/// Wait until every request made so far has been applied (tests, the shot log).
pub fn flush() {
    let (tx, rx) = mpsc::channel();
    if worker().send(Job::Flush(tx)).is_ok() {
        let _ = rx.recv();
    }
}

/// The pane whose watch an `fs-changed` key names.
pub fn pane_of(key: &str) -> Option<PaneId> {
    key.strip_prefix("pane/")
        .and_then(|n| n.parse().ok())
        .map(PaneId)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    #[test]
    fn keys_round_trip() {
        assert_eq!(pane_of(&key(PaneId(7))), Some(PaneId(7)));
        assert_eq!(pane_of("main/1"), None);
    }

    /// A folder on a slow (or hung) mount must not hold the UI thread: `set`
    /// returns while the worker is still busy, and the watch is there once it
    /// has caught up.
    #[test]
    fn setting_a_watch_never_waits_for_the_file_system() {
        let dir = tempfile::tempdir().unwrap();
        let _ = worker().send(Job::Stall(Duration::from_millis(300)));
        let began = Instant::now();
        set(PaneId(901), Some(dir.path()));
        assert!(
            began.elapsed() < Duration::from_millis(100),
            "set() waited for the worker: {:?}",
            began.elapsed()
        );
        assert!(!watches().has(&key(PaneId(901))), "not applied yet");
        flush();
        assert!(watches().has(&key(PaneId(901))));
        set(PaneId(901), None);
        flush();
        assert!(!watches().has(&key(PaneId(901))));
    }
}
