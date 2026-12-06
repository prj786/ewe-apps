//! The pane's toolbar (`.fm-toolbar`): back, forward, up; the crumbs (a path
//! field while editing); the filter; new folder; hidden; sort; the grid / list
//! switch. It condenses by the pane's width: medium folds the filter into a
//! button and hidden / sort / view into ⋯; narrow drops Forward, collapses the
//! crumbs to "… › folder" and puts New folder into ⋯ too.

use ewe::iced::widget::button;
use ewe::iced::window;
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{
    container, ellipsis, icon_button, menu, menu_button, menu_item, row, search_field, text_field,
};

use super::PaneTier;
use crate::app::{Files, Message};
use crate::model::pane::{Msg, Pane};
use crate::model::{Sort, View};
use crate::style;
use crate::view::menus;

/// `.fm-filter { width: 168px }`.
const FILTER_WIDTH: f32 = 168.0; // ewe-lint: allow
/// `.fm-crumb { max-width: 220px }`.
const CRUMB_MAX: f32 = 220.0; // ewe-lint: allow

pub fn view<'a>(
    files: &'a Files,
    _win: window::Id,
    pane: &'a Pane,
    tier: PaneTier,
    _active: bool,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let id = pane.id;
    let vp = pane.prefs(&files.prefs);
    let m = |msg: Msg| Message::Pane(id, msg);
    let filter_shown = tier == PaneTier::Wide || pane.filter_open || !pane.filter.is_empty();

    let mut bar = row![].spacing(s.space_xxs).align_y(Alignment::Center);
    bar = bar.push(
        icon_button("arrow-left", tr!("files-back"))
            .on_press_maybe(pane.can_back().then(|| m(Msg::Back))),
    );
    if tier != PaneTier::Narrow {
        bar = bar.push(
            icon_button("arrow-right", tr!("files-forward"))
                .on_press_maybe(pane.can_forward().then(|| m(Msg::Forward))),
        );
    }
    bar = bar.push(
        icon_button("arrow-up", tr!("files-up-tip"))
            .on_press_maybe(pane.can_up().then(|| m(Msg::Up))),
    );

    // the crumbs, or the path field; hidden under an expanded filter
    let crumbs_shown = tier == PaneTier::Wide || !filter_shown || pane.editing_path.is_some();
    if crumbs_shown {
        let field: Element<'a, Message> = match &pane.editing_path {
            Some(text) => text_field("", text.clone())
                .id(pane.path_id())
                .mono(true)
                .borderless(true)
                .size(ControlSize::Lg)
                .on_input(move |v| Message::Pane(id, Msg::PathInput(v)))
                .on_submit(m(Msg::PathSubmit))
                .on_escape(m(Msg::PathCancel))
                .width(Length::Fill)
                .into(),
            None => crumbs(files, pane, tier),
        };
        bar = bar.push(
            container(field)
                .padding(Padding {
                    left: s.space_xs,
                    right: s.space_xs,
                    ..Padding::ZERO
                })
                .width(Length::Fill),
        );
    }

    // the filter: a field (wide, or opened), else a button
    if filter_shown {
        let placeholder = if pane.mode() == crate::model::pane::Mode::Search {
            tr!("files-narrow-down")
        } else {
            tr!("files-filter")
        };
        let mut f = search_field(placeholder, pane.filter.clone())
            .id(pane.filter_id())
            .borderless(true)
            .size(ControlSize::Lg)
            .on_input(move |v| Message::Pane(id, Msg::Filter(v)))
            .on_clear(m(Msg::FilterClear))
            .on_submit(m(Msg::FilterSubmit));
        f = if tier == PaneTier::Wide {
            f.width(FILTER_WIDTH)
        } else {
            f.width(Length::Fill)
        };
        bar = bar.push(container(f).padding(Padding {
            right: s.space_xs,
            ..Padding::ZERO
        }));
    } else {
        bar = bar.push(icon_button("search", tr!("files-filter-tip")).on_press(m(Msg::FilterOpen)));
    }

    let can_new = pane.writable && !pane.is_trash();
    if tier != PaneTier::Narrow {
        bar = bar.push(
            icon_button("folder-plus", tr!("files-new-folder-tip"))
                .on_press_maybe(can_new.then(|| m(Msg::NewFolder))),
        );
    }
    if tier == PaneTier::Wide {
        let (eye, eye_label) = if vp.hidden {
            ("eye", tr!("files-hide-hidden-tip"))
        } else {
            ("eye-off", tr!("files-show-hidden-tip"))
        };
        bar = bar.push(
            icon_button(eye, eye_label)
                .selected(vp.hidden)
                .on_press(m(Msg::ToggleHidden)),
        );
        let sort_label = tr!(vp.sort.sort_by_id());
        bar = bar.push(menu_button(
            icon_button("arrow-up-down", sort_label),
            menus::sort_menu(files, id),
        ));
        bar = bar.push(container(view_switch(id, vp.view)).padding(Padding {
            left: s.space_xs,
            ..Padding::ZERO
        }));
    } else {
        bar = bar.push(menu_button(
            icon_button("ellipsis", tr!("files-more")),
            menus::pane_more_menu(files, id, tier == PaneTier::Narrow),
        ));
    }
    let _ = Sort::ALL;

    container(bar)
        .height(s.control_xl + s.space_md)
        .padding(Padding {
            left: s.space_s,
            right: s.space_s,
            ..Padding::ZERO
        })
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .into()
}

