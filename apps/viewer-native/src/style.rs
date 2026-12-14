//! The looks of ewe Viewer no design-system card has, as `app.css` and the kit
//! wrote them, from tokens only: tab chips, the bars, the stages, paper pages,
//! the PDF sidebar's thumbnails, the start screen's cards, the picture's arrows.

use ewe::iced::Shadow;
use ewe::iced::widget::{button, container};
use ewe::theme::{Button, Container, Theme, bg, color, outline, rounded, shadow};
use ewe::tokens::Rgba;

fn plain(fill: Option<Rgba>, text: Rgba, radius: f32) -> button::Style {
    button::Style {
        background: fill.map(bg),
        text_color: color(text),
        border: rounded(radius),
        shadow: Shadow::default(),
        snap: true,
    }
}

fn fill(f: impl Fn(&ewe::tokens::Tokens) -> container::Style + 'static) -> Container<'static> {
    Container::custom(move |t: &Theme| f(t.tokens()))
}

/// `.tab` / `.tab.selected` of the kit's Tabs.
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

/// `.tab-close`.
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

/// `.app-header`, `.view-toolbar`, `.findbar`: `surface-raised`.
pub fn raised() -> Container<'static> {
    fill(|tk| container::Style {
        background: Some(bg(tk.color.surface_raised)),
        text_color: Some(color(tk.color.text_primary)),
        ..container::Style::default()
    })
}

/// The window's page (`.app`: `surface-base`).
pub fn base() -> Container<'static> {
    fill(|tk| container::Style {
        background: Some(bg(tk.color.surface_base)),
        text_color: Some(color(tk.color.text_primary)),
        ..container::Style::default()
    })
}

/// `.pdf-stage`, `.iv-stage`: `surface-sunken` (black in a slideshow or a
/// presentation, `neutral-950` under night pages).
pub fn stage(dark: bool, night: bool) -> Container<'static> {
    fill(move |tk| container::Style {
        background: Some(bg(if dark {
            tk.color.black
        } else if night {
            tk.color.neutral_950
        } else {
            tk.color.surface_sunken
        })),
        text_color: Some(color(tk.color.text_primary)),
        ..container::Style::default()
    })
}

/// `.pdfViewer .page`: paper, `slight` radius, `shadow-sm` (none in a presentation).
pub fn paper(present: bool) -> Container<'static> {
    fill(move |tk| container::Style {
        background: Some(bg(tk.color.neutral_0)),
        border: rounded(tk.shape.slight),
        shadow: if present {
            Shadow::default()
        } else {
            shadow(tk.shadow.sm)
        },
        ..container::Style::default()
    })
}

/// `.pdf-thumb` (`.current`: an `accent` ring on `accent-subtle`).
pub fn thumb(current: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let r = tk.shape.primary;
        if current {
            return button::Style {
                border: outline(c.accent, tk.shape.border_2, r),
                ..plain(Some(c.accent_subtle), c.text_primary, r)
            };
        }
        match status {
            button::Status::Hovered | button::Status::Pressed => button::Style {
                border: outline(ewe::tokens::Rgba::TRANSPARENT, tk.shape.border_2, r),
                ..plain(Some(c.surface_hover), c.text_primary, r)
            },
            _ => button::Style {
                border: outline(ewe::tokens::Rgba::TRANSPARENT, tk.shape.border_2, r),
                ..plain(None, c.text_primary, r)
            },
        }
    })
}

/// `.pdf-outline-link` / `.pdf-outline-toggle`: `text-secondary`, hover `surface-hover`.
pub fn quiet_row(radius_secondary: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let r = if radius_secondary {
            tk.shape.secondary
        } else {
            tk.shape.slight
        };
        match status {
            button::Status::Hovered | button::Status::Pressed => {
                plain(Some(c.surface_hover), c.text_primary, r)
            }
            _ => plain(None, c.text_secondary, r),
        }
    })
}

/// `.start-card`: transparent, `surface-hover` + a `border-subtle` ring on hover.
pub fn start_card() -> Button<'static> {
    Button::custom(|t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let r = tk.shape.primary;
        match status {
            button::Status::Hovered | button::Status::Pressed => button::Style {
                border: outline(c.border_subtle, tk.shape.border_1, r),
                ..plain(Some(c.surface_hover), c.text_primary, r)
            },
            _ => button::Style {
                border: outline(ewe::tokens::Rgba::TRANSPARENT, tk.shape.border_1, r),
                ..plain(None, c.text_primary, r)
            },
        }
    })
}

/// `.start-thumb`: `surface-sunken`, `secondary` radius, `text-muted` glyph;
/// `paper` = a PDF's first page on `neutral-0`.
pub fn start_thumb(paper: bool) -> Container<'static> {
    fill(move |tk| container::Style {
        background: Some(bg(if paper {
            tk.color.neutral_0
        } else {
            tk.color.surface_sunken
        })),
        text_color: Some(color(tk.color.text_muted)),
        border: rounded(tk.shape.secondary),
        ..container::Style::default()
    })
}

/// `.iv-nav`: a round `surface-overlay` button over the picture.
pub fn nav() -> Button<'static> {
    Button::custom(|t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let r = tk.shape.full;
        let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            shadow: shadow(tk.shadow.sm),
            ..plain(
                Some(if hover {
                    c.surface_overlay
                } else {
                    c.surface_overlay.with_alpha(0.8)
                }),
                if hover {
                    c.text_primary
                } else {
                    c.text_secondary
                },
                r,
            )
        }
    })
}

/// `.drop-hint`: `surface-base` at 70 % over the body, `accent-text` words.
pub fn drop_hint() -> Container<'static> {
    fill(|tk| container::Style {
        background: Some(bg(tk.color.surface_base.with_alpha(0.7))),
        text_color: Some(color(tk.color.accent_text)),
        border: outline(tk.color.accent, tk.shape.border_2, 0.0),
        ..container::Style::default()
    })
}

/// `.pdf-present-hint`: a black pill at 60 %, `neutral-200` words.
pub fn present_hint() -> Container<'static> {
    fill(|tk| container::Style {
        background: Some(bg(tk.color.black.with_alpha(0.6))),
        text_color: Some(color(tk.color.neutral_200)),
        border: rounded(tk.shape.full),
        ..container::Style::default()
    })
}

/// `.pdf-pagenum`: `surface-sunken`, a `border-subtle` ring, `secondary` radius.
pub fn sunken_field() -> Container<'static> {
    fill(|tk| container::Style {
        background: Some(bg(tk.color.surface_sunken)),
        text_color: Some(color(tk.color.text_primary)),
        border: outline(
            tk.color.border_subtle,
            tk.shape.border_1,
            tk.shape.secondary,
        ),
        ..container::Style::default()
    })
}

/// A colour of the theme with an alpha, for the overlays drawn on pages.
pub fn tint(c: Rgba, alpha: f32) -> impl Into<ewe::iced::widget::canvas::Fill> + Copy {
    color(c.with_alpha(alpha))
}
