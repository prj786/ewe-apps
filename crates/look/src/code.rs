//! The text view of quick look (`.tv-code`: a line-number gutter beside the
//! source): a widget that lays out and draws only the lines in view, so a 2 MB
//! log costs what a screen of it costs. It scrolls both ways (the wheel; Shift
//! or a touchpad for sideways; the thumbs drag), keeps the gutter where it is
//! while the text moves under it (`position: sticky`), and lets the text be
//! selected with the pointer and copied with Ctrl+C (`user-select: text`).
//!
//! Every line is one paragraph, built the first time it is drawn and kept until
//! the text, the theme or the type size changes; the lines' colours are the
//! highlighter's spans ([`super::highlight`]).

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;

use ewe::iced::advanced::layout::{Layout, Limits, Node};
use ewe::iced::advanced::renderer::{self, Quad, Renderer as _};
use ewe::iced::advanced::text::{self as core_text, Paragraph as _, Renderer as _};
use ewe::iced::advanced::widget::{Tree, Widget, tree};
use ewe::iced::advanced::{Clipboard, Shell, clipboard, mouse};
use ewe::iced::keyboard::{self, Key};
use ewe::iced::{
    Background, Border, Color, Event, Font, Length, Pixels, Point, Rectangle, Size, Vector,
};
use ewe::theme::{Theme, color};
use ewe::{Element, Renderer};

use crate::highlight::Tone;

type Paragraph = <Renderer as core_text::Renderer>::Paragraph;
/// A colour taken from the theme's tokens (never written as a literal).
type Paint = Color;

/// `tab-size: 4`.
const TAB: usize = 4;
/// `.tv-gutter { min-width: 48px }`.
const GUTTER_MIN: f32 = 48.0; // ewe-lint: allow
/// A wheel notch, as iced's scrollable reads one (60px).
const NOTCH: f32 = 60.0; // ewe-lint: allow

/// Text prepared for the view (on a worker): tabs expanded, split into lines,
/// each line's coloured spans relative to its start.
#[derive(Debug, Default)]
pub struct Doc {
    pub text: String,
    pub lines: Vec<Range<usize>>,
    pub spans: Vec<Vec<(Range<usize>, Tone)>>,
    /// The longest line, in characters (the width to scroll to).
    pub widest: usize,
}

impl Doc {
    /// Expand tabs, split lines and colour them with `spans` of the original text.
    pub fn new(text: &str, spans: Vec<(Range<usize>, Tone)>) -> Doc {
        let mut out = String::with_capacity(text.len());
        let mut lines = Vec::new();
        let mut line_spans: Vec<Vec<(Range<usize>, Tone)>> = Vec::new();
        let mut widest = 0;
        let mut k = 0;
        let mut at = 0;
        for raw in text.split_inclusive('\n') {
            let body = raw.trim_end_matches(['\n', '\r']);
            let start = out.len();
            // source byte (in the line) → out byte, only needed when tabs moved things
            let tabs = body.contains('\t');
            let mut map: Vec<(usize, usize)> = Vec::new();
            let mut col = 0;
            for (i, ch) in body.char_indices() {
                if tabs {
                    map.push((i, out.len() - start));
                }
                if ch == '\t' {
                    let n = TAB - col % TAB;
                    out.extend(std::iter::repeat_n(' ', n));
                    col += n;
                } else {
                    out.push(ch);
                    col += 1;
                }
            }
            if tabs {
                map.push((body.len(), out.len() - start));
            }
            widest = widest.max(col);
            let to_out = |rel: usize| -> usize {
                if !tabs {
                    return rel;
                }
                match map.binary_search_by_key(&rel, |(s, _)| *s) {
                    Ok(i) => map[i].1,
                    Err(i) => map[i.min(map.len() - 1)].1,
                }
            };
            let end = at + body.len();
            let mut mine = Vec::new();
            // spans are in order and never overlap: walk them once over all lines
            while let Some((r, tone)) = spans.get(k) {
                if r.start >= at + raw.len() {
                    break;
                }
                let (s, e) = (r.start.max(at), r.end.min(end));
                if e > s {
                    mine.push((to_out(s - at)..to_out(e - at), *tone));
                }
                if r.end > at + raw.len() {
                    // it goes on into the next line
                    break;
                }
                k += 1;
            }
            lines.push(start..out.len());
            line_spans.push(mine);
            out.push('\n');
            at += raw.len();
        }
        if text.is_empty() || text.ends_with('\n') {
            // the old view numbered the empty line after a final newline
            lines.push(out.len()..out.len());
            line_spans.push(Vec::new());
        }
        Doc {
            text: out,
            lines,
            spans: line_spans,
            widest,
        }
    }

