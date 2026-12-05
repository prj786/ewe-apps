//! The status line (`.fm-status`): "9 folders, 6 files · 1 selected (1.5 GB) ·
//! 14.8 GB free", a spinner while the folder is being listed.

use ewe::prelude::*;
use ewe::widget::{container, ellipsis, row, spinner};

use crate::app::{Files, Message};
use crate::model::pane::Pane;

pub fn view<'a>(files: &'a Files, pane: &'a Pane, active_in_split: bool) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let tone = if active_in_split {
        ewe::theme::Text::Secondary
    } else {
        ewe::theme::Text::Muted
    };
    let mut line = row![
        // Applications counts apps and how many are installing
        ellipsis(crate::view::devices::status(files, pane).unwrap_or_else(|| pane.status()))
            .size(s.font_xs)
            .class(tone)
            .width(Length::Fill)
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    if pane.loading {
        line = line.push(spinner().size(IconSize::Sm));
    }
    container(line)
        .height(s.control_sm + s.space_s)
        .padding(Padding {
            left: s.space_md,
            right: s.space_md,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .into()
}
