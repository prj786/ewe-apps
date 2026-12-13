//! The panel's look (`video.css` `.pl-*`): the head (list-music, "Playlist", the count,
//! ×) over a `border-subtle` rule, then a scrolling body — the queue's rows (grip, the
//! number or ▶ for the item playing, the picture or kind glyph, the title, the length;
//! × on hover), Add files… / Add the whole folder, and "In this folder".

use ewe::Element;
use ewe::iced::font::Weight;
use ewe::iced::widget::{Space, button, column, container, image, row, scrollable, text};
use ewe::iced::{Alignment, ContentFit, Length, Padding};
use ewe::icon::{IconSize, icon};
use ewe::theme::{Button, Text, Theme, color, rounded};
use ewe::widget::ellipsis::ellipsis;
use ewe::widget::{ControlSize, button as ewe_button, icon_button, reorderable, tip, tooltip};
use ewe_player_core::media::{self, Kind, MediaItem, format_clock, item_title};

use super::row::row as pl_row;
use super::{Msg, m};
use crate::app::{Message, Player};
use crate::pictures::Want;
use crate::style;
use crate::video::view::{px, weight};

pub fn panel(p: &Player) -> Element<'_, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let page = p.panel_is_page();

    let head = row![
        icon("list-music").into_text().class(Text::Accent),
        text("Playlist")
            .size(s.font_md)
            .font(weight(Weight::Semibold))
            .width(Length::Fill),
        text(p.video.queue.len().to_string())
            .size(s.font_xs)
            .class(Text::Muted),
        close_button(),
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    let head = container(head)
        .height(s.bar_height - tk.shape.border_1)
        .width(Length::Fill)
        .padding(Padding {
            left: s.space_md,
            right: s.space_s,
            ..Padding::ZERO
        })
        .center_y(s.bar_height - tk.shape.border_1);

    let mut body = column![].width(Length::Fill);
    if p.video.queue.is_empty() {
        body = body.push(
            container(text("Nothing queued. Add files or a folder.").class(Text::Muted)).padding(
                Padding {
                    top: s.space_md,
                    bottom: s.space_md,
                    left: s.space_s,
                    right: s.space_s,
                },
            ),
        );
    } else {
        let rows = p
            .video
            .queue
            .iter()
            .enumerate()
            .map(|(i, it)| queue_row(p, i, it));
        body = body
            .push(reorderable(rows).on_reorder(|from, to| m(Msg::Reorder(from, to))))
            // `.pl-tail`: room after the last row to drop onto
            .push(Space::new().height(s.space_s));
    }

    let mut actions = row![
        ewe_button("Add files…")
            .size(ControlSize::Sm)
            .icon("plus")
            .on_press(m(Msg::AddFiles))
    ]
    .spacing(s.space_s);
    if p.video.folder.iter().any(|f| !p.in_queue(&f.path)) {
        actions = actions.push(
            ewe_button("Add the whole folder")
                .size(ControlSize::Sm)
                .ghost()
                .icon("folder-plus")
                .on_press(m(Msg::AddFolder)),
        );
    }
    body = body.push(container(actions.wrap()).padding(Padding {
        top: s.space_s,
        bottom: s.space_s,
        left: s.space_xs,
        right: s.space_xs,
    }));

    if !p.video.folder.is_empty() {
        body = body.push(
            container(
                text("In this folder")
                    .size(s.font_xs)
                    .line_height(px(s.line_md))
                    .font(weight(Weight::Semibold))
                    .class(Text::Muted),
            )
            .padding(Padding {
                top: s.space_md - s.space_s,
                bottom: s.space_xs,
                left: s.space_s,
                right: s.space_s,
            }),
        );
        for it in &p.video.folder {
            body = body.push(folder_row(p, it));
        }
    }

    let body = scrollable(container(body).padding(s.space_s).width(Length::Fill))
        .height(Length::Fill)
        .width(Length::Fill);
    let inner = column![
        head,
        container(Space::new())
            .height(tk.shape.border_1)
            .width(Length::Fill)
            .class(style::rule()),
        body
    ];
    let card = container(inner)
        .height(Length::Fill)
        .class(style::fill(|c| c.surface_raised));
    if page {
        // a page: the whole width, no edge
        card.width(Length::Fill).into()
    } else {
        row![
            container(Space::new())
                .width(tk.shape.border_1)
                .height(Length::Fill)
                .class(style::rule()),
            card.width(s.panel_sm - s.space_xl)
        ]
        .into()
    }
}

/// The head's ×: a small ghost icon button whose glyph is `accent-text` like the head's
/// own icon (`.pl-head .icon` reached the button's icon too).
fn close_button<'a>() -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let b = button(container(icon("x").into_text().class(Text::Accent)).center(Length::Fill))
        .width(s.control_sm)
        .height(s.control_sm)
        .padding(0)
        .class(ghost())
        .on_press(m(Msg::Close));
    tooltip(b, tip("Close playlist")).into()
}

/// The kit's quiet icon button: nothing at rest, `surface-hover` under the pointer.
fn ghost() -> Button<'static> {
    Button::custom(|t: &Theme, status| {
        let tk = t.tokens();
        let hot = matches!(status, button::Status::Hovered | button::Status::Pressed);
        button::Style {
            background: hot.then(|| ewe::theme::bg(tk.color.surface_hover)),
            text_color: color(tk.color.text_primary),
            border: rounded(tk.shape.primary),
            shadow: Default::default(),
            snap: true,
        }
    })
}