    pub fn line(&self, i: usize) -> &str {
        self.lines.get(i).map_or("", |r| &self.text[r.clone()])
    }
}

/// A place in the text: line and byte offset in it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default)]
struct Pos {
    line: usize,
    byte: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    Select,
    VThumb(f32),
    HThumb(f32),
}

#[derive(Default)]
struct State {
    doc: usize,
    offset: Vector,
    anchor: Option<Pos>,
    head: Option<Pos>,
    drag: Option<Drag>,
    /// Shift is held: a vertical wheel scrolls sideways.
    shift: bool,
    cache: RefCell<Cache>,
}

#[derive(Default)]
struct Cache {
    key: (u32, u32, [u32; 4]),
    advance: f32,
    lines: HashMap<usize, Paragraph>,
}

/// The view over `doc`; `colored` draws the spans' colours.
pub struct CodeView<'a> {
    doc: &'a Doc,
    key: usize,
    colored: bool,
    /// The text size (`--text-view-size`); `font-s` when not set.
    size: Option<f32>,
}

/// A code view of `doc` (`key` tells one document from the next: a new key
/// starts at the top with nothing selected).
pub fn code_view(doc: &Doc, key: usize, colored: bool) -> CodeView<'_> {
    CodeView {
        doc,
        key,
        colored,
        size: None,
    }
}

struct Metrics {
    size: f32,
    line: f32,
    pad_y: f32,
    gutter: f32,
    text_x: f32,
    pad_right: f32,
}

