//! ewe Viewer's office documents without a UI toolkit (docs/VIEWER-LIBEWE.md,
//! phase 2 "office"): plain data in, plain data out, all of it run on workers.
//!
//! - [`docx`]: a Word document as HTML pages for the HTML engine (`ewe-html`).
//! - [`sheet`]: xlsx/xlsm, ods and xls workbooks, and CSV/TSV, as text grids.
//! - [`numfmt`]: what a spreadsheet cell shows for its number (SheetJS's SSF).
//! - [`csv`]: 0.8.1's CSV parser, ported with its tests.

pub mod csv;
pub mod docx;
pub mod numfmt;
pub mod sheet;
mod xml;
