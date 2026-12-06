//! The GLib thread. GIO objects (`AppInfo` launches, the `VolumeMonitor`, a
//! `MountOperation`) need a running main context, and they are not `Send`: they
//! live on one dedicated thread with its own `MainContext` + `MainLoop`. Every
//! GIO call is a closure sent to it; the answer comes back as a `Task` (a oneshot
//! the closure fills). Phase 2 runs the volume monitor there and turns its signals
//! into events on [`crate::services::events`].
//!
//! ```ignore
//! glib::try_call(|| ewe_app_core::mime::launch(None, &paths)).map(Message::Opened)
//! ```
//!
//! A closure that panics does not take the thread (and with it every later
//! GIO call, or the app) down: the panic is caught on the GLib thread and the
//! task answers `Err` with its message.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;

use ewe::iced::Task;
use glib::MainContext;
use tokio::sync::oneshot;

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

/// What a panic said.
fn panic_message(p: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = p.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = p.downcast_ref::<String>() {
        s.clone()
    } else {
        "a GIO call failed".to_string()
    }
}

/// Send `f` to the GLib thread; the receiver gets what it returns, or `Err`
/// when it panicked (caught there) or the thread is gone.
fn invoke<T, F>(f: F) -> oneshot::Receiver<Result<T, String>>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let (tx, rx) = oneshot::channel();
    context().invoke(move || {
        let r = catch_unwind(AssertUnwindSafe(f)).map_err(panic_message);
        let _ = tx.send(r);
    });
    rx
}

/// Run `f` on the GLib thread; the task resolves with what it returns, or
/// `Err` when the call panicked or the thread is gone.
pub fn call<T, F>(f: F) -> Task<Result<T, String>>
where
    T: Send + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    let rx = invoke(f);
    Task::future(async move {
        rx.await
            .unwrap_or_else(|_| Err("the GLib thread is gone".to_string()))
    })
}

/// [`call`] for a closure that answers a `Result` itself: one `Result`, the
/// call's own error or the thread's.
pub fn try_call<T, F>(f: F) -> Task<Result<T, String>>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    call(f).map(|r| r.and_then(|inner| inner))
}

/// [`call`] for a closure whose answer has a default when the call fails.
pub fn call_or_default<T, F>(f: F) -> Task<T>
where
    T: Send + Default + 'static,
    F: FnOnce() -> T + Send + 'static,
{
    call(f).map(Result::unwrap_or_default)
}

/// Run `f` on the GLib thread and forget it (a panic is caught there too).
pub fn spawn<F>(f: F)
where
    F: FnOnce() + Send + 'static,
{
    context().invoke(move || {
        let _ = catch_unwind(AssertUnwindSafe(f));
    });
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

    /// One bad GIO call must not abort the app or take the thread with it.
    #[test]
    fn a_panicking_call_answers_err_and_the_thread_goes_on() {
        let bad = invoke(|| -> u32 { panic!("gio said no") });
        let r = bad.blocking_recv().expect("an answer");
        assert_eq!(r, Err("gio said no".to_string()));
        let good = invoke(|| 7u32);
        assert_eq!(good.blocking_recv().unwrap(), Ok(7));
        spawn(|| panic!("forgotten"));
        let after = invoke(|| std::thread::current().name().map(String::from));
        assert_eq!(
            after.blocking_recv().unwrap(),
            Ok(Some("ewe-files-glib".to_string()))
        );
    }
}
