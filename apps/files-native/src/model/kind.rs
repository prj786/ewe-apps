//! A row's kind from its name (`fileKind` in `@ewe/shared`), with the icon and
//! the words each kind gets; the sort keys and the two views.

use serde::{Deserialize, Serialize};

/// What a file is, by its extension (folders and eep cards aside).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FileKind {
    Folder,
    Image,
    Video,
    Audio,
    Pdf,
    Text,
    Code,
    Archive,
    Document,
    Sheet,
    Slides,
    Font,
    Disk,
    Executable,
    Package,
    App,
    Other,
}

impl FileKind {
    /// The kind of an extension (lower case, no dot), as `files.ts` registers them.
    pub fn of_extension(ext: &str) -> FileKind {
        use FileKind::*;
        match ext {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "avif" | "bmp" | "svg" | "ico" | "tif"
            | "tiff" | "heic" | "heif" | "jxl" | "raw" | "cr2" | "nef" | "psd" | "xcf" => Image,
            "mp4" | "m4v" | "mkv" | "webm" | "mov" | "avi" | "wmv" | "flv" | "mpg" | "mpeg"
            | "3gp" | "m2ts" | "ogv" => Video,
            "mp3" | "flac" | "ogg" | "oga" | "opus" | "wav" | "m4a" | "aac" | "wma" | "aiff"
            | "alac" | "mka" => Audio,
            "pdf" => Pdf,
            "txt" | "md" | "markdown" | "rst" | "log" | "csv" | "tsv" | "ini" | "conf" | "cfg"
            | "toml" | "yaml" | "yml" | "nfo" | "srt" | "vtt" => Text,
            "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "json" | "html" | "htm" | "css"
            | "scss" | "less" | "py" | "rb" | "go" | "rs" | "c" | "h" | "cpp" | "hpp" | "cc"
            | "java" | "kt" | "swift" | "sh" | "bash" | "zsh" | "fish" | "lua" | "qml" | "php"
            | "sql" | "xml" | "vue" | "svelte" | "nix" | "dart" | "zig" => Code,
            "zip" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "7z" | "rar" | "lz4" | "deb"
            | "rpm" | "pkg" | "apk" | "jar" | "whl" => Archive,
            "doc" | "docx" | "odt" | "rtf" | "epub" | "pages" => Document,
            "xls" | "xlsx" | "ods" | "numbers" => Sheet,
            "ppt" | "pptx" | "odp" | "key" => Slides,
            "ttf" | "otf" | "woff" | "woff2" => Font,
            "iso" | "img" | "qcow2" | "vdi" | "vmdk" | "dmg" => Disk,
            "exe" | "msi" | "run" => Executable,
            "appimage" | "flatpak" | "flatpakref" | "snap" => Package,
            _ => Other,
        }
    }

    /// The kind of a name (`extensionOf` + the table).
    pub fn of_name(name: &str) -> FileKind {
        FileKind::of_extension(&extension_of(name))
    }

    /// The Lucide icon of the kind (`KIND_ICON` in pane.tsx).
    pub fn icon(self) -> &'static str {
        use FileKind::*;
        match self {
            Folder => "folder",
            Image => "image",
            Video => "video",
            Audio => "music",
            Pdf | Text | Document => "file-text",
            Code => "code",
            Archive => "archive",
            Sheet => "table",
            Slides => "presentation",
            Font => "type",
            Disk => "disc",
            Executable => "terminal",
            Package => "package",
            App => "app-window",
            Other => "file",
        }
    }

    /// The Fluent id of the kind's word for the Type column (`KIND_LABEL`).
    pub fn label_id(self) -> &'static str {
        use FileKind::*;
        match self {
            Folder => "files-kind-folder",
            Image => "files-kind-image",
            Video => "files-kind-video",
            Audio => "files-kind-audio",
            Pdf => "files-kind-pdf",
            Text => "files-kind-text",
            Code => "files-kind-code",
            Archive => "files-kind-archive",
            Document => "files-kind-document",
            Sheet => "files-kind-sheet",
            Slides => "files-kind-slides",
            Font => "files-kind-font",
            Disk => "files-kind-disk",
            Executable => "files-kind-executable",
            Package => "files-kind-package",
            App => "files-kind-app",
            Other => "files-kind-other",
        }
    }

    /// The kind's name for sorting by type (what the collator compared).
    pub fn sort_name(self) -> &'static str {
        use FileKind::*;
        match self {
            Folder => "folder",
            Image => "image",
            Video => "video",
            Audio => "audio",
            Pdf => "pdf",
            Text => "text",
            Code => "code",
            Archive => "archive",
            Document => "document",
            Sheet => "sheet",
            Slides => "slides",
            Font => "font",
            Disk => "disk",
            Executable => "executable",
            Package => "package",
            App => "app",
            Other => "other",
        }
    }

    /// Kinds whose rows show a thumbnail (`THUMBNAIL_KINDS` + audio covers).
    pub fn wants_thumbnail(self) -> bool {
        matches!(self, FileKind::Image | FileKind::Video | FileKind::Audio)
    }
}

/// The extension of a name, lower case, without the dot ("" when none).
pub fn extension_of(name: &str) -> String {
    match name.rfind('.') {
        Some(dot) if dot > 0 && dot < name.len() - 1 => name[dot + 1..].to_ascii_lowercase(),
        _ => String::new(),
    }
}

/// The sort keys (`SortKey`), as prefs.ts saves them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Name,
    Mtime,
    Size,
    Kind,
}

impl Sort {
    pub const ALL: [Sort; 4] = [Sort::Name, Sort::Mtime, Sort::Size, Sort::Kind];

    /// The column's word (`SORT_LABELS`), as a Fluent id.
    pub fn label_id(self) -> &'static str {
        match self {
            Sort::Name => "files-col-name",
            Sort::Mtime => "files-col-modified",
            Sort::Size => "files-col-size",
            Sort::Kind => "files-col-type",
        }
    }

    /// "Sort by name" (the lower-cased label in the sort button's tip and menu).
    pub fn sort_by_id(self) -> &'static str {
        match self {
            Sort::Name => "files-sort-by-name",
            Sort::Mtime => "files-sort-by-modified",
            Sort::Size => "files-sort-by-size",
            Sort::Kind => "files-sort-by-type",
        }
    }
}

/// Grid or list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum View {
    #[default]
    Grid,
    List,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_follow_the_shared_table() {
        assert_eq!(FileKind::of_name("sunset.PNG"), FileKind::Image);
        assert_eq!(FileKind::of_name("archlinux-2026.11.iso"), FileKind::Disk);
        assert_eq!(FileKind::of_name("Reports.zip"), FileKind::Archive);
        assert_eq!(FileKind::of_name("budget.csv"), FileKind::Text);
        assert_eq!(FileKind::of_name("build.sh"), FileKind::Code);
        assert_eq!(FileKind::of_name("Makefile"), FileKind::Other);
        assert_eq!(FileKind::of_name(".bashrc"), FileKind::Other);
        assert_eq!(FileKind::of_name("tail."), FileKind::Other);
        assert_eq!(extension_of("a.tar.gz"), "gz");
    }
}
