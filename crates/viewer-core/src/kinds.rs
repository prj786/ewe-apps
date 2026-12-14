//! What ewe Viewer does with a file, decided by its name (`lib/kinds.ts`).

use std::path::Path;

/// The view a file opens in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocKind {
    Pdf,
    Epub,
    Comic,
    Markdown,
    Text,
    Docx,
    Sheet,
    Csv,
    Image,
    Other,
}

const TABLE: &[(DocKind, &str)] = &[
    (DocKind::Pdf, "pdf"),
    (DocKind::Epub, "epub mobi azw3 fb2 kf8"),
    (DocKind::Comic, "cbz cbr cb7 cbt"),
    (DocKind::Markdown, "md markdown"),
    (
        DocKind::Text,
        "txt rst log nfo srt vtt ini conf cfg toml yaml yml json xml js mjs cjs ts tsx jsx html htm css scss less py rb go rs c h cpp hpp cc java kt swift sh bash zsh fish lua qml php sql vue svelte nix dart zig diff patch desktop service",
    ),
    (DocKind::Docx, "docx"),
    (DocKind::Sheet, "xlsx xlsm xls ods"),
    (DocKind::Csv, "csv tsv"),
    (
        DocKind::Image,
        "png jpg jpeg gif webp avif bmp svg ico tif tiff heic heif jxl",
    ),
];

/// The extension in lower case, without the dot ("" when there is none).
pub fn extension(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .and_then(|n| n.rsplit_once('.'))
        .filter(|(stem, _)| !stem.is_empty())
        .map(|(_, e)| e.to_ascii_lowercase())
        .unwrap_or_default()
}

impl DocKind {
    pub fn of(path: &Path) -> DocKind {
        let ext = extension(path);
        TABLE
            .iter()
            .find(|(_, exts)| exts.split(' ').any(|e| e == ext))
            .map_or(DocKind::Other, |(k, _)| *k)
    }

    /// The tab's icon (`KIND_ICON`).
    pub fn icon(self) -> &'static str {
        match self {
            DocKind::Pdf | DocKind::Markdown | DocKind::Docx => "file-text",
            DocKind::Epub => "book",
            DocKind::Comic => "images",
            DocKind::Text => "file-code",
            DocKind::Sheet | DocKind::Csv => "file-spreadsheet",
            DocKind::Image => "image",
            DocKind::Other => "file-question-mark",
        }
    }

    /// The start screen's words for it (`KIND_LABEL`).
    pub fn label(self) -> &'static str {
        match self {
            DocKind::Pdf => "PDF",
            DocKind::Epub => "Book",
            DocKind::Comic => "Comic",
            DocKind::Markdown => "Markdown",
            DocKind::Text => "Text",
            DocKind::Docx => "Word document",
            DocKind::Sheet => "Spreadsheet",
            DocKind::Csv => "Table",
            DocKind::Image => "Picture",
            DocKind::Other => "Document",
        }
    }

    /// Every extension of this kind.
    pub fn extensions(self) -> Vec<&'static str> {
        TABLE
            .iter()
            .filter(|(k, _)| *k == self)
            .flat_map(|(_, e)| e.split(' '))
            .collect()
    }
}

/// The open dialog's filters (`OPEN_FILTERS`): a name and its extensions.
pub fn open_filters() -> Vec<(&'static str, Vec<&'static str>)> {
    use DocKind::*;
    let all: Vec<&str> = TABLE.iter().flat_map(|(_, e)| e.split(' ')).collect();
    let of = |kinds: &[DocKind]| {
        kinds
            .iter()
            .flat_map(|k| k.extensions())
            .collect::<Vec<_>>()
    };
    vec![
        ("Everything ewe Viewer opens", all),
        ("PDF", vec!["pdf"]),
        (
            "Books and comics",
            vec!["epub", "mobi", "azw3", "fb2", "cbz", "cbr", "cb7", "cbt"],
        ),
        ("Pictures", of(&[Image])),
        (
            "Office documents",
            vec!["docx", "xlsx", "xlsm", "ods", "csv", "tsv"],
        ),
        ("Text and code", of(&[Text, Markdown])),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_by_name() {
        assert_eq!(DocKind::of(Path::new("/a/B.PDF")), DocKind::Pdf);
        assert_eq!(DocKind::of(Path::new("/a/x.tar.md")), DocKind::Markdown);
        assert_eq!(DocKind::of(Path::new("/a/photo.HEIC")), DocKind::Image);
        assert_eq!(DocKind::of(Path::new("/a/.bashrc")), DocKind::Other);
        assert_eq!(DocKind::of(Path::new("/a/letter.odt")), DocKind::Other);
        assert_eq!(DocKind::Pdf.icon(), "file-text");
        assert_eq!(open_filters()[0].1.len(), 87);
    }
}
