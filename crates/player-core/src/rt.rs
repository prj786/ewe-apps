//! The crate's own tokio runtime: one worker thread for the session bus (MPRIS, the
//! idle inhibit), so the back end works the same under Tauri, under libewe and in tests.

use std::future::Future;
use std::sync::OnceLock;

fn runtime() -> &'static tokio::runtime::Runtime {
    static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .thread_name("player-bus")
            .enable_all()
            .build()
            .expect("a tokio runtime for the session bus")
    })
}

/// Run `fut` on the crate's runtime.
pub fn spawn<F>(fut: F) -> tokio::task::JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    runtime().spawn(fut)
}

/// Wait for `fut` on the crate's runtime from a thread that is not one of its own
/// (a worker of the app, a test).
pub fn block_on<F: Future>(fut: F) -> F::Output {
    runtime().block_on(fut)
}
