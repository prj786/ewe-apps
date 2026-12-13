//! Markdown in quick look, drawn as `.tv-markdown` drew it: text at
//! `font-size-lg` with 1.65 lines, headings semibold at 1.25 (the first level at
//! `font-size-3xl` over a `border-subtle` rule), `accent-text` links, code in
//! `surface-sunken` wells, quotes behind an `accent` bar in `text-secondary`.
//! libewe's `markdown` draws the design system's page look (body size); this
//! viewer is the same iced parser and libewe's colours with the old sheet's sizes.

use ewe::iced::Pixels;
use ewe::iced::widget::markdown::{
    self, Bullet, HeadingLevel, Item, Settings, Style, Text, Uri, Viewer,
};
use ewe::iced::widget::{Column, column, container, rich_text, row, scrollable};
use ewe::prelude::*;
use ewe::theme::Theme;
use ewe::{Element, Renderer};

/// `.tv-markdown { line-height: 1.65 }`, headings 1.25.
const LINE: f32 = 1.65;
const HEADING_LINE: f32 = 1.25;
/// The browser's heading sizes in em of the sheet's text: h2 1.5, h3 1.17,
/// and a heading's top margin, 0.67em.
const H2: f32 = 1.5;
const H3: f32 = 1.17;
const HEADING_MARGIN: f32 = 0.67;
/// `ul { padding-left: 40px }` (the browser's), the bullet hanging in it.
const LIST_INDENT: f32 = 40.0; // ewe-lint: allow

struct Sheet;

fn semibold() -> ewe::iced::Font {
    ewe::font::sans(ewe::iced::font::Weight::Semibold)
}

impl<'a> Viewer<'a, Uri, Theme, Renderer> for Sheet {
    fn on_link_click(url: Uri) -> Uri {
        url
    }

