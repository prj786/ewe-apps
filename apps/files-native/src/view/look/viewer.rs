//! Quick look (`viewer.tsx`, `textview.tsx`, `pdfview.tsx`): the file over the
//! window, ← → through the folder's viewable files. The header names the file
//! ("2 of 4 · 66 B") beside Open with the default app and Close (Esc); the stage
//! shows a picture (fit, a click for 100 %), a video or an audio file with its
//! controls, text and code with line numbers and colours, Markdown as a preview
//! (or its source), or a PDF's pages, each drawn as it comes near.
//!
//! Everything slow happens elsewhere: pictures decode on a worker
//! ([`crate::services::picture`]), text is read and coloured on a worker, PDF
//! pages are drawn on the PDF thread ([`crate::services::pdf`]), video frames
//! come from GStreamer ([`crate::services::media`]). Each load carries the
//! viewer's `seq`; an answer for a file the viewer has moved on from is dropped.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use ewe::iced::keyboard::{Key, Modifiers, key::Named};
use ewe::iced::widget::{mouse_area, opaque, scrollable, stack, svg};
use ewe::iced::{ContentFit, Task, window};
use ewe::prelude::*;
use ewe::tr;
use ewe::widget::{Handle, button, column, container, ellipsis, row, slider, space, spinner, text};

use super::code::{Doc, code_view};
use super::highlight::{Lang, highlight};
use super::{Msg, Shared, keys};
use crate::app::{Files, Message};
use crate::model::format::format_bytes;
use crate::model::{FileKind, PaneId, Row};
use crate::services::media::{self, Frame, Session};
use crate::services::pdf::{self, Page, PdfInfo};
use crate::services::picture::Picture;
use crate::style;
use crate::view::Layout;

/// The text read for a look (`MAX_BYTES` in textview.tsx).
pub const MAX_TEXT: u64 = 2 * 1024 * 1024;
/// Pages a look shows at most (`Math.min(d.numPages, 60)`).
pub const MAX_PAGES: usize = 60;
/// `Math.min(900, el.clientWidth - 48)`: the page width.
const PAGE_MAX: f32 = 900.0; // ewe-lint: allow
const PAGE_INSET: f32 = 48.0; // ewe-lint: allow
/// `rootMargin: '800px 0px'`: pages this near the view are drawn.
const NEAR: f32 = 800.0; // ewe-lint: allow
/// Drawn pages kept beyond those in view (a bounded cache).
const PAGES_KEPT: usize = 8;
/// `.tv { width: min(1100px, 100%) }`.
const SHEET_MAX: f32 = 1100.0; // ewe-lint: allow
/// `.mv-audio { width: min(480px, 100%) }`, `.mv-audio-art` 160px.
const AUDIO_WIDTH: f32 = 480.0; // ewe-lint: allow
const ART: f32 = 160.0; // ewe-lint: allow
/// The media controls stay this long after a start before they hide while
/// the pointer is away (WebKit's controls did the same).
pub const CONTROLS_REST: Duration = Duration::from_secs(3);
/// The skip buttons' step.
pub const SKIP: Duration = Duration::from_secs(15);

/// The kinds quick look shows (`VIEWABLE_KINDS`).
pub fn viewable(kind: FileKind) -> bool {
    matches!(
        kind,
        FileKind::Image
            | FileKind::Video
            | FileKind::Audio
            | FileKind::Text
            | FileKind::Code
            | FileKind::Pdf
    )
}

/// A text file read for a look.
#[derive(Debug)]
pub struct TextFile {
    pub doc: Doc,
    /// The WHATWG name of the encoding it was read as.
    pub encoding: String,
    pub truncated: bool,
    /// A Markdown file (Preview / Source).
    pub is_markdown: bool,
    /// Its items, parsed on the worker with the rest (up to 2 MB of Markdown
    /// is not parsed on the UI thread). iced's items are `Send` but not `Sync`:
    /// the mutex lets them ride the message, and the viewer takes them out
    /// once it lands.
    pub markdown: std::sync::Mutex<Option<Vec<ewe::widget::markdown::Item>>>,
    pub colored: bool,
}

impl TextFile {
    /// The parsed Markdown, taken out (once; `None` after, and for other text).
    pub fn take_markdown(&self) -> Option<Vec<ewe::widget::markdown::Item>> {
        self.markdown.lock().ok().and_then(|mut m| m.take())
    }
}

/// A PDF being looked at.
#[derive(Debug)]
pub struct PdfLook {
    pub info: PdfInfo,
    /// The page width (logical) and in device pixels.
    pub width: f32,
    pub px: u32,
    pub pages: HashMap<usize, Page>,
    pub pending: HashSet<usize>,
    pub offset: f32,
    pub viewport: f32,
}

/// A video or audio file being played.
#[derive(Debug, Default)]
pub struct MediaLook {
    pub video: bool,
    pub session: Option<Shared<Session>>,
    pub frame: Option<Frame>,
    pub duration: Option<Duration>,
    pub position: Duration,
    pub playing: bool,
    pub ended: bool,
    pub volume: f32,
    pub muted: bool,
    /// Where the seek bar is held, while it is.
    pub seeking: Option<f32>,
    pub hovered: bool,
    /// Just started: the controls show for [`CONTROLS_REST`].
    pub fresh: bool,
    pub cover: Option<Handle>,
}

