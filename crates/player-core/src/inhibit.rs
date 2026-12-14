//! Keep the screen awake while a video plays: `org.freedesktop.ScreenSaver.Inhibit` on the
//! session bus. hypridle serves that interface in ewe (`ignore_dbus_inhibit = false` in
//! `dotfiles/hypr/hypridle.conf`), so one cookie holds off dim, lock and suspend.
//!
//! hypridle (0.1.8) does not watch the caller's connection: a cookie lives until
//! `UnInhibit`, whoever dies. So the inhibitor is ONE task with ONE connection that runs
//! every request in the order it was made (an on and an off a few ms apart can no longer
//! land the other way round and leave the screen inhibited while paused), the window's
//! close waits for the release ([`Inhibitor::release_blocking`]), and a SIGTERM / SIGINT /
//! SIGHUP while a cookie is held releases it before the process ends. A crash (the
//! release build aborts on a panic) still leaves it to hypridle.

use std::sync::OnceLock;
use std::time::Duration;

use mpris_server::zbus;
use tokio::sync::{mpsc, oneshot};

const DEST: &str = "org.freedesktop.ScreenSaver";
const PATH: &str = "/org/freedesktop/ScreenSaver";

/// Where an answer goes: an awaiting caller, a blocked thread, or nobody (said in the log).
enum Reply {
    Async(oneshot::Sender<Result<bool, String>>),
    Sync(std::sync::mpsc::Sender<Result<bool, String>>),
    Log,
}

struct Req {
    on: bool,
    reply: Reply,
}

/// The inhibitor: a handle to its task (clones share it).
#[derive(Clone)]
pub struct Inhibitor {
    tx: mpsc::UnboundedSender<Req>,
}

impl Default for Inhibitor {
    /// On the session bus (connected at the first request).
    fn default() -> Self {
        Self::start(None, true)
    }
}

impl Inhibitor {
    /// On a connection of the caller's (tests: a private bus or a peer); no signal handler.
    pub fn with_connection(conn: zbus::Connection) -> Self {
        Self::start(Some(conn), false)
    }

    fn start(conn: Option<zbus::Connection>, signals: bool) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        crate::rt::spawn(serve(rx, conn, signals.then(|| tx.clone())));
        Inhibitor { tx }
    }

    /// Turn the inhibit on or off and wait for the answer; idempotent. Errors (no bus, no
    /// hypridle) come back as text ("Could not keep the screen awake").
    pub async fn set(&self, on: bool) -> Result<bool, String> {
        let (reply, answer) = oneshot::channel();
        self.tx
            .send(Req {
                on,
                reply: Reply::Async(reply),
            })
            .map_err(|_| "the inhibitor has stopped".to_string())?;
        answer
            .await
            .map_err(|_| "the inhibitor has stopped".to_string())?
    }

    /// Ask for on or off without waiting (in order with every other request); a failure
    /// is said in the log.
    pub fn request(&self, on: bool) {
        let _ = self.tx.send(Req {
            on,
            reply: Reply::Log,
        });
    }

    /// Release from a thread that may not wait long (the window closing): `true` when
    /// the screen is no longer inhibited by us within `limit`.
    pub fn release_blocking(&self, limit: Duration) -> bool {
        let (reply, answer) = std::sync::mpsc::channel();
        if self
            .tx
            .send(Req {
                on: false,
                reply: Reply::Sync(reply),
            })
            .is_err()
        {
            return false;
        }
        matches!(answer.recv_timeout(limit), Ok(Ok(false)))
    }
}

/// The task: one connection, one cookie, the requests in order.
async fn serve(
    mut rx: mpsc::UnboundedReceiver<Req>,
    mut conn: Option<zbus::Connection>,
    signals: Option<mpsc::UnboundedSender<Req>>,
) {
    let mut cookie: Option<u32> = None;
    while let Some(req) = rx.recv().await {
        let result = apply(req.on, &mut cookie, &mut conn).await;
        if cookie.is_some()
            && let Some(tx) = &signals
        {
            watch_signals(tx.clone());
        }
        match req.reply {
            Reply::Async(r) => {
                let _ = r.send(result);
            }
            Reply::Sync(r) => {
                let _ = r.send(result);
            }
            Reply::Log => {
                if let Err(e) = result {
                    eprintln!("ewe-player: could not keep the screen awake: {e}");
                }
            }
        }
    }
}

async fn apply(
    on: bool,
    cookie: &mut Option<u32>,
    conn: &mut Option<zbus::Connection>,
) -> Result<bool, String> {
    match (on, *cookie) {
        (true, Some(_)) => Ok(true),
        (false, None) => Ok(false),
        (true, None) => {
            let c = connection(conn).await?;
            let reply = c
                .call_method(
                    Some(DEST),
                    PATH,
                    Some(DEST),
                    "Inhibit",
                    &("ewe Player", "Playing a video"),
                )
                .await
                .map_err(|e| e.to_string())?;
            let got: u32 = reply.body().deserialize().map_err(|e| e.to_string())?;
            *cookie = Some(got);
            Ok(true)
        }
        (false, Some(held)) => {
            // forgotten whatever the answer: a cookie the bus refused is no use again
            *cookie = None;
            let c = connection(conn).await?;
            c.call_method(Some(DEST), PATH, Some(DEST), "UnInhibit", &(held,))
                .await
                .map_err(|e| e.to_string())?;
            Ok(false)
        }
    }
}

