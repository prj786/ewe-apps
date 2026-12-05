//! The few looks of ewe Files no design-system card has, as `files.css` wrote
//! them, from tokens only: place rows, tab chips, crumbs, the view switch, column
//! headers, the sunken fields. Each is a `Button::custom` / `Container::custom`
//! closure over the theme's colours and shapes.

use ewe::iced::widget::{button, container};
use ewe::iced::{Border, Shadow};
use ewe::theme::{self, Button, Container, Theme, bg, color, outline, rounded, shadow};

fn plain(fill: Option<ewe::tokens::Rgba>, text: ewe::tokens::Rgba, radius: f32) -> button::Style {
    button::Style {
        background: fill.map(bg),
        text_color: color(text),
        border: rounded(radius),
        shadow: Shadow::default(),
        snap: true,
    }
}

/// `.fm-place`: `text-secondary`, `surface-hover` on hover; active =
/// `surface-selected` + `text-primary` + `shadow-sm`; `setup` / `offline` rows in
/// `text-muted`.
pub fn place(active: bool, muted: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let c = &t.tokens().color;
        let r = t.tokens().shape.secondary;
        if active {
            return button::Style {
                shadow: shadow(t.tokens().shadow.sm),
                ..plain(Some(c.surface_selected), c.text_primary, r)
            };
        }
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_hover), c.text_primary, r)
            }
            _ => plain(
                None,
                if muted {
                    c.text_muted
                } else {
                    c.text_secondary
                },
                r,
            ),
        }
    })
}

/// `.tab`: `text-secondary`, a transparent outline, `primary` radius; selected =
/// `surface-selected` + `border-subtle` + `text-primary` + `shadow-sm`.
pub fn tab(selected: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let r = tk.shape.primary;
        if selected {
            return button::Style {
                shadow: shadow(tk.shadow.sm),
                border: outline(c.border_subtle, tk.shape.border_1, r),
                ..plain(Some(c.surface_selected), c.text_primary, r)
            };
        }
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_hover), c.text_primary, r)
            }
            _ => plain(None, c.text_secondary, r),
        }
    })
}

/// `.tab-close`: `text-muted`, `surface-pressed` on hover, `secondary` radius.
pub fn tab_close() -> Button<'static> {
    Button::custom(|t: &Theme, status| {
        let c = &t.tokens().color;
        let r = t.tokens().shape.secondary;
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_pressed), c.text_primary, r)
            }
            _ => plain(None, c.text_muted, r),
        }
    })
}

/// `.fm-crumb`: `text-secondary` (`text-primary` for the last), `surface-hover` on hover.
pub fn crumb(last: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let c = &t.tokens().color;
        let r = t.tokens().shape.secondary;
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_hover), c.text_primary, r)
            }
            _ => plain(
                None,
                if last {
                    c.text_primary
                } else {
                    c.text_secondary
                },
                r,
            ),
        }
    })
}

/// `.fm-view`: one of the two view buttons; on = `surface-overlay` +
/// `text-primary` + `shadow-sm`, off = `text-muted`.
pub fn view_switch(on: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let r = tk.shape.secondary;
        if on {
            return button::Style {
                shadow: shadow(tk.shadow.sm),
                ..plain(Some(c.surface_overlay), c.text_primary, r)
            };
        }
        match status {
            button::Status::Hovered | button::Status::Pressed => plain(None, c.text_primary, r),
            _ => plain(None, c.text_muted, r),
        }
    })
}

/// `.fm-head .fm-col`: `text-muted`, `text-primary` when it sorts.
pub fn column_header(on: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, _status| {
        let c = &t.tokens().color;
        plain(None, if on { c.text_primary } else { c.text_muted }, 0.0)
    })
}

/// A row or tile that is selected: `accent-subtle` behind it (`.fm-row.selected`,
/// `.fm-tile.selected`).
pub fn selected(radius: f32) -> Container<'static> {
    Container::custom(move |t: &Theme| container::Style {
        background: Some(bg(t.tokens().color.accent_subtle)),
        border: rounded(radius),
        ..container::Style::default()
    })
}

/// `.fm-crumbs` / `.fm-filter` / `.fm-views`: a `surface-sunken` well with the
/// `primary` radius; `focused` draws the `focus-ring` inside (the editing path,
/// the filter with the keyboard), `on` the accent outline (a filter that narrows).
pub fn well(focused: bool, on: bool) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        let line = if on {
            Some(c.accent)
        } else if focused {
            Some(c.focus_ring)
        } else {
            None
        };
        container::Style {
            background: Some(bg(c.surface_sunken)),
            border: match line {
                Some(l) => outline(l, tk.shape.border_1, tk.shape.primary),
                None => rounded(tk.shape.primary),
            },
            ..container::Style::default()
        }
    })
}

