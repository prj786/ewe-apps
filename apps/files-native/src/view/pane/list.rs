//! The list view: a header row (Name ↑, Modified, Size, Type) over a virtual
//! list of rows — only the rows in view exist. A narrow pane drops Type
//! (< 760px), then Modified (< 560px), then Size (< 400px); the name ellipsizes,
//! never vanishes.

use ewe::iced::widget::button;
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{
    Corner, Fit, column, container, divider, ellipsis, image, row, space, virtual_list,
};

use crate::app::{Files, Message};
use crate::model::format::{format_bytes, format_date};
use crate::model::pane::{Mode, Msg, Pane};
use crate::model::{Row, Sort, ViewPrefs};
use crate::style;
use crate::view::Layout;

/// `grid-template-columns: minmax(0, 1fr) 140px 88px 112px`.
const MTIME_WIDTH: f32 = 140.0; // ewe-lint: allow
const SIZE_WIDTH: f32 = 88.0; // ewe-lint: allow
const KIND_WIDTH: f32 = 112.0; // ewe-lint: allow
/// Search results: `minmax(0, 1fr) minmax(0, 0.8fr)` for Name and Where.
const WHERE_NAME: u16 = 5;
const WHERE_PART: u16 = 4;
/// The container queries that drop columns.
const DROP_KIND: f32 = 760.0; // ewe-lint: allow
const DROP_MTIME: f32 = 560.0; // ewe-lint: allow
const DROP_SIZE: f32 = 400.0; // ewe-lint: allow

/// Which columns a pane of this width shows (after Name).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Columns {
    pub mtime: bool,
    pub size: bool,
    pub kind: bool,
}

impl Columns {
    pub fn for_width(width: f32) -> Columns {
        Columns {
            mtime: width >= DROP_MTIME,
            size: width >= DROP_SIZE,
            kind: width >= DROP_KIND,
        }
    }
}

pub fn view<'a>(
    files: &'a Files,
    pane: &'a Pane,
    vp: &ViewPrefs,
    layout: &Layout,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let cols = Columns::for_width(layout.pane_width);
    let id = pane.id;
    let header = header(pane, vp, cols);
    let list = virtual_list(pane.rows.len(), move |i| row_view(files, pane, i, cols))
        .row_height(s.control_lg)
        .selection(&pane.selection)
        .on_select(move |pick| Message::Pane(id, Msg::Pick(pick)))
        .on_activate(move |i| Message::Pane(id, Msg::Activate(i)))
        .id(pane.list_id());
    column![
        header,
        divider().full(),
        container(list)
            .padding(Padding {
                left: s.space_s,
                right: s.space_s,
                bottom: s.space_s,
                top: 0.0
            })
            .height(Length::Fill),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// `.fm-head`: the column names, the sorting one lit with its arrow.
fn header<'a>(pane: &'a Pane, vp: &ViewPrefs, cols: Columns) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let id = pane.id;
    let head = |sort: Sort, width: Option<f32>, right: bool| -> Element<'a, Message> {
        let on = vp.sort == sort;
        let mut inner = row![]
            .spacing(s.space_xs)
            .height(Length::Fill)
            .align_y(Alignment::Center);
        if right {
            inner = inner.push(space().width(Length::Fill));
        }
        inner = inner.push(
            ewe::widget::text(tr!(sort.label_id()))
                .size(s.font_xs)
                .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                    s.line_xs.into(),
                ))
                .font(ewe::font::sans(ewe::iced::font::Weight::Semibold)),
        );
        if on {
            inner = inner
                .push(icon(if vp.desc { "chevron-down" } else { "arrow-up" }).size(IconSize::Xs));
        }
        let b = button(inner)
            .class(style::column_header(on))
            .padding(0)
            .height(Length::Fill)
            .on_press(Message::Pane(id, Msg::SortColumn(sort)));
        match width {
            Some(w) => b.width(w).into(),
            None => b.width(Length::Fill).into(),
        }
    };
    let search = pane.mode() == Mode::Search;
    let mut r = row![if search {
        // search results: Name 1fr, Where 0.8fr, Modified, Size (no Type)
        container(head(Sort::Name, None, false))
            .width(Length::FillPortion(WHERE_NAME))
            .into()
    } else {
        head(Sort::Name, None, false)
    }]
    .spacing(s.space_s)
    .align_y(Alignment::Center)
    .height(Length::Fill);
    if search && cols.kind {
        r = r.push(
            container(
                ewe::widget::text(tr!("files-col-where"))
                    .size(s.font_xs)
                    .font(ewe::font::sans(ewe::iced::font::Weight::Semibold))
                    .class(ewe::theme::Text::Muted),
            )
            .width(Length::FillPortion(WHERE_PART)),
        );
    }
    if cols.mtime {
        r = r.push(head(Sort::Mtime, Some(MTIME_WIDTH), false));
    }
    if cols.size {
        r = r.push(head(Sort::Size, Some(SIZE_WIDTH), true));
    }
    if cols.kind && !search {
        r = r.push(head(Sort::Kind, Some(KIND_WIDTH), false));
    }
    container(r)
        .height(s.control_lg)
        .padding(Padding {
            left: s.space_s + s.space_s,
            right: s.space_s + s.space_s,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .into()
}

/// A muted 12px cell (`.fm-col-mtime` and friends).
fn cell<'a>(text: String, width: f32, right: bool) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let mut e = ellipsis(text)
        .size(s.font_s)
        .class(ewe::theme::Text::Muted)
        .width(width);
    if right {
        e = e.align_x(ewe::iced::alignment::Horizontal::Right);
    }
    e.into()
}

