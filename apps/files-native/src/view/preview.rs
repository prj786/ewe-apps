//! The preview pane (F9, `preview.tsx`): the selected file at a glance — the
//! stage (its picture, a video's frame or a song's cover, a PDF's first page on
//! paper, the first lines of a text file, an app's icon, or the kind's glyph),
//! its name, Type / Version / Size / Modified, and Open. "Nothing selected" when
//! not exactly one row is. In a compact window it floats over the pane with a
//! close button. The stage's content is made on a worker ([`super::look::peek`]).

use ewe::iced::widget::{stack, svg};
use ewe::iced::{ContentFit, window};
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{button, column, container, empty_state, icon_button, row, scrollable, text};

use super::Layout;
use super::look::peek::{self, AppIcon, Stage};
use crate::app::{Files, Message, Win, WinMsg, preview_row};
use crate::model::format::{format_bytes, format_date_time};
use crate::model::{FileKind, Row};
use crate::style;

/// `.fm-preview-stage { min-height: 160px }`, `.fm-preview-img { max-height: 320px }`.
const STAGE_MIN: f32 = 160.0; // ewe-lint: allow
const IMG_MAX: f32 = 320.0; // ewe-lint: allow
/// `pdfThumb(url, 512)`: the first page's long side as the old pane drew it.
const PAPER: f32 = 512.0; // ewe-lint: allow

/// The width of one line of `words` in the sans face at `size`.
fn measure(words: &str, size: f32) -> f32 {
    use ewe::iced::advanced::text::{self as core_text, Paragraph as _};
    type P = <ewe::Renderer as core_text::Renderer>::Paragraph;
    P::with_text(core_text::Text {
        content: words,
        bounds: Size::INFINITE,
        size: ewe::iced::Pixels(size),
        line_height: core_text::LineHeight::default(),
        font: ewe::font::SANS,
        align_x: core_text::Alignment::Left,
        align_y: ewe::iced::alignment::Vertical::Top,
        shaping: core_text::Shaping::Advanced,
        wrapping: core_text::Wrapping::None,
    })
    .min_width()
}

/// A size that fits `natural` into `bounds`, never larger than it is.
fn fit(natural: (f32, f32), bounds: Size) -> Size {
    let k = (bounds.width / natural.0.max(1.0))
        .min(bounds.height / natural.1.max(1.0))
        .min(1.0);
    Size::new(
        (natural.0 * k).floor().max(1.0),
        (natural.1 * k).floor().max(1.0),
    )
}

/// The stage (`.fm-preview-stage`): `surface-sunken`, `primary` corners.
fn stage<'a>(files: &'a Files, r: &Row, width: f32, max_h: f32) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let img_box = Size::new(width, IMG_MAX.min(max_h));
    // the content's height, for `min-height: 160px` (iced has no min-height)
    let mut content_h = s.icon_3xl + 2.0 * s.space_lg;
    let glyph = || -> Element<'a, Message> {
        container(
            icon(r.icon())
                .px(s.icon_3xl)
                .class(style::kind_tone(r.kind, r.is_executable())),
        )
        .padding(s.space_lg)
        .into()
    };
    let content: Element<'a, Message> = match files.look.peeks.get(r) {
        None => {
            peek::want(r);
            glyph()
        }
        Some(p) => match &p.stage {
            Stage::Glyph => glyph(),
            Stage::Picture(h, w, ht) => {
                let size = fit((*w as f32, *ht as f32), img_box);
                content_h = size.height;
                ewe::iced::widget::image(h.clone())
                    .width(size.width)
                    .height(size.height)
                    .content_fit(ContentFit::Contain)
                    .filter_method(ewe::iced::widget::image::FilterMethod::Linear)
                    .into()
            }
            Stage::Svg(h) => {
                content_h = img_box.height;
                svg(h.clone())
                    .width(Length::Shrink)
                    .height(Length::Shrink)
                    .content_fit(ContentFit::ScaleDown)
                    .into()
            }
            Stage::Paper(h, w, ht) => {
                let k = PAPER / (*w).max(*ht).max(1) as f32;
                let size = fit((*w as f32 * k, *ht as f32 * k), img_box);
                content_h = size.height;
                container(
                    ewe::iced::widget::image(h.clone())
                        .width(size.width)
                        .height(size.height)
                        .content_fit(ContentFit::Contain)
                        .filter_method(ewe::iced::widget::image::FilterMethod::Linear),
                )
                .class(style::paper())
                .into()
            }
            Stage::AppIcon(icon) => {
                let side = 2.0 * s.icon_3xl;
                content_h = side + 2.0 * s.space_lg;
                let i: Element<'a, Message> = match icon {
                    AppIcon::Raster(h) => ewe::iced::widget::image(h.clone())
                        .width(side)
                        .height(side)
                        .content_fit(ContentFit::Contain)
                        .into(),
                    AppIcon::Svg(h) => svg(h.clone()).width(side).height(side).into(),
                };
                container(i).padding(s.space_lg).into()
            }
            // `.fm-preview-text`: mono xs, line-height-s, text-secondary, `pre`
            Stage::Text(head) => {
                let lines = head.split('\n').count() as f32;
                content_h = (lines * s.line_s + 2.0 * s.space_s).min(IMG_MAX.min(max_h));
                container(
                    text(head.clone())
                        .font(ewe::font::MONO)
                        .size(s.font_xs)
                        .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                            s.line_s.into(),
                        ))
                        .wrapping(ewe::iced::widget::text::Wrapping::None)
                        .class(ewe::theme::Text::Secondary),
                )
                .padding(s.space_s)
                .width(Length::Fill)
                .max_height(IMG_MAX.min(max_h))
                .clip(true)
                .into()
            }
        },
    };
    container(content)
        .center_x(Length::Fill)
        .center_y(content_h.clamp(STAGE_MIN, max_h.max(STAGE_MIN)))
        .class(ewe::theme::Container::Sunken)
        .clip(true)
        .into()
}

