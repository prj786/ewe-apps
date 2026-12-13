//! `.view-toolbar`: the bar over every view — `surface-raised`, `bar-height`,
//! a line under it; the file's name and a muted meta line on the left
//! (`.view-title`, at most 40 % of the bar), the tools on the right.

use ewe::prelude::*;
use ewe::widget::{column, container, divider, ellipsis, row, vertical_divider};

use crate::style;

/// The bar around `content` (a row of tools), with the line under it.
pub fn bar<'a, M: 'a>(content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    let s = &ewe::theme::tokens().size;
    column![
        container(content)
            .class(style::raised())
            .padding(Padding {
                top: 0.0,
                right: s.space_xs,
                bottom: 0.0,
                left: s.space_xs,
            })
            .height(s.bar_height)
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