    fn heading(
        &self,
        settings: Settings,
        level: &'a HeadingLevel,
        text: &'a Text,
        index: usize,
    ) -> ewe::iced::Element<'a, Uri, Theme, Renderer> {
        let t = ewe::theme::tokens();
        let s = &t.size;
        let size = match level {
            HeadingLevel::H1 => settings.h1_size,
            HeadingLevel::H2 => settings.h2_size,
            HeadingLevel::H3 => settings.h3_size,
            _ => settings.h4_size,
        };
        let style = Style {
            font: semibold(),
            ..settings.style
        };
        let words = rich_text(text.spans(style))
            .on_link_click(Self::on_link_click)
            .size(size)
            .line_height(Pixels(size.0 * HEADING_LINE));
        // the browser's 0.67em above a heading (blocks are `spacing` apart already)
        let top = if index > 0 {
            s.space_s
        } else {
            (size.0 * HEADING_MARGIN).round()
        };
        if matches!(level, HeadingLevel::H1) {
            // `.tv-markdown h1 { padding-bottom: space-s; border-bottom: … }`
            column![words, ewe::widget::divider().full()]
                .spacing(s.space_s)
                .padding(Padding {
                    top,
                    ..Padding::ZERO
                })
                .into()
        } else {
            container(words)
                .padding(Padding {
                    top,
                    ..Padding::ZERO
                })
                .into()
        }
    }

    fn paragraph(
        &self,
        settings: Settings,
        text: &Text,
    ) -> ewe::iced::Element<'a, Uri, Theme, Renderer> {
        rich_text(text.spans(settings.style))
            .on_link_click(Self::on_link_click)
            .size(settings.text_size)
            .line_height(Pixels(settings.text_size.0 * LINE))
            .into()
    }

    fn code_block(
        &self,
        settings: Settings,
        _language: Option<&'a str>,
        _code: &'a str,
        lines: &'a [Text],
    ) -> ewe::iced::Element<'a, Uri, Theme, Renderer> {
        let t = ewe::theme::tokens();
        let s = &t.size;
        let style = Style {
            font: settings.style.code_block_font,
            ..settings.style
        };
        let code = Column::with_children(lines.iter().map(|line| {
            rich_text(line.spans(style))
                .on_link_click(Self::on_link_click)
                .font(ewe::font::MONO)
                .size(settings.code_size)
                .into()
        }));
        // `.tv-markdown pre`: padding space-md, `primary` corners, sunken
        container(
            scrollable(container(code).padding(s.space_md))
                .direction(scrollable::Direction::Horizontal(
                    scrollable::Scrollbar::default(),
                ))
                .width(Length::Fill),
        )
        .width(Length::Fill)
        .class(ewe::theme::Container::custom(|th: &Theme| {
            let tk = th.tokens();
            ewe::iced::widget::container::Style {
                background: Some(ewe::theme::bg(tk.color.surface_sunken)),
                border: ewe::theme::rounded(tk.shape.primary),
                ..Default::default()
            }
        }))
        .into()
    }

    fn unordered_list(
        &self,
        settings: Settings,
        bullets: &'a [Bullet],
    ) -> ewe::iced::Element<'a, Uri, Theme, Renderer> {
        let s = &ewe::theme::tokens().size;
        // items one line after another (`li` has no margin), the bullet hanging
        // in the list's 40px indent
        Column::with_children(bullets.iter().map(|bullet| {
            let mark: ewe::iced::Element<'a, Uri, Theme, Renderer> = match bullet {
                Bullet::Point { .. } => ewe::iced::widget::text("•")
                    .size(settings.text_size)
                    .line_height(Pixels(settings.text_size.0 * LINE))
                    .into(),
                Bullet::Task { done, .. } => ewe::iced::widget::checkbox(*done)
                    .size(settings.text_size)
                    .into(),
            };
            row![
                container(mark)
                    .width(LIST_INDENT)
                    .align_x(Alignment::End)
                    .padding(Padding {
                        right: s.space_s,
                        ..Padding::ZERO
                    }),
                markdown::view_with(
                    match bullet {
                        Bullet::Point { items } | Bullet::Task { items, .. } => items.iter(),
                    },
                    Settings {
                        spacing: Pixels(0.0),
                        ..settings
                    },
                    self,
                ),
            ]
            .into()
        }))
        .into()
    }

    fn quote(
        &self,
        settings: Settings,
        contents: &'a [Item],
    ) -> ewe::iced::Element<'a, Uri, Theme, Renderer> {
        let t = ewe::theme::tokens();
        let s = &t.size;
        // `.tv-markdown blockquote`: an `accent` 2px rule, `text-secondary`
        let bar = container(
            ewe::widget::space()
                .width(t.shape.border_2)
                .height(Length::Fill),
        )
        .class(ewe::theme::Container::custom(|th: &Theme| {
            ewe::iced::widget::container::Style {
                background: Some(ewe::theme::bg(th.tokens().color.accent)),
                ..Default::default()
            }
        }))
        .height(Length::Fill);
        container(
            row![
                bar,
                column(
                    contents
                        .iter()
                        .enumerate()
                        .map(|(i, item)| markdown::item(self, settings, item, i))
                )
                .spacing(settings.spacing.0)
                .width(Length::Fill),
            ]
            .spacing(s.space_md)
            .height(Length::Shrink),
        )
        .class(ewe::theme::Container::custom(|th: &Theme| {
            ewe::iced::widget::container::Style {
                text_color: Some(ewe::theme::color(th.tokens().color.text_secondary)),
                ..Default::default()
            }
        }))
        .into()
    }

    fn rule(&self, _settings: Settings) -> ewe::iced::Element<'a, Uri, Theme, Renderer> {
        ewe::widget::divider().into()
    }
}

/// The sheet's Markdown; a link pressed gives its address to `on_link`.
pub fn view<'a, Message: 'a>(
    items: &'a [Item],
    on_link: impl Fn(Uri) -> Message + 'a,
) -> Element<'a, Message> {
    let theme = ewe::theme::current();
    let t = theme.tokens();
    let s = &t.size;
    let lg = s.font_lg;
    let mut settings = ewe::widget::markdown::settings(&theme);
    settings.text_size = Pixels(lg);
    settings.h1_size = Pixels(s.font_3xl);
    settings.h2_size = Pixels(lg * H2);
    settings.h3_size = Pixels(lg * H3);
    settings.h4_size = Pixels(lg);
    settings.h5_size = Pixels(lg);
    settings.h6_size = Pixels(lg);
    settings.code_size = Pixels(lg * 0.88);
    // a paragraph's margin was one line of the sheet's text
    settings.spacing = Pixels(lg);
    let view: Element<'a, Uri> = markdown::view_with(items.iter(), settings, &Sheet);
    view.map(on_link)
}
