//! MPRIS for the Tauri Player: `ewe-player-core`'s server (`org.mpris.MediaPlayer2.ewe-player`)
//! with its method calls handed to the webview as the `mpris-command` event — `raise` and
//! `quit` are done here, on the window and the app.

use std::sync::Arc;

pub use ewe_player_core::mpris::{BUS_SUFFIX, Mpris, MprisCommand, MprisUpdate, TrackMeta};
use tauri::{AppHandle, Emitter, Manager};

/// Start the server; the name appears on the bus a moment later.
pub fn start(app: AppHandle) -> Mpris {
    Mpris::start(
        BUS_SUFFIX,
        "ewe Player",
        "ewe-player",
        Arc::new(move |c: MprisCommand| match c.action {
            "raise" => {
                if let Some(win) = app.get_webview_window("main") {
                    let _ = win.unminimize();
                    let _ = win.show();
                    let _ = win.set_focus();
                }
            }
            "quit" => app.exit(0),
            _ => {
                let _ = app.emit("mpris-command", c);
            }
        }),
    )
}
