//! Markdown, plain text and code (`TextView.tsx`): the first 2 MB in whatever
//! encoding it was written (the core's `text`: a BOM, UTF-8, UTF-16, else
//! chardetng with a hint from the name or the locale), syntax colours from
//! `ewe_look::highlight` (highlight.js' classes in Ewe tokens), Source /
//! Preview for Markdown, wrapped or scrolling long lines, text size steps, an
//! Encoding menu that corrects a wrong guess and is remembered per file.

use std::ops::Range;
use std::path::{Path, PathBuf};

use ewe::iced::keyboard::key::Named;
use ewe::iced::widget::{rich_text, scrollable::RelativeOffset, span};
use ewe::iced::{Font, Task};
use ewe::prelude::*;
use ewe::widget::{
    MenuAt, Segment, button, column, container, empty_state, icon_button, menu, menu_at, menu_item,
    scrollable, segmented, space, text,
};
use ewe_look::code::{Doc, code_view};
use ewe_look::highlight::{self, Lang, Tone};
use ewe_viewer_core::flags;
use ewe_viewer_core::kinds::DocKind;
use ewe_viewer_core::memory::Position;

use super::{Press, format, toolbar};
use crate::app::{Ctx, Out};

/// `MAX_BYTES`: the first 2 MB of a big file.
const MAX_BYTES: usize = 2 * 1024 * 1024;
const FONT_STEPS: [u32; 8] = [11, 12, 13, 14, 16, 18, 20, 24];
/// Wrapped text is laid out line by line; longer files scroll their lines instead.
const WRAP_LINES: usize = 4000;
/// `@container app (width < 300px)`: the size steps and the name leave the bar.
const NARROW_BELOW: f32 = 300.0; // ewe-lint: allow

/// The Encoding menu (`TEXT_ENCODINGS`): a WHATWG name and its words.
pub const ENCODINGS: [(&str, &str); 19] = [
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

fn same(a: &str, b: &str) -> bool {
    let n = |s: &str| {
        let l = s.to_ascii_lowercase();
        if l == "gb18030" { "gbk".to_string() } else { l }
    };
    n(a) == n(b)
}

/// "windows-1251" → "Cyrillic (Windows-1251)".
pub fn encoding_label(name: &str) -> String {
    ENCODINGS
        .iter()
        .find(|(n, _)| same(n, name))
        .map_or(name.to_string(), |(_, l)| l.to_string())
}

/// The bar's short form: "Windows-1251", "UTF-8", "Shift_JIS".
pub fn encoding_short(name: &str) -> String {
    let label = encoding_label(name);
    match (label.rfind('('), label.ends_with(')')) {
        (Some(i), true) => label[i + 1..label.len() - 1].to_string(),
        _ => name.to_string(),
    }
}

/// A read file.
#[derive(Debug, Clone)]
pub struct Read {
    pub doc: std::sync::Arc<Doc>,
    pub encoding: String,
    pub confident: bool,
    pub size: u64,
    /// The text itself, for Markdown (parsed on the UI thread: the parsed items are not `Send`).
    pub source: Option<std::sync::Arc<String>>,
}

#[derive(Debug)]
pub struct TextView {
    pub path: PathBuf,
    pub markdown: bool,
    pub lang: Option<Lang>,
    pub source: bool,
    pub wrap: bool,
    pub font: u32,
    /// The encoding chosen; `None` = detect. `--encoding=` is not remembered.
    pub chosen: Option<String>,
    pub read: Option<Result<Read, String>>,
    pub items: Option<Vec<ewe::widget::markdown::Item>>,
    pub encoding_menu: bool,
    menu_once: bool,
    seq: u64,
    key: usize,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Loaded(u64, Box<Result<Read, String>>),
    Mode(bool),
    Wrap,
    Font(i32),
    FontReset,
    EncodingMenu(bool),
    Encoding(Option<String>),
    Link(String),
    Scrolled(f32),
}

fn scroll_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("viewer-text")
}

fn encoding_id() -> ewe::iced::widget::Id {
    ewe::iced::widget::Id::new("viewer-encoding")
}

