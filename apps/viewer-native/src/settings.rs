//! The small UI settings 0.8.1 kept in WebKit's localStorage
//! (`ewe-viewer-settings`): night mode, the PDF sidebar, the picture info panel,
//! the slideshow speed, the checkered background, Markdown's mode, wrapping and
//! the text size. Kept in app state (`$XDG_STATE_HOME/<app id>/settings.json`);
//! the phase-2 kinds add theirs here.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub pdf_side: String,
    pub pdf_night: bool,
    pub image_info: bool,
    pub slide_seconds: u32,
    pub image_checker: bool,
    pub md_mode: String,
    pub text_wrap: bool,
    pub text_font: u32,
    pub book_flow: String,
    pub book_theme: String,
    pub book_font: u32,
    pub book_toc: bool,
    pub sheet_header: bool,
    pub docx_zoom: u32,
    pub comic_spread: bool,
    pub comic_cover_alone: bool,
    pub comic_rtl: bool,
    /// "height" (fit page) or "width".
    pub comic_fit: String,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            pdf_side: "none".into(),
            pdf_night: false,
            image_info: false,
            slide_seconds: 4,
            image_checker: false,
            md_mode: "preview".into(),
            text_wrap: true,
            text_font: 13,
            book_flow: "paged".into(),
            book_theme: "auto".into(),
            book_font: 100,
            book_toc: false,
            sheet_header: true,
            docx_zoom: 100,
            comic_spread: false,
            comic_cover_alone: true,
            comic_rtl: false,
            comic_fit: "height".into(),
        }
    }
}

impl Settings {
    pub const NAME: &'static str = "settings";
}
