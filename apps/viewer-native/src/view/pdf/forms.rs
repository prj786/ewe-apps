//! PDF forms (pdf.js' `AnnotationMode.ENABLE_FORMS`): the document's fields,
//! read by poppler once the PDF is open, drawn and filled over the page — text
//! fields (one line, several lines, passwords), drop-downs and list boxes as
//! widgets pinned where the field sits; check boxes and radio buttons drawn on
//! the page's overlay (`draw_buttons`, `button_at`). The worker draws pages
//! without these fields (`Document::render_view`), so what is shown is what is
//! filled. `--fill=field=value` fills by the field's full name; "Save a copy
//! with the filled fields…" and Print hand the values back to poppler
//! ([`Form::changes`]).
//!
//! The look is pdf.js' `annotationLayer` CSS, on the paper whatever the theme:
//! the `rgba(0, 54, 255, .13)` field fill, a 2 px border that is clear until
//! hovered (black) or focused (the theme's focus ring), the value in black at
//! the field's own size (`min(DA size or 9, (height − 2) / 1.35)` points); a
//! checked box is pdf.js' thin cross, a chosen radio its dot. Night mode turns
//! these colours the way it turns the page.

use std::collections::HashMap;
use std::sync::LazyLock;

use ewe::iced::widget::canvas::{Frame, Path, Stroke};
use ewe::iced::widget::text::LineHeight;
use ewe::iced::widget::{
    button as raw_button, pick_list, pin, scrollable as raw_scrollable, text_editor, text_input,
};
use ewe::iced::{Point, Rectangle, Size};
use ewe::prelude::*;
use ewe::theme::{Button, bg, color, rounded};
use ewe::tokens::{Rgba, Tokens};
use ewe::widget::{column, container, text};
use ewe_poppler::{Field, FieldKind, FieldValue, Rect};

/// pdf.js' `--annotation-unfocused-field-background`: a colour of the page
/// (the paper), not of the theme — the same in dark and light.
const FIELD_FILL: Rgba = Rgba::from_rgba8(0, 54, 255, 33); // ewe-lint: allow(raw-colour)
/// pdf.js' `BORDER_SIZE` (points) and `LINE_FACTOR`, `DEFAULT_FONT_SIZE`.
const BORDER_PT: f32 = 2.0; // ewe-lint: allow
const LINE_FACTOR: f32 = 1.35; // ewe-lint: allow
const DEFAULT_FONT: f32 = 9.0; // ewe-lint: allow
/// The input's 2 px border and the browser's 2 px padding inside it (CSS px).
const BORDER: f32 = 2.0; // ewe-lint: allow
const INSET: f32 = 4.0; // ewe-lint: allow
/// iced's default line height for a field's one line.
const LINE: f32 = 1.3; // ewe-lint: allow
/// pdf.js' cross is two 1 px lines.
const HAIRLINE: f32 = 1.0; // ewe-lint: allow

/// A multi-line field's editor (its own text state).
pub struct Editor(text_editor::Content);

impl std::fmt::Debug for Editor {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Editor")
    }
}

/// The document's form: every field, what it holds now, whether that differs
/// from the file.
#[derive(Debug, Default)]
pub struct Form {
    pub fields: Vec<Field>,
    pub values: Vec<FieldValue>,
    /// A field was filled (`dirty` in 0.8.1): Save a copy carries the fields.
    pub dirty: bool,
    /// poppler answered (with or without fields).
    pub loaded: bool,
    pages: HashMap<usize, Vec<usize>>,
    editors: HashMap<usize, Editor>,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Loaded(Option<Vec<Field>>),
    Text(usize, String),
    Edit(usize, text_editor::Action),
    /// A check box or a radio button was clicked.
    Press(usize),
    /// A drop-down's item.
    Pick(usize, String),
    /// A list box's item.
    ListPick(usize, usize),
}

impl Form {
    /// The fields on `page` (indices into `fields`).
    pub fn on_page(&self, page: usize) -> &[usize] {
        self.pages.get(&page).map_or(&[], Vec::as_slice)
    }

    pub fn has_fields(&self) -> bool {
        self.fields.iter().any(Field::is_fillable)
    }