/// What the stage holds.
#[derive(Debug)]
pub enum Content {
    Loading,
    /// A picture: `files.look.pictures` has it under `(path, max)`.
    Picture {
        max: u32,
    },
    Text(Shared<TextFile>),
    Pdf(PdfLook),
    Media(MediaLook),
    /// "Could not read …" (text) / "Could not open …" (PDF).
    Unreadable,
    /// "This file cannot be shown here."
    Failed,
}

/// One window's quick look.
#[derive(Debug)]
pub struct Viewer {
    pub pane: PaneId,
    pub items: Vec<Row>,
    pub index: usize,
    /// A picture at 100 % (`actual`).
    pub actual: bool,
    pub content: Content,
    pub seq: u64,
    /// Markdown: the source instead of the preview.
    pub md_source: bool,
    /// Markdown, parsed (the Preview).
    pub markdown: Option<Vec<ewe::widget::markdown::Item>>,
    /// The window's scale factor (device pixels per logical pixel).
    pub scale: f32,
    /// The `look-ready` trace mark was taken for this file.
    pub marked: bool,
}

impl Viewer {
    /// `EWE_APPS_TRACE`: the file is on the stage (first picture, text, page or
    /// frame) — `scripts/perf.sh` with `PERF_MARK=look-ready`.
    pub fn ready(&mut self) {
        if !self.marked {
            self.marked = true;
            ewe_app_core::trace::mark("look-ready");
        }
    }
}

impl Viewer {
    pub fn row(&self) -> Option<&Row> {
        self.items.get(self.index)
    }
}

/// The stage's box for a window: the picture stage and the document stage.
pub struct Stage {
    pub media: Size,
    pub doc: Size,
}

pub fn stage(files: &Files, win: window::Id) -> Stage {
    let s = &ewe::theme::tokens().size;
    let size = files
        .win(win)
        .map(|w| Layout::of(files, w).size)
        .unwrap_or(crate::app::WINDOW);
    let top = s.control_xl + s.space_md;
    let h = (size.height - top - s.space_md).max(1.0);
    Stage {
        media: Size::new(
            (size.width - 2.0 * (s.control_2xl + s.space_md)).max(1.0),
            h,
        ),
        doc: Size::new((size.width - 2.0 * s.space_md).max(1.0), h),
    }
}

/// The long side a picture is decoded at for this window (fit view).
fn picture_max(files: &Files, win: window::Id, scale: f32) -> u32 {
    let st = stage(files, win).media;
    // rounded up to 256 so a small resize does not decode again
    let px = (st.width.max(st.height) * scale.max(1.0)).ceil() as u32;
    px.div_ceil(256) * 256
}

// ---------------------------------------------------------------------------
// Opening, stepping, loading
// ---------------------------------------------------------------------------

/// Quick look at `pane`'s selected file (`quickLook`): its folder's viewable
/// files to step through; a file quick look cannot show opens in its app.
pub fn open(files: &mut Files, win: window::Id, pane: PaneId) -> Task<Message> {
    let Some(p) = files.panes.get(&pane) else {
        return Task::none();
    };
    let Some(target) = p.selected().first().map(|r| (*r).clone()) else {
        return Task::none();
    };
    // an installed app's folder is the app, not a folder to open elsewhere
    if target.dir || target.app.as_ref().is_some_and(|a| a.bundle) {
        return Task::none();
    }
    let items: Vec<Row> = p
        .rows
        .iter()
        .filter(|r| viewable(r.kind))
        .cloned()
        .collect();
    let Some(index) = items.iter().position(|r| r.path == target.path) else {
        return Task::done(Message::OpenFile(target.path));
    };
    files.look.seq += 1;
    let scale = files.look.scale.get(&win).copied().unwrap_or(1.0);
    files.look.viewers.insert(
        win,
        Viewer {
            pane,
            items,
            index,
            actual: false,
            content: Content::Loading,
            seq: files.look.seq,
            md_source: false,
            markdown: None,
            scale,
            marked: false,
        },
    );
    ewe_app_core::trace::mark("look");
    Task::batch([
        load(files, win),
        window::scale_factor(win).map(move |f| Message::Look(Msg::ScaleFactor(win, f))),
    ])
}

/// Close the look and give the pane back the keyboard.
pub fn close(files: &mut Files, win: window::Id) -> Task<Message> {
    let Some(v) = files.look.viewers.remove(&win) else {
        return Task::none();
    };
    files.look.pictures.clear();
    // the PDF worker lets the look's documents go: an open file on a drive is
    // what makes its eject say "busy"
    pdf::release(None);
    match files.panes.get(&v.pane) {
        Some(p) => ewe::focus::to(p.list_id()),
        None => Task::none(),
    }
}

/// Move to item `index` (wrapping), select it in the pane, and load it.
pub fn go_to(files: &mut Files, win: window::Id, index: usize) -> Task<Message> {
    let Some(v) = files.look.viewers.get_mut(&win) else {
        return Task::none();
    };
    if v.items.is_empty() || index == v.index {
        return Task::none();
    }
    v.index = index % v.items.len();
    v.actual = false;
    v.md_source = false;
    v.markdown = None;
    v.marked = false;
    v.content = Content::Loading;
    files.look.seq += 1;
    v.seq = files.look.seq;
    let path = v.items[v.index].path.clone();
    let pane = v.pane;
    let select = files
        .panes
        .get_mut(&pane)
        .map_or(Task::none(), |p| p.select_paths(&[path]));
    Task::batch([select, load(files, win)])
}