impl TextView {
    pub fn new(path: PathBuf, flags: Vec<String>, ctx: &Ctx) -> (TextView, Task<Msg>) {
        let markdown = DocKind::of(&path) == DocKind::Markdown;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        // `--encoding=windows-1251` reads the files of that command line so (not saved)
        let chosen = match flags::value(&flags, "encoding").filter(|v| !v.is_empty()) {
            Some("auto") => None,
            Some(e) => Some(e.to_string()),
            None => ctx
                .memory
                .position(&path)
                .and_then(|p| p.encoding.clone())
                .filter(|e| e != "auto"),
        };
        let mut v = TextView {
            lang: Lang::for_name(&name),
            markdown,
            source: flags::has(&flags, "source") || ctx.settings.md_mode == "source",
            wrap: ctx.settings.text_wrap,
            font: ctx.settings.text_font,
            chosen,
            read: None,
            items: None,
            encoding_menu: false,
            menu_once: flags::has(&flags, "encoding-menu"),
            seq: 0,
            key: 0,
            path,
        };
        let t = v.load();
        (v, t)
    }

    fn load(&mut self) -> Task<Msg> {
        self.seq += 1;
        let seq = self.seq;
        let (path, chosen, lang, md) = (
            self.path.clone(),
            self.chosen.clone(),
            self.lang,
            self.markdown,
        );
        ewe::desktop::blocking(move || read(&path, chosen.as_deref(), lang, md))
            .map(move |r| Msg::Loaded(seq, Box::new(r)))
    }

    pub fn update(&mut self, msg: Msg, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        let save = |ctx: &Ctx, out: &mut Vec<Out>, f: &dyn Fn(&mut crate::settings::Settings)| {
            let mut s = ctx.settings.clone();
            f(&mut s);
            out.push(Out::Settings(s));
        };
        match msg {
            Msg::Loaded(seq, r) if seq == self.seq => {
                let first = self.read.is_none();
                self.items = match &*r {
                    Ok(Read {
                        source: Some(text), ..
                    }) => Some(ewe::widget::markdown::parse(text).collect()),
                    _ => None,
                };
                self.read = Some(*r);
                self.key += 1;
                if first && matches!(self.read, Some(Ok(_))) {
                    ewe_app_core::trace::mark("ready");
                    let mime = if self.markdown {
                        "text/markdown"
                    } else {
                        "text/plain"
                    };
                    out.push(Out::Recent(self.path.clone(), Some(mime.into())));
                    if self.menu_once {
                        self.menu_once = false;
                        self.encoding_menu = true;
                    }
                    if let Some(frac) = ctx.memory.position(&self.path).and_then(|p| p.scroll) {
                        return ewe::iced::widget::operation::snap_to(
                            scroll_id(),
                            RelativeOffset {
                                x: None,
                                y: Some(frac as f32),
                            },
                        );
                    }
                }
                Task::none()
            }
            Msg::Loaded(..) => Task::none(),
            Msg::Mode(source) => {
                self.source = source;
                save(ctx, out, &|s| {
                    s.md_mode = if source {
                        "source".into()
                    } else {
                        "preview".into()
                    }
                });
                Task::none()
            }
            Msg::Wrap => {
                self.wrap = !self.wrap;
                let w = self.wrap;
                save(ctx, out, &|s| s.text_wrap = w);
                Task::none()
            }
            Msg::Font(d) => {
                let i = FONT_STEPS.iter().position(|f| *f == self.font).unwrap_or(2) as i32;
                self.font = FONT_STEPS[(i + d).clamp(0, FONT_STEPS.len() as i32 - 1) as usize];
                self.key += 1;
                let f = self.font;
                save(ctx, out, &|s| s.text_font = f);
                Task::none()
            }
            Msg::FontReset => {
                self.font = 13;
                self.key += 1;
                save(ctx, out, &|s| s.text_font = 13);
                Task::none()
            }
            Msg::EncodingMenu(on) => {
                self.encoding_menu = on;
                Task::none()
            }
            Msg::Encoding(e) => {
                self.encoding_menu = false;
                self.chosen = e.clone();
                // "auto", not absent: the memory merges, an absent field keeps the old one
                out.push(Out::Remember(
                    self.path.clone(),
                    Position {
                        encoding: Some(e.unwrap_or_else(|| "auto".into())),
                        ..Default::default()
                    },
                ));
                self.load()
            }
            Msg::Link(href) => {
                if ewe_viewer_core::files::is_external(&href) {
                    return ewe::desktop::blocking(move || {
                        ewe_viewer_core::files::open_external(&href)
                    })
                    .map(|_| Msg::Scrolled(-1.0));
                }
                if !href.starts_with('#') && !href.contains("://") {
                    let file = href.split('#').next().unwrap_or(&href);
                    let file = percent_decode(file);
                    let dir = self.path.parent().unwrap_or(Path::new("/"));
                    out.push(Out::Open(resolve(dir, &file)));
                }
                Task::none()
            }
            Msg::Scrolled(frac) => {
                if frac >= 0.0 {
                    out.push(Out::Remember(
                        self.path.clone(),
                        Position {
                            scroll: Some(frac as f64),
                            ..Default::default()
                        },
                    ));
                }
                Task::none()
            }
        }
    }