    /// The fields poppler read; `--fill=` values on top of them.
    pub fn load(&mut self, fields: Vec<Field>, fills: &[(String, String)]) {
        self.loaded = true;
        self.values = fields.iter().map(|f| f.value.clone()).collect();
        self.pages.clear();
        self.editors.clear();
        for (i, f) in fields.iter().enumerate() {
            if !f.is_fillable() {
                continue;
            }
            self.pages.entry(f.page).or_default().push(i);
            if let (
                FieldKind::Text {
                    multiline: true, ..
                },
                FieldValue::Text(t),
            ) = (&f.kind, &f.value)
            {
                self.editors
                    .insert(i, Editor(text_editor::Content::with_text(t)));
            }
        }
        self.fields = fields;
        if !fills.is_empty() && self.has_fields() {
            for (name, value) in fills {
                self.fill(name, value);
            }
            // 0.8.1: a form given `--fill=` is filled, matched or not
            self.dirty = true;
        }
    }

    /// `--fill=name=value`: a text field takes the words; a check box is on
    /// unless the value is `Off` or `false`; a radio group `N` picks its Nth
    /// button (1-based), `Off`/`false` none, anything else the first; a
    /// choice picks the item with those words (an editable drop-down takes
    /// them as its own).
    pub fn fill(&mut self, name: &str, value: &str) {
        let off = value == "Off" || value == "false";
        let group: Vec<usize> = (0..self.fields.len())
            .filter(|&i| self.fields[i].name == name && self.fields[i].is_fillable())
            .collect();
        let nth = value
            .parse::<usize>()
            .ok()
            .filter(|n| *n >= 1)
            .map(|n| n - 1);
        let mut radio = 0;
        for i in group {
            let next = match &self.fields[i].kind {
                FieldKind::Text { max_len, .. } => {
                    let t: String = match max_len {
                        Some(m) => value.chars().take(*m).collect(),
                        None => value.to_string(),
                    };
                    if let Some(e) = self.editors.get_mut(&i) {
                        e.0 = text_editor::Content::with_text(&t);
                    }
                    FieldValue::Text(t)
                }
                FieldKind::Check => FieldValue::On(!off),
                FieldKind::Radio => {
                    let on = !off && radio == nth.unwrap_or(0);
                    radio += 1;
                    FieldValue::On(on)
                }
                FieldKind::Choice {
                    items, editable, ..
                } => match items.iter().position(|it| it == value) {
                    Some(j) => FieldValue::Choice {
                        selected: vec![j],
                        text: None,
                    },
                    None if *editable => FieldValue::Choice {
                        selected: Vec::new(),
                        text: Some(value.to_string()),
                    },
                    None => continue,
                },
                _ => continue,
            };
            self.values[i] = next;
        }
    }

    pub fn update(&mut self, msg: Msg) {
        match msg {
            Msg::Loaded(_) => {}
            Msg::Text(i, t) => {
                let Some(FieldKind::Text { max_len, .. }) = self.fields.get(i).map(|f| &f.kind)
                else {
                    return;
                };
                let t = match max_len {
                    Some(m) => t.chars().take(*m).collect(),
                    None => t,
                };
                self.set(i, FieldValue::Text(t));
            }
            Msg::Edit(i, action) => {
                let Some(e) = self.editors.get_mut(&i) else {
                    return;
                };
                let edit = action.is_edit();
                e.0.perform(action);
                if edit {
                    let t = e.0.text();
                    let t = t.strip_suffix('\n').unwrap_or(&t).to_string();
                    self.set(i, FieldValue::Text(t));
                }
            }
            Msg::Press(i) => {
                let Some(f) = self.fields.get(i) else { return };
                if f.read_only {
                    return;
                }
                let on = matches!(self.values[i], FieldValue::On(true));
                match f.kind {
                    FieldKind::Check => self.set(i, FieldValue::On(!on)),
                    // a radio that is on stays on; the others of its group go off
                    FieldKind::Radio if !on => {
                        let name = f.name.clone();
                        for j in 0..self.fields.len() {
                            if j != i
                                && self.fields[j].kind == FieldKind::Radio
                                && self.fields[j].name == name
                            {
                                self.values[j] = FieldValue::On(false);
                            }
                        }
                        self.set(i, FieldValue::On(true));
                    }
                    _ => {}
                }
            }
            Msg::Pick(i, item) => {
                let Some(FieldKind::Choice { items, .. }) = self.fields.get(i).map(|f| &f.kind)
                else {
                    return;
                };
                if let Some(j) = items.iter().position(|it| *it == item) {
                    self.set(
                        i,
                        FieldValue::Choice {
                            selected: vec![j],
                            text: None,
                        },
                    );
                }
            }
            Msg::ListPick(i, j) => {
                let Some(FieldKind::Choice { multiple, .. }) = self.fields.get(i).map(|f| &f.kind)
                else {
                    return;
                };
                let mut selected = match &self.values[i] {
                    FieldValue::Choice { selected, .. } if *multiple => selected.clone(),
                    _ => Vec::new(),
                };
                match selected.iter().position(|s| *s == j) {
                    Some(at) if *multiple => {
                        selected.remove(at);
                    }
                    Some(_) => {}
                    None => selected.push(j),
                }
                selected.sort_unstable();
                self.set(
                    i,
                    FieldValue::Choice {
                        selected,
                        text: None,
                    },
                );
            }
        }
    }

