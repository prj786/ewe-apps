//! **Seam: dialogs** (phase 2b, with [`super::menus`]). One [`Dialog`] variant
//! per dialog of the old `dialogs.tsx` (properties + permissions + live size,
//! open with, connect to server + credentials, rename many, compress, run,
//! archive, path, confirm) and the Install view. The window shows at most one:
//! `files.dialog`, drawn with libewe's `modal` over the window.
//!
//! How to add one: a variant here (with its own state), its words in the
//! catalogue, its `view` arm in [`view`], its messages in [`Msg`] and their
//! handling in [`update`]. Keys inside a dialog stay with it: `app.rs` ignores
//! the shortcut map while `files.dialog` is `Some`.

use ewe::app::Core;
use ewe::iced::Task;
use ewe::widget::{Dialog as DialogCard, alert_dialog};

use crate::app::{Files, Message};

/// Which dialog is open (phase 2 adds one variant per dialog).
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    /// Connect to a server… (the plug button).
    Connect,
}

/// What the dialogs do.
#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    Open(Dialog),
    Close,
}

pub fn update(files: &mut Files, _core: &Core, msg: Msg) -> Task<Message> {
    match msg {
        Msg::Open(d) => {
            files.dialog = Some(d);
            Task::none()
        }
        Msg::Close => {
            files.dialog = None;
            Task::none()
        }
    }
}

/// The open dialog's card, for `modal(base, dialogs::view(files))`.
pub fn view(files: &Files) -> Option<DialogCard<'_, Message>> {
    let d = files.dialog.as_ref()?;
    Some(match d {
        Dialog::Connect => alert_dialog(ewe::tr!("files-connect-title"))
            .description(ewe::tr!("files-soon"))
            .secondary_action(ewe::tr!("libewe-close"), Message::Dialog(Msg::Close))
            .on_close(Message::Dialog(Msg::Close)),
    })
}
