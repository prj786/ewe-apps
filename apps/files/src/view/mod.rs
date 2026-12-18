//! The window: the top bar, the places column, the panes of the active tab, the
//! preview pane, and the layers over them (drawer, overlay, menus, dialogs,
//! toasts). Every size is a token or one of the stylesheet's stated pixel
//! constants ([`Layout`]).

pub mod devices;
pub mod dialogs;
pub mod dnd;
pub mod look;
pub mod menus;
pub mod ops;
pub mod pane;
pub mod places;
pub mod preview;
pub mod tabbar;

use ewe::app::Core;
use ewe::iced::widget::{mouse_area, stack};
use ewe::iced::window;
use ewe::prelude::*;
use ewe::widget::{column, container, divider, modal, row, space, toaster, vertical_divider};

use crate::app::{Files, Message, Tier, Win, WinMsg};
use crate::style;

/// Where the columns fall for a window of this size (`files.css`'s tiers and the
/// pane's own `min-width`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    pub tier: Tier,
    /// The window's size (the `--shot-width` / `--shot-height` root when set).
    pub size: Size,
    /// The places column; 0 when hidden or a drawer.
    pub places_width: f32,
    /// The preview pane; 0 when hidden or an overlay.
    pub preview_width: f32,
    /// What is left for the panes.
    pub main_width: f32,
    /// How many panes of the tab are shown (a split that no longer fits shows one).
    pub panes_shown: usize,
    pub pane_width: f32,
}

impl Layout {
    /// `.fm-pane { min-width: 300px }`: two panes never squeeze each other under it.
    pub const PANE_MIN: f32 = 300.0; // ewe-lint: allow
    /// `--places-w` wide and medium.
    pub const PLACES_WIDE: f32 = 212.0; // ewe-lint: allow
    pub const PLACES_MEDIUM: f32 = 168.0; // ewe-lint: allow
    /// A split tab under this main width shows its active pane only.
    pub const SPLIT_MIN: f32 = 600.0; // ewe-lint: allow
    /// The preview's share of a medium window (`min(var(--panel-sm), 38%)`).
    pub const PREVIEW_SHARE: f32 = 0.38;

    pub fn of(files: &Files, win: &Win) -> Layout {
        let t = ewe::theme::tokens();
        let s = &t.size;
        let size = Size::new(
            files.shot_size.0.unwrap_or(win.size.width),
            files.shot_size.1.unwrap_or(win.size.height),
        );
        let tier = Tier::of(size.width);
        let places_width = match tier {
            _ if !files.prefs.places => 0.0,
            Tier::Wide => Self::PLACES_WIDE,
            Tier::Medium => Self::PLACES_MEDIUM,
            _ => 0.0,
        };
        let preview_width = match tier {
            _ if !files.prefs.preview => 0.0,
            Tier::Wide => s.panel_sm,
            Tier::Medium => s.panel_sm.min(size.width * Self::PREVIEW_SHARE),
            _ => 0.0,
        };
        let lines = [places_width, preview_width]
            .iter()
            .filter(|w| **w > 0.0)
            .count() as f32
            * t.shape.border_1;
        let main_width = (size.width - places_width - preview_width - lines).max(0.0);
        let panes = win.tab().panes.len();
        let panes_shown = if panes > 1 && main_width < Self::SPLIT_MIN {
            1
        } else {
            panes.max(1)
        };
        Layout {
            tier,
            size,
            places_width,
            preview_width,
            main_width,
            panes_shown,
            pane_width: main_width / panes_shown as f32,
        }
    }
}

