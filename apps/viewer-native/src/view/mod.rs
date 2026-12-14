//! The window (`App.tsx`): the header with the app's name, the tab strip and
//! the ⋯ menu; the start screen or the open tab's view; drops; the About
//! dialog, the tab menu, toasts. Every size is a token or one of `app.css`'s
//! stated pixel constants.

pub mod book;
pub mod comic;
pub mod format;
pub mod image;
pub mod layer;
pub mod office;
pub mod other;
pub mod pdf;
pub mod start;
pub mod text;
pub mod toolbar;
pub mod wheel;

use ewe::app::Core;
use ewe::iced::keyboard::{Key, Modifiers};
use ewe::iced::widget::{button, mouse_area};
use ewe::prelude::*;
use ewe::widget::{
    MenuAt, bounded, column, container, dialog, divider, drag_area, ellipsis, icon_button,
    key_value, kv, menu, menu_at, menu_button, menu_item, modal, row, space, toaster,
};

use crate::app::{Message, TabMsg, View, Viewer};
use crate::style;

/// `.app-name-text` shows from this window width up (`@container app (width >= 900px)`).
const NAME_FROM: f32 = 900.0; // ewe-lint: allow
/// The kit's Tabs: under this width every other tab keeps a short label.
const SHORT_TABS_BELOW: f32 = 480.0; // ewe-lint: allow

/// A key press handed to the open tab's view.
#[derive(Debug, Clone)]
pub struct Press {
    pub key: Key,
    /// The Latin letter printed on the key, lower case (`comboKey`).
    pub letter: Option<char>,
    pub mods: Modifiers,
    /// A widget (a field) took it.
    pub captured: bool,
}

impl Press {
    pub fn ctrl(&self) -> bool {
        self.mods.control() || self.mods.logo()
    }
    /// The plain letter (no Ctrl/Alt), or the character typed ("+", "/", "1").
    pub fn is(&self, c: char) -> bool {
        self.letter == Some(c)
            || matches!(&self.key, Key::Character(s) if s.starts_with(c) && s.chars().count() == 1)
    }
    pub fn named(&self, n: ewe::iced::keyboard::key::Named) -> bool {
        self.key == Key::Named(n)
    }
}

pub fn window<'a>(app: &'a Viewer, core: &'a Core) -> Element<'a, Message> {
    let root = app.root();
    let header = header(app);
    let body: Element<'a, Message> = match app.current() {
        None => start::view(app),
        Some(tab) => {
            let ctx = app.ctx(true);
            let id = tab.id;
            let v: Element<'a, TabMsg> = match &tab.view {
                View::Pdf(v) => v.view(ctx).map(TabMsg::Pdf),
                View::Image(v) => v.view(ctx).map(TabMsg::Image),
                View::Text(v) => v.view(ctx).map(TabMsg::Text),
                View::Other(v) => v.view(ctx).map(TabMsg::Other),
                View::Book(v) => v.view(ctx).map(TabMsg::Book),
                View::Docx(v) => v.view(ctx).map(TabMsg::Docx),
                View::Sheet(v) => v.view(ctx).map(TabMsg::Sheet),
                View::Comic(v) => v.view(ctx).map(TabMsg::Comic),
            };
            v.map(move |m| Message::Tab(id, Box::new(m)))
        }
    };
    let presenting = matches!(app.current().map(|t| &t.view), Some(View::Pdf(v)) if v.presenting());
    let body = drag_area::<(), Message>(container(body).width(Length::Fill).height(Length::Fill))
        .window(core.window)
        .on_drop_files(|d| Message::Dropped(d.paths));
    let page: Element<'a, Message> = if presenting {
        body.into()
    } else {
        column![header, divider().full(), body].into()
    };
    let page = container(page)
        .class(style::base())
        .width(root.width)
        .height(root.height);
    let page = container(page)
        .class(style::base())
        .width(Length::Fill)
        .height(Length::Fill);
    let page = menu_at(
        page,
        app.tab_menu
            .filter(|id| app.tabs.iter().any(|t| t.id == *id))
            .map(|id| (MenuAt::Pointer, tab_menu(app, id))),
    )
    .on_close(Message::TabMenu(None));
    let page = toaster(page, &app.toasts, Message::Toast);
    modal(page, app.about.then(|| about(core)))
}

fn header(app: &Viewer) -> Element<'_, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let root = app.root();
    let mut name = row![
        icon("book-open")
            .size(IconSize::Md)
            .class(ewe::theme::Text::Accent)
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);
    if root.width >= NAME_FROM {
        name = name.push(styled(Type::BodyStrong, "ewe Viewer").size(s.font_md));
    }
    // `.tabs`: every tab, then + at the end
    let mut strip = row![].spacing(s.space_xxs).align_y(Alignment::Center);
    let short = root.width < SHORT_TABS_BELOW;
    for tab in &app.tabs {
        let selected = Some(tab.id) == app.selected;
        let mut inner = row![
            icon(tab.kind.icon()).size(IconSize::Md),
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
                    .on_press(Message::Close(tab.id)),
            );
        }
        let max = if short && !selected {
            2.0 * s.control_2xl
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
            .on_press(Message::Select(tab.id));
        strip = strip.push(
            mouse_area(bounded(chip).max_width(max)).on_right_press(Message::TabMenu(Some(tab.id))),
        );
    }
    strip = strip.push(
        icon_button("plus", "Open a document")
            .size(ControlSize::Sm)
            .on_press(Message::Browse),
    );
    let bar = row![
        name,
        container(strip)
            .padding(s.space_xxs)
            .width(Length::Fill)
            .clip(true),
        // the pointer coming to ⋯ asks who is in reach ("Send to <phone>")
        mouse_area(menu_button(icon_button("ellipsis", "Menu"), app_menu(app)))
            .on_enter(Message::AskPhones),
    ]
    .spacing(s.space_xs)
    .align_y(Alignment::Center);
    container(bar)
        .class(style::raised())
        .padding(Padding {
            top: 0.0,
            right: s.space_xs,
            bottom: 0.0,
            left: s.space_md,
        })
        // `.app-header`: bar-height with its line inside (border-box)
        .height(s.bar_height - t.shape.border_1)
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .into()
}

