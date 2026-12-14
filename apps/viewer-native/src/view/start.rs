//! The start screen (`Start.tsx`): open a file, drop one in, or pick up a
//! recent document from `recently-used.xbel`.

use std::path::PathBuf;

use ewe::iced::widget::button;
use ewe::prelude::*;
use ewe::widget::{column, container, ellipsis, empty_state, row, scrollable};
use ewe_viewer_core::kinds::DocKind;

use super::format;
use crate::app::{Message, Viewer};
use crate::style;

pub fn view(app: &Viewer) -> Element<'_, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    // `.start-hero`: the empty state, then `.empty-actions` under it (outside the
    // empty state's own padding, `space-xs` down), as Start.tsx laid them out
    let hero = container(
        column![
            empty_state("book-open", "Open a document")
                .description(
                    "PDFs, books, comics, pictures, Markdown, text, Word documents and spreadsheets \
                     open in tabs. Drop files here, or press Ctrl+O.",
                )
                .measure(s.panel_md),
            ewe::widget::button("Open…")
                .primary()
                .icon("folder-open")
                .on_press(Message::Browse),
        ]
        .spacing(s.space_xs)
        .align_x(Alignment::Center),
    )
    .padding(Padding {
        top: s.space_xl,
        right: s.space_lg,
        bottom: s.space_lg,
        left: s.space_lg,
    })
    .center_x(Length::Fill);
    let mut page = column![hero];
    if !app.recents.is_empty() {
        page = page.push(
            container(
                column![
                    styled(Type::BodyStrong, "Recent")
                        .size(s.font_s)
                        .class(ewe::theme::Text::Secondary),
                    grid(app),
                ]
                .spacing(s.space_s),
            )
            .padding(Padding {
                top: 0.0,
                right: s.space_lg,
                bottom: s.space_lg,
                left: s.space_lg,
            }),
        );
    }
    scrollable(page).height(Length::Fill).into()
}

/// `.start-grid`: `repeat(auto-fill, minmax(9 × space-md, 1fr))`, `space-s` apart.
fn grid(app: &Viewer) -> Element<'_, Message> {
    let s = &ewe::theme::tokens().size;
    let width = (app.root().width - 2.0 * s.space_lg).max(0.0);
    let min = 9.0 * s.space_md;
    let columns = (((width + s.space_s) / (min + s.space_s)).floor() as usize).max(1);
    let cell = (width - s.space_s * (columns as f32 - 1.0)) / columns as f32;
    let now = chrono::Utc::now().timestamp_millis();
    let mut rows = column![].spacing(s.space_s);
    for chunk in app.recents.chunks(columns) {
        let mut r = row![].spacing(s.space_s);
        for doc in chunk {
            r = r.push(card(
                PathBuf::from(&doc.path),
                &doc.name,
                doc.size,
                doc.opened,
                now,
                cell,
            ));
        }
        rows = rows.push(r);
    }
    rows.into()
}

fn card<'a>(
    path: PathBuf,
    name: &str,
    size: u64,
    opened: i64,
    now: i64,
    width: f32,
) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let kind = DocKind::of(&path);
    let inner_w = width - 2.0 * s.space_s;
    let thumb = container(icon(kind.icon()).size(IconSize::Xl))
        .class(style::start_thumb(false))
        .center_x(Length::Fill)
        .center_y(inner_w * 3.0 / 4.0)
        .width(Length::Fill);
    let mut meta = format!("{} · {}", kind.label(), format::bytes(size));
    if opened > 0 {
        meta.push_str(&format!(" · {}", format::time_ago(opened, now)));
    }
    let body = column![
        thumb,
        ellipsis(name.to_string())
            .style(Type::BodyStrong)
            .size(s.font_s),
        ellipsis(meta)
            .size(s.font_xs)
            .class(ewe::theme::Text::Muted),
    ]
    .spacing(s.space_xs);
    button(body)
        .class(style::start_card())
        .padding(s.space_s)
        .width(width)
        .on_press(Message::Open(vec![path], Vec::new()))
        .into()
}