/// `.fm-crumbs`: the sunken well with the path's crumbs; a click on its
/// background edits the path.
fn crumbs<'a>(files: &'a Files, pane: &'a Pane, tier: PaneTier) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let id = pane.id;
    let mut inner = row![].spacing(s.space_xxs).align_y(Alignment::Center);
    if pane.is_trash() {
        inner = inner.push(crumb_button(
            row![
                icon("trash-2").size(IconSize::Sm),
                ellipsis(tr!("files-trash")).style(Type::Body)
            ]
            .spacing(s.space_xs)
            .align_y(Alignment::Center),
            true,
            None,
        ));
    } else {
        let crumbs = pane.crumbs(&files.home, &files.roots());
        let n = crumbs.len();
        let shown: Vec<(usize, &crate::model::format::Crumb)> = if tier == PaneTier::Narrow {
            crumbs
                .iter()
                .enumerate()
                .skip(n.saturating_sub(1))
                .collect()
        } else {
            crumbs.iter().enumerate().collect()
        };
        if tier == PaneTier::Narrow && n > 1 {
            // "…" opens the parents
            let mut parents = menu();
            for c in crumbs.iter().take(n - 1).rev() {
                let glyph = if c.path == files.home {
                    "house"
                } else {
                    "folder"
                };
                parents = parents.item(
                    menu_item(c.label.clone())
                        .icon(glyph)
                        .on_press(Message::Pane(id, Msg::Go(c.path.clone()))),
                );
            }
            inner = inner.push(menu_button(
                ewe::widget::button("…").ghost().size(ControlSize::Sm),
                parents,
            ));
            inner = inner.push(
                icon("chevron-right")
                    .size(IconSize::Xs)
                    .class(ewe::theme::Text::Disabled),
            );
        }
        for (i, c) in shown {
            if i > 0 && tier != PaneTier::Narrow {
                inner = inner.push(
                    icon("chevron-right")
                        .size(IconSize::Xs)
                        .class(ewe::theme::Text::Disabled),
                );
            }
            let last = i == n - 1;
            let mut label = row![].spacing(s.space_xs).align_y(Alignment::Center);
            if i == 0 && c.path == files.home && tier != PaneTier::Narrow {
                label = label.push(icon("house").size(IconSize::Sm));
            }
            let mut name = ellipsis(c.label.clone()).style(Type::Body);
            if last {
                name = name.font(ewe::font::sans(ewe::iced::font::Weight::Medium));
            }
            label = label.push(name);
            // a crumb takes drops into its folder (`dropHandlers(() => crumb().path)`)
            inner = inner.push(
                container(crate::view::dnd::target(
                    crumb_button(
                        label,
                        last,
                        Some(Message::Pane(id, Msg::Go(c.path.clone()))),
                    ),
                    c.path.clone(),
                    true,
                ))
                .max_width(CRUMB_MAX),
            );
        }
    }
    // the strip scrolls sideways without a bar; `Listed` snaps it to its end
    let strip =
        ewe::iced::widget::scrollable(container(inner).height(Length::Fill).center_y(Length::Fill))
            .id(pane.crumbs_id())
            .direction(ewe::iced::widget::scrollable::Direction::Horizontal(
                ewe::iced::widget::scrollable::Scrollbar::new()
                    .width(0)
                    .scroller_width(0)
                    .margin(0),
            ))
            .height(Length::Fill)
            .width(Length::Shrink);
    let well = container(
        row![
            strip,
            ewe::iced::widget::mouse_area(
                ewe::widget::space()
                    .width(Length::Fill)
                    .height(Length::Fill)
            )
            .on_press(Message::Pane(id, Msg::EditPath))
        ]
        .align_y(Alignment::Center)
        .height(Length::Fill),
    )
    .height(s.control_lg)
    .padding(Padding {
        left: s.space_xs,
        right: s.space_xs,
        ..Padding::ZERO
    })
    .width(Length::Fill)
    .clip(true)
    .class(style::well(false, false));
    well.into()
}

fn crumb_button<'a>(
    content: impl Into<Element<'a, Message>>,
    last: bool,
    on_press: Option<Message>,
) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    button(container(content).center_y(Length::Fill))
        .class(style::crumb(last))
        .height(s.control_sm)
        .padding(Padding {
            left: s.space_xs,
            right: s.space_xs,
            ..Padding::ZERO
        })
        .on_press_maybe(on_press)
        .into()
}

/// `.fm-views`: the grid / list switch, a sunken well with two small buttons.
fn view_switch<'a>(id: crate::model::PaneId, view: View) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let one = |glyph: &'static str, v: View, label: String| {
        ewe::widget::tooltip(
            button(container(icon(glyph).size(IconSize::Sm)).center(s.control_sm))
                .class(style::view_switch(view == v))
                .padding(0)
                .on_press(Message::Pane(id, Msg::SetView(v))),
            label,
        )
    };
    container(
        row![
            one("layout-grid", View::Grid, tr!("files-grid-tip")),
            one("list", View::List, tr!("files-list-tip"))
        ]
        .spacing(s.space_xxs),
    )
    .padding(s.space_xxs)
    .class(style::well(false, false))
    .into()
}