/// "Send to <phone>" for a file: one item for one phone, a submenu for
/// several; nothing without a file or a phone in reach (`sendEntries`).
pub fn send_items<'a, M: Clone + 'a>(
    m: ewe::widget::Menu<'a, M>,
    phones: &[crate::phone::Phone],
    path: Option<&std::path::Path>,
    send: impl Fn(crate::phone::Phone) -> M,
) -> ewe::widget::Menu<'a, M> {
    let (Some(_), false) = (path.filter(|p| p.is_absolute()), phones.is_empty()) else {
        return m;
    };
    if let [only] = phones {
        return m.item(
            menu_item(format!("Send to {}", only.name))
                .icon("smartphone")
                .on_press(send(only.clone())),
        );
    }
    let sub = phones.iter().fold(menu(), |sub, p| {
        sub.item(
            menu_item(p.name.clone())
                .icon("smartphone")
                .on_press(send(p.clone())),
        )
    });
    m.item(menu_item("Send to phone").icon("smartphone").submenu(sub))
}

fn app_menu(app: &Viewer) -> ewe::widget::Menu<'_, Message> {
    let none = app.current().is_none();
    let shown = app.current().map(|t| t.shown.clone());
    let m = menu()
        .item(
            menu_item("Open…")
                .icon("folder-open")
                .shortcut(["Ctrl", "O"])
                .on_press(Message::Browse),
        )
        .item(
            menu_item("Open with…")
                .icon("external-link")
                .disabled(none)
                .on_press(Message::OpenWith),
        )
        .item(
            menu_item("Show in folder")
                .icon("folder")
                .disabled(none)
                .on_press(Message::ShowInFolder),
        );
    send_items(m, &app.phones, shown.as_deref(), |p| {
        Message::SendTo(p, shown.clone().into_iter().collect())
    })
    .divider()
    .item(
        menu_item("Close tab")
            .icon("x")
            .shortcut(["Ctrl", "W"])
            .disabled(none)
            .on_press_maybe(app.selected.map(Message::Close)),
    )
    .divider()
    .item(
        menu_item("About ewe Viewer")
            .icon("info")
            .on_press(Message::About(true)),
    )
}

fn tab_menu(app: &Viewer, id: crate::app::TabId) -> ewe::widget::Menu<'_, Message> {
    let shown = app
        .tabs
        .iter()
        .find(|t| t.id == id)
        .map(|t| t.shown.clone());
    let m = menu()
        .item(menu_item("Close").icon("x").on_press(Message::Close(id)))
        .item(
            menu_item("Close other tabs")
                .disabled(app.tabs.len() < 2)
                .on_press(Message::CloseOthers(id)),
        )
        .divider()
        .item(
            menu_item("Copy path")
                .icon("copy")
                .on_press(Message::CopyPath(id)),
        );
    send_items(m, &app.phones, shown.as_deref(), |p| {
        Message::SendTo(p, shown.clone().into_iter().collect())
    })
}

fn about(core: &Core) -> ewe::widget::Dialog<'_, Message> {
    dialog("ewe Viewer")
        .description(format!(
            "Version {} · the document and picture viewer of the ewe desktop.",
            core.version
        ))
        .push(key_value([
            // 0.8.1's rows in its order, each with the port's own engine
            kv("PDF", "poppler (GPL-2.0 or GPL-3.0)"),
            kv("Books", "Blitz, Stylo (MIT / Apache-2.0, MPL-2.0)"),
            kv("Word", "Blitz, Stylo (MIT / Apache-2.0, MPL-2.0)"),
            kv("Spreadsheets", "calamine (MIT)"),
            kv(
                "Code",
                "pulldown-cmark (MIT), encoding_rs, chardetng (Apache-2.0 / MIT)",
            ),
            kv("Pictures", "image-rs (MIT), resvg (Apache-2.0), libheif"),
            kv("Toolkit", "libewe, on iced (MIT)"),
        ]))
        .on_close(Message::About(false))
}

/// A muted line of small words (`.view-meta`).
pub fn meta<'a, M: 'a>(words: impl Into<String>) -> Element<'a, M> {
    let s = &ewe::theme::tokens().size;
    ellipsis(words.into())
        .size(s.font_xs)
        .line_height(ewe::iced::widget::text::LineHeight::Absolute(
            s.line_xs.into(),
        ))
        .class(ewe::theme::Text::Muted)
        .into()
}

/// An empty column that takes no room (iced drops a zero-size `space()`).
pub fn nothing<'a, M: 'a>() -> Element<'a, M> {
    space().width(0).height(0).into()
}

/// Words in the secondary colour, small.
pub fn small<'a, M: 'a>(words: impl Into<String>) -> Element<'a, M> {
    let s = &ewe::theme::tokens().size;
    ewe::widget::text(words.into())
        .size(s.font_s)
        .class(ewe::theme::Text::Secondary)
        .into()
}
