//! The app runtime, app-side: libewe's `ewe::app::run` (libewe main, the rev the workspace pins,
//! `crates/libewe/src/app/mod.rs`) with one difference — **the main window is
//! transparent**: `window::Settings.transparent` and a clear background, so the video's
//! sub-surface below the window shows through wherever the view draws nothing (the
//! design: docs/PLAYER-LIBEWE.md, "Decisions"). libewe's runtime gives every window the
//! theme's `surface-base` and has no `transparent` (libewe ask 1: `Settings::transparent`);
//! the day it does, `main.rs` calls `ewe::app::run::<Player>()` and this file goes.
//!
//! Everything else is libewe's behaviour, through libewe's public pieces: `--version`
//! JSON, one instance (`org.ewe.<id>` → `org.ewe.App1.Activate(argv, cwd)` at
//! `/org/ewe/App`, the same protocol), the live theme, the shortcut map, a focus scope
//! around the view, the main window's size remembered (`window.json` in the app's state
//! folder), and drops from other apps as libewe's runtime arranges them: iced's text
//! clipboard served by libewe's transfer worker (`transfer::serve_text_clipboard`, before
//! the window opens — the app's ONE `wl_data_device`, which Hyprland needs to hand it a
//! drag) and the window attached to that worker (`transfer::attach` / `detach`; the worker
//! refuses drags over a window it was not told about). What this copy cannot do (libewe
//! keeps it crate-private): a key that closed a menu reaching no shortcut
//! (`shortcuts::take_spent`) — the player's Esc shortcut checks its menus itself, and a
//! bar menu closed by Esc notes the press ([`presses`]) so the same Esc does not also leave
//! fullscreen or the mini window.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use ewe::app::{App, Args, Core, MAIN, Window};
use ewe::ewe_desktop::state::{AppState, WindowState};
use ewe::iced::futures::SinkExt;
use ewe::iced::keyboard::{self, Key, Modifiers};
use ewe::iced::{self, Color, Event, Size, Subscription, Task, window};
use ewe::theme::Theme;
use tokio::sync::mpsc;

/// The runtime's own messages around the app's.
#[derive(Debug, Clone)]
pub enum Message<M> {
    App(M),
    Theme(Arc<ewe::tokens::Tokens>),
    Activate(Args),
    Opened(window::Id, Size),
    Closed(window::Id),
    Resized(window::Id, Size),
    Maximized(window::Id, bool),
    Key(Key, Modifiers, bool),
    SaveWindow,
}

struct Runtime<A: App> {
    app: A,
    core: Core,
    /// The size to remember: the last one while not maximized.
    restore: Size,
    maximized: bool,
    dirty: bool,
}

static ACTIVATIONS: OnceLock<Mutex<Option<mpsc::UnboundedReceiver<Args>>>> = OnceLock::new();

/// Every key press the window heard, counted as it is heard (after the widgets had it,
/// before the app's update): libewe's `shortcuts::take_spent` is crate-private, so an
/// app-side overlay that closed on a press notes [`presses`] and the shortcut that
/// follows from the same press sees it was spent.
static PRESSES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// How many key presses the window has heard so far.
pub fn presses() -> u64 {
    PRESSES.load(std::sync::atomic::Ordering::SeqCst)
}

/// A key press was heard (the runtime; tests, standing in for a press).
pub fn heard_press() {
    PRESSES.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
}

/// Run the app (see the module docs).
pub fn run<A: App>() -> iced::Result {
    let args = Args::from_env();
    if args.has("--version") {
        println!(
            "{}",
            serde_json::json!({
                "ok": true,
                "name": A::ID,
                "product": A::NAME,
                "version": A::VERSION,
                "toolkit": format!("libewe {}", ewe::app::TOOLKIT_VERSION),
            })
        );
        std::process::exit(0);
    }
    ewe::desktop::init(A::ID, A::NAME, A::VERSION);
    let settings = A::settings();
    if settings.single_instance {
        match single::claim(A::ID, &args) {
            single::Claim::Primary(rx) => {
                let _ = ACTIVATIONS.set(Mutex::new(Some(rx)));
            }
            single::Claim::Forwarded => std::process::exit(0),
            single::Claim::NoBus => {}
        }
    }
    // iced's text clipboard from libewe's transfer worker, before the window connects
    // one: the app's only data device, so drags from other apps reach it on Hyprland
    // (which offers a drag to a client's FIRST data device only)
    ewe::transfer::serve_text_clipboard();
    let mut daemon = iced::daemon(
        move || boot::<A>(args.clone(), settings.clone()),
        update::<A>,
        view::<A>,
    )
    .title(|r: &Runtime<A>, _: window::Id| r.app.title())
    .theme(|_: &Runtime<A>, _: window::Id| ewe::theme::current())
    // the hole: the sub-surface below the window shows wherever nothing is drawn
    .style(|_: &Runtime<A>, t: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: iced::theme::Base::base(t).text_color,
    })
    .subscription(subscription::<A>)
    .default_font(ewe::font::SANS);
    for face in ewe::font::FILES {
        daemon = daemon.font(*face);
    }
    daemon.run()
}

