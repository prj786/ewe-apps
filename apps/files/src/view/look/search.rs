//! The search bar (`search.tsx`, Ctrl+Shift+F) over the panes: the words, the
//! Search button and Close, then Kind / Modified / Size and two switches,
//! "Hidden files too" and "Search everywhere" (plocate). A search runs in the
//! window's active pane, which shows the hits in its search-results mode under
//! a strip that says what was looked for (`.fm-searchbar`, "Back to the folder").

use std::path::{Path, PathBuf};

use ewe::iced::window;
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{
    Segment, button, column, container, divider, ellipsis, icon_button, row, segmented, switch,
    text_field, tooltip,
};

use super::Msg;
use crate::app::{Files, Message};
use crate::model::pane::search::{DAYS, KindFilter, Query, SizeFilter, days_label_id};
use crate::model::pane::{Pane, PaneId};
use crate::style;

/// One window's search bar.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bar {
    pub query: Query,
    pub everywhere: bool,
}

/// The field's id (focused when the bar opens: `autofocus`).
pub fn field_id(win: window::Id) -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::from(format!("look-search-{win:?}"))
}

/// `titleFor`: what a folder is called in words (its place, Home, a name).
pub fn title_for(files: &Files, path: &Path) -> String {
    if path == files.home {
        return tr!("files-home");
    }
    if path == Path::new("/") {
        return tr!("files-file-system");
    }
    files
        .places
        .iter()
        .find(|p| Path::new(&p.path) == path)
        .map(|p| p.label.clone())
        .unwrap_or_else(|| crate::model::format::base_name(path))
}

/// The bar, when it is open in `win`.
pub fn view<'a>(files: &'a Files, win: window::Id) -> Option<Element<'a, Message>> {
    let bar = files.look.bars.get(&win)?;
    let t = ewe::theme::tokens();
    let s = &t.size;
    let m = |msg: Msg| Message::Look(msg);
    // `where={baseName(activePath()) || activePath()}`
    let path: PathBuf = files
        .active_pane_of(win)
        .and_then(|p| files.panes.get(&p))
        .map(|p| p.path.clone())
        .unwrap_or_default();
    let place = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.to_string_lossy().into_owned());
    let placeholder = if bar.everywhere {
        tr!("files-search-everywhere")
    } else {
        tr!("files-search-in", place = place)
    };
    let mut field = text_field(placeholder, bar.query.text.clone())
        .icon("search")
        .id(field_id(win))
        .on_input(move |v| m(Msg::SearchInput(win, v)))
        .on_submit(m(Msg::SearchSubmit(win)))
        .on_escape(m(Msg::SearchClose(win)))
        .width(Length::Fill);
    if !bar.query.text.is_empty() {
        field = field.on_clear(m(Msg::SearchInput(win, String::new())));
    }
    let first = row![
        field,
        button(tr!("files-search"))
            .primary()
            .on_press(m(Msg::SearchSubmit(win))),
        icon_button("x", tr!("files-search-close")).on_press(m(Msg::SearchClose(win))),
    ]
    .spacing(s.space_s)
    .align_y(Alignment::Center);

    let kinds = segmented(
        KindFilter::ALL.map(|k| Segment::new(k, tr!(k.label_id()))),
        bar.query.kind,
    )
    .size(ControlSize::Sm)
    .on_change(move |k| m(Msg::SearchKind(win, k)));
    let days = segmented(
        DAYS.map(|d| Segment::new(d, tr!(days_label_id(d)))),
        bar.query.days,
    )
    .size(ControlSize::Sm)
    .on_change(move |d| m(Msg::SearchDays(win, d)));
    let sizes = segmented(
        SizeFilter::ALL.map(|z| Segment::new(z, tr!(z.label_id()))),
        bar.query.size,
    )
    .size(ControlSize::Sm)
    .on_change(move |z| m(Msg::SearchSize(win, z)));
    let hidden = switch(bar.query.hidden)
        .label(tr!("files-search-hidden"))
        .on_toggle(move |on| m(Msg::SearchHidden(win, on)));
    let plocate = files.look.plocate.unwrap_or(false);
    let everywhere = tooltip(
        switch(bar.everywhere)
            .label(tr!("files-search-everywhere"))
            .on_toggle_maybe(plocate.then_some(move |on| m(Msg::SearchEverywhere(win, on)))),
        if plocate {
            tr!("files-plocate-yes")
        } else {
            tr!("files-plocate-no")
        },
    );
    // `.fm-search-row.filters { flex-wrap: wrap }`
    let filters = ewe::iced::widget::row![kinds, days, sizes, hidden, everywhere]
        .spacing(s.space_s)
        .align_y(Alignment::Center)
        .wrap()
        .vertical_spacing(s.space_xs);
    let body = column![first, filters].spacing(s.space_s);
    Some(
        column![
            crate::view::raised(container(body).padding(Padding {
                top: s.space_s,
                bottom: s.space_s,
                left: s.space_md,
                right: s.space_md,
            }))
            .width(Length::Fill),
            divider().full(),
        ]
        .into(),
    )
}

