//! The top bar (`.fm-tabbar`): the places button, the tab strip with its +, and
//! on the right search, split view, preview pane, operations (when any) and new
//! window — or one ⋯ in a compact window.

use ewe::iced::widget::button;
use ewe::iced::window;
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{container, ellipsis, icon_button, menu_button, row, space};

use super::{Layout, menus, ops};
use crate::app::{Files, Message, Tier, Win, WinMsg};
use crate::style;

pub fn view<'a>(
    files: &'a Files,
    id: window::Id,
    win: &'a Win,
    layout: &Layout,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let compact = layout.tier.compact();
    let places_shown = if compact {
        win.places_drawer
    } else {
        files.prefs.places
    };
    let places_label = if places_shown {
        tr!("files-hide-places")
    } else if compact {
        tr!("files-places")
    } else {
        tr!("files-show-places")
    };

    let mut bar = row![
        icon_button("panel-left", places_label)
            .selected(places_shown)
            .on_press(Message::Win(id, WinMsg::TogglePlaces))
    ]
    .spacing(s.space_xxs)
    .align_y(Alignment::Center);

    // the strip: every tab, then +; the open tab keeps its name
    let mut strip = row![].spacing(s.space_xxs).align_y(Alignment::Center);
    for tab in &win.tabs {
        let selected = tab.id == win.active;
        let icon_name = if tab.is_split() {
            "columns-2"
        } else {
            "folder"
        };
        let mut inner = row![
            icon(icon_name).size(IconSize::Md),
            ellipsis(tab.title.clone())
                .style(Type::Body)
                .width(Length::Fill),
        ]
        .spacing(s.space_xs)
        .height(Length::Fill)
        .align_y(Alignment::Center);
        if selected {
            inner = inner.push(
                button(container(icon("x").size(IconSize::Sm)).center(s.icon_lg))
                    .class(style::tab_close())
                    .padding(0)
                    .on_press(Message::Win(id, WinMsg::CloseTab(tab.id))),
            );
        } else {
            inner = inner.push(space().width(s.space_xs));
        }
        // `.tab { flex: 0 1 auto; min-width: 96px; max-width: 360px }`: iced has no
        // min-width, so the chip's width is estimated from its label (Geist 13px
        // averages about half an em per letter) and clamped to the stylesheet's
        let min = 2.0 * s.control_2xl;
        let max = if layout.tier == Tier::Tiny && !selected {
            min
        } else {
            s.panel_sm
        };
        let letters = tab.title.chars().count() as f32;
        let estimate = s.space_s
            + s.icon_md
            + s.space_xs
            + letters * s.font_md * 0.55
            + s.space_xs
            + s.icon_lg
            + s.space_xs;
        let width = estimate.clamp(min, max);
        let chip = button(container(inner).center_y(Length::Fill))
            .class(style::tab(selected))
            .height(s.control_md)
            .width(width)
            .padding(Padding {
                top: 0.0,
                right: s.space_xs,
                bottom: 0.0,
                left: s.space_s,
            })
            .on_press(Message::Win(id, WinMsg::SelectTab(tab.id)));
        // `.fm-tabs .tab { min-width: calc(var(--control-2xl) * 2) }`
        let chip = ewe::iced::widget::mouse_area(chip)
            .on_right_press(Message::Menu(menus::Msg::TabPress(id, tab.id)));
        strip = strip.push(chip);
    }
    strip = strip.push(
        icon_button("plus", tr!("files-new-tab"))
            .size(ControlSize::Sm)
            .on_press(Message::Win(id, WinMsg::NewTab)),
    );
    bar = bar.push(
        container(strip)
            .padding(s.space_xxs)
            .width(Length::Fill)
            .clip(true),
    );

    bar = bar.push(
        icon_button("search", tr!("files-search-tip"))
            .selected(files.look.search_open)
            .on_press(Message::Look(super::look::Msg::ToggleSearch(id))),
    );
    if compact {
        // its id: `--shot=more` opens the same menu under it
        bar = bar.push(
            container(menu_button(
                icon_button("ellipsis", tr!("files-more")),
                menus::more_menu(files, id),
            ))
            .id(menus::more_id(id)),
        );
    } else {
        bar = bar.push(
            icon_button("columns-2", tr!("files-split-tip"))
                .selected(win.tab().is_split())
                .on_press(Message::Win(id, WinMsg::ToggleSplit)),
        );
        bar = bar.push(
            icon_button("panel-right", tr!("files-preview-tip"))
                .selected(files.prefs.preview)
                .on_press(Message::Win(id, WinMsg::TogglePreview)),
        );
        if let Some(b) = ops::button(files, id) {
            bar = bar.push(b);
        }
        bar = bar.push(
            icon_button("app-window", tr!("files-new-window-tip"))
                .on_press(Message::Win(id, WinMsg::NewWindow)),
        );
    }

    super::raised(
        container(bar)
            .padding(Padding {
                top: s.space_xxs,
                bottom: s.space_xxs,
                left: s.space_xs,
                right: s.space_xs,
            })
            .height(s.bar_height)
            .align_y(Alignment::Center)
            .width(Length::Fill),
    )
    .width(Length::Fill)
    .into()
}