/// The task's one connection, made at the first need.
async fn connection(conn: &mut Option<zbus::Connection>) -> Result<zbus::Connection, String> {
    if let Some(c) = conn {
        return Ok(c.clone());
    }
    let c = zbus::Connection::session()
        .await
        .map_err(|e| e.to_string())?;
    *conn = Some(c.clone());
    Ok(c)
}

/// Once per process, from the first cookie on: the end signals release it, then the
/// process ends as the signal would have ended it (status 128 + the signal).
fn watch_signals(tx: mpsc::UnboundedSender<Req>) {
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        use tokio::signal::unix::{SignalKind, signal};
        crate::rt::spawn(async move {
            let (Ok(mut term), Ok(mut int), Ok(mut hup)) = (
                signal(SignalKind::terminate()),
                signal(SignalKind::interrupt()),
                signal(SignalKind::hangup()),
            ) else {
                return;
            };
            let code = tokio::select! {
                _ = term.recv() => 15,
                _ = int.recv() => 2,
                _ = hup.recv() => 1,
            };
            let (reply, answer) = oneshot::channel();
            if tx
                .send(Req {
                    on: false,
                    reply: Reply::Async(reply),
                })
                .is_ok()
            {
                let _ = tokio::time::timeout(Duration::from_millis(500), answer).await;
            }
            std::process::exit(128 + code);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;
    use std::sync::{Arc, Mutex};

    /// hypridle's side: the cookies it holds.
    struct Idle {
        live: Arc<Mutex<HashSet<u32>>>,
        next: u32,
    }

    #[zbus::interface(name = "org.freedesktop.ScreenSaver")]
    impl Idle {
        async fn inhibit(&mut self, _app: &str, _reason: &str) -> u32 {
            // a little slower than the release: the race 0.8.1's port lost
            tokio::time::sleep(Duration::from_millis(30)).await;
            self.next += 1;
            self.live.lock().unwrap().insert(self.next);
            self.next
        }
        async fn un_inhibit(&mut self, cookie: u32) {
            self.live.lock().unwrap().remove(&cookie);
        }
    }

    /// A peer connection to a fake hypridle (no bus daemon, nothing of the owner's).
    fn idle() -> (Inhibitor, Arc<Mutex<HashSet<u32>>>) {
        let live = Arc::new(Mutex::new(HashSet::new()));
        let (a, b) = std::os::unix::net::UnixStream::pair().unwrap();
        let service = Idle {
            live: live.clone(),
            next: 0,
        };
        let conn = crate::rt::block_on(async move {
            let guid = zbus::Guid::from_static_str("0123456789abcdef0123456789abcdef").unwrap();
            let server = async {
                zbus::connection::Builder::unix_stream(a)
                    .server(guid)
                    .p2p()
                    .serve_at(PATH, service)
                    .build()
                    .await
            };
            let client = async {
                zbus::connection::Builder::unix_stream(b)
                    .p2p()
                    .build()
                    .await
            };
            let (s, c) = tokio::join!(server, client);
            // the server side lives as long as the test process (leaked on purpose)
            std::mem::forget(s.unwrap());
            c.unwrap()
        });
        (Inhibitor::with_connection(conn), live)
    }

    #[test]
    fn on_then_off_at_once_ends_off() {
        let (i, live) = idle();
        // the native app's way: fire and forget, a pause right after the play
        for _ in 0..5 {
            i.request(true);
            i.request(false);
        }
        assert!(i.release_blocking(Duration::from_secs(5)));
        assert!(live.lock().unwrap().is_empty(), "a cookie stayed behind");
        // and the awaited way (the Tauri Player's command)
        let (on, off) = crate::rt::block_on(async {
            let on = i.set(true);
            let off = i.set(false);
            tokio::join!(on, off)
        });
        assert_eq!((on, off), (Ok(true), Ok(false)));
        assert!(live.lock().unwrap().is_empty());
    }

    #[test]
    fn closing_waits_for_the_release() {
        let (i, live) = idle();
        i.request(true);
        // the window closes while the Inhibit is still on its way
        assert!(i.release_blocking(Duration::from_secs(5)));
        assert!(live.lock().unwrap().is_empty());
        // one cookie at a time, however often it is asked for
        assert_eq!(crate::rt::block_on(i.set(true)), Ok(true));
        assert_eq!(crate::rt::block_on(i.set(true)), Ok(true));
        assert_eq!(live.lock().unwrap().len(), 1);
        assert!(i.release_blocking(Duration::from_secs(5)));
        assert!(live.lock().unwrap().is_empty());
    }

    #[test]
    fn without_a_bus_it_says_so_and_never_hangs_the_close() {
        // the peer hangs up: every call fails, the close does not wait past its limit
        let (a, b) = std::os::unix::net::UnixStream::pair().unwrap();
        drop(a);
        let conn = crate::rt::block_on(async {
            zbus::connection::Builder::unix_stream(b)
                .p2p()
                .build()
                .await
        });
        // a peer that is gone cannot even be connected to: nothing to test past that
        let Ok(conn) = conn else { return };
        let i = Inhibitor::with_connection(conn);
        assert!(crate::rt::block_on(i.set(true)).is_err());
        let t = std::time::Instant::now();
        let _ = i.release_blocking(Duration::from_millis(300));
        assert!(t.elapsed() < Duration::from_secs(2));
    }
}