/// The strip over a pane's search results: what was looked for, where, and
/// "Back to the folder".
pub fn strip<'a>(files: &'a Files, pane: &'a Pane) -> Option<Element<'a, Message>> {
    let run = pane.searching()?;
    let t = ewe::theme::tokens();
    let s = &t.size;
    let mut words = if run.everywhere {
        tr!("files-search-everywhere-label")
    } else {
        tr!("files-search-in-root", place = title_for(files, &run.root))
    };
    words.push_str(&format!(": “{}”", run.query.text.trim()));
    if run.query.kind != KindFilter::Any {
        words.push_str(&format!(" · {}", run.query.kind.value()));
    }
    if run.query.days > 0 {
        words.push_str(&format!(
            " · {}",
            tr!("files-search-last-days", days = run.query.days)
        ));
    }
    let glyph: Element<'a, Message> = if run.done {
        icon("search").size(IconSize::Sm).into()
    } else {
        ewe::widget::spinner().size(IconSize::Sm).into()
    };
    Some(
        container(
            row![
                glyph,
                ellipsis(words).size(s.font_s).width(Length::Fill),
                ewe::iced::widget::button(
                    container(ewe::widget::text(tr!("files-back-to-folder")).size(s.font_s))
                        .center_y(Length::Fill)
                )
                .class(style::strip_button())
                .height(s.control_sm)
                .padding(Padding {
                    left: s.space_s,
                    right: s.space_s,
                    ..Padding::ZERO
                })
                .on_press(Message::Look(Msg::BackToFolder(pane.id))),
            ]
            .spacing(s.space_s)
            .align_y(Alignment::Center),
        )
        .padding(Padding {
            top: s.space_xs,
            bottom: s.space_xs,
            left: s.space_md,
            right: s.space_md,
        })
        .class(style::search_strip())
        .width(Length::Fill)
        .into(),
    )
}

/// Start the search the bar describes in `win`'s active pane (`run()`).
pub fn run(files: &mut Files, win: window::Id) -> ewe::iced::Task<Message> {
    let Some(bar) = files.look.bars.get(&win).cloned() else {
        return ewe::iced::Task::none();
    };
    if bar.query.is_empty() {
        return ewe::iced::Task::none();
    }
    let Some(pane_id) = files.active_pane_of(win) else {
        return ewe::iced::Task::none();
    };
    start(files, pane_id, bar.query, bar.everywhere)
}

/// Show a search of `query` in `pane_id` (the walk, or plocate for everywhere).
pub fn start(
    files: &mut Files,
    pane_id: PaneId,
    query: Query,
    everywhere: bool,
) -> ewe::iced::Task<Message> {
    let home = files.home.clone();
    let Some(pane) = files.panes.get_mut(&pane_id) else {
        return ewe::iced::Task::none();
    };
    let text = query.text.trim().to_string();
    let seq = pane.start_search(query, everywhere, &home);
    files.retitle();
    if !everywhere {
        return ewe::iced::Task::none();
    }
    ewe::desktop::blocking(move || {
        ewe_files_core::search::everywhere(&text, 500).map(|hits| {
            hits.into_iter()
                .map(crate::model::Row::from_entry)
                .collect::<Vec<_>>()
        })
    })
    .map(move |r| Message::Look(Msg::Found(pane_id, seq, r)))
}