    fn set(&mut self, i: usize, v: FieldValue) {
        if self.fields.get(i).is_some_and(|f| f.read_only) {
            return;
        }
        if self.values.get(i) != Some(&v) {
            self.values[i] = v;
            self.dirty = true;
        }
    }

    /// What poppler must be told before a save or a print: every field whose
    /// value is not the file's (buttons turned off first, so a radio group
    /// ends on the one turned on).
    pub fn changes(&self) -> Vec<(i32, FieldValue)> {
        let mut out: Vec<(i32, FieldValue)> = self
            .fields
            .iter()
            .zip(&self.values)
            .filter(|(f, v)| f.is_fillable() && **v != f.value)
            .map(|(f, v)| (f.id, v.clone()))
            .collect();
        out.sort_by_key(|(_, v)| !matches!(v, FieldValue::On(false)));
        out
    }

    /// The value a field shows (tests, the shots).
    pub fn value_of(&self, name: &str) -> Option<&FieldValue> {
        let i = self.fields.iter().position(|f| f.name == name)?;
        self.values.get(i)
    }
}

/// A field's place in a page box drawn at `k` px per point, turned by
/// `rotation` (what the overlay draws with, in its own px).
pub fn place(r: &Rect, page: (f32, f32), rotation: u32, k: f32) -> Rectangle {
    let (pw, ph) = page;
    let (x0, y0, x1, y1) = match rotation {
        90 => (ph - r.y1, r.x0, ph - r.y0, r.x1),
        180 => (pw - r.x1, ph - r.y1, pw - r.x0, ph - r.y0),
        270 => (r.y0, pw - r.x1, r.y1, pw - r.x0),
        _ => (r.x0, r.y0, r.x1, r.y1),
    };
    Rectangle::new(
        Point::new(x0 * k, y0 * k),
        Size::new((x1 - x0) * k, (y1 - y0) * k),
    )
}

/// The text size pdf.js gives a field (points): its own size, else 9, never
/// taller than its box allows.
pub fn font_points(f: &Field) -> f32 {
    let size = if f.font_size > 0.0 {
        f.font_size
    } else {
        DEFAULT_FONT
    };
    let height = (f.area.height() - BORDER_PT).abs();
    let multiline = matches!(
        f.kind,
        FieldKind::Text {
            multiline: true,
            ..
        }
    );
    let fit = if multiline {
        let lines = (height / (LINE_FACTOR * size)).round().max(1.0);
        height / lines / LINE_FACTOR
    } else {
        height / LINE_FACTOR
    };
    (size.min((fit * 10.0).round() / 10.0)).max(1.0)
}

/// A colour as night mode shows it (`invert(1) hue-rotate(180deg)`, as the
/// worker turns the page's pixels).
pub fn night_colour(c: Rgba) -> Rgba {
    let (r, g, b) = (1.0 - c.r, 1.0 - c.g, 1.0 - c.b);
    Rgba {
        r: (-0.574 * r + 1.43 * g + 0.144 * b).clamp(0.0, 1.0),
        g: (0.426 * r + 0.43 * g + 0.144 * b).clamp(0.0, 1.0),
        b: (0.426 * r + 1.43 * g - 0.856 * b).clamp(0.0, 1.0),
        a: c.a,
    }
}

/// The theme the fields are drawn with: a page is paper in both schemes, so
/// the light tokens (the dark ones at night) with pdf.js' field colours — the
/// fill as `surface-sunken`, no line until hovered, the value in black.
fn make_theme(night: bool) -> ewe::Theme {
    let mut t: Tokens = if night {
        Tokens::ewe_dark().clone()
    } else {
        Tokens::ewe_light().clone()
    };
    let paper = t.color.neutral_0;
    let fill = FIELD_FILL.over(paper);
    let c = &mut t.color;
    if night {
        c.surface_sunken = night_colour(fill);
    } else {
        c.surface_sunken = fill;
        c.text_primary = c.black;
    }
    c.border_strong = Rgba::TRANSPARENT;
    c.text_muted = c.text_primary;
    // a read-only field (iced's disabled look): no fill, no line, its words
    // as they are (pdf.js' `[disabled]`)
    c.surface_raised = Rgba::TRANSPARENT;
    c.border_subtle = Rgba::TRANSPARENT;
    c.text_disabled = c.text_primary;
    t.shape.field_border_width = BORDER;
    t.shape.primary = t.shape.slight.min(BORDER);
    ewe::Theme::new(t)
}

