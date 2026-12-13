//! The spreadsheet grid (`.sh-grid` in `SheetView.tsx` / app.css): column
//! letters over the columns, row numbers down the left, the first row frozen
//! as the header when it is one, every cell `font-size-s` with `space-xxs
//! space-s` padding and a `border-subtle` line right and below, numbers to the
//! right, a cell at most `14 × space-md` wide with an ellipsis (WebKit kept the
//! `max-width` of a cell: shot 2026-12-13), the hovered row in
//! `surface-hover`. Letters, numbers and the header stay where they are while
//! the cells scroll under them (`position: sticky`).
//!
//! A widget that lays out and draws only the cells in view (a 5000-row sheet
//! costs what a screen of it costs): each visible cell is one paragraph, built
//! when first drawn and kept while it is near the view; the columns' widths
//! were measured on a worker ([`super::sheet`]). One line per row, or — with
//! "Cells: wrapped" — the rows' heights the worker measured.

use std::cell::RefCell;
use std::collections::HashMap;

use ewe::iced::advanced::layout::{Layout, Limits, Node};
use ewe::iced::advanced::renderer::{self, Quad, Renderer as _};
use ewe::iced::advanced::text::{self as core_text, Paragraph as _, Renderer as _};
use ewe::iced::advanced::widget::{Tree, Widget, tree};
use ewe::iced::advanced::{Clipboard, Shell, mouse};
use ewe::iced::{
    Background, Border, Color, Event, Font, Length, Pixels, Point, Rectangle, Size, Vector,
};
use ewe::theme::{Theme, color};
use ewe::{Element, Renderer};
use ewe_office::sheet::Sheet;

type Paragraph = <Renderer as core_text::Renderer>::Paragraph;

/// A wheel notch, as iced's scrollable reads one.
const NOTCH: f32 = 60.0; // ewe-lint: allow

/// The sizes of the grid, from the tokens.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    /// `font-size-s`: the cells.
    pub font: f32,
    /// `font-size-xs`: letters and row numbers.
    pub small: f32,
    /// `line-height-s`.
    pub line: f32,
    pub pad_x: f32,
    pub pad_y: f32,
    pub border: f32,
    /// `14 × space-md`: a cell's most.
    pub max_cell: f32,
    /// `2 × space-md`: the row numbers' least.
    pub min_rownum: f32,
}

impl Metrics {
    pub fn from_tokens() -> Metrics {
        let t = ewe::theme::tokens();
        let s = &t.size;
        Metrics {
            font: s.font_s,
            small: s.font_xs,
            line: s.line_s,
            pad_x: s.space_s,
            pad_y: s.space_xxs,
            border: t.shape.border_1,
            max_cell: 14.0 * s.space_md,
            min_rownum: 2.0 * s.space_md,
        }
    }

    /// One line of cells: the line, the padding, the line under it.
    pub fn row(&self) -> f32 {
        self.line + 2.0 * self.pad_y + self.border
    }

    /// The room for text in a cell of `width`.
    pub fn inner(&self, width: f32) -> f32 {
        (width - 2.0 * self.pad_x - self.border).max(0.0)
    }
}

/// A cell's text on one line (`white-space: nowrap` folds the spaces and newlines).
pub fn one_line(s: &str) -> std::borrow::Cow<'_, str> {
    if !s.contains(['\n', '\r', '\t']) && !s.contains("  ") && s.trim() == s {
        return std::borrow::Cow::Borrowed(s);
    }
    std::borrow::Cow::Owned(s.split_whitespace().collect::<Vec<_>>().join(" "))
}

pub fn semibold() -> Font {
    ewe::font::sans(ewe::iced::font::Weight::Semibold)
}

/// What the grid shows.
pub struct Grid<'a> {
    sheet: &'a Sheet,
    /// The first row is the header (frozen, semibold).
    header: bool,
    widths: &'a [f32],
    rownum: f32,
    /// Body rows' heights when cells wrap.
    heights: Option<&'a [f32]>,
    m: Metrics,
    /// A new key starts at the top left.
    key: u64,
}