/// One step forward or back (`step(delta)`: nothing with one file).
pub fn step(files: &mut Files, win: window::Id, delta: i64) -> Task<Message> {
    let Some(v) = files.look.viewers.get(&win) else {
        return Task::none();
    };
    let n = v.items.len() as i64;
    if n < 2 {
        return Task::none();
    }
    let i = (v.index as i64 + delta).rem_euclid(n) as usize;
    go_to(files, win, i)
}

/// Start loading what the current item needs.
pub fn load(files: &mut Files, win: window::Id) -> Task<Message> {
    let max = files
        .look
        .viewers
        .get(&win)
        .map(|v| picture_max(files, win, v.scale))
        .unwrap_or(2048);
    let st = stage(files, win);
    let Some(v) = files.look.viewers.get_mut(&win) else {
        return Task::none();
    };
    let Some(row) = v.items.get(v.index).cloned() else {
        return Task::none();
    };
    let seq = v.seq;
    let path = row.path.clone();
    match row.kind {
        FileKind::Image => {
            v.content = Content::Picture { max };
            let mut tasks = vec![files.look.pictures.want(&path, Some(max))];
            // the neighbours decode too: ← → shows them at once (`preload`)
            let n = v.items.len();
            if n > 1 {
                for d in [1, n - 1] {
                    let next = &v.items[(v.index + d) % n];
                    if next.kind == FileKind::Image {
                        tasks.push(files.look.pictures.want(&next.path, Some(max)));
                    }
                }
            }
            Task::batch(tasks).map(|d| Message::Look(Msg::Picture(Shared::new(d))))
        }
        FileKind::Text | FileKind::Code => ewe::desktop::blocking(move || read_text(&path))
            .map(move |r| Message::Look(Msg::Text(win, seq, r.map(Shared::new)))),
        FileKind::Pdf => pdf::open(path).map(move |r| Message::Look(Msg::PdfOpened(win, seq, r))),
        FileKind::Video | FileKind::Audio => {
            let video = row.kind == FileKind::Video;
            v.content = Content::Media(MediaLook {
                video,
                volume: 1.0,
                fresh: true,
                ..MediaLook::default()
            });
            let scale = v.scale.max(1.0);
            let (w, h) = (
                (st.media.width * scale).round() as u32,
                (st.media.height * scale).round() as u32,
            );
            let mut tasks = vec![
                media::start(path.clone(), w, h, video)
                    .map(move |r| Message::Look(Msg::MediaStarted(win, seq, r.map(Shared)))),
                Task::future(async move {
                    tokio::time::sleep(CONTROLS_REST).await;
                    Message::Look(Msg::ControlsRest(win, seq))
                }),
            ];
            if !video {
                tasks.push(
                    ewe::desktop::blocking(move || cover_of(&path))
                        .map(move |c| Message::Look(Msg::Cover(win, seq, c))),
                );
            }
            Task::batch(tasks)
        }
        _ => {
            v.content = Content::Failed;
            Task::none()
        }
    }
}

/// An audio file's cover, decoded small (the 160px art box).
fn cover_of(path: &std::path::Path) -> Option<Handle> {
    let cover = ewe_app_core::cover::find(path)?;
    let img = image::load_from_memory(&cover.bytes).ok()?;
    let img = img.thumbnail(512, 512).into_rgba8();
    let (w, h) = img.dimensions();
    Some(Handle::from_rgba(w, h, img.into_raw()))
}

/// Read (the first 2 MB of) a text file in its encoding, colour it, and parse
/// Markdown (on a worker).
pub fn read_text(path: &std::path::Path) -> Result<TextFile, String> {
    use std::io::Read;
    let meta = std::fs::metadata(path).map_err(|e| e.to_string())?;
    if !meta.is_file() {
        return Err("not a file".into());
    }
    let mut bytes = Vec::with_capacity(meta.len().min(MAX_TEXT) as usize);
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(MAX_TEXT)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let truncated = meta.len() > MAX_TEXT;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let hint = ewe_app_core::text::language_in_name(&name).or_else(ewe_app_core::text::locale_hint);
    let decoded = ewe_app_core::text::decode_with(&bytes, None, hint.as_deref(), !truncated);
    let lang = Lang::for_name(&name);
    let spans = lang
        .map(|l| highlight(&decoded.text, l))
        .unwrap_or_default();
    let colored = !spans.is_empty();
    let is_markdown = matches!(lang, Some(Lang::Markdown));
    let markdown = is_markdown.then(|| ewe::widget::markdown::parse(&decoded.text).collect());
    Ok(TextFile {
        doc: Doc::new(&decoded.text, spans),
        encoding: decoded.encoding,
        truncated,
        is_markdown,
        markdown: std::sync::Mutex::new(markdown),
        colored,
    })
}

// ---------------------------------------------------------------------------
// PDF pages: which are near, and drawing them
// ---------------------------------------------------------------------------

impl PdfLook {
    fn page_height(&self) -> f32 {
        self.width * self.info.ratio()
    }

