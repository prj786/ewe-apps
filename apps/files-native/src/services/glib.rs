//! The GLib thread. GIO objects (`AppInfo` launches, the `VolumeMonitor`, a
//! `MountOperation`) need a running main context, and they are not `Send`: they
//! live on one dedicated thread with its own `MainContext` + `MainLoop`. Every
//! GIO call is a closure sent to it; the answer comes back as a `Task` (a oneshot
//! the closure fills). Phase 2 runs the volume monitor there and turns its signals
//! into events on [`crate::services::events`].
//!
//! ```ignore
//! glib::call(|| ewe_app_core::mime::launch(None, &paths)).map(Message::Opened)
//! ```

use std::sync::OnceLock;

use ewe::iced::Task;
use glib::MainContext;

static CONTEXT: OnceLock<MainContext> = OnceLock::new();

/// The thread's main context (started on first use).
fn context() -> &'static MainContext {
    CONTEXT.get_or_init(|| {
        let ctx = MainContext::new();
        let for_thread = ctx.clone();
        std::thread::Builder::new()
            .name("ewe-files-glib".into())
            .spawn(move || {
                // GIO's thread-default context: everything created on this
                // thread (monitors, operations) dispatches here. Acquiring it is
                // not enough: an async answer (a mount's result, `ask-password`,
                // the volume monitor's signals) goes to the context that was the
                // thread-default when the call was made — pushed, or never seen.
                let main_loop = glib::MainLoop::new(Some(&for_thread), false);
                for_thread
                    .with_thread_default(|| main_loop.run())
                    .expect("the GLib thread's context");
            })
            .expect("the GLib thread");
        ctx
    })
}

/// Start the thread now (at start-up, so the first GIO call does not pay for it).
pub fn start() {
    let _ = context();
}

/// Run `f` on the GLib thread; the task resolves with what it returns.
pub fn call<T, F>(f: F) -> Task<T>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let (tx, rx) = tokio::sync::oneshot::channel();
    let ctx = context().clone();
    Task::future(async move {
        ctx.invoke(move || {
            let _ = tx.send(f());
        });
        rx.await.expect("the GLib thread answers")
    })
}

/// Run `f` on the GLib thread and forget it.
pub fn spawn<F>(f: F)
where
    F: FnOnce() + Send + 'static,
{
    context().invoke(f);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn closures_run_on_the_glib_thread() {
        let (tx, rx) = std::sync::mpsc::channel();
        spawn(move || {
            let _ = tx.send(std::thread::current().name().map(String::from));
        });
        let name = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(name.as_deref(), Some("ewe-files-glib"));
    }
}