/// `.pl-thumb`: a link's picture, 16:9 in `icon-xl`, `secondary` corners (cut and
/// rounded on the worker).
pub fn thumb_want(it: &MediaItem) -> Option<Want> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let url = it.thumbnail.as_deref()?;
    Some(Want::new(
        url,
        s.icon_xl * 16.0 / 9.0, // ewe-lint: allow (16:9)
        s.icon_xl,
        tk.shape.secondary,
    ))
}

/// The film or music glyph of an item, `text-muted` (`icon-md`: 0.8.1 asked for 14 but
/// the kit's `.icon` rule drew every icon here at `icon-md`).
fn kind_glyph<'a>(kind: Kind) -> Element<'a, Message> {
    icon(if kind == Kind::Audio { "music" } else { "film" })
        .into_text()
        .class(Text::Muted)
        .into()
}

fn queue_row<'a>(p: &'a Player, i: usize, it: &'a MediaItem) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let current = i == p.video.index;
    let grip = icon("grip-vertical").into_text().class(Text::Disabled);
    let num: Element<'_, Message> = if current {
        icon("play").into_text().class(Text::Accent).into()
    } else {
        text((i + 1).to_string())
            .size(s.font_xs)
            .class(Text::Muted)
            .into()
    };
    let num = container(num).width(s.icon_lg).center_x(s.icon_lg);
    // a link's picture from the site (16:9 in the row's height), else the kind
    let lead: Element<'_, Message> = match thumb_want(it).and_then(|w| p.picture(&w)) {
        Some(h) => image(h)
            .content_fit(ContentFit::Fill)
            .width(s.icon_xl * 16.0 / 9.0) // ewe-lint: allow (16:9)
            .height(s.icon_xl)
            .into(),
        None => kind_glyph(it.kind),
    };
    let mut title = ellipsis(item_title(it)).size(s.font_md).width(Length::Fill);
    if current {
        title = title.font(weight(Weight::Medium));
    }
    let mut name = row![lead, title]
        .spacing(s.space_s)
        .align_y(Alignment::Center);
    if let Some(d) = it.duration.filter(|d| *d > 0.0) {
        name = name.push(
            text(format_clock(d, false))
                .size(s.font_s)
                .class(Text::Muted),
        );
    }
    let name = button(name.height(Length::Fill))
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .class(name_look(current, false))
        .on_press(m(Msg::Play(i)));
    let content = row![grip, num, name]
        .spacing(s.space_xs)
        .padding(Padding {
            left: s.space_xs,
            right: s.space_xs,
            ..Padding::ZERO
        })
        .height(s.control_lg)
        .align_y(Alignment::Center);
    pl_row(content)
        .trailing(
            container(
                icon_button("x", "Remove from playlist")
                    .size(ControlSize::Sm)
                    .on_press(m(Msg::Remove(i))),
            )
            .padding(Padding {
                right: s.space_xs,
                ..Padding::ZERO
            }),
        )
        .on_activate(m(Msg::Play(i)))
        .on_delete(m(Msg::Remove(i)))
        .into()
}

fn folder_row<'a>(p: &'a Player, it: &'a MediaItem) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let queued = p.in_queue(&it.path);
    let num = container(
        icon(if queued { "check" } else { "plus" })
            .into_text()
            .class(Text::Muted),
    )
    .width(s.icon_lg)
    .center_x(s.icon_lg);
    let name = row![
        kind_glyph(it.kind),
        ellipsis(media::stem_of(&it.name).to_string())
            .size(s.font_md)
            .width(Length::Fill)
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center)
    .height(Length::Fill);
    let name = button(name)
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .class(name_look(false, queued))
        .on_press(m(Msg::AddSibling(it.path.clone())));
    let content = row![num, name]
        .spacing(s.space_xs)
        .padding(Padding {
            left: s.space_xs,
            right: s.space_xs,
            ..Padding::ZERO
        })
        .height(s.control_lg)
        .align_y(Alignment::Center);
    pl_row(content)
        .on_activate(m(Msg::AddSibling(it.path.clone())))
        .into()
}

/// `.pl-name`: a bare button in `text-secondary`; the item playing in `accent-text`, a
/// sibling already queued in `text-muted`. The row draws the hover.
fn name_look(current: bool, queued: bool) -> Button<'static> {
    Button::custom(move |t: &Theme, _| {
        let c = &t.tokens().color;
        let ink = if current {
            c.accent_text
        } else if queued {
            c.text_muted
        } else {
            c.text_secondary
        };
        button::Style {
            background: None,
            text_color: color(ink),
            border: rounded(0.0),
            shadow: Default::default(),
            snap: true,
        }
    })
}

/// "Drop to play" (`.drop-hint`): over the page, `space-md` in from its edges, the scrim
/// with an `accent` edge (solid: iced has no dashed border), `download` and the words in
/// `accent-text`, `font-size-lg` medium. It takes no input (`pointer-events: none`).
pub fn drop_hint<'a>() -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let inner = column![
        icon("download").size(IconSize::Xxl).into_text(),
        text("Drop to play")
            .size(s.font_lg)
            .font(weight(Weight::Medium)),
    ]
    .spacing(s.space_s)
    .align_x(Alignment::Center);
    container(
        container(inner)
            .center(Length::Fill)
            .class(style::drop_hint()),
    )
    .padding(s.space_md)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}