/// `.fm-row`: the icon (or thumbnail), the name, and the columns.
fn row_view<'a>(files: &'a Files, pane: &'a Pane, i: usize, cols: Columns) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let Some(r) = pane.rows.get(i) else {
        return space().into();
    };
    let selected = pane.selection.is_selected(i);
    let mut line = row![row_icon(files, r)]
        .spacing(s.space_s + s.space_xxs)
        .align_y(Alignment::Center);
    let name_tone = if r.hidden {
        ewe::theme::Text::Secondary
    } else {
        ewe::theme::Text::Primary
    };
    line = line.push(
        ellipsis(r.display.clone())
            .style(Type::Body)
            .class(name_tone)
            .width(Length::Fill),
    );
    let search = pane.mode() == Mode::Search;
    let mut cells = row![if search {
        container(line)
            .width(Length::FillPortion(WHERE_NAME))
            .into()
    } else {
        Element::from(line)
    }]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    if search && cols.kind {
        // `.fm-col-where`: the folder the hit is in
        cells = cells.push(
            ellipsis(crate::model::pane::search::where_of(&r.path, &files.home))
                .size(s.font_s)
                .class(ewe::theme::Text::Muted)
                .width(Length::FillPortion(WHERE_PART)),
        );
    }
    if cols.mtime {
        cells = cells.push(cell(format_date(r.mtime), MTIME_WIDTH, false));
    }
    if cols.size {
        cells = cells.push(cell(
            if r.dir {
                String::new()
            } else {
                format_bytes(r.size)
            },
            SIZE_WIDTH,
            true,
        ));
    }
    if cols.kind && !search {
        cells = cells.push(cell(tr!(r.kind.label_id()), KIND_WIDTH, false));
    }
    let c = container(cells)
        .height(s.control_lg)
        .padding(Padding {
            left: s.space_s,
            right: s.space_s,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .align_y(Alignment::Center);
    if selected {
        c.class(style::selected(t.shape.secondary)).into()
    } else {
        c.into()
    }
}

/// The row's 16px icon: a thumbnail when there is one, else the kind's glyph in
/// its colour (`.fm-icon.kind-*`).
pub fn row_icon<'a>(files: &'a Files, r: &Row) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let px = s.icon_md;
    if let Some(state) = super::thumb_state(files, r, px as u32) {
        return container(
            image(state)
                .square(px)
                .fit(Fit::Cover)
                .corner(Corner::Square),
        )
        .class(style::thumb_frame(t.shape.slight))
        .into();
    }
    let tone = if r.hidden {
        ewe::theme::Text::Muted
    } else {
        style::kind_tone(r.kind, r.is_executable())
    };
    container(icon(r.icon()).size(IconSize::Md).class(tone))
        .center(px)
        .into()
}