pub fn grid<'a>(
    sheet: &'a Sheet,
    header: bool,
    widths: &'a [f32],
    rownum: f32,
    heights: Option<&'a [f32]>,
    key: u64,
) -> Grid<'a> {
    Grid {
        sheet,
        header,
        widths,
        rownum,
        heights,
        m: Metrics::from_tokens(),
        key,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Drag {
    V(f32),
    H(f32),
}

#[derive(Default)]
struct State {
    key: u64,
    offset: Vector,
    hover: Option<usize>,
    drag: Option<Drag>,
    shift: bool,
    cache: RefCell<Cache>,
}

#[derive(Default)]
struct Cache {
    /// (header, wrap, the theme's text colour) the paragraphs were made for.
    look: (bool, bool, u32),
    /// (body row index or usize::MAX for the header, column) → its paragraph.
    cells: HashMap<(usize, usize), Paragraph>,
}

impl Grid<'_> {
    /// The rows under the frozen ones: indices into `sheet.rows`.
    fn body(&self) -> std::ops::Range<usize> {
        let n = self.sheet.rows.len();
        let max = ewe_office::sheet::MAX_ROWS;
        if self.header {
            1.min(n)..n.min(max + 1)
        } else {
            0..n.min(max)
        }
    }

    fn top(&self) -> f32 {
        // the letters, and the header row under them
        self.m.row()
            * if self.header && !self.sheet.rows.is_empty() {
                2.0
            } else {
                1.0
            }
    }

    fn table_width(&self) -> f32 {
        self.rownum + self.widths.iter().sum::<f32>()
    }

    /// Where body row `i` (0 = the first under the frozen rows) starts, from the body's top.
    fn row_y(&self, i: usize) -> f32 {
        match self.heights {
            Some(h) => h.iter().take(i).sum(),
            None => i as f32 * self.m.row(),
        }
    }

    fn row_h(&self, i: usize) -> f32 {
        self.heights
            .and_then(|h| h.get(i).copied())
            .unwrap_or(self.m.row())
    }

    fn body_height(&self) -> f32 {
        let n = self.body().len();
        match self.heights {
            Some(h) => h.iter().take(n).sum(),
            None => n as f32 * self.m.row(),
        }
    }

    /// The body rows in a band of the body (from its top).
    fn rows_in(&self, from: f32, to: f32) -> std::ops::Range<usize> {
        let n = self.body().len();
        match self.heights {
            None => {
                let a = (from / self.m.row()).floor().max(0.0) as usize;
                let b = ((to / self.m.row()).ceil().max(0.0) as usize).min(n);
                a.min(b)..b
            }
            Some(h) => {
                let mut y = 0.0;
                let mut a = n;
                let mut b = n;
                for (i, hh) in h.iter().take(n).enumerate() {
                    if a == n && y + hh > from {
                        a = i;
                    }
                    if y >= to {
                        b = i;
                        break;
                    }
                    y += hh;
                }
                a.min(b)..b
            }
        }
    }

    fn content(&self) -> Size {
        Size::new(self.table_width(), self.top() + self.body_height())
    }

    fn max_offset(&self, bounds: Rectangle) -> Vector {
        let c = self.content();
        Vector::new(
            (c.width - bounds.width).max(0.0),
            (c.height - bounds.height).max(0.0),
        )
    }

    fn bars(&self, state: &State, bounds: Rectangle) -> (Option<Rectangle>, Option<Rectangle>) {
        let s = &ewe::theme::tokens().size;
        let (thumb, margin, min_thumb) = (s.space_xs, s.space_xxs, s.control_lg);
        let c = self.content();
        let max = self.max_offset(bounds);
        let v = (max.y > 0.0).then(|| {
            let run = (bounds.height - self.top() - 2.0 * margin).max(0.0);
            let h = (run * (bounds.height - self.top()) / (c.height - self.top()).max(1.0))
                .max(min_thumb)
                .min(run);
            let y = bounds.y + self.top() + margin + (run - h) * (state.offset.y / max.y);
            Rectangle::new(
                Point::new(bounds.x + bounds.width - margin - thumb, y),
                Size::new(thumb, h),
            )
        });
        let h = (max.x > 0.0).then(|| {
            let left = bounds.x + self.rownum + margin;
            let run = (bounds.width - self.rownum - 2.0 * margin - thumb).max(0.0);
            let w = (run * (bounds.width - self.rownum) / (c.width - self.rownum).max(1.0))
                .max(min_thumb)
                .min(run);
            let x = left + (run - w) * (state.offset.x / max.x);
            Rectangle::new(
                Point::new(x, bounds.y + bounds.height - margin - thumb),
                Size::new(w, thumb),
            )
        });
        (v, h)
    }

    fn col_x(&self) -> Vec<f32> {
        let mut x = self.rownum;
        self.widths
            .iter()
            .map(|w| {
                let at = x;
                x += w;
                at
            })
            .collect()
    }

    /// A cell's paragraph: one line with an ellipsis, or wrapped to its column.
    fn paragraph(&self, text: &str, width: f32, font: Font, wrap: bool) -> Paragraph {
        let make = |content: &str, bounds: Size, wrapping| {
            Paragraph::with_text(core_text::Text {
                content,
                bounds,
                size: Pixels(self.m.font),
                line_height: core_text::LineHeight::Absolute(Pixels(self.m.line)),
                font,
                align_x: core_text::Alignment::Left,
                align_y: ewe::iced::alignment::Vertical::Top,
                shaping: core_text::Shaping::Advanced,
                wrapping,
            })
        };
        if wrap {
            return make(
                text,
                Size::new(width, f32::INFINITY),
                core_text::Wrapping::WordOrGlyph,
            );
        }
        let line = one_line(text);
        let p = make(&line, Size::INFINITE, core_text::Wrapping::None);
        if p.min_width() <= width + 0.5 {
            return p;
        }
        // `text-overflow: ellipsis`: as much as fits before the "…"
        let dots = make("…", Size::INFINITE, core_text::Wrapping::None).min_width();
        let cut = p
            .hit_test(Point::new((width - dots).max(0.0), self.m.line / 2.0))
            .map_or(0, |h| h.cursor());
        let mut end = cut.min(line.len());
        while end > 0 && !line.is_char_boundary(end) {
            end -= 1;
        }
        let shown = format!("{}…", line[..end].trim_end());
        make(&shown, Size::INFINITE, core_text::Wrapping::None)
    }
}

