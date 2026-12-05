//! The preview pane (F9): phase 1 draws its empty state — "Nothing selected /
//! Select one file to see it here." — and, with one row selected, that row's
//! name; the picture, text, PDF, video and the properties rows are
//! [`super::look`]'s (phase 2d). In a compact window it floats over the pane
//! with a close button.

use ewe::iced::window;
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{column, container, empty_state, icon_button, row, space, text};

use super::Layout;
use crate::app::{Files, Message, Win, WinMsg, preview_row};
use crate::style;

pub fn view<'a>(
    files: &'a Files,
    id: window::Id,
    win: &'a Win,
    layout: &Layout,
    overlay: bool,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let mut col = column![].spacing(s.space_s).width(Length::Fill);
    match preview_row(files, win) {
        None => {
            col = col.push(
                empty_state("eye", tr!("files-nothing-selected"))
                    .description(tr!("files-nothing-selected-hint"))
                    .compact(),
            );
        }
        Some(row) => {
            // phase 2d: the stage (picture, text, pages) and the rows; the name now
            col = col.push(
                container(
                    icon(row.icon())
                        .px(s.icon_3xl)
                        .class(style::kind_tone(row.kind, row.is_executable())),
                )
                .center_x(Length::Fill)
                .padding(s.space_lg)
                .class(ewe::theme::Container::Sunken),
            );
            col = col.push(
                text(row.display.clone()).font(ewe::font::sans(ewe::iced::font::Weight::Medium)),
            );
        }
    }
    let width = if overlay {
        s.panel_sm.min(layout.size.width - s.space_xl)
    } else {
        layout.preview_width
    };
    if overlay {
        let close = row![
            space().width(Length::Fill),
            icon_button("x", tr!("libewe-close")).on_press(Message::Win(id, WinMsg::CloseOverlays))
        ];
        container(column![close, col].spacing(s.space_xs))
            .padding(s.space_md)
            .width(width)
            .height(Length::Fill)
            .class(style::floating())
            .into()
    } else {
        super::raised(
            container(col)
                .padding(s.space_md)
                .width(width)
                .height(Length::Fill),
        )
        .height(Length::Fill)
        .into()
    }
}
