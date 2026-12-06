//! The event bus. `ewe-files-core` speaks through an [`Emit`] callback (an event
//! name and a JSON payload: `fs-changed`, `devices-changed`, `op-progress`,
//! `search-results`, `size-progress`, `eep-activity`, `mount-ask`…). Here every
//! such event goes into one channel, and one `Subscription` turns it into
//! [`Message::Event`](crate::app::Message::Event). Phase-2 modules add nothing
//! here: they match the names they own in their own `on_event`.

use std::sync::{Mutex, OnceLock};

use ewe::iced::Subscription;
use ewe::iced::futures::{SinkExt, Stream};
use ewe_files_core::Emit;
use tokio::sync::mpsc;

/// One event from the back end.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub name: String,
    pub payload: serde_json::Value,
}

struct Bus {
    tx: mpsc::UnboundedSender<Event>,
    rx: Mutex<Option<mpsc::UnboundedReceiver<Event>>>,
}

static BUS: OnceLock<Bus> = OnceLock::new();

fn bus() -> &'static Bus {
    BUS.get_or_init(|| {
        let (tx, rx) = mpsc::unbounded_channel();
        Bus {
            tx,
            rx: Mutex::new(Some(rx)),
        }
    })
}

/// The callback to hand the back end (`Watches::set`, `Ops::new`, `devices::init`…).
pub fn emitter() -> Emit {
    let tx = bus().tx.clone();
    std::sync::Arc::new(move |name: &str, payload: serde_json::Value| {
        let _ = tx.send(Event {
            name: name.to_string(),
            payload,
        });
    })
}

/// Put an event on the bus from the app itself.
pub fn emit(name: &str, payload: serde_json::Value) {
    let _ = bus().tx.send(Event {
        name: name.to_string(),
        payload,
    });
}

/// Every event, as a subscription (one per process: the receiver is taken once).
pub fn subscription() -> Subscription<Event> {
    Subscription::run(stream)
}

fn stream() -> impl Stream<Item = Event> {
    ewe::iced::stream::channel(
        16,
        async |mut out: ewe::iced::futures::channel::mpsc::Sender<Event>| {
            let rx = bus().rx.lock().ok().and_then(|mut g| g.take());
            let Some(mut rx) = rx else {
                return std::future::pending().await;
            };
            while let Some(e) = rx.recv().await {
                if out.send(e).await.is_err() {
                    break;
                }
            }
        },
    )
}