/// `dl.props-grid.compact`: muted names in a column as wide as the widest, the
/// values beside them (they wrap), `font-size-xs`.
fn details<'a>(files: &'a Files, r: &Row) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let mut pairs: Vec<(String, String)> = Vec::new();
    let kind = if r.kind == FileKind::App {
        tr!(FileKind::App.label_id())
    } else {
        files
            .look
            .peeks
            .get(r)
            .and_then(|p| p.mime.clone())
            .unwrap_or_else(|| tr!(r.kind.label_id()))
    };
    pairs.push((tr!("files-type"), kind));
    if let Some(v) = r
        .app
        .as_ref()
        .map(|a| a.version.clone())
        .filter(|v| !v.is_empty())
    {
        pairs.push((tr!("files-detail-version"), v));
    }
    if !r.dir {
        pairs.push((tr!("files-col-size"), format_bytes(r.size)));
    }
    let date = if r.mtime == 0 {
        "—".to_string()
    } else {
        format_date_time(r.mtime)
    };
    pairs.push((tr!("files-col-modified"), date));
    // `max-content`: the widest name sets the column
    let names_w = pairs
        .iter()
        .map(|(k, _)| measure(k, s.font_xs))
        .fold(0.0, f32::max)
        .ceil();
    // the page's line height (`.props-grid` only made the letters smaller)
    let line = ewe::iced::widget::text::LineHeight::Absolute(s.line_md.into());
    let mut col = column![].spacing(s.space_xs);
    for (k, v) in pairs {
        col = col.push(
            row![
                text(k)
                    .size(s.font_xs)
                    .line_height(line)
                    .class(ewe::theme::Text::Muted)
                    .width(names_w),
                text(v)
                    .size(s.font_xs)
                    .line_height(line)
                    .wrapping(ewe::iced::widget::text::Wrapping::WordOrGlyph)
                    .width(Length::Fill),
            ]
            .spacing(s.space_md),
        );
    }
    col.into()
}

pub fn view<'a>(
    files: &'a Files,
    id: window::Id,
    win: &'a Win,
    layout: &Layout,
    overlay: bool,
) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let width = if overlay {
        s.panel_sm.min(layout.size.width - s.space_xl)
    } else {
        layout.preview_width
    };
    let inner_w = (width - 2.0 * s.space_md).max(1.0);
    // `.fm-preview-stage { max-height: 50% }` of the pane
    let max_h = ((layout.size.height - s.bar_height) / 2.0).max(STAGE_MIN);
    let mut col = column![].spacing(s.space_s).width(Length::Fill);
    match preview_row(files, win) {
        None => {
            col = col.push(
                empty_state("eye", tr!("files-nothing-selected"))
                    .description(tr!("files-nothing-selected-hint"))
                    .compact(),
            );
        }
        Some(r) => {
            col = col.push(stage(files, &r, inner_w, max_h));
            col = col.push(
                text(r.display.clone())
                    .size(s.font_md)
                    .font(ewe::font::sans(ewe::iced::font::Weight::Medium))
                    .wrapping(ewe::iced::widget::text::Wrapping::WordOrGlyph),
            );
            col = col.push(details(files, &r));
            if !r.dir {
                col = col.push(
                    button(tr!("files-open"))
                        .icon("external-link")
                        .size(ControlSize::Sm)
                        .width(Length::Fill)
                        .on_press(Message::OpenFile(r.path.clone())),
                );
            }
        }
    }
    let body = scrollable(container(col).padding(s.space_md).width(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill);
    if overlay {
        // `.fm-preview-close`: in the card's top corner, over the stage
        let close = container(
            // `.fm-preview-close`: on `surface-overlay` over the stage
            container(
                icon_button("x", tr!("files-close-preview"))
                    .size(ControlSize::Sm)
                    .on_press(Message::Win(id, WinMsg::CloseOverlays)),
            )
            .class(ewe::theme::Container::fill_rounded(
                t.color.surface_overlay,
                t.shape.secondary,
            )),
        )
        .padding(s.space_md + s.space_xs)
        .align_x(Alignment::End)
        .width(Length::Fill);
        container(stack![body, close])
            .width(width)
            .height(Length::Fill)
            .class(style::floating_flat())
            .into()
    } else {
        super::raised(container(body).width(width).height(Length::Fill))
            .height(Length::Fill)
            .into()
    }
}
