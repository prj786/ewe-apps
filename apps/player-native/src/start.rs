//! The start screen (`StartScreen.tsx`): the hero — the empty state "ewe Player" with
//! Open files…, Open folder…, Open URL… and Music. Phase 2 (the start screen slice)
//! adds "Recent videos" (thumbnails with resume marks) and "Recent songs" from
//! `recently-used.xbel` (`ewe_player_core::recents`).

use ewe::Element;
use ewe::iced::widget::{column, container, row};
use ewe::iced::{Alignment, Length, Padding};
use ewe::widget::{button, empty_state};

use crate::app::{Message, Player};
use crate::state::Mode;
use crate::style;

pub fn view(_p: &Player) -> Element<'_, Message> {
    let s = &ewe::theme::tokens().size;
    let actions = row![
        button("Open files…")
            .primary()
            .icon("folder-open")
            .on_press(Message::OpenFiles),
        button("Open folder…")
            .icon("folder")
            .on_press(Message::OpenFolder),
        button("Open URL…")
            .icon("link")
            .on_press(Message::UrlDialog(true)),
        button("Music")
            .ghost()
            .icon("music")
            .on_press(Message::Mode(Mode::Music)),
    ]
    .spacing(s.space_s);
    let hero = column![
        empty_state("play", "ewe Player")
            .description("Open a video or a song, or drop one here.")
            // `.st-hero .empty { padding: 0 }`
            .padding_y(0.0, 0.0),
        actions
    ]
    .spacing(s.space_md)
    .align_x(Alignment::Center)
    .padding(Padding {
        top: s.space_lg,
        ..Padding::ZERO
    });
    container(
        column![
            container(hero)
                .width(Length::Fill)
                .align_x(Alignment::Center)
        ]
        .spacing(s.space_lg),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(Padding {
        top: s.space_lg,
        right: s.space_lg,
        bottom: s.space_xl,
        left: s.space_lg,
    })
    .class(style::fill(|c| c.surface_raised))
    .into()
}
