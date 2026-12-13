//! Spreadsheets and tables (`SheetView.tsx`): xlsx / xlsm / xls / ods through
//! `ewe-office` (0.8.1: SheetJS) and CSV / TSV in any encoding (0.8.1: the core's
//! `/text` + `lib/csv.ts`) as a read-only grid — column letters, the first row
//! frozen as the header ("First row is the header" / "Plain rows", remembered
//! as `sheetHeader`), a tab per sheet (`--sheet=N`, Tab / Shift+Tab), the first
//! 5000 rows, "Cells: one line" / "Cells: wrapped".
//!
//! Reading, the columns' widths and the wrapped rows' heights are worked out on
//! workers; the grid ([`super::grid`]) draws only what is in view.

use std::path::PathBuf;
use std::sync::Arc;

use ewe::iced::Task;
use ewe::iced::advanced::text::{self as core_text, Paragraph as _};
use ewe::iced::keyboard::key::Named;
use ewe::iced::widget::button as iced_button;
use ewe::iced::{Font, Pixels, Size};
use ewe::prelude::*;
use ewe::widget::{
    Segment, column, container, divider, empty_state, icon_button, indeterminate, row, segmented,
    space, text,
};
use ewe_office::sheet::{MAX_COLS, MAX_ROWS, Sheet};
use ewe_viewer_core::flags;
use ewe_viewer_core::kinds::DocKind;

use super::grid::{self, Metrics};
use crate::app::{Ctx, Out};
use crate::style;
use crate::view::{Press, format, toolbar};

type Paragraph = <ewe::Renderer as core_text::Renderer>::Paragraph;

/// A read workbook, its columns measured.
#[derive(Debug, Clone)]
pub struct Book {
    pub sheets: Vec<Sheet>,
    /// Per sheet: the columns' widths with the first row as the header (semibold) and plain.
    pub widths: Vec<[Vec<f32>; 2]>,
    /// Per sheet: the row numbers' column.
    pub rownum: Vec<f32>,
    pub size: u64,
}

/// Body rows' heights for (sheet, header) when cells wrap.
type Heights = ((usize, bool), Arc<Vec<f32>>);

#[derive(Debug)]
pub struct SheetView {
    pub path: PathBuf,
    pub csv: bool,
    pub sheet: usize,
    pub header: bool,
    pub wrap: bool,
    pub book: Option<Result<Arc<Book>, String>>,
    /// Body rows' heights for (sheet, header) when cells wrap.
    heights: Option<Heights>,
    size: u64,
    seq: u64,
    key: u64,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Size(u64),
    Loaded(u64, Box<Result<Arc<Book>, String>>),
    Sheet(usize),
    Header(bool),
    Wrap,
    Heights(u64, (usize, bool), Arc<Vec<f32>>),
}

impl SheetView {
    pub fn new(path: PathBuf, flags_: Vec<String>, ctx: &Ctx) -> (SheetView, Task<Msg>) {
        let csv = DocKind::of(&path) == DocKind::Csv;
        // `--sheet=N` is 1-based
        let sheet = flags::value(&flags_, "sheet")
            .and_then(|v| v.parse::<usize>().ok())
            .map_or(0, |n| n.saturating_sub(1));
        let mut v = SheetView {
            path,
            csv,
            sheet,
            header: ctx.settings.sheet_header,
            wrap: false,
            book: None,
            heights: None,
            size: 0,
            seq: 0,
            key: 0,
        };
        let t = v.load();
        (v, t)
    }

    fn load(&mut self) -> Task<Msg> {
        self.seq += 1;
        let seq = self.seq;
        let (path, csv) = (self.path.clone(), self.csv);
        let m = Metrics::from_tokens();
        let p = path.clone();
        let size = ewe::desktop::blocking(move || std::fs::metadata(&p).map_or(0, |m| m.len()))
            .map(Msg::Size);
        let read = ewe::desktop::blocking(move || read(&path, csv, m).map(Arc::new))
            .map(move |r| Msg::Loaded(seq, Box::new(r)));
        Task::batch([size, read])
    }

    fn current(&self) -> Option<(&Arc<Book>, usize)> {
        let book = self.book.as_ref()?.as_ref().ok()?;
        (!book.sheets.is_empty()).then(|| (book, self.sheet.min(book.sheets.len() - 1)))
    }

