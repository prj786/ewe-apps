//! The playlist panel beside the video (`Playlist.tsx`): phase 2's slice fills it —
//! the queue (drag to reorder, Delete), "In this folder", Add folder / Add files, and
//! the page over the video under 530 px. Here: the panel's frame and the queue's names,
//! so the Playlist button and the `playlist` scene show where it goes.

use ewe::Element;
use ewe::iced::widget::{column, container, row, scrollable, text};
use ewe::iced::{Alignment, Length};
use ewe::icon::icon;
use ewe::widget::icon_button;

use crate::app::{Message, Player};
use crate::style;
use crate::video::Msg;

pub fn panel(p: &Player) -> Element<'_, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let head = row![
        icon("list-music")
            .into_text()
            .class(style::ink(tk.color.accent_text)),
        text("Playlist").size(s.font_md).width(Length::Fill),
        text(format!("{}", p.video.queue.len())).size(s.font_xs),
        icon_button("x", "Close").on_press(Message::Video(Msg::Panel)),
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    let head = container(head)
        .height(s.bar_height)
        .padding([0.0, s.space_s])
        .center_y(s.bar_height);
    let rows = column(p.video.queue.iter().enumerate().map(|(i, it)| {
        let current = i == p.video.index;
        let name = text(ewe_player_core::media::item_title(it))
            .size(s.font_md)
            .class(style::ink(if current {
                tk.color.accent_text
            } else {
                tk.color.text_secondary
            }));
        container(
            row![
                text(format!("{}", i + 1)).size(s.font_xs).width(s.icon_lg),
                name
            ]
            .spacing(s.space_xs)
            .align_y(Alignment::Center),
        )
        .height(s.control_lg)
        .center_y(s.control_lg)
        .into()
    }))
    .padding(s.space_s);
    let body = column![
        head,
        container(text(""))
            .height(tk.shape.border_1)
            .width(Length::Fill)
            .class(style::rule()),
        scrollable(rows)
    ];
    row![
        container(text(""))
            .width(tk.shape.border_1)
            .height(Length::Fill)
            .class(style::rule()),
        container(body)
            .width(s.panel_sm - s.space_xl)
            .height(Length::Fill)
            .class(style::fill(|c| c.surface_raised))
    ]
    .into()
}
