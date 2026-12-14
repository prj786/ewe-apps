//! Looking at files on libewe, shared by ewe Files (quick look, the preview
//! pane) and ewe Viewer (the text, code and picture views): the syntax colours
//! of the old highlight.js build ([`highlight`]), the selectable code view
//! ([`code`]), Markdown in the house look ([`md`]) and pictures decoded on a
//! worker at the size they are shown ([`picture`]). Lifted from ewe Files 0.8.1
//! as they were; Files still carries its own copies until it switches to this
//! crate (docs/VIEWER-LIBEWE.md).

pub mod code;
pub mod highlight;
pub mod md;
pub mod picture;