pub fn field_theme(night: bool) -> ewe::Theme {
    static DAY: LazyLock<ewe::Theme> = LazyLock::new(|| make_theme(false));
    static NIGHT: LazyLock<ewe::Theme> = LazyLock::new(|| make_theme(true));
    if night { NIGHT.clone() } else { DAY.clone() }
}

/// A list box's row (`option`; chosen = the theme's accent, as a selection).
fn list_row(chosen: bool) -> Button<'static> {
    Button::custom(move |t: &ewe::Theme, _| {
        let c = &t.tokens().color;
        ewe::iced::widget::button::Style {
            background: chosen.then(|| bg(c.accent)),
            text_color: color(if chosen { c.on_accent } else { c.text_primary }),
            border: rounded(0.0),
            ..Default::default()
        }
    })
}

/// The widgets of `page`'s text fields, drop-downs and list boxes, pinned
/// over its box (`k` px per point, turned by `rotation`).
pub fn widgets<'a>(
    form: &'a Form,
    page: usize,
    size: (f32, f32),
    rotation: u32,
    k: f32,
    night: bool,
) -> Vec<Element<'a, Msg>> {
    let mut out = Vec::new();
    for &i in form.on_page(page) {
        let f = &form.fields[i];
        let b = place(&f.area, size, rotation, k);
        let px = font_points(f) * k;
        let editable = !f.read_only;
        let one_line = |height: f32| {
            let top = ((height - px * LINE) / 2.0).max(0.0);
            Padding {
                top,
                bottom: top,
                left: INSET,
                right: INSET,
            }
        };
        let el: Element<'a, Msg> = match (&f.kind, form.values.get(i)) {
            (
                FieldKind::Text {
                    multiline: true, ..
                },
                _,
            ) => {
                let Some(e) = form.editors.get(&i) else {
                    continue;
                };
                let mut ed = text_editor(&e.0).size(px).padding(INSET).height(b.height);
                if editable {
                    ed = ed.on_action(move |a| Msg::Edit(i, a));
                }
                ed.into()
            }
            (FieldKind::Text { password, .. }, Some(FieldValue::Text(v))) => {
                let mut input = text_input("", v)
                    .size(px)
                    .line_height(LineHeight::Relative(LINE))
                    .padding(one_line(b.height))
                    .secure(*password)
                    .width(b.width);
                if editable {
                    input = input.on_input(move |s| Msg::Text(i, s));
                }
                input.into()
            }
            (
                FieldKind::Choice {
                    combo: true, items, ..
                },
                Some(FieldValue::Choice {
                    selected,
                    text: own,
                }),
            ) => {
                let shown = own
                    .clone()
                    .or_else(|| selected.first().and_then(|&s| items.get(s).cloned()));
                if editable {
                    pick_list(items.as_slice(), shown, move |s| Msg::Pick(i, s))
                        .text_size(px)
                        .padding(one_line(b.height))
                        .width(b.width)
                        .into()
                } else {
                    // a read-only choice shows its value and opens nothing
                    container(text(shown.unwrap_or_default()).size(px))
                        .padding(one_line(b.height))
                        .into()
                }
            }
            (
                FieldKind::Choice {
                    combo: false,
                    items,
                    ..
                },
                Some(FieldValue::Choice { selected, .. }),
            ) => {
                let rows = items.iter().enumerate().map(|(j, it)| {
                    raw_button(text(it.clone()).size(px))
                        .class(list_row(selected.contains(&j)))
                        .padding(Padding {
                            left: INSET,
                            right: INSET,
                            ..Padding::ZERO
                        })
                        .width(Length::Fill)
                        .on_press_maybe(editable.then_some(Msg::ListPick(i, j)))
                        .into()
                });
                raw_scrollable(column(rows))
                    .height(b.height)
                    .width(b.width)
                    .into()
            }
            _ => continue,
        };
        // pdf.js' `[disabled]`: a read-only field has no fill
        let fill = editable;
        let boxed = container(el)
            .width(b.width)
            .height(b.height)
            .clip(true)
            .class(ewe::theme::Container::custom(move |t: &ewe::Theme| {
                ewe::iced::widget::container::Style {
                    background: fill.then(|| bg(t.tokens().color.surface_sunken)),
                    ..Default::default()
                }
            }));
        out.push(
            pin(ewe::theme::with_theme(field_theme(night), boxed))
                .x(b.x)
                .y(b.y)
                .into(),
        );
    }
    out
}