fn boot<A: App>(
    args: Args,
    settings: ewe::app::Settings,
) -> (Runtime<A>, Task<Message<A::Message>>) {
    let remembered: Option<WindowState> = settings
        .remember_windows
        .then(|| AppState::new(A::ID).load("window"))
        .flatten();
    let (size, maximized) = match remembered {
        Some(w) => (Size::new(w.width, w.height), w.maximized),
        None => (settings.size, false),
    };
    let (id, open) = window::open(window::Settings {
        size,
        maximized,
        min_size: settings.min_size,
        resizable: settings.resizable,
        decorations: false,
        transparent: true,
        exit_on_close_request: true,
        platform_specific: window::settings::PlatformSpecific {
            application_id: A::ID.to_string(),
            ..Default::default()
        },
        ..Default::default()
    });
    let mut core = Core::headless(A::ID, A::NAME, A::VERSION, size);
    core.args = args;
    core.window = Some(id);
    core.windows = vec![Window::new(id, MAIN, size)];
    let (app, task) = A::init(&core);
    let r = Runtime {
        app,
        core,
        restore: size,
        maximized,
        dirty: false,
    };
    (r, Task::batch([task.map(Message::App), open.discard()]))
}

fn update<A: App>(r: &mut Runtime<A>, message: Message<A::Message>) -> Task<Message<A::Message>> {
    match message {
        Message::App(m) => r.app.update(&r.core, m).map(Message::App),
        Message::Theme(tokens) => {
            ewe::theme::set((*tokens).clone());
            r.app.theme_changed(&r.core).map(Message::App)
        }
        Message::Activate(args) => {
            let raise = r
                .core
                .window
                .map(window::gain_focus)
                .unwrap_or_else(Task::none);
            let task = r.app.activate(&r.core, args).map(Message::App);
            Task::batch([raise, task])
        }
        Message::Opened(id, size) => {
            r.core.window = Some(id);
            r.core.window_size = size;
            r.core.windows = vec![Window::new(id, MAIN, size)];
            let w = r.core.windows[0].clone();
            // the window's Wayland surface to the transfer worker: drops from other apps
            let attach = ewe::transfer::attach(id).discard();
            Task::batch([attach, r.app.window_opened(&r.core, &w).map(Message::App)])
        }
        Message::Closed(id) => {
            ewe::transfer::detach(id);
            let Some(w) = r.core.window(id).cloned() else {
                return Task::none();
            };
            save_window(A::ID, r);
            r.core.windows.clear();
            let task = r.app.window_closed(&r.core, w).map(Message::App);
            Task::batch([task, iced::exit()])
        }
        Message::Resized(id, size) => {
            r.core.window_size = size;
            if let Some(w) = r.core.windows.iter_mut().find(|w| w.id == id) {
                w.size = size;
            }
            window::is_maximized(id).map(move |m| Message::Maximized(id, m))
        }
        Message::Maximized(_, maximized) => {
            r.maximized = maximized;
            if !maximized {
                r.restore = r.core.window_size;
            }
            r.dirty = true;
            Task::none()
        }
        Message::Key(key, modifiers, captured) => {
            let map = r.app.shortcuts();
            match map.dispatch(&key, modifiers, captured).cloned() {
                Some(m) => r.app.update(&r.core, m).map(Message::App),
                None => Task::none(),
            }
        }
        Message::SaveWindow => {
            if r.dirty {
                save_window(A::ID, r);
                r.dirty = false;
            }
            Task::none()
        }
    }
}

fn save_window<A: App>(id: &str, r: &Runtime<A>) {
    if !A::settings().remember_windows {
        return;
    }
    let state = WindowState {
        width: r.restore.width,
        height: r.restore.height,
        maximized: r.maximized,
    };
    let _ = AppState::new(id).save("window", &state);
}

fn view<A: App>(r: &Runtime<A>, _: window::Id) -> ewe::Element<'_, Message<A::Message>> {
    ewe::focus::scope(r.app.view(&r.core).map(Message::App)).into()
}

fn subscription<A: App>(r: &Runtime<A>) -> Subscription<Message<A::Message>> {
    let mut subs = vec![
        r.app.subscription().map(Message::App),
        Subscription::run(theme_stream).map(Message::Theme),
        Subscription::run(activation_stream).map(Message::Activate),
        window::events().filter_map(|(id, e)| match e {
            window::Event::Opened { size, .. } => Some(Message::Opened(id, size)),
            window::Event::Closed => Some(Message::Closed(id)),
            window::Event::Resized(size) => Some(Message::Resized(id, size)),
            _ => None,
        }),
        iced::event::listen_with(key_presses::<A::Message>),
    ];
    if r.dirty {
        // one tick after the last change, not a clock
        subs.push(iced::time::every(Duration::from_millis(500)).map(|_| Message::SaveWindow)); // ewe-lint: allow
    }
    Subscription::batch(subs)
}

