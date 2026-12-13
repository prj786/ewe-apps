//! `.view-toolbar`: the bar over every view — `surface-raised`, `bar-height`,
//! a line under it; the file's name and a muted meta line on the left
//! (`.view-title`, at most 40 % of the bar), the tools on the right.

use ewe::prelude::*;
use ewe::widget::{column, container, divider, ellipsis, row, vertical_divider};

use crate::style;

/// A bar's whole height, its line included. `.view-toolbar` is border-box
/// with a `min-height` of `bar-height`: a bar of tools only (the PDF's) is
/// `bar-height` with its line inside; a bar with a `.view-title` (the name over
/// its meta line: pictures, text, books, comics, sheets, Word) grows by the
/// line to `bar-height` + 1 (measured on 0.8.1's shots: the line at y 79 and 80
/// under the 40 px header).
pub fn height(titled: bool) -> f32 {
    let t = ewe::theme::tokens();
    if titled {
        t.size.bar_height + t.shape.border_1
    } else {
        t.size.bar_height
    }
}

/// The bar around `content` (a row of tools with a [`title`]), with the line
/// under it: [`height`]`(true)` in all.
pub fn bar<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    framed(content, true)
}

/// A bar of tools only (no title, the PDF's): [`height`]`(false)` in all.
pub fn tools_bar<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    framed(content, false)
}

fn framed<'a, M: 'a>(content: impl Into<Element<'a, M>>, titled: bool) -> Element<'a, M> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    column![
        container(content)
            .class(style::raised())
            .padding(Padding {
                top: 0.0,
                right: s.space_xs,
                bottom: 0.0,
                left: s.space_xs,
            })
            .height(height(titled) - t.shape.border_1)
            .width(Length::Fill)
            .align_y(Alignment::Center)
            .clip(true),
        divider().full(),
    ]
    .into()
}

/// `.view-title`: the name (medium) over the meta line; `width` = its share.
pub fn title<'a, M: 'a>(name: &str, meta: Option<String>, width: Length) -> Element<'a, M> {
    let s = &ewe::theme::tokens().size;
    let mut c = column![ellipsis(name.to_string()).style(Type::BodyStrong)];
    if let Some(m) = meta {
        c = c.push(super::meta(m));
    }
    container(c.spacing(0))
        .padding(Padding {
            left: s.space_xs,
            ..Padding::ZERO
        })
        .width(width)
        .into()
}

/// `.toolbar-divider`: a short line between groups of tools.
pub fn split<'a, M: 'a>() -> Element<'a, M> {
    let s = &ewe::theme::tokens().size;
    container(vertical_divider())
        .height(s.icon_lg)
        .padding(Padding {
            left: s.space_xxs,
            right: s.space_xxs,
            ..Padding::ZERO
        })
        .into()
}

/// A row of tools with the bar's spacing.
pub fn tools<'a, M: 'a>() -> ewe::iced::widget::Row<'a, M, ewe::Theme> {
    let s = &ewe::theme::tokens().size;
    row![].spacing(s.space_xxs).align_y(Alignment::Center)
}