    /// Ask for the wrapped rows' heights of what is shown, when they are not in.
    fn heights(&mut self) -> Task<Msg> {
        if !self.wrap {
            return Task::none();
        }
        let Some((book, i)) = self.current() else {
            return Task::none();
        };
        let want = (i, self.header);
        if self.heights.as_ref().is_some_and(|(k, _)| *k == want) {
            return Task::none();
        }
        let book = book.clone();
        let header = self.header;
        let seq = self.seq;
        let m = Metrics::from_tokens();
        ewe::desktop::blocking(move || {
            Arc::new(row_heights(
                &book.sheets[i],
                &book.widths[i][usize::from(!header)],
                header,
                m,
            ))
        })
        .map(move |h| Msg::Heights(seq, want, h))
    }

    pub fn update(&mut self, msg: Msg, ctx: &Ctx, out: &mut Vec<Out>) -> Task<Msg> {
        match msg {
            Msg::Size(n) => {
                self.size = n;
                Task::none()
            }
            Msg::Loaded(seq, r) if seq == self.seq => {
                let first = self.book.is_none();
                if first && r.is_ok() {
                    ewe_app_core::trace::mark("ready");
                    let mime = if self.csv {
                        None
                    } else {
                        Some(sheet_mime(&self.path).to_string())
                    };
                    out.push(Out::Recent(self.path.clone(), mime));
                }
                if let Ok(b) = &*r
                    && !b.sheets.is_empty()
                {
                    self.sheet = self.sheet.min(b.sheets.len() - 1);
                    self.size = b.size;
                }
                self.book = Some(*r);
                self.key += 1;
                self.heights()
            }
            Msg::Loaded(..) => Task::none(),
            Msg::Sheet(i) => {
                if i != self.sheet {
                    self.sheet = i;
                    self.key += 1;
                }
                self.heights()
            }
            Msg::Header(on) => {
                if on == self.header {
                    return Task::none();
                }
                self.header = on;
                let mut s = ctx.settings.clone();
                s.sheet_header = on;
                out.push(Out::Settings(s));
                self.heights()
            }
            Msg::Wrap => {
                self.wrap = !self.wrap;
                self.heights()
            }
            Msg::Heights(seq, key, h) => {
                if seq == self.seq {
                    self.heights = Some((key, h));
                }
                Task::none()
            }
        }
    }

    pub fn key(&mut self, p: &Press, ctx: &Ctx, out: &mut Vec<Out>) -> Option<Task<Msg>> {
        if p.ctrl() || p.captured || !p.named(Named::Tab) {
            return None;
        }
        let n = self.current().map_or(0, |(b, _)| b.sheets.len());
        if n < 2 {
            return None;
        }
        let next = if p.mods.shift() {
            (self.sheet + n - 1) % n
        } else {
            (self.sheet + 1) % n
        };
        Some(self.update(Msg::Sheet(next), ctx, out))
    }