impl CodeView<'_> {
    /// The text at `px` (ewe Viewer's size steps), lines 1.55 apart as `.tv-code` has them.
    pub fn size(mut self, px: f32) -> Self {
        self.size = Some(px);
        self
    }

    fn metrics(&self, advance: f32) -> Metrics {
        let s = &ewe::theme::tokens().size;
        let digits = self.doc.lines.len().max(1).to_string().len() as f32;
        // `.tv-gutter`: padding space-md space-s, right space-s; min 48px
        let gutter = (digits * advance + 2.0 * s.space_s).max(GUTTER_MIN);
        Metrics {
            size: self.size.unwrap_or(s.font_s),
            line: self.size.map_or(s.line_md, |px| (px * 1.55).round()),
            pad_y: s.space_md,
            gutter,
            // `.tv-source { padding-left: space-md }`
            text_x: gutter + s.space_md,
            pad_right: s.space_s,
        }
    }

    fn content(&self, m: &Metrics, advance: f32) -> Size {
        Size::new(
            m.text_x + self.doc.widest as f32 * advance + m.pad_right,
            2.0 * m.pad_y + self.doc.lines.len() as f32 * m.line,
        )
    }

    fn max_offset(&self, m: &Metrics, advance: f32, bounds: Rectangle) -> Vector {
        let c = self.content(m, advance);
        Vector::new(
            (c.width - bounds.width).max(0.0),
            (c.height - bounds.height).max(0.0),
        )
    }

    /// The scrollbars' thumbs (vertical, horizontal), when the text overflows.
    fn bars(
        &self,
        state: &State,
        m: &Metrics,
        advance: f32,
        bounds: Rectangle,
    ) -> (Option<Rectangle>, Option<Rectangle>) {
        let s = &ewe::theme::tokens().size;
        let (thumb_w, margin, min_thumb) = (s.space_xs, s.space_xxs, s.control_lg);
        let c = self.content(m, advance);
        let max = self.max_offset(m, advance, bounds);
        let v = (max.y > 0.0).then(|| {
            let run = (bounds.height - 2.0 * margin).max(0.0);
            let h = (run * bounds.height / c.height).max(min_thumb).min(run);
            let y = bounds.y + margin + (run - h) * (state.offset.y / max.y);
            Rectangle::new(
                Point::new(bounds.x + bounds.width - margin - thumb_w, y),
                Size::new(thumb_w, h),
            )
        });
        let h = (max.x > 0.0).then(|| {
            let left = bounds.x + m.gutter + margin;
            let run = (bounds.width - m.gutter - 2.0 * margin - thumb_w).max(0.0);
            let w = (run * (bounds.width - m.gutter) / (c.width - m.gutter))
                .max(min_thumb)
                .min(run);
            let x = left + (run - w) * (state.offset.x / max.x);
            Rectangle::new(
                Point::new(x, bounds.y + bounds.height - margin - thumb_w),
                Size::new(w, thumb_w),
            )
        });
        (v, h)
    }

    /// The mono advance and a fresh cache when the look changed.
    fn prepare(&self, state: &State, theme: &Theme) -> f32 {
        let t = theme.tokens();
        let s = &t.size;
        let c = &t.color;
        let key = (
            s.font_s.to_bits(),
            s.line_md.to_bits(),
            [c.text_primary, c.accent_text, c.success, c.info].map(|r| {
                color(r)
                    .into_rgba8()
                    .iter()
                    .fold(0u32, |a, b| a << 8 | *b as u32)
            }),
        );
        let mut cache = state.cache.borrow_mut();
        if cache.key != key || cache.advance == 0.0 {
            cache.lines.clear();
            cache.key = key;
            let probe = Paragraph::with_text(core_text::Text {
                content: "0000000000",
                bounds: Size::INFINITE,
                size: Pixels(s.font_s),
                line_height: core_text::LineHeight::Absolute(Pixels(s.line_md)),
                font: ewe::font::MONO,
                align_x: core_text::Alignment::Left,
                align_y: ewe::iced::alignment::Vertical::Top,
                shaping: core_text::Shaping::Advanced,
                wrapping: core_text::Wrapping::None,
            });
            cache.advance = (probe.min_width() / 10.0).max(1.0);
        }
        cache.advance
    }

    fn tone_color(theme: &Theme, tone: Tone) -> Paint {
        let c = &theme.tokens().color;
        color(match tone {
            Tone::Keyword => c.accent_text,
            Tone::String | Tone::Addition => c.success,
            Tone::Number => c.warning,
            Tone::Title => c.info,
            Tone::Type => c.ewellow_300,
            Tone::Comment => c.text_muted,
            Tone::Deletion => c.danger,
        })
    }

    fn paragraph(&self, i: usize, theme: &Theme, m: &Metrics) -> Paragraph {
        let line = self.doc.line(i);
        let spans_src = if self.colored {
            self.doc.spans.get(i).map(Vec::as_slice).unwrap_or(&[])
        } else {
            &[]
        };
        let mut spans: Vec<core_text::Span<'_, (), Font>> = Vec::new();
        let mut at = 0;
        let italic = Font {
            style: ewe::iced::font::Style::Italic,
            ..ewe::font::MONO
        };
        for (r, tone) in spans_src {
            if r.start > at {
                spans.push(core_text::Span::new(&line[at..r.start]));
            }
            let mut sp =
                core_text::Span::new(&line[r.clone()]).color(Self::tone_color(theme, *tone));
            if *tone == Tone::Comment {
                sp = sp.font(italic);
            }
            spans.push(sp);
            at = r.end;
        }
        if at < line.len() || spans.is_empty() {
            spans.push(core_text::Span::new(&line[at..]));
        }
        Paragraph::with_spans(core_text::Text {
            content: spans.as_slice(),
            bounds: Size::INFINITE,
            size: Pixels(m.size),
            line_height: core_text::LineHeight::Absolute(Pixels(m.line)),
            font: ewe::font::MONO,
            align_x: core_text::Alignment::Left,
            align_y: ewe::iced::alignment::Vertical::Top,
            shaping: core_text::Shaping::Advanced,
            wrapping: core_text::Wrapping::None,
        })
    }

    /// The place under `p` (in widget coordinates relative to `bounds`).
    fn pos_at(&self, state: &State, m: &Metrics, bounds: Rectangle, p: Point) -> Pos {
        let y = p.y - bounds.y + state.offset.y - m.pad_y;
        let last = self.doc.lines.len().saturating_sub(1);
        let line = if y < 0.0 {
            0
        } else {
            ((y / m.line) as usize).min(last)
        };
        let x = p.x - bounds.x + state.offset.x - m.text_x;
        let text = self.doc.line(line);
        let cache = state.cache.borrow();
        let byte = match cache.lines.get(&line) {
            Some(par) if x > 0.0 => par
                .hit_test(Point::new(x, m.line / 2.0))
                .map_or(text.len(), |h| h.cursor().min(text.len())),
            _ if x <= 0.0 => 0,
            _ => {
                // not drawn yet: a mono column
                let col = (x / cache.advance.max(1.0)).round() as usize;
                text.char_indices().nth(col).map_or(text.len(), |(b, _)| b)
            }
        };
        let byte = (0..=byte)
            .rev()
            .find(|b| text.is_char_boundary(*b))
            .unwrap_or(0);
        Pos { line, byte }
    }

    fn selected_text(&self, a: Pos, b: Pos) -> String {
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        let mut out = String::new();
        for line in a.line..=b.line {
            let text = self.doc.line(line);
            let s = if line == a.line {
                a.byte.min(text.len())
            } else {
                0
            };
            let e = if line == b.line {
                b.byte.min(text.len())
            } else {
                text.len()
            };
            out.push_str(&text[s..e.max(s)]);
            if line != b.line {
                out.push('\n');
            }
        }
        out
    }
}