    /// The pages within [`NEAR`] of the view.
    fn near(&self) -> std::ops::Range<usize> {
        let s = &ewe::theme::tokens().size;
        let stride = self.page_height() + s.space_md;
        let n = self.info.pages.min(MAX_PAGES);
        if stride <= 0.0 || n == 0 {
            return 0..0;
        }
        let top = (self.offset - NEAR - s.space_md).max(0.0);
        let bottom = self.offset + self.viewport + NEAR;
        let first = (top / stride).floor() as usize;
        let last = ((bottom / stride).ceil() as usize).min(n);
        first.min(last)..last
    }

    /// Ask for the near pages not drawn yet; let far ones go.
    pub fn want(&mut self, path: &std::path::Path, win: window::Id, seq: u64) -> Task<Message> {
        let near = self.near();
        if self.pages.len() > PAGES_KEPT {
            self.pages
                .retain(|i, _| *i + PAGES_KEPT / 2 >= near.start && *i < near.end + PAGES_KEPT / 2);
        }
        let mut tasks = Vec::new();
        for i in near {
            if self.pages.contains_key(&i) || !self.pending.insert(i) {
                continue;
            }
            tasks.push(
                pdf::render(path.to_path_buf(), i, self.px)
                    .map(move |r| Message::Look(Msg::PdfPage(win, seq, i, r.map(Shared::new)))),
            );
        }
        Task::batch(tasks)
    }
}

/// The PDF's page width for this window (`Math.min(900, clientWidth - 48)`).
pub fn pdf_width(files: &Files, win: window::Id) -> f32 {
    (stage(files, win).doc.width - PAGE_INSET).clamp(1.0, PAGE_MAX)
}

pub fn pdf_scroll_id(win: window::Id) -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::from(format!("look-pdf-{win:?}"))
}

// ---------------------------------------------------------------------------
// The view
// ---------------------------------------------------------------------------

/// The key a code view tells documents apart by.
fn doc_key(t: &Shared<TextFile>) -> usize {
    std::sync::Arc::as_ptr(&t.0) as usize
}

fn vbutton<'a>(name: &'a str, label: String, msg: Message) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    ewe::widget::tooltip(
        ewe::iced::widget::button(container(icon(name).size(IconSize::Md)).center(s.control_md))
            .class(style::viewer_button())
            .padding(0)
            .on_press(msg),
        label,
    )
    .into()
}

/// Esc / Space close, → ↓ next, ← ↑ back, Home / End the ends.
fn key_message(win: window::Id, key: &Key, _mods: Modifiers) -> Option<Message> {
    let m = match key {
        Key::Named(Named::Escape | Named::Space) => Msg::Close(win),
        Key::Character(c) if c.as_str() == " " => Msg::Close(win),
        Key::Named(Named::ArrowRight | Named::ArrowDown) => Msg::Step(win, 1),
        Key::Named(Named::ArrowLeft | Named::ArrowUp) => Msg::Step(win, -1),
        Key::Named(Named::Home) => Msg::First(win),
        Key::Named(Named::End) => Msg::Last(win),
        _ => return None,
    };
    Some(Message::Look(m))
}

pub fn view<'a>(files: &'a Files, win: window::Id) -> Option<Element<'a, Message>> {
    let v = files.look.viewers.get(&win)?;
    let row = v.row()?;
    let t = ewe::theme::tokens();
    let s = &t.size;
    let c = &t.color;
    let count = v.items.len();
    let meta = if count > 1 {
        tr!(
            "files-look-meta",
            index = v.index + 1,
            count = count,
            size = format_bytes(row.size)
        )
    } else {
        format_bytes(row.size)
    };
    let title = column![
        ellipsis(row.display.clone())
            .style(Type::Body)
            .font(ewe::font::sans(ewe::iced::font::Weight::Medium))
            .class(ewe::theme::Text::Role(c.neutral_50)),
        text(meta)
            .size(s.font_xs)
            .line_height(ewe::iced::widget::text::LineHeight::Absolute(
                s.line_xs.into()
            ))
            .class(ewe::theme::Text::Role(c.neutral_400)),
    ]
    .width(Length::Fill);
    let header = container(
        row![
            title,
            vbutton(
                "external-link",
                tr!("files-open-default"),
                Message::Look(Msg::External(win))
            ),
            vbutton("x", tr!("files-close-esc"), Message::Look(Msg::Close(win))),
        ]
        .spacing(s.space_xs)
        .align_y(Alignment::Center),
    )
    .height(s.control_xl + s.space_md)
    .padding(Padding {
        left: s.space_md,
        right: s.space_md,
        ..Padding::ZERO
    })
    .align_y(Alignment::Center)
    .width(Length::Fill);

    let doc = matches!(
        v.content,
        Content::Pdf(_) | Content::Text(_) | Content::Unreadable
    ) || (matches!(v.content, Content::Loading)
        && matches!(row.kind, FileKind::Pdf | FileKind::Text | FileKind::Code));
    let content = stage_content(files, win, v, row);
    let pad = if doc {
        Padding {
            top: 0.0,
            bottom: s.space_md,
            left: s.space_md,
            right: s.space_md,
        }
    } else {
        Padding {
            top: 0.0,
            bottom: s.space_md,
            left: s.control_2xl + s.space_md,
            right: s.control_2xl + s.space_md,
        }
    };
    // a click on the stage beside the content closes (`e.target === e.currentTarget`)
    let stage_box = mouse_area(
        container(opaque(content))
            .padding(pad)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .align_y(if doc {
                Alignment::Start
            } else {
                Alignment::Center
            }),
    )
    .on_press(Message::Look(Msg::Close(win)));
    let body = column![header, stage_box]
        .width(Length::Fill)
        .height(Length::Fill);
    let mut layers = stack![body].width(Length::Fill).height(Length::Fill);
    if count > 1 {
        let nav = |name: &'a str, label: String, delta: i64| -> Element<'a, Message> {
            ewe::widget::tooltip(
                ewe::iced::widget::button(
                    container(icon(name).size(IconSize::Xl)).center(s.control_2xl),
                )
                .class(style::viewer_nav())
                .padding(0)
                .on_press(Message::Look(Msg::Step(win, delta))),
                label,
            )
            .into()
        };
        layers = layers.push(
            container(
                row![
                    nav("chevron-left", tr!("files-previous"), -1),
                    space().width(Length::Fill),
                    nav("chevron-right", tr!("files-next"), 1),
                ]
                .align_y(Alignment::Center),
            )
            .padding(Padding {
                left: s.space_md,
                right: s.space_md,
                ..Padding::ZERO
            })
            .center_y(Length::Fill)
            .width(Length::Fill),
        );
    }
    let overlay = container(layers)
        .class(style::viewer_backdrop())
        .width(Length::Fill)
        .height(Length::Fill);
    Some(keys::catch(opaque(overlay), move |k, m| key_message(win, k, m)).into())
}

