//! The grid view: tiles of ONE height (a name keeps its two lines whether it
//! fills them or not) in a virtual grid — only the rows in view exist. The
//! columns stretch to share the width as `repeat(auto-fill, minmax(zoom + 16px,
//! 1fr))` did, so the count is computed from the width the grid is given.

use ewe::iced::widget::responsive;
use ewe::prelude::*;
use ewe::widget::{Corner, Fit, column, container, ellipsis, image, space, virtual_grid};

use crate::app::{Files, Message};
use crate::model::pane::{Msg, Pane};
use crate::model::{Row, ViewPrefs};
use crate::style;

/// The tile's picture box: `0.75 × zoom` wide, `0.67 × zoom` tall (files.css).
const ICON_BOX_W: f32 = 0.75;
const ICON_BOX_H: f32 = 0.67;
/// The glyph inside: `0.375 × zoom`.
const GLYPH: f32 = 0.375;

/// The grid's geometry for a zoom: the least cell width and the tile's height.
pub fn geometry(zoom: f32) -> (f32, f32) {
    let s = &ewe::theme::tokens().size;
    let min_cell = zoom + s.space_md;
    let tile = s.space_s + (zoom * ICON_BOX_H).round() + s.space_s + 2.0 * s.line_s + s.space_s;
    (min_cell, tile)
}

/// `floor((width + gap) / (min + gap))` columns, at least one, each stretched.
pub fn columns(width: f32, min_cell: f32, gap: f32) -> (usize, f32) {
    let cols = (((width + gap) / (min_cell + gap)).floor() as usize).max(1);
    let cell = ((width - (cols as f32 - 1.0) * gap) / cols as f32).max(1.0);
    (cols, cell)
}

pub fn view<'a>(files: &'a Files, pane: &'a Pane, vp: &ViewPrefs) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let id = pane.id;
    let zoom = vp.zoom as f32;
    let (min_cell, mut tile_h) = geometry(zoom);
    if pane.is_trash() {
        // `.fm-sub`: the Trash's tiles say where each came from, one line more
        tile_h += s.space_s + s.line_xs;
    }
    let gap = s.space_xs;
    let pad = s.space_md;
    responsive(move |size| {
        let (_, cell_w) = columns((size.width - 2.0 * pad).max(1.0), min_cell, gap);
        let grid = virtual_grid(pane.rows.len(), move |i| tile(files, pane, i, zoom))
            .cell(Size::new(cell_w, tile_h))
            .gap(gap)
            .selection(&pane.selection)
            .on_select(move |pick| Message::Pane(id, Msg::Pick(pick)))
            .on_activate(move |i| Message::Pane(id, Msg::Activate(i)))
            .id(pane.list_id())
            .radius(ewe::theme::tokens().shape.rounded);
        container(grid)
            .padding(pad)
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    })
    .into()
}

/// `.fm-tile`: the picture box over two lines of name.
fn tile<'a>(files: &'a Files, pane: &'a Pane, i: usize, zoom: f32) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let Some(r) = pane.rows.get(i) else {
        return space().into();
    };
    let selected = pane.selection.is_selected(i);
    let cut = files.ops.is_cut(&r.path);
    let name_tone = if selected {
        ewe::theme::Text::Primary
    } else {
        ewe::theme::Text::Secondary
    };
    let name_tone = if cut {
        style::faded(name_tone)
    } else {
        name_tone
    };
    // the inline rename field takes the name's two lines (`.fm-tile .fm-rename`);
    // an app that is not ready gives its name's second line to how it stands
    let name: Element<'a, Message> = crate::view::ops::rename_field(files, pane.id, r, true)
        .or_else(|| crate::view::devices::tile_label(files, r, name_tone))
        .unwrap_or_else(|| {
            ellipsis(r.display.clone())
                .size(s.font_s)
                .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                    s.line_s.into(),
                ))
                .lines(2)
                .align_x(ewe::iced::alignment::Horizontal::Center)
                .class(name_tone)
                .width(Length::Fill)
                .height(2.0 * s.line_s)
                .into()
        });
    let mut body = column![tile_icon(files, r, zoom), name]
        .spacing(s.space_s)
        .align_x(Alignment::Center)
        .width(Length::Fill);
    if let Some(trashed) = &r.trashed {
        let tone = if cut {
            style::faded(ewe::theme::Text::Muted)
        } else {
            ewe::theme::Text::Muted
        };
        body = body.push(
            ellipsis(super::list::where_of(&trashed.original, &files.home))
                .size(s.font_xs)
                .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                    s.line_xs.into(),
                ))
                .align_x(ewe::iced::alignment::Horizontal::Center)
                .class(tone)
                .width(Length::Fill),
        );
    }
    let mut c = container(body)
        .padding(Padding {
            top: s.space_s,
            bottom: s.space_s,
            left: s.space_xs,
            right: s.space_xs,
        })
        .width(Length::Fill);
    if pane.selection.focus() == Some(i) {
        // the Menu key opens the selection's menu under this tile
        c = c.id(crate::view::menus::cursor_id(pane.id));
    }
    let c: Element<'a, Message> = if selected {
        c.class(style::selected(t.shape.rounded)).into()
    } else {
        c.into()
    };
    ewe::iced::widget::mouse_area(c)
        .on_right_press(Message::Menu(crate::view::menus::Msg::RowPress(pane.id, i)))
        .into()
}

/// The tile's picture box: a thumbnail filling it, else the kind's glyph.
fn tile_icon<'a>(files: &'a Files, r: &Row, zoom: f32) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let (w, h) = ((zoom * ICON_BOX_W).round(), (zoom * ICON_BOX_H).round());
    // an app: its card's own icon, dimmed behind a ring while it comes in
    if let Some(app) = crate::view::devices::tile_icon(files, r, w, h, (zoom * GLYPH).round()) {
        return app;
    }
    let cut = files.ops.is_cut(&r.path);
    if let Some(state) = super::thumb_state(files, r, w.ceil() as u32) {
        let thumb = container(
            image(state)
                .width(w)
                .height(h)
                .fit(Fit::Cover)
                .corner(Corner::Primary),
        )
        .class(style::thumb_frame(t.shape.primary));
        if cut {
            return ewe::iced::widget::stack![
                thumb,
                container(space())
                    .width(w)
                    .height(h)
                    .class(style::cut_veil())
            ]
            .into();
        }
        return thumb.into();
    }
    let tone = if r.hidden {
        ewe::theme::Text::Muted
    } else {
        style::kind_tone(r.kind, r.is_executable())
    };
    let tone = if cut { style::faded(tone) } else { tone };
    container(icon(r.icon()).px((zoom * GLYPH).round()).class(tone))
        .center_x(w)
        .center_y(h)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eight_columns_in_the_reference_pane() {
        // the 0.7.0 shot: a 1068px pane, 16px padding each side, 112px tiles, 4px gaps
        let (cols, cell) = columns(1068.0 - 32.0, 112.0, 4.0);
        assert_eq!(cols, 8);
        assert!((cell - 126.0).abs() < 1.0, "{cell}");
        assert_eq!(columns(50.0, 112.0, 4.0).0, 1);
    }
}