fn key_presses<M>(event: Event, status: iced::event::Status, _: window::Id) -> Option<Message<M>> {
    match event {
        Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
            heard_press();
            Some(Message::Key(
                key,
                modifiers,
                status == iced::event::Status::Captured,
            ))
        }
        _ => None,
    }
}

/// `theme-tokens.json`, watched. Silent when `LIBEWE_SCHEME` pins a built-in.
fn theme_stream() -> impl iced::futures::Stream<Item = Arc<ewe::tokens::Tokens>> {
    iced::stream::channel(
        4,
        async |mut out: iced::futures::channel::mpsc::Sender<Arc<ewe::tokens::Tokens>>| {
            if std::env::var_os("LIBEWE_SCHEME").is_some() {
                return std::future::pending().await;
            }
            let (tx, mut rx) = mpsc::unbounded_channel();
            let _watch = ewe::tokens::watch(ewe::tokens::tokens_path(), move |t| {
                let _ = tx.send(t.unwrap_or_else(|| ewe::tokens::Tokens::ewe_dark().clone()));
            });
            if _watch.is_none() {
                return std::future::pending().await;
            }
            while let Some(t) = rx.recv().await {
                if out.send(Arc::new(t)).await.is_err() {
                    break;
                }
            }
        },
    )
}

/// Arguments from later launches.
fn activation_stream() -> impl iced::futures::Stream<Item = Args> {
    iced::stream::channel(
        4,
        async |mut out: iced::futures::channel::mpsc::Sender<Args>| {
            let rx = ACTIVATIONS
                .get()
                .and_then(|m| m.lock().ok().and_then(|mut g| g.take()));
            let Some(mut rx) = rx else {
                return std::future::pending().await;
            };
            while let Some(args) = rx.recv().await {
                if out.send(args).await.is_err() {
                    break;
                }
            }
        },
    )
}

/// One process per app over the session bus — libewe's `app/single.rs`, the same
/// protocol, so a launch of the libewe-run app later reaches this one and back.
pub mod single {
    use super::*;
    use zbus::blocking::{Connection, connection};
    use zbus::interface;

    pub enum Claim {
        /// We own the name; later launches arrive on this channel.
        Primary(mpsc::UnboundedReceiver<Args>),
        /// Another instance took our arguments: exit now.
        Forwarded,
        /// No session bus: run without single instance.
        NoBus,
    }

    pub const PATH: &str = "/org/ewe/App";

    /// The bus name for an app id: `ewe-player-next` → `org.ewe.ewe_player_next`.
    pub fn bus_name(id: &str) -> String {
        let clean: String = id
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        format!("org.ewe.{clean}")
    }

    struct Activator {
        tx: mpsc::UnboundedSender<Args>,
    }

    #[interface(name = "org.ewe.App1")]
    impl Activator {
        fn activate(&self, argv: Vec<String>, cwd: String) {
            let _ = self.tx.send(Args::parse(argv, PathBuf::from(cwd)));
        }
    }

    pub fn claim(id: &str, args: &Args) -> Claim {
        let name = bus_name(id);
        let (tx, rx) = mpsc::unbounded_channel();
        // one instance means no replacing: neither flag (zbus' defaults would let every
        // new launch take the name from the running one)
        let served = connection::Builder::session()
            .map(|b| {
                b.allow_name_replacements(false)
                    .replace_existing_names(false)
            })
            .and_then(|b| b.name(name.as_str()))
            .and_then(|b| b.serve_at(PATH, Activator { tx }))
            .and_then(|b| b.build());
        match served {
            Ok(conn) => {
                // the connection serves on its own thread for the life of the process
                std::mem::forget(conn);
                Claim::Primary(rx)
            }
            Err(zbus::Error::NameTaken) => forward(&name, args),
            Err(e) => match Connection::session() {
                Ok(_) if matches!(e, zbus::Error::FDO(_)) => forward(&name, args),
                _ => Claim::NoBus,
            },
        }
    }

    /// How long a second launch waits for the first to answer.
    const FORWARD_TIMEOUT: Duration = Duration::from_secs(3);

    fn forward(name: &str, args: &Args) -> Claim {
        let name = name.to_string();
        let argv = args.raw.clone();
        let cwd = args.cwd.to_string_lossy().into_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let sent = Connection::session()
                .and_then(|c| {
                    c.call_method(
                        Some(name.as_str()),
                        PATH,
                        Some("org.ewe.App1"),
                        "Activate",
                        &(argv, cwd),
                    )
                })
                .map(|_| ());
            let _ = tx.send(sent.is_ok());
        });
        match rx.recv_timeout(FORWARD_TIMEOUT) {
            Ok(true) => Claim::Forwarded,
            _ => Claim::NoBus,
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn bus_names_are_valid() {
            assert_eq!(
                super::bus_name("ewe-player-next"),
                "org.ewe.ewe_player_next"
            );
            assert_eq!(super::bus_name("ewe-player"), "org.ewe.ewe_player");
        }
    }
}