/// `.mv-failed`: an alert glyph, "This file cannot be shown here." and the button.
fn failed<'a>(win: window::Id) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let c = &t.color;
    column![
        icon("circle-alert")
            .px(s.icon_2xl)
            .class(ewe::theme::Text::Role(c.neutral_300)),
        text(tr!("files-cannot-show")).class(ewe::theme::Text::Role(c.neutral_300)),
        button(tr!("files-open-default"))
            .size(ControlSize::Sm)
            .on_press(Message::Look(Msg::External(win))),
    ]
    .spacing(s.space_s)
    .align_x(Alignment::Center)
    .into()
}

/// `.tv-message`: centred muted words (with a glyph for an error).
fn message<'a>(words: String, alert: bool) -> Element<'a, Message> {
    let s = &ewe::theme::tokens().size;
    let mut r = row![].spacing(s.space_s).align_y(Alignment::Center);
    if alert {
        r = r.push(icon("circle-alert").size(IconSize::Xl));
    }
    r = r.push(text(words));
    container(r)
        .center(Length::Fill)
        .class(ewe::theme::Container::custom(|th: &ewe::Theme| {
            ewe::iced::widget::container::Style {
                text_color: Some(ewe::theme::color(th.tokens().color.text_muted)),
                ..Default::default()
            }
        }))
        .into()
}

/// A logical size that fits `natural` into `bounds`, never larger than it is.
fn fit(natural: (f32, f32), bounds: Size) -> Size {
    let k = (bounds.width / natural.0)
        .min(bounds.height / natural.1)
        .min(1.0);
    Size::new(
        (natural.0 * k).floor().max(1.0),
        (natural.1 * k).floor().max(1.0),
    )
}

fn stage_content<'a>(
    files: &'a Files,
    win: window::Id,
    v: &'a Viewer,
    row: &'a Row,
) -> Element<'a, Message> {
    let st = stage(files, win);
    let s = &ewe::theme::tokens().size;
    match &v.content {
        Content::Loading => match row.kind {
            FileKind::Pdf | FileKind::Text | FileKind::Code => {
                sheet(message(tr!("files-loading"), false), None)
            }
            _ => space().into(),
        },
        Content::Failed => failed(win),
        Content::Unreadable => {
            let words = if row.kind == FileKind::Pdf {
                tr!("files-could-not-open", name = row.name.clone())
            } else {
                tr!("files-could-not-read", name = row.name.clone())
            };
            sheet(message(words, true), None)
        }
        Content::Picture { max } => picture(files, win, v, row, *max, st.media),
        Content::Text(t) => text_sheet(win, v, row, t),
        Content::Pdf(p) => pdf_view(win, p),
        Content::Media(m) => media_view(win, m, row, st.media, v.scale, s.space_md),
    }
}

