//! Folder watches: `ewe-files-core`'s `Watches` (notify, 200 ms debounce, never
//! its own reads), one per pane, keyed by the pane's id. Changes arrive on the
//! event bus as `fs-changed {key, path}` → the pane lists again, keeping its
//! selection and scroll.

use std::path::Path;
use std::sync::OnceLock;

use ewe_files_core::watch::Watches;

use super::events;
use crate::model::PaneId;

static WATCHES: OnceLock<Watches> = OnceLock::new();

fn watches() -> &'static Watches {
    WATCHES.get_or_init(Watches::default)
}

/// The watch key of a pane.
pub fn key(pane: PaneId) -> String {
    format!("pane/{}", pane.0)
}

/// Watch `path` for this pane (`None` stops its watch).
pub fn set(pane: PaneId, path: Option<&Path>) {
    watches().set(&key(pane), path, events::emitter());
}

/// The pane whose watch an `fs-changed` key names.
pub fn pane_of(key: &str) -> Option<PaneId> {
    key.strip_prefix("pane/")
        .and_then(|n| n.parse().ok())
        .map(PaneId)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip() {
        assert_eq!(pane_of(&key(PaneId(7))), Some(PaneId(7)));
        assert_eq!(pane_of("main/1"), None);
    }
}
