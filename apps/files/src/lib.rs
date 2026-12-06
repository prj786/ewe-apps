//! ewe Files on libewe (`docs/FILES-LIBEWE.md`). The back end is `ewe-files-core`;
//! this crate is the window: tabs, places, panes, keys, prefs, thumbnails.
//!
//! - [`app`]: the [`Files`] app — its [`Message`] tree, `update`, `view`,
//!   shortcuts, windows and the `--shot=` scenes.
//! - [`model`]: rows, kinds, prefs, formatting, the pane's state and update.
//! - [`view`]: the top bar, the places panel, the pane (toolbar, crumbs, list,
//!   grid, status), the preview pane, and the seams for menus, dialogs and the
//!   operations panel.
//! - [`services`]: the GLib thread, the event bus from the back end, folder
//!   watches, thumbnails, launch arguments.
//! - [`style`]: the few looks of ewe Files that no design-system card has
//!   (place rows, tab chips, crumbs), built from tokens only.

pub mod app;
pub mod model;
pub mod services;
pub mod style;
pub mod view;

pub use app::{Files, Message};

/// The app's catalogues, English and Georgian.
pub fn catalogue() -> ewe::i18n::Catalogue {
    ewe::i18n::Catalogue::new("ewe-files-app")
        .embed("en", include_str!("../i18n/en/ewe-files-app.ftl"))
        .embed("ka", include_str!("../i18n/ka/ewe-files-app.ftl"))
}

/// Install the catalogues (`main`, tests and shots call it).
pub fn i18n() {
    ewe::i18n::set_app(catalogue());
}

#[cfg(test)]
mod tests {
    #[test]
    fn georgian_has_every_message() {
        let en = ewe::i18n::message_ids(include_str!("../i18n/en/ewe-files-app.ftl"));
        let ka = ewe::i18n::message_ids(include_str!("../i18n/ka/ewe-files-app.ftl"));
        let missing: Vec<&String> = en.iter().filter(|id| !ka.contains(id)).collect();
        assert!(missing.is_empty(), "Georgian lacks {missing:?}");
        assert!(ewe::i18n::check(include_str!("../i18n/ka/ewe-files-app.ftl")).is_ok());
    }
}
