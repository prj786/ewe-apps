//! The crate's tokio runtime: the phones watcher and the FileManager1 service are
//! async (zbus over tokio) and need somewhere to run whatever UI hosts the crate.
//! Two worker threads, started on first use, named so they read in `top`.

use std::sync::LazyLock;

use tokio::runtime::Runtime;

static RUNTIME: LazyLock<Runtime> = LazyLock::new(|| {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .thread_name("ewe-files-core")
        .enable_all()
        .build()
        .expect("tokio runtime")
});

/// The runtime (a reference to it; `rt().block_on(..)` from a plain thread).
pub fn rt() -> &'static Runtime {
    &RUNTIME
}

/// Run a future on the runtime and forget it.
pub fn spawn<F>(future: F)
where
    F: std::future::Future + Send + 'static,
    F::Output: Send + 'static,
{
    RUNTIME.spawn(future);
}
