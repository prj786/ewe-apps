//! The devices area's back end, started once: GIO's volume monitor on the GLib
//! thread (`devices-changed`), the paired-phones watcher (`ewe-files-core::phones`,
//! never starting KDE Connect's daemon), eep's activity file (`eep-activity`) and
//! `org.freedesktop.FileManager1` on the session bus (`fm1`) — every one speaks
//! through [`events::emitter`] and lands in `view::devices::on_event`.
//!
//! Also the queue of eep card icons the rows want: a row builder runs in `view`
//! (or in a virtual list's `layout`), where no message can be sent, so it calls
//! [`want_icon`] and the path (with the row's stamp) comes back once as an
//! `app-icon` event.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once};

use crate::services::{events, glib};

/// Whether this process holds `org.freedesktop.FileManager1` (another file
/// manager, Nemo, may: then nothing is claimed and nothing is served).
static FM1_CLAIMED: AtomicBool = AtomicBool::new(false);

/// Things that must live as long as the process (the D-Bus connection that
/// serves FileManager1).
static KEEP: Mutex<Vec<Box<dyn std::any::Any + Send>>> = Mutex::new(Vec::new());

/// The volume monitor, on the GLib thread (its signals dispatch there). Called
/// from every closure that lists or acts, so the order of first calls never matters.
pub fn monitor() {
    thread_local! {
        static STARTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }
    STARTED.with(|s| {
        if !s.get() {
            s.set(true);
            ewe_files_core::devices::init(events::emitter());
        }
    });
}

/// Start everything the area follows. Once per process; later calls do nothing.
pub fn start() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        glib::spawn(monitor);
        let emit = events::emitter();
        ewe_files_core::phones::watch(emit.clone());
        ewe_files_core::apps::watch_activity(emit.clone());
        serve_file_manager(emit);
    });
}

/// Claim `org.freedesktop.FileManager1` and answer ShowFolders / ShowItems /
/// ShowItemProperties as `fm1 {kind, paths}` events. zbus asks the bus not to
/// queue (`DoNotQueue`): while Nemo holds the name and does not let it go, the
/// request fails and Files serves nothing — "Show in folder" stays Nemo's.
pub fn serve_file_manager(emit: ewe_files_core::Emit) {
    ewe_files_core::rt::spawn(async move {
        match ewe_files_core::dbus::serve(emit).await {
            Ok(conn) => {
                FM1_CLAIMED.store(true, Ordering::SeqCst);
                if let Ok(mut keep) = KEEP.lock() {
                    keep.push(Box::new(conn));
                }
            }
            Err(e) => eprintln!("ewe-files-app: FileManager1 not claimed: {e}"),
        }
    });
}

/// Whether FileManager1 is served by this process (tests, the shot log).
pub fn file_manager_claimed() -> bool {
    FM1_CLAIMED.load(Ordering::SeqCst)
}

/// The card icons asked for and not answered yet, by path and the stamp the
/// row that asked carries (`mtime`, `bundle`).
static ASKED: Mutex<Option<HashSet<IconKey>>> = Mutex::new(None);

/// A card icon: the card's path and the row's stamp (`mtime`, `bundle`).
type IconKey = (PathBuf, (i64, bool));

/// A row in view needs the icon its card embeds, as the row knows the card
/// (`stamp`): asked once per path and stamp until [`answered_icon`], answered
/// by an `app-icon {path, mtime, bundle}` event that carries the stamp back —
/// never looked up again (two panes that disagree about a card's mtime each
/// get theirs, instead of taking the slot from each other for ever).
pub fn want_icon(path: &Path, stamp: (i64, bool)) {
    let Ok(mut asked) = ASKED.lock() else { return };
    if asked
        .get_or_insert_with(HashSet::new)
        .insert((path.to_path_buf(), stamp))
    {
        events::emit(
            "app-icon",
            serde_json::json!({
                "path": path.to_string_lossy(),
                "mtime": stamp.0,
                "bundle": stamp.1,
            }),
        );
    }
}

/// The icon of `path` at `stamp` landed: it is in the table now.
pub fn answered_icon(path: &Path, stamp: (i64, bool)) {
    if let Ok(mut asked) = ASKED.lock()
        && let Some(set) = asked.as_mut()
    {
        set.remove(&(path.to_path_buf(), stamp));
    }
}

/// Tests: whether `path` at `stamp` is asked for and not answered.
#[cfg(test)]
pub fn icon_asked(path: &Path, stamp: (i64, bool)) -> bool {
    ASKED
        .lock()
        .ok()
        .and_then(|a| a.as_ref().map(|s| s.contains(&(path.to_path_buf(), stamp))))
        .unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use gio::prelude::*;

    /// GIO's async answers (a mount's result, a server's `ask-password`, the volume
    /// monitor's signals) come back on the thread-default main context of the
    /// thread that started them: the GLib thread's must be it, or they never come.
    #[test]
    fn gio_async_answers_reach_the_glib_thread() {
        let (tx, rx) = std::sync::mpsc::channel();
        crate::services::glib::spawn(move || {
            let file = gio::File::for_path("/");
            file.query_info_async(
                "standard::type",
                gio::FileQueryInfoFlags::NONE,
                glib::Priority::DEFAULT,
                None::<&gio::Cancellable>,
                move |r| {
                    let _ = tx.send((r.is_ok(), std::thread::current().name().map(String::from)));
                },
            );
        });
        let (ok, thread) = rx
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the async answer never came");
        assert!(ok);
        assert_eq!(thread.as_deref(), Some("ewe-files-glib"));
    }
}