fn picture<'a>(
    files: &'a Files,
    win: window::Id,
    v: &Viewer,
    row: &Row,
    max: u32,
    bounds: Size,
) -> Element<'a, Message> {
    let full = files.look.pictures.get(&row.path, None);
    let fitted = files.look.pictures.get(&row.path, Some(max));
    let shown = if v.actual {
        full.or(fitted)
    } else {
        fitted.or(full)
    };
    let Some(result) = shown else {
        return space().into();
    };
    let pic = match result {
        Ok(p) => p,
        Err(_) => return failed(win),
    };
    let toggle = Message::Look(Msg::ToggleActual(win));
    match pic {
        Picture::Svg(path) => {
            let handle = svg::Handle::from_path(path);
            mouse_area(
                container(
                    svg(handle)
                        .content_fit(ContentFit::ScaleDown)
                        .width(Length::Shrink)
                        .height(Length::Shrink),
                )
                .class(style::picture_frame()),
            )
            .on_press(toggle)
            .into()
        }
        Picture::Raster {
            handle, natural, ..
        } => {
            let natural = (natural.0 as f32, natural.1 as f32);
            let r = ewe::theme::tokens().shape.secondary;
            if v.actual {
                let img = ewe::iced::widget::image(handle.clone())
                    .width(natural.0)
                    .height(natural.1)
                    .filter_method(ewe::iced::widget::image::FilterMethod::Linear)
                    .border_radius(r);
                let inner = mouse_area(container(img).center(Length::Shrink))
                    .on_press(toggle)
                    .interaction(ewe::iced::mouse::Interaction::ZoomOut);
                scrollable(
                    container(inner)
                        .center_x(Length::Shrink)
                        .center_y(Length::Shrink),
                )
                .direction(scrollable::Direction::Both {
                    vertical: scrollable::Scrollbar::default(),
                    horizontal: scrollable::Scrollbar::default(),
                })
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            } else {
                let box_ = fit(natural, bounds);
                let img = ewe::iced::widget::image(handle.clone())
                    .width(box_.width)
                    .height(box_.height)
                    .content_fit(ContentFit::Fill)
                    .filter_method(ewe::iced::widget::image::FilterMethod::Linear)
                    .border_radius(r);
                mouse_area(container(img).class(style::picture_frame()))
                    .on_press(toggle)
                    .interaction(ewe::iced::mouse::Interaction::ZoomIn)
                    .into()
            }
        }
    }
}

/// `.tv`: the sheet, at most 1100px wide, the stage's height; an optional note
/// line under it.
fn sheet<'a>(content: Element<'a, Message>, note: Option<String>) -> Element<'a, Message> {
    let t = ewe::theme::tokens();
    let s = &t.size;
    let mut col = column![container(content).width(Length::Fill).height(Length::Fill)]
        .width(Length::Fill)
        .height(Length::Fill);
    if let Some(n) = note {
        col = col.push(ewe::widget::divider().full());
        col = col.push(
            container(text(n).size(s.font_xs))
                .padding(Padding {
                    top: s.space_xs,
                    bottom: s.space_xs,
                    left: s.space_md,
                    right: s.space_md,
                })
                .class(style::sheet_note())
                .width(Length::Fill),
        );
    }
    container(col)
        .class(style::sheet())
        .clip(true)
        .max_width(SHEET_MAX)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// Words for an encoding (`encodingLabel`).
pub fn encoding_label(name: &str) -> String {
    const NAMES: &[(&str, &str)] = &[
        ("UTF-8", "Unicode (UTF-8)"),
        ("UTF-16LE", "Unicode (UTF-16)"),
        ("UTF-16BE", "Unicode (UTF-16 big-endian)"),
        ("windows-1252", "Western European (Windows-1252)"),
        ("windows-1250", "Central European (Windows-1250)"),
        ("windows-1251", "Cyrillic (Windows-1251)"),
        ("KOI8-R", "Cyrillic (KOI8-R)"),
        ("windows-1253", "Greek (Windows-1253)"),
        ("windows-1254", "Turkish (Windows-1254)"),
        ("windows-1255", "Hebrew (Windows-1255)"),
        ("windows-1256", "Arabic (Windows-1256)"),
        ("windows-1257", "Baltic (Windows-1257)"),
        ("windows-1258", "Vietnamese (Windows-1258)"),
        ("windows-874", "Thai (Windows-874)"),
        ("GBK", "Chinese Simplified (GBK)"),
        ("Big5", "Chinese Traditional (Big5)"),
        ("Shift_JIS", "Japanese (Shift_JIS)"),
        ("EUC-JP", "Japanese (EUC-JP)"),
        ("EUC-KR", "Korean (EUC-KR)"),
    ];
    let norm = |s: &str| {
        let l = s.to_ascii_lowercase();
        if l == "gb18030" { "gbk".to_string() } else { l }
    };
    NAMES
        .iter()
        .find(|(n, _)| norm(n) == norm(name))
        .map_or_else(|| name.to_string(), |(_, l)| (*l).to_string())
}

fn text_sheet<'a>(
    win: window::Id,
    v: &'a Viewer,
    row: &'a Row,
    t: &'a Shared<TextFile>,
) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let file = &t.0;
    let mut notes = Vec::new();
    if file.truncated {
        notes.push(tr!("files-first-2mb"));
    }
    if !file.encoding.eq_ignore_ascii_case("UTF-8") {
        notes.push(tr!(
            "files-read-as",
            encoding = encoding_label(&file.encoding)
        ));
    }
    let note = (!notes.is_empty()).then(|| notes.join(" "));
    let body: Element<'a, Message> = match &v.markdown {
        Some(items) => {
            let tabs = container(
                ewe::widget::segmented(
                    [
                        ewe::widget::Segment::new(false, tr!("files-md-preview")),
                        ewe::widget::Segment::new(true, tr!("files-md-source")),
                    ],
                    v.md_source,
                )
                .on_change(move |src| Message::Look(Msg::MarkdownSource(win, src))),
            )
            .padding(Padding {
                top: s.space_s,
                right: s.space_s,
                left: s.space_s,
                bottom: 0.0,
            })
            .align_x(Alignment::End)
            .width(Length::Fill);
            let view: Element<'a, Message> = if v.md_source {
                code_view(&file.doc, doc_key(t), file.colored).into()
            } else {
                // `.tv-markdown`: padding space-lg, clamp(space-md, 6 %, space-xl) sides
                scrollable(
                    container(super::md::view(items, |uri| {
                        Message::Look(Msg::Link(uri.to_string()))
                    }))
                    .padding(Padding {
                        top: s.space_lg,
                        bottom: s.space_lg,
                        left: s.space_xl,
                        right: s.space_xl,
                    })
                    .width(Length::Fill),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            };
            column![tabs, view]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        }
        None => code_view(&file.doc, doc_key(t), file.colored).into(),
    };
    let _ = row;
    sheet(body, note)
}

