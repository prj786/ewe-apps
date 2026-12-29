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
/// `cols-trash` and search results: the name and Original location / Where
/// share `1fr` / `0.8fr`.
const NAME_SHARE: u16 = 5;
const WHERE_SHARE: u16 = 4;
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
    let head_label =
        |sort: Sort, label: String, width: Option<f32>, right: bool| -> Element<'a, Message> {
            let on = vp.sort == sort;
            let mut inner = row![]
                .spacing(s.space_xs)
                .height(Length::Fill)
                .align_y(Alignment::Center);
            if right {
                inner = inner.push(space().width(Length::Fill));
            }
            inner = inner.push(
                ewe::widget::text(label)
                    .size(s.font_xs)
                    .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                        s.line_xs.into(),
                    ))
                    .font(ewe::font::sans(ewe::iced::font::Weight::Semibold)),
            );
            if on {
                inner = inner.push(
                    icon(if vp.desc { "chevron-down" } else { "arrow-up" }).size(IconSize::Xs),
                );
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
    let head = |sort: Sort, width: Option<f32>, right: bool| {
        head_label(sort, tr!(sort.label_id()), width, right)
    };
    let head_as = |sort: Sort, id: &str, width: f32| head_label(sort, tr!(id), Some(width), false);
    let mut r = row![]
        .spacing(s.space_s)
        .align_y(Alignment::Center)
        .height(Length::Fill);
    if pane.is_trash() {
        // `cols-trash`: Name, Original location (no sort), Deleted (sorts by the
        // date), Size — `minmax(0, 1fr) minmax(0, 0.8fr) 140px 88px`
        let named = |id: &str| {
            ewe::widget::text(tr!(id))
                .size(s.font_xs)
                .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                    s.line_xs.into(),
                ))
                .font(ewe::font::sans(ewe::iced::font::Weight::Semibold))
                .class(ewe::theme::Text::Muted)
        };
        r = r.push(container(head(Sort::Name, None, false)).width(Length::FillPortion(NAME_SHARE)));
        if cols.kind {
            r = r.push(
                container(named("files-col-original"))
                    .center_y(Length::Fill)
                    .width(Length::FillPortion(WHERE_SHARE)),
            );
        }
        if cols.mtime {
            r = r.push(head_as(Sort::Mtime, "files-col-deleted", MTIME_WIDTH));
        }
        if cols.size {
            r = r.push(head(Sort::Size, Some(SIZE_WIDTH), true));
        }
    } else if pane.mode() == Mode::Search {
        // search results: Name 1fr, Where 0.8fr (no sort), Modified, Size — no Type
        r = r.push(container(head(Sort::Name, None, false)).width(Length::FillPortion(NAME_SHARE)));
        if cols.kind {
            r = r.push(
                container(
                    ewe::widget::text(tr!("files-col-where"))
                        .size(s.font_xs)
                        .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                            s.line_xs.into(),
                        ))
                        .font(ewe::font::sans(ewe::iced::font::Weight::Semibold))
                        .class(ewe::theme::Text::Muted),
                )
                .center_y(Length::Fill)
                .width(Length::FillPortion(WHERE_SHARE)),
            );
        }
        if cols.mtime {
            r = r.push(head(Sort::Mtime, Some(MTIME_WIDTH), false));
        }
        if cols.size {
            r = r.push(head(Sort::Size, Some(SIZE_WIDTH), true));
        }
    } else {
        r = r.push(head(Sort::Name, None, false));
        if cols.mtime {
            r = r.push(head(Sort::Mtime, Some(MTIME_WIDTH), false));
        }
        if cols.size {
            r = r.push(head(Sort::Size, Some(SIZE_WIDTH), true));
        }
        if cols.kind {
            r = r.push(head(Sort::Kind, Some(KIND_WIDTH), false));
        }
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

/// A muted 12px cell (`.fm-col-mtime` and friends); half its alpha on a cut row.
fn cell<'a>(
    text: String,
    width: impl Into<Length>,
    right: bool,
    cut: bool,
) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let tone = if cut {
        style::faded(ewe::theme::Text::Muted)
    } else {
        ewe::theme::Text::Muted
    };
    let mut e = ellipsis(text).size(s.font_s).class(tone).width(width);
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
    let cut = files.ops.is_cut(&r.path);
    let mut line = row![row_icon(files, r)]
        .spacing(s.space_s + s.space_xxs)
        .align_y(Alignment::Center);
    let name_tone = if r.hidden {
        ewe::theme::Text::Secondary
    } else {
        ewe::theme::Text::Primary
    };
    let name_tone = if cut {
        style::faded(name_tone)
    } else {
        name_tone
    };
    // the inline rename field takes the name's place (`NameField`)
    line = line.push(
        crate::view::ops::rename_field(files, pane.id, r, false).unwrap_or_else(|| {
            ellipsis(r.display.clone())
                .style(Type::Body)
                .class(name_tone)
                .width(Length::Fill)
                .into()
        }),
    );
    let size = || {
        if r.dir {
            String::new()
        } else {
            format_bytes(r.size)
        }
    };
    let mut cells = row![].spacing(s.space_s).align_y(Alignment::Center);
    if let Some(trashed) = &r.trashed {
        // the Trash: Original location (`whereOf`), Deleted, Size
        cells = cells.push(container(line).width(Length::FillPortion(NAME_SHARE)));
        if cols.kind {
            cells = cells.push(cell(
                where_of(&trashed.original, &files.home),
                Length::FillPortion(WHERE_SHARE),
                false,
                cut,
            ));
        }
        if cols.mtime {
            cells = cells.push(cell(format_date(trashed.deleted), MTIME_WIDTH, false, cut));
        }
        if cols.size {
            cells = cells.push(cell(size(), SIZE_WIDTH, true, cut));
        }
    } else if pane.mode() == Mode::Search {
        // search results: Name 1fr, Where 0.8fr (`.fm-col-where`: the folder
        // the hit is in), Modified, Size — no Type
        cells = cells.push(container(line).width(Length::FillPortion(NAME_SHARE)));
        if cols.kind {
            cells = cells.push(cell(
                crate::model::pane::search::where_of(&r.path, &files.home),
                Length::FillPortion(WHERE_SHARE),
                false,
                cut,
            ));
        }
        if cols.mtime {
            cells = cells.push(cell(format_date(r.mtime), MTIME_WIDTH, false, cut));
        }
        if cols.size {
            cells = cells.push(cell(size(), SIZE_WIDTH, true, cut));
        }
    } else {
        cells = cells.push(line);
        if cols.mtime {
            cells = cells.push(cell(format_date(r.mtime), MTIME_WIDTH, false, cut));
        }
        if cols.size {
            cells = cells.push(cell(size(), SIZE_WIDTH, true, cut));
        }
        if cols.kind {
            // an app that is not ready says how it stands ("Installing 43%")
            let kind = crate::view::devices::kind_label(files, r)
                .unwrap_or_else(|| tr!(r.kind.label_id()));
            cells = cells.push(cell(kind, KIND_WIDTH, false, cut));
        }
    }
    let mut c = container(cells)
        .height(s.control_lg)
        .padding(Padding {
            left: s.space_s,
            right: s.space_s,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .align_y(Alignment::Center);
    if pane.selection.focus() == Some(i) {
        // the Menu key opens the selection's menu under this row
        c = c.id(crate::view::menus::cursor_id(pane.id));
    }
    let c: Element<'a, Message> = if selected {
        c.class(style::selected(t.shape.secondary)).into()
    } else {
        c.into()
    };
    let c = ewe::iced::widget::mouse_area(c)
        .on_right_press(Message::Menu(crate::view::menus::Msg::RowPress(pane.id, i)));
    // the row drags its files; a folder row takes drops
    let c = crate::view::dnd::folder_target(pane, r, c);
    crate::view::dnd::source(files, pane, i, r, c)
}