fn quad(renderer: &mut Renderer, r: Rectangle, c: Color) {
    if r.width <= 0.0 || r.height <= 0.0 {
        return;
    }
    renderer.fill_quad(
        Quad {
            bounds: r,
            border: Border::default(),
            shadow: Default::default(),
            snap: true,
        },
        Background::Color(c),
    );
}

impl<Message> Widget<Message, Theme, Renderer> for Grid<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            key: self.key,
            ..State::default()
        })
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        if state.key != self.key {
            *state = State {
                key: self.key,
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
        _clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let state = tree.state.downcast_mut::<State>();
        let max = self.max_offset(bounds);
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
                let (v, h) = self.bars(state, bounds);
                let grab = ewe::theme::tokens().size.space_xs;
                if let Some(t) = v.filter(|t| p.x >= t.x - grab) {
                    state.drag = Some(Drag::V(if t.contains(p) {
                        p.y - t.y
                    } else {
                        t.height / 2.0
                    }));
                } else if let Some(t) = h.filter(|t| p.y >= t.y - grab) {
                    state.drag = Some(Drag::H(if t.contains(p) {
                        p.x - t.x
                    } else {
                        t.width / 2.0
                    }));
                }
                if state.drag.is_some() {
                    self.drag_to(state, bounds, p);
                    shell.request_redraw();
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if state.drag.is_some() {
                    self.drag_to(state, bounds, *position);
                    shell.request_redraw();
                    shell.capture_event();
                    return;
                }
                let hover = cursor.position_over(bounds).and_then(|p| {
                    let x = p.x - bounds.x;
                    let y = p.y - bounds.y - self.top();
                    if y < 0.0 || x > self.table_width() - state.offset.x {
                        return None;
                    }
                    let body_y = y + state.offset.y;
                    let r = self.rows_in(body_y, body_y + 0.01);
                    (r.start < self.body().len()).then_some(r.start)
                });
                if hover != state.hover {
                    state.hover = hover;
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::CursorLeft) => {
                if state.hover.take().is_some() {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
                if state.drag.is_some() =>
            {
                state.drag = None;
                shell.request_redraw();
            }
            Event::Keyboard(ewe::iced::keyboard::Event::ModifiersChanged(mods)) => {
                state.shift = mods.shift();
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
        let tk = theme.tokens();
        let c = &tk.color;
        let m = self.m;
        let (sunken, line, hover) = (
            color(c.surface_sunken),
            color(c.border_subtle),
            color(c.surface_hover),
        );
        let (primary, muted) = (color(c.text_primary), color(c.text_muted));
        let wrap = self.heights.is_some();
        let body = self.body();
        let off = state.offset;
        let top = self.top();
        let col_x = self.col_x();
        let table_w = self.table_width();
        // the columns in view
        let first_col = col_x
            .iter()
            .zip(self.widths)
            .position(|(x, w)| x + w - off.x > self.rownum)
            .unwrap_or(self.widths.len());
        let last_col = col_x
            .iter()
            .position(|x| x - off.x >= bounds.width)
            .unwrap_or(self.widths.len());
        let rows = self.rows_in(off.y, off.y + bounds.height - top);
        {
            let mut cache = state.cache.borrow_mut();
            let look = (
                self.header,
                wrap,
                primary
                    .into_rgba8()
                    .iter()
                    .fold(0u32, |a, b| a << 8 | *b as u32),
            );
            if cache.look != look {
                cache.cells.clear();
                cache.look = look;
            }
            // let go of what is far from view
            if cache.cells.len() > 4 * (rows.len() + 1) * (last_col - first_col + 1) + 256 {
                let (a, b) = (rows.start, rows.end);
                cache
                    .cells
                    .retain(|(r, _), _| *r == usize::MAX || (*r + 64 >= a && *r <= b + 64));
            }
            for i in rows.clone() {
                let row = &self.sheet.rows[body.start + i];
                for col in first_col..last_col {
                    let Some(text) = row.get(col).filter(|t| !t.is_empty()) else {
                        continue;
                    };
                    let w = m.inner(self.widths[col]);
                    cache
                        .cells
                        .entry((i, col))
                        .or_insert_with(|| self.paragraph(text, w, ewe::font::SANS, wrap));
                }
            }
            if self.header
                && let Some(row) = self.sheet.rows.first()
            {
                for col in first_col..last_col {
                    let Some(text) = row.get(col).filter(|t| !t.is_empty()) else {
                        continue;
                    };
                    let w = m.inner(self.widths[col]);
                    cache
                        .cells
                        .entry((usize::MAX, col))
                        .or_insert_with(|| self.paragraph(text, w, semibold(), false));
                }
            }
        }
        let cache = state.cache.borrow();
        let small = |renderer: &mut Renderer,
                     s: String,
                     at: Rectangle,
                     align: core_text::Alignment,
                     font: Font,
                     tint: Color,
                     clip: Rectangle| {
            let x = match align {
                core_text::Alignment::Right => at.x + at.width,
                core_text::Alignment::Center => at.x + at.width / 2.0,
                _ => at.x,
            };
            renderer.fill_text(
                core_text::Text {
                    content: s,
                    bounds: Size::new(at.width, m.line),
                    size: Pixels(m.small),
                    line_height: core_text::LineHeight::Absolute(Pixels(m.line)),
                    font,
                    align_x: align,
                    align_y: ewe::iced::alignment::Vertical::Top,
                    shaping: core_text::Shaping::Basic,
                    wrapping: core_text::Wrapping::None,
                },
                Point::new(x, at.y),
                tint,
                clip,
            );
        };

        renderer.with_layer(bounds, |renderer| {
            let left = bounds.x - off.x;
            let body_top = bounds.y + top - off.y;
            let right_edge = (left + table_w).min(bounds.x + bounds.width);
            // the cells
            let cells = Rectangle::new(
                Point::new(bounds.x + self.rownum, bounds.y + top),
                Size::new(
                    (bounds.width - self.rownum).max(0.0),
                    (bounds.height - top).max(0.0),
                ),
            );
            renderer.with_layer(cells, |renderer| {
                for i in rows.clone() {
                    let y = body_top + self.row_y(i);
                    let h = self.row_h(i);
                    if state.hover == Some(i) {
                        quad(
                            renderer,
                            Rectangle::new(
                                Point::new(left + self.rownum, y),
                                Size::new(table_w - self.rownum, h - m.border),
                            ),
                            hover,
                        );
                    }
                    let row = &self.sheet.rows[body.start + i];
                    for (col, (cx, w)) in col_x
                        .iter()
                        .zip(self.widths)
                        .enumerate()
                        .take(last_col)
                        .skip(first_col)
                    {
                        let Some(p) = cache.cells.get(&(i, col)) else {
                            continue;
                        };
                        let (x, w) = (left + cx, *w);
                        let inner = m.inner(w);
                        let numeric = row
                            .get(col)
                            .is_some_and(|t| ewe_office::sheet::is_numeric(t));
                        let tx = if numeric {
                            x + m.pad_x + (inner - p.min_width()).max(0.0)
                        } else {
                            x + m.pad_x
                        };
                        let clip = Rectangle::new(Point::new(x + m.pad_x, y), Size::new(inner, h))
                            .intersection(&cells)
                            .unwrap_or(Rectangle::new(Point::ORIGIN, Size::ZERO));
                        renderer.fill_paragraph(p, Point::new(tx, y + m.pad_y), primary, clip);
                    }
                    // the line under the row
                    quad(
                        renderer,
                        Rectangle::new(
                            Point::new(left + self.rownum, y + h - m.border),
                            Size::new(right_edge - left - self.rownum, m.border),
                        ),
                        line,
                    );
                }
                // the lines right of each column, down the body
                let body_end = (body_top + self.body_height()).min(bounds.y + bounds.height);
                for (cx, w) in col_x.iter().zip(self.widths).take(last_col).skip(first_col) {
                    let x = left + cx + w - m.border;
                    quad(
                        renderer,
                        Rectangle::new(
                            Point::new(x, bounds.y + top),
                            Size::new(m.border, (body_end - bounds.y - top).max(0.0)),
                        ),
                        line,
                    );
                }
            });

            // the frozen rows: letters, then the header
            let heads = Rectangle::new(
                Point::new(bounds.x + self.rownum, bounds.y),
                Size::new((bounds.width - self.rownum).max(0.0), top),
            );
            renderer.with_layer(heads, |renderer| {
                quad(
                    renderer,
                    Rectangle::new(
                        Point::new(left + self.rownum, bounds.y),
                        Size::new(table_w - self.rownum, top),
                    ),
                    sunken,
                );
                for (col, (cx, w)) in col_x
                    .iter()
                    .zip(self.widths)
                    .enumerate()
                    .take(last_col)
                    .skip(first_col)
                {
                    let (x, w) = (left + cx, *w);
                    let cell = Rectangle::new(
                        Point::new(x + m.pad_x, bounds.y + m.pad_y),
                        Size::new(m.inner(w), m.line),
                    );
                    small(
                        renderer,
                        ewe_office::csv::column_name(col),
                        cell,
                        core_text::Alignment::Center,
                        ewe::font::sans(ewe::iced::font::Weight::Medium),
                        muted,
                        heads,
                    );
                    if self.header
                        && let Some(p) = cache.cells.get(&(usize::MAX, col))
                    {
                        let clip = Rectangle::new(
                            Point::new(x + m.pad_x, bounds.y + m.row()),
                            Size::new(m.inner(w), m.row()),
                        )
                        .intersection(&heads)
                        .unwrap_or(Rectangle::new(Point::ORIGIN, Size::ZERO));
                        renderer.fill_paragraph(
                            p,
                            Point::new(x + m.pad_x, bounds.y + m.row() + m.pad_y),
                            primary,
                            clip,
                        );
                    }
                    quad(
                        renderer,
                        Rectangle::new(
                            Point::new(x + w - m.border, bounds.y),
                            Size::new(m.border, top),
                        ),
                        line,
                    );
                }
                let mut y = bounds.y + m.row();
                while y <= bounds.y + top + 0.5 {
                    quad(
                        renderer,
                        Rectangle::new(
                            Point::new(left + self.rownum, y - m.border),
                            Size::new(right_edge - left - self.rownum, m.border),
                        ),
                        line,
                    );
                    y += m.row();
                }
            });

            // the row numbers, and the corner
            let nums = Rectangle::new(bounds.position(), Size::new(self.rownum, bounds.height));
            renderer.with_layer(nums, |renderer| {
                let base = if self.header { 2 } else { 1 };
                let body_end = (body_top + self.body_height()).min(bounds.y + bounds.height);
                quad(
                    renderer,
                    Rectangle::new(
                        Point::new(bounds.x, bounds.y + top),
                        Size::new(self.rownum, (body_end - bounds.y - top).max(0.0)),
                    ),
                    sunken,
                );
                let band = Rectangle::new(
                    Point::new(bounds.x, bounds.y + top),
                    Size::new(self.rownum, (bounds.height - top).max(0.0)),
                );
                for i in rows.clone() {
                    let y = body_top + self.row_y(i);
                    let h = self.row_h(i);
                    small(
                        renderer,
                        (i + base).to_string(),
                        Rectangle::new(
                            Point::new(bounds.x + m.pad_x, y + m.pad_y),
                            Size::new(self.rownum - 2.0 * m.pad_x - m.border, m.line),
                        ),
                        core_text::Alignment::Right,
                        ewe::font::SANS,
                        muted,
                        band,
                    );
                    quad(
                        renderer,
                        Rectangle::new(
                            Point::new(bounds.x, y + h - m.border),
                            Size::new(self.rownum, m.border),
                        )
                        .intersection(&band)
                        .unwrap_or(Rectangle::new(Point::ORIGIN, Size::ZERO)),
                        line,
                    );
                }
                // the corner, and the header's "1"
                quad(
                    renderer,
                    Rectangle::new(bounds.position(), Size::new(self.rownum, top)),
                    sunken,
                );
                if self.header && !self.sheet.rows.is_empty() {
                    small(
                        renderer,
                        "1".into(),
                        Rectangle::new(
                            Point::new(bounds.x + m.pad_x, bounds.y + m.row() + m.pad_y),
                            Size::new(self.rownum - 2.0 * m.pad_x - m.border, m.line),
                        ),
                        core_text::Alignment::Right,
                        semibold(),
                        primary,
                        nums,
                    );
                }
                let mut y = bounds.y + m.row();
                while y <= bounds.y + top + 0.5 {
                    quad(
                        renderer,
                        Rectangle::new(
                            Point::new(bounds.x, y - m.border),
                            Size::new(self.rownum, m.border),
                        ),
                        line,
                    );
                    y += m.row();
                }
                quad(
                    renderer,
                    Rectangle::new(
                        Point::new(bounds.x + self.rownum - m.border, bounds.y),
                        Size::new(m.border, (body_end - bounds.y).max(top)),
                    ),
                    line,
                );
            });

            let (v, h) = self.bars(state, bounds);
            for thumb in [v, h].into_iter().flatten() {
                renderer.fill_quad(
                    Quad {
                        bounds: thumb,
                        border: Border {
                            radius: tk.shape.full.into(),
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
        _tree: &Tree,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &Renderer,
    ) -> mouse::Interaction {
        mouse::Interaction::Idle
    }
}

impl Grid<'_> {
    fn drag_to(&self, state: &mut State, bounds: Rectangle, p: Point) {
        let max = self.max_offset(bounds);
        let (v, h) = self.bars(state, bounds);
        let s = &ewe::theme::tokens().size;
        let margin = s.space_xxs;
        match state.drag {
            Some(Drag::V(grab)) => {
                if let Some(t) = v {
                    let run = (bounds.height - self.top() - 2.0 * margin - t.height).max(1.0);
                    state.offset.y = ((p.y - grab - bounds.y - self.top() - margin) / run * max.y)
                        .clamp(0.0, max.y);
                }
            }
            Some(Drag::H(grab)) => {
                if let Some(t) = h {
                    let left = bounds.x + self.rownum + margin;
                    let run =
                        (bounds.width - self.rownum - 2.0 * margin - s.space_xs - t.width).max(1.0);
                    state.offset.x = ((p.x - grab - left) / run * max.x).clamp(0.0, max.x);
                }
            }
            None => {}
        }
    }
}

impl<'a, Message: 'a> From<Grid<'a>> for Element<'a, Message> {
    fn from(g: Grid<'a>) -> Self {
        Element::new(g)
    }
}