fn pdf_view<'a>(win: window::Id, p: &'a PdfLook) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let n = p.info.pages.min(MAX_PAGES);
    let placeholder_h = p.page_height();
    let mut pages = column![]
        .spacing(s.space_md)
        .align_x(Alignment::Center)
        .width(Length::Fill);
    for i in 0..n {
        let page: Element<'a, Message> = match p.pages.get(&i) {
            Some(pg) => {
                let h = p.width * pg.height as f32 / pg.width.max(1) as f32;
                container(
                    ewe::iced::widget::image(pg.handle.clone())
                        .width(p.width)
                        .height(h)
                        .content_fit(ContentFit::Fill)
                        .filter_method(ewe::iced::widget::image::FilterMethod::Linear),
                )
                .class(style::paper())
                .into()
            }
            None => container(space())
                .width(p.width)
                .height(placeholder_h)
                .class(style::paper())
                .into(),
        };
        pages = pages.push(page);
    }
    if p.info.pages > MAX_PAGES {
        pages = pages.push(
            text(tr!("files-first-pages", count = p.info.pages))
                .size(s.font_xs)
                .class(ewe::theme::Text::Muted),
        );
    }
    container(
        scrollable(container(pages).padding(s.space_md).width(Length::Fill))
            .id(pdf_scroll_id(win))
            .on_scroll(move |vp| {
                Message::Look(Msg::PdfScrolled(
                    win,
                    vp.absolute_offset().y,
                    vp.bounds().height,
                ))
            })
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .class(style::pdf_well())
    .clip(true)
    .width(Length::Fill)
    .height(Length::Fill)
    .into()
}

/// The controls under a video or an audio file: back 15 s, play/pause, on 15 s,
/// the time, the seek bar, the length, sound on/off.
fn controls<'a>(win: window::Id, m: &'a MediaLook) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    let c = &tk.color;
    let b = |name: &'a str, label: String, msg: Msg| -> Element<'a, Message> {
        ewe::widget::tooltip(
            ewe::iced::widget::button(
                container(icon(name).size(IconSize::Md)).center(s.control_md),
            )
            .class(style::viewer_button())
            .padding(0)
            .on_press(Message::Look(msg)),
            label,
        )
        .into()
    };
    let len = m.duration.unwrap_or_default().as_secs_f32();
    let at = m
        .seeking
        .unwrap_or(m.position.as_secs_f32())
        .min(len.max(0.0));
    let time = |d: f32| {
        text(media::format_time(Duration::from_secs_f32(d.max(0.0))))
            .size(s.font_xs)
            .class(ewe::theme::Text::Role(c.neutral_300))
    };
    let mut seek = slider(0.0..=len.max(0.001), at).width(Length::Fill);
    if len > 0.0 {
        seek = seek
            .on_change(move |x| Message::Look(Msg::Seek(win, x)))
            .on_release(Message::Look(Msg::SeekDone(win)));
    }
    let (play_icon, play_label) = if m.playing {
        ("pause", tr!("files-pause"))
    } else {
        ("play", tr!("files-play"))
    };
    let (sound_icon, sound_label) = if m.muted {
        ("volume-x", tr!("files-unmute"))
    } else {
        ("volume-2", tr!("files-mute"))
    };
    container(
        row![
            b("rotate-ccw", tr!("files-back-15"), Msg::Skip(win, -1)),
            b(play_icon, play_label, Msg::PlayPause(win)),
            b("rotate-cw", tr!("files-forward-15"), Msg::Skip(win, 1)),
            time(at),
            seek,
            time(len),
            b(sound_icon, sound_label, Msg::Mute(win)),
        ]
        .spacing(s.space_xs)
        .align_y(Alignment::Center),
    )
    .padding(Padding {
        left: s.space_xs,
        right: s.space_xs,
        top: s.space_xxs,
        bottom: s.space_xxs,
    })
    .class(style::media_bar(m.video))
    .width(Length::Fill)
    .into()
}