/// `.fm-place-state`: the "Set up" / "Connect" chip — `surface-sunken`, `slight`
/// radius, `text-muted`; `accent` = `accent-subtle` + `accent-text` (offline).
pub fn chip(accent: bool) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        container::Style {
            background: Some(bg(if accent {
                c.accent_subtle
            } else {
                c.surface_sunken
            })),
            text_color: Some(color(if accent { c.accent_text } else { c.text_muted })),
            border: rounded(tk.shape.slight),
            ..container::Style::default()
        }
    })
}

/// A surface with a line on one side (`border-right` of the places column,
/// `border-bottom` of the top bar and the toolbar, `border-top` of the status
/// line): the design system draws every such line as a divider, so this is a
/// plain `surface-raised` / `surface-base` fill and the line is a `divider()`.
pub fn raised() -> Container<'static> {
    Container::custom(|t: &Theme| container::Style {
        background: Some(bg(t.tokens().color.surface_raised)),
        text_color: Some(color(t.tokens().color.text_primary)),
        ..container::Style::default()
    })
}

/// `.fm-places.drawer` / `.fm-preview.overlay`: `surface-overlay`, a
/// `border-subtle` outline, `rounded`, `shadow-float`.
pub fn floating() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        container::Style {
            background: Some(bg(c.surface_overlay)),
            text_color: Some(color(c.text_primary)),
            border: outline(c.border_subtle, tk.shape.border_1, tk.shape.rounded),
            shadow: shadow(tk.shadow.float),
            ..container::Style::default()
        }
    })
}

/// `.fm-icon.has-thumb`: a `border-subtle` ring around a thumbnail, `primary` radius.
pub fn thumb_frame(radius: f32) -> Container<'static> {
    Container::custom(move |t: &Theme| {
        let tk = t.tokens();
        container::Style {
            border: Border {
                color: color(tk.color.border_subtle),
                width: tk.shape.border_1,
                radius: radius.into(),
            },
            ..container::Style::default()
        }
    })
}

/// `.approw` (the kit's app rows: Open with, Make an app's programs):
/// `text-primary`, `surface-hover` on hover, the chosen one `accent-subtle`;
/// `secondary` radius.
pub fn app_row(selected: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let c = &t.tokens().color;
        let r = t.tokens().shape.secondary;
        if selected {
            return plain(Some(c.accent_subtle), c.text_primary, r);
        }
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_hover), c.text_primary, r)
            }
            _ => plain(None, c.text_primary, r),
        }
    })
}

/// `.fm-place-eject`: a small round button in a device row — `text-muted`
/// (`accent-text` in the active row, as every icon there), `surface-pressed` +
/// `text-primary` on hover.
pub fn eject(active: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let c = &t.tokens().color;
        let r = t.tokens().shape.full;
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_pressed), c.text_primary, r)
            }
            _ => plain(None, if active { c.accent_text } else { c.text_muted }, r),
        }
    })
}

/// `.install-dialog`: the Install view over a window — the dialog's own surface
/// (`surface-overlay`, a `border-subtle` outline, `rounded`, `shadow-float`).
pub fn install_card() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        let c = &tk.color;
        container::Style {
            background: Some(bg(c.surface_overlay)),
            text_color: Some(color(c.text_primary)),
            border: outline(c.border_subtle, tk.shape.border_1, tk.shape.rounded),
            shadow: shadow(tk.shadow.float),
            ..container::Style::default()
        }
    })
}

/// `.install-error`: eep's words on `danger-subtle`, `primary` radius.
pub fn install_error() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.danger_subtle)),
            text_color: Some(color(tk.color.danger)),
            border: rounded(tk.shape.primary),
            ..container::Style::default()
        }
    })
}

/// The text class of a kind's icon (`.fm-icon.kind-*`): folders and apps in
/// `accent-text`, pictures and video `info`, audio `success`, archives and disk
/// images `warning`, PDFs `danger`, the rest `text-secondary`.
pub fn kind_tone(kind: crate::model::FileKind, executable: bool) -> theme::Text {
    use crate::model::FileKind::*;
    match kind {
        Folder | Package | Executable | App => theme::Text::Accent,
        Image | Video => theme::Text::Tone(Tone::Info),
        Audio => theme::Text::Tone(Tone::Success),
        Archive | Disk => theme::Text::Tone(Tone::Warning),
        Pdf => theme::Text::Tone(Tone::Danger),
        _ if executable => theme::Text::Tone(Tone::Success),
        _ => theme::Text::Secondary,
    }
}

pub use ewe::theme::Tone;
