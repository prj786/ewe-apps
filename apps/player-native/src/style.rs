//! The looks of ewe Player that no design-system card has, as `app.css` / `video.css`
//! (0.8.1) wrote them, from tokens only: the header, the black stage, the bar's dark
//! gradient and its white buttons, the round play button, the chip, the OSD, the big
//! play button, the resume pill, the subtitle cue. `color-mix(in srgb, X p%,
//! transparent)` is `color(X).scale_alpha(p)`.

use ewe::iced::gradient::Linear;
use ewe::iced::widget::{button, container};
use ewe::iced::{Background, Border, Color, Gradient, Radians, Shadow};
use ewe::theme::{Button, Container, Theme, bg, color, outline, rounded, shadow};

/// `color-mix(in srgb, c p%, transparent)`.
// (the lint reads this return type as a Color literal)
// ewe-lint: allow
pub fn mix(c: ewe::tokens::Rgba, p: f32) -> Color {
    color(c).scale_alpha(p)
}

/// The same as a token colour (for `ewe::theme::Text::Role`).
pub fn fade(c: ewe::tokens::Rgba, p: f32) -> ewe::tokens::Rgba {
    ewe::tokens::Rgba { a: c.a * p, ..c } // ewe-lint: allow (a token, faded)
}

/// A line height in logical pixels (0.8.1's `line-height: var(--line-height-*)`).
pub fn px(v: f32) -> ewe::iced::widget::text::LineHeight {
    ewe::iced::widget::text::LineHeight::Absolute(ewe::iced::Pixels(v))
}

/// The sans face at `w`.
pub fn weight(w: ewe::iced::font::Weight) -> ewe::iced::Font {
    ewe::font::sans(w)
}

/// Text in a token colour.
pub fn ink(c: ewe::tokens::Rgba) -> ewe::theme::Text {
    ewe::theme::Text::Role(c)
}

/// `.app-header`: `surface-raised` with the `border-subtle` line under it (drawn by the
/// view as a 1px rule).
pub fn header() -> Container<'static> {
    Container::custom(|t: &Theme| container::Style {
        background: Some(bg(t.tokens().color.surface_raised)),
        ..Default::default()
    })
}

/// A 1px rule in `border-subtle` (the header's bottom border, the panel's edge).
pub fn rule() -> Container<'static> {
    Container::custom(|t: &Theme| container::Style {
        background: Some(bg(t.tokens().color.border_subtle)),
        ..Default::default()
    })
}

/// A plain fill (`.app-body` = `surface-base`, `.st` = `surface-raised`).
pub fn fill(pick: fn(&ewe::tokens::Colors) -> ewe::tokens::Rgba) -> Container<'static> {
    Container::custom(move |t: &Theme| container::Style {
        background: Some(bg(pick(&t.tokens().color))),
        text_color: Some(color(t.tokens().color.text_primary)),
        ..Default::default()
    })
}

/// `.vp` / `.vp-stage`: black, on purpose (`--black` is a token) — where the video's
/// host is not mapped (no video yet).
pub fn black() -> Container<'static> {
    Container::custom(|t: &Theme| container::Style {
        background: Some(bg(t.tokens().color.black)),
        ..Default::default()
    })
}

fn vertical(top: Color, bottom: Color) -> Background {
    // 0 rad points up in iced; π is "to bottom"
    Background::Gradient(Gradient::Linear(
        Linear::new(Radians(std::f32::consts::PI))
            .add_stop(0.0, top)
            .add_stop(1.0, bottom),
    ))
}

/// `.vp-top`: `black 70% → transparent`, top to bottom; text `neutral-0`.
pub fn top_shade() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let c = &t.tokens().color;
        container::Style {
            background: Some(vertical(mix(c.black, 0.7), mix(c.black, 0.0))),
            text_color: Some(color(c.neutral_0)),
            ..Default::default()
        }
    })
}

/// `.vp-controls`: `black 85%` at the bottom fading to transparent; text `neutral-0`.
pub fn bar_shade() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let c = &t.tokens().color;
        container::Style {
            background: Some(vertical(mix(c.black, 0.0), mix(c.black, 0.85))),
            text_color: Some(color(c.neutral_0)),
            ..Default::default()
        }
    })
}