    pub fn key(&mut self, p: &Press, ctx: &Ctx, out: &mut Vec<Out>) -> Option<Task<Msg>> {
        if self.encoding_menu {
            return None;
        }
        let msg = if p.ctrl() {
            match () {
                _ if p.is('=') || p.is('+') => Msg::Font(1),
                _ if p.is('-') => Msg::Font(-1),
                _ if p.is('0') => Msg::FontReset,
                _ => return None,
            }
        } else if p.captured {
            return None;
        } else if self.markdown && p.named(Named::Tab) && !p.mods.shift() {
            Msg::Mode(!self.source)
        } else if !self.markdown && p.is('w') {
            Msg::Wrap
        } else if p.named(Named::Home) || p.named(Named::End) {
            let y = if p.named(Named::Home) { 0.0 } else { 1.0 };
            return Some(ewe::iced::widget::operation::snap_to(
                scroll_id(),
                RelativeOffset {
                    x: None,
                    y: Some(y),
                },
            ));
        } else if p.is('j') || p.is('k') {
            let dy = (if p.is('j') { 3.0 } else { -3.0 }) * self.font as f32;
            return Some(ewe::iced::widget::operation::scroll_by(
                scroll_id(),
                ewe::iced::widget::scrollable::AbsoluteOffset { x: 0.0, y: dy },
            ));
        } else {
            return None;
        };
        Some(self.update(msg, ctx, out))
    }

    pub fn view(&self, ctx: Ctx) -> Element<'_, Msg> {
        let t = ewe::theme::tokens();
        let s = &t.size;
        let narrow = ctx.size.width < NARROW_BELOW;
        let name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let read = self.read.as_ref().and_then(|r| r.as_ref().ok());
        let mut meta = read.map(|r| format::bytes(r.size)).unwrap_or_default();
        if !self.markdown
            && let Some(l) = self.lang
        {
            meta.push_str(&format!(" · {}", lang_name(l)));
        }
        let mut bar = toolbar::tools();
        if !narrow {
            bar = bar.push(toolbar::title(&name, Some(meta), Length::FillPortion(2)));
        }
        bar = bar.push(space().width(Length::FillPortion(3)));
        if self.markdown {
            bar = bar.push(
                segmented(
                    [Segment::new(false, "Preview"), Segment::new(true, "Source")],
                    self.source,
                )
                .size(ControlSize::Sm)
                .on_change(Msg::Mode),
            );
        }
        if !self.markdown || self.source {
            bar = bar.push(
                icon_button(
                    "text-wrap",
                    if self.wrap {
                        "Long lines: wrapped (W)"
                    } else {
                        "Long lines: scroll (W)"
                    },
                )
                .selected(self.wrap)
                .on_press(Msg::Wrap),
            );
        }
        if let Some(r) = read {
            bar = bar.push(
                container(
                    button(encoding_short(&r.encoding))
                        .ghost()
                        .size(ControlSize::Sm)
                        .icon("languages")
                        .on_press(Msg::EncodingMenu(true)),
                )
                .id(encoding_id()),
            );
        }
        if !narrow {
            bar = bar
                .push(icon_button("zoom-out", "Smaller text (Ctrl+−)").on_press(Msg::Font(-1)))
                .push(icon_button("zoom-in", "Larger text (Ctrl++)").on_press(Msg::Font(1)));
        }
        let bar = toolbar::bar(bar.width(Length::Fill));