/// One window of the app.
pub fn window<'a>(files: &'a Files, core: &'a Core, id: window::Id) -> Element<'a, Message> {
    // an `--install=` window is the Install view, not a folder window
    if let Some(install) = devices::install_window(files, id) {
        return install;
    }
    let Some(win) = files.win(id) else {
        return container(space())
            .class(ewe::theme::Container::Window)
            .width(Length::Fill)
            .height(Length::Fill)
            .into();
    };
    let t = ewe::theme::tokens();
    let s = &t.size;
    let layout = Layout::of(files, win);
    let compact = layout.tier.compact();

    let top = tabbar::view(files, id, win, &layout);

    // the active tab's panes, side by side
    let tab = win.tab();
    let mut panes = row![].height(Length::Fill);
    let shown: Vec<_> = if layout.panes_shown == 1 && tab.is_split() {
        vec![tab.active_pane()]
    } else {
        tab.panes.clone()
    };
    for (i, pane_id) in shown.iter().enumerate() {
        if i > 0 {
            panes = panes.push(vertical_divider().full());
        }
        let active = !tab.is_split() || *pane_id == tab.active_pane();
        let pane = pane::view(files, id, *pane_id, &layout, active, tab.is_split());
        let pane: Element<'a, Message> = if tab.is_split() {
            mouse_area(pane)
                .on_press(Message::Win(id, WinMsg::ActivatePane(*pane_id)))
                .into()
        } else {
            pane
        };
        panes = panes.push(container(pane).width(Length::Fill).height(Length::Fill));
    }
    let mut main = column![].width(Length::Fill).height(Length::Fill);
    if let Some(bar) = look::search_bar(files, id) {
        main = main.push(bar);
    }
    main = main.push(panes);

    let mut body = row![].height(Length::Fill);
    if layout.places_width > 0.0 {
        body = body
            .push(places::view(files, id, win, &layout, false))
            .push(vertical_divider().full());
    }
    body = body.push(container(main).width(Length::Fill).height(Length::Fill));
    if layout.preview_width > 0.0 {
        body = body
            .push(vertical_divider().full())
            .push(preview::view(files, id, win, &layout, false));
    }

    let root = column![top, divider().full(), body]
        .width(Length::Fill)
        .height(Length::Fill);
    let mut layers = stack![root];
    if compact && win.places_drawer {
        // the drawer over the pane: a click beside it closes it
        let drawer = places::view(files, id, win, &layout, true);
        layers = layers.push(
            row![
                container(drawer).padding(Padding {
                    top: s.bar_height + s.space_xs,
                    left: s.space_s,
                    bottom: s.space_s,
                    right: 0.0
                }),
                mouse_area(space().width(Length::Fill).height(Length::Fill))
                    .on_press(Message::Win(id, WinMsg::CloseOverlays)),
            ]
            .width(Length::Fill)
            .height(Length::Fill),
        );
    }
    if compact && win.preview_overlay {
        let overlay = preview::view(files, id, win, &layout, true);
        layers = layers.push(
            row![
                mouse_area(space().width(Length::Fill).height(Length::Fill))
                    .on_press(Message::Win(id, WinMsg::CloseOverlays)),
                container(overlay).padding(Padding {
                    top: s.bar_height + s.space_xs,
                    right: s.space_s,
                    bottom: s.space_s,
                    left: 0.0
                }),
            ]
            .width(Length::Fill)
            .height(Length::Fill),
        );
    }
    if let Some(panel) = ops::panel(files, id) {
        layers = layers.push(panel);
    }
    if let Some(ql) = look::quick_look(files, id) {
        layers = layers.push(ql);
    }

    // every row, place, tab and pane inside is a drag source or a drop target
    let layers = dnd::area(layers, id);
    // `--shot-width` / `--shot-height`: the root as a smaller window, top-left
    let sized: Element<'a, Message> = match files.shot_size {
        (None, None) => layers,
        (w, h) => container(
            container(layers)
                .width(w.map_or(Length::Fill, Length::Fixed))
                .height(h.map_or(Length::Fill, Length::Fixed)),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Start)
        .align_y(Alignment::Start)
        .into(),
    };
    let mut ground = stack![
        container(sized)
            .class(ewe::theme::Container::Window)
            .width(Length::Fill)
            .height(Length::Fill)
    ];
    // the Install view of a card is a card of its own over the window it was
    // opened in (the one dialog slot's window), never over every window
    if let Some(install) = devices::overlay(files, id) {
        ground = ground.push(install);
    }
    // toasts are said where the person is: the window with the keyboard, not
    // every window of the app at once
    let with_toasts: Element<'a, Message> = if files.key_window() == Some(id) {
        toaster(ground, &files.toasts, Message::Toast)
    } else {
        ground.into()
    };
    let _ = core;
    // a job of this window that waits on a name clash asks first
    menus::layer(
        files,
        id,
        modal(
            with_toasts,
            ops::conflict(files, id).or_else(|| dialogs::view(files, id)),
        ),
    )
}

/// A `surface-raised` column (places, preview, the top bar).
pub fn raised<'a>(
    content: impl Into<Element<'a, Message>>,
) -> ewe::iced::widget::Container<'a, Message, ewe::Theme> {
    container(content).class(style::raised())
}
