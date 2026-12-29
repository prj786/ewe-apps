//! The grid view: tiles of ONE height (a name keeps its two lines whether it
//! fills them or not) in a virtual grid — only the rows in view exist. The
//! columns stretch to share the width as `repeat(auto-fill, minmax(zoom + 16px,
//! 1fr))` did: libewe's `virtual_grid` stretches by itself (as many cells of
//! at least `zoom + space-md` as fit, the first at x 0).

use ewe::icon::vector_icon;
use ewe::prelude::*;
use ewe::widget::{Corner, Fit, column, container, ellipsis, image, space, virtual_grid};

use crate::app::{Files, Message};
use crate::model::pane::{Mode, Msg, Pane};
use crate::model::{FileKind, Row, ViewPrefs};
use crate::style;

/// The tile's picture box: `0.75 × zoom` wide, `0.67 × zoom` tall (files.css).
const ICON_BOX_W: f32 = 0.75;
const ICON_BOX_H: f32 = 0.67;
/// The glyph inside: `0.375 × zoom`.
const GLYPH: f32 = 0.375;
/// `.fm-tile .fm-icon svg { stroke-width: 1.5 }` on Lucide's 24-unit grid.
const TILE_STROKE: f32 = 1.5;
/// `.fm-tile .kind-folder svg { fill: color-mix(in srgb, var(--accent) 22%, transparent) }`.
const FOLDER_FILL: f32 = 0.22;

/// The grid's geometry for a zoom: the least cell width and the tile's height.
pub fn geometry(zoom: f32) -> (f32, f32) {
    let s = &ewe::theme::tokens().size;
    let min_cell = zoom + s.space_md;
    let tile = s.space_s + (zoom * ICON_BOX_H).round() + s.space_s + 2.0 * s.line_s + s.space_s;
    (min_cell, tile)
}

pub fn view<'a>(files: &'a Files, pane: &'a Pane, vp: &ViewPrefs) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let id = pane.id;
    let zoom = vp.zoom as f32;
    let (min_cell, mut tile_h) = geometry(zoom);
    if pane.is_trash() || pane.mode() == Mode::Search {
        // `.fm-sub`: the Trash's tiles say where each came from, a search's
        // where each is — one line more
        tile_h += s.space_s + s.line_xs;
    }
    let grid = virtual_grid(pane.rows.len(), move |i| tile(files, pane, i, zoom))
        .cell(Size::new(min_cell, tile_h))
        .gap(s.space_xs)
        .selection(&pane.selection)
        .on_select(move |pick| Message::Pane(id, Msg::Pick(pick)))
        .on_activate(move |i| Message::Pane(id, Msg::Activate(i)))
        .id(pane.list_id())
        .radius(t.shape.rounded);
    container(grid)
        .padding(s.space_md)
        .width(Length::Fill)
        .height(Length::Fill)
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
    // `.fm-sub`: where a trashed row came from, or where a search hit is
    let sub = if let Some(trashed) = &r.trashed {
        Some(super::list::where_of(&trashed.original, &files.home))
    } else if pane.mode() == Mode::Search {
        Some(crate::model::pane::search::where_of(&r.path, &files.home))
    } else {
        None
    };
    if let Some(sub) = sub {
        let tone = if cut {
            style::faded(ewe::theme::Text::Muted)
        } else {
            ewe::theme::Text::Muted
        };
        body = body.push(
            ellipsis(sub)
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
    let c = ewe::iced::widget::mouse_area(c)
        .on_right_press(Message::Menu(crate::view::menus::Msg::RowPress(pane.id, i)));
    // the tile drags its files; a folder tile takes drops
    let c = crate::view::dnd::folder_target(pane, r, c);
    crate::view::dnd::source(files, pane, i, r, c)
}

/// How big the icon theme's picture is in a tile: as tall as its picture box
/// (the drawings carry their own margin).
pub fn picture_side(zoom: f32) -> f32 {
    (zoom * ICON_BOX_H).round()
}

/// The tile's picture box: a thumbnail filling it, else the icon theme's
/// picture of the folder or the file's type, else the kind's glyph.
fn tile_icon<'a>(files: &'a Files, r: &Row, zoom: f32) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let (w, h) = ((zoom * ICON_BOX_W).round(), (zoom * ICON_BOX_H).round());
    // an app: its card's own icon, dimmed behind a ring while it comes in
    if let Some(app) = crate::view::devices::tile_icon(files, r, w, h, (zoom * GLYPH).round()) {
        return app;
    }
    let cut = files.ops.is_cut(&r.path);
    if let Some(state) = super::tile_thumb_state(files, r, w.ceil() as u32) {
        // `.fm-thumb--pdf`: the whole first page on paper white, not cropped,
        // inside the ring (0.7.0's ring is a box-shadow around the box: a page
        // that touches an edge never covers it); the tile keeps its size
        let thumb = if r.kind == FileKind::Pdf {
            let ring = t.shape.border_1;
            container(
                image(state)
                    .width(w - 2.0 * ring)
                    .height(h - 2.0 * ring)
                    .fit(Fit::Contain)
                    .corner(Corner::Square),
            )
            .padding(ring)
            .class(style::paper_thumb_frame(t.shape.primary))
        } else {
            container(
                image(state)
                    .width(w)
                    .height(h)
                    .fit(Fit::Cover)
                    .corner(Corner::Primary),
            )
            .class(style::thumb_frame(t.shape.primary))
        };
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
    if let Some(picture) = super::theme_picture(files, r, picture_side(zoom)) {
        return container(picture).center_x(w).center_y(h).into();
    }
    let tone = if r.hidden {
        ewe::theme::Text::Muted
    } else {
        style::kind_tone(r.kind, r.is_executable())
    };
    let tone = if cut { style::faded(tone) } else { tone };
    // `.fm-tile .fm-icon svg { stroke-width: 1.5 }`, and a folder's body filled
    // `color-mix(in srgb, var(--accent) 22%, transparent)` (`.kind-folder`)
    let mut glyph = vector_icon(r.icon())
        .px((zoom * GLYPH).round())
        .stroke_width(TILE_STROKE)
        .class(tone);
    if r.dir && !r.hidden {
        glyph = glyph.fill(Tone::Accent, FOLDER_FILL);
    }
    container(glyph).center_x(w).center_y(h).into()
}