        let body: Element<'_, Msg> = match &self.read {
            None => container(text("Loading…").class(ewe::theme::Text::Muted))
                .center(Length::Fill)
                .into(),
            Some(Err(_)) => container(empty_state(
                "circle-alert",
                format!("Could not read {name}"),
            ))
            .center(Length::Fill)
            .into(),
            Some(Ok(r)) => {
                let content: Element<'_, Msg> = match (&self.items, self.source) {
                    (Some(items), false) => {
                        let side = s
                            .space_md
                            .max((ctx.size.width - 80.0 * 0.55 * (self.font as f32 + 2.0)) / 2.0);
                        scrollable(
                            container(ewe_look::md::view(items, |uri| Msg::Link(uri.to_string())))
                                .padding(Padding {
                                    top: s.space_lg,
                                    bottom: s.space_lg,
                                    left: side,
                                    right: side,
                                }),
                        )
                        .id(scroll_id())
                        .on_scroll(|v| Msg::Scrolled(v.relative_offset().y))
                        .height(Length::Fill)
                        .into()
                    }
                    _ if self.wrap && r.doc.lines.len() <= WRAP_LINES => {
                        wrapped(&r.doc, self.lang.is_some(), self.font as f32)
                    }
                    _ => code_view(&r.doc, self.key, self.lang.is_some())
                        .size(self.font as f32)
                        .into(),
                };
                let mut c = column![content];
                if r.size as usize > MAX_BYTES {
                    c = c.push(ewe::widget::divider()).push(
                        container(
                            text(format!(
                                "Showing the first 2 MB of {}.",
                                format::bytes(r.size)
                            ))
                            .size(s.font_xs)
                            .class(ewe::theme::Text::Muted),
                        )
                        .padding(Padding {
                            top: s.space_xs,
                            bottom: s.space_xs,
                            left: s.space_md,
                            right: s.space_md,
                        }),
                    );
                }
                c.into()
            }
        };
        let page = container(column![bar, container(body).height(Length::Fill)])
            .class(crate::style::raised())
            .width(Length::Fill)
            .height(Length::Fill);
        menu_at(
            page,
            self.encoding_menu
                .then(|| (MenuAt::Widget(encoding_id()), self.encoding_menu_items())),
        )
        .on_close(Msg::EncodingMenu(false))
        .into()
    }

    fn encoding_menu_items(&self) -> ewe::widget::Menu<'_, Msg> {
        let auto = self.chosen.is_none();
        let detected = self
            .read
            .as_ref()
            .and_then(|r| r.as_ref().ok())
            .map(|r| r.encoding.clone());
        let mut item = menu_item("Automatic")
            .checked(auto)
            .on_press(Msg::Encoding(None));
        if auto && let Some(d) = detected {
            item = item.note(encoding_short(&d));
        }
        ENCODINGS
            .iter()
            .fold(menu().item(item).divider(), |m, (n, label)| {
                m.item(
                    menu_item(*label)
                        .checked(!auto && self.chosen.as_deref().is_some_and(|c| same(c, n)))
                        .on_press(Msg::Encoding(Some(n.to_string()))),
                )
            })
    }
}

/// Long lines wrapped (`.tv-code--wrap`): no gutter (a number would name the
/// wrong line), each line in its colours.
fn wrapped(doc: &Doc, colored: bool, px: f32) -> Element<'_, Msg> {
    let s = &ewe::theme::tokens().size;
    let theme = ewe::theme::current();
    let c = &theme.tokens().color;
    let tone = |t: Tone| {
        ewe::theme::color(match t {
            Tone::Keyword => c.accent_text,
            Tone::String | Tone::Addition => c.success,
            Tone::Number => c.warning,
            Tone::Title => c.info,
            Tone::Type => c.ewellow_300,
            Tone::Comment => c.text_muted,
            Tone::Deletion => c.danger,
        })
    };
    let mut col = column![].spacing(0);
    for (i, range) in doc.lines.iter().enumerate() {
        let line = &doc.text[range.clone()];
        let spans: Vec<(Range<usize>, Tone)> = if colored {
            doc.spans.get(i).cloned().unwrap_or_default()
        } else {
            Vec::new()
        };
        let mut parts: Vec<ewe::iced::widget::text::Span<'_, ()>> = Vec::new();
        let mut at = 0;
        for (r, t) in spans {
            let (a, b) = (r.start.min(line.len()), r.end.min(line.len()));
            if a > at {
                parts.push(span(line[at..a].to_string()));
            }
            if b > a {
                let mut sp = span(line[a..b].to_string()).color(tone(t));
                if t == Tone::Comment {
                    sp = sp.font(Font {
                        style: ewe::iced::font::Style::Italic,
                        ..ewe::font::MONO
                    });
                }
                parts.push(sp);
            }
            at = at.max(b);
        }
        if at < line.len() || parts.is_empty() {
            parts.push(span(line[at.min(line.len())..].to_string()));
        }
        col = col.push(
            rich_text(parts)
                .font(ewe::font::MONO)
                .size(px)
                .line_height(ewe::iced::widget::text::LineHeight::Relative(1.55))
                .wrapping(ewe::iced::widget::text::Wrapping::WordOrGlyph)
                .width(Length::Fill),
        );
    }
    scrollable(container(col).padding(Padding {
        top: s.space_md,
        bottom: s.space_md,
        left: s.space_md,
        right: s.space_s,
    }))
    .id(scroll_id())
    .on_scroll(|v| Msg::Scrolled(v.relative_offset().y))
    .height(Length::Fill)
    .into()
}