/// The row's 16px icon: a thumbnail when there is one, else the icon theme's
/// picture of the folder or the file's type, else the kind's glyph in its colour (`.fm-icon.kind-*`).
pub fn row_icon<'a>(files: &'a Files, r: &Row) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let px = s.icon_md;
    // an app: its card's own icon, the ring over it while it comes in
    if let Some(app) = crate::view::devices::row_icon(files, r) {
        return app;
    }
    let cut = files.ops.is_cut(&r.path);
    if let Some(state) = super::thumb_state(files, r, px as u32) {
        let thumb = container(
            image(state)
                .square(px)
                .fit(Fit::Cover)
                .corner(Corner::Square),
        )
        .class(style::thumb_frame(t.shape.slight));
        if cut {
            return ewe::iced::widget::stack![
                thumb,
                container(space())
                    .width(px)
                    .height(px)
                    .class(style::cut_veil())
            ]
            .into();
        }
        return thumb.into();
    }
    if let Some(picture) = super::theme_picture(files, r, px) {
        return picture;
    }
    let tone = if r.hidden {
        ewe::theme::Text::Muted
    } else {
        style::kind_tone(r.kind, r.is_executable())
    };
    let tone = if cut { style::faded(tone) } else { tone };
    container(icon(r.icon()).size(IconSize::Md).class(tone))
        .center(px)
        .into()
}

/// `whereOf`: the folder a trashed row came from — "Home", "~/Documents", or
/// the full path.
pub fn where_of(original: &std::path::Path, home: &std::path::Path) -> String {
    let parent = original.parent().unwrap_or(std::path::Path::new("/"));
    if parent == home {
        tr!("files-home")
    } else {
        crate::model::format::tilde_path(parent, home)
    }
}