fn media_view<'a>(
    win: window::Id,
    m: &'a MediaLook,
    row: &'a Row,
    bounds: Size,
    scale: f32,
    _gap: f32,
) -> Element<'a, Message> {
    let tk = ewe::theme::tokens();
    let s = &tk.size;
    if m.video {
        let Some(frame) = &m.frame else {
            return spinner().size(IconSize::Xl).into();
        };
        let k = scale.max(1.0);
        let size = fit((frame.width as f32 / k, frame.height as f32 / k), bounds);
        let picture = ewe::iced::widget::image(frame.handle.clone())
            .width(size.width)
            .height(size.height)
            .content_fit(ContentFit::Fill)
            .filter_method(ewe::iced::widget::image::FilterMethod::Linear)
            .border_radius(tk.shape.secondary);
        let shown = !m.playing || m.hovered || m.fresh;
        let mut layers = stack![container(picture).class(style::video_frame())];
        if shown {
            layers = layers.push(
                container(controls(win, m))
                    .padding(s.space_xs + s.space_xxs)
                    .align_y(Alignment::End)
                    .width(size.width)
                    .height(size.height),
            );
        }
        mouse_area(layers)
            .on_enter(Message::Look(Msg::ControlsHover(win, true)))
            .on_exit(Message::Look(Msg::ControlsHover(win, false)))
            .on_move(move |_| Message::Look(Msg::ControlsHover(win, true)))
            .into()
    } else {
        let art: Element<'a, Message> = match &m.cover {
            Some(h) => ewe::iced::widget::image(h.clone())
                .width(ART)
                .height(ART)
                .content_fit(ContentFit::Cover)
                .border_radius(tk.shape.rounded)
                .into(),
            None => container(icon("music").px(s.icon_3xl))
                .center(ART)
                .class(style::audio_art())
                .into(),
        };
        column![
            art,
            ellipsis(row.display.clone())
                .size(s.font_lg)
                .font(ewe::font::sans(ewe::iced::font::Weight::Medium))
                .class(ewe::theme::Text::Role(tk.color.neutral_50)),
            container(controls(win, m))
                .max_width(AUDIO_WIDTH)
                .width(Length::Fill),
        ]
        .spacing(s.space_md)
        .align_x(Alignment::Center)
        .max_width(AUDIO_WIDTH)
        .into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodings_read_as_words() {
        assert_eq!(encoding_label("windows-1251"), "Cyrillic (Windows-1251)");
        assert_eq!(encoding_label("gb18030"), "Chinese Simplified (GBK)");
        assert_eq!(encoding_label("x-unknown"), "x-unknown");
    }

    #[test]
    fn pdf_pages_are_asked_for_as_they_come_near() {
        let mut p = PdfLook {
            info: PdfInfo {
                pages: 200,
                width: 612.0,
                height: 792.0,
            },
            width: 900.0,
            px: 900,
            pages: HashMap::new(),
            pending: HashSet::new(),
            offset: 0.0,
            viewport: 600.0,
        };
        let top = p.near();
        assert_eq!(top.start, 0);
        assert!(
            top.end >= 2 && top.end <= 3,
            "the first page and the next: {top:?}"
        );
        // far down: the pages around the view (800px either side), not the top
        let stride = p.page_height() + ewe::theme::tokens().size.space_md;
        p.offset = 20.0 * stride;
        let mid = p.near();
        assert!(
            mid.contains(&20) && mid.contains(&21) && !mid.contains(&0),
            "{mid:?}"
        );
        // never past the 60 pages a look shows
        p.offset = 500.0 * stride;
        assert!(p.near().end <= MAX_PAGES);
    }

    #[test]
    fn pictures_fit_and_never_grow() {
        let b = Size::new(1000.0, 600.0);
        assert_eq!(fit((320.0, 200.0), b), Size::new(320.0, 200.0));
        assert_eq!(fit((2000.0, 1000.0), b), Size::new(1000.0, 500.0));
    }

    #[test]
    fn a_text_file_in_cp1251_reads_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("note.ru.txt");
        // "Привет, мир" in Windows-1251
        let bytes: Vec<u8> = vec![
            0xCF, 0xF0, 0xE8, 0xE2, 0xE5, 0xF2, 0x2C, 0x20, 0xEC, 0xE8, 0xF0,
        ];
        std::fs::write(&p, bytes).unwrap();
        let t = read_text(&p).unwrap();
        assert_eq!(t.doc.line(0), "Привет, мир");
        assert_eq!(t.encoding, "windows-1251");
        assert!(!t.truncated);
        assert!(!t.is_markdown);
        let md = dir.path().join("README.md");
        std::fs::write(&md, "# Hi\n\ntext\n").unwrap();
        let t = read_text(&md).unwrap();
        assert!(t.is_markdown);
        assert!(t.colored);
    }

    /// Markdown is parsed on the worker that reads the file (up to 2 MB of it
    /// on the UI thread froze the window): the items come with the text, and
    /// the viewer takes them out once.
    #[test]
    fn markdown_is_parsed_with_the_read_not_when_it_lands() {
        let dir = tempfile::tempdir().unwrap();
        let md = dir.path().join("README.md");
        std::fs::write(&md, "# Hi\n\ntext\n\n- one\n- two\n").unwrap();
        let t = read_text(&md).unwrap();
        let items = t.take_markdown().expect("parsed with the read");
        assert_eq!(items.len(), 3, "{items:?}");
        assert!(t.take_markdown().is_none(), "taken once");
        let txt = dir.path().join("plain.txt");
        std::fs::write(&txt, "# not markdown\n").unwrap();
        assert!(read_text(&txt).unwrap().take_markdown().is_none());
    }
}