/// highlight.js' names for the languages (the meta line says "rust", "python").
fn lang_name(l: Lang) -> &'static str {
    use Lang::*;
    match l {
        Bash => "bash",
        C => "c",
        Cpp => "cpp",
        Css => "css",
        Scss => "scss",
        Diff => "diff",
        Go => "go",
        Ini => "ini",
        Java => "java",
        JavaScript => "javascript",
        Json => "json",
        Kotlin => "kotlin",
        Lua => "lua",
        Markdown => "markdown",
        Php => "php",
        Python => "python",
        Ruby => "ruby",
        Rust => "rust",
        Sql => "sql",
        Swift => "swift",
        TypeScript => "typescript",
        Xml => "xml",
        Yaml => "yaml",
    }
}

/// Read and colour a file (on a worker).
fn read(
    path: &Path,
    chosen: Option<&str>,
    lang: Option<Lang>,
    markdown: bool,
) -> Result<Read, String> {
    use std::io::Read as _;
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    let mut bytes = Vec::with_capacity((size as usize).min(MAX_BYTES));
    std::fs::File::open(path)
        .map_err(|e| e.to_string())?
        .take(MAX_BYTES as u64)
        .read_to_end(&mut bytes)
        .map_err(|e| e.to_string())?;
    let complete = (bytes.len() as u64) >= size;
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let hint = ewe_app_core::text::language_in_name(&name).or_else(ewe_app_core::text::locale_hint);
    let decoded = ewe_app_core::text::decode_with(&bytes, chosen, hint.as_deref(), complete);
    let spans = match lang {
        Some(l) if decoded.text.chars().count() <= highlight::MAX_CHARS => {
            highlight::highlight(&decoded.text, l)
        }
        _ => Vec::new(),
    };
    let md = markdown.then(|| std::sync::Arc::new(decoded.text.clone()));
    Ok(Read {
        doc: std::sync::Arc::new(Doc::new(&decoded.text, spans)),
        encoding: decoded.encoding,
        confident: decoded.confident,
        size,
        source: md,
    })
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%'
            && i + 2 < b.len()
            && let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16)
        {
            out.push(v);
            i += 3;
            continue;
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// `resolvePath`: a relative link from the file's folder.
pub fn resolve(dir: &Path, relative: &str) -> PathBuf {
    let mut parts: Vec<String> = dir
        .to_string_lossy()
        .split('/')
        .map(str::to_string)
        .collect();
    for part in relative.split('/') {
        match part {
            ".." => {
                if parts.len() > 1 {
                    parts.pop();
                }
            }
            "." | "" => {}
            p => parts.push(p.to_string()),
        }
    }
    let joined = parts.join("/");
    PathBuf::from(if joined.is_empty() {
        "/".to_string()
    } else {
        joined
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodings_and_paths() {
        assert_eq!(encoding_short("windows-1251"), "Windows-1251");
        assert_eq!(encoding_short("UTF-8"), "UTF-8");
        assert_eq!(encoding_short("gb18030"), "GBK");
        assert_eq!(encoding_short("x-mac"), "x-mac");
        assert_eq!(
            resolve(Path::new("/a/b"), "../c/My Notes.md"),
            PathBuf::from("/a/c/My Notes.md")
        );
        assert_eq!(percent_decode("My%20Notes.md"), "My Notes.md");
    }
}