/// `.vp-controls .iconbtn`: `neutral-0`; hover `neutral-0 14%`; `.active` `ewellow-400`
/// on the kit's `accent-subtle`; disabled `neutral-0 35%`; `primary` radius.
pub fn bar_button(active: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let text = if active {
            color(c.ewellow_400)
        } else {
            color(c.neutral_0)
        };
        let rest = if active {
            Some(bg(c.accent_subtle))
        } else {
            None
        };
        let (background, text_color) = match status {
            button::Status::Hovered | button::Status::Pressed => {
                (Some(Background::Color(mix(c.neutral_0, 0.14))), text)
            }
            button::Status::Disabled => (None, mix(c.neutral_0, 0.35)),
            button::Status::Active => (rest, text),
        };
        button::Style {
            background,
            text_color,
            border: rounded(tk.shape.primary),
            shadow: Shadow::default(),
            snap: true,
        }
    })
}

/// `.vp-chip` (the speed) and `.vp-time`: `neutral-0`, a fully rounded hover.
pub fn chip() -> Button<'static> {
    Button::custom(|t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let background = match status {
            button::Status::Hovered | button::Status::Pressed => {
                Some(Background::Color(mix(c.neutral_0, 0.14)))
            }
            _ => None,
        };
        button::Style {
            background,
            text_color: color(c.neutral_0),
            border: rounded(tk.shape.full),
            shadow: Shadow::default(),
            snap: true,
        }
    })
}

/// `.vp-time`: no hover fill (a text button).
pub fn time() -> Button<'static> {
    Button::custom(|t: &Theme, _| button::Style {
        background: None,
        text_color: color(t.tokens().color.neutral_0),
        border: rounded(0.0),
        shadow: Shadow::default(),
        snap: true,
    })
}

/// `.vp-play`: `accent`, `on-accent` icon, `accent-hover` on hover, fully rounded.
pub fn play() -> Button<'static> {
    Button::custom(|t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let fill = match status {
            button::Status::Hovered | button::Status::Pressed => c.accent_hover,
            _ => c.accent,
        };
        button::Style {
            background: Some(bg(fill)),
            text_color: color(c.on_accent),
            border: rounded(tk.shape.full),
            shadow: Shadow::default(),
            snap: true,
        }
    })
}

/// `.vp-bigplay`: `black 55%` (75 % on hover), white icon, `shadow-float`.
pub fn big_play() -> Button<'static> {
    Button::custom(|t: &Theme, status| {
        let tk = t.tokens();
        let c = &tk.color;
        let p = match status {
            button::Status::Hovered | button::Status::Pressed => 0.75,
            _ => 0.55,
        };
        button::Style {
            background: Some(Background::Color(mix(c.black, p))),
            text_color: color(c.neutral_0),
            border: rounded(tk.shape.full),
            shadow: shadow(tk.shadow.float),
            snap: true,
        }
    })
}

/// `.vp-osd`: a `black 70%` pill, `neutral-0` text.
pub fn osd() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(Background::Color(mix(tk.color.black, 0.7))),
            text_color: Some(color(tk.color.neutral_0)),
            border: rounded(tk.shape.full),
            ..Default::default()
        }
    })
}

/// `.vp-resume` (and `.vp-notice`): `surface-overlay`, `text-primary`, `primary` radius,
/// `shadow-float`.
pub fn pill() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.surface_overlay)),
            text_color: Some(color(tk.color.text_primary)),
            border: rounded(tk.shape.primary),
            shadow: shadow(tk.shadow.float),
            ..Default::default()
        }
    })
}

/// `::cue`: `neutral-0` on `black 60%`.
pub fn cue() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(Background::Color(mix(tk.color.black, 0.6))),
            text_color: Some(color(tk.color.neutral_0)),
            border: Border::default(),
            ..Default::default()
        }
    })
}

/// `.vp-error`: the stage covered in `surface-base`.
pub fn error_page() -> Container<'static> {
    fill(|c| c.surface_base)
}

/// The drop hint (`.drop-hint`): a dashed accent edge on the scrim (solid here: iced
/// has no dashed border).
pub fn drop_hint() -> Container<'static> {
    Container::custom(|t: &Theme| {
        let tk = t.tokens();
        container::Style {
            background: Some(bg(tk.color.scrim)),
            text_color: Some(color(tk.color.accent_text)),
            border: outline(tk.color.accent, tk.shape.border_2, tk.shape.rounded),
            ..Default::default()
        }
    })
}