/// The check box or radio button of `page` under `at` (overlay px).
pub fn button_at(
    form: &Form,
    page: usize,
    at: Point,
    to_box: impl Fn(&Rect) -> Rectangle,
) -> Option<usize> {
    form.on_page(page).iter().copied().find(|&i| {
        let f = &form.fields[i];
        matches!(f.kind, FieldKind::Check | FieldKind::Radio)
            && !f.read_only
            && to_box(&f.area).contains(at)
    })
}

/// Draw `page`'s check boxes and radio buttons (pdf.js' look) into the
/// overlay; the one under `hover` gets the black hover line.
pub fn draw_buttons(
    form: &Form,
    page: usize,
    frame: &mut Frame,
    to_box: impl Fn(&Rect) -> Rectangle,
    hover: Option<Point>,
    night: bool,
) {
    let theme = field_theme(night);
    let c = &theme.tokens().color;
    let (fill, ink) = (c.surface_sunken, c.text_primary);
    for &i in form.on_page(page) {
        let f = &form.fields[i];
        let radio = match f.kind {
            FieldKind::Check => false,
            FieldKind::Radio => true,
            _ => continue,
        };
        let b = to_box(&f.area);
        let on = matches!(form.values.get(i), Some(FieldValue::On(true)));
        let centre = Point::new(b.x + b.width / 2.0, b.y + b.height / 2.0);
        let r = b.width.min(b.height) / 2.0;
        let shape = if radio {
            Path::circle(centre, r)
        } else {
            Path::rectangle(b.position(), b.size())
        };
        if !f.read_only {
            frame.fill(&shape, color(fill));
        }
        if !f.read_only && hover.is_some_and(|h| b.contains(h)) {
            let inner = if radio {
                Path::circle(centre, (r - BORDER / 2.0).max(0.0))
            } else {
                Path::rectangle(
                    Point::new(b.x + BORDER / 2.0, b.y + BORDER / 2.0),
                    Size::new((b.width - BORDER).max(0.0), (b.height - BORDER).max(0.0)),
                )
            };
            frame.stroke(
                &inner,
                Stroke::default().with_width(BORDER).with_color(color(ink)),
            );
        }
        if !on {
            continue;
        }
        if radio {
            frame.fill(
                &Path::circle(centre, b.width.min(b.height) / 4.0),
                color(ink),
            );
        } else {
            // two lines 80 % of the box high, crossed, at 45 % across, 40 % down
            let (cx, cy) = (b.x + b.width * 0.45, b.y + b.height * 0.4);
            let d = b.height * 0.4 * std::f32::consts::FRAC_1_SQRT_2;
            let pen = Stroke::default()
                .with_width(HAIRLINE)
                .with_color(color(ink));
            frame.stroke(
                &Path::line(Point::new(cx - d, cy - d), Point::new(cx + d, cy + d)),
                pen,
            );
            frame.stroke(
                &Path::line(Point::new(cx + d, cy - d), Point::new(cx - d, cy + d)),
                pen,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(name: &str, kind: FieldKind, value: FieldValue) -> Field {
        Field {
            id: 0,
            page: 0,
            area: Rect {
                x0: 130.0,
                y0: 80.0,
                x1: 400.0,
                y1: 102.0,
            },
            name: name.into(),
            label: None,
            kind,
            value,
            read_only: false,
            font_size: 11.0,
        }
    }

    #[test]
    fn the_text_size_is_pdf_js_own() {
        let f = field(
            "name",
            FieldKind::Text {
                multiline: false,
                password: false,
                max_len: None,
                file_select: false,
            },
            FieldValue::Text("Ada".into()),
        );
        assert_eq!(font_points(&f), 11.0);
        let mut auto = f.clone();
        auto.font_size = 0.0;
        assert_eq!(font_points(&auto), 9.0);
        let mut small = f;
        small.area.y1 = small.area.y0 + 10.0;
        assert_eq!(font_points(&small), 5.9);
    }

    #[test]
    fn night_turns_black_light() {
        let n = night_colour(Rgba::from_rgba8(0, 0, 0, 255)); // ewe-lint: allow(raw-colour)
        assert!(n.r > 0.9 && n.g > 0.9 && n.b > 0.9);
    }
}
