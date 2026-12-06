//! The top bar (`.fm-tabbar`): the places button, the tab strip with its +, and
//! on the right search, split view, preview pane, operations (when any) and new
//! window — or one ⋯ in a compact window.

use ewe::iced::widget::button;
use ewe::iced::window;
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{bounded, container, ellipsis, icon_button, menu_button, row, space};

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
        .width(Length::Fill)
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
        // `.tab { flex: 0 1 auto; min-width: 96px; max-width: var(--panel-sm) }`:
        // as wide as its label, bounded (`Fill` on every level down to the label,
        // so at `max` the name truncates and the close button keeps its room)
        let min = 2.0 * s.control_2xl;
        let max = if layout.tier == Tier::Tiny && !selected {
            min
        } else {
            s.panel_sm
        };
        let chip = button(container(inner).center_y(Length::Fill).width(Length::Fill))
            .class(style::tab(selected))
            .height(s.control_md)
            .width(Length::Fill)
            .padding(Padding {
                top: 0.0,
                right: s.space_xs,
                bottom: 0.0,
                left: s.space_s,
            })
            .on_press(Message::Win(id, WinMsg::SelectTab(tab.id)));
        let chip = ewe::iced::widget::mouse_area(bounded(chip).min_width(min).max_width(max))
            .on_right_press(Message::Menu(menus::Msg::TabPress(id, tab.id)));
        // a drop on a tab lands in its folder
        let chip = match files.panes.get(&tab.active_pane()) {
            Some(p) if p.mode() == crate::model::pane::Mode::Folder && p.error.is_none() => {
                super::dnd::target(chip, p.path.clone(), p.writable)
            }
            _ => chip.into(),
        };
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
            .selected(files.look.search_shown(id))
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
