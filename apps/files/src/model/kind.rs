//! A row's kind from its name (`fileKind` in `@ewe/shared`), with the icon and
//! the words each kind gets; the sort keys and the two views.

use serde::{Deserialize, Serialize};

use crate::services::icons::Names;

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
            Video => "film",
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

    /// The icon theme's names for a file of this kind: the one of its own type
    /// (`main.rs` → Rust's), then the kind's. Folders: `icons::folder`.
    pub fn theme_icon(self, name: &str, executable: bool) -> Names {
        use FileKind::*;
        let ext = extension_of(name);
        let kind = match self {
            Folder => "folder",
            Image => "image-x-generic",
            Video => "video-x-generic",
            Audio => "audio-x-generic",
            Pdf => "application-pdf",
            Text => "text-x-generic",
            Code => "text-x-script",
            Archive => "package-x-generic",
            Document => "x-office-document",
            Sheet => "x-office-spreadsheet",
            Slides => "x-office-presentation",
            Font => "font-x-generic",
            Disk => "application-x-cd-image",
            Executable | App => "application-x-executable",
            Package => "package-x-generic",
            Other if executable => "application-x-executable",
            Other => "text-x-generic",
        };
        let own = match ext.as_str() {
            "jpg" | "jpeg" => "image-jpeg",
            "gif" => "image-gif",
            "svg" => "image-svg+xml",
            "xcf" => "image-x-xcf",
            "md" | "markdown" => "text-markdown",
            "csv" | "tsv" => "text-csv",
            "log" => "text-x-log",
            "toml" => "application-toml",
            "yaml" | "yml" => "application-yaml",
            "srt" | "vtt" => "application-x-subrip",
            "js" | "mjs" | "cjs" | "jsx" | "ts" | "tsx" => "application-javascript",
            "json" => "application-json",
            "html" | "htm" => "text-html",
            "css" | "scss" | "less" => "text-css",
            "py" => "text-x-python",
            "rb" => "text-x-ruby",
            "go" => "text-x-go",
            "rs" => "text-rust",
            "c" => "text-x-csrc",
            "h" => "text-x-chdr",
            "cpp" | "cc" => "text-x-c++src",
            "hpp" => "text-x-c++hdr",
            "java" => "text-x-java",
            "kt" => "text-x-kotlin",
            "lua" => "text-x-lua",
            "qml" => "text-x-qml",
            "php" => "application-x-php",
            "sql" => "application-sql",
            "xml" => "application-xml",
            "vue" => "text-x-vue",
            "nix" => "text-x-nix",
            "dart" => "text-x-dart",
            "zig" => "text-x-zig",
            "deb" => "application-vnd.debian.binary-package",
            "rpm" => "application-x-rpm",
            "apk" => "application-vnd.android.package-archive",
            "jar" => "application-x-java-archive",
            "epub" => "application-epub+zip",
            "rtf" => "application-rtf",
            "qcow2" => "application-x-qemu-disk",
            "vdi" => "application-x-virtualbox-vdi",
            "vmdk" => "application-x-virtualbox-vmdk",
            "exe" | "msi" => "application-x-ms-dos-executable",
            "appimage" => "application-vnd.appimage",
            "flatpak" | "flatpakref" => "application-vnd.flatpak",
            // no extension the table knows: a few names say what they are
            _ if self == Other => match name.split('.').next().unwrap_or(name) {
                "Makefile" | "makefile" | "GNUmakefile" => "text-x-makefile",
                "PKGBUILD" => "text-x-pkgbuild",
                "README" => "text-x-readme",
                "LICENSE" | "LICENCE" | "COPYING" => "text-x-copying",
                _ => kind,
            },
            _ => kind,
        };
        Names(own, kind)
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

    #[test]
    fn a_file_wears_its_types_icon_then_its_kinds() {
        let of = |name: &str, exec| FileKind::of_name(name).theme_icon(name, exec);
        assert_eq!(of("main.rs", false), Names("text-rust", "text-x-script"));
        assert_eq!(
            of("a.tar.gz", false),
            Names("package-x-generic", "package-x-generic")
        );
        assert_eq!(of("Makefile", false).0, "text-x-makefile");
        assert_eq!(of("README", false).0, "text-x-readme");
        assert_eq!(of("tool", true).0, "application-x-executable");
        assert_eq!(of("tool", false).0, "text-x-generic");
    }
}
