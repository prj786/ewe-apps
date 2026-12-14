//! The office slice (docs/VIEWER-LIBEWE.md, "Phase 2: the split"): Word
//! documents ([`docx`]: `ewe-office`'s converter, laid out and painted by
//! `ewe-html`, printed through the print portal by [`print`]) and spreadsheets
//! and tables ([`sheet`]: xlsx/xlsm/xls/ods and CSV/TSV, drawn by [`grid`]).

pub mod docx;
pub mod grid;
pub mod print;
pub mod sheet;