    pub fn view(&self, ctx: Ctx) -> Element<'_, Msg> {
        let s = &ewe::theme::tokens().size;
        let name = self
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let current = self.current();
        let mut meta = format::bytes(self.size);
        if let Some((book, i)) = current {
            let sh = &book.sheets[i];
            meta.push_str(&format!(
                " · {} rows × {} columns",
                thousands(sh.total),
                sh.columns
            ));
        }
        let bar = toolbar::tools()
            .push(toolbar::title(&name, Some(meta), Length::FillPortion(2)))
            .push(space().width(Length::FillPortion(3)))
            .push(
                segmented(
                    [
                        Segment::new(true, "First row is the header"),
                        Segment::new(false, "Plain rows"),
                    ],
                    self.header,
                )
                .size(ControlSize::Sm)
                .on_change(Msg::Header),
            )
            .push(
                icon_button(
                    "text-wrap",
                    if self.wrap {
                        "Cells: wrapped"
                    } else {
                        "Cells: one line"
                    },
                )
                .selected(self.wrap)
                .on_press(Msg::Wrap),
            )
            .width(Length::Fill);
        let mut page = column![toolbar::bar(bar)];
        match (&self.book, current) {
            (None, _) => {
                // "Reading the table": the bar at 40 % of the way down
                let w = s.panel_sm.min(ctx.size.width * 0.6);
                page = page.push(
                    container(
                        column![
                            space().height(Length::FillPortion(2)),
                            container(indeterminate().label("Reading the table").width(w))
                                .center_x(Length::Fill),
                            space().height(Length::FillPortion(3)),
                        ]
                        .height(Length::Fill),
                    )
                    .height(Length::Fill),
                );
            }
            (Some(Err(e)), _) => {
                page = page.push(
                    container(
                        empty_state("file-spreadsheet", "Could not read this table")
                            .description(e.clone()),
                    )
                    .center(Length::Fill),
                );
            }
            (Some(Ok(_)), None) => {
                page = page.push(
                    container(empty_state("file-spreadsheet", "This sheet is empty").compact())
                        .center(Length::Fill),
                );
            }
            (Some(Ok(_)), Some((book, i))) => {
                if book.sheets.len() > 1 {
                    page = page.push(self.tabs(book, i)).push(divider().full());
                }
                let sh = &book.sheets[i];
                if sh.rows.is_empty() {
                    page = page.push(
                        container(empty_state("file-spreadsheet", "This sheet is empty").compact())
                            .center(Length::Fill),
                    );
                } else {
                    let heights = self
                        .heights
                        .as_ref()
                        .filter(|(k, _)| self.wrap && *k == (i, self.header))
                        .map(|(_, h)| h.as_slice());
                    page = page.push(
                        container(grid::grid(
                            sh,
                            self.header,
                            &book.widths[i][usize::from(!self.header)],
                            book.rownum[i],
                            heights,
                            self.key * 2 + u64::from(self.header),
                        ))
                        .height(Length::Fill),
                    );
                    if sh.total > MAX_ROWS + usize::from(self.header) {
                        page = page.push(divider().full()).push(
                            container(
                                text(format!("Showing the first {} rows.", thousands(MAX_ROWS)))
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
                }
            }
        }
        container(page)
            .class(style::raised())
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    /// `.sh-tabs`: the kit's Tabs, one per sheet, on `surface-raised`.
    fn tabs<'a>(&self, book: &'a Book, current: usize) -> Element<'a, Msg> {
        let s = &ewe::theme::tokens().size;
        let mut strip = row![].spacing(s.space_xxs).align_y(Alignment::Center);
        for (i, sh) in book.sheets.iter().enumerate() {
            let selected = i == current;
            let chip = iced_button(
                container(ewe::widget::ellipsis(sh.name.clone()).style(Type::Body))
                    .center_y(Length::Fill),
            )
            .class(style::tab(selected))
            .height(s.control_md)
            .padding(Padding {
                top: 0.0,
                right: s.space_xs,
                bottom: 0.0,
                left: s.space_s,
            })
            .on_press(Msg::Sheet(i));
            strip = strip.push(ewe::widget::bounded(chip).max_width(s.panel_sm));
        }
        container(
            ewe::iced::widget::scrollable(strip)
                .direction(ewe::iced::widget::scrollable::Direction::Horizontal(
                    ewe::iced::widget::scrollable::Scrollbar::hidden(),
                ))
                .width(Length::Fill),
        )
        .padding(s.space_xxs)
        .height(s.control_lg)
        .width(Length::Fill)
        .align_y(Alignment::Center)
        .into()
    }
}

/// "5,000" (`toLocaleString()` in English).
pub fn thousands(n: usize) -> String {
    let s = n.to_string();
    let b = s.as_bytes();
    let mut out = String::new();
    for (i, c) in b.iter().enumerate() {
        if i > 0 && (b.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(*c as char);
    }
    out
}

fn sheet_mime(path: &std::path::Path) -> &'static str {
    match ewe_viewer_core::kinds::extension(path).as_str() {
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "xls" => "application/vnd.ms-excel",
        "xlsm" => "application/vnd.ms-excel.sheet.macroEnabled.12",
        _ => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    }
}

/// Read and measure (on a worker).
pub fn read(path: &std::path::Path, csv: bool, m: Metrics) -> Result<Book, String> {
    let size = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    let sheets = if csv {
        vec![ewe_office::sheet::read_csv(path)?.0]
    } else {
        ewe_office::sheet::read(path)?
    };
    let mut widths = Vec::with_capacity(sheets.len());
    let mut rownum = Vec::with_capacity(sheets.len());
    for sh in &sheets {
        widths.push([column_widths(sh, true, m), column_widths(sh, false, m)]);
        rownum.push(rownum_width(sh, m));
    }
    Ok(Book {
        sheets,
        widths,
        rownum,
        size,
    })
}

fn measure(text: &str, font: Font, size: f32, line: f32) -> f32 {
    Paragraph::with_text(core_text::Text {
        content: text,
        bounds: Size::INFINITE,
        size: Pixels(size),
        line_height: core_text::LineHeight::Absolute(Pixels(line)),
        font,
        align_x: core_text::Alignment::Left,
        align_y: ewe::iced::alignment::Vertical::Top,
        shaping: core_text::Shaping::Advanced,
        wrapping: core_text::Wrapping::None,
    })
    .min_width()
}

/// The most a string of this text can be wide: no glyph of the sans is wider
/// than an em, wide scripts and emoji a little more.
fn upper_bound(s: &str, size: f32) -> f32 {
    s.chars()
        .map(|c| if c.is_ascii() { 1.0 } else { 1.3 })
        .sum::<f32>()
        * size
}

/// Each column as the table laid it out: its widest cell (one line), the
/// padding and the line, at most `max-width`. Only the cells that could be the
/// widest are measured.
pub fn column_widths(sh: &Sheet, header: bool, m: Metrics) -> Vec<f32> {
    let mut out = Vec::with_capacity(sh.columns.min(MAX_COLS));
    let extra = 2.0 * m.pad_x + m.border;
    let body_end = if header {
        sh.rows.len().min(MAX_ROWS + 1)
    } else {
        sh.rows.len().min(MAX_ROWS)
    };
    for col in 0..sh.columns.min(MAX_COLS) {
        let letters = measure(
            &ewe_office::csv::column_name(col),
            ewe::font::sans(ewe::iced::font::Weight::Medium),
            m.small,
            m.line,
        );
        let mut best = letters;
        // (bound, row) of every cell, the widest first
        let mut cands: Vec<(f32, usize)> = sh.rows[..body_end]
            .iter()
            .enumerate()
            .filter_map(|(r, row)| {
                let t = row.get(col)?;
                (!t.is_empty()).then(|| (upper_bound(t, m.font), r))
            })
            .collect();
        cands.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (bound, r) in cands {
            if bound <= best || best + extra >= m.max_cell {
                break;
            }
            let t = grid::one_line(&sh.rows[r][col]);
            let font = if header && r == 0 {
                grid::semibold()
            } else {
                ewe::font::SANS
            };
            best = best.max(measure(&t, font, m.font, m.line));
        }
        out.push((best.ceil() + extra).min(m.max_cell));
    }
    out
}

/// The row numbers' column: the widest number, its padding and line, at least `2 × space-md`.
pub fn rownum_width(sh: &Sheet, m: Metrics) -> f32 {
    let last = sh.rows.len().clamp(1, MAX_ROWS + 1);
    let w = measure(&last.to_string(), ewe::font::SANS, m.small, m.line);
    (w.ceil() + 2.0 * m.pad_x + m.border).max(m.min_rownum)
}

/// Each body row's height when cells wrap in their columns (`pre-wrap`,
/// `overflow-wrap: anywhere`); the header row stays one line.
pub fn row_heights(sh: &Sheet, widths: &[f32], header: bool, m: Metrics) -> Vec<f32> {
    let start = usize::from(header && !sh.rows.is_empty());
    let end = if header {
        sh.rows.len().min(MAX_ROWS + 1)
    } else {
        sh.rows.len().min(MAX_ROWS)
    };
    sh.rows[start..end]
        .iter()
        .map(|row| {
            let mut lines = 1.0f32;
            for (col, t) in row.iter().enumerate().take(widths.len()) {
                let inner = m.inner(widths[col]);
                if t.is_empty() || (!t.contains('\n') && upper_bound(t, m.font) <= inner) {
                    continue;
                }
                let h = Paragraph::with_text(core_text::Text {
                    content: t.as_str(),
                    bounds: Size::new(inner, f32::INFINITY),
                    size: Pixels(m.font),
                    line_height: core_text::LineHeight::Absolute(Pixels(m.line)),
                    font: ewe::font::SANS,
                    align_x: core_text::Alignment::Left,
                    align_y: ewe::iced::alignment::Vertical::Top,
                    shaping: core_text::Shaping::Advanced,
                    wrapping: core_text::Wrapping::WordOrGlyph,
                })
                .min_bounds()
                .height;
                lines = lines.max((h / m.line).round().max(1.0));
            }
            lines * m.line + 2.0 * m.pad_y + m.border
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_read_as_in_english() {
        assert_eq!(thousands(5000), "5,000");
        assert_eq!(thousands(25), "25");
        assert_eq!(thousands(1_234_567), "1,234,567");
    }
}
