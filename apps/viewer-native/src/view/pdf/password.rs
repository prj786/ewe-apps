//! A locked PDF (`PdfView.tsx`'s `onPassword` dialog): "This PDF is locked",
//! a password field, Cancel (the tab closes) and Open; a wrong one says so and
//! asks again. The password is a [`Secret`]: its bytes are zeroed when it goes,
//! it prints as `Secret(…)` (a message is never logged with it), it is handed
//! to the engine's workers only to open their documents and dropped right
//! after, and it is never remembered (positions.json holds the page, the zoom,
//! the mode and the turn, nothing else).

use ewe::prelude::*;
use ewe::widget::{column, dialog, text_field};
use zeroize::Zeroizing;

/// A password, zeroed when dropped, never printed.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(s: String) -> Secret {
        Secret(Zeroizing::new(s))
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret(…)")
    }
}

/// The dialog's state: what is typed, and whether the last try was wrong.
#[derive(Debug, Default)]
pub struct Unlock {
    pub text: Secret,
    pub wrong: bool,
}

pub fn field_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("viewer-pdf-password")
}

/// The dialog: `on_input` takes what is typed, `open` tries it, `cancel` closes
/// the tab (Esc too: the dialog cannot be dismissed otherwise).
pub fn dialog_view<'a, M: Clone + 'a>(
    unlock: &'a Unlock,
    on_input: impl Fn(Secret) -> M + 'a,
    open: M,
    cancel: M,
) -> ewe::widget::Dialog<'a, M> {
    let field = text_field("Password", unlock.text.expose())
        .icon("lock")
        .secure(true)
        .id(field_id())
        .on_input(move |s| on_input(Secret::new(s)))
        .on_submit(open.clone());
    dialog("This PDF is locked")
        .description(if unlock.wrong {
            "That password did not open it. Try again."
        } else {
            "Type the password to open it."
        })
        .push(column![field].width(Length::Fill))
        .primary_action("Open", open)
        .secondary_action("Cancel", cancel.clone())
        .on_close(cancel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_never_prints() {
        let s = Secret::new("hunter2".into());
        assert_eq!(format!("{s:?}"), "Secret(…)");
        assert_eq!(s.expose(), "hunter2");
        let u = Unlock {
            text: s,
            wrong: true,
        };
        assert!(!format!("{u:?}").contains("hunter2"));
    }
}
