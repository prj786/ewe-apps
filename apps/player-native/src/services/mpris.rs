//! `org.mpris.MediaPlayer2.<app id>` (ewe-player-core's server): the app pushes its
//! state with `Mpris::update`; method calls from the bus (the shell's media card, media
//! keys, playerctl, Shaun) come back here as messages through [`subscription`].

use std::sync::{Arc, Mutex, OnceLock};

use ewe::iced::Subscription;
use ewe::iced::futures::{SinkExt, Stream};
use ewe_player_core::mpris::{Mpris, MprisCommand};
use tokio::sync::mpsc;

struct Bus {
    tx: mpsc::UnboundedSender<MprisCommand>,
    rx: Mutex<Option<mpsc::UnboundedReceiver<MprisCommand>>>,
}

fn bus() -> &'static Bus {
    static BUS: OnceLock<Bus> = OnceLock::new();
    BUS.get_or_init(|| {
        let (tx, rx) = mpsc::unbounded_channel();
        Bus {
            tx,
            rx: Mutex::new(Some(rx)),
        }
    })
}

/// Start the server: `org.mpris.MediaPlayer2.<id>`, DesktopEntry `<id>`.
pub fn start(id: &str, identity: &str) -> Mpris {
    Mpris::start(
        id,
        identity,
        id,
        Arc::new(|c: MprisCommand| {
            let _ = bus().tx.send(c);
        }),
    )
}

pub fn subscription() -> Subscription<MprisCommand> {
    Subscription::run(stream)
}

fn stream() -> impl Stream<Item = MprisCommand> {
    ewe::iced::stream::channel(
        8,
        async |mut out: ewe::iced::futures::channel::mpsc::Sender<MprisCommand>| {
            let rx = bus().rx.lock().ok().and_then(|mut g| g.take());
            let Some(mut rx) = rx else {
                return std::future::pending().await;
            };
            while let Some(c) = rx.recv().await {
                if out.send(c).await.is_err() {
                    break;
                }
            }
        },
    )
}