fn x_of(par: Option<&Paragraph>, text: &str, byte: usize, advance: f32) -> f32 {
    use unicode_segmentation::UnicodeSegmentation;
    let byte = byte.min(text.len());
    let graphemes = text[..byte].graphemes(true).count();
    match par.and_then(|p| p.grapheme_position(0, graphemes)) {
        Some(pt) if byte > 0 => pt.x,
        _ => graphemes as f32 * advance,
    }
}

impl<Message> Widget<Message, Theme, Renderer> for CodeView<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            doc: self.key,
            ..State::default()
        })
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        if state.doc != self.key {
            *state = State {
                doc: self.key,
                ..State::default()
            };
        }
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &Renderer, limits: &Limits) -> Node {
        Node::new(limits.max())
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_mut::<State>();
        let advance = {
            let c = state.cache.borrow();
            if c.advance > 0.0 {
                c.advance
            } else {
                ewe::theme::tokens().size.font_s * 0.6
            }
        };
        let m = self.metrics(advance);
        let max = self.max_offset(&m, advance, bounds);
        let clamp = |v: Vector| Vector::new(v.x.clamp(0.0, max.x), v.y.clamp(0.0, max.y));
        match event {
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if cursor.is_over(bounds) => {
                let mut d = match *delta {
                    mouse::ScrollDelta::Lines { x, y } => Vector::new(x * NOTCH, y * NOTCH),
                    mouse::ScrollDelta::Pixels { x, y } => Vector::new(x, y),
                };
                if state.shift && d.x == 0.0 {
                    d = Vector::new(d.y, 0.0);
                }
                let next = clamp(state.offset - d);
                if next != state.offset {
                    state.offset = next;
                    shell.request_redraw();
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(p) = cursor.position_over(bounds) else {
                    return;
                };
                let (v, h) = self.bars(state, &m, advance, bounds);
                if let Some(t) = v.filter(|t| p.x >= t.x - ewe::theme::tokens().size.space_xs) {
                    state.drag = Some(Drag::VThumb(if t.contains(p) {
                        p.y - t.y
                    } else {
                        t.height / 2.0
                    }));
                } else if let Some(t) =
                    h.filter(|t| p.y >= t.y - ewe::theme::tokens().size.space_xs)
                {
                    state.drag = Some(Drag::HThumb(if t.contains(p) {
                        p.x - t.x
                    } else {
                        t.width / 2.0
                    }));
                } else {
                    let at = self.pos_at(state, &m, bounds, p);
                    state.anchor = Some(at);
                    state.head = Some(at);
                    state.drag = Some(Drag::Select);
                }
                self.drag_to(state, &m, advance, bounds, p);
                shell.request_redraw();
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if state.drag.is_some() => {
                self.drag_to(state, &m, advance, bounds, *position);
                shell.request_redraw();
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.drag.is_some() =>
            {
                state.drag = None;
                if state.anchor == state.head {
                    state.anchor = None;
                    state.head = None;
                }
                shell.request_redraw();
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(mods)) => {
                state.shift = mods.shift();
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: Key::Character(c),
                modifiers,
                ..
            }) if modifiers.command() && (c.as_str() == "c" || c.as_str() == "a") => {
                if c.as_str() == "a" {
                    let last = self.doc.lines.len().saturating_sub(1);
                    state.anchor = Some(Pos::default());
                    state.head = Some(Pos {
                        line: last,
                        byte: self.doc.line(last).len(),
                    });
                    shell.request_redraw();
                    shell.capture_event();
                } else if let (Some(a), Some(b)) = (state.anchor, state.head)
                    && a != b
                {
                    clipboard.write(clipboard::Kind::Standard, self.selected_text(a, b));
                    shell.capture_event();
                }
            }
            _ => {}
        }
        let next = clamp(state.offset);
        if next != state.offset {
            state.offset = next;
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<State>();
        let advance = self.prepare(state, theme);
        let m = self.metrics(advance);
        let t = theme.tokens();
        let c = &t.color;
        let n = self.doc.lines.len();
        let first = ((state.offset.y - m.pad_y) / m.line).floor().max(0.0) as usize;
        let last = (((state.offset.y + bounds.height - m.pad_y) / m.line)
            .ceil()
            .max(0.0) as usize)
            .min(n);
        let top = bounds.y + m.pad_y - state.offset.y;
        let (sel_a, sel_b) = match (state.anchor, state.head) {
            (Some(a), Some(b)) if a != b => (Some(a.min(b)), Some(a.max(b))),
            _ => (None, None),
        };
        renderer.with_layer(bounds, |renderer| {
            {
                let mut cache = state.cache.borrow_mut();
                // lines far from view are let go (a long scroll keeps ~3 screens)
                if cache.lines.len() > 4 * (last - first + 1) + 64 {
                    cache
                        .lines
                        .retain(|i, _| *i + 64 >= first && *i <= last + 64);
                }
                for i in first..last {
                    cache
                        .lines
                        .entry(i)
                        .or_insert_with(|| self.paragraph(i, theme, &m));
                }
            }
            let cache = state.cache.borrow();
            let text_left = bounds.x + m.text_x - state.offset.x;
            let source = Rectangle::new(
                Point::new(bounds.x + m.gutter, bounds.y),
                Size::new((bounds.width - m.gutter).max(0.0), bounds.height),
            );
            renderer.with_layer(source, |renderer| {
                for i in first..last {
                    let y = top + i as f32 * m.line;
                    let par = cache.lines.get(&i);
                    if let (Some(a), Some(b)) = (sel_a, sel_b)
                        && i >= a.line
                        && i <= b.line
                    {
                        let text = self.doc.line(i);
                        let x0 = if i == a.line {
                            x_of(par, text, a.byte, advance)
                        } else {
                            0.0
                        };
                        let x1 = if i == b.line {
                            x_of(par, text, b.byte, advance)
                        } else {
                            x_of(par, text, text.len(), advance) + advance
                        };
                        renderer.fill_quad(
                            Quad {
                                bounds: Rectangle::new(
                                    Point::new(text_left + x0, y),
                                    Size::new((x1 - x0).max(0.0), m.line),
                                ),
                                border: Border::default(),
                                shadow: Default::default(),
                                snap: true,
                            },
                            Background::Color(color(c.accent_subtle)),
                        );
                    }
                    if let Some(p) = par {
                        renderer.fill_paragraph(
                            p,
                            Point::new(text_left, y),
                            color(c.text_primary),
                            source,
                        );
                    }
                }
            });
            // the gutter stays put: `surface-raised` with a `border-subtle` line
            let gutter = Rectangle::new(bounds.position(), Size::new(m.gutter, bounds.height));
            renderer.fill_quad(
                Quad {
                    bounds: gutter,
                    border: Border::default(),
                    shadow: Default::default(),
                    snap: true,
                },
                Background::Color(color(c.surface_raised)),
            );
            renderer.fill_quad(
                Quad {
                    bounds: Rectangle::new(
                        Point::new(bounds.x + m.gutter - t.shape.border_1, bounds.y),
                        Size::new(t.shape.border_1, bounds.height),
                    ),
                    border: Border::default(),
                    shadow: Default::default(),
                    snap: true,
                },
                Background::Color(color(c.border_subtle)),
            );
            let s = &t.size;
            for i in first..last {
                let y = top + i as f32 * m.line;
                renderer.fill_text(
                    core_text::Text {
                        content: (i + 1).to_string(),
                        bounds: Size::new(m.gutter - s.space_s, m.line),
                        size: Pixels(m.size),
                        line_height: core_text::LineHeight::Absolute(Pixels(m.line)),
                        font: ewe::font::MONO,
                        align_x: core_text::Alignment::Right,
                        align_y: ewe::iced::alignment::Vertical::Top,
                        shaping: core_text::Shaping::Basic,
                        wrapping: core_text::Wrapping::None,
                    },
                    Point::new(bounds.x + m.gutter - s.space_s, y),
                    color(c.text_disabled),
                    gutter,
                );
            }
            let (v, h) = self.bars(state, &m, advance, bounds);
            for thumb in [v, h].into_iter().flatten() {
                renderer.fill_quad(
                    Quad {
                        bounds: thumb,
                        border: Border {
                            radius: t.shape.full.into(),
                            ..Border::default()
                        },
                        shadow: Default::default(),
                        snap: true,
                    },
                    Background::Color(color(c.border_strong.with_alpha(c.border_strong.a * 0.6))),
                );
            }
        });
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        let bounds = layout.bounds();
        let state = tree.state.downcast_ref::<State>();
        let advance = state.cache.borrow().advance.max(1.0);
        let m = self.metrics(advance);
        match cursor.position_over(bounds) {
            Some(p) if state.drag == Some(Drag::Select) || p.x > bounds.x + m.gutter => {
                let (v, h) = self.bars(state, &m, advance, bounds);
                if v.is_some_and(|t| p.x >= t.x) || h.is_some_and(|t| p.y >= t.y) {
                    mouse::Interaction::Idle
                } else {
                    mouse::Interaction::Text
                }
            }
            _ => mouse::Interaction::Idle,
        }
    }
}

impl CodeView<'_> {
    fn drag_to(&self, state: &mut State, m: &Metrics, advance: f32, bounds: Rectangle, p: Point) {
        let max = self.max_offset(m, advance, bounds);
        let (v, h) = self.bars(state, m, advance, bounds);
        let margin = ewe::theme::tokens().size.space_xxs;
        match state.drag {
            Some(Drag::VThumb(grab)) => {
                if let Some(t) = v {
                    let run = (bounds.height - 2.0 * margin - t.height).max(1.0);
                    state.offset.y =
                        ((p.y - grab - bounds.y - margin) / run * max.y).clamp(0.0, max.y);
                }
            }
            Some(Drag::HThumb(grab)) => {
                if let Some(t) = h {
                    let left = bounds.x + m.gutter + margin;
                    let run = (bounds.width
                        - m.gutter
                        - 2.0 * margin
                        - ewe::theme::tokens().size.space_xs
                        - t.width)
                        .max(1.0);
                    state.offset.x = ((p.x - grab - left) / run * max.x).clamp(0.0, max.x);
                }
            }
            Some(Drag::Select) => {
                state.head = Some(self.pos_at(state, m, bounds, p));
                // dragging past an edge scrolls that way
                let edge = m.line;
                if p.y < bounds.y + edge {
                    state.offset.y = (state.offset.y - m.line).max(0.0);
                } else if p.y > bounds.y + bounds.height - edge {
                    state.offset.y = (state.offset.y + m.line).min(max.y);
                }
            }
            None => {}
        }
    }
}

impl<'a, Message: 'a> From<CodeView<'a>> for Element<'a, Message> {
    fn from(v: CodeView<'a>) -> Self {
        Element::new(v)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tabs_expand_and_spans_follow_them() {
        let src = "\tlet x = 1;\nb";
        let spans = vec![(1..4, Tone::Keyword), (9..10, Tone::Number)];
        let doc = Doc::new(src, spans);
        assert_eq!(doc.line(0), "    let x = 1;");
        assert_eq!(
            doc.spans[0],
            vec![(4..7, Tone::Keyword), (12..13, Tone::Number)]
        );
        assert_eq!(doc.lines.len(), 2);
        assert_eq!(doc.widest, 14);
    }

    #[test]
    fn a_span_over_two_lines_is_cut_at_the_break() {
        let src = "a /* one\ntwo */ b\n";
        let doc = Doc::new(src, vec![(2..15, Tone::Comment)]);
        assert_eq!(doc.spans[0], vec![(2..8, Tone::Comment)]);
        assert_eq!(doc.spans[1], vec![(0..6, Tone::Comment)]);
        // the empty line after the last newline is numbered, as before
        assert_eq!(doc.lines.len(), 3);
    }

    #[test]
    fn selected_text_spans_lines() {
        let doc = Doc::new("one\ntwo\nthree", vec![]);
        let v = code_view(&doc, 1, false);
        let s = v.selected_text(Pos { line: 0, byte: 1 }, Pos { line: 2, byte: 2 });
        assert_eq!(s, "ne\ntwo\nth");
    }
}
